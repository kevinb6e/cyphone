//! UI-facing data model: everything that crosses the IPC boundary.
//!
//! The webview never sees core types directly. Snapshot/event payloads are
//! mapped onto these serializable DTOs here, which guarantees two things:
//!
//! - the password can never leak into the frontend (the account config is
//!   reduced to a `has_account` flag plus the field-level form DTOs, which
//!   are served without the password);
//! - the frontend sees one stable JSON shape regardless of core refactors.

use serde::Serialize;

use softphone_core::account::{AccountState, RegFailure};
use softphone_core::call::{CallEnd, CallState};
use softphone_core::{
    engine::{AccountStatus, CallStatus, StateSnapshot},
    AudioCodec, AudioDevice, PhoneEvent,
};

/// Registration state for display, per the sip-account spec.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase", tag = "kind")]
pub enum AccountDto {
    Unregistered,
    Registering,
    Registered,
    /// `code` is a stable identifier for *why*, not a sentence: the window
    /// turns it into a phrase from its own table, in the language the user
    /// chose. The core's `RegFailure::reason()` is English prose and this
    /// shell is not the only thing that reads it, so it is not used here.
    Failed {
        code: &'static str,
    },
}

impl From<AccountState> for AccountDto {
    fn from(s: AccountState) -> Self {
        match s {
            AccountState::Unregistered => AccountDto::Unregistered,
            AccountState::Registering => AccountDto::Registering,
            AccountState::Registered => AccountDto::Registered,
            AccountState::Failed(kind) => AccountDto::Failed {
                code: match kind {
                    RegFailure::Authentication => "authentication",
                    RegFailure::Unreachable => "unreachable",
                },
            },
        }
    }
}

/// Why a call ended, for the call view and notifications.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase", tag = "kind")]
pub enum EndDto {
    Local,
    Missed,
    Remote {
        reason: String,
    },
    Failed {
        reason: String,
        class: String,
        code: Option<u16>,
        cause: Option<u8>,
    },
}

impl From<&CallEnd> for EndDto {
    fn from(e: &CallEnd) -> Self {
        match e {
            CallEnd::Local => EndDto::Local,
            CallEnd::Missed => EndDto::Missed,
            CallEnd::Remote(reason) => EndDto::Remote {
                reason: reason.clone(),
            },
            CallEnd::Failed(failure) => EndDto::Failed {
                reason: failure.text.clone(),
                class: failure.class.as_str().to_string(),
                code: failure.code,
                cause: failure.cause,
            },
        }
    }
}

/// Call state for display, per the call-control spec.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase", tag = "kind")]
pub enum CallStateDto {
    Idle,
    /// `ringing` is the far-end-ringing marker: the server answered the
    /// outgoing INVITE with `180 Ringing`, which is what the shell keys the
    /// local ringback tone on.
    Outgoing {
        /// The far end reported ringing.
        ringing: bool,
    },
    Incoming,
    Active,
    Held,
    Ended {
        end: EndDto,
    },
}

impl From<&CallState> for CallStateDto {
    fn from(s: &CallState) -> Self {
        match s {
            CallState::Idle => CallStateDto::Idle,
            CallState::Outgoing { ringing, .. } => CallStateDto::Outgoing { ringing: *ringing },
            CallState::Incoming => CallStateDto::Incoming,
            CallState::Active => CallStateDto::Active,
            CallState::Held => CallStateDto::Held,
            CallState::Ended(end) => CallStateDto::Ended {
                end: EndDto::from(end),
            },
        }
    }
}

/// One audio codec this build registered, for the codec card
/// (codec-preference spec). `id` is the engine's spelling and the identity
/// the card orders and saves.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CodecDto {
    pub id: String,
    pub name: String,
    pub srate: u32,
    pub ch: u8,
}

impl From<&AudioCodec> for CodecDto {
    fn from(c: &AudioCodec) -> Self {
        Self {
            id: c.id(),
            name: c.name.clone(),
            srate: c.srate,
            ch: c.ch,
        }
    }
}

