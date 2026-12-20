//! Use-case facade (design.md Decision 3).
//!
//! [`Phone`] is the single public entry point the UI talks to: it owns the
//! per-account registration state machines and the per-call machines plus
//! the engine (behind the [`Engine`] seam), applies UI intents through
//! use-case methods, and translates engine events into machine inputs. A
//! poll tick drains the engine, feeds the machines, and returns
//! [`PhoneEvent`]s the UI renders.
//!
//! Multi-account design (multi-account-port design.md): registration state
//! lives in a map keyed by engine handle ([`UAId`]) and call state in a map
//! keyed by call token ([`CallId`]), so every enabled account registers
//! independently — its own retry timer, forwarding rules, presence
//! subscriptions and MWI feed — and every call is tracked and controlled
//! independently.

use std::collections::HashMap;
use std::time::Instant;

use crate::account::{AccountRegistration, AccountState, RegEffect, RegFailure, RegInput};
use crate::call::{CallDirection, CallEffect, CallEnd, CallInput, CallMachine, CallState};
use crate::config::{AccountConfig, ConfigError};
use crate::engine::{
    AudioMode, CallId, CallStatus, Engine, EngineError, EngineOptions, NetAf, PhoneEvent,
    RegisterOutcome, StateSnapshot, UAId,
};

/// Per-account record: the config (used by retry to re-register) plus the
/// registration machine, keyed by engine handle. The machine owns the
/// retry due time; the facade only asks it.
#[derive(Debug, Clone)]
struct AccountRecord {
    config: AccountConfig,
    state: AccountRegistration,
}

/// The no-answer deadline of an incoming ring: when it started, and
/// whether it already fired. `Fired` is its own state, distinct from
/// `NotArmed` (an outgoing call, never armed), so one ring diverts at
/// most once without overloading an `Option`'s `None`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum RingDeadline {
    NotArmed,
    Armed(Instant),
    Fired,
}

/// Whether an ended call has been written to history yet. Its own state,
/// so a repeated close cannot write a second row — and the call's start
/// time stays what it is instead of doubling as this marker.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum HistoryLogState {
    NotYetLogged,
    Logged,
}

/// Per-call record: the machine plus the metadata used for history and the
/// snapshot (owning account, peer, direction, started time, no-answer
/// deadline). A redirect target is the machine's, on its outgoing state.
#[derive(Debug, Clone)]
struct CallRecord {
    machine: CallMachine,
    account_id: UAId,
    account_address: String,
    peer: String,
    /// When the call started ringing/dialing (for the history timestamp and
    /// the duration). Immutable for the life of the record.
    started_at: std::time::SystemTime,
    /// Whether this call's end has been logged to history yet; see
    /// [`HistoryLogState`].
    history_log: HistoryLogState,
    /// The call began as an incoming ring (for history direction).
    incoming: bool,
    /// The no-answer forwarding deadline for this call (see
    /// [`RingDeadline`]), against the monotonic clock a tick is driven
    /// with.
    ring_deadline: RingDeadline,
}

/// One ended call's snapshot row, stamped with the poll generation
/// current when the call ended. The poll that starts at that generation
/// carries the row; the next poll drops it at its start. The shells still
/// read an `ended` row to show the reason and post a missed-call
/// notification; keeping it out of `calls` means a concurrent live call
/// keeps its own verbs.
#[derive(Debug, Clone)]
struct EndedRow {
    status: CallStatus,
    generation: u64,
}

/// Facade over the account/call machines + engine.
pub struct Phone {
    engine: Box<dyn Engine>,
    /// Per-account registration state keyed by engine handle. Each account
    /// has an independent lifecycle (state, retries, credentials).
    accounts: HashMap<UAId, AccountRecord>,
    /// Per-call state keyed by call token.
    calls: HashMap<CallId, CallRecord>,
    /// Ended rows awaiting retirement, each stamped with its poll
    /// generation (see [`EndedRow`]). A shell that calls `snapshot()`
    /// after `poll()` still sees the rows that poll carried, because
    /// retirement happens only at a poll's start.
    ended_rows: Vec<EndedRow>,
    /// The current poll generation: advanced at the end of every
    /// `poll_at`, so a row stamped with the ending generation retires at
    /// the start of the next poll.
    poll_generation: u64,
    /// Last snapshot emitted, so unchanged polls stay quiet.
    last_snapshot: StateSnapshot,
    /// Events produced by synchronous intents (local hangup / reject) that
    /// the next `poll()` must surface, so the UI learns the call ended even
    /// though the engine suppresses its `CallClosed` echo.
    pending_events: Vec<PhoneEvent>,
    /// SQLite history + contacts. `None` in unit tests that don't need it
    /// (use [`Phone::with_db`] to attach one).
    db: Option<std::sync::Arc<crate::db::Db>>,
    /// Unheard voicemail messages, from the server's `message-summary`
    /// notifications (presence-mwi spec). Not a guess: only a notification
    /// moves it. Engine-global — see [`StateSnapshot::voicemail_unheard`].
    voicemail_unheard: u32,
    /// Presence subscriptions this phone asked for, as `(URI, contact id)`:
    /// the subscription is by URI and the update has to come back to a
    /// contact (presence-mwi spec). Contacts are global (one address book);
    /// every enabled account's registration re-asks for them.
    presence_targets: Vec<(String, i64)>,
}

/// Errors the facade can produce.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PhoneError {
    /// The account configuration was rejected.
    Config(ConfigError),
    /// The engine refused the operation.
    Engine(EngineError),
    /// DTMF needs a live call; there is none (idle, outgoing, ringing,
    /// held, ended), so the key would go nowhere.
    NotActive,
    /// Not a DTMF key (only 0-9, `*`, `#` are).
    InvalidDigit(char),
}

impl std::fmt::Display for PhoneError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            PhoneError::Config(e) => write!(f, "{e}"),
            PhoneError::Engine(e) => write!(f, "{e}"),
            PhoneError::NotActive => write!(f, "cannot send DTMF: the call is not active"),
            PhoneError::InvalidDigit(d) => {
                write!(f, "not a DTMF key: {d:?} (only 0-9, *, #)")
            }
        }
    }
}

impl std::error::Error for PhoneError {}

impl From<ConfigError> for PhoneError {
    fn from(e: ConfigError) -> Self {
        PhoneError::Config(e)
    }
}

impl From<EngineError> for PhoneError {
    fn from(e: EngineError) -> Self {
        PhoneError::Engine(e)
    }
}

/// The reason a failed transfer shows: the engine's own words when it gave
/// any, since the user has to decide what to do about it.
fn transfer_reason(err: &EngineError) -> String {
    match err {
        EngineError::Failed(reason) => reason.clone(),
        other => other.to_string(),
    }
}

impl Phone {
    /// Build a phone over an engine. Production uses [`baresip_engine`];
    /// tests inject a fake.
    pub fn new(engine: Box<dyn Engine>) -> Self {
        Self {
            engine,
            accounts: HashMap::new(),
            calls: HashMap::new(),
            ended_rows: Vec::new(),
            poll_generation: 0,
            last_snapshot: StateSnapshot::default(),
            pending_events: Vec::new(),
            db: None,
            voicemail_unheard: 0,
            presence_targets: Vec::new(),
        }
    }

    /// Attach a SQLite store for call history + contacts (v2). Production
    /// passes [`crate::db::Db::open`]; tests pass `Db::memory` (test builds
    /// only, behind the `test-support` feature).
    pub fn with_db(mut self, db: std::sync::Arc<crate::db::Db>) -> Self {
        self.db = Some(db);
        self
    }

