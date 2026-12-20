//! `baresip-sys`: quarantined FFI boundary for baresip.
//!
//! All `unsafe` in the workspace lives in this crate.
//!
//! Threading rule: baresip's event loop runs on one dedicated owner thread.
//! Commands travel in over an [`mpsc`] channel (plus an mqueue ping to wake
//! the loop); events travel out over an [`mpsc`] channel.

#![warn(missing_docs)]
#![allow(non_upper_case_globals, non_camel_case_types, non_snake_case)]

include!(concat!(env!("OUT_DIR"), "/share_path.rs"));

mod account;
mod config;
#[doc(hidden)]
pub mod openssl_prefix;
mod parse;
mod presence;
mod runtime;
mod validate;

pub use account::{AccountConfig, AudioCodec};
pub use config::{share_dir, StartOptions, CODEC_MODULES, MODULES};
pub use parse::{parse_mwi_unheard, parse_pidf};
pub use runtime::{Baresip, EALREADY};
pub use validate::{
    account_fields_are_clean, codec_is_clean, display_name_is_clean, field_is_clean,
};

// Crate-internal items that sibling modules reach via the root.
pub(crate) use account::account_line;
pub(crate) use config::default_config;
pub(crate) use parse::msg_body;
pub(crate) use presence::{exec_subscribe_presence, Presence};
pub(crate) use validate::text_or_empty;

// Used only by the unit tests below.
#[cfg(test)]
pub(crate) use config::first_with_ring;
#[cfg(test)]
pub(crate) use presence::uri_is_clean;
#[cfg(test)]
pub(crate) use runtime::{wait_bounded, Pending};

use std::collections::HashMap;
use std::ffi::{CStr, CString};
use std::os::raw::{c_char, c_int, c_void};
use std::path::PathBuf;
use std::sync::{mpsc, Arc, Mutex};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

/// Raw bindgen bindings for baresip's public headers (machine-generated, so
/// they carry no doc comments).
#[allow(
    clippy::all,
    clippy::pedantic,
    clippy::restriction,
    dead_code,
    unnecessary_transmutes,
    missing_docs
)]
pub mod ffi {
    include!(concat!(env!("OUT_DIR"), "/bindings.rs"));
}
// macOS CoreAudio device control (5.4). Compiles to no-op stubs elsewhere so
// the crate still builds for the Windows/Linux ports.
#[cfg(target_os = "macos")]
pub mod audio_devices;
#[cfg(not(target_os = "macos"))]
pub mod audio_devices {
    //! Non-macOS stub: the API surface stays identical, every call fails
    //! with a clear message. Real implementations land with the OS ports.

    /// See the macOS module (`audio_devices.rs`).
    #[derive(Debug, Clone, PartialEq, Eq)]
    pub struct AudioDeviceInfo {
        /// Human-readable device name.
        pub name: String,
        /// Device can serve as a microphone source.
        pub has_input: bool,
        /// Device can serve as a speaker/player.
        pub has_output: bool,
        /// Currently the system default input (mic).
        pub is_default_input: bool,
        /// Currently the system default output (speaker).
        pub is_default_output: bool,
    }

    fn unsupported(what: &str) -> String {
        format!("{what}: audio device control is macOS-only today")
    }

    /// List all audio devices. Stub: always fails off-macOS.
    pub fn audio_device_list() -> Result<Vec<AudioDeviceInfo>, String> {
        Err(unsupported("audio_device_list"))
    }

    /// Name of the default device. Stub: always fails off-macOS.
    pub fn audio_default_name(_input: bool) -> Result<Option<String>, String> {
        Err(unsupported("audio_default_name"))
    }

    /// Set the default device. Stub: always fails off-macOS.
    pub fn audio_set_default(_input: Option<&str>, _output: Option<&str>) -> Result<(), String> {
        Err(unsupported("audio_set_default"))
    }
}

/// Startup or command failure. `c_int` variants carry the C error code.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Error {
    /// `libre_init` failed (C error code).
    LibreInit(c_int),
    /// `conf_configure_buf` failed (C error code).
    Configure(c_int),
    /// `baresip_init` failed (C error code).
    BaresipInit(c_int),
    /// `conf_modules` failed (module load, e.g. audio device).
    Modules(c_int),
    /// `ua_init` failed (C error code).
    UaInit(c_int),
    /// `mqueue_alloc` failed (C error code).
    AllocQueue(c_int),
    /// `bevent_register` failed (C error code).
    EventHandler(c_int),
    /// The owner thread could not be spawned.
    Spawn,
    /// The owner thread exited without a terminal event.
    ThreadDied,
    /// A command needs an account, but none is added.
    NoAccount,
    /// Answering, diverting or rejecting a call that is not (or no
    /// longer) tracked: either nothing is ringing, or the id is stale.
    NoCall,
    /// Rejected input (NUL byte, or characters that would break the
    /// account line or URI).
    InvalidInput,
    /// `ua_alloc` failed.
    Account(c_int),
    /// `ua_register` failed.
    Register(c_int),
    /// `ua_connect` / `ua_answer` failed, or switching the live call's
    /// audio device failed (`audio_set_source` / `audio_set_player`).
    Call(c_int),
    /// Mute/hold/DTMF needs a current call, but there is none.
    NoActiveCall,
    /// `sipevent_subscribe` failed to start the subscription.
    Presence(c_int),
}

/// Engine-side identity of one account. Minted densely when an account is
/// added; the app echoes it back in every id-addressed verb and event.
/// Never compared to an AOR string — duplicate addresses across accounts
/// would make that a second failure mode.
pub type UAId = u64;