/// One audio device for the picker (5.4). Names are the picker identity.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AudioDeviceDto {
    pub name: String,
    pub has_input: bool,
    pub has_output: bool,
    pub is_default_input: bool,
    pub is_default_output: bool,
}

impl From<&AudioDevice> for AudioDeviceDto {
    fn from(d: &AudioDevice) -> Self {
        Self {
            name: d.name.clone(),
            has_input: d.has_input,
            has_output: d.has_output,
            is_default_input: d.is_default_input,
            is_default_output: d.is_default_output,
        }
    }
}

/// One history row for the Recents tab.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RecentCallDto {
    pub id: i64,
    pub peer: String,
    pub direction: String,
    pub started_at: String,
    pub duration_secs: Option<i64>,
    pub contact_name: Option<String>,
    /// Owning account's AOR (multi-account attribution). `None` for rows
    /// written before per-line attribution existed.
    pub account_address: Option<String>,
    /// Failure class of a call that never connected. `None` otherwise and
    /// for rows written before the column existed.
    pub failure_class: Option<String>,
    /// SIP status code of the failure, when the close carried one.
    pub failure_code: Option<u16>,
    /// The close text as the engine reported it; shown for class "other".
    pub failure_reason: Option<String>,
}

impl From<&softphone_core::history::RecentCall> for RecentCallDto {
    fn from(r: &softphone_core::history::RecentCall) -> Self {
        let direction = match r.direction {
            softphone_core::history::Direction::Outgoing => "outgoing",
            softphone_core::history::Direction::Incoming => "incoming",
            softphone_core::history::Direction::Missed => "missed",
        };
        Self {
            id: r.id,
            peer: r.peer.clone(),
            direction: direction.into(),
            started_at: r.started_at.clone(),
            duration_secs: r.duration_secs,
            contact_name: r.contact_name.clone(),
            account_address: r.account_address.clone(),
            failure_class: r.failure_class.clone(),
            failure_code: r.failure_code,
            failure_reason: r.failure_reason.clone(),
        }
    }
}

/// One contact row for the Contacts tab.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ContactDto {
    pub id: i64,
    pub name: String,
    pub number: String,
    pub favorite: bool,
}

impl From<&softphone_core::Contact> for ContactDto {
    fn from(c: &softphone_core::Contact) -> Self {
        Self {
            id: c.id,
            name: c.name.clone(),
            number: c.number.clone(),
            favorite: c.favorite,
        }
    }
}

/// Live quality for the call that is up.
///
/// Pushed rather than polled: a snapshot is only emitted when state *changes*,
/// and a call that is simply going well does not change — so a panel reading a
/// snapshot would show the first second of the call forever.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CallMetricsDto {
    pub tx_codec: Option<String>,
    pub rx_codec: Option<String>,
    pub secure: bool,
    pub rx_packets: u32,
    pub tx_packets: u32,
    pub rx_errors: u32,
    pub tx_errors: u32,
    pub rx_bitrate: u32,
    pub tx_bitrate: u32,
    pub jbuf_lost: u32,
    pub jbuf_late: u32,
    pub jbuf_oos: u32,
    pub jbuf_duplicates: u32,
}

impl From<&softphone_core::CallMetrics> for CallMetricsDto {
    fn from(m: &softphone_core::CallMetrics) -> Self {
        Self {
            tx_codec: m.tx_codec.clone(),
            rx_codec: m.rx_codec.clone(),
            secure: m.secure,
            rx_packets: m.rx_packets,
            tx_packets: m.tx_packets,
            rx_errors: m.rx_errors,
            tx_errors: m.tx_errors,
            rx_bitrate: m.rx_bitrate,
            tx_bitrate: m.tx_bitrate,
            jbuf_lost: m.jbuf_lost,
            jbuf_late: m.jbuf_late,
            jbuf_oos: m.jbuf_oos,
            jbuf_duplicates: m.jbuf_duplicates,
        }
    }
}