    /// Recent calls, newest first. Empty without a DB (unit tests).
    pub fn recent_calls(&self, limit: usize) -> Vec<crate::history::RecentCall> {
        let Some(db) = &self.db else {
            return Vec::new();
        };
        let Ok(conn) = db.lock() else {
            return Vec::new();
        };
        crate::history::recent_calls(&conn, limit).unwrap_or_default()
    }

    /// All contacts. Empty without a DB.
    pub fn list_contacts(&self) -> Vec<crate::contacts::Contact> {
        let Some(db) = &self.db else {
            return Vec::new();
        };
        let Ok(conn) = db.lock() else {
            return Vec::new();
        };
        crate::contacts::list(&conn).unwrap_or_default()
    }

    pub fn add_contact(
        &mut self,
        name: &str,
        number: &str,
        favorite: bool,
    ) -> Result<crate::contacts::Contact, String> {
        let db = self.db.as_ref().ok_or("no contact store")?;
        let contact = {
            let conn = db.lock()?;
            crate::contacts::add(&conn, name, number, favorite)?
        };
        // A new SIP-addressed contact is watched from now, not from the next
        // registration (presence-mwi spec).
        self.subscribe_presence_contacts();
        Ok(contact)
    }

    pub fn update_contact(
        &mut self,
        id: i64,
        name: &str,
        number: &str,
        favorite: bool,
    ) -> Result<(), String> {
        let db = self.db.as_ref().ok_or("no contact store")?;
        {
            let conn = db.lock()?;
            crate::contacts::update(&conn, id, name, number, favorite)?;
        }
        // An address changed under a live registration is watched right
        // away, and a new address on an already-watched one dials a second
        // dialog (the engine dedupes by target).
        self.subscribe_presence_contacts();
        Ok(())
    }

    pub fn delete_contact(&self, id: i64) -> Result<(), String> {
        let db = self.db.as_ref().ok_or("no contact store")?;
        let conn = db.lock()?;
        crate::contacts::delete(&conn, id)
    }

    pub fn clear_history(&self) -> Result<(), String> {
        let db = self.db.as_ref().ok_or("no history store")?;
        let conn = db.lock()?;
        crate::history::clear(&conn)
    }

    /// Live quality for the call `call` names, read from the engine.
    ///
    /// `None` when that call is not live, and `None` again the moment it
    /// ends — the counters belong to the media stream, which does not
    /// outlive the call. A caller that wants a call's final numbers has to
    /// have taken a reading while it was still up (see the journal's
    /// per-call entry).
    pub fn call_metrics(&self, call: CallId) -> Option<crate::engine::CallMetrics> {
        self.engine.call_metrics(call)
    }

    /// Ask the engine to watch every contact that carries a SIP address
    /// (presence-mwi spec). A phone-number-only contact has nothing to
    /// subscribe to, and a URI that is not a SIP address is not one either —
    /// both stay out, and the list simply shows no status for them.
    fn subscribe_presence_contacts(&mut self) {
        if !crate::features::UNPROVEN {
            return;
        }
        let Some(db) = &self.db else { return };
        let contacts = db
            .lock()
            .ok()
            .and_then(|conn| crate::contacts::list(&conn).ok())
            .unwrap_or_default();
        self.presence_targets.clear();
        for c in contacts {
            let Some(uri) = crate::contacts::sip_uri(&c.number) else {
                continue;
            };
            if self.presence_targets.iter().any(|(t, _)| t == &uri) {
                continue;
            }
            // A rejected subscription leaves the contact unwatched; the list
            // shows no status for it rather than an error.
            if self.engine.subscribe_presence(&uri).is_ok() {
                self.presence_targets.push((uri, c.id));
            }
        }
    }

    /// Resolve a peer against the local contact book (caller-ID).
    pub fn contact_name(&self, peer: &str) -> Option<String> {
        let db = self.db.as_ref()?;
        let conn = db.lock().ok()?;
        crate::contacts::find_by_number(&conn, peer)
            .ok()
            .flatten()
            .map(|c| c.name)
    }

    /// Start the engine. Call once at app start, before registering.
    pub fn start(&mut self, options: EngineOptions) -> Result<(), PhoneError> {
        self.engine.start(options)?;
        Ok(())
    }

    /// Stop the engine and release resources.
    pub fn stop(&mut self) {
        self.engine.stop();
    }

    /// Registration state of one account (`Unregistered` for an unknown id).
    pub fn account_state(&self, id: UAId) -> AccountState {
        self.accounts
            .get(&id)
            .map(|r| r.state.state())
            .unwrap_or(AccountState::Unregistered)
    }

    /// State of one call (`Idle` for an unknown or already-forgotten id).
    pub fn call_state(&self, call: CallId) -> &CallState {
        const IDLE: &CallState = &CallState::Idle;
        self.calls
            .get(&call)
            .map(|r| r.machine.state())
            .unwrap_or(IDLE)
    }

    /// Peer URI of one call, if any.
    pub fn peer(&self, call: CallId) -> Option<&str> {
        self.calls.get(&call).and_then(|r| r.machine.peer())
    }

    /// Whether one call's microphone is muted.
    pub fn muted(&self, call: CallId) -> bool {
        self.calls
            .get(&call)
            .map(|r| r.machine.muted())
            .unwrap_or(false)
    }

    /// All account handles currently tracked, ascending.
    pub fn account_ids(&self) -> Vec<UAId> {
        let mut ids: Vec<_> = self.accounts.keys().copied().collect();
        ids.sort_unstable();
        ids
    }

    /// All call tokens currently tracked, ascending.
    pub fn call_ids(&self) -> Vec<CallId> {
        let mut ids: Vec<_> = self.calls.keys().copied().collect();
        ids.sort_unstable();
        ids
    }

    /// Find the engine handle for an account with the given credentials.
    /// Lets the host target one specific account (e.g. on disable) without
    /// disturbing the other registered lines.
    pub fn find_ua(&self, username: &str, server: &str) -> Option<UAId> {
        self.accounts.iter().find_map(|(id, r)| {
            (r.config.username == username && r.config.server == server).then_some(*id)
        })
    }

    /// The AOR (`sip:user@server`) of one account, or `""` when unknown.
    fn address_for(&self, id: UAId) -> String {
        self.accounts
            .get(&id)
            .map(|r| format!("sip:{}@{}", r.config.username, r.config.server))
            .unwrap_or_default()
    }