/// Engine-side token for one live call: a monotonic u64, never the peer
/// URI, so a redial to the same address still gets a fresh id. Minted when
/// the call is tracked (outgoing: `ua_connect`'s out-param; incoming: the
/// `BEVENT_CALL_INCOMING` event) and cleared synchronously on
/// `BEVENT_CALL_CLOSED`, so ids are never reused within one engine run.
pub type CallId = u64;

/// A watched contact's presence, as the engine reports it (presence-mwi
/// spec). The vocabulary is the app's: `unknown` means nothing usable was
/// reported — a body that was empty or did not parse.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PresenceStatus {
    /// PIDF `<basic>open</basic>`, no RPID override.
    Available,
    /// `<rpid:busy/>`.
    Busy,
    /// `<rpid:away/>`.
    Away,
    /// `<rpid:on-the-phone/>`.
    OnPhone,
    /// Anything else with a PIDF body: `<basic>closed</basic>`, or a body
    /// that carries no state this app understands.
    Offline,
    /// No body, or a body that is not PIDF at all.
    Unknown,
}

impl PresenceStatus {
    /// Stable spelling for the shells and their JSON boundary.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Available => "available",
            Self::Busy => "busy",
            Self::Away => "away",
            Self::OnPhone => "on_phone",
            Self::Offline => "offline",
            Self::Unknown => "unknown",
        }
    }
}

/// SIP transport for an account. UDP is the default.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Transport {
    #[default]
    /// Datagram transport.
    Udp,
    /// Connection-oriented transport over TCP.
    Tcp,
    /// Encrypted transport over TLS.
    Tls,
}

/// Live quality for the call that is up, as baresip's own counters report it.
///
/// Every field is read from the engine at the moment it is asked for, and none
/// of it is remembered here: these are counters that the media stream owns, and
/// a copy kept on this side would be a second version of the truth that can go
/// stale between the call ending and the window noticing.
#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub struct CallMetrics {
    /// The codec the call is sending with, as the engine spells it. `None`
    /// before the media is up.
    pub tx_codec: Option<String>,
    /// The codec it is receiving with. A call can negotiate different codecs
    /// in each direction, and when the audio sounds wrong this is the pair to
    /// look at.
    pub rx_codec: Option<String>,
    /// Whether the media is encrypted — SRTP or DTLS-SRTP.
    pub secure: bool,
    /// Media packets received.
    pub rx_packets: u32,
    /// Media packets sent.
    pub tx_packets: u32,
    /// Received packets the stream counted as bad, plus RTCP-reported loss.
    pub rx_errors: u32,
    /// Sent packets that failed.
    pub tx_errors: u32,
    /// Bits per second arriving right now.
    pub rx_bitrate: u32,
    /// Bits per second leaving right now.
    pub tx_bitrate: u32,
    /// Frames the jitter buffer gave up on. This is the one that matters: it
    /// is what a listener hears as a gap.
    pub jbuf_lost: u32,
    /// Frames that arrived too late to be used.
    pub jbuf_late: u32,
    /// Frames that arrived out of sequence.
    pub jbuf_oos: u32,
    /// Frames that arrived twice.
    pub jbuf_duplicates: u32,
}

/// Commands sent to the baresip owner thread. No `Debug` impl on purpose —
/// variants carry passwords.
enum Command {
    Shutdown,
    AddAccount {
        config: AccountConfig,
        reply: mpsc::Sender<Result<UAId, Error>>,
    },
    RemoveAccount {
        id: UAId,
        reply: mpsc::Sender<Result<(), Error>>,
    },
    AudioCodecs {
        reply: mpsc::Sender<Vec<AudioCodec>>,
    },
    /// Reply carries the CallId of the new call, so the app can bind its
    /// dial to an identity.
    PlaceCall {
        id: UAId,
        dest: String,
        reply: mpsc::Sender<Result<CallId, Error>>,
    },
    Answer {
        call: CallId,
        reply: mpsc::Sender<Result<(), Error>>,
    },
    /// Reject a ringing call with `302 Moved Temporarily` naming `target`
    /// in the `Contact` header (call-forwarding spec). Unknown id: `NoCall`.
    Divert {
        id: u64,
        target: String,
        reply: mpsc::Sender<Result<(), Error>>,
    },
    /// Reject one specific ringing call with `486 Busy Here`, leaving every
    /// other live call untouched. Unknown id: `NoCall`.
    RejectBusy {
        id: u64,
        reply: mpsc::Sender<Result<(), Error>>,
    },
    /// Blind-transfer the named call: send a REFER on that call's dialog
    /// naming `target` (call-transfer spec). Unknown id: `NoCall`.
    Transfer {
        id: u64,
        target: String,
        reply: mpsc::Sender<Result<(), Error>>,
    },
    /// Complete an attended transfer: send a REFER with a `Replaces` header
    /// on `id`'s dialog naming `source`'s dialog, so `id`'s peer calls
    /// `source`'s peer and the far ends are connected without us. `id` is
    /// the call being transferred (its peer receives the REFER); `source`
    /// is the consultation call whose dialog gets replaced. Unknown id on
    /// either: `NoCall`.
    TransferComplete {
        id: u64,
        source: u64,
        reply: mpsc::Sender<Result<(), Error>>,
    },
    /// Hang up one specific live call by id — the attended-transfer
    /// consultation that has to end so call A returns to active. Unknown
    /// id: `NoCall`.
    TransferCancel {
        id: u64,
        reply: mpsc::Sender<Result<(), Error>>,
    },
    /// Watch one contact's presence (presence-mwi spec). Deduped: a URI
    /// already subscribed is a no-op. Subscriptions do not outlive the
    /// account — [`Command::RemoveAccount`] and shutdown tear them down.
    SubscribePresence {
        target: String,
        reply: mpsc::Sender<Result<(), Error>>,
    },
    Hangup {
        call: CallId,
        reply: mpsc::Sender<Result<(), Error>>,
    },
    SetMute {
        call: CallId,
        muted: bool,
        reply: mpsc::Sender<Result<(), Error>>,
    },
    SetHold {
        call: CallId,
        hold: bool,
        reply: mpsc::Sender<Result<(), Error>>,
    },
    SendDtmf {
        call: CallId,
        digit: char,
        reply: mpsc::Sender<Result<(), Error>>,
    },
    /// Read one live call's quality counters. `None` when it is not live.
    CallMetrics {
        call: CallId,
        reply: mpsc::Sender<Option<CallMetrics>>,
    },
    /// Rebind the live call's audio to `input`/`output` (`None` = OS
    /// default). No-op without an active call. See [`exec_reaudio`].
    Reaudio {
        input: Option<String>,
        output: Option<String>,
        reply: mpsc::Sender<Result<(), Error>>,
    },
    /// The OS default audio device moved (user switch, unplug/replug).
    /// The owner rebinds live audio when the resolved default changed;
    /// own promotions echo here too and are ignored. No reply: best-effort.
    #[cfg(target_os = "macos")]
    AudioDefaultsChanged,
}