/// One account as the UI renders it: engine id (echoed back into the
/// id-addressed verbs), AOR, registration state (multi-account port).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AccountStatusDto {
    pub id: String,
    /// Account AOR / address (`sip:user@server`).
    pub address: String,
    pub state: AccountDto,
}

impl From<&AccountStatus> for AccountStatusDto {
    fn from(a: &AccountStatus) -> Self {
        Self {
            id: a.id.to_string(),
            address: a.address.clone(),
            state: AccountDto::from(a.state),
        }
    }
}

/// One stored account for the Settings list. The id is the stable persisted
/// UUID; `ua` is the current engine handle when this row owns the tracked
/// AOR. Disabled and untracked accounts stay visible as `unregistered`; a
/// later enabled duplicate stays visible as `failed` with code `duplicate`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AccountListItemDto {
    pub id: String,
    pub server: String,
    pub username: String,
    pub display_name: Option<String>,
    pub transport: String,
    pub stun_server: Option<String>,
    pub codecs: Vec<String>,
    pub has_password: bool,
    pub forwarding: softphone_core::config::Forwarding,
    pub position: Option<u32>,
    pub enabled: bool,
    pub address: String,
    pub state: AccountDto,
    pub ua: Option<String>,
}

/// One consultation leg of an attended transfer, as the UI reads it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct UiConsultation {
    /// Peer URI being consulted.
    pub peer: String,
    /// The consultation target answered.
    pub answered: bool,
}

/// One call as the UI renders it. `id` (decimal string) addresses every
/// call-addressed verb; `account_id` names the owning account (multi-account
/// port). A just-ended row stays for one snapshot so the window can show its
/// reason and the shell can post a missed-call alert.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CallDto {
    pub id: String,
    /// Owning account's engine handle, as a decimal string.
    pub account_id: String,
    /// Owning account's AOR, for display.
    pub account_address: String,
    /// Peer URI (caller for incoming, callee for outgoing).
    pub peer: String,
    pub state: CallStateDto,
    pub muted: bool,
    /// Whether the call is on hold (`state` is `held`). Carried as its own
    /// flag because the UI keys the hold chrome off it, not the state tag.
    pub held: bool,
    /// The attended-transfer consultation on this call, while one is up.
    /// `answered` gates the completion button (call-transfer spec
    /// completes only after the consultation call is answered).
    pub consultation: Option<UiConsultation>,
}

impl From<&CallStatus> for CallDto {
    fn from(c: &CallStatus) -> Self {
        Self {
            id: c.id.to_string(),
            account_id: c.account_id.to_string(),
            account_address: c.account_address.clone(),
            peer: c.peer.clone(),
            held: matches!(c.state, CallState::Held),
            state: CallStateDto::from(&c.state),
            muted: c.muted,
            consultation: c.consultation.as_ref().map(|x| UiConsultation {
                peer: x.peer().to_string(),
                answered: x.answered(),
            }),
        }
    }
}

/// Everything the UI renders after a poll tick. Deliberately excludes the
/// account password. Plural shape (multi-account port): every tracked
/// account and every call that is live or ended since the previous poll,
/// each with its id — no singular `account`/`call`/`peer`/`muted`/`has_account`
/// fields.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct UiSnapshot {
    pub accounts: Vec<AccountStatusDto>,
    pub calls: Vec<CallDto>,
    /// Unheard voicemail messages, from the server's message-summary
    /// (presence-mwi spec). Zero draws no chip.
    pub voicemail_unheard: u32,
}

pub fn to_ui_snapshot(s: &StateSnapshot) -> UiSnapshot {
    UiSnapshot {
        accounts: s.accounts.iter().map(AccountStatusDto::from).collect(),
        calls: s.calls.iter().map(CallDto::from).collect(),
        voicemail_unheard: s.voicemail_unheard,
    }
}

