//! Global shortcuts and their dispatch (desktop-integration spec).
//!
//! The bindings are the fixed defaults, not a settings screen: a phone's
//! answer and hang-up keys should not need learning, and configurability
//! waits for a user asking for it (design.md non-goal). A combination
//! another application already owns is kept for the window to read when it
//! is up — the app keeps running with the remaining shortcuts alive,
//! because refusing to start over one stolen key is worse than two working
//! ones.

use crate::host::PhoneHost;
use tauri::{AppHandle, Manager};
use tauri_plugin_global_shortcut::{GlobalShortcutExt, ShortcutState};

/// The three defaults as (name, accelerator). The name is what the window
/// is told about when registration fails, and what it maps to a phrase.
pub const BINDINGS: [(&str, &str); 3] = [
    ("answer", "Ctrl+Alt+A"),
    ("hangup", "Ctrl+Alt+H"),
    ("showHide", "Ctrl+Alt+S"),
];

/// The names of the shortcuts whose registration failed, as they will be
/// reported; `None` when every binding took. A pure function so the notice
/// rule is testable without a desktop to collide with.
pub fn unavailable_notice(results: &[Result<(), &str>]) -> Option<Vec<&'static str>> {
    let failed: Vec<&'static str> = BINDINGS
        .iter()
        .zip(results)
        .filter_map(|((name, _), r)| r.is_err().then_some(*name))
        .collect();
    (!failed.is_empty()).then_some(failed)
}

/// Register all three bindings and report the taken ones to the window.
pub fn install(app: &AppHandle) {
    let results: Vec<Result<(), &str>> = BINDINGS
        .iter()
        .map(|(name, accel)| {
            app.global_shortcut()
                .on_shortcut(*accel, move |app, _shortcut, event| {
                    if event.state == ShortcutState::Pressed {
                        dispatch(app, name);
                    }
                })
                .map(|_| ())
                .map_err(|_| *name)
        })
        .collect();
    if let Some(failed) = unavailable_notice(&results) {
        // Held for the window: the webview has no listener this early, and
        // a notice nobody can read is a notice nobody gets.
        if let Some(pending) = app.try_state::<crate::PendingHotkeys>() {
            if let Ok(mut p) = pending.0.lock() {
                *p = failed.iter().map(|name| (*name).to_string()).collect();
            }
        }
    }
}

fn dispatch(app: &AppHandle, name: &str) {
    match name {
        "answer" => {
            // Answering shows the window even if the user hid it again after
            // the ring: the call is theirs now, and the active-call screen
            // is where it is steered. No ringing call answers nothing — and
            // `answer()` on an idle machine returns Ok, so the ring has to be
            // checked first or every idle press raises an empty window.
            let host = app.state::<PhoneHost>();
            // Answer the ringing call by id (multi-account port): any
            // incoming call from the snapshot, first wins.
            let ringing = host.get_snapshot().ok().and_then(|s| {
                s.calls
                    .iter()
                    .find(|c| matches!(c.state, crate::model::CallStateDto::Incoming))
                    .map(|c| c.id.clone())
            });
            if let Some(id) = ringing {
                if id.parse::<u64>().is_ok_and(|n| host.answer(n).is_ok()) {
                    crate::show_main_window(app);
                }
            }
        }
        "hangup" => {
            // Hang up any live call, by id (multi-account port).
            let host = app.state::<PhoneHost>();
            if let Some(call) = host
                .get_snapshot()
                .ok()
                .and_then(|s| s.calls.first().map(|c| c.id.clone()))
            {
                if let Ok(n) = call.parse::<u64>() {
                    let _ = host.hangup(n);
                }
            }
        }
        "showHide" => {
            if let Some(window) = app.get_webview_window("main") {
                if window.is_visible().unwrap_or(true) {
                    let _ = window.hide();
                } else {
                    crate::show_main_window(app);
                }
            }
        }
        _ => {}
    }
}

#[cfg(test)]
mod tests {
    use super::{unavailable_notice, BINDINGS};

    #[test]
    fn the_bindings_hold_exactly_the_three_defaults() {
        // The spec names these accelerators; a change here is a change to
        // what every user learns, so it fails loudly.
        assert_eq!(
            BINDINGS,
            [
                ("answer", "Ctrl+Alt+A"),
                ("hangup", "Ctrl+Alt+H"),
                ("showHide", "Ctrl+Alt+S"),
            ]
        );
    }

    #[test]
    fn one_taken_shortcut_is_reported_alone_and_the_app_keeps_the_rest() {
        let results = [Err("answer"), Ok(()), Ok(())];
        assert_eq!(unavailable_notice(&results), Some(vec!["answer"]));
        assert_eq!(
            unavailable_notice(&[Ok(()), Ok(()), Ok(())]),
            None,
            "no notice when everything took"
        );
        assert_eq!(
            unavailable_notice(&[Err("answer"), Err("hangup"), Ok(())]),
            Some(vec!["answer", "hangup"])
        );
    }
}