/// Events emitted by the baresip owner thread.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Event {
    /// Init succeeded and the event loop is running.
    Ready,
    /// Startup failed on the owner thread.
    StartFailed(Error),
    /// The event loop exited unexpectedly (C error code); teardown ran.
    LoopFailed(c_int),
    /// The loop exited and teardown completed.
    Stopped,
    /// Registration attempt in progress for the named account.
    Registering(UAId),
    /// The named account is registered and can place/receive calls.
    Registered(UAId),
    /// Registration failed for the named account; the string is baresip's
    /// reason text.
    RegisterFailed(UAId, String),
    /// Incoming call ringing. `id` names this call for [`Baresip::answer`]-style
    /// commands and for every later event about it, so a second INVITE can be
    /// told apart from the call already up.
    IncomingCall {
        /// Account the call arrived on. An unattributable call (the account
        /// was just removed) is dropped with a log line, never emitted.
        ua: UAId,
        /// Engine-assigned identity of the ringing call.
        id: CallId,
        /// Caller URI.
        peer: String,
    },
    /// An outgoing call we asked to be placed from the named account exists.
    /// Always the first event for that call — emitted while the `PlaceCall`
    /// command is still being handled, so the caller can bind its dial to an
    /// identity without racing the call's own progress events.
    CallPlaced {
        /// Account the call was placed from.
        ua: UAId,
        /// Engine-assigned identity of the new call.
        id: CallId,
    },
    /// A provisional response (180 Ringing) arrived for our outgoing call
    /// without SDP — the far end is ringing and no early media is flowing.
    /// baresip v4.11.0 raises this bevent for a UAC 18x only when the
    /// response carries no SDP (call.c `sipsess_progr_handler`: with SDP it
    /// is `BEVENT_CALL_PROGRESS` instead), and also for a 183 without SDP,
    /// which the bevent cannot tell apart — it carries no status code.
    /// Only the UAC side fires it (`sipsess_progr_handler` is registered on
    /// `sipsess_connect` only), so an incoming call never raises it.
    CallRinging {
        /// Engine-assigned identity of the ringing call.
        id: u64,
    },
    /// Early media started on this call (an 18x carrying SDP): the network's
    /// audio is flowing, so any local ringback must stop.
    CallProgress {
        /// Engine-assigned identity of the call.
        id: u64,
    },
    /// A call was answered or connected with two-way audio.
    CallEstablished {
        /// Engine-assigned identity of the call.
        id: u64,
    },
    /// A call ended; the string is baresip's reason text. Reported only for
    /// calls this crate still tracks — a close for an id already forgotten
    /// (or a session that never became a call) is not the current call.
    CallClosed {
        /// Engine-assigned identity of the call that closed.
        id: u64,
        /// baresip's reason text.
        reason: String,
    },
    /// The peer redirected our outgoing call (3xx) to `target` — the caller's
    /// view of the callee's forwarding. The named call closes right after;
    /// re-inviting `target` is the app's decision.
    CallRedirected {
        /// Engine-assigned identity of the redirected call.
        id: u64,
        /// The Contact URI from the 3xx.
        target: String,
    },
    /// The REFER we sent for this call was refused, or the transfer failed
    /// before it started: the string is baresip's status/reason text (e.g.
    /// `486 Busy Here`). The named call stays live — a blind transfer's
    /// original call keeps its audio, a failed attended completion can be
    /// retried or cancelled. Success has no event of its own: baresip
    /// closes the call with `"Call transfered"` (the final sipfrag in
    /// `sipsub_notify_handler`, call.c), which arrives as [`Event::CallClosed`].
    TransferFailed {
        /// Engine-assigned identity of the call whose transfer failed.
        id: u64,
        /// baresip's status/reason text.
        reason: String,
    },
    /// The OS default audio device moved and the live call could not be
    /// rebound to it; the string is a human-readable reason for a banner.
    /// The call itself is unaffected (still on the old device, if live).
    AudioFailed(String),
    /// An incoming SIP session was rejected before it became a call (no
    /// matching account, busy 486 from `call_max_calls`, ...). This never
    /// refers to the active call — the UI may log it but must not treat it
    /// as the current call ending.
    SessionFailed(String),
    /// A watched contact's presence changed (presence-mwi spec). `target` is
    /// the URI this crate subscribed to, spelled exactly as it was asked for,
    /// so the app can map it back to its contact.
    Presence {
        /// The subscribed URI, as passed to [`Baresip::subscribe_presence`].
        target: String,
        /// What the server's PIDF body said.
        status: PresenceStatus,
    },
    /// A `message-summary` notification reported a new unheard count (the
    /// `Voice-Message: new/total` line). Follows the server verbatim.
    MwiUpdate {
        /// Unheard voice messages.
        unheard: u32,
    },
}

