//! Production engine adapter: `softphone-core` behind the seam talks to
//! baresip through [`BaresipEngine`]. This is the only file in the crate
//! that names `baresip-sys`.

use crate::account::RegFailure;
use crate::config::AccountConfig;
use crate::engine::{CallId, Engine, EngineError, EngineEvent, RegisterOutcome, UAId};

/// Live quality for the call that is up. Re-exported through
/// [`crate::engine`] from here, because this file is the only one in the crate
/// that names `baresip-sys` — the seam's shape belongs to the trait, the
/// numbers belong to the engine.
pub use baresip_sys::CallMetrics;

/// The seam's option, address-family, audio-device and codec types are the
/// engine's own — re-exported through [`crate::engine`] rather than
/// mirrored field by field.
pub use baresip_sys::audio_devices::AudioDeviceInfo as AudioDevice;
pub use baresip_sys::{
    AudioCodec, AudioMode, NetAf, PresenceStatus, StartOptions as EngineOptions,
};

/// Real engine backed by `baresip-sys`.
///
/// baresip's event loop runs on its own owner thread (see the `baresip-sys`
/// crate docs); every method here just queues a command and the events are
/// drained by [`Engine::poll_events`].
///
/// Multi-account (multi-account-port design.md): baresip-sys already holds
/// the per-account map keyed by [`UAId`] and the per-call liveness map keyed
/// by [`CallId`]; this adapter is a thin, stateless-ish pass-through — the
/// only bookkeeping it adds is the not-yet-first-registered set (for
/// `register_account`) and the audio-routing state.
pub(crate) struct BaresipEngine {
    inner: Option<baresip_sys::Baresip>,
    /// Accounts that have not had their first `register_account` yet: the
    /// registration is already running (baresip registers on `ua_alloc`), so
    /// that first call must not tear the account down and re-add it.
    fresh: std::sync::Mutex<std::collections::HashSet<UAId>>,
    /// Audio-default routing state for 5.4 (see `set_call_audio`): the OS
    /// defaults before our first override, so we can restore them on stop.
    audio: std::sync::Mutex<AudioRouting>,
}

/// Remembered OS default devices plus what we promoted, for restore.
#[derive(Default)]
struct AudioRouting {
    original: Option<(Option<String>, Option<String>)>,
    applied_input: Option<String>,
    applied_output: Option<String>,
}

impl BaresipEngine {
    /// Create an engine that is not yet started.
    pub(crate) fn new() -> Self {
        Self {
            inner: None,
            fresh: std::sync::Mutex::new(std::collections::HashSet::new()),
            audio: std::sync::Mutex::new(AudioRouting::default()),
        }
    }

    /// The engine handle, or the one failure every command shares when it
    /// has not been started (or has already been stopped).
    fn inner(&self) -> Result<&baresip_sys::Baresip, EngineError> {
        self.inner
            .as_ref()
            .ok_or_else(|| EngineError::Failed("not started".into()))
    }

    /// Convert the core's account config into the engine's own.
    fn engine_config(config: &AccountConfig) -> baresip_sys::AccountConfig {
        let transport = match config.transport {
            crate::config::Transport::Udp => baresip_sys::Transport::Udp,
            crate::config::Transport::Tcp => baresip_sys::Transport::Tcp,
            crate::config::Transport::Tls => baresip_sys::Transport::Tls,
        };
        baresip_sys::AccountConfig {
            server: config.server.clone(),
            username: config.username.clone(),
            password: config.password.clone(),
            display_name: config.display_name.clone(),
            transport,
            stun_server: config.stun_server.clone(),
            codecs: config.codecs.clone(),
            ..Default::default()
        }
    }
}

