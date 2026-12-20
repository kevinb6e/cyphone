//! The shell's reaction to a phone event: desktop alerts, the window raise,
//! the ring, and the journal's refusal transitions. Everything here is pure
//! or takes its probes as closures, so the tests drive it without a desktop.

use tauri::AppHandle;

use crate::model::{CallDto, CallStateDto, EndDto, ShellStrings, UiEvent};

use super::caller::caller_label;

/// The ring sounds for an incoming call and nothing else: an outgoing call
/// plays the ringback tone instead (next function), and an active or held
/// call is already being talked on.
pub(crate) fn ring_wanted(call: &CallStateDto) -> bool {
    matches!(call, CallStateDto::Incoming)
}

/// The ringback tone (US cadence, synthesized in `tone.rs`) sounds while an
/// outgoing call is ringing at the far end — the snapshot's marker set when
/// the server answered the INVITE with `180 Ringing` — and nothing else.
/// Dialing alone is not ringing. Per call the two tones never co-occur;
/// across lines they can (an outgoing ringback on one line, an incoming
/// ring on another), which is what `ring_and_ringback` below arbitrates.
pub(crate) fn ringback_wanted(call: &CallStateDto) -> bool {
    matches!(call, CallStateDto::Outgoing { ringing: true })
}

/// The ring and ringback decisions for one snapshot, made together rather
/// than per call: the call-control spec forbids the two sounding at the
/// same time, and with several lines up the independent per-call checks
/// let an outgoing call's ringback and another line's incoming ring
/// co-sound (the mixer sums the queues). The incoming ring wins — the
/// ringback is suppressed while any call is Incoming.
pub(crate) fn ring_and_ringback(calls: &[CallDto]) -> (bool, bool) {
    let ring = calls.iter().any(|c| ring_wanted(&c.state));
    let ringback = !ring && calls.iter().any(|c| ringback_wanted(&c.state));
    (ring, ringback)
}

/// The one event that pulls the window back, so a ringing call is answerable.
pub(crate) fn raises_window(ev: &UiEvent) -> bool {
    matches!(ev, UiEvent::IncomingCall { .. })
}

// The shell's own words are the window's: it hands them over on startup and on
// every language change (app-i18n spec — one table, one copy). Nothing below is
// written in a language; `app/src/i18n.ts` holds both.
//
// Until the window has handed them over the shell has none, and it says nothing
// rather than something in the wrong language: the tray shows the app's name
// alone and an alert is not posted. The gap is the time it takes a webview to
// load, and a call cannot arrive before the window is up — the window is raised
// for it.

/// The phrases the window handed over, or the empty set if it has not yet.
pub(crate) fn shell_strings(app: &AppHandle) -> ShellStrings {
    use tauri::Manager;
    app.try_state::<crate::ShellState>()
        .and_then(|s| s.strings())
        .unwrap_or_default()
}

/// One desktop alert to post.
#[derive(Debug, PartialEq, Eq)]
pub(crate) struct Alert {
    pub title: String,
    pub body: String,
}

/// System notifications (desktop-integration): an incoming call while the app
/// is unfocused, and a missed call. Stateless (ticket #41): the core emits
/// one incoming and one ended event per call, each carrying its caller, so
/// there is nothing to remember between events — no caller to go stale
/// when several lines ring, no already-alerted set to keep a repeated
/// snapshot from alerting twice.
#[derive(Default)]
pub(crate) struct Notifier {}

impl Notifier {
    /// The alerts one event should post. `focused` is the state the shell had
    /// *before* it handled the event: an incoming call also raises the window,
    /// and raising it focuses it, so a shell that asks afterwards is told
    /// "focused" every time and an incoming call notifies never — which is
    /// what it did.
    pub(crate) fn alerts(
        &mut self,
        ev: &UiEvent,
        focused: bool,
        strings: &ShellStrings,
    ) -> Vec<Alert> {
        match ev {
            UiEvent::IncomingCall { caller, peer, .. } => {
                // No phrases yet: say nothing rather than say it in the wrong
                // language.
                if focused || strings.alert_incoming.is_empty() {
                    return Vec::new();
                }
                vec![Alert {
                    title: strings.alert_incoming.clone(),
                    body: alert_body(caller, Some(peer), &strings.alert_unknown),
                }]
            }
            UiEvent::CallEnded {
                end: EndDto::Missed,
                caller,
                peer,
                ..
            } => {
                // A missed call alerts even focused: the user may be looking
                // at the window and still not know who called (as before,
                // when this read the snapshot's ended row).
                if strings.alert_missed.is_empty() {
                    return Vec::new();
                }
                vec![Alert {
                    title: strings.alert_missed.clone(),
                    body: alert_body(caller, Some(peer), &strings.alert_unknown),
                }]
            }
            _ => Vec::new(),
        }
    }
}

/// Who an alert names — never an empty body. The caller the incoming event
/// resolved if it has one, else whatever the peer itself says, else the one
/// name the window supplied for "we cannot read this".
pub(crate) fn alert_body(caller: &str, peer: Option<&str>, unknown: &str) -> String {
    if !caller.is_empty() {
        return caller.to_string();
    }
    let label = caller_label(peer.unwrap_or_default());
    if label.is_empty() {
        unknown.to_string()
    } else {
        label.to_string()
    }
}

/// Post one desktop alert. A desktop that refuses it is not a reason to fail
/// the event: the call still has to be answerable.
pub(crate) fn post_alert(app: &AppHandle, alert: Alert) {
    use tauri_plugin_notification::NotificationExt;
    let _ = app
        .notification()
        .builder()
        .title(alert.title)
        .body(alert.body)
        .show();
}

/// One event's shell work, in the order it has to happen.
///
/// The focus is asked first, then the alerts are posted, then the window is
/// raised. It cannot be the other way round: raising the window focuses it, so
/// an incoming call asked afterwards would be told the window is focused and
/// would never notify. Passing the probe and the raise in is what lets a test
/// watch the order.
pub(crate) fn shell_event<Focus, Post, Raise>(
    ev: &UiEvent,
    notifier: &mut Notifier,
    strings: &ShellStrings,
    focus: Focus,
    mut post: Post,
    raise: Raise,
) where
    Focus: FnOnce() -> bool,
    Post: FnMut(Alert),
    Raise: FnOnce(),
{
    for alert in notifier.alerts(ev, focus(), strings) {
        post(alert);
    }
    if raises_window(ev) {
        raise();
    }
}
