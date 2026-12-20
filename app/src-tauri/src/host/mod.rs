//! Owns the [`softphone_core::phone::Phone`] on a dedicated thread.
//!
//! `Phone` needs exclusive `&mut` access, so it never sits behind a mutex
//! shared with the command threads. Instead it lives on one owner thread
//! (mirroring the baresip owner-thread rule): commands arrive over an mpsc
//! channel, poll ticks emit events over Tauri's event bus, and each command
//! answers on a one-shot reply channel so `invoke` round-trips complete.
//!
//! Layout: [`cmd`] is the command vocabulary, [`account`] the
//! credential-bearing operations, [`caller`] the peer-to-name resolution,
//! [`shell`] the desktop alerts and window/tray reactions to an event, and
//! this file the owner thread itself.

mod account;
mod caller;
mod cmd;
mod shell;
#[cfg(test)]
mod tests;

pub use cmd::Cmd;

use std::path::PathBuf;
use std::sync::mpsc::{channel, Receiver, RecvTimeoutError, Sender};
use std::sync::{Arc, Mutex};
use std::thread::{self, JoinHandle};
use std::time::Duration;

use softphone_core::call::CallState;
use softphone_core::persistence::{
    self, AccountPresence, FilePasswordStore, KeychainStore, PasswordStore,
};
use softphone_core::phone::{baresip_engine, Phone};
use softphone_core::{AudioMode, EngineOptions};
use tauri::{AppHandle, Emitter};

use crate::journal::{self, Journal};
use crate::model::{
    to_ui_event, to_ui_snapshot, AccountListItemDto, CallDto, CallMetricsDto, CallStateDto, EndDto,
    ShellStrings, UiError, UiEvent, UiSnapshot,
};
use std::collections::HashMap;

use account::{
    delete_account_on_owner, list_accounts_on_owner, save_account_on_owner,
    set_account_enabled_on_owner,
};
use caller::{caller_label, with_caller};
use shell::{post_alert, ring_and_ringback, shell_event, shell_strings, Alert, Notifier};

/// Tauri event name the webview listens on.
pub const EVENT: &str = "phone-event";

/// Idle sleep between poll ticks when nothing is happening.
const POLL_SLEEP: Duration = Duration::from_millis(200);

/// Poll ticks between live call measurements — five of them, so about once a
/// second. Fast enough that a panel feels live, slow enough that it is not a
/// round trip to the engine several times a second for numbers a human reads.
const METRICS_TICKS: u32 = 5;

/// Account settings for the setup form, as the webview submits them — the
/// shared core shape, so both shells read the same form (password optional:
/// empty means "keep the stored one" on edit, required when none is stored).
pub use softphone_core::persistence::AccountForm;

/// Handle for the phone owner thread.
pub struct PhoneHost {
    tx: Sender<Cmd>,
    join: Mutex<Option<JoinHandle<()>>>,
    /// Where a command's failure is recorded on its way out. Held here rather
    /// than recorded by each command, so every command routes through it and a
    /// command added later cannot forget to.
    journal: Arc<Journal>,
}

