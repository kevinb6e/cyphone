//! URL-scheme parsing for sip: and tel: protocols (5.2).

/// Parse a `sip:` or `tel:` URL into a bare destination address suitable for
/// prefilling the dialpad (e.g. `sip:alice@example.com` -> `alice@example.com`).
pub fn parse_url_prefill(raw: &str) -> Option<String> {
    let trimmed = raw.trim();
    let lower = trimmed.to_ascii_lowercase();

    let after_scheme = if lower.starts_with("sip:") || lower.starts_with("tel:") {
        &trimmed[4..]
    } else {
        return None;
    };

    // Strip leading slashes if browser formats as sip://alice@example.com
    let stripped = after_scheme.trim_start_matches('/');
    if stripped.is_empty() {
        return None;
    }

    // Strip URL parameters (;...) and query string (?...)
    let clean = stripped.split(';').next().unwrap_or(stripped);
    let clean = clean.split('?').next().unwrap_or(clean);

    let decoded = percent_decode(clean);
    let result = decoded.trim().to_string();
    if result.is_empty() {
        None
    } else {
        Some(result)
    }
}

fn percent_decode(s: &str) -> String {
    let mut bytes = Vec::new();
    let s_bytes = s.as_bytes();
    let mut i = 0;
    while i < s_bytes.len() {
        if s_bytes[i] == b'%' && i + 2 < s_bytes.len() {
            if let Ok(val) = u8::from_str_radix(
                std::str::from_utf8(&s_bytes[i + 1..=i + 2]).unwrap_or(""),
                16,
            ) {
                bytes.push(val);
                i += 3;
                continue;
            }
        }
        bytes.push(s_bytes[i]);
        i += 1;
    }
    String::from_utf8_lossy(&bytes).to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_sip_and_tel_urls() {
        assert_eq!(
            parse_url_prefill("sip:alice@example.com"),
            Some("alice@example.com".into())
        );
        assert_eq!(
            parse_url_prefill("sip://bob@pbx.lan"),
            Some("bob@pbx.lan".into())
        );
        assert_eq!(
            parse_url_prefill("tel:+1234567890"),
            Some("+1234567890".into())
        );
        assert_eq!(
            parse_url_prefill("tel://+1234567890"),
            Some("+1234567890".into())
        );
        assert_eq!(
            parse_url_prefill("sip:carol@domain.com;transport=tls"),
            Some("carol@domain.com".into())
        );
        assert_eq!(
            parse_url_prefill("sip:dave@domain.com?subject=call"),
            Some("dave@domain.com".into())
        );
        assert_eq!(
            parse_url_prefill("sip:%23123@domain.com"),
            Some("#123@domain.com".into())
        );
    }

    #[test]
    fn rejects_non_sip_and_empty_urls() {
        assert_eq!(parse_url_prefill(""), None);
        assert_eq!(parse_url_prefill("   "), None);
        assert_eq!(parse_url_prefill("https://example.com"), None);
        assert_eq!(parse_url_prefill("mailto:alice@example.com"), None);
        assert_eq!(parse_url_prefill("sip:"), None);
        assert_eq!(parse_url_prefill("sip://"), None);
        assert_eq!(parse_url_prefill("random text"), None);
    }
}