/// mqueue message id that only wakes the event loop; the real command waits
/// in the Rust channel, which the owner thread drains after each wake.
const WAKE_ID: c_int = 1;

/// Address family for SIP signalling and media. `Auto` lets the OS and
/// baresip choose (default); pin it when the server only speaks one family —
/// baresip refuses calls whose SDP offer uses the other one.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum NetAf {
    #[default]
    /// Let the OS and baresip choose.
    Auto,
    /// IPv4 only.
    Ipv4,
    /// IPv6 only.
    Ipv6,
}

/// Audio backend for a baresip session.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AudioMode {
    /// Real audio device of this OS (CoreAudio / WASAPI / ALSA).
    Native,
    /// No audio hardware: sine-wave source, received audio written to a
    /// wav file. Used by headless tests and CI hosts without audio.
    Headless,
}

#[cfg(test)]
mod tests {
    use super::*;

    /// baresip keeps process-global state: never init twice concurrently.
    static START_LOCK: Mutex<()> = Mutex::new(());

    /// A thread that outlives the deadline must not be waited on: the bound
    /// gives up promptly and returns `false` (the caller then detaches it).
    #[test]
    fn bounded_wait_gives_up_after_the_deadline() {
        let handle = thread::spawn(|| thread::sleep(Duration::from_secs(60)));
        let started = Instant::now();
        let finished = wait_bounded(&handle, started + Duration::from_millis(50));
        assert!(
            !finished,
            "a thread sleeping past the deadline must not be waited for"
        );
        assert!(
            started.elapsed() < Duration::from_secs(5),
            "the wait must return promptly, took {:?}",
            started.elapsed()
        );
        // The handle is dropped here: the sleeping thread is detached.
    }

    #[test]
    fn bounded_wait_returns_true_for_a_thread_that_finishes() {
        let handle = thread::spawn(|| {});
        assert!(wait_bounded(
            &handle,
            Instant::now() + Duration::from_secs(10)
        ));
        let _ = handle.join();
    }

    #[test]
    fn native_config_loads_menu_and_ring() {
        // Ring tone support: menu module must load, audio_path must point
        // at the built share dir with ring.wav, ring_aufile must be set.
        let cfg = String::from_utf8(default_config(&StartOptions::default())).unwrap();
        assert!(cfg.contains("module menu.so"), "menu module missing: {cfg}");
        // Message-waiting is a build-time choice, not a default: its module
        // subscribes on registration, so a build that does not show the count
        // must not have the server send it.
        assert!(
            !cfg.contains("module mwi.so"),
            "mwi must not load unless asked for: {cfg}"
        );
        let asked = String::from_utf8(default_config(&StartOptions {
            mwi: true,
            ..Default::default()
        }))
        .unwrap();
        assert!(asked.contains("module mwi.so"), "mwi asked for, not named");
        assert!(cfg.contains("ring_aufile ring.wav"), "ring_aufile missing");
        assert!(cfg.contains("audio_path "), "audio_path missing");
        // Multiple enabled accounts share one engine; four live calls let
        // two lines ring at once with transfer headroom before baresip's
        // own 486 hides the INVITE from the app (multi-account port).
        assert!(
            cfg.contains("call_max_calls 4"),
            "multi-account needs four call slots, got: {cfg}"
        );
        let share = std::env::var("OUT_DIR").expect("cargo sets OUT_DIR");
        let share = format!("{share}/install/share");
        let share = std::path::PathBuf::from(share);
        assert!(
            share.join("baresip/ring.wav").exists(),
            "ring.wav not installed by build"
        );
    }

    #[test]
    fn share_lookup_skips_dirs_without_a_ringtone() {
        // A packaged app sets BARESIP_SHARE_DIR; a stale build path must not
        // win over it just because it is listed second, and a candidate with
        // no ringtone must not be reported as usable.
        let tmp = std::env::temp_dir().join(format!("baresip-share-{}", std::process::id()));
        let empty = tmp.join("empty");
        let good = tmp.join("good");
        std::fs::create_dir_all(&empty).unwrap();
        std::fs::create_dir_all(&good).unwrap();
        std::fs::write(good.join("ring.wav"), b"RIFF").unwrap();

        assert_eq!(
            first_with_ring([empty.clone(), good.clone()].into_iter()),
            Some(good.clone())
        );
        assert_eq!(first_with_ring([empty].into_iter()), None);
        assert!(
            share_dir().is_some(),
            "the build's own share dir must resolve"
        );
        std::fs::remove_dir_all(&tmp).unwrap();
    }