impl PhoneHost {
    /// Start the audio engine and spawn the owner thread. The engine is
    /// started here so a missing audio device fails fast, before any window
    /// logic runs.
    pub fn spawn(app: AppHandle, journal: Arc<Journal>) -> Result<Self, String> {
        let mut phone = Phone::new(baresip_engine());
        phone
            .start(EngineOptions {
                af: softphone_core::engine::NetAf::Auto,
                audio: AudioMode::Native,
                ..Default::default()
            })
            .map_err(|e| format!("cannot start audio engine: {e}"))?;

        let dir = persistence::default_config_dir();
        // v2: open the history/contacts DB next to account.json. Failure is
        // non-fatal — the app still calls, just without recents/contacts.
        match softphone_core::db::Db::open(&dir) {
            Ok(db) => {
                match db.lock() {
                    Ok(conn) => {
                        let _ = softphone_core::history::create_table(&conn);
                        let _ = softphone_core::contacts::create_table(&conn);
                    }
                    Err(e) => eprintln!("[phone] cannot lock db: {e}"),
                }
                phone = phone.with_db(std::sync::Arc::new(db));
            }
            Err(e) => eprintln!("[phone] cannot open db: {e}"),
        }
        let store: Box<dyn PasswordStore> = Box::new(FilePasswordStore::new(&dir));
        // Restore from the OS keychain into the file store when the file
        // lacks the username (legacy upgrade / Keychain-backup backfill).
        // Read failure is logged and skipped — never fails spawn.
        if let Some(user) =
            persistence::restore_password_from_keychain(&dir, &KeychainStore::default())
        {
            eprintln!("[phone] restored password for {user} from keychain into file store");
        }
        // One-time migration from the legacy single-account layout. The
        // password is already in the file store (keyed by username), so this
        // only moves the config and marks the account enabled.
        if let Some(id) = persistence::migrate_legacy_account(&dir) {
            eprintln!("[phone] migrated legacy account.json to accounts/{id}.json");
        }
        let (tx, rx) = channel();
        let (ready_tx, ready_rx) = channel::<()>();
        let app2 = app.clone();
        let journal2 = journal.clone();
        let join = thread::spawn(move || {
            let mut notifier = Notifier::default();
            // The per-event bookkeeping lives in `EventBook` so the
            // owner-loop boundary tests drive the same wiring this closure
            // runs, not a copy of it.
            let mut book = EventBook::default();
            Self::owner_loop(phone, rx, ready_tx, dir, store, move |ev: UiEvent| {
                #[cfg(debug_assertions)]
                eprintln!("[phone] {ev:?}");
                // The failure tone is Tauri-coupled, so it stays here:
                // `wire_event` reports the classes of the call-ended events
                // it handled; the journal entry is separate and
                // connection-gated, and each class sounds its own pattern.
                for class in wire_event(
                    &ev,
                    &mut notifier,
                    &shell_strings(&app2),
                    &mut book,
                    &journal2,
                    // The mirror, not `window.is_focused()`: the owner thread
                    // must not block on the main thread (it is joined from
                    // there on quit).
                    || crate::window_focused(&app2),
                    |alert| post_alert(&app2, alert),
                    // A call that arrives while the window is closed has to be
                    // answerable, so an incoming call is the one event that
                    // pulls the window back. Everything else stays in the tray:
                    // a phone that interrupts you to tell you a call ended is
                    // worse than one that waits to be opened.
                    || crate::show_main_window(&app2),
                ) {
                    crate::play_failure(&app2, &class);
                }
                if let UiEvent::Snapshot { state } = &ev {
                    crate::update_tray(
                        &app2,
                        state
                            .accounts
                            .iter()
                            .any(|a| matches!(a.state, crate::model::AccountDto::Registered)),
                        state
                            .calls
                            .iter()
                            .any(|c| matches!(c.state, CallStateDto::Incoming)),
                    );
                    // The ring and the ringback are decided together (see
                    // `ring_and_ringback`): the call-control spec forbids the
                    // two sounding at the same time, so with several lines up
                    // an incoming ring suppresses any outgoing ringback. Each
                    // tone still follows its own call's marker, so it stops
                    // the moment that call is answered, closed or hung up.
                    let (ring, ringback) = ring_and_ringback(&state.calls);
                    crate::set_ring(&app2, ring);
                    crate::set_ringback(&app2, ringback);
                }

                let _ = app2.emit(EVENT, ev);
            });
        });
        ready_rx
            .recv()
            .map_err(|_| "phone thread died during startup".to_string())?;
        Ok(Self {
            tx,
            join: Mutex::new(Some(join)),
            journal,
        })
    }

