//! Internal engine seam (design.md Decision 3).
//!
//! The domain layer never calls `baresip-sys` directly. Everything the state
//! machines and use-case functions need from the engine goes through this
//! trait, which has exactly two implementations:
//!
//! - [`BaresipEngine`](crate::baresip::BaresipEngine) — production, wraps
//!   `baresip-sys`
//! - a fake in unit tests
//!
//! This module is hidden from the docs on purpose: it is a seam for test
//! fakes, not a public plugin API (YAGNI — there is exactly one engine). It
//! is still `pub` so the UI shell can construct a `Phone` with the real
//! engine.
//!
//! Multi-account design (multi-account-port design.md): the engine holds
//! many accounts keyed by a minted [`UAId`] and many calls keyed by a
//! minted [`CallId`]. Every account verb is UAId-addressed and every call
//! verb is CallId-addressed, so the `Phone` can drive several accounts and
//! several calls independently.

use crate::account::{AccountState, RegFailure};
use crate::call::{CallState, Consultation};
use crate::config::AccountConfig;

/// Engine-side identity of one account. Minted when an account is added;
/// the app echoes it back in every account-addressed verb and event. Never
/// compared to an AOR string — duplicate addresses across accounts would
/// make that a second failure mode.
pub type UAId = u64;

/// Engine-side identity of one call: a monotonic u64, never the peer URI,
/// so a redial to the same address still gets a fresh id. Call actions
/// address a call by this token.
pub type CallId = u64;

/// Failure to perform an engine operation.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum EngineError {
    /// The engine reported an error; the string is a human-readable reason.
    Failed(String),
    /// A command names an account the engine does not have.
    NoAccount,
    /// The operation names a call the engine does not have (or that already
    /// ended).
    NoActiveCall,
}

impl std::fmt::Display for EngineError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            EngineError::Failed(reason) => write!(f, "engine error: {reason}"),
            EngineError::NoAccount => write!(f, "no such account"),
            EngineError::NoActiveCall => write!(f, "no such call"),
        }
    }
}

impl std::error::Error for EngineError {}

/// One account as the UI needs it in a snapshot.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AccountStatus {
    /// Engine handle.
    pub id: UAId,
    /// Account AOR / address (`sip:user@server`).
    pub address: String,
    /// Registration state.
    pub state: AccountState,
    /// Account configuration in use (password scrubbing is the UI's job).
    pub config: AccountConfig,
}

/// One call as the UI needs it in a snapshot.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CallStatus {
    /// Engine call identity (echoed back to call verbs).
    pub id: CallId,
    /// Engine handle of the account the call belongs to.
    pub account_id: UAId,
    /// AOR of that account, for display.
    pub account_address: String,
    /// Peer URI (caller for incoming, callee for outgoing).
    pub peer: String,
    /// Call state.
    pub state: CallState,
    /// Whether the microphone is muted.
    pub muted: bool,
    /// The attached-transfer consultation attached to this call, if any.
    pub consultation: Option<Consultation>,
}

/// A snapshot of everything the UI needs to render, after a poll tick.
///
/// The core emits one of these whenever account or call state changes, so
/// the UI can render several accounts and calls at once (multi-account-port
/// design.md).
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct StateSnapshot {
    /// Every tracked account with its registration state.
    pub accounts: Vec<AccountStatus>,
    /// Every live call, plus calls that ended since the previous poll. An
    /// ended row is present for exactly one snapshot so the shells can show
    /// its reason and post a missed-call alert; it is never in the live maps.
    pub calls: Vec<CallStatus>,
    /// Unheard voicemail messages, as the server's `message-summary`
    /// notifications last reported (presence-mwi spec). Zero draws no chip;
    /// the value is never guessed locally. Engine-global: baresip reports
    /// the count per line, but its notification is not attributed to an
    /// account, so with several lines registered this is the last count
    /// heard on any of them.
    pub voicemail_unheard: u32,
}

