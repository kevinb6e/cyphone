//! Account configuration and the baresip account line built from it.

use super::*;

/// Account settings. Memory-only; the password never touches disk from here
/// (persistence with the OS credential store arrives in 3.4). No `Debug`
/// impl on purpose — it holds a password.
pub struct AccountConfig {
    /// SIP server hostname (no scheme).
    pub server: String,
    /// Account username; used for the SIP address and `auth_user`.
    pub username: String,
    /// Account password, sent as `auth_pass`. Kept out of `Debug`/logs.
    pub password: String,
    /// Optional display name shown to the remote party.
    pub display_name: Option<String>,
    /// SIP transport; see [`Transport`].
    pub transport: Transport,
    /// Optional STUN server (hostname) for NAT traversal.
    pub stun_server: Option<String>,
    /// Ordered audio codec preference, in the form baresip's `audio_codecs`
    /// account parameter wants: `name/srate/ch`, e.g. `opus/48000/2`. The
    /// sample rate and channel count are part of the identity — baresip looks
    /// a codec up by all three, so a bare `opus` matches nothing and is
    /// silently dropped. Empty sends no preference at all, leaving the
    /// engine's own order alone.
    pub codecs: Vec<String>,
    /// Registration interval in seconds.
    pub regint: u32,
}

impl Default for AccountConfig {
    fn default() -> Self {
        Self {
            server: String::new(),
            username: String::new(),
            password: String::new(),
            display_name: None,
            transport: Transport::Udp,
            stun_server: None,
            codecs: Vec::new(),
            regint: 3600,
        }
    }
}

/// An audio codec this build registered, as `baresip_aucodecl()` reports it.
///
/// The sample rate and channel count are not decoration: they are part of how
/// baresip identifies a codec, and they are what the `audio_codecs` account
/// parameter has to spell out. [`AudioCodec::id`] is the exact spelling.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AudioCodec {
    /// Codec name as the engine spells it, e.g. `PCMU`.
    pub name: String,
    /// Sample rate in Hz — part of how baresip identifies the codec.
    pub srate: u32,
    /// Channel count — the other part.
    pub ch: u8,
}

impl AudioCodec {
    /// The form baresip's `audio_codecs` parameter expects: `name/srate/ch`.
    pub fn id(&self) -> String {
        format!("{}/{}/{}", self.name, self.srate, self.ch)
    }
}

/// Build the baresip account line, e.g.
/// `<sip:alice@example.com>;auth_user=alice;auth_pass=secret;regint=3600;dtmfmode=rtp_event;display_name="Alice";medianat=ice;stunserver="stun:stun.example.com"`.
/// `display_name` and `stunserver` are the two values written quoted;
/// every other field goes in unquoted. Fields are screened so nothing
/// can break out of the `;`-separated format or its quoting.
pub(crate) fn account_line(config: &AccountConfig) -> Result<CString, Error> {
    if !account_fields_are_clean(
        &config.server,
        &config.username,
        &config.password,
        config.display_name.as_deref(),
        config.stun_server.as_deref(),
        &config.codecs,
    ) {
        return Err(Error::InvalidInput);
    }
    let mut line = format!("<sip:{}@{}>", config.username, config.server);
    line += &format!(";auth_user={}", config.username);
    line += &format!(";auth_pass={}", config.password);
    line += &format!(";regint={}", config.regint);
    line += ";dtmfmode=rtp_event";
    if let Some(name) = &config.display_name {
        line += &format!(";display_name=\"{name}\"");
    }
    match config.transport {
        Transport::Udp => {}
        Transport::Tcp => line += ";transport=tcp",
        Transport::Tls => line += ";transport=tls",
    }
    if let Some(stun) = &config.stun_server {
        line += ";medianat=ice";
        line += &format!(";stunserver=\"stun:{stun}\"");
    }
    // The account's local-address parameters are where baresip looks for
    // `audio_codecs`, and this line *is* those parameters, so the preference
    // is the same string baresip's own `account_set_audio_codecs` would build.
    if !config.codecs.is_empty() {
        line += &format!(";audio_codecs={}", config.codecs.join(","));
    }
    CString::new(line).map_err(|_| Error::InvalidInput)
}
