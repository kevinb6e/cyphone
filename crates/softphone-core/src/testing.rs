//! Shared test doubles, hidden from docs like [`crate::db::Db::memory`].
//!
//! [`FakeEngine`] implements the [`Engine`](crate::engine::Engine) seam so
//! Phone scenarios run headless; the core integration tests and the Tauri
//! host tests all drive it, so a scripting arm unused by one consumer is
//! still live for another. It is multi-account: account ids are minted from
//! 1, call ids from 1 (independently, like the real engine's).

use std::collections::HashSet;
use std::sync::{Arc, Mutex};

use crate::config::AccountConfig;
use crate::engine::{
    AudioCodec, AudioDevice, CallId, CallMetrics, Engine, EngineError, EngineEvent, EngineOptions,
    RegisterOutcome, UAId,
};
use crate::phone::Phone;

#[derive(Debug, Default)]
struct Inner {
    events: Vec<EngineEvent>,
    commands: Vec<FakeCommand>,
    add_error: Option<EngineError>,
    register_error: Option<EngineError>,
    /// The next `register_account` rebuilds the account and reports this
    /// fresh handle (the real engine's retry path), armed by
    /// [`FakeEngine::remap_next_register`].
    remap_register: Option<UAId>,
    divert_error: Option<EngineError>,
    /// Make every `subscribe_presence` fail (a server without presence).
    presence_error: Option<EngineError>,
    /// Make the next `transfer` fail once (the consultation leg died under
    /// the REFER, say).
    transfer_error: Option<EngineError>,
    /// Next account id to hand out, dense like the engine's.
    next_ua: UAId,
    /// Next call id to hand out, monotonic like the engine's.
    next_id: CallId,
    /// Calls whose media streams have not closed, mirroring the real engine's
    /// liveness rule for `call_metrics`.
    live_calls: HashSet<CallId>,
    /// The metrics `call_metrics` reports, armed by
    /// [`FakeEngine::set_metrics`] so a test can tell one call's reading
    /// from another's (codec and secure flags included).
    metrics: Option<CallMetrics>,
    /// Codecs the engine reports, armed by [`FakeEngine::set_codecs`].
    codecs: Vec<AudioCodec>,
}

/// Commands the phone sent to the engine, in order.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FakeCommand {
    /// Add an account (the engine mints the id and starts registration).
    AddAccount,
    /// Remove (deregister + tear down) the account with this id.
    RemoveAccount(UAId),
    /// (Re-)register the account with this id (the retry path).
    RegisterAccount(UAId),
    /// Add a call from the account with this id to this destination.
    PlaceCall(UAId, String),
    /// Answer the call with this id.
    Answer(CallId),
    /// Hang up the call with this id.
    Hangup(CallId),
    /// Mute the call with this id.
    SetMute(CallId, bool),
    /// Hold the call with this id.
    SetHold(CallId, bool),
    /// Send this DTMF digit on the call with this id.
    SendDtmf(CallId, char),
    /// Divert the call with this engine id to this target.
    Divert(CallId, String),
    /// Reject the call with this engine id with `486 Busy Here`.
    RejectBusy(CallId),
    /// Blind-transfer the call with this engine id to this target.
    Transfer(CallId, String),
    /// Complete an attended transfer: `id`'s peer gets a REFER with a
    /// `Replaces` header naming `source`'s dialog.
    TransferComplete(CallId, CallId),
    /// Hang up the call with this engine id (the consultation call).
    TransferCancel(CallId),
    /// Subscribe to this URI's presence.
    SubscribePresence(String),
}

/// Scripted test double. Cheap to clone: all state lives behind one `Arc`,
/// so tests keep one handle for assertions while the phone owns a clone.
/// `Arc<Mutex<_>>` (not `Rc`) because the engine seam requires `Send`.
#[derive(Debug, Clone, Default)]
pub struct FakeEngine {
    inner: Arc<Mutex<Inner>>,
}