    /// The phone owner loop, generic over the event sink so tests can run
    /// it headlessly with a channel instead of a Tauri `AppHandle`. `dir`
    /// and `store` are injected the same way, so tests never touch the real
    /// config dir or the OS keychain.
    fn owner_loop<F>(
        mut phone: Phone,
        rx: Receiver<Cmd>,
        ready: Sender<()>,
        dir: PathBuf,
        store: Box<dyn PasswordStore>,
        mut emit: F,
    ) where
        F: FnMut(UiEvent),
    {
        // sip-account spec, multi-account port: every enabled AOR registers
        // on start. The core merge elects the first enabled row as each
        // AOR's owner; a later duplicate is skipped before the core upsert
        // can replace the first row's config. Failures surface as notices
        // and never abort unrelated lines. A merge failure degrades to the
        // per-account reads below, which still report each broken line.
        let merged = persistence::merged_accounts(&dir, &[]).unwrap_or_default();
        for id in persistence::load_settings(&dir).enabled_accounts {
            if let Some(row) = merged.iter().find(|row| row.id == id) {
                if matches!(row.presence, AccountPresence::DuplicateOf(_)) {
                    emit(UiEvent::Notice {
                        code: Some("error.accountDuplicate".into()),
                        detail: Some(format!(
                            "enabled account {id} duplicates sip:{}@{}; the first enabled row keeps the UA",
                            row.stored.username, row.stored.server
                        )),
                    });
                    continue;
                }
            }
            match persistence::get_account(&dir, &id, store.as_ref()) {
                Some(Ok(config)) => {
                    if let Err(e) = phone.register_account(config) {
                        // The shell's half is a phrase from the window's table;
                        // the engine's half is whatever it said.
                        emit(UiEvent::Notice {
                            code: Some("error.registrationFailed".into()),
                            detail: Some(e.to_string()),
                        });
                    }
                }
                Some(Err(e)) => emit(UiEvent::Notice {
                    code: Some("error.accountUnreadable".into()),
                    detail: Some(e),
                }),
                None => emit(UiEvent::Notice {
                    code: Some("error.accountUnreadable".into()),
                    detail: Some(format!("enabled account {id} not found on disk")),
                }),
            }
        }
        let _ = ready.send(());

        let mut metrics_tick = 0u32;
        loop {
            let mut shutting_down = false;
            // Shape shared with softphone-ffi/src/lib.rs: recv_timeout for
            // the first command, then try_iter() for the rest, then poll.
            // Draining before sleeping cost every round-trip up to 200 ms.
            let first = match rx.recv_timeout(POLL_SLEEP) {
                Ok(cmd) => Some(cmd),
                Err(RecvTimeoutError::Timeout) => None,
                Err(RecvTimeoutError::Disconnected) => {
                    std::thread::sleep(POLL_SLEEP);
                    None
                }
            };
            for cmd in first.into_iter().chain(rx.try_iter()) {
                match cmd {
                    Cmd::GetSnapshot { reply } => {
                        #[cfg(debug_assertions)]
                        eprintln!("[phone] snapshot served to the webview");
                        let _ = reply.send(Ok(to_ui_snapshot(&phone.snapshot())));
                    }
                    Cmd::PlaceCall { ua, dest, reply } => {
                        let _ = reply.send(
                            phone
                                .place_call(ua, dest)
                                .map(|c| c.to_string())
                                .map_err(|e| UiError::passthrough(e.to_string())),
                        );
                    }
                    Cmd::Answer { call, reply } => {
                        let _ = reply.send(
                            phone
                                .answer(call)
                                .map_err(|e| UiError::passthrough(e.to_string())),
                        );
                    }
                    Cmd::Reject { call, reply } => {
                        let _ = reply.send(
                            phone
                                .reject(call)
                                .map_err(|e| UiError::passthrough(e.to_string())),
                        );
                    }
                    Cmd::Hangup { call, reply } => {
                        let _ = reply.send(
                            phone
                                .hangup(call)
                                .map_err(|e| UiError::passthrough(e.to_string())),
                        );
                    }
                    Cmd::ToggleMute { call, reply } => {
                        let _ = reply.send(
                            phone
                                .toggle_mute(call)
                                .map_err(|e| UiError::passthrough(e.to_string())),
                        );
                    }
                    Cmd::ToggleHold { call, reply } => {
                        let _ = reply.send(
                            phone
                                .toggle_hold(call)
                                .map_err(|e| UiError::passthrough(e.to_string())),
                        );
                    }
                    Cmd::SendDtmf { call, digit, reply } => {
                        let _ = reply.send(
                            phone
                                .send_dtmf(call, digit)
                                .map_err(|e| UiError::passthrough(e.to_string())),
                        );
                    }
                    Cmd::ListCalls { reply } => {
                        let _ = reply.send(Ok(to_ui_snapshot(&phone.snapshot()).calls));
                    }
                    Cmd::Transfer { call, dest, reply } => {
                        let _ = reply.send(
                            phone
                                .transfer(call, dest)
                                .map_err(|e| UiError::passthrough(e.to_string())),
                        );
                    }
                    Cmd::TransferConsult { call, dest, reply } => {
                        let _ = reply.send(
                            phone
                                .transfer_consult(call, dest)
                                .map_err(|e| UiError::passthrough(e.to_string())),
                        );
                    }
                    Cmd::TransferComplete { call, reply } => {
                        let _ = reply.send(
                            phone
                                .transfer_complete(call)
                                .map_err(|e| UiError::passthrough(e.to_string())),
                        );
                    }
                    Cmd::TransferCancel { call, reply } => {
                        let _ = reply.send(
                            phone
                                .transfer_cancel(call)
                                .map_err(|e| UiError::passthrough(e.to_string())),
                        );
                    }
                    Cmd::AudioDevices { reply } => {
                        let _ = reply.send(Ok(phone
                            .audio_devices()
                            .iter()
                            .map(crate::model::AudioDeviceDto::from)
                            .collect()));
                    }
                    Cmd::AudioCodecs { reply } => {
                        let _ = reply.send(Ok(phone
                            .audio_codecs()
                            .iter()
                            .map(crate::model::CodecDto::from)
                            .collect()));
                    }
                    Cmd::SetCallAudio {
                        input,
                        output,
                        reply,
                    } => {
                        let _ = reply.send(
                            phone
                                .set_call_audio(input.as_deref(), output.as_deref())
                                .map_err(|e| UiError::passthrough(e.to_string())),
                        );
                    }
                    Cmd::Recents { limit, reply } => {
                        let dtos = phone
                            .recent_calls(limit)
                            .iter()
                            .map(crate::model::RecentCallDto::from)
                            .collect();
                        let _ = reply.send(Ok(dtos));
                    }
                    Cmd::ClearHistory { reply } => {
                        let _ = reply.send(phone.clear_history().map_err(UiError::passthrough));
                    }
                    Cmd::ListContacts { reply } => {
                        let dtos = phone
                            .list_contacts()
                            .iter()
                            .map(crate::model::ContactDto::from)
                            .collect();
                        let _ = reply.send(Ok(dtos));
                    }
                    Cmd::AddContact {
                        name,
                        number,
                        favorite,
                        reply,
                    } => {
                        let _ = reply.send(
                            phone
                                .add_contact(&name, &number, favorite)
                                .map(|c| crate::model::ContactDto::from(&c))
                                .map_err(UiError::from),
                        );
                    }
                    Cmd::UpdateContact {
                        id,
                        name,
                        number,
                        favorite,
                        reply,
                    } => {
                        let _ = reply.send(
                            phone
                                .update_contact(id, &name, &number, favorite)
                                .map_err(UiError::from),
                        );
                    }
                    Cmd::DeleteContact { id, reply } => {
                        let _ = reply.send(phone.delete_contact(id).map_err(UiError::from));
                    }
                    Cmd::ListAccounts { reply } => {
                        let _ = reply.send(list_accounts_on_owner(&phone, &dir, store.as_ref()));
                    }
                    Cmd::SaveAccount { id, form, reply } => {
                        let _ = reply.send(save_account_on_owner(
                            &mut phone,
                            &dir,
                            store.as_ref(),
                            id.as_deref(),
                            form,
                        ));
                    }
                    Cmd::DeleteAccount { id, reply } => {
                        let _ = reply.send(delete_account_on_owner(
                            &mut phone,
                            &dir,
                            store.as_ref(),
                            &id,
                        ));
                    }
                    Cmd::SetAccountEnabled { id, enabled, reply } => {
                        let _ = reply.send(set_account_enabled_on_owner(
                            &mut phone,
                            &dir,
                            store.as_ref(),
                            &id,
                            enabled,
                        ));
                    }
                    Cmd::Shutdown => {
                        shutting_down = true;
                        break;
                    }
                }
            }
            if shutting_down {
                break;
            }
            for ev in phone.poll() {
                if let Some(ui) = to_ui_event(ev) {
                    emit(with_caller(&phone, ui));
                }
            }

            // Live quality, about once a second for as long as a call is up.
            // A snapshot would never carry it: snapshots are emitted when state
            // *changes*, and a call that is simply working does not change, so
            // a panel reading one would show the call's first second forever.
            // The shell's `currentCall()` is the newest live call. Measure
            // that same Active/Held call by id so its panel gets its own
            // counters rather than an older call's.
            let measured = phone
                .call_ids()
                .into_iter()
                .rev()
                .find(|&c| matches!(phone.call_state(c), CallState::Active | CallState::Held));
            if let Some(call) = measured {
                metrics_tick += 1;
                if metrics_tick >= METRICS_TICKS {
                    metrics_tick = 0;
                    if let Some(metrics) = phone.call_metrics(call) {
                        emit(UiEvent::CallMetrics {
                            call: call.to_string(),
                            metrics: CallMetricsDto::from(&metrics),
                        });
                    }
                }
            } else {
                metrics_tick = 0;
            }
        }

        // Unregister every live line on quit (sip-account spec), then
        // release the engine.
        for ua in phone.account_ids() {
            let _ = phone.unregister(ua);
        }
        let _ = phone.poll();
        phone.stop();
    }