    /// Use case: register (enable) an account and start its registration.
    /// Returns the engine handle that addresses every later verb for it.
    ///
    /// Every enabled account registers independently: adding an account
    /// never disturbs the other lines. This is an upsert on the AOR
    /// (`username` + `server`): an unchanged save is a no-op (every Settings,
    /// codec and forwarding save resubmits the account), and a changed one
    /// replaces the old handle instead of stacking a second UA with the same
    /// address.
    pub fn register_account(&mut self, config: AccountConfig) -> Result<UAId, PhoneError> {
        // A target typed with separators (`06-12-34-56`) forwards like it
        // dials; validation runs on the cleaned form so the whole account is
        // not rejected for a number the dialer accepts. A rule the build
        // cannot act on must not be stored either: the UI that wrote it is
        // gone, so nobody could turn it off again.
        let mut config = config;
        config.forwarding = if crate::features::UNPROVEN {
            config.forwarding.cleaned()
        } else {
            Default::default()
        };
        config.validate()?;
        // Same AOR: reuse the live handle when nothing changed; otherwise
        // replace it. This is what the old single-account register did, and
        // the shell relies on it — it resubmits the account to save codecs
        // or forwarding, not to add a line.
        let existing = self
            .accounts
            .iter()
            .find(|(_, r)| r.config.username == config.username && r.config.server == config.server)
            .map(|(id, r)| (*id, r.config.clone(), r.state.state()));
        if let Some((id, stored, state)) = existing {
            if stored == config
                && matches!(state, AccountState::Registering | AccountState::Registered)
            {
                return Ok(id);
            }
            self.unregister(id)?;
        }
        // The engine starts the registration as it accepts the account (and
        // mints the handle): from here the machine only needs to mirror the
        // Registering transition — issuing StartRegister too would ask the
        // engine to register an account it is already registering.
        let id = self.engine.add_account(&config)?;
        let mut record = AccountRecord {
            config,
            state: AccountRegistration::new(),
        };
        let _ = record.state.step(RegInput::Register);
        self.accounts.insert(id, record);
        Ok(id)
    }

    /// Use case: unregister (disable) an account by handle, dropping its
    /// state machine. The other lines are untouched.
    ///
    /// Do NOT step the machine to Unregister and then remove the account in
    /// two engine calls: the SIP deregistration and the UA teardown must
    /// happen atomically inside the engine (`remove_account`), or the engine
    /// may write into an already-freed UA when the deregister's 200 OK lands
    /// (crash observed on the parked branch, EXC_BAD_ACCESS).
    pub fn unregister(&mut self, id: UAId) -> Result<(), PhoneError> {
        let _ = self.engine.remove_account(id);
        self.accounts.remove(&id);
        // The count belonged to a server that is gone; keeping it would
        // attribute the old line's messages to whatever is left. With no
        // line left there is no server at all to ask again.
        if self.accounts.is_empty() {
            self.voicemail_unheard = 0;
        }
        Ok(())
    }

    /// Use case: place an outgoing call from a chosen account. Returns the
    /// call's id, which addresses every later verb and event for it.
    ///
    /// Full SIP URIs (`sip:user@host`, `user@host`) pass through verbatim.
    /// Phone numbers and extensions (no `@`, no `sip:` scheme) are dialed
    /// through the account's server (`sip:<number>@<server>`), after a
    /// `tel:` prefix and any visual separators (space, `-`, `.`,
    /// parentheses) are dropped — separators are decoration and a space is
    /// not even legal in a URI user part (RFC 3966 §5.1.1, RFC 3261
    /// §19.1.1). Numbers are what the dialpad produces.
    pub fn place_call(&mut self, id: UAId, dest: String) -> Result<CallId, PhoneError> {
        let dest = self.resolve_dial_dest(id, dest);
        let call = self.engine.place_call(id, &dest)?;
        let address = self.address_for(id);
        let mut machine = CallMachine::new();
        // The call exists already; step the machine to Outgoing and bind the
        // engine id, discarding the Dial effect (the dial just happened).
        let _ = machine.step(CallInput::Dial(dest.clone()));
        let _ = machine.step(CallInput::Placed { id: call });
        self.calls.insert(
            call,
            CallRecord {
                machine,
                account_id: id,
                account_address: address,
                peer: dest,
                started_at: std::time::SystemTime::now(),
                history_log: HistoryLogState::NotYetLogged,
                incoming: false,
                ring_deadline: RingDeadline::NotArmed,
            },
        );
        Ok(call)
    }

    /// Map a dialpad destination onto a routable SIP URI; see
    /// [`Self::place_call`].
    fn resolve_dial_dest(&self, id: UAId, dest: String) -> String {
        let lower = dest.to_ascii_lowercase();
        if lower.starts_with("sip:") || dest.contains('@') {
            return dest; // already a SIP address
        }
        // Bare number / extension (optionally with a `tel:` prefix).
        let bare: &str = if lower.starts_with("tel:") {
            &dest[4..]
        } else {
            &dest
        };
        // `+`, `*`, `#`, `;`, `,` stay: international prefix, feature codes,
        // extension and pause markers are dialled as typed.
        let bare = crate::config::strip_visual_separators(bare);
        match self.accounts.get(&id) {
            Some(record) => {
                // `#` is the URI fragment delimiter; feature codes use it.
                let escaped = bare.replace('#', "%23");
                format!("sip:{escaped}@{}", record.config.server)
            }
            None => bare,
        }
    }

    /// Use case: answer the ringing call.
    pub fn answer(&mut self, call: CallId) -> Result<(), PhoneError> {
        if let Some(record) = self.calls.get_mut(&call) {
            let effects = record.machine.step(CallInput::Answer);
            self.apply_call_effects(call, effects, &mut Vec::new())?;
        }
        Ok(())
    }

    /// Use case: reject the ringing incoming call. Logged as missed here:
    /// the machine's End class and the engine's suppressed close echo
    /// cannot both be trusted (baresip eats the local close event).
    pub fn reject(&mut self, call: CallId) -> Result<(), PhoneError> {
        self.end_call_locally(call, CallInput::Reject)
    }

    /// Use case: hang up the call. Logged here; see [`Self::reject`].
    /// During an attended transfer the call being ended is the consultation
    /// (the newest call) and call A returns to active — so there is nothing
    /// to log: the tracked call did not end.
    pub fn hangup(&mut self, call: CallId) -> Result<(), PhoneError> {
        self.end_call_locally(call, CallInput::Hangup)
    }

    /// Step a call to a local terminal state, apply the engine effect,
    /// remove it from the collection, and log it. Local ends never get a
    /// `CallClosed` from the engine (baresip suppresses it), so the removal
    /// must happen here or the call record leaks.
    fn end_call_locally(&mut self, call: CallId, input: CallInput) -> Result<(), PhoneError> {
        let Some(mut record) = self.calls.remove(&call) else {
            return Ok(()); // unknown or already-forgotten id: nothing to end
        };
        // A consultation hanging up is not the call ending: the record
        // survives, call A returns to active, nothing is logged.
        let was_consult = record.machine.consultation().is_some();
        // Connection for the ended event is read before the step to Ended:
        // after it, every local hangup reads not-live.
        let was_connected = matches!(record.machine.state(), CallState::Active | CallState::Held);
        let effects = record.machine.step(input);
        self.apply_call_effects(call, effects, &mut Vec::new())?;
        if was_consult {
            self.calls.insert(call, record);
            return Ok(());
        }
        self.log_ended_call(&mut record, was_connected);
        let ended = Self::ended_event(call, &record, was_connected, CallEnd::Local);
        self.ended_rows.push(EndedRow {
            status: Self::call_status(call, &record),
            generation: self.poll_generation,
        });
        self.pending_events.push(ended);
        self.pending_events.push(PhoneEvent::CallLogged);
        Ok(())
    }

    /// Use case: toggle mute on the call.
    pub fn toggle_mute(&mut self, call: CallId) -> Result<(), PhoneError> {
        if let Some(record) = self.calls.get_mut(&call) {
            let effects = record.machine.step(CallInput::ToggleMute);
            self.apply_call_effects(call, effects, &mut Vec::new())?;
        }
        Ok(())
    }