    /// Diagnostic: which step inside menu module init fails? Dumps log.
    #[test]
    #[ignore]
    fn probe_menu_init_failure() {
        let _guard = START_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let baresip = match Baresip::start() {
            Ok(b) => b,
            Err(e) => panic!("start failed: {e:?}"),
        };
        let tail = baresip.shutdown();
        println!("tail: {tail:?}");
    }

    #[test]
    fn init_shutdown_round_trips() {
        let _guard = START_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let baresip = Baresip::start().expect("baresip should start");
        // Ready was consumed by start(); only Stopped may follow shutdown.
        assert_eq!(baresip.shutdown(), vec![Event::Stopped]);
    }

    /// Headless audio (sine source, wav-sink player) starts and stops like
    /// native: no audio hardware is touched, so CI hosts can run it.
    #[test]
    fn headless_audio_round_trips() {
        let _guard = START_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let wav = std::env::temp_dir().join(format!("baresip-sys-test-{}.wav", std::process::id()));
        let opts = StartOptions {
            audio: AudioMode::Headless,
            headless_out_wav: Some(wav.to_string_lossy().into_owned()),
            ..Default::default()
        };
        let phone = Baresip::start_with_options(opts).expect("headless baresip should start");
        assert_eq!(phone.shutdown(), vec![Event::Stopped]);
    }

    fn test_config() -> AccountConfig {
        AccountConfig {
            server: "sip.example.com".into(),
            username: "alice".into(),
            password: "secret".into(),
            ..Default::default()
        }
    }

    #[test]
    fn add_account_rejects_bad_input() {
        let _guard = START_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let baresip = Baresip::start().expect("baresip should start");
        let mut bad = test_config();
        bad.password = "a;b".into();
        assert_eq!(
            baresip.add_account(bad),
            Err(Error::InvalidInput),
            "semicolons must not leak into the account line"
        );
        // Nothing registered this id, and nothing could have: add failed.
        assert_eq!(
            baresip.remove_account(0),
            Err(Error::NoAccount),
            "nothing was added, so removal must fail"
        );
    }

    // --- multi-account -----------------------------------------------------

    fn variant_config(username: &str) -> AccountConfig {
        AccountConfig {
            username: username.into(),
            ..test_config()
        }
    }

    /// Every account gets its own dense id, addresses its own call verb,
    /// and removal is by id: the account that stays keeps dialling after
    /// the other is gone.
    #[test]
    fn two_accounts_are_addressed_by_dense_ids() {
        let _guard = START_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let phone = Baresip::start().expect("baresip should start");
        let alice = phone
            .add_account(variant_config("alice"))
            .expect("offline alloc should succeed");
        let bob = phone
            .add_account(variant_config("bob"))
            .expect("offline alloc should succeed");
        assert!(bob > alice, "ids minted densely, got {alice} then {bob}");

        assert_eq!(
            phone.remove_account(999),
            Err(Error::NoAccount),
            "an unknown id must not remove an account"
        );

        // Both accounts can place a call under their own id.
        let a = phone
            .place_call(alice, "sip:bob@192.0.2.1".into())
            .expect("dial from alice should start");
        let b = phone
            .place_call(bob, "sip:carol@192.0.2.1".into())
            .expect("dial from bob should start");
        assert!(b > a, "call ids are monotonic");

        // Removing one account leaves the other fully usable.
        phone.remove_account(alice).expect("remove should succeed");
        assert_eq!(
            phone.place_call(alice, "sip:bob@192.0.2.1".into()),
            Err(Error::NoAccount),
            "a removed account cannot place calls"
        );
        let c = phone
            .place_call(bob, "sip:carol@192.0.2.1".into())
            .expect("a surviving account keeps dialling");
        phone.hangup(c).expect("hangup by id should succeed");

        let tail = phone.shutdown();
        assert!(
            tail.contains(&Event::Stopped),
            "expected Stopped in tail, got {tail:?}"
        );
    }

    /// Unknown call ids are reported, not acted on: no engine call goes out
    /// for an id the engine never issued (or already forgot).
    #[test]
    fn call_actions_under_unknown_ids_do_nothing() {
        let _guard = START_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let phone = Baresip::start().expect("baresip should start");
        let ua = phone
            .add_account(variant_config("alice"))
            .expect("offline alloc should succeed");
        let _ = ua;
        assert_eq!(phone.answer(1), Err(Error::NoCall));
        assert_eq!(phone.hangup(1), Err(Error::NoCall));
        assert_eq!(phone.set_mute(1, true), Err(Error::NoCall));
        assert_eq!(phone.set_hold(1, true), Err(Error::NoCall));
        assert_eq!(phone.send_dtmf(1, '5'), Err(Error::NoCall));
        assert_eq!(phone.call_metrics(1), None, "no tracked call, no metrics");
    }

    /// Register events (the only flow a real engine produces offline) must
    /// arrive attributed: each account's attempt carries that account's
    /// UAId, so a two-line phone can tell whose registration failed.
    /// Ringing/progress keep their CallId-only shape from main — they speak
    /// about the call, not the account.
    #[test]
    fn registration_events_carry_the_owning_account() {
        let _guard = START_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let phone = Baresip::start().expect("baresip should start");
        let alice = phone
            .add_account(variant_config("alice"))
            .expect("offline alloc should succeed");
        let bob = phone
            .add_account(variant_config("bob"))
            .expect("offline alloc should succeed");
        assert_ne!(alice, bob);

        // Registration against the example domain cannot succeed online;
        // wait (bounded) for both accounts' own REGISTERING/REGISTER_FAIL.
        let deadline = Instant::now() + Duration::from_secs(10);
        let mut seen = (Vec::new(), Vec::new());
        while Instant::now() < deadline && !(seen.0.contains(&alice) && seen.1.contains(&bob)) {
            for ev in phone.poll_events() {
                match ev {
                    Event::Registering(ua)
                    | Event::Registered(ua)
                    | Event::RegisterFailed(ua, _) => {
                        if ua == alice && !seen.0.contains(&ua) {
                            seen.0.push(ua);
                        }
                        if ua == bob && !seen.1.contains(&ua) {
                            seen.1.push(ua);
                        }
                    }
                    _ => {}
                }
            }
            thread::sleep(Duration::from_millis(20));
        }
        assert!(
            seen.0.contains(&alice) && seen.1.contains(&bob),
            "both accounts must report their own attempts, got {seen:?}"
        );
        phone.shutdown();
    }

