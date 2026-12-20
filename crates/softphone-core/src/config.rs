//! Domain account configuration (sip-account spec).
//!
//! This is the user-visible account model: what the setup form collects and
//! what 3.4 persists (minus the password, which lives in the OS credential
//! store). It is engine-agnostic; the engine adapter maps it onto baresip's
//! own config type.

/// SIP transport protocol for signalling.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, serde::Serialize, serde::Deserialize)]
pub enum Transport {
    #[default]
    /// Datagram transport (default).
    Udp,
    /// Connection-oriented transport.
    Tcp,
    /// Encrypted transport.
    Tls,
}

/// The user's call-forwarding rules (call-forwarding spec).
///
/// One target per mode; an empty target means that rule is off — the rule
/// and its switch are the same field, so a rule can never be enabled with
/// nowhere to send the call. Targets share the dialer's spelling: a bare
/// user (`1002`), `user@host`, or a full `sip:` URI, all screened by the
/// same field rule as every other user-written address.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Forwarding {
    /// Every incoming call goes here.
    pub unconditional_target: String,
    /// A call arriving while another is active goes here instead of the
    /// 486 rejection (call-control spec).
    pub busy_target: String,
    /// A call not answered within `rings` seconds goes here.
    pub no_answer_target: String,
    /// Ring time before no-answer forwarding diverts.
    #[serde(default = "default_rings")]
    pub rings: u32,
}

fn default_rings() -> u32 {
    20
}

// Manual, not derived: the derived `Default` would give `rings: 0`, while the
// serde default for a missing field is 20 — two defaults for one field, and
// the 0 one forwards a no-answer call instantly.
impl Default for Forwarding {
    fn default() -> Self {
        Self {
            unconditional_target: String::new(),
            busy_target: String::new(),
            no_answer_target: String::new(),
            rings: default_rings(),
        }
    }
}

impl Forwarding {
    /// Whether any rule would divert anything.
    pub fn any_active(&self) -> bool {
        !(self.unconditional_target.is_empty()
            && self.busy_target.is_empty()
            && self.no_answer_target.is_empty())
    }

    /// The target an arriving call matches now: unconditional first, then
    /// busy while a call is up. `None` means the call rings as it always
    /// did; the no-answer rule is time-based and answers separately.
    pub fn on_incoming(&self, call_up: bool) -> Option<&str> {
        if !self.unconditional_target.is_empty() {
            Some(&self.unconditional_target)
        } else if call_up && !self.busy_target.is_empty() {
            Some(&self.busy_target)
        } else {
            None
        }
    }

    /// The no-answer rule, when it is set.
    pub fn no_answer(&self) -> Option<(&str, std::time::Duration)> {
        (!self.no_answer_target.is_empty()).then(|| {
            (
                self.no_answer_target.as_str(),
                std::time::Duration::from_secs(u64::from(self.rings)),
            )
        })
    }

    /// The rules with the same visual separators the dialer strips removed
    /// from each target, so a number copied with dashes forwards the way it
    /// dials.
    pub fn cleaned(mut self) -> Self {
        self.unconditional_target = cleaned_target(&self.unconditional_target);
        self.busy_target = cleaned_target(&self.busy_target);
        self.no_answer_target = cleaned_target(&self.no_answer_target);
        self
    }

    /// Screening shared with every other user-written address: an empty
    /// target is off, not invalid.
    pub fn targets_are_clean(&self) -> bool {
        [
            &self.unconditional_target,
            &self.busy_target,
            &self.no_answer_target,
        ]
        .into_iter()
        .all(|t| t.is_empty() || baresip_sys::field_is_clean(t))
    }
}

/// One forwarding target with the dialer's separator rule applied: a SIP
/// address means what it says, a bare number loses the separators people
/// type.
fn cleaned_target(target: &str) -> String {
    let lower = target.to_ascii_lowercase();
    if target.contains('@') || lower.starts_with("sip:") || lower.starts_with("sips:") {
        target.to_string()
    } else if lower.starts_with("tel:") {
        format!("tel:{}", strip_visual_separators(&target[4..]))
    } else {
        strip_visual_separators(target)
    }
}