impl FakeEngine {
    /// Queue an event to be handed out on the next poll.
    pub fn emit(&self, ev: EngineEvent) {
        let mut inner = self.inner.lock().unwrap();
        match &ev {
            EngineEvent::IncomingCall { id, .. } => {
                inner.live_calls.insert(*id);
            }
            EngineEvent::CallClosed { id, .. } => {
                inner.live_calls.remove(id);
            }
            _ => {}
        }
        inner.events.push(ev);
    }

    /// Commands received so far.
    pub fn commands(&self) -> Vec<FakeCommand> {
        self.inner.lock().unwrap().commands.clone()
    }

    /// Drop recorded commands (tests use this between phases).
    pub fn clear_commands(&self) {
        self.inner.lock().unwrap().commands.clear();
    }

    /// Make the next `add_account` fail once.
    pub fn fail_next_add(&self) {
        self.inner.lock().unwrap().add_error = Some(EngineError::Failed("add boom".into()));
    }

    /// Make the next `register_account` fail.
    pub fn fail_next_register(&self) {
        self.inner.lock().unwrap().register_error =
            Some(EngineError::Failed("register boom".into()));
    }

    /// Make the next `register_account` rebuild the account, reporting a
    /// fresh handle the way the real engine's retry does, so a test can
    /// watch the phone remap its bookkeeping.
    pub fn remap_next_register(&self) {
        let mut inner = self.inner.lock().unwrap();
        inner.next_ua += 1;
        inner.remap_register = Some(inner.next_ua);
    }

    /// Make the next `divert` fail, so a test can watch the phone fall back
    /// to rejecting the call.
    pub fn fail_next_divert(&self) {
        self.inner.lock().unwrap().divert_error = Some(EngineError::Failed("divert boom".into()));
    }

    /// Make the next blind transfer refuse, once.
    pub fn fail_next_transfer(&self, reason: &str) {
        self.inner.lock().unwrap().transfer_error = Some(EngineError::Failed(reason.into()));
    }

    /// Arm the codec list the engine reports via `audio_codecs`.
    pub fn set_codecs(&self, codecs: Vec<AudioCodec>) {
        self.inner.lock().unwrap().codecs = codecs;
    }

    /// Arm the metrics `call_metrics` reports for every live call, so a
    /// test can recognise one call's reading by its codec and secure flags.
    pub fn set_metrics(&self, metrics: CallMetrics) {
        self.inner.lock().unwrap().metrics = Some(metrics);
    }

    /// Make every presence subscription fail, as a server without presence
    /// support does.
    pub fn fail_presence_subscriptions(&self) {
        self.inner.lock().unwrap().presence_error =
            Some(EngineError::Failed("presence unsupported".into()));
    }
}

impl Engine for FakeEngine {
    fn start(&mut self, _options: EngineOptions) -> Result<(), EngineError> {
        Ok(())
    }

    fn stop(&mut self) {}

    fn add_account(&self, _config: &AccountConfig) -> Result<UAId, EngineError> {
        let mut inner = self.inner.lock().unwrap();
        if let Some(e) = inner.add_error.take() {
            return Err(e);
        }
        inner.next_ua += 1;
        let id = inner.next_ua;
        inner.commands.push(FakeCommand::AddAccount);
        // A real engine starts the registration as it accepts the account;
        // the fake mirrors that so the phone can rely on it.
        inner.events.push(EngineEvent::Registering(id));
        Ok(id)
    }

    fn remove_account(&self, id: UAId) -> Result<(), EngineError> {
        self.inner
            .lock()
            .unwrap()
            .commands
            .push(FakeCommand::RemoveAccount(id));
        Ok(())
    }