    /// The first REGISTERING is emitted synchronously inside
    /// `ua_register`, so it is already queued when `add_account` returns.
    /// It must be attributed: registering before the account is in the
    /// reverse map dropped it as unattributed (seen against Asterisk).
    #[test]
    fn the_first_registering_event_is_attributed() {
        let _guard = START_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let phone = Baresip::start().expect("baresip should start");
        let alice = phone
            .add_account(variant_config("alice"))
            .expect("offline alloc should succeed");
        let events = phone.poll_events();
        assert!(
            events.contains(&Event::Registering(alice)),
            "the first REGISTERING must carry its account, got {events:?}"
        );
        phone.shutdown();
    }

    // --- codecs ------------------------------------------------------------

    /// The preference goes into the account line as baresip's own
    /// `audio_codecs` parameter, in the order given — order is the whole
    /// point, and a param that reordered itself would be useless.
    #[test]
    fn the_codec_preference_is_written_in_order() {
        let line = account_line(&AccountConfig {
            codecs: vec!["pcmu/8000/1".into(), "pcma/8000/1".into()],
            ..test_config()
        })
        .expect("a clean preference should build a line");
        let line = line.to_str().unwrap();
        assert!(
            line.contains(";audio_codecs=pcmu/8000/1,pcma/8000/1"),
            "expected the codecs in order, got: {line}"
        );
    }

    /// No choice means no parameter at all, so the engine keeps its own order.
    /// Writing an empty `audio_codecs=` would disable every codec instead.
    #[test]
    fn no_codec_choice_writes_no_parameter() {
        let line = account_line(&test_config()).expect("a config with no codecs is fine");
        assert!(
            !line.to_str().unwrap().contains("audio_codecs"),
            "an untouched account must not carry a codec preference"
        );
    }

    /// A comma is the parameter's own separator, so a codec carrying one would
    /// silently become two. The other forbidden bytes come from the shared
    /// clean-field rule.
    #[test]
    fn a_codec_name_cannot_smuggle_a_separator() {
        for bad in [
            "pcmu,pcma",
            "pcmu;pcma",
            "pcma\"x",
            "op us",
            "opus/48000/2\n",
        ] {
            assert!(
                !codec_is_clean(bad),
                "{bad:?} must not pass the codec screen"
            );
            assert_eq!(
                account_line(&AccountConfig {
                    codecs: vec![bad.into()],
                    ..test_config()
                }),
                Err(Error::InvalidInput),
                "{bad:?} must be refused when building the line"
            );
        }
        assert!(codec_is_clean("opus/48000/2"));
        assert!(codec_is_clean("pcmu"));
        assert!(!codec_is_clean(""));
    }

    /// The id is the exact spelling baresip looks a codec up by. A bare name
    /// is not enough: `opus` is 48000/2, so `aucodec_find` with the parameter
    /// parser's 8000/1 defaults matches nothing and the entry is dropped.
    #[test]
    fn a_codec_id_carries_its_rate_and_channels() {
        let ac = AudioCodec {
            name: "opus".into(),
            srate: 48000,
            ch: 2,
        };
        assert_eq!(ac.id(), "opus/48000/2");
    }

    // What the *engine* reports is checked in `tests/codecs.rs`, not here:
    // baresip clears its codec list on every init while a static module's init
    // runs only on first load, so only the first engine start in a process has
    // codecs. A test binary of its own is the only place that holds.

    #[test]
    fn call_commands_need_an_account() {
        let _guard = START_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let baresip = Baresip::start().expect("baresip should start");
        assert_eq!(
            baresip.place_call(1, "sip:bob@example.com".into()),
            Err(Error::NoAccount)
        );
        assert_eq!(baresip.answer(1), Err(Error::NoCall));
    }

    #[test]
    fn mute_hold_dtmf_need_an_account() {
        let _guard = START_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let baresip = Baresip::start().expect("baresip should start");
        assert_eq!(baresip.set_mute(1, true), Err(Error::NoCall));
        assert_eq!(baresip.set_hold(1, true), Err(Error::NoCall));
        assert_eq!(baresip.send_dtmf(1, '5'), Err(Error::NoCall));
    }

    /// With an account but no call, nothing is tracked, so in-call
    /// controls by id report `NoCall` — there is no id to act on.
    #[test]
    fn in_call_controls_need_a_call() {
        let _guard = START_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let phone = Baresip::start().expect("baresip should start");
        phone
            .add_account(test_config())
            .expect("offline alloc should succeed");
        assert_eq!(
            phone.set_mute(1, true),
            Err(Error::NoCall),
            "no call tracked: nothing to mute"
        );
        assert_eq!(phone.set_hold(1, true), Err(Error::NoCall));
        assert_eq!(phone.send_dtmf(1, '5'), Err(Error::NoCall));
        assert_eq!(phone.call_metrics(1), None);
        let tail = phone.shutdown();
        assert!(
            tail.contains(&Event::Stopped),
            "expected Stopped in tail, got {tail:?}"
        );
    }

