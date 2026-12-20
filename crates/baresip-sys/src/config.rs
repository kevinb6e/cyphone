//! Engine configuration: the share dir, start options and the baresip config text.

use super::*;

/// Baresip's share dir, as it exists on this machine at run time.
///
/// The build installs `ring.wav` under a path inside the target directory,
/// which is gone once the app leaves the machine that built it. A packaged
/// app installs the same tree beside its own data and says where with
/// `BARESIP_SHARE_DIR` (a Flatpak passes it in `finish-args`).
///
/// Returns `None` when neither location holds the ringtone, so the account
/// config can leave out the lines that would point at nothing instead of
/// producing a `ring_aufile` warning on every call.
#[must_use]
pub fn share_dir() -> Option<PathBuf> {
    first_with_ring(
        std::env::var_os("BARESIP_SHARE_DIR")
            .map(PathBuf::from)
            .into_iter()
            .chain(std::iter::once(PathBuf::from(SHARE_DIR))),
    )
}

/// The first candidate that actually holds the ringtone.
pub(crate) fn first_with_ring(candidates: impl Iterator<Item = PathBuf>) -> Option<PathBuf> {
    candidates
        .into_iter()
        .find(|dir| dir.join("ring.wav").is_file())
}

/// Options for [`Baresip::start_with_options`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StartOptions {
    /// Address family for SIP signalling and media.
    pub af: NetAf,
    /// Load the `mwi` module, whose registration-time SUBSCRIBE asks the
    /// server for the account's message count. Off unless asked: a build
    /// that does not show voicemail should not make the server send it.
    pub mwi: bool,
    /// Audio backend; see [`AudioMode`].
    pub audio: AudioMode,
    /// Where the headless audio player writes received audio. Required for
    /// [`AudioMode::Headless`], ignored for [`AudioMode::Native`].
    pub headless_out_wav: Option<String>,
}

impl Default for StartOptions {
    fn default() -> Self {
        Self {
            af: NetAf::Auto,
            audio: AudioMode::Native,
            headless_out_wav: None,
            mwi: false,
        }
    }
}

/// Linux audio backend compiled in (mirrors `build.rs`: only backends with
/// dev headers are built, so only those may be requested here).
#[cfg(target_os = "linux")]
pub(crate) fn linux_backend() -> Option<&'static str> {
    let have = |pc: &str| {
        std::process::Command::new("pkg-config")
            .args(["--exists", pc])
            .status()
            .map(|s| s.success())
            .unwrap_or(false)
    };
    if have("alsa") {
        Some("alsa")
    } else if have("libpulse") {
        Some("pulse")
    } else {
        None
    }
}

/// The wideband codec modules this build compiled in, `;`-separated and empty
/// when none were. Decided by the build script, from the same computation that
/// told cmake what to build — so this can never name a codec that is not
/// there, and never omit one that is.
///
/// G.711 is always present and is not listed: it needs no external library.
pub const CODEC_MODULES: &str = env!("BARESIP_CODEC_MODULES");

/// The modules this build compiled in, `;`-separated — the same list cmake
/// was given. Named in the engine's config only where the app needs the
/// module's behaviour (`mwi` for message-summary, the audio and codec
/// modules); the rest sit in the archive ready to load.
pub const MODULES: &str = env!("BARESIP_MODULES");

/// Minimal baresip config: the audio device module for this OS plus the
/// G.711 codec, resampler and format converter a call needs. Static modules
/// load by name from here; anything not listed stays off.
pub(crate) fn default_config(opts: &StartOptions) -> Vec<u8> {
    // The wideband codecs this build compiled in, named by the build script.
    // baresip loads only the modules named here, so this list and the one
    // cmake was given have to be the same list — they are, because one
    // computation emits both.
    let codecs: String = CODEC_MODULES
        .split(';')
        .filter(|m| !m.is_empty())
        .map(|m| format!("module {m}.so\n"))
        .collect();
    // call_accept yes: auto-accept INVITEs into a call object so
    // BEVENT_CALL_INCOMING fires (default is the raw SIPSESS_CONN message).
    // call_max_calls 4: multiple enabled accounts share one engine, so two
    // lines can ring at once with transfer headroom before baresip's own
    // 486 hides the INVITE from the app (multi-account port, Phase 1). The
    // app still answers with 486 itself when no rule applies.
    // A fifth simultaneous INVITE gets baresip's own rejection.
    let net_af = match opts.af {
        NetAf::Auto => "",
        NetAf::Ipv4 => "net_af ipv4\n",
        NetAf::Ipv6 => "net_af ipv6\n",
    };
    let (audio_module, audio_src, audio_player) = match opts.audio {
        AudioMode::Native => {
            // Loading the module registers the source/player; no explicit
            // audio_source/player lines needed (first registered wins).
            // No `module` line when the backend wasn't compiled in — a
            // dangling line only produces a `module alsa.so` warning.
            #[cfg(target_os = "linux")]
            let line = linux_backend()
                .map(|b| format!("module {b}.so\n"))
                .unwrap_or_default();
            #[cfg(not(target_os = "linux"))]
            let line = {
                let audio = if cfg!(target_os = "macos") {
                    "audiounit"
                } else if cfg!(target_os = "windows") {
                    "wasapi"
                } else {
                    "alsa"
                };
                format!("module {audio}.so\n")
            };
            // menu plays ring tones/alerts (ring_aufile on incoming ring).
            // `audio_path` is where the build installed share/baresip, which
            // only exists on the build machine; a packaged app points
            // BARESIP_SHARE_DIR at the copy it installed.
            let extras = match share_dir() {
                Some(share) => format!(
                    "module menu.so\naudio_path {}\nring_aufile ring.wav\n",
                    share.display()
                ),
                None => "module menu.so\n".to_string(),
            };
            (format!("{line}{extras}"), String::new(), String::new())
        }
        AudioMode::Headless => {
            // ausine: sine generator (source, no hardware). aufile: writes
            // received audio to a wav (player, no hardware).
            let wav = opts
                .headless_out_wav
                .as_deref()
                .expect("headless audio needs headless_out_wav");
            (
                "module ausine.so\nmodule aufile.so\n".to_string(),
                "audio_source ausine\n".to_string(),
                format!("audio_player aufile,{wav}\n"),
            )
        }
    };
    // Only what this build asks for is named: a module listed here is loaded
    // at start and acts on its own, so `mwi` follows the option rather than
    // the archive.
    let mwi = if opts.mwi { "module mwi.so\n" } else { "" };
    format!(
        "call_accept yes\ncall_max_calls 4\n{net_af}{audio_module}{audio_src}{audio_player}module g711.so\nmodule auresamp.so\nmodule auconv.so\n{codecs}{mwi}"
    )
    .into_bytes()
}