/// One event streamed from the core to the webview.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase", tag = "kind")]
pub enum UiEvent {
    /// State changed; re-render from the snapshot.
    Snapshot { state: UiSnapshot },
    /// An incoming call is ringing. `caller` is the person who is calling, as
    /// a person reads them — the contact name when the book has one, else the
    /// number. `to_ui_event` leaves it empty: the mapping is pure and the
    /// contact book lives on the owner thread, which fills it in.
    IncomingCall {
        /// The ringing call; matches `CallDto::id`, so the window can focus
        /// this exact call from the event. The core event already carries
        /// it; the mapping used to drop it.
        call: String,
        peer: String,
        caller: String,
    },
    /// A call was logged to history; the UI should refresh recents.
    CallLogged,
    /// One call's live measurement. `call` matches `CallDto::id`, so the
    /// panel and journal can keep simultaneous calls' readings separate.
    /// Sent about once a second while a call is working.
    CallMetrics {
        call: String,
        metrics: CallMetricsDto,
    },
    /// Transient one-off message (banner). `code` names a phrase in the
    /// window's table and `detail` is text the shell did not write — an
    /// engine message, a file error — passed through as it arrived.
    Notice {
        code: Option<String>,
        detail: Option<String>,
    },
    /// A watched contact's presence changed (presence-mwi spec). The window
    /// repaints its list from this; an unknown id is its problem to drop.
    PresenceStatus { contact_id: i64, status: String },
    /// A registration failed. Forwarded (ticket #40) instead of dropped so
    /// the host can react per event; the window still reads the account
    /// state from the snapshot. `code` is the account DTO's stable code
    /// (`"authentication"` / `"unreachable"`), not the core's English reason.
    RegistrationFailed {
        /// The account whose registration failed (decimal handle).
        ua: String,
        code: &'static str,
    },
    /// A call ended, carrying the facts the host used to reconstruct from
    /// snapshots (ticket #40, expand step — the host's bookkeeping still
    /// drives the journal/alerts until the follow-up consumes these).
    CallEnded {
        /// The account the call belonged to (decimal handle).
        ua: String,
        /// The call that ended; matches `CallDto::id`.
        call: String,
        peer: String,
        /// The caller as a person reads them, like `IncomingCall.caller`:
        /// a missed-call alert names the contact, and the ended event is
        /// the only place left that knows it once the call is gone.
        /// `to_ui_event` leaves it empty; the owner thread fills it in.
        caller: String,
        /// Why the call ended, as the machine classified it.
        end: EndDto,
        /// Origin direction: `"outgoing"` or `"incoming"`.
        direction: String,
        /// Whether the call reached Active/Held before it ended.
        connected: bool,
        /// When the call started ringing/dialing: ISO 8601 UTC, Z-suffixed.
        #[serde(rename = "startedAt")]
        started_at: String,
        /// Seconds from `started_at` to the end; `null` only when the wall
        /// clock moved backwards past the start.
        #[serde(rename = "durationSecs")]
        duration_secs: Option<i64>,
    },
}

/// The phrases the shell draws for itself: the tray and its menu, and the
/// titles and bodies of OS notifications.
///
/// The window owns the string table, so it hands these over on startup and on
/// every language change rather than letting the shell keep a second copy of a
/// subset of it (app-i18n spec). Until they arrive the shell says nothing
/// rather than something in the wrong language.
#[derive(Debug, Clone, Default, PartialEq, Eq, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ShellStrings {
    pub tray_registered: String,
    pub tray_ringing: String,
    pub tray_unregistered: String,
    pub menu_show: String,
    pub menu_quit: String,
    pub alert_incoming: String,
    pub alert_missed: String,
    pub alert_unknown: String,
}

/// An error crossing from a command to the window.
///
/// `code` names a phrase in the window's table; `detail` is text the shell did
/// not write — the engine's, the filesystem's, SQLite's — shown as it arrived.
/// A failure that is entirely someone else's has no code at all, and the window
/// shows the detail alone.
///
/// The split exists because a SIP client's failures come from four layers and
/// only one of them is ours. Composing them into a sentence in Rust is what
/// produced English errors in a French window; the code is the half we can
/// translate and the detail is the half we cannot.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct UiError {
    pub code: Option<String>,
    pub detail: Option<String>,
}