    /// Rebinding audio with no account and no call is a no-op success —
    /// the OS default the caller promoted still applies to the next call.
    #[test]
    fn reaudio_without_call_is_noop() {
        let _guard = START_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let phone = Baresip::start().expect("baresip should start");
        phone
            .reaudio(None, None)
            .expect("reaudio with no account must succeed");
        phone
            .reaudio(Some("no such device".into()), Some("no such device".into()))
            .expect("reaudio with no account must succeed (nothing to bind)");
        phone
            .add_account(test_config())
            .expect("offline alloc should succeed");
        phone
            .reaudio(None, None)
            .expect("reaudio with no call must succeed");
        let tail = phone.shutdown();
        assert!(
            tail.contains(&Event::Stopped),
            "expected Stopped in tail, got {tail:?}"
        );
    }

    /// Full lifecycle against an unroutable address: alloc, dial, hangup and
    /// remove must all succeed synchronously (media/signalling failures land
    /// in events, not in the command replies). 192.0.2.1 is TEST-NET-1, so
    /// no DNS or traffic is involved.
    #[test]
    fn account_and_call_lifecycle_offline() {
        let _guard = START_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let phone = Baresip::start().expect("baresip should start");
        phone
            .add_account(test_config())
            .expect("offline alloc should succeed");
        let ua = phone
            .add_account(test_config())
            .expect("offline alloc should succeed");
        let id = phone
            .place_call(ua, "sip:bob@192.0.2.1".into())
            .expect("dial should start");
        phone.hangup(id).expect("hangup should succeed");
        phone.remove_account(ua).expect("remove should succeed");
        let tail = phone.shutdown();
        assert!(
            tail.contains(&Event::Stopped),
            "expected Stopped in tail, got {tail:?}"
        );
        assert!(
            tail.contains(&Event::CallPlaced { ua, id }),
            "the dial must be reported under the account and id it returned, got {tail:?}"
        );
    }

    /// An account that opts into STUN must still add cleanly: the ice/stun/
    /// turn modules load before `ua_alloc` resolves `medianat=ice` (M2 task
    /// 3.5), so add must not fail and the account line must carry the
    /// medianat + stunserver params.
    #[test]
    fn account_with_stun_adds_cleanly() {
        let _guard = START_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let phone = Baresip::start().expect("baresip should start");
        let cfg = AccountConfig {
            stun_server: Some("stun1.l.google.com:19302".into()),
            ..test_config()
        };
        let ua = phone
            .add_account(cfg)
            .expect("stun account alloc should succeed");
        phone.remove_account(ua).expect("remove should succeed");
        let tail = phone.shutdown();
        assert!(
            tail.contains(&Event::Stopped),
            "expected Stopped in tail, got {tail:?}"
        );
    }

    /// The engine hands out monotonic ids, remembers which account each
    /// call belongs to, and forgets a call once baresip says it closed —
    /// the rules every call/forwarding decision above the FFI boundary
    /// relies on.
    #[test]
    fn pending_tracks_live_calls_by_id() {
        // Two real (but never dereferenced) addresses stand in for baresip's
        // handles: the list only ever compares them, as on the owner thread.
        let mut a = 0u8;
        let mut b = 0u8;
        let first = std::ptr::from_mut(&mut a).cast::<ffi::call>();
        let second = std::ptr::from_mut(&mut b).cast::<ffi::call>();
        let mut p = Pending::new();
        let id_a = p.insert(first, true, 1);
        let id_b = p.insert(second, true, 2);
        assert!(id_b > id_a, "ids must be monotonic");
        assert_eq!(
            p.id_for(first),
            Some(id_a),
            "a call handle resolves back to its id"
        );
        assert_eq!(p.call_for(id_b), Some(second));
        assert_eq!(p.rec_for(first).map(|t| t.ua), Some(1));
        assert_eq!(p.rec_for(second).map(|t| t.ua), Some(2));
        // Taking one account's calls returns their ids and leaves the
        // other line's alone (account removal reports those closes itself:
        // `ua_destroy` flushes the call objects without a close event).
        assert_eq!(p.take_ua(1), vec![id_a]);
        assert_eq!(p.call_for(id_a), None);
        assert_eq!(p.call_for(id_b), Some(second));
        assert_eq!(p.remove(second), Some(id_b));
        assert_eq!(p.call_for(id_b), None, "a forgotten call has no handle");
        assert_eq!(p.remove(second), None, "a repeated close is a no-op");
    }

    /// Commands that name a call by id report `NoCall` for an id the engine
    /// never issued (or already forgot), and a target that could break out of
    /// the `Contact` header is refused before anything goes on the wire.
    #[test]
    fn divert_and_reject_name_calls_by_id() {
        let _guard = START_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let baresip = Baresip::start().expect("baresip should start");
        assert_eq!(
            baresip.reject_busy(1),
            Err(Error::NoCall),
            "no call is live, so nothing can be rejected"
        );
        assert_eq!(
            baresip.divert(1, "sip:1002@pbx.example.com".into()),
            Err(Error::NoCall),
            "an unknown id must not be diverted"
        );
        assert_eq!(
            baresip.divert(1, "sip:1002@pbx\r\nContact: <sip:evil@x>".into()),
            Err(Error::InvalidInput),
            "a target must not smuggle headers"
        );
        assert_eq!(
            baresip.divert(1, String::new()),
            Err(Error::InvalidInput),
            "an empty target means no rule, not 'divert to nothing'"
        );
        assert_eq!(baresip.answer(1), Err(Error::NoCall));
    }