    fn roundtrip<T>(
        &self,
        make: impl FnOnce(Sender<Result<T, UiError>>) -> Cmd,
    ) -> Result<T, UiError> {
        let (tx, rx) = channel();
        self.tx
            .send(make(tx))
            .map_err(|_| self.journal.note(UiError::plain("error.coreUnreachable")))?;
        match rx
            .recv()
            .map_err(|_| self.journal.note(UiError::plain("error.coreUnreachable")))?
        {
            Ok(value) => Ok(value),
            // One place, so every command that fails is in the journal whether
            // or not whoever wrote it remembered to say so.
            Err(e) => Err(self.journal.note(e)),
        }
    }

    pub fn get_snapshot(&self) -> Result<UiSnapshot, UiError> {
        self.roundtrip(|reply| Cmd::GetSnapshot { reply })
    }

    pub fn list_accounts(&self) -> Result<Vec<AccountListItemDto>, UiError> {
        self.roundtrip(|reply| Cmd::ListAccounts { reply })
    }

    pub fn save_account(&self, id: Option<String>, form: AccountForm) -> Result<String, UiError> {
        self.roundtrip(|reply| Cmd::SaveAccount { id, form, reply })
    }

    pub fn delete_account(&self, id: String) -> Result<(), UiError> {
        self.roundtrip(|reply| Cmd::DeleteAccount { id, reply })
    }