/// One user-visible event emitted by a poll tick.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PhoneEvent {
    /// Account or call state changed; re-render from the snapshot.
    Snapshot(Box<StateSnapshot>),
    /// Registration failed for the named account; the UI should show the
    /// reason.
    RegistrationFailed {
        /// The account whose registration failed.
        ua: UAId,
        /// Why, classified (auth vs unreachable).
        failure: RegFailure,
    },
    /// An incoming call is ringing on the named account; alert the user.
    IncomingCall {
        /// Account the call arrived on.
        ua: UAId,
        /// The call, for `answer`/`reject`.
        call: CallId,
        /// Caller URI.
        peer: String,
    },
    /// A call ended (remote hangup, missed, failed, local); the UI should
    /// close the call view and maybe notify. Beside the identity it carries
    /// the facts a shell would otherwise reconstruct from snapshots: why it
    /// ended, which way it ran, whether it connected, and its core-recorded
    /// start and duration (ticket #40, expand step — shells still read the
    /// snapshot row until the follow-up consumes these).
    CallEnded {
        /// Account the call belonged to.
        ua: UAId,
        /// The call that ended.
        call: CallId,
        /// Peer URI.
        peer: String,
        /// Why the call ended, as the machine classified it.
        end: crate::call::CallEnd,
        /// Origin direction of the call.
        direction: crate::call::CallDirection,
        /// Whether the call reached Active/Held before it ended.
        connected: bool,
        /// When the call started ringing/dialing: ISO 8601 UTC, Z-suffixed
        /// (the history row's format, so shells read one spelling).
        started_at: String,
        /// Seconds from `started_at` to the end, as the core measured them;
        /// `None` only when the wall clock moved backwards past the start.
        duration_secs: Option<i64>,
    },
    /// A call was logged to history; the UI should refresh recents.
    CallLogged,
    /// Transient one-off message; the UI should show it as a banner.
    Notice(String),
    /// A watched contact's presence changed (presence-mwi spec). `contact_id`
    /// is resolved from the subscribed URI; an update for a URI that matches
    /// no contact is dropped rather than guessed at.
    PresenceStatus {
        /// The contact whose status this is.
        contact_id: i64,
        /// The new status.
        status: PresenceStatus,
    },
}

/// One audio device as the UI picker needs it (M4 5.4) — a re-export of the
/// engine's own record rather than a mirror: the fields are what the engine
/// reports, and a second struct here would be one more place for them to be
/// renamed without the window noticing.
pub use crate::baresip::AudioDevice;

/// Live quality for a call, as the engine reports it — a re-export of the
/// engine's own record for the same reason.
pub use crate::baresip::CallMetrics;

/// One audio codec as the codec card needs it — likewise a re-export.
pub use crate::baresip::AudioCodec;

/// What [`Engine::register_account`] did with the account handle.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RegisterOutcome {
    /// Registration is already running under the same handle — the first
    /// call after `add_account` (baresip registers on `ua_alloc`), so
    /// nothing was torn down and the caller keeps its bookkeeping as is.
    AlreadyRegistering,
    /// The engine rebuilt the account under a fresh handle (a retry is a
    /// fresh REGISTER; baresip has no per-UA re-register): every later
    /// verb and event uses this handle instead of the old one, and the
    /// caller must remap its bookkeeping to it.
    RebuiltWithNewHandle(UAId),
}

/// Internal engine seam. Implemented by the baresip adapter and by test
/// fakes. Not a public plugin API.
pub trait Engine: Send {
    /// Start the engine with the given options. Returns once it is ready.
    fn start(&mut self, options: EngineOptions) -> Result<(), EngineError>;

    /// Stop the engine and release resources.
    fn stop(&mut self);

    /// Add an account and start its registration. The returned [`UAId`]
    /// addresses every later verb for this account; registration progress
    /// arrives as events.
    fn add_account(&self, config: &AccountConfig) -> Result<UAId, EngineError>;

    /// Deregister the account and tear it down. The UA is destroyed here —
    /// never unregister-then-remove in two steps (see the adapter notes for
    /// why). The id is dead afterwards.
    fn remove_account(&self, id: UAId) -> Result<(), EngineError>;

    /// (Re-)start registration for an already-added account (the retry
    /// path), reporting what happened to the handle (see
    /// [`RegisterOutcome`]).
    fn register_account(
        &self,
        id: UAId,
        config: &AccountConfig,
    ) -> Result<RegisterOutcome, EngineError>;

    /// Place an outgoing call from the named account; returns the new
    /// call's id.
    fn place_call(&self, id: UAId, dest: &str) -> Result<CallId, EngineError>;

    /// Answer the ringing call.
    fn answer(&self, call: CallId) -> Result<(), EngineError>;

    /// Hang up the call (or decline a ringing one).
    fn hangup(&self, call: CallId) -> Result<(), EngineError>;

    /// Mute (`true`) / unmute (`false`) the call's microphone.
    fn set_mute(&self, call: CallId, muted: bool) -> Result<(), EngineError>;

    /// Hold (`true`) / resume (`false`) the call.
    fn set_hold(&self, call: CallId, hold: bool) -> Result<(), EngineError>;

    /// Send one DTMF digit (RFC 4733 telephone-event) on the call.
    fn send_dtmf(&self, call: CallId, digit: char) -> Result<(), EngineError>;

    /// Redirect one ringing call to `target` with a `302 Moved
    /// Temporarily` (call-forwarding spec).
    fn divert(&self, call: CallId, target: &str) -> Result<(), EngineError>;

    /// Reject one ringing call with `486 Busy Here`, leaving every other
    /// call untouched.
    fn reject_busy(&self, call: CallId) -> Result<(), EngineError>;

    /// Blind-transfer the named call: send a REFER on that call's dialog
    /// naming `target`.
    fn transfer(&self, call: CallId, target: &str) -> Result<(), EngineError>;

    /// Complete an attached transfer: `call`'s peer is connected to
    /// `source`'s peer (the consultation call) via a REFER/Replaces.
    fn transfer_complete(&self, call: CallId, source: CallId) -> Result<(), EngineError>;