    /// Use case: toggle hold on the call.
    pub fn toggle_hold(&mut self, call: CallId) -> Result<(), PhoneError> {
        if let Some(record) = self.calls.get_mut(&call) {
            let effects = record.machine.step(CallInput::ToggleHold);
            self.apply_call_effects(call, effects, &mut Vec::new())?;
        }
        Ok(())
    }

    /// Use case: send one DTMF digit on the call. Only meaningful on an
    /// active call — anywhere else the key would go nowhere, so that is an
    /// error the UI can show, not a silent no-op.
    pub fn send_dtmf(&mut self, call: CallId, digit: char) -> Result<(), PhoneError> {
        if !crate::call::is_dtmf_digit(digit) {
            return Err(PhoneError::InvalidDigit(digit));
        }
        match self.calls.get(&call) {
            Some(record) if record.machine.state() == &CallState::Active => {}
            _ => return Err(PhoneError::NotActive),
        }
        if let Some(record) = self.calls.get_mut(&call) {
            let effects = record.machine.step(CallInput::Dtmf(digit));
            self.apply_call_effects(call, effects, &mut Vec::new())?;
        }
        Ok(())
    }

    /// Use case: blind-transfer the call to `target` — a REFER goes to the
    /// peer, the local call ends when it is accepted, and a refusal
    /// surfaces as [`PhoneEvent::Notice`] with the reason while the call
    /// keeps its audio (call-transfer spec).
    pub fn transfer(&mut self, call: CallId, target: String) -> Result<(), PhoneError> {
        if !crate::features::UNPROVEN {
            return Err(PhoneError::Engine(EngineError::Failed(
                "call transfer is not enabled in this build".into(),
            )));
        }
        let target = self.resolve_dial_dest_for_call(call, target);
        let effects = {
            let Some(record) = self.calls.get_mut(&call) else {
                return Ok(());
            };
            record.machine.step(CallInput::Transfer(target))
        };
        self.apply_call_effects(call, effects, &mut Vec::new())
    }

    /// Use case: start an attended transfer — place a consultation call to
    /// `dest` with the call held automatically (call-transfer spec). Then
    /// [`Self::transfer_complete`] or [`Self::transfer_cancel`].
    pub fn transfer_consult(&mut self, call: CallId, dest: String) -> Result<(), PhoneError> {
        if !crate::features::UNPROVEN {
            return Err(PhoneError::Engine(EngineError::Failed(
                "call transfer is not enabled in this build".into(),
            )));
        }
        let account_id = match self.calls.get(&call) {
            Some(record) => record.account_id,
            None => return Ok(()),
        };
        let dest = self.resolve_dial_dest_for_call(call, dest);
        let effects = {
            let Some(record) = self.calls.get_mut(&call) else {
                return Ok(());
            };
            record.machine.step(CallInput::TransferConsult(dest))
        };
        for effect in effects {
            match effect {
                // The consultation dial is performed here (not by the generic
                // effect application) so the engine id it returns can be
                // attached to the machine's consultation record immediately.
                CallEffect::Dial(consult_dest) => {
                    let consult = self.engine.place_call(account_id, &consult_dest)?;
                    if let Some(record) = self.calls.get_mut(&call) {
                        let _ = record.machine.step(CallInput::Placed { id: consult });
                    }
                }
                other => self.apply_call_effect(call, other, &mut Vec::new())?,
            }
        }
        Ok(())
    }

    /// Use case: complete the attended transfer — the call's peer is
    /// connected to the consultation target and both legs leave the app
    /// (call-transfer spec). Only offered while the consultation is up and
    /// answered; anything else is a no-op rather than an error, so a
    /// double-confirm cannot start a second transfer.
    pub fn transfer_complete(&mut self, call: CallId) -> Result<(), PhoneError> {
        if !crate::features::UNPROVEN {
            return Err(PhoneError::Engine(EngineError::Failed(
                "call transfer is not enabled in this build".into(),
            )));
        }
        let effects = {
            let Some(record) = self.calls.get_mut(&call) else {
                return Ok(());
            };
            record.machine.step(CallInput::TransferComplete)
        };
        self.apply_call_effects(call, effects, &mut Vec::new())
    }

    /// Use case: cancel the attended transfer — the consultation call ends
    /// and the first call returns to active with two-way audio
    /// (call-transfer spec).
    pub fn transfer_cancel(&mut self, call: CallId) -> Result<(), PhoneError> {
        if !crate::features::UNPROVEN {
            return Err(PhoneError::Engine(EngineError::Failed(
                "call transfer is not enabled in this build".into(),
            )));
        }
        let effects = {
            let Some(record) = self.calls.get_mut(&call) else {
                return Ok(());
            };
            record.machine.step(CallInput::TransferCancel)
        };
        self.apply_call_effects(call, effects, &mut Vec::new())
    }

    /// List audio devices for the picker (5.4).
    pub fn audio_devices(&self) -> Vec<crate::engine::AudioDevice> {
        self.engine.audio_devices()
    }

    /// List the audio codecs this build registered, in the engine's own
    /// order (codec-preference spec).
    pub fn audio_codecs(&self) -> Vec<crate::engine::AudioCodec> {
        self.engine.audio_codecs()
    }

    /// Route call audio to the named devices by promoting them to the OS
    /// defaults; `None` restores the OS default for that direction.
    pub fn set_call_audio(
        &self,
        input: Option<&str>,
        output: Option<&str>,
    ) -> Result<(), PhoneError> {
        self.engine.set_call_audio(input, output)?;
        Ok(())
    }

    /// Drive one tick with the wall clock. See [`Self::poll_at`].
    pub fn poll(&mut self) -> Vec<PhoneEvent> {
        self.poll_at(Instant::now())
    }

    /// Drive one tick against `now`: fire due retries, drain engine events
    /// into the machines, perform any resulting engine effects, run the
    /// no-answer timers, and return the events the UI should react to. Call
    /// this in a loop.
    ///
    /// The clock is a parameter because the no-answer rule is a deadline; a
    /// test of it must not have to sit out the user's ring time. `poll` is
    /// this with `Instant::now()`.
    pub fn poll_at(&mut self, now: Instant) -> Vec<PhoneEvent> {
        // Rows stamped by an earlier poll generation have had their
        // snapshot; a row stamped with the current generation (e.g. a
        // hangup command between polls) stays for this poll.
        self.ended_rows
            .retain(|row| row.generation >= self.poll_generation);
        let mut events = Vec::new();
        self.fire_due_retries(now);
        events.append(&mut self.pending_events);
        loop {
            let engine_events = self.engine.poll_events();
            if engine_events.is_empty() {
                break;
            }
            for ev in engine_events {
                self.feed_engine_event(ev, &mut events, now);
            }
        }
        self.tick(now);
        // Always end the tick with the latest snapshot if anything changed.
        let snapshot = self.snapshot();
        if snapshot != self.last_snapshot {
            events.push(PhoneEvent::Snapshot(Box::new(snapshot.clone())));
            self.last_snapshot = snapshot;
        }
        // Advancing the generation retires the rows this poll carried:
        // the next poll drops them at its start and emits the live-only
        // snapshot that repaints them away. Until then a shell that
        // refreshes after `poll` still reads them from `snapshot()`.
        self.poll_generation += 1;
        events
    }