    pub fn set_account_enabled(&self, id: String, enabled: bool) -> Result<(), UiError> {
        self.roundtrip(|reply| Cmd::SetAccountEnabled { id, enabled, reply })
    }

    /// Place a call from the named account; answers with the new call id.
    pub fn place_call(&self, ua: u64, dest: String) -> Result<String, UiError> {
        self.roundtrip(|reply| Cmd::PlaceCall { ua, dest, reply })
    }

    pub fn answer(&self, call: u64) -> Result<(), UiError> {
        self.roundtrip(|reply| Cmd::Answer { call, reply })
    }

    pub fn reject(&self, call: u64) -> Result<(), UiError> {
        self.roundtrip(|reply| Cmd::Reject { call, reply })
    }

    pub fn hangup(&self, call: u64) -> Result<(), UiError> {
        self.roundtrip(|reply| Cmd::Hangup { call, reply })
    }

    pub fn toggle_mute(&self, call: u64) -> Result<(), UiError> {
        self.roundtrip(|reply| Cmd::ToggleMute { call, reply })
    }

    pub fn toggle_hold(&self, call: u64) -> Result<(), UiError> {
        self.roundtrip(|reply| Cmd::ToggleHold { call, reply })
    }

    pub fn send_dtmf(&self, call: u64, digit: char) -> Result<(), UiError> {
        self.roundtrip(|reply| Cmd::SendDtmf { call, digit, reply })
    }

