//! Screening of the fields written into the account line.

use super::*;

/// Copy a possibly-NULL C string out; never returns NULL to callers.
pub(crate) unsafe fn text_or_empty(p: *const c_char) -> String {
    if p.is_null() {
        String::new()
    } else {
        CStr::from_ptr(p).to_string_lossy().into_owned()
    }
}

/// Screen a field written *unquoted* into the `;`-separated account line:
/// no separators, quotes, angle brackets or whitespace.
pub fn field_is_clean(s: &str) -> bool {
    !s.is_empty()
        && !s
            .bytes()
            .any(|b| matches!(b, b';' | b'"' | b'<' | b'>' | b' ' | b'\t' | b'\r' | b'\n'))
}

/// Screen a display name, written *quoted* into the account line: spaces are
/// fine, but a quote or a line break would break out of the quoted value.
/// One rule for both callers — `softphone-core::AccountConfig::validate`
/// calls down here, so the two cannot disagree.
pub fn display_name_is_clean(name: &str) -> bool {
    !name.contains('"') && !name.contains('\r') && !name.contains('\n')
}

/// Screen one codec in the `audio_codecs` account parameter: the same rule as
/// every other account field, plus the comma — which is the parameter's own
/// separator, so a codec name carrying one would turn one entry into two.
/// baresip ignores names it does not recognise, so a well-formed but unknown
/// codec needs no screening beyond this.
pub fn codec_is_clean(codec: &str) -> bool {
    field_is_clean(codec) && !codec.contains(',')
}

/// Screen the fields that go into an account line, without building the
/// line. `softphone-core::AccountConfig::validate` calls down here so the
/// two cannot disagree; `account_line` reuses it instead of re-screening.
pub fn account_fields_are_clean(
    server: &str,
    username: &str,
    password: &str,
    display_name: Option<&str>,
    stun_server: Option<&str>,
    codecs: &[String],
) -> bool {
    [server, username, password]
        .iter()
        .all(|f| field_is_clean(f))
        && display_name.is_none_or(display_name_is_clean)
        && stun_server.is_none_or(field_is_clean)
        && codecs.iter().all(|c| codec_is_clean(c))
}