    /// The transfer commands name calls by id like divert/reject: an id the
    /// engine never issued is `NoCall` — checked before any signalling goes
    /// on the wire — and a REFER target that could break out of its header
    /// is refused outright.
    #[test]
    fn transfer_names_calls_by_id() {
        let _guard = START_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let baresip = Baresip::start().expect("baresip should start");
        assert_eq!(
            baresip.transfer(1, "sip:1002@pbx.example.com".into()),
            Err(Error::NoCall),
            "no call is live, so nothing can be transferred"
        );
        assert_eq!(
            baresip.transfer(1, "sip:1002@pbx\r\nReferred-By: <sip:evil@x>".into()),
            Err(Error::InvalidInput),
            "a target must not smuggle headers"
        );
        assert_eq!(
            baresip.transfer(1, String::new()),
            Err(Error::InvalidInput),
            "an empty target is not a transfer destination"
        );
        assert_eq!(
            baresip.transfer_complete(1, 2),
            Err(Error::NoCall),
            "an attended completion needs both calls to exist"
        );
        assert_eq!(
            baresip.transfer_cancel(1),
            Err(Error::NoCall),
            "there is no consultation call to cancel"
        );
    }

    /// The PIDF forms the presence publishers actually send; the RPID state
    /// wins over `<basic>` because a publisher saying "busy" means busy even
    /// when its basic tuple is still open.
    #[test]
    fn pidf_bodies_map_to_the_status_vocabulary() {
        assert_eq!(
            parse_pidf("<presence><tuple><status><basic>open</basic></status></tuple></presence>"),
            PresenceStatus::Available
        );
        assert_eq!(
            parse_pidf("<status><basic>open</basic><rpid:busy/></status>"),
            PresenceStatus::Busy
        );
        assert_eq!(
            parse_pidf("<status><basic>open</basic><rpid:on-the-phone/></status>"),
            PresenceStatus::OnPhone
        );
        assert_eq!(
            parse_pidf("<status><basic>open</basic><rpid:away/></status>"),
            PresenceStatus::Away
        );
        assert_eq!(
            parse_pidf("<status><basic>closed</basic></status>"),
            PresenceStatus::Offline
        );
        // No body (a 200 with nothing in it) and a body that is not PIDF:
        // both are "we know nothing", never a status.
        assert_eq!(parse_pidf(""), PresenceStatus::Unknown);
        assert_eq!(parse_pidf("  \r\n "), PresenceStatus::Unknown);
        assert_eq!(parse_pidf("<html>hello</html>"), PresenceStatus::Unknown);
    }

    /// RFC 3435 bodies: `new/total` is the unheard count, and a bare
    /// "no waiting" statement means zero — never a guess.
    #[test]
    fn message_summary_bodies_yield_the_unheard_count() {
        assert_eq!(
            parse_mwi_unheard(
                "Messages-Waiting: Yes\r\nMessage-Account: sip:200@x\r\n\
                 Voice-Message: 3/5 (1/1)\r\n"
            ),
            Some(3)
        );
        assert_eq!(
            parse_mwi_unheard("Messages-Waiting: Yes\r\nVoice-Message: 0/5 (0/0)\r\n"),
            Some(0),
            "a zero count follows the server: heard messages drop the chip"
        );
        assert_eq!(
            parse_mwi_unheard("Messages-Waiting: No\r\nVoice-Message: 0/5 (0/0)\r\n"),
            Some(0)
        );
        assert_eq!(
            parse_mwi_unheard("Messages-Waiting: No\r\n"),
            Some(0),
            "the bare waiting flag alone still clears the count"
        );
        assert_eq!(
            parse_mwi_unheard("Messages-Waiting: Yes\r\n"),
            None,
            "waiting without a count is not a number to show"
        );
        assert_eq!(parse_mwi_unheard(""), None);
    }

    /// The SUBSCRIBE request line must not carry injected headers.
    #[test]
    fn presence_targets_are_screened() {
        assert!(uri_is_clean("sip:1002@pbx.example.com"));
        assert!(!uri_is_clean("sip:1002@pbx\r\nReferred-By: <sip:e@x>"));
        assert!(!uri_is_clean("sip:1002@pbx\nX: y"));
        assert!(!uri_is_clean("sip:1002 @pbx"));
        assert!(!uri_is_clean(""));
    }

    /// One keypress is two `call_send_digit` calls: the digit, then the
    /// release. baresip's audio_send_digit only emits the RFC 4733 end
    /// packet (E=1) for KEYCODE_REL, and receivers register the digit on
    /// that end event — without the release the digit looks unsent.
    #[test]
    fn dtmf_key_sequence_is_press_then_key_release() {
        use crate::runtime::{dtmf_key_sequence, KEYCODE_REL};
        for d in ['0', '1', '9', '*', '#'] {
            let seq = dtmf_key_sequence(d).expect("a valid digit has a sequence");
            assert_eq!(
                seq,
                [d as c_char, KEYCODE_REL],
                "press then release for {d:?}, release is {KEYCODE_REL:#x}"
            );
        }
        for bad in ['a', 'A', ' ', '\n'] {
            assert_eq!(dtmf_key_sequence(bad), None, "not a DTMF key: {bad:?}");
        }
    }
}