    pub fn list_calls(&self) -> Result<Vec<CallDto>, UiError> {
        self.roundtrip(|reply| Cmd::ListCalls { reply })
    }

    pub fn transfer(&self, call: u64, dest: String) -> Result<(), UiError> {
        self.roundtrip(|reply| Cmd::Transfer { call, dest, reply })
    }

    pub fn transfer_consult(&self, call: u64, dest: String) -> Result<(), UiError> {
        self.roundtrip(|reply| Cmd::TransferConsult { call, dest, reply })
    }

    pub fn transfer_complete(&self, call: u64) -> Result<(), UiError> {
        self.roundtrip(|reply| Cmd::TransferComplete { call, reply })
    }

    pub fn transfer_cancel(&self, call: u64) -> Result<(), UiError> {
        self.roundtrip(|reply| Cmd::TransferCancel { call, reply })
    }

    /// Devices that can carry a call, empty rather than an error when the
    /// owner thread is gone: a dead shell draws an empty picker, not an alert.
    pub fn audio_devices(&self) -> Vec<crate::model::AudioDeviceDto> {
        self.roundtrip(|reply| Cmd::AudioDevices { reply })
            .unwrap_or_default()
    }

    /// The audio codecs this build registered, in engine order. Same policy
    /// as `audio_devices`.
    pub fn audio_codecs(&self) -> Vec<crate::model::CodecDto> {
        self.roundtrip(|reply| Cmd::AudioCodecs { reply })
            .unwrap_or_default()
    }
    pub fn set_call_audio(
        &self,
        input: Option<String>,
        output: Option<String>,
    ) -> Result<(), UiError> {
        self.roundtrip(|reply| Cmd::SetCallAudio {
            input,
            output,
            reply,
        })
    }

    pub fn recent_calls(&self, limit: usize) -> Result<Vec<crate::model::RecentCallDto>, UiError> {
        self.roundtrip(|reply| Cmd::Recents { limit, reply })
    }

    pub fn clear_history(&self) -> Result<(), UiError> {
        self.roundtrip(|reply| Cmd::ClearHistory { reply })
    }

    pub fn list_contacts(&self) -> Result<Vec<crate::model::ContactDto>, UiError> {
        self.roundtrip(|reply| Cmd::ListContacts { reply })
    }

    pub fn add_contact(
        &self,
        name: &str,
        number: &str,
        favorite: bool,
    ) -> Result<crate::model::ContactDto, UiError> {
        self.roundtrip(|reply| Cmd::AddContact {
            name: name.into(),
            number: number.into(),
            favorite,
            reply,
        })
    }

    pub fn update_contact(
        &self,
        id: i64,
        name: &str,
        number: &str,
        favorite: bool,
    ) -> Result<(), UiError> {
        self.roundtrip(|reply| Cmd::UpdateContact {
            id,
            name: name.into(),
            number: number.into(),
            favorite,
            reply,
        })
    }

    pub fn delete_contact(&self, id: i64) -> Result<(), UiError> {
        self.roundtrip(|reply| Cmd::DeleteContact { id, reply })
    }

    /// Ask the owner thread to unregister and stop, then join it.
    pub fn shutdown(&self) {
        let _ = self.tx.send(Cmd::Shutdown);
        if let Some(join) = self.join.lock().unwrap().take() {
            let _ = join.join();
        }
    }
}

/// The bookkeeping the owner thread carries between events: the last
/// metrics reading per call. Everything else the journal needs — direction,
/// connection, duration, refusal — rides the event that reports it
/// (ticket #41), so there is no per-call state to reconstruct from
/// snapshots. Extracted from `spawn`'s event closure so the owner-loop
/// boundary tests drive the same wiring the production shell runs rather
/// than a copy of it; everything here is headless (the Tauri-coupled
/// reactions stay in `spawn`'s closure).
#[derive(Default)]
struct EventBook {
    /// The last measurement for each call, keyed by CallDto.id. The counters
    /// belong to one media stream, so simultaneous calls must not lend their
    /// final codec/secure flags to one another.
    readings: HashMap<String, CallMetricsDto>,
}