/// Classify baresip's registration-failure text into the spec's two failure
/// kinds. baresip emits `"<code> <reason>"` (e.g. `401 Unauthorized`) when
/// the registrar answered with a SIP status, and a plain errno message
/// (e.g. `Connection timed out`) when the server was unreachable. Only
/// 401/403 (credentials rejected after the auth attempt) count as
/// authentication failures; every other status or errno is unreachable and
/// retried.
pub(crate) fn classify_reg_failure(text: &str) -> RegFailure {
    let code = text
        .split_whitespace()
        .next()
        .and_then(|w| w.parse::<u16>().ok());
    match code {
        Some(401) | Some(403) => RegFailure::Authentication,
        _ => RegFailure::Unreachable,
    }
}

impl Engine for BaresipEngine {
    fn start(&mut self, options: EngineOptions) -> Result<(), EngineError> {
        if self.inner.is_some() {
            return Ok(());
        }
        // The engine's own message-waiting subscription follows the core
        // switch, not the caller: nothing should ask the server for a count
        // this build does not show.
        let options = EngineOptions {
            mwi: crate::features::UNPROVEN,
            ..options
        };
        let baresip = baresip_sys::Baresip::start_with_options(options)
            .map_err(|e| EngineError::Failed(format!("baresip start failed: {e:?}")))?;
        self.inner = Some(baresip);
        Ok(())
    }

    fn stop(&mut self) {
        self.restore_call_audio();
        if let Some(b) = self.inner.take() {
            b.shutdown();
        }
        self.fresh.lock().unwrap().clear();
    }

    fn add_account(&self, config: &AccountConfig) -> Result<UAId, EngineError> {
        let b = self.inner()?;
        let id = b
            .add_account(Self::engine_config(config))
            .map_err(map_error)?;
        // baresip starts the registration as the account is added; the
        // first `register_account` for this id is therefore a no-op.
        self.fresh.lock().unwrap().insert(id);
        Ok(id)
    }

    fn remove_account(&self, id: UAId) -> Result<(), EngineError> {
        let b = self.inner()?;
        let r = b.remove_account(id).map_err(map_error);
        self.fresh.lock().unwrap().remove(&id);
        r
    }

    fn register_account(
        &self,
        id: UAId,
        config: &AccountConfig,
    ) -> Result<RegisterOutcome, EngineError> {
        // First call after add_account: the registration is already in
        // flight (baresip registers on ua_alloc); a remove+add here would
        // tear down and re-register the very account that is connecting.
        if self.fresh.lock().unwrap().remove(&id) {
            return Ok(RegisterOutcome::AlreadyRegistering);
        }
        // A retry: baresip has no per-UA re-register, so the account is
        // rebuilt (a fresh REGISTER goes out). The handle changes and the
        // caller must remap its bookkeeping to it.
        let b = self.inner()?;
        b.remove_account(id).map_err(map_error)?;
        let fresh = b
            .add_account(Self::engine_config(config))
            .map_err(map_error)?;
        self.fresh.lock().unwrap().insert(fresh);
        Ok(RegisterOutcome::RebuiltWithNewHandle(fresh))
    }

    fn place_call(&self, id: UAId, dest: &str) -> Result<CallId, EngineError> {
        let b = self.inner()?;
        b.place_call(id, dest.to_string()).map_err(map_error)
    }

    fn answer(&self, call: CallId) -> Result<(), EngineError> {
        let b = self.inner()?;
        b.answer(call).map_err(map_error)
    }

    fn divert(&self, call: CallId, target: &str) -> Result<(), EngineError> {
        let b = self.inner()?;
        b.divert(call, target.to_string()).map_err(map_error)
    }

    fn reject_busy(&self, call: CallId) -> Result<(), EngineError> {
        let b = self.inner()?;
        b.reject_busy(call).map_err(map_error)
    }

    fn subscribe_presence(&self, target: &str) -> Result<(), EngineError> {
        let b = self.inner()?;
        b.subscribe_presence(target.to_string()).map_err(map_error)
    }

    fn transfer(&self, call: CallId, target: &str) -> Result<(), EngineError> {
        let b = self.inner()?;
        b.transfer(call, target.to_string()).map_err(map_error)
    }