    fn feed_engine_event(
        &mut self,
        ev: crate::engine::EngineEvent,
        events: &mut Vec<PhoneEvent>,
        now: Instant,
    ) {
        match ev {
            crate::engine::EngineEvent::Registering(ua) => {
                if let Some(record) = self.accounts.get_mut(&ua) {
                    record.state.step(RegInput::Registering);
                }
            }
            crate::engine::EngineEvent::Registered(ua) => {
                if let Some(record) = self.accounts.get_mut(&ua) {
                    record.state.step(RegInput::Registered);
                }
                // Subscriptions follow the registration (presence-mwi spec):
                // every registration re-asks for the watched contacts, which
                // also restores any subscription that died in the meantime.
                self.subscribe_presence_contacts();
            }
            crate::engine::EngineEvent::RegisterFailed(ua, kind) => {
                // The machine arms its retry due time from `now` itself
                // (network failure) and says whether this failure is a new
                // refusal: an automatic retry repeating the same outage is
                // not announced again (ticket #41).
                let effects = match self.accounts.get_mut(&ua) {
                    Some(record) => {
                        let effects = record.state.step(RegInput::Failed { kind, now });
                        if let Some(failure) = record.state.take_unannounced_refusal() {
                            events.push(PhoneEvent::RegistrationFailed { ua, failure });
                        }
                        effects
                    }
                    None => Vec::new(),
                };
                self.apply_reg_effects(ua, effects, now);
            }
            crate::engine::EngineEvent::IncomingCall { ua, id, peer } => {
                self.on_incoming_call(ua, id, peer, events, now);
            }
            // 180 Ringing on our outgoing call: the machine marks the call
            // as ringing at the far end, which is what the snapshot carries
            // to the shells (outgoing-call-ringback change).
            crate::engine::EngineEvent::CallRinging { id } => {
                self.step_call(id, CallInput::Ringing { id }, events);
            }
            // Early media (183/180 with SDP): the network's audio is the
            // signal, so the ringing marker clears.
            crate::engine::EngineEvent::CallProgress { id } => {
                self.step_call(id, CallInput::Progress { id }, events);
            }
            crate::engine::EngineEvent::CallEstablished { id } => {
                self.step_call(id, CallInput::Established { id }, events);
            }
            crate::engine::EngineEvent::CallClosed { id, reason } => {
                self.on_call_closed(id, reason, events);
            }
            crate::engine::EngineEvent::CallRedirected { id, target } => {
                // The target parks on the machine's outgoing state until
                // the leg closes; a redirect naming any other call (or a
                // consultation leg) is dropped by the machine.
                self.step_call(id, CallInput::Redirected { id, target }, events);
            }
            // Our REFER was refused (or the transfer failed): the machine
            // resumes what it held and classifies the failure; the notice
            // reaches the UI below through the effects.
            crate::engine::EngineEvent::TransferFailed { id, reason } => {
                self.step_call(id, CallInput::TransferFailed { id, reason }, events);
            }
            // Background audio-rebind failure: no machine input, just a
            // banner — the call itself is untouched.
            crate::engine::EngineEvent::AudioFailed(reason) => {
                events.push(PhoneEvent::Notice(reason));
            }
            crate::engine::EngineEvent::Presence { target, status } => {
                // The subscription is by URI; the shell needs the contact.
                // An update for a URI nobody asked for is dropped: showing it
                // would attribute someone else's status to a contact.
                if let Some((_, id)) = self
                    .presence_targets
                    .iter()
                    .find(|(uri, _)| uri == &target)
                    .cloned()
                {
                    events.push(PhoneEvent::PresenceStatus {
                        contact_id: id,
                        status,
                    });
                }
            }
            crate::engine::EngineEvent::MwiUpdate { unheard } => {
                // Kept at zero while message-waiting is switched off; the
                // engine does not load its module either, so this is a
                // belt-and-braces guard against a build mismatch.
                if !crate::features::UNPROVEN {
                    return;
                }
                // Follows the server verbatim: a heard message drops the
                // count, and zero is the server's answer, not a guess.
                self.voicemail_unheard = unheard;
            }
        }
    }

    /// An INVITE is ringing on `ua`. Read the account's forwarding rules at
    /// match time, from the account on file, so a rule changed mid-call
    /// applies to the next call.
    fn on_incoming_call(
        &mut self,
        ua: UAId,
        id: CallId,
        peer: String,
        events: &mut Vec<PhoneEvent>,
        now: Instant,
    ) {
        // An account the phone does not track (removed, or the event
        // misattributed) can own no call: the engine drops unattributable
        // INVITEs, and so must the phone — a phantom call would ring
        // forever with no way to answer it.
        let Some(config) = self.accounts.get(&ua).map(|r| r.config.clone()) else {
            return;
        };
        let call_up = self.account_busy(ua);
        // Unconditional (nothing up) or busy (a call up on this line): the
        // call is forwarded before it is ever a machine's, so the
        // incoming-call view never appears.
        if let Some(target) = config.forwarding.on_incoming(call_up) {
            let target = target.to_owned();
            self.divert(id, ua, &target);
            return;
        }
        // A call up on this line and no busy rule: the 486 is ours to send
        // (`call_max_calls` no longer hides the INVITE), and it goes to this
        // call only. Calls on other lines are untouched — each line rings
        // independently.
        if call_up {
            let _ = self.engine.reject_busy(id);
            return;
        }
        let mut machine = CallMachine::new();
        let effects = machine.step(CallInput::Incoming {
            id,
            peer: peer.clone(),
        });
        let record = CallRecord {
            machine,
            account_id: ua,
            account_address: self.address_for(ua),
            peer: peer.clone(),
            started_at: std::time::SystemTime::now(),
            history_log: HistoryLogState::NotYetLogged,
            incoming: true,
            ring_deadline: RingDeadline::Armed(now),
        };
        let incoming = record.machine.state() == &CallState::Incoming;
        self.calls.insert(id, record);
        let _ = self.apply_call_effects(id, effects, events);
        if incoming {
            events.push(PhoneEvent::IncomingCall { ua, call: id, peer });
        }
    }

    /// Whether the account already has a call that is not over: the state
    /// the machine's single-call rule used to read before forwarding or
    /// rejecting a second INVITE on the same line.
    fn account_busy(&self, ua: UAId) -> bool {
        self.calls.values().any(|r| {
            r.account_id == ua
                && !matches!(r.machine.state(), CallState::Idle | CallState::Ended(_))
        })
    }

    /// Feed one event targeting `id` into the call record that owns it —
    /// either the call itself or, for a consultation call's events, the
    /// record whose machine carries that consultation. An id nobody tracks
    /// (a call already forgotten) is dropped.
    fn step_call(&mut self, id: CallId, input: CallInput, events: &mut Vec<PhoneEvent>) {
        let owner = match self.calls.contains_key(&id) {
            true => Some(id),
            false => self
                .calls
                .iter()
                .find(|(_, r)| r.machine.consultation().is_some_and(|c| c.id() == Some(id)))
                .map(|(k, _)| *k),
        };
        if let Some(owner) = owner {
            let effects = match self.calls.get_mut(&owner) {
                Some(record) => record.machine.step(input),
                None => return,
            };
            let _ = self.apply_call_effects(owner, effects, events);
        }
    }