impl EventBook {
    /// Record what one event owes the journal. What the user is shown goes
    /// in the journal as it is shown, and nothing else does (error-log
    /// spec). Returns the classes of the call-ended events it handled —
    /// every `EndDto::Failed` event, whether or not a journal entry was
    /// recorded (the entry is separate and connection-gated) — so the
    /// Tauri-coupled caller can play each one's tone (the book itself
    /// stays headless).
    fn observe(&mut self, ev: &UiEvent, journal: &Journal) -> Vec<String> {
        let mut failed_classes = Vec::new();
        if let UiEvent::Notice { code, detail } = ev {
            if let Some(entry) = journal::Entry::failure(code.clone(), detail.clone()) {
                journal.record(entry);
            }
        }
        // A registration refusal is recorded from its failure event
        // (ticket #41). The failed state then repeats on every snapshot;
        // the event's once-per-refusal delivery is what keeps the journal
        // to one entry, so no snapshot diffing (and no carried set) is
        // needed here.
        if let UiEvent::RegistrationFailed { code, .. } = ev {
            if let Some(entry) = journal::Entry::failure(Some(format!("reason.{code}")), None) {
                journal.record(entry);
            }
        }
        if let UiEvent::CallMetrics { call, metrics } = ev {
            self.readings.insert(call.clone(), metrics.clone());
        }
        // The ended event carries direction, connection and the
        // core-recorded duration, so a call that connected and is now over
        // gets one entry with what it was and how it went, and the failure
        // tone plays for a failed call whether or not it connected. A call
        // that never connected is the history's business, not a diagnostic:
        // nothing was negotiated and nothing was measured (error-log
        // spec). With several live calls the entry names the ended one's
        // own peer, not "the current call" (there is no such thing). The
        // only fact the event cannot carry is the last media reading, so
        // the book still keeps (and here takes) that one per call.
        if let UiEvent::CallEnded {
            call,
            peer,
            end,
            direction,
            connected,
            duration_secs,
            ..
        } = ev
        {
            let reading = self.readings.remove(call);
            if let EndDto::Failed { class, .. } = end {
                failed_classes.push(class.clone());
            }
            if *connected {
                journal.record(journal::Entry::call(
                    caller_label(peer).to_string(),
                    direction.clone(),
                    *duration_secs,
                    reading.as_ref().and_then(|m| m.tx_codec.clone()),
                    reading.is_some_and(|m| m.secure),
                ));
            }
        }
        if let UiEvent::Snapshot { state } = ev {
            prune_readings(&mut self.readings, &state.calls);
        }
        failed_classes
    }
}

/// The per-event composition every owner loop runs, in production and in
/// the boundary tests alike: the shell's reactions (alerts, window raise)
/// first, then the `EventBook` journal bookkeeping. The probe sinks are
/// parameters so the tests inject headless ones instead of the
/// Tauri-coupled ones and cannot drift from the production wiring.
///
/// The argument count is the wiring itself — event, notifier, strings,
/// book, journal and the three probe sinks — not a sign of a missing
/// abstraction; grouping them would only hide the seams the tests inject.
/// Returns the classes of the ended events the book handled (the journal
/// entry is separate and connection-gated), so the production caller can
/// play each one's tone (the tests ignore them).
#[allow(clippy::too_many_arguments)]
fn wire_event<Focus, Post, Raise>(
    ev: &UiEvent,
    notifier: &mut Notifier,
    strings: &ShellStrings,
    book: &mut EventBook,
    journal: &Journal,
    focus: Focus,
    post: Post,
    raise: Raise,
) -> Vec<String>
where
    Focus: FnOnce() -> bool,
    Post: FnMut(Alert),
    Raise: FnOnce(),
{
    shell_event(ev, notifier, strings, focus, post, raise);
    book.observe(ev, journal)
}

/// Drop readings for calls the snapshot no longer carries. An ended call's
/// reading is taken by its ended event, which the poll delivers before the
/// snapshot that still shows its Ended row; a call with no row at all (and
/// no ended event to take it) must not leave its counters behind, or the
/// map would grow by one entry per measured call for the process lifetime.
fn prune_readings(readings: &mut HashMap<String, CallMetricsDto>, calls: &[CallDto]) {
    readings.retain(|id, _| calls.iter().any(|c| &c.id == id));
}