/// Drop the separators people type into numbers (`01-23.45 (67)`): the
/// dialer and the forwarding targets share one rule, so a number that dials
/// also forwards.
pub(crate) fn strip_visual_separators(s: &str) -> String {
    s.chars()
        .filter(|c| !matches!(c, ' ' | '-' | '.' | '(' | ')' | '\t' | '\u{a0}'))
        .collect()
}

/// One SIP account, as configured by the user.
#[derive(Clone, PartialEq, Eq, Default)]
pub struct AccountConfig {
    /// SIP server hostname (no scheme).
    pub server: String,
    /// Account username; used for the SIP address and auth.
    pub username: String,
    /// Account password, sent only to the SIP server. Never persisted to
    /// disk by core (see 3.4: OS credential store).
    pub password: String,
    /// Optional display name shown to the remote party.
    pub display_name: Option<String>,
    /// SIP transport; see [`Transport`].
    pub transport: Transport,
    /// Optional STUN server hostname for NAT traversal.
    pub stun_server: Option<String>,
    /// Ordered audio codec preference, most preferred first, in the engine's
    /// own spelling (`name/srate/ch`, e.g. `PCMU/8000/1`). Empty means the
    /// user has expressed no preference and the engine's own order is used —
    /// which is not the same as an empty list of codecs.
    pub codecs: Vec<String>,
    /// Call-forwarding rules; see [`Forwarding`].
    pub forwarding: Forwarding,
}

/// Hand-written `Debug` on purpose: `password` must never appear in logs.
impl std::fmt::Debug for AccountConfig {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("AccountConfig")
            .field("server", &self.server)
            .field("username", &self.username)
            .field("password", &"<redacted>")
            .field("display_name", &self.display_name)
            .field("transport", &self.transport)
            .field("stun_server", &self.stun_server)
            .field("codecs", &self.codecs)
            .field("forwarding", &self.forwarding)
            .finish()
    }
}

impl AccountConfig {
    /// Validate before handing the config to an engine or the credential
    /// store. The screening rule lives in `baresip-sys`, next to the account
    /// line it protects, so a config this accepts is one the engine accepts
    /// (sip-account spec).
    pub fn validate(&self) -> Result<(), ConfigError> {
        if baresip_sys::account_fields_are_clean(
            &self.server,
            &self.username,
            &self.password,
            self.display_name.as_deref(),
            self.stun_server.as_deref(),
            &self.codecs,
        ) && self.forwarding.targets_are_clean()
        {
            Ok(())
        } else {
            Err(ConfigError::Invalid)
        }
    }
}

/// Account configuration rejected as invalid.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ConfigError {
    /// A required field was empty or contained a character that cannot be
    /// represented safely in a SIP account line.
    Invalid,
}

impl std::fmt::Display for ConfigError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "invalid account configuration")
    }
}