    /// The engine closed a call. A consultation's close is the machine's to
    /// interpret (call A returns to active); the call's own close removes
    /// the record, logs the call, and fires any pending redirect re-dial.
    fn on_call_closed(&mut self, id: CallId, reason: String, events: &mut Vec<PhoneEvent>) {
        // A consultation call's close must not remove the record: the
        // machine either resumes call A or reports the failure.
        let is_consult = self
            .calls
            .values()
            .any(|r| r.machine.consultation().is_some_and(|c| c.id() == Some(id)));
        if is_consult {
            self.step_call(id, CallInput::Ended { id, reason }, events);
            return;
        }
        let Some(mut record) = self.calls.remove(&id) else {
            return; // unknown or already-forgotten id
        };
        // A call the user already ended locally (record gone) never gets
        // here; the machine's own state decides the ending class.
        let was_live = matches!(record.machine.state(), CallState::Active | CallState::Held);
        // The redirect target lives on the outgoing state the close is
        // about to consume: take it now, re-dial it below once the leg
        // is gone.
        let redirect = record.machine.redirect_target().map(str::to_owned);
        let fallback_end = CallEnd::Remote(reason.clone());
        let effects = record.machine.step(CallInput::Ended { id, reason });
        let _ = self.apply_call_effects(id, effects, events);
        self.log_ended_call(&mut record, was_live);
        let ended = Self::ended_event(id, &record, was_live, fallback_end);
        self.ended_rows.push(EndedRow {
            status: Self::call_status(id, &record),
            generation: self.poll_generation,
        });
        events.push(ended);
        events.push(PhoneEvent::CallLogged);
        // Follow the forward: the redirected leg is closed and gone, so
        // re-dial the Contact target from the same account. A failed
        // re-dial must not vanish: the caller was forwarded, the follow-up
        // is the call they asked for.
        if let Some(target) = redirect {
            if let Err(e) = self.place_call(record.account_id, target) {
                events.push(PhoneEvent::Notice(format!(
                    "forwarded call could not be re-dialed: {e}"
                )));
            }
        }
    }

    /// If a network-failure retry is due for some account (per its
    /// machine's due time), re-enter Registering and re-register that
    /// account's stored config. Each line retries on its own schedule; one
    /// line's outage never blocks another. A busy line defers the rebuild
    /// because the real engine destroys its calls with the old UA: the
    /// deferral is a machine transition that rearms its due time one base
    /// check out, so the local check repeats until the line is idle.
    fn fire_due_retries(&mut self, now: Instant) {
        let due: Vec<UAId> = self
            .accounts
            .iter()
            .filter(|(_, r)| r.state.retry_at().is_some_and(|at| now >= at))
            .map(|(id, _)| *id)
            .collect();
        for id in due {
            if self.account_busy(id) {
                if let Some(record) = self.accounts.get_mut(&id) {
                    record.state.step(RegInput::DeferRetry(now));
                }
                continue;
            }
            let effects = match self.accounts.get_mut(&id) {
                Some(record) => record.state.step(RegInput::Retry(now)),
                None => continue,
            };
            self.apply_reg_effects(id, effects, now);
        }
    }

    /// No-answer forwarding: a ring gone unanswered past its account's rule
    /// is diverted. Rules are read here, from the stored account, so an
    /// edit mid-ring is honoured on the very next tick.
    fn tick(&mut self, now: Instant) {
        if !crate::features::UNPROVEN {
            return;
        }
        let due: Vec<(CallId, UAId, String)> = self
            .calls
            .iter()
            .filter_map(|(id, r)| {
                if r.machine.state() != &CallState::Incoming {
                    return None;
                }
                let RingDeadline::Armed(started) = r.ring_deadline else {
                    return None;
                };
                let target = self
                    .accounts
                    .get(&r.account_id)?
                    .config
                    .forwarding
                    .no_answer()
                    .filter(|(_, limit)| now >= started + *limit)
                    .map(|(target, _)| target.to_owned())?;
                Some((*id, r.account_id, target))
            })
            .collect();
        for (id, _ua, target) in due {
            // One-shot per ring: the diverted call keeps ringing until the
            // engine's close event lands, and that must not divert it a
            // second time.
            if let Some(record) = self.calls.get_mut(&id) {
                record.ring_deadline = RingDeadline::Fired;
            }
            self.divert(id, _ua, &target);
        }
    }

    /// Apply registration effects against the engine for one account.
    /// `now` is the tick's clock: a registration that never starts is fed
    /// back as a failure at `now`, so the machine arms its retry due time
    /// against the same clock everything else ticks with.
    fn apply_reg_effects(&mut self, id: UAId, effects: Vec<RegEffect>, now: Instant) {
        for effect in effects {
            match effect {
                RegEffect::StartRegister => {
                    let Some(config) = self.accounts.get(&id).map(|r| r.config.clone()) else {
                        continue;
                    };
                    match self.engine.register_account(id, &config) {
                        // The engine rebuilt the account (a retry is a fresh
                        // REGISTER, and baresip has no per-UA re-register):
                        // every later verb and event uses the new handle.
                        Ok(RegisterOutcome::RebuiltWithNewHandle(fresh)) => {
                            self.remap_account(id, fresh)
                        }
                        Ok(RegisterOutcome::AlreadyRegistering) => {}
                        Err(_) => {
                            // Registration never started; surface as failure
                            // (the machine arms its retry due time).
                            let effects = match self.accounts.get_mut(&id) {
                                Some(record) => record.state.step(RegInput::Failed {
                                    kind: RegFailure::Unreachable,
                                    now,
                                }),
                                None => continue,
                            };
                            self.apply_reg_effects(id, effects, now);
                        }
                    }
                }
                RegEffect::Unregister => {
                    // Only the explicit disable path removes an account; a
                    // stray Unregister from the machine still tears the line
                    // down rather than leaving it registered.
                    let _ = self.engine.remove_account(id);
                    self.accounts.remove(&id);
                }
            }
        }
    }

    /// Move an account's record to a new engine handle (see
    /// [`Engine::register_account`]), and the live calls with it: they carry
    /// the handle for `account_busy` and the incoming-account lookup, and a
    /// stale one would let a second INVITE on the line be answered
    /// concurrently with the call still up. Control verbs are CallId-addressed
    /// and history rows use the AOR string, so those are unaffected.
    fn remap_account(&mut self, old: UAId, new: UAId) {
        if let Some(record) = self.accounts.remove(&old) {
            self.accounts.insert(new, record);
        }
        for record in self.calls.values_mut() {
            if record.account_id == old {
                record.account_id = new;
            }
        }
    }