    fn register_account(
        &self,
        id: UAId,
        _config: &AccountConfig,
    ) -> Result<RegisterOutcome, EngineError> {
        let mut inner = self.inner.lock().unwrap();
        inner.commands.push(FakeCommand::RegisterAccount(id));
        if let Some(e) = inner.register_error.clone() {
            return Err(e);
        }
        // A retry that rebuilt the account: every later verb and event uses
        // the fresh handle.
        if let Some(fresh) = inner.remap_register.take() {
            inner.events.push(EngineEvent::Registering(fresh));
            return Ok(RegisterOutcome::RebuiltWithNewHandle(fresh));
        }
        inner.events.push(EngineEvent::Registering(id));
        Ok(RegisterOutcome::AlreadyRegistering)
    }

    fn place_call(&self, id: UAId, dest: &str) -> Result<CallId, EngineError> {
        let mut inner = self.inner.lock().unwrap();
        inner.next_id += 1;
        let call = inner.next_id;
        inner.live_calls.insert(call);
        inner
            .commands
            .push(FakeCommand::PlaceCall(id, dest.to_string()));
        Ok(call)
    }

    fn answer(&self, call: CallId) -> Result<(), EngineError> {
        self.inner
            .lock()
            .unwrap()
            .commands
            .push(FakeCommand::Answer(call));
        Ok(())
    }

    fn hangup(&self, call: CallId) -> Result<(), EngineError> {
        let mut inner = self.inner.lock().unwrap();
        inner.live_calls.remove(&call);
        inner.commands.push(FakeCommand::Hangup(call));
        Ok(())
    }

    fn set_mute(&self, call: CallId, muted: bool) -> Result<(), EngineError> {
        self.inner
            .lock()
            .unwrap()
            .commands
            .push(FakeCommand::SetMute(call, muted));
        Ok(())
    }

    fn set_hold(&self, call: CallId, hold: bool) -> Result<(), EngineError> {
        self.inner
            .lock()
            .unwrap()
            .commands
            .push(FakeCommand::SetHold(call, hold));
        Ok(())
    }

    fn send_dtmf(&self, call: CallId, digit: char) -> Result<(), EngineError> {
        self.inner
            .lock()
            .unwrap()
            .commands
            .push(FakeCommand::SendDtmf(call, digit));
        Ok(())
    }

    /// Diverting a ringing call, by engine id. Fails once if the test armed
    /// [`FakeEngine::fail_next_divert`], which is how the fallback path gets
    /// exercised without a SIP server.
    fn divert(&self, call: CallId, target: &str) -> Result<(), EngineError> {
        let mut inner = self.inner.lock().unwrap();
        inner
            .commands
            .push(FakeCommand::Divert(call, target.to_string()));
        if inner.divert_error.take().is_some() {
            return Err(EngineError::Failed("divert boom".into()));
        }
        // The real engine emits the close inside `ua_hangupf` on the same
        // thread (baresip-sys `exec_divert`), so the reading dies with the
        // divert rather than waiting for a close event that already fired.
        inner.live_calls.remove(&call);
        Ok(())
    }

    fn reject_busy(&self, call: CallId) -> Result<(), EngineError> {
        let mut inner = self.inner.lock().unwrap();
        inner.live_calls.remove(&call);
        inner.commands.push(FakeCommand::RejectBusy(call));
        Ok(())
    }

    fn transfer(&self, call: CallId, target: &str) -> Result<(), EngineError> {
        if let Some(err) = self.inner.lock().unwrap().transfer_error.take() {
            return Err(err);
        }
        self.inner
            .lock()
            .unwrap()
            .commands
            .push(FakeCommand::Transfer(call, target.to_string()));
        Ok(())
    }

    fn transfer_complete(&self, call: CallId, source: CallId) -> Result<(), EngineError> {
        // Unlike divert and transfer_cancel, this only sends a REFER with
        // Replaces: the real engine closes both legs asynchronously, each on
        // its own close event (baresip-sys `exec_transfer_complete`), so both
        // ids stay live here until those events arrive.
        self.inner
            .lock()
            .unwrap()
            .commands
            .push(FakeCommand::TransferComplete(call, source));
        Ok(())
    }