    fn transfer_complete(&self, call: CallId, source: CallId) -> Result<(), EngineError> {
        let b = self.inner()?;
        b.transfer_complete(call, source).map_err(map_error)
    }

    fn transfer_cancel(&self, call: CallId) -> Result<(), EngineError> {
        let b = self.inner()?;
        b.transfer_cancel(call).map_err(map_error)
    }

    fn hangup(&self, call: CallId) -> Result<(), EngineError> {
        let b = self.inner()?;
        b.hangup(call).map_err(map_error)
    }

    fn set_mute(&self, call: CallId, muted: bool) -> Result<(), EngineError> {
        let b = self.inner()?;
        b.set_mute(call, muted).map_err(map_error)
    }

    fn set_hold(&self, call: CallId, hold: bool) -> Result<(), EngineError> {
        let b = self.inner()?;
        b.set_hold(call, hold).map_err(map_error)
    }

    fn send_dtmf(&self, call: CallId, digit: char) -> Result<(), EngineError> {
        let b = self.inner()?;
        b.send_dtmf(call, digit).map_err(map_error)
    }

    fn audio_devices(&self) -> Vec<AudioDevice> {
        baresip_sys::audio_devices::audio_device_list().unwrap_or_default()
    }

    fn audio_codecs(&self) -> Vec<AudioCodec> {
        self.inner
            .as_ref()
            .map(|b| b.audio_codecs())
            .unwrap_or_default()
    }

    fn call_metrics(&self, call: CallId) -> Option<CallMetrics> {
        self.inner.as_ref().and_then(|b| b.call_metrics(call))
    }

    fn set_call_audio(&self, input: Option<&str>, output: Option<&str>) -> Result<(), EngineError> {
        let mut state = self
            .audio
            .lock()
            .map_err(|_| EngineError::Failed("audio lock poisoned".into()))?;

        // First override: remember the OS defaults so stop()/None restores
        // them (never leave the user's Mac pointing at our headset).
        if state.original.is_none() {
            let orig_in = baresip_sys::audio_devices::audio_default_name(true)
                .ok()
                .flatten();
            let orig_out = baresip_sys::audio_devices::audio_default_name(false)
                .ok()
                .flatten();
            state.original = Some((orig_in, orig_out));
        }
        let (orig_in, orig_out) = state.original.as_ref().cloned().unwrap_or_default();

        // Per direction: Some(name) promotes it (when it is not already the
        // routed one); None restores the remembered OS default.
        let changed_in = apply_route(true, input, &orig_in, &mut state.applied_input)?;
        let changed_out = apply_route(false, output, &orig_out, &mut state.applied_output)?;
        // Promoting the OS default never moves an open call: the native
        // backends bind the default once, at stream creation. Rebind the
        // live call's source/player (no-op without an active call) so the
        // switch takes effect mid-call instead of on the next one.
        if changed_in || changed_out {
            if let Some(b) = self.inner.as_ref() {
                b.reaudio(state.applied_input.clone(), state.applied_output.clone())
                    .map_err(map_error)?;
            }
        }
        Ok(())
    }

    fn poll_events(&self) -> Vec<EngineEvent> {
        let Some(b) = self.inner.as_ref() else {
            return Vec::new();
        };
        b.poll_events()
            .into_iter()
            .filter_map(translate_event)
            .collect()
    }
}

