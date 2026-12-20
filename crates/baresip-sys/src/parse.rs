//! Parsing of PIDF presence and MWI (message-summary) bodies.

use super::*;

/// The message body of a SIP message. `mbuf`'s read window is `pos..end`
/// (`mbuf_buf`/`mbuf_get_left` are static inline, so the fields are read
/// directly — bindgen verified their offsets against the C header).
pub(crate) unsafe fn msg_body(msg: *const ffi::sip_msg) -> Option<String> {
    if msg.is_null() {
        return None;
    }
    let mb = (*msg).mb;
    if mb.is_null() {
        return None;
    }
    let (buf, pos, end) = ((*mb).buf, (*mb).pos, (*mb).end);
    if buf.is_null() || pos >= end {
        return None;
    }
    let bytes = std::slice::from_raw_parts(buf.add(pos), end - pos);
    Some(String::from_utf8_lossy(bytes).into_owned())
}

/// PIDF body to status. There is no XML parser in the build (and baresip's
/// own presence module does the same probe with `re_regex`): the RPID state
/// elements win over `<basic>`, because a publisher that says "busy" in RPID
/// and "open" in basic means busy.
pub fn parse_pidf(body: &str) -> PresenceStatus {
    if body.trim().is_empty() {
        return PresenceStatus::Unknown;
    }
    if body.contains("<rpid:busy") {
        return PresenceStatus::Busy;
    }
    if body.contains("<rpid:on-the-phone") {
        return PresenceStatus::OnPhone;
    }
    if body.contains("<rpid:away") {
        return PresenceStatus::Away;
    }
    match basic_open(body) {
        Some(true) => PresenceStatus::Available,
        // A PIDF body that says closed, or that has a `<basic>` we cannot
        // read: the contact is reachable but not taking calls.
        Some(false) => PresenceStatus::Offline,
        None => PresenceStatus::Unknown,
    }
}

/// `<basic>open</basic>` → `Some(true)`; any other `<basic>` value →
/// `Some(false)`; no element → `None`.
pub(crate) fn basic_open(body: &str) -> Option<bool> {
    let rest = &body[body.find("<basic")?..];
    let inner = &rest[rest.find('>')? + 1..];
    let text = inner.get(..inner.find("</basic")?)?.trim();
    Some(text.eq_ignore_ascii_case("open"))
}

/// The unheard count from a `message-summary` body (RFC 3435): the `new`
/// number of `Voice-Message: new/total (urgent)`, or of a `VMU-Messages`
/// line. `Messages-Waiting: No` alone means zero.
pub fn parse_mwi_unheard(body: &str) -> Option<u32> {
    let mut waiting_no = false;
    for line in body.lines() {
        let Some((name, value)) = line.split_once(':') else {
            continue;
        };
        let name = name.trim();
        let value = value.trim();
        if name.eq_ignore_ascii_case("voice-message")
            || name.to_ascii_lowercase().starts_with("vmu-")
        {
            let new = value.split('/').next().unwrap_or(value).trim();
            if let Ok(n) = new.parse::<u32>() {
                return Some(n);
            }
            continue;
        }
        if name.eq_ignore_ascii_case("messages-waiting") {
            waiting_no = value.eq_ignore_ascii_case("no");
        }
    }
    if waiting_no {
        Some(0)
    } else {
        None
    }
}