impl std::error::Error for ConfigError {}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn forwarding_targets_are_cleaned_like_dialled_numbers() {
        let fwd = Forwarding {
            unconditional_target: "06 12-34.56".into(),
            busy_target: "sip:bob@example.com".into(),
            no_answer_target: "tel:06.12".into(),
            rings: 20,
        }
        .cleaned();
        assert_eq!(fwd.unconditional_target, "06123456");
        assert_eq!(fwd.busy_target, "sip:bob@example.com");
        assert_eq!(fwd.no_answer_target, "tel:0612");
        // The cleaned rules are what validation sees, so the account saves.
        assert!(fwd.targets_are_clean());
    }

    fn valid() -> AccountConfig {
        AccountConfig {
            server: "sip.example.com".into(),
            username: "alice".into(),
            password: "secret".into(),
            display_name: None,
            transport: Transport::Udp,
            stun_server: None,
            codecs: Vec::new(),
            forwarding: Forwarding::default(),
        }
    }

    /// A preference is a list of engine-spelled codecs, and the order is the
    /// whole point — so it has to survive validation untouched.
    #[test]
    fn a_codec_preference_passes_through_in_order() {
        let cfg = AccountConfig {
            codecs: vec!["PCMU/8000/1".into(), "PCMA/8000/1".into()],
            ..valid()
        };
        assert_eq!(cfg.validate(), Ok(()));
        assert_eq!(cfg.codecs, vec!["PCMU/8000/1", "PCMA/8000/1"]);
    }

    /// No preference and an empty preference are the same thing here: the
    /// engine's own order, which is not "no codecs".
    #[test]
    fn no_codec_preference_is_valid() {
        assert_eq!(valid().validate(), Ok(()));
        assert!(valid().codecs.is_empty());
    }

    /// The comma matters most: it is the parameter's own separator, so a codec
    /// carrying one would silently become a second entry.
    #[test]
    fn a_codec_cannot_carry_a_separator() {
        for bad in [
            "PCMU,PCMA",
            "PCMU;PCMA",
            "PCMU\"x",
            "PCM U",
            "PCMU/8000/2\n",
        ] {
            let cfg = AccountConfig {
                codecs: vec![bad.into()],
                ..valid()
            };
            assert_eq!(
                cfg.validate(),
                Err(ConfigError::Invalid),
                "codec {bad:?} must be refused"
            );
        }
    }

    /// A missing codec is not an invalid one — a build that drops support must
    /// not lock the account out (codec-preference spec).
    #[test]
    fn a_codec_this_build_lacks_is_still_valid() {
        let cfg = AccountConfig {
            codecs: vec!["OPUS/48000/2".into()],
            ..valid()
        };
        assert_eq!(
            cfg.validate(),
            Ok(()),
            "not having a codec is not the same as a malformed name"
        );
    }

    #[test]
    fn valid_config_passes() {
        assert_eq!(valid().validate(), Ok(()));
        assert_eq!(
            AccountConfig {
                display_name: Some("Alice Example".into()),
                stun_server: Some("stun1.l.google.com".into()),
                ..valid()
            }
            .validate(),
            Ok(())
        );
    }

    #[test]
    fn empty_fields_are_rejected() {
        assert_eq!(
            AccountConfig {
                server: String::new(),
                ..valid()
            }
            .validate(),
            Err(ConfigError::Invalid)
        );
        assert_eq!(
            AccountConfig {
                username: String::new(),
                ..valid()
            }
            .validate(),
            Err(ConfigError::Invalid)
        );
        assert_eq!(
            AccountConfig {
                password: String::new(),
                ..valid()
            }
            .validate(),
            Err(ConfigError::Invalid)
        );
    }

    #[test]
    fn delimiter_characters_are_rejected() {
        let mut cfg = valid();
        for bad in [';', '"', '<', '>', ' ', '\t'] {
            cfg.server = format!("x{bad}y");
            assert_eq!(
                cfg.validate(),
                Err(ConfigError::Invalid),
                "server must reject {bad:?}"
            );
            cfg.username = format!("x{bad}y");
            assert_eq!(
                cfg.validate(),
                Err(ConfigError::Invalid),
                "username must reject {bad:?}"
            );
            cfg.password = format!("x{bad}y");
            assert_eq!(
                cfg.validate(),
                Err(ConfigError::Invalid),
                "password must reject {bad:?}"
            );
        }
        // Display name may hold spaces and `;`, but not a quote or a line
        // break: either would break out of the quoted account-line value.
        let cfg = AccountConfig {
            display_name: Some("Semi;colon".into()),
            ..valid()
        };
        assert_eq!(cfg.validate(), Ok(()));
        let cfg = AccountConfig {
            display_name: Some("Quote\"d".into()),
            ..valid()
        };
        assert_eq!(cfg.validate(), Err(ConfigError::Invalid));
        for bad in ["Two\nLines", "Carriage\rReturn"] {
            let cfg = AccountConfig {
                display_name: Some(bad.into()),
                ..valid()
            };
            assert_eq!(
                cfg.validate(),
                Err(ConfigError::Invalid),
                "display name must reject {bad:?}"
            );
        }
    }
}