    /// Perform one call effect against the engine. `events` collects the
    /// user-visible events the effects produce (failure notices).
    fn apply_call_effect(
        &mut self,
        call: CallId,
        effect: CallEffect,
        events: &mut Vec<PhoneEvent>,
    ) -> Result<(), PhoneError> {
        match effect {
            // Dialing is performed by the caller (`place_call`,
            // `transfer_consult`) so the engine's call id can be captured;
            // the effect is already satisfied by the time it is applied.
            CallEffect::Dial(_) => Ok(()),
            CallEffect::Answer => self.engine.answer(call).map_err(Into::into),
            CallEffect::Reject => self.engine.hangup(call).map_err(Into::into),
            CallEffect::BusyReject { id } => {
                // A second INVITE with no busy rule to forward it to: the
                // 486 the engine used to send by itself (`call_max_calls
                // 1`) is now ours to send, and it goes to that call only.
                // Failing this leaves the ring to baresip's own local
                // timeout; it is not what the user asked for, so it is not
                // reported as their action failing.
                let _ = self.engine.reject_busy(id);
                Ok(())
            }
            CallEffect::Hangup => self.engine.hangup(call).map_err(Into::into),
            CallEffect::Mute(muted) => self.engine.set_mute(call, muted).map_err(Into::into),
            CallEffect::Hold(hold) => self.engine.set_hold(call, hold).map_err(Into::into),
            CallEffect::SendDtmf(digit) => self.engine.send_dtmf(call, digit).map_err(Into::into),
            CallEffect::Transfer { id, target } => {
                // The machine already staged the transfer; without the
                // failure fed back, every later transfer, cancel and
                // hang-up would be ignored by the jammed stage.
                if let Err(err) = self.engine.transfer(id, &target) {
                    let effects = match self.calls.get_mut(&call) {
                        Some(record) => record.machine.step(CallInput::TransferFailed {
                            id,
                            reason: transfer_reason(&err),
                        }),
                        None => return Err(err.into()),
                    };
                    self.apply_call_effects(call, effects, events)?;
                    return Err(err.into());
                }
                Ok(())
            }
            CallEffect::TransferComplete { id, source } => {
                if let Err(err) = self.engine.transfer_complete(id, source) {
                    let effects = match self.calls.get_mut(&call) {
                        Some(record) => record.machine.step(CallInput::TransferFailed {
                            id,
                            reason: transfer_reason(&err),
                        }),
                        None => return Err(err.into()),
                    };
                    self.apply_call_effects(call, effects, events)?;
                    return Err(err.into());
                }
                Ok(())
            }
            CallEffect::TransferCancel { id } => {
                // A stale id means the call already ended on its own — the
                // cancel's outcome (that call released) holds either way, so
                // an error banner would only claim the user's cancel failed
                // when it did not.
                let _ = self.engine.transfer_cancel(id);
                Ok(())
            }
            CallEffect::Notice(reason) => {
                events.push(PhoneEvent::Notice(reason));
                Ok(())
            }
        }
    }

    /// Perform the call effects against the engine, in order.
    fn apply_call_effects(
        &mut self,
        call: CallId,
        effects: Vec<CallEffect>,
        events: &mut Vec<PhoneEvent>,
    ) -> Result<(), PhoneError> {
        for effect in effects {
            self.apply_call_effect(call, effect, events)?;
        }
        Ok(())
    }

    /// Forward one ringing call to `target`, falling back to rejecting it
    /// if the engine will not (or cannot) divert: a call that keeps ringing
    /// at the user while they believe it was forwarded is the worse
    /// failure. The target is resolved for the receiving account's server.
    fn divert(&mut self, id: CallId, ua: UAId, target: &str) {
        if !crate::features::UNPROVEN {
            return;
        }
        // The 3xx's Contact must be a routable URI: the user types `1002`
        // in Settings, and the caller follows whatever we put there.
        let target = self.resolve_dial_dest(ua, target.to_owned());
        if self.engine.divert(id, &target).is_err() {
            let _ = self.engine.reject_busy(id);
        }
    }

    /// Resolve a dial string the way the call's own account would dial it.
    fn resolve_dial_dest_for_call(&self, call: CallId, dest: String) -> String {
        match self.calls.get(&call) {
            Some(record) => self.resolve_dial_dest(record.account_id, dest),
            None => dest,
        }
    }

    /// Persist one ended call to history (best-effort; never fails the
    /// poll). Direction: outgoing when we dialed; incoming when we
    /// answered; missed when an incoming call never became active
    /// (declined or caller cancel). The row records the owning account's
    /// AOR plus, for a failed outgoing close, the failure class/code/reason
    /// so Recents can name it after restart.
    fn log_ended_call(&mut self, record: &mut CallRecord, was_live: bool) {
        // `history_log` is the logged-once state: a stale duplicate
        // CallClosed for an already-logged call is dropped here, and the
        // start time is left untouched.
        if record.history_log == HistoryLogState::Logged {
            return;
        }
        record.history_log = HistoryLogState::Logged;
        let started = record.started_at;
        let direction = if !record.incoming {
            crate::history::Direction::Outgoing
        } else if was_live {
            crate::history::Direction::Incoming
        } else {
            crate::history::Direction::Missed
        };
        // ISO 8601 UTC (Z-suffixed so JS parses it as UTC, not local) of when
        // the call started ringing/dialing.
        let started_at = Self::iso_utc(started);
        let duration_secs = started.elapsed().ok().map(|d| d.as_secs() as i64);
        let Some(db) = &self.db else { return };
        let Ok(conn) = db.lock() else { return };
        let contact_name = if record.peer.is_empty() {
            None
        } else {
            crate::contacts::find_by_number(&conn, &record.peer)
                .ok()
                .flatten()
                .map(|c| c.name)
        };
        let log_result = {
            let (failure_class, failure_code, failure_reason) = match record.machine.state() {
                crate::call::CallState::Ended(crate::call::CallEnd::Failed(f)) => {
                    (Some(f.class.as_str()), f.code, Some(f.text.as_str()))
                }
                _ => (None, None, None),
            };
            crate::history::log_call(
                &conn,
                &record.peer,
                direction,
                &started_at,
                if direction == crate::history::Direction::Missed {
                    None
                } else {
                    duration_secs
                },
                contact_name.as_deref(),
                Some(&record.account_address),
                failure_class,
                failure_code,
                failure_reason,
            )
        };
        if let Err(e) = &log_result {
            eprintln!("[phone] log_call failed: {e}");
        }
    }

    /// ISO 8601 UTC, Z-suffixed so JS parses it as UTC, not local.
    fn iso_utc(t: std::time::SystemTime) -> String {
        chrono::DateTime::<chrono::Utc>::from(t)
            .format("%Y-%m-%dT%H:%M:%SZ")
            .to_string()
    }

    /// The `CallEnded` event for one record at its end: the machine's own
    /// classification plus the direction, connection and start/duration
    /// facts the shells used to reconstruct from snapshots (ticket #40).
    /// `fallback_end` covers a machine that did not transition (a local
    /// hangup of a ringing call, a close the machine ignored): the end the
    /// caller of this helper already knows happened.
    fn ended_event(
        call: CallId,
        record: &CallRecord,
        connected: bool,
        fallback_end: CallEnd,
    ) -> PhoneEvent {
        let started = record.started_at;
        PhoneEvent::CallEnded {
            ua: record.account_id,
            call,
            peer: record.peer.clone(),
            end: match record.machine.state() {
                CallState::Ended(end) => end.clone(),
                _ => fallback_end,
            },
            direction: if record.incoming {
                CallDirection::Incoming
            } else {
                CallDirection::Outgoing
            },
            connected,
            started_at: Self::iso_utc(started),
            duration_secs: started.elapsed().ok().map(|d| d.as_secs() as i64),
        }
    }

    /// Snapshot row for one call record.
    fn call_status(id: CallId, record: &CallRecord) -> CallStatus {
        CallStatus {
            id,
            account_id: record.account_id,
            account_address: record.account_address.clone(),
            peer: record.peer.clone(),
            state: record.machine.state().clone(),
            muted: record.machine.muted(),
            consultation: record.machine.consultation(),
        }
    }

    /// Current snapshot of account/call state (what the UI renders): live
    /// calls plus the rows that ended since the last poll. Sorted by id so
    /// equal states compare equal across ticks regardless of map order.
    pub fn snapshot(&self) -> StateSnapshot {
        let mut accounts: Vec<_> = self
            .accounts
            .iter()
            .map(|(id, r)| crate::engine::AccountStatus {
                id: *id,
                address: format!("sip:{}@{}", r.config.username, r.config.server),
                state: r.state.state(),
                config: r.config.clone(),
            })
            .collect();
        accounts.sort_unstable_by_key(|a| a.id);
        let mut calls: Vec<_> = self
            .calls
            .iter()
            .map(|(id, r)| Self::call_status(*id, r))
            .chain(self.ended_rows.iter().map(|row| row.status.clone()))
            .collect();
        calls.sort_unstable_by_key(|c| c.id);
        StateSnapshot {
            accounts,
            calls,
            voicemail_unheard: self.voicemail_unheard,
        }
    }
}