/// Promote `new` to the OS default for one direction — or, when `new` is
/// `None`, restore the remembered `orig` — and track what was applied.
/// Returns `true` when the routed device changed. Promoting is macOS-only
/// (CoreAudio helper); other OSes route by device name at source/player
/// alloc time (M6), so only the bookkeeping runs there.
fn apply_route(
    input_dir: bool,
    new: Option<&str>,
    orig: &Option<String>,
    applied: &mut Option<String>,
) -> Result<bool, EngineError> {
    let set = |name: Option<&str>| {
        use baresip_sys::audio_devices::audio_set_default;
        if input_dir {
            audio_set_default(name, None)
        } else {
            audio_set_default(None, name)
        }
    };
    match new {
        Some(name) if applied.as_deref() != Some(name) => {
            if cfg!(target_os = "macos") {
                set(Some(name)).map_err(EngineError::Failed)?;
            }
            *applied = Some(name.to_string());
            Ok(true)
        }
        None if applied.is_some() => {
            if cfg!(target_os = "macos") {
                if let Some(orig) = orig.as_deref().filter(|n| !n.is_empty()) {
                    set(Some(orig)).map_err(EngineError::Failed)?;
                }
            }
            *applied = None;
            Ok(true)
        }
        _ => Ok(false),
    }
}

impl BaresipEngine {
    /// Restore the OS default devices if we promoted any (on stop, and when
    /// the user clears the selection).
    fn restore_call_audio(&self) {
        if let Ok(mut state) = self.audio.lock() {
            if state.applied_input.is_none() && state.applied_output.is_none() {
                return;
            }
            let (orig_in, orig_out) = state.original.as_ref().cloned().unwrap_or_default();
            if state.applied_input.is_some() {
                let _ = baresip_sys::audio_devices::audio_set_default(
                    orig_in.as_deref().filter(|n| !n.is_empty()),
                    None,
                );
            }
            if state.applied_output.is_some() {
                let _ = baresip_sys::audio_devices::audio_set_default(
                    None,
                    orig_out.as_deref().filter(|n| !n.is_empty()),
                );
            }
            state.applied_input = None;
            state.applied_output = None;
        }
    }
}

/// Map a `baresip-sys` event onto the domain event vocabulary.
fn translate_event(ev: baresip_sys::Event) -> Option<EngineEvent> {
    match ev {
        baresip_sys::Event::Registering(ua) => Some(EngineEvent::Registering(ua)),
        baresip_sys::Event::Registered(ua) => Some(EngineEvent::Registered(ua)),
        baresip_sys::Event::RegisterFailed(ua, text) => {
            Some(EngineEvent::RegisterFailed(ua, classify_reg_failure(&text)))
        }
        baresip_sys::Event::IncomingCall { ua, id, peer } => {
            Some(EngineEvent::IncomingCall { ua, id, peer })
        }
        // The call id came back synchronously from `place_call`; the event
        // adds nothing the caller does not already know.
        baresip_sys::Event::CallPlaced { .. } => None,
        // The server's 180 (an 18x without SDP) on our outgoing call — the
        // shells key the local ringback tone on this, not on the dial.
        baresip_sys::Event::CallRinging { id } => Some(EngineEvent::CallRinging { id }),
        // Early media (18x with SDP): the network's audio is the signal.
        baresip_sys::Event::CallProgress { id } => Some(EngineEvent::CallProgress { id }),
        baresip_sys::Event::CallEstablished { id } => Some(EngineEvent::CallEstablished { id }),
        baresip_sys::Event::CallClosed { id, reason } => {
            Some(EngineEvent::CallClosed { id, reason })
        }
        baresip_sys::Event::CallRedirected { id, target } => {
            Some(EngineEvent::CallRedirected { id, target })
        }
        // The REFER we sent was refused; the named call stays live, so the
        // machine can resume what it held and the UI can show the reason.
        baresip_sys::Event::TransferFailed { id, reason } => {
            Some(EngineEvent::TransferFailed { id, reason })
        }
        // A failed background audio rebind: the call is untouched, the UI
        // just banners the reason.
        baresip_sys::Event::AudioFailed(reason) => Some(EngineEvent::AudioFailed(reason)),
        // Presence and message-waiting (presence-mwi spec): pass-through, the
        // vocabulary is the engine's own.
        baresip_sys::Event::Presence { target, status } => {
            Some(EngineEvent::Presence { target, status })
        }
        baresip_sys::Event::MwiUpdate { unheard } => Some(EngineEvent::MwiUpdate { unheard }),
        // Session-level failures are not about any tracked call; the UI may
        // log them but they must not disturb the call state machines.
        baresip_sys::Event::SessionFailed(_) => None,
        // Lifecycle events are consumed by start()/stop().
        baresip_sys::Event::Ready
        | baresip_sys::Event::StartFailed(_)
        | baresip_sys::Event::LoopFailed(_)
        | baresip_sys::Event::Stopped => None,
    }
}