impl UiError {
    /// Our own words, with whatever the layer below said appended to them.
    pub fn new(code: &str, detail: impl Into<String>) -> Self {
        Self {
            code: Some(code.into()),
            detail: Some(detail.into()),
        }
    }

    /// Our own words, when there is nothing below to quote.
    pub fn plain(code: &str) -> Self {
        Self {
            code: Some(code.into()),
            detail: None,
        }
    }

    /// Somebody else's words, passed through untouched.
    pub fn passthrough(detail: impl Into<String>) -> Self {
        Self {
            code: None,
            detail: Some(detail.into()),
        }
    }
}

/// So `?` carries a core error, an IO error or a SQLite one straight out to the
/// window without a spelling out of what it said.
impl From<String> for UiError {
    fn from(detail: String) -> Self {
        Self::passthrough(detail)
    }
}

pub fn to_ui_event(ev: PhoneEvent) -> Option<UiEvent> {
    match ev {
        PhoneEvent::Snapshot(s) => Some(UiEvent::Snapshot {
            state: to_ui_snapshot(&s),
        }),
        PhoneEvent::IncomingCall { call, peer, .. } => Some(UiEvent::IncomingCall {
            call: call.to_string(),
            peer,
            caller: String::new(),
        }),
        // The engine's own words, with no phrase of ours in them: the shell
        // passes them through rather than inventing a cause it was not told.
        PhoneEvent::Notice(text) => Some(UiEvent::Notice {
            code: None,
            detail: Some(text),
        }),
        PhoneEvent::CallLogged => Some(UiEvent::CallLogged),
        PhoneEvent::PresenceStatus { contact_id, status } => Some(UiEvent::PresenceStatus {
            contact_id,
            status: status.as_str().to_string(),
        }),
        // Forwarded rather than dropped (ticket #40): the host is the
        // consumer; the window renders account state and call rows from the
        // snapshot, unchanged. The failure `code` matches the account DTO's
        // stable codes, so both surfaces name the failure the same way.
        PhoneEvent::RegistrationFailed { ua, failure } => Some(UiEvent::RegistrationFailed {
            ua: ua.to_string(),
            code: match failure {
                RegFailure::Authentication => "authentication",
                RegFailure::Unreachable => "unreachable",
            },
        }),
        PhoneEvent::CallEnded {
            ua,
            call,
            peer,
            end,
            direction,
            connected,
            started_at,
            duration_secs,
        } => Some(UiEvent::CallEnded {
            ua: ua.to_string(),
            call: call.to_string(),
            peer,
            caller: String::new(),
            end: EndDto::from(&end),
            direction: direction.as_str().to_string(),
            connected,
            started_at,
            duration_secs,
        }),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use softphone_core::call::CallDirection;

    /// Ticket #40: registration failures are forwarded by this mapping
    /// (expand step) instead of dropped — the host consumes the event,
    /// the window still renders the account state as before.
    #[test]
    fn registration_failure_is_forwarded_not_dropped() {
        let ev = to_ui_event(PhoneEvent::RegistrationFailed {
            ua: 7,
            failure: RegFailure::Authentication,
        })
        .expect("registration failure must be forwarded");
        match &ev {
            UiEvent::RegistrationFailed { ua, code } => {
                assert_eq!(ua, "7");
                assert_eq!(*code, "authentication");
            }
            other => panic!("expected RegistrationFailed, got {other:?}"),
        }
        let json = serde_json::to_string(&ev).unwrap();
        assert!(
            json.contains("\"kind\":\"registrationFailed\""),
            "got {json}"
        );

        let ev = to_ui_event(PhoneEvent::RegistrationFailed {
            ua: 7,
            failure: RegFailure::Unreachable,
        })
        .expect("registration failure must be forwarded");
        match &ev {
            UiEvent::RegistrationFailed { code, .. } => assert_eq!(*code, "unreachable"),
            other => panic!("expected RegistrationFailed, got {other:?}"),
        }
    }

    /// Ticket #46 review: the mapping forwards the incoming call's id (the
    /// core event already carries it), so the window can focus that exact
    /// call from the event instead of adopting whichever live row a later
    /// snapshot happens to list first. Snapshot reconciliation stays as
    /// the fallback for a missed event.
    #[test]
    fn incoming_call_id_is_forwarded() {
        let ev = to_ui_event(PhoneEvent::IncomingCall {
            ua: 7,
            call: 42,
            peer: "sip:carol@example.com".into(),
        })
        .expect("an incoming call must be forwarded");
        match &ev {
            UiEvent::IncomingCall { call, peer, .. } => {
                assert_eq!(call, "42");
                assert_eq!(peer, "sip:carol@example.com");
            }
            other => panic!("expected IncomingCall, got {other:?}"),
        }
        let json = serde_json::to_string(&ev).unwrap();
        assert!(json.contains("\"call\":\"42\""), "got {json}");
    }

    /// Ticket #40: a `CallEnded` forwards the facts the shells used to
    /// reconstruct (end reason, direction, connected, start, duration),
    /// per call — two simultaneous calls on two lines keep their own.
    #[test]
    fn call_ended_facts_are_forwarded_per_call() {
        let outgoing = to_ui_event(PhoneEvent::CallEnded {
            ua: 1,
            call: 11,
            peer: "sip:bob@example.com".into(),
            end: CallEnd::Remote("Call terminated".into()),
            direction: CallDirection::Outgoing,
            connected: true,
            started_at: "2026-12-19T01:00:00Z".into(),
            duration_secs: Some(42),
        })
        .expect("call ended must be forwarded");
        let incoming = to_ui_event(PhoneEvent::CallEnded {
            ua: 2,
            call: 22,
            peer: "sip:carol@example.com".into(),
            end: CallEnd::Missed,
            direction: CallDirection::Incoming,
            connected: false,
            started_at: "2026-12-19T01:05:00Z".into(),
            duration_secs: Some(0),
        })
        .expect("call ended must be forwarded");

        match &outgoing {
            UiEvent::CallEnded {
                ua,
                call,
                peer,
                caller,
                end,
                direction,
                connected,
                started_at,
                duration_secs,
            } => {
                assert_eq!((ua.as_str(), call.as_str()), ("1", "11"));
                assert_eq!(peer, "sip:bob@example.com");
                assert_eq!(
                    caller, "",
                    "the pure mapping leaves the caller for the owner thread"
                );
                assert_eq!(
                    end,
                    &EndDto::Remote {
                        reason: "Call terminated".into()
                    }
                );
                assert_eq!(direction, "outgoing");
                assert!(*connected);
                assert_eq!(started_at, "2026-12-19T01:00:00Z");
                assert_eq!(*duration_secs, Some(42));
            }
            other => panic!("expected CallEnded, got {other:?}"),
        }
        match &incoming {
            UiEvent::CallEnded {
                ua,
                call,
                end,
                direction,
                connected,
                started_at,
                duration_secs,
                ..
            } => {
                assert_eq!((ua.as_str(), call.as_str()), ("2", "22"));
                assert_eq!(end, &EndDto::Missed);
                assert_eq!(direction, "incoming");
                assert!(!*connected);
                assert_eq!(started_at, "2026-12-19T01:05:00Z");
                assert_eq!(*duration_secs, Some(0));
            }
            other => panic!("expected CallEnded, got {other:?}"),
        }
        let json = serde_json::to_string(&outgoing).unwrap();
        for field in ["\"startedAt\":", "\"durationSecs\":42"] {
            assert!(json.contains(field), "{field} missing from {json}");
        }
    }
}