/// Construct the real baresip-backed engine.
pub fn baresip_engine() -> Box<dyn Engine> {
    Box::new(crate::baresip::BaresipEngine::new())
}

/// Engine options for headless (tests / CI) operation.
pub fn headless_options(out_wav: String) -> EngineOptions {
    EngineOptions {
        af: NetAf::Auto,
        audio: AudioMode::Headless,
        headless_out_wav: Some(out_wav),
        mwi: crate::features::UNPROVEN,
    }
}

#[cfg(test)]
mod tests {
    use crate::config::{AccountConfig, Transport};
    use crate::engine::EngineEvent;
    use crate::testing::{self, FakeCommand};

    use super::{HistoryLogState, RingDeadline};

    fn account() -> AccountConfig {
        AccountConfig {
            server: "sip.example.com".into(),
            username: "alice".into(),
            password: "secret".into(),
            display_name: None,
            transport: Transport::Udp,
            stun_server: None,
            codecs: Vec::new(),
            forwarding: Default::default(),
        }
    }

    #[test]
    fn logging_a_call_marks_it_logged_without_touching_its_start() {
        let (mut phone, _engine) = testing::unregistered();
        let ua = phone.register_account(account()).unwrap();
        let call = phone.place_call(ua, "sip:bob@example.com".into()).unwrap();
        let started = phone.calls[&call].started_at;
        assert_eq!(
            phone.calls[&call].history_log,
            HistoryLogState::NotYetLogged
        );

        let mut record = phone.calls.remove(&call).unwrap();
        phone.log_ended_call(&mut record, false);
        assert_eq!(
            record.started_at, started,
            "the start time is not the logged marker: logging must not rewrite it"
        );
        assert_eq!(record.history_log, HistoryLogState::Logged);

        // A repeated close is dropped by the state, not by a taken start time.
        phone.log_ended_call(&mut record, false);
        assert_eq!(record.started_at, started);
        assert_eq!(record.history_log, HistoryLogState::Logged);
    }

    #[test]
    fn ring_deadline_is_not_armed_for_outgoing_and_armed_for_incoming() {
        let (mut phone, engine) = testing::unregistered();
        let ua = phone.register_account(account()).unwrap();
        let call = phone.place_call(ua, "sip:bob@example.com".into()).unwrap();
        assert_eq!(
            phone.calls[&call].ring_deadline,
            RingDeadline::NotArmed,
            "an outgoing call has no no-answer ring to time out"
        );
        phone.hangup(call).unwrap();

        engine.emit(EngineEvent::IncomingCall {
            ua,
            id: 9,
            peer: "sip:carol@example.com".into(),
        });
        phone.poll();
        assert!(
            matches!(phone.calls[&9].ring_deadline, RingDeadline::Armed(_)),
            "an incoming ring arms its no-answer deadline: {:?}",
            phone.calls[&9].ring_deadline
        );
    }

    #[cfg(feature = "unproven")]
    #[test]
    fn ring_deadline_goes_armed_then_fired_and_stays_fired() {
        use std::time::{Duration, Instant};

        let (mut phone, engine) = testing::unregistered();
        let mut config = account();
        config.forwarding.no_answer_target = "sip:voicemail@example.com".into();
        config.forwarding.rings = 1;
        let ua = phone.register_account(config).unwrap();
        engine.emit(EngineEvent::IncomingCall {
            ua,
            id: 9,
            peer: "sip:carol@example.com".into(),
        });
        phone.poll();
        assert!(matches!(
            phone.calls[&9].ring_deadline,
            RingDeadline::Armed(_)
        ));
        engine.clear_commands();

        phone.poll_at(Instant::now() + Duration::from_secs(2));
        assert_eq!(
            engine.commands(),
            vec![FakeCommand::Divert(9, "sip:voicemail@example.com".into())]
        );
        assert_eq!(phone.calls[&9].ring_deadline, RingDeadline::Fired);
        engine.clear_commands();

        // Fired stays fired: the same ring never diverts twice.
        phone.poll_at(Instant::now() + Duration::from_secs(30));
        assert!(engine.commands().is_empty());
        assert_eq!(phone.calls[&9].ring_deadline, RingDeadline::Fired);
    }

    #[test]
    fn ended_rows_retire_by_poll_generation() {
        let (mut phone, engine) = testing::unregistered();
        let ua = phone.register_account(account()).unwrap();
        let call = phone.place_call(ua, "sip:bob@example.com".into()).unwrap();
        engine.emit(EngineEvent::CallEstablished { id: call });
        phone.poll();

        // Ended between polls: stamped with the generation current at the
        // hangup, it survives the next poll and retires at the one after.
        let generation_at_end = phone.poll_generation;
        phone.hangup(call).unwrap();
        assert_eq!(phone.ended_rows.len(), 1);
        assert_eq!(phone.ended_rows[0].generation, generation_at_end);
        assert_eq!(phone.ended_rows[0].status.id, call);
        phone.poll();
        assert_eq!(phone.ended_rows.len(), 1, "the row survives its poll");
        assert_eq!(phone.poll_generation, generation_at_end + 1);
        phone.poll();
        assert!(
            phone.ended_rows.is_empty(),
            "the next generation retires it"
        );

        // Ended during a poll (engine close): stamped with that poll's
        // generation, shown by that poll, retired by the next.
        let call = phone.place_call(ua, "sip:bob@example.com".into()).unwrap();
        engine.emit(EngineEvent::CallEstablished { id: call });
        phone.poll();
        let generation_at_close = phone.poll_generation;
        engine.emit(EngineEvent::CallClosed {
            id: call,
            reason: "gone".into(),
        });
        phone.poll();
        assert_eq!(phone.ended_rows.len(), 1);
        assert_eq!(phone.ended_rows[0].generation, generation_at_close);
        assert_eq!(phone.snapshot().calls.len(), 1);
        phone.poll();
        assert!(phone.ended_rows.is_empty());
        assert!(phone.snapshot().calls.is_empty());
    }

    #[test]
    fn remap_account_rewrites_live_call_owners() {
        let (mut phone, engine) = testing::unregistered();
        let old = phone.register_account(account()).unwrap();
        engine.emit(EngineEvent::Registered(old));
        phone.poll();
        let call = phone.place_call(old, "sip:bob@example.com".into()).unwrap();
        engine.emit(EngineEvent::CallEstablished { id: call });
        phone.poll();

        let fresh = old + 100;
        phone.remap_account(old, fresh);

        assert_eq!(phone.account_ids(), vec![fresh]);
        assert_eq!(phone.snapshot().calls[0].account_id, fresh);
        engine.clear_commands();
        engine.emit(EngineEvent::IncomingCall {
            ua: fresh,
            id: 99,
            peer: "sip:carol@example.com".into(),
        });
        phone.poll();
        assert_eq!(
            engine.commands(),
            vec![FakeCommand::RejectBusy(99)],
            "the remapped line still rejects a second INVITE while busy"
        );
    }
}