    /// Hang up one specific call by id — the consultation call of an
    /// attached transfer.
    fn transfer_cancel(&self, call: CallId) -> Result<(), EngineError>;

    /// Watch one contact's presence (presence-mwi spec), by SIP URI.
    ///
    /// Default: unsupported but harmless — a stub engine that never reports
    /// [`EngineEvent::Presence`] has nothing to subscribe to, and a contact
    /// list that shows no status is the spec's state for an unwatched
    /// contact. The production adapter overrides it.
    fn subscribe_presence(&self, _target: &str) -> Result<(), EngineError> {
        Ok(())
    }

    /// List audio devices for the picker.
    fn audio_devices(&self) -> Vec<AudioDevice>;

    /// List the audio codecs this build registered, in the engine's own
    /// preference order.
    ///
    /// Defaults to none: an engine with no codec registry — every test fake —
    /// has nothing to report. An empty list from the real engine means the
    /// modules never registered, so the codec card shows nothing rather than
    /// inventing a list.
    fn audio_codecs(&self) -> Vec<AudioCodec> {
        Vec::new()
    }

    /// Live quality for the call `call` names, or `None` when it is not live.
    ///
    /// Defaults to `None`: an engine that keeps no stream counters — every
    /// test fake — has nothing to report, and the diagnostics panel shows
    /// nothing rather than a row of zeroes that reads like a perfect call.
    fn call_metrics(&self, _call: CallId) -> Option<CallMetrics> {
        None
    }

    /// Route calls to the named devices by promoting them to the OS default
    /// input/output (the engine's audio backend follows the system
    /// default). `None` restores the OS default for that direction.
    fn set_call_audio(&self, input: Option<&str>, output: Option<&str>) -> Result<(), EngineError>;

    /// Drain the events observed so far. Engine events are then translated
    /// by the [`crate::phone::Phone`] into state machine inputs.
    fn poll_events(&self) -> Vec<EngineEvent>;
}

/// Engine configuration — the engine's own startup options, re-exported
/// like [`CallMetrics`] so the seam and the adapter cannot drift apart.
pub use crate::baresip::EngineOptions;

/// Address family for SIP signalling and media — the engine's own enum.
pub use crate::baresip::NetAf;

/// Audio backend — the engine's own enum.
pub use crate::baresip::AudioMode;

/// A contact's presence, as the engine reports it (presence-mwi spec) — the
/// engine's own vocabulary, re-exported so the shells map one enum end to
/// end.
pub use crate::baresip::PresenceStatus;

/// Engine events, translated from baresip's events by the adapter.
///
/// Registration events carry the account they belong to (the engine tags
/// them; multi-account-port); call events carry the call id they belong to.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum EngineEvent {
    /// Registration attempt in progress for the account.
    Registering(UAId),
    /// The account registered.
    Registered(UAId),
    /// Registration failed for the account; the reason is classified
    /// (auth vs unreachable).
    RegisterFailed(UAId, RegFailure),
    /// Incoming call ringing on the account. `id` names this call for
    /// every later event about it and for `answer`/`reject`, so a second
    /// INVITE can be told apart from a call already up.
    IncomingCall {
        /// Account the call arrived on.
        ua: UAId,
        /// Engine-assigned call identity.
        id: CallId,
        /// Caller URI.
        peer: String,
    },
    /// A provisional response arrived for the named call: either a 180
    /// Ringing without SDP (the far end is ringing) or a 180-without-SDP
    /// style response. The engine does not distinguish; the id says which
    /// call.
    CallRinging {
        /// Engine-assigned call identity.
        id: CallId,
    },
    /// Progress on the named call (a 18x with SDP, or progress): see the
    /// engine's docs for the exact split.
    CallProgress {
        /// Engine-assigned call identity.
        id: CallId,
    },
    /// The named call is up with two-way audio.
    CallEstablished {
        /// Engine-assigned call identity.
        id: CallId,
    },
    /// The named call ended (remote hangup, missed, failed, local); the
    /// string is the engine's reason text.
    CallClosed {
        /// Engine-assigned call identity.
        id: CallId,
        /// The engine's reason text.
        reason: String,
    },
    /// The peer redirected the named call (3xx) — see the engine's docs.
    CallRedirected {
        /// Engine-assigned call identity.
        id: CallId,
        /// The redirect target URI.
        target: String,
    },
    /// The REFER sent for the named call was refused or the transfer
    /// failed; the call stays up.
    TransferFailed {
        /// Engine-assigned call identity.
        id: CallId,
        /// The engine's reason text.
        reason: String,
    },
    /// A background audio-device rebind failed; the call is unaffected.
    AudioFailed(String),
    /// A contact's presence changed (presence-mwi spec).
    Presence {
        /// The URI the app subscribed to.
        target: String,
        /// What the server reported.
        status: PresenceStatus,
    },
    /// A voicemail count moved (presence-mwi spec).
    MwiUpdate {
        /// Unheard voice messages.
        unheard: u32,
    },
}