    fn transfer_cancel(&self, call: CallId) -> Result<(), EngineError> {
        let mut inner = self.inner.lock().unwrap();
        // A by-id hangup like `hangup` and `reject_busy`: the real engine
        // reports the close on the same thread (baresip-sys
        // `exec_transfer_cancel`).
        inner.live_calls.remove(&call);
        inner.commands.push(FakeCommand::TransferCancel(call));
        Ok(())
    }

    fn subscribe_presence(&self, target: &str) -> Result<(), EngineError> {
        let mut inner = self.inner.lock().unwrap();
        inner
            .commands
            .push(FakeCommand::SubscribePresence(target.to_string()));
        match inner.presence_error.clone() {
            Some(e) => Err(e),
            None => Ok(()),
        }
    }

    fn audio_devices(&self) -> Vec<AudioDevice> {
        Vec::new()
    }

    fn audio_codecs(&self) -> Vec<AudioCodec> {
        self.inner.lock().unwrap().codecs.clone()
    }

    /// The named live call's counters, keyed by id like the real engine: an
    /// unknown or ended id has nothing to measure, and each call's reading is
    /// its own (`rx_packets` carries the id, so a test can tell whose numbers
    /// arrived).
    fn call_metrics(&self, call: CallId) -> Option<CallMetrics> {
        let inner = self.inner.lock().unwrap();
        inner.live_calls.contains(&call).then(|| {
            inner.metrics.clone().unwrap_or_else(|| CallMetrics {
                rx_packets: call as u32,
                ..Default::default()
            })
        })
    }

    fn set_call_audio(
        &self,
        _input: Option<&str>,
        _output: Option<&str>,
    ) -> Result<(), EngineError> {
        Ok(())
    }

    fn poll_events(&self) -> Vec<EngineEvent> {
        std::mem::take(&mut self.inner.lock().unwrap().events)
    }
}

/// The default test account: alice @ sip.example.com, UDP, no extras.
pub fn account() -> AccountConfig {
    AccountConfig {
        server: "sip.example.com".into(),
        username: "alice".into(),
        password: "secret".into(),
        display_name: None,
        transport: crate::config::Transport::Udp,
        stun_server: None,
        codecs: Vec::new(),
        forwarding: Default::default(),
    }
}

/// A second test account: bob @ the same server. Same-store line for
/// two-account scenarios.
pub fn second_account() -> AccountConfig {
    AccountConfig {
        username: "bob".into(),
        ..account()
    }
}

/// A phone that has not registered anything yet, over a fresh fake.
pub fn unregistered() -> (Phone, FakeEngine) {
    let engine = FakeEngine::default();
    (Phone::new(Box::new(engine.clone())), engine)
}

/// A phone with one account registered (or attempting to), returning the
/// account's engine handle, with the register commands cleared so tests
/// assert only what happens next.
pub fn phone_with_config(config: AccountConfig) -> (Phone, FakeEngine, UAId) {
    let (mut phone, engine) = unregistered();
    let id = phone.register_account(config).unwrap();
    engine.emit(EngineEvent::Registered(id));
    phone.poll();
    engine.clear_commands();
    (phone, engine, id)
}

/// [`phone_with_config`] with the default [`account`].
pub fn phone() -> (Phone, FakeEngine, UAId) {
    phone_with_config(account())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::engine::RegisterOutcome;

    #[test]
    fn register_account_reports_already_registering_then_rebuilt_with_new_handle() {
        let engine = FakeEngine::default();
        let id = engine.add_account(&account()).unwrap();
        assert_eq!(id, 1, "ids are dense from 1");
        assert_eq!(
            engine.register_account(id, &account()).unwrap(),
            RegisterOutcome::AlreadyRegistering
        );
        engine.remap_next_register();
        assert_eq!(
            engine.register_account(id, &account()).unwrap(),
            RegisterOutcome::RebuiltWithNewHandle(2)
        );
    }
}
