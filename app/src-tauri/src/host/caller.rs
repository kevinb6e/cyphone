//! Peer-to-name resolution for events and desktop alerts.

use softphone_core::phone::Phone;

use crate::model::UiEvent;

/// The caller as a person reads them: the user part of a SIP address — never
/// the `sip:user@host:port` the core carries between calls. `peer.ts` strips
/// the same way for the dialer and `prettyPeer` for the banner; the
/// notification was the one path that spelled the URI out, and
/// desktop-integration asks it to show "the caller name/number".
pub(crate) fn caller_label(peer: &str) -> &str {
    let bare = peer
        .strip_prefix("sip:")
        .or_else(|| peer.strip_prefix("sips:"))
        .unwrap_or(peer);
    bare.split('@').next().unwrap_or(bare).trim()
}

/// The caller an alert names, with the contact book in reach. Called while the
/// event is still on the owner thread, which is the only place the book can be
/// read: the notification handler runs on that same thread and cannot ask the
/// phone for anything without waiting on itself.
pub(crate) fn caller_display(phone: &Phone, peer: &str) -> String {
    phone
        .contact_name(peer)
        .unwrap_or_else(|| caller_label(peer).to_string())
}

/// Fill in the caller for the events that carry one, as they leave the
/// owner thread: the ringing call, and the ended call (whose missed-call
/// alert names its caller after the call itself is gone).
pub(crate) fn with_caller(phone: &Phone, ui: UiEvent) -> UiEvent {
    match ui {
        UiEvent::IncomingCall { call, peer, .. } => {
            let caller = caller_display(phone, &peer);
            UiEvent::IncomingCall { call, peer, caller }
        }
        UiEvent::CallEnded {
            ua,
            call,
            peer,
            end,
            direction,
            connected,
            started_at,
            duration_secs,
            ..
        } => {
            let caller = caller_display(phone, &peer);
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
            }
        }
        other => other,
    }
}