fn map_error(e: baresip_sys::Error) -> EngineError {
    match e {
        baresip_sys::Error::NoAccount => EngineError::NoAccount,
        baresip_sys::Error::NoCall | baresip_sys::Error::NoActiveCall => EngineError::NoActiveCall,
        other => EngineError::Failed(format!("{other:?}")),
    }
}

impl Default for BaresipEngine {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn classifies_401_and_403_as_auth_failure() {
        assert_eq!(
            classify_reg_failure("401 Unauthorized"),
            RegFailure::Authentication
        );
        assert_eq!(
            classify_reg_failure("403 Forbidden"),
            RegFailure::Authentication
        );
    }

    #[test]
    fn classifies_transport_errors_as_unreachable() {
        for text in [
            "Connection timed out",
            "Connection refused",
            "No route to host",
            "Name or service not known",
            "486 Busy Here",
        ] {
            assert_eq!(
                classify_reg_failure(text),
                RegFailure::Unreachable,
                "{text:?} must be unreachable"
            );
        }
    }

    /// The call id is the app's only handle on a call, so translating it
    /// away or renumbering it would break divert/reject by identity. The
    /// account id rides along on the account-attributed events.
    #[test]
    fn translates_call_events_but_drops_session_failures() {
        assert_eq!(
            translate_event(baresip_sys::Event::IncomingCall {
                ua: 3,
                id: 7,
                peer: "sip:a@b".into()
            }),
            Some(EngineEvent::IncomingCall {
                ua: 3,
                id: 7,
                peer: "sip:a@b".into()
            })
        );
        assert_eq!(
            translate_event(baresip_sys::Event::CallPlaced { ua: 3, id: 7 }),
            None,
            "the dial already bound its id synchronously"
        );
        assert_eq!(
            translate_event(baresip_sys::Event::CallRinging { id: 7 }),
            Some(EngineEvent::CallRinging { id: 7 })
        );
        assert_eq!(
            translate_event(baresip_sys::Event::CallProgress { id: 7 }),
            Some(EngineEvent::CallProgress { id: 7 })
        );
        assert_eq!(
            translate_event(baresip_sys::Event::CallEstablished { id: 7 }),
            Some(EngineEvent::CallEstablished { id: 7 })
        );
        assert_eq!(
            translate_event(baresip_sys::Event::CallClosed {
                id: 7,
                reason: "bye".into()
            }),
            Some(EngineEvent::CallClosed {
                id: 7,
                reason: "bye".into()
            })
        );
        assert_eq!(
            translate_event(baresip_sys::Event::Registering(3)),
            Some(EngineEvent::Registering(3))
        );
        assert_eq!(
            translate_event(baresip_sys::Event::RegisterFailed(
                3,
                "401 Unauthorized".into()
            )),
            Some(EngineEvent::RegisterFailed(3, RegFailure::Authentication))
        );
        assert_eq!(
            translate_event(baresip_sys::Event::TransferFailed {
                id: 7,
                reason: "486 Busy Here".into()
            }),
            Some(EngineEvent::TransferFailed {
                id: 7,
                reason: "486 Busy Here".into()
            })
        );
        assert_eq!(
            translate_event(baresip_sys::Event::SessionFailed("486 Max Calls".into())),
            None,
            "a rejected session must not end the active call"
        );
        assert_eq!(translate_event(baresip_sys::Event::Ready), None);
    }
}
