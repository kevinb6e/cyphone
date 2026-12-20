//! FFI boundary tests: drive the safe-Rust `PhoneHandle` surface over a
//! scripted engine + in-memory DB, mirroring the core `phone_lifecycle`
//! scenarios. The C ABI is a thin JSON wrapper over the same methods, so
//! these cover the boundary at the plural, id-tagged shape (multi-account
//! port): snapshots carry `accounts`/`calls`, verbs are id-addressed.
//!
//! The transfer, forwarding, presence and message-waiting cases need the core
//! switch on (`softphone-core/src/features.rs`); run this file with
//! `cargo test --features unproven`.

use std::sync::{Arc, Mutex};
use std::time::Duration;

use softphone_core::config::AccountConfig;
use softphone_core::engine::{
    AudioDevice, Engine, EngineError, EngineEvent, EngineOptions, RegisterOutcome, UAId,
};
use softphone_core::persistence::AccountForm;
use softphone_ffi::{MemStore, PhoneHandle};

#[derive(Debug, Default)]
struct Inner {
    events: Vec<EngineEvent>,
    audio: Vec<AudioDevice>,
    /// Engine commands the transfer paths sent, in order — the boundary
    /// tests assert the REFER/hang-up actually reached the engine.
    cmds: Vec<String>,
    next_ua: UAId,
    next_call: u64,
}

#[derive(Debug, Clone, Default)]
struct ScriptEngine {
    inner: Arc<Mutex<Inner>>,
}

impl ScriptEngine {
    fn emit(&self, ev: EngineEvent) {
        self.inner.lock().unwrap().events.push(ev);
    }
    /// Queue several events in one lock: a poll tick landing between two
    /// separate `emit`s would consume only the first, and an `Established`
    /// that outruns its `Placed` is dropped by the machine, not delayed.
    #[cfg(feature = "unproven")]
    fn emit_all(&self, evs: impl IntoIterator<Item = EngineEvent>) {
        self.inner.lock().unwrap().events.extend(evs);
    }
    fn set_audio(&self, devs: Vec<AudioDevice>) {
        self.inner.lock().unwrap().audio = devs;
    }
    fn cmds(&self) -> Vec<String> {
        self.inner.lock().unwrap().cmds.clone()
    }
}

impl Engine for ScriptEngine {
    fn start(&mut self, _o: EngineOptions) -> Result<(), EngineError> {
        Ok(())
    }
    fn stop(&mut self) {}
    fn add_account(&self, _c: &AccountConfig) -> Result<UAId, EngineError> {
        let mut inner = self.inner.lock().unwrap();
        inner.next_ua += 1;
        let id = inner.next_ua;
        inner.events.push(EngineEvent::Registering(id));
        Ok(id)
    }
    fn remove_account(&self, _id: UAId) -> Result<(), EngineError> {
        Ok(())
    }
    fn register_account(
        &self,
        id: UAId,
        _c: &AccountConfig,
    ) -> Result<RegisterOutcome, EngineError> {
        self.inner
            .lock()
            .unwrap()
            .events
            .push(EngineEvent::Registering(id));
        Ok(RegisterOutcome::AlreadyRegistering)
    }
    fn place_call(&self, id: UAId, _d: &str) -> Result<softphone_core::CallId, EngineError> {
        let mut inner = self.inner.lock().unwrap();
        inner.next_call += 1;
        let call = inner.next_call;
        inner.cmds.push(format!("place {id} {call}"));
        Ok(call)
    }
    fn answer(&self, _call: softphone_core::CallId) -> Result<(), EngineError> {
        Ok(())
    }
    fn hangup(&self, _call: softphone_core::CallId) -> Result<(), EngineError> {
        Ok(())
    }
    fn set_mute(&self, _call: softphone_core::CallId, _m: bool) -> Result<(), EngineError> {
        Ok(())
    }
    fn set_hold(&self, _call: softphone_core::CallId, _h: bool) -> Result<(), EngineError> {
        Ok(())
    }
    fn send_dtmf(&self, call: softphone_core::CallId, d: char) -> Result<(), EngineError> {
        self.inner
            .lock()
            .unwrap()
            .cmds
            .push(format!("dtmf:{call}:{d}"));
        Ok(())
    }
    // The trait defaults refuse by id, which would surface as a failed
    // transfer in every scripted test; record instead so the boundary tests
    // can assert the exact engine commands.
    fn transfer(&self, id: softphone_core::CallId, target: &str) -> Result<(), EngineError> {
        self.inner
            .lock()
            .unwrap()
            .cmds
            .push(format!("transfer {id} {target}"));
        Ok(())
    }
    fn transfer_complete(
        &self,
        id: softphone_core::CallId,
        source: softphone_core::CallId,
    ) -> Result<(), EngineError> {
        self.inner
            .lock()
            .unwrap()
            .cmds
            .push(format!("transfer_complete {id} {source}"));
        Ok(())
    }
    fn reject_busy(&self, id: softphone_core::CallId) -> Result<(), EngineError> {
        self.inner
            .lock()
            .unwrap()
            .cmds
            .push(format!("reject_busy {id}"));
        Ok(())
    }
    fn transfer_cancel(&self, id: softphone_core::CallId) -> Result<(), EngineError> {
        self.inner
            .lock()
            .unwrap()
            .cmds
            .push(format!("transfer_cancel {id}"));
        Ok(())
    }
    fn subscribe_presence(&self, target: &str) -> Result<(), EngineError> {
        self.inner
            .lock()
            .unwrap()
            .cmds
            .push(format!("subscribe {target}"));
        Ok(())
    }
    fn divert(&self, _call: softphone_core::CallId, _target: &str) -> Result<(), EngineError> {
        Ok(())
    }
    fn audio_devices(&self) -> Vec<AudioDevice> {
        self.inner.lock().unwrap().audio.clone()
    }
    fn set_call_audio(&self, _i: Option<&str>, _o: Option<&str>) -> Result<(), EngineError> {
        Ok(())
    }
    fn poll_events(&self) -> Vec<EngineEvent> {
        std::mem::take(&mut self.inner.lock().unwrap().events)
    }
}

fn temp_dir(tag: &str) -> std::path::PathBuf {
    let d = std::env::temp_dir().join(format!("softphone-ffi-test-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    d
}

fn spawn(engine: ScriptEngine, tag: &str) -> (PhoneHandle, ScriptEngine) {
    let phone = softphone_core::phone::Phone::new(Box::new(engine.clone()));
    let h = PhoneHandle::spawn_test(phone, temp_dir(tag), MemStore::default())
        .expect("spawn_test must succeed");
    (h, engine)
}

fn spawn_in(engine: ScriptEngine, dir: &std::path::Path, store: MemStore) -> PhoneHandle {
    let phone = softphone_core::phone::Phone::new(Box::new(engine.clone()));
    PhoneHandle::spawn_test(phone, dir.to_path_buf(), store).expect("spawn_test must succeed")
}

fn form(user: &str) -> AccountForm {
    AccountForm {
        server: "sip.example.com".into(),
        username: user.into(),
        password: Some("secret".into()),
        display_name: None,
        transport: "udp".into(),
        stun_server: None,
        codecs: None,
        // Not this test's subject: rules absent means every rule is off.
        forwarding: None,
    }
}

fn wait_for<F>(mut f: F)
where
    F: FnMut() -> bool,
{
    let deadline = std::time::Instant::now() + Duration::from_secs(5);
    while std::time::Instant::now() < deadline {
        if f() {
            return;
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    panic!("timed out waiting for condition");
}

/// The lowest-handle account stands in for "the account" in single-account
/// scenarios; ids are decimal strings.
fn first_ua(h: &PhoneHandle) -> String {
    h.snapshot()
        .expect("snapshot")
        .accounts
        .first()
        .expect("has an account")
        .id
        .clone()
}

fn last_call_state(s: &softphone_ffi::SnapshotDto) -> Option<softphone_ffi::CallStateDto> {
    s.calls
        .iter()
        .max_by_key(|c| c.id.parse::<u64>().unwrap_or(0))
        .map(|c| c.state.clone())
}

fn has_call_state(s: &softphone_ffi::SnapshotDto, want: softphone_ffi::CallStateDto) -> bool {
    last_call_state(s) == Some(want)
}

/// Save an account as a stored + enabled entry directly in `dir`, the way a
/// previous session would have left it, so the next spawn must register it.
fn seed_enabled_account(
    dir: &std::path::Path,
    id: &str,
    user: &str,
    server: &str,
    store: MemStore,
) -> softphone_ffi::StoredAccountDto {
    use softphone_ffi::StoredAccountDto;
    let stored = StoredAccountDto {
        server: server.into(),
        username: user.into(),
        display_name: None,
        transport: "udp".into(),
        stun_server: None,
        position: None,
        forwarding: None,
    };
    let dir = dir.to_path_buf();
    // Write through the persistence layer via a throwaway handle: saving
    // needs the password store, and `spawn_test` + `save_account_form` is the
    // one path this crate owns that writes a full account file.
    let h = spawn_in(ScriptEngine::default(), &dir, store);
    h.save_account_form(id, stored.clone(), Some("pw".into()))
        .expect("seed save");
    h.set_account_enabled(id, true).expect("seed enable");
    h.shutdown();
    stored
}

/// Spawning must bring up every enabled account, not one: two enabled
/// accounts in settings.json both appear as tracked accounts (multi-account
/// port spec).
#[test]
fn spawn_registers_every_enabled_account() {
    let dir = temp_dir("spawn-two");
    let id_a = softphone_core::AccountId::new_v4();
    let id_b = softphone_core::AccountId::new_v4();
    let store = MemStore::default();
    seed_enabled_account(
        &dir,
        &id_a.to_string(),
        "alice",
        "sip.a.example.com",
        store.clone(),
    );
    seed_enabled_account(
        &dir,
        &id_b.to_string(),
        "bob",
        "sip.b.example.com",
        store.clone(),
    );

    let h = spawn_in(ScriptEngine::default(), &dir, store);
    wait_for(|| h.snapshot().map(|s| s.accounts.len()).unwrap_or(0) >= 2);
    let snap = h.snapshot().unwrap();
    let mut addrs: Vec<&str> = snap.accounts.iter().map(|a| a.address.as_str()).collect();
    addrs.sort();
    assert_eq!(
        addrs,
        vec!["sip:alice@sip.a.example.com", "sip:bob@sip.b.example.com"],
        "both enabled accounts registered, got {addrs:?}"
    );
    h.shutdown();
}

/// The legacy FFI delete remains available during the initial port. It must
/// remove only the legacy AOR's handle, not every account in the plural owner.
#[test]
fn legacy_delete_leaves_the_other_account_registered() {
    let (h, _engine) = spawn(ScriptEngine::default(), "legacy-delete-one");
    h.save_account(form("alice")).expect("save legacy account");
    h.register(AccountConfig {
        server: "sip.b.example.com".into(),
        username: "bob".into(),
        password: "secret".into(),
        display_name: None,
        transport: softphone_core::config::Transport::Udp,
        stun_server: None,
        codecs: Vec::new(),
        forwarding: Default::default(),
    })
    .expect("register second line");
    wait_for(|| h.snapshot().map(|s| s.accounts.len()).unwrap_or(0) == 2);
    let bob_before = h
        .snapshot()
        .unwrap()
        .accounts
        .iter()
        .find(|a| a.address == "sip:bob@sip.b.example.com")
        .expect("Bob is registered")
        .id
        .clone();

    h.delete_account().expect("delete legacy account");

    let accounts = h.snapshot().unwrap().accounts;
    assert_eq!(accounts.len(), 1);
    assert_eq!(accounts[0].address, "sip:bob@sip.b.example.com");
    assert_eq!(accounts[0].id, bob_before, "Bob keeps his own handle");
    h.shutdown();
}

/// Disabling one account must not disturb the other registered line
/// (multi-account regression, ported from the parked branch's 1d2e4fe).
#[test]
fn disabling_one_account_leaves_the_other_registered() {
    let dir = temp_dir("disable-one");
    let id_a = softphone_core::AccountId::new_v4();
    let id_b = softphone_core::AccountId::new_v4();
    let store = MemStore::default();
    seed_enabled_account(
        &dir,
        &id_a.to_string(),
        "alice",
        "sip.a.example.com",
        store.clone(),
    );
    seed_enabled_account(
        &dir,
        &id_b.to_string(),
        "bob",
        "sip.b.example.com",
        store.clone(),
    );

    let h = spawn_in(ScriptEngine::default(), &dir, store);
    wait_for(|| h.snapshot().map(|s| s.accounts.len()).unwrap_or(0) >= 2);

    h.set_account_enabled(&id_b.to_string(), false)
        .expect("disable B");
    wait_for(|| h.snapshot().map(|s| s.accounts.len()).unwrap_or(0) <= 1);
    let addrs: Vec<String> = h
        .snapshot()
        .unwrap()
        .accounts
        .iter()
        .map(|a| a.address.clone())
        .collect();
    assert_eq!(
        addrs,
        vec!["sip:alice@sip.a.example.com".to_string()],
        "A stays registered after disabling B, got {addrs:?}"
    );

    // And re-enabling brings B back without dropping A.
    h.set_account_enabled(&id_b.to_string(), true)
        .expect("enable B");
    wait_for(|| h.snapshot().map(|s| s.accounts.len()).unwrap_or(0) >= 2);
    h.shutdown();
}

/// Disabling must unregister the line even when reading the stored
/// credential fails: a disable that leaves the AOR registered is the bug
/// (prior review finding). The disable path matched on `Some(Ok(config))`
/// from persistence::get_account, so a missing password skipped the
/// unregister while the disable itself succeeded. The AOR comes from the
/// account file, which stays readable when the password store does not.
#[test]
fn disabling_an_account_unregisters_even_when_the_stored_password_is_gone() {
    use softphone_core::persistence::PasswordStore;

    let dir = temp_dir("disable-no-credential");
    let id_a = softphone_core::AccountId::new_v4();
    let id_b = softphone_core::AccountId::new_v4();
    let store = MemStore::default();
    seed_enabled_account(
        &dir,
        &id_a.to_string(),
        "alice",
        "sip.a.example.com",
        store.clone(),
    );
    seed_enabled_account(
        &dir,
        &id_b.to_string(),
        "bob",
        "sip.b.example.com",
        store.clone(),
    );

    let h = spawn_in(ScriptEngine::default(), &dir, store.clone());
    wait_for(|| h.snapshot().map(|s| s.accounts.len()).unwrap_or(0) >= 2);

    // The credential read now fails for alice: the password is gone from
    // the store, so get_account reports an error even though
    // accounts/<id>.json is intact and still names the AOR.
    store.delete("alice").expect("drop the stored password");

    h.set_account_enabled(&id_a.to_string(), false)
        .expect("disable still succeeds");

    let snap = h.snapshot().unwrap();
    let addrs: Vec<&str> = snap.accounts.iter().map(|a| a.address.as_str()).collect();
    assert_eq!(
        addrs,
        vec!["sip:bob@sip.b.example.com"],
        "a disable that leaves the line registered is the bug, got {addrs:?}"
    );
    h.shutdown();
}

/// Spec (multi-account, "Disable with unreadable stored state"): the disable
/// resolves the stored AOR before persisting, so an unreadable account file
/// fails the operation and leaves enabled state and live UAs unchanged;
/// repairing the row and retrying unregisters the intended live UA.
#[test]
fn disabling_with_an_unreadable_account_file_errors_and_changes_nothing() {
    let dir = temp_dir("disable-unreadable");
    let id_a = softphone_core::AccountId::new_v4();
    let id_b = softphone_core::AccountId::new_v4();
    let store = MemStore::default();
    seed_enabled_account(
        &dir,
        &id_a.to_string(),
        "alice",
        "sip.a.example.com",
        store.clone(),
    );
    seed_enabled_account(
        &dir,
        &id_b.to_string(),
        "bob",
        "sip.b.example.com",
        store.clone(),
    );

    let h = spawn_in(ScriptEngine::default(), &dir, store);
    wait_for(|| h.snapshot().map(|s| s.accounts.len()).unwrap_or(0) >= 2);

    let account_file = dir.join("accounts").join(format!("{id_a}.json"));
    let original = std::fs::read_to_string(&account_file).expect("read account file");
    std::fs::write(&account_file, "this is not json").expect("corrupt the account file");

    h.set_account_enabled(&id_a.to_string(), false)
        .expect_err("an unreadable stored row must fail the disable");

    // Nothing persisted, nothing torn down.
    let enabled = h.get_global_settings().expect("settings").enabled_accounts;
    assert!(
        enabled.contains(&id_a.to_string()),
        "enabled state must be unchanged, got {enabled:?}"
    );
    let snap = h.snapshot().unwrap();
    let mut addrs: Vec<&str> = snap.accounts.iter().map(|a| a.address.as_str()).collect();
    addrs.sort();
    assert_eq!(
        addrs,
        vec!["sip:alice@sip.a.example.com", "sip:bob@sip.b.example.com"],
        "live UAs must be unchanged, got {addrs:?}"
    );

    // Repairing the row and retrying unregisters the intended live UA.
    std::fs::write(&account_file, original).expect("repair the account file");
    h.set_account_enabled(&id_a.to_string(), false)
        .expect("retry disable after repair");
    wait_for(|| h.snapshot().map(|s| s.accounts.len()).unwrap_or(0) <= 1);
    let snap = h.snapshot().unwrap();
    let addrs: Vec<&str> = snap.accounts.iter().map(|a| a.address.as_str()).collect();
    assert_eq!(
        addrs,
        vec!["sip:bob@sip.b.example.com"],
        "the retry unregisters alice, got {addrs:?}"
    );
    let enabled = h.get_global_settings().expect("settings").enabled_accounts;
    assert!(
        !enabled.contains(&id_a.to_string()) && enabled.contains(&id_b.to_string()),
        "the retry persists the disable, got {enabled:?}"
    );
    h.shutdown();
}

/// Spec (multi-account, "Disable with unreadable stored state"): a sibling
/// row that cannot be read also fails the disable before anything persists —
/// the sibling resolution runs through the same read that surfaces the error.
#[test]
fn disabling_with_an_unreadable_sibling_row_errors_and_changes_nothing() {
    let dir = temp_dir("disable-unreadable-sibling");
    let id_a = softphone_core::AccountId::new_v4();
    let id_b = softphone_core::AccountId::new_v4();
    let store = MemStore::default();
    seed_enabled_account(
        &dir,
        &id_a.to_string(),
        "alice",
        "sip.a.example.com",
        store.clone(),
    );
    seed_enabled_account(
        &dir,
        &id_b.to_string(),
        "bob",
        "sip.b.example.com",
        store.clone(),
    );

    let h = spawn_in(ScriptEngine::default(), &dir, store);
    wait_for(|| h.snapshot().map(|s| s.accounts.len()).unwrap_or(0) >= 2);

    let sibling_file = dir.join("accounts").join(format!("{id_b}.json"));
    std::fs::write(&sibling_file, "this is not json").expect("corrupt the sibling file");

    h.set_account_enabled(&id_a.to_string(), false)
        .expect_err("an unreadable sibling row must fail the disable");

    let enabled = h.get_global_settings().expect("settings").enabled_accounts;
    assert!(
        enabled.contains(&id_a.to_string()),
        "enabled state must be unchanged, got {enabled:?}"
    );
    assert_eq!(
        h.snapshot().unwrap().accounts.len(),
        2,
        "live UAs must be unchanged"
    );
    h.shutdown();
}

/// Spec (multi-account, retry-safe disable): a retry unregisters a live UA
/// even when an earlier attempt already changed the enabled setting. The
/// partial state is simulated through the settings verb, which persists the
/// enabled set without touching the engine.
#[test]
fn disabling_retry_unregisters_a_live_ua_after_a_partial_earlier_attempt() {
    let dir = temp_dir("disable-retry");
    let id_a = softphone_core::AccountId::new_v4();
    let store = MemStore::default();
    seed_enabled_account(
        &dir,
        &id_a.to_string(),
        "alice",
        "sip.a.example.com",
        store.clone(),
    );

    let h = spawn_in(ScriptEngine::default(), &dir, store);
    wait_for(|| h.snapshot().map(|s| s.accounts.len()).unwrap_or(0) >= 1);

    // Partial earlier attempt: the enabled setting changed, the UA did not.
    h.set_global_settings(softphone_ffi::GlobalSettingsDto {
        enabled_accounts: Vec::new(),
        stun_server: None,
    })
    .expect("persist the half-done disable");
    assert_eq!(
        h.snapshot().unwrap().accounts.len(),
        1,
        "the UA is still live before the retry"
    );

    h.set_account_enabled(&id_a.to_string(), false)
        .expect("retry disable succeeds");
    wait_for(|| h.snapshot().map(|s| s.accounts.is_empty()).unwrap_or(false));
    h.shutdown();
}

/// Spec (multi-account, "Disable or delete the later duplicate"): the engine
/// has one UA per AOR, so disabling one of two enabled rows that share an AOR
/// must not unregister the line the sibling still needs.
#[test]
fn disabling_one_of_two_enabled_shared_aor_rows_keeps_the_line_up() {
    let dir = temp_dir("disable-shared-aor");
    let id_a = softphone_core::AccountId::new_v4();
    let id_b = softphone_core::AccountId::new_v4();
    let store = MemStore::default();
    seed_enabled_account(
        &dir,
        &id_a.to_string(),
        "alice",
        "sip.a.example.com",
        store.clone(),
    );
    seed_enabled_account(
        &dir,
        &id_b.to_string(),
        "alice",
        "sip.a.example.com",
        store.clone(),
    );

    let h = spawn_in(ScriptEngine::default(), &dir, store);
    wait_for(|| h.snapshot().map(|s| s.accounts.len()).unwrap_or(0) >= 1);

    h.set_account_enabled(&id_b.to_string(), false)
        .expect("disable the later duplicate");

    // The disable round-trip is synchronous, so any wrongful unregister has
    // already happened by now.
    let snap = h.snapshot().unwrap();
    assert_eq!(snap.accounts.len(), 1, "the shared AOR stays live");
    assert_eq!(snap.accounts[0].address, "sip:alice@sip.a.example.com");
    let enabled = h.get_global_settings().expect("settings").enabled_accounts;
    assert_eq!(
        enabled,
        vec![id_a.to_string()],
        "only the disabled row leaves the enabled set, got {enabled:?}"
    );
    h.shutdown();
}

/// Normal disable still unregisters the line and persists the enabled set
/// (guard for the retry-safe reorder).
#[test]
fn disabling_an_account_unregisters_and_persists_the_enabled_set() {
    let dir = temp_dir("disable-persist");
    let id_a = softphone_core::AccountId::new_v4();
    let id_b = softphone_core::AccountId::new_v4();
    let store = MemStore::default();
    seed_enabled_account(
        &dir,
        &id_a.to_string(),
        "alice",
        "sip.a.example.com",
        store.clone(),
    );
    seed_enabled_account(
        &dir,
        &id_b.to_string(),
        "bob",
        "sip.b.example.com",
        store.clone(),
    );

    let h = spawn_in(ScriptEngine::default(), &dir, store);
    wait_for(|| h.snapshot().map(|s| s.accounts.len()).unwrap_or(0) >= 2);

    h.set_account_enabled(&id_b.to_string(), false)
        .expect("disable B");
    wait_for(|| h.snapshot().map(|s| s.accounts.len()).unwrap_or(0) <= 1);
    let snap = h.snapshot().unwrap();
    let addrs: Vec<&str> = snap.accounts.iter().map(|a| a.address.as_str()).collect();
    assert_eq!(
        addrs,
        vec!["sip:alice@sip.a.example.com"],
        "B unregisters, got {addrs:?}"
    );
    let enabled = h.get_global_settings().expect("settings").enabled_accounts;
    assert_eq!(
        enabled,
        vec![id_a.to_string()],
        "the disable persists, got {enabled:?}"
    );
    h.shutdown();
}

/// The snapshot crosses the boundary in the plural shape only: `accounts` and
/// `calls` arrays with string ids, no legacy singular fields.
#[test]
fn snapshot_json_is_plural_with_string_ids() {
    let (h, _engine) = spawn(ScriptEngine::default(), "serde");
    let snap = h.snapshot().unwrap();
    assert!(snap.accounts.is_empty() && snap.calls.is_empty());
    let json = serde_json::to_string(&snap).unwrap();
    assert!(json.contains("\"accounts\":[]"), "got {json}");
    assert!(json.contains("\"calls\":[]"), "got {json}");
    assert!(
        !json.contains("\"account\":") && !json.contains("\"hasAccount\""),
        "legacy singular fields are gone: {json}"
    );
    h.shutdown();
}

#[test]
fn init_shutdown_round_trip() {
    let phone = softphone_core::phone::Phone::new(Box::new(ScriptEngine::default()));
    let h = PhoneHandle::spawn_test(phone, temp_dir("init"), MemStore::default()).unwrap();
    let snap = h.snapshot().unwrap();
    assert!(snap.accounts.is_empty(), "fresh handle has no account");
    h.shutdown();
}

#[test]
fn save_registers_and_settings_round_trip() {
    let (h, engine) = spawn(ScriptEngine::default(), "save");
    h.save_account(form("alice")).unwrap();
    wait_for(|| {
        h.poll_events()
            .unwrap()
            .iter()
            .any(|e| matches!(e, softphone_ffi::EventDto::Snapshot { .. }))
    });
    let snap = h.snapshot().unwrap();
    assert!(!snap.accounts.is_empty(), "saved account registers");

    let settings = h.account_settings().unwrap().expect("settings saved");
    assert_eq!(settings.username, "alice");
    assert!(settings.has_password, "password reached the store");

    // Blank-password edit reuses the stored password.
    let mut edit = form("alice");
    edit.password = None;
    edit.display_name = Some("Alice".into());
    h.save_account(edit).unwrap();
    let settings = h.account_settings().unwrap().expect("settings saved");
    assert_eq!(settings.display_name.as_deref(), Some("Alice"));
    // The edit replaces the live UA instead of stacking a second one with the
    // same AOR; the snapshot carries only the new handle.
    let edit_ua = first_ua(&h);
    assert_eq!(
        h.snapshot().unwrap().accounts.len(),
        1,
        "editing an account must not add a second line"
    );

    // Auth failure surfaces the typed reason, attributed to the account.
    let ua_num: UAId = edit_ua.parse().unwrap();
    engine.emit(EngineEvent::RegisterFailed(
        ua_num,
        softphone_core::RegFailure::Authentication,
    ));
    wait_for(|| {
        h.poll_events().unwrap().iter().any(|e| {
            matches!(
                e,
                softphone_ffi::EventDto::RegistrationFailed {
                    ua: failed_ua,
                    reason: "authentication failed",
                } if failed_ua.as_str() == edit_ua.as_str()
            )
        })
    });
    let snap = h.snapshot().unwrap();
    let ua_acc = snap
        .accounts
        .iter()
        .find(|a| a.id == edit_ua)
        .expect("tracked account present");
    assert!(
        matches!(
            &ua_acc.state,
            softphone_ffi::AccountDto::Failed { reason } if *reason == "authentication failed"
        ),
        "auth failure must surface for {edit_ua}, got {:?}",
        ua_acc.state
    );
    h.delete_account().unwrap();
    assert!(
        h.account_settings().unwrap().is_none(),
        "delete drops the settings"
    );
    h.shutdown();
}

#[test]
fn call_run_surfaces_every_transition_in_order() {
    let (h, engine) = spawn(ScriptEngine::default(), "callrun");
    h.save_account(form("alice")).unwrap();
    wait_for(|| !h.snapshot().unwrap_or_default().accounts.is_empty());

    // Every transition is waited for, not merely asserted after the fact: the
    // owner thread draws one snapshot per poll tick, so a burst of engine
    // events arriving between two ticks collapses into one snapshot and the
    // intermediate state never reaches the stream. Emitting the next event
    // only once the previous state has been seen is what makes the order
    // assertion mean something.
    let mut kinds: Vec<String> = Vec::new();
    let mut logged = false;
    let drain = |h: &PhoneHandle, kinds: &mut Vec<String>, logged: &mut bool| {
        for e in h.poll_events().unwrap() {
            match e {
                softphone_ffi::EventDto::Snapshot { state } => {
                    kinds.push(format!(
                        "{:?}/{}",
                        first_account_state_of(&state),
                        last_call_state(&state)
                            .map(|s| format!("{s:?}"))
                            .unwrap_or_default()
                    ));
                }
                softphone_ffi::EventDto::CallLogged => *logged = true,
                _ => {}
            }
        }
    };
    let wait_state = |h: &PhoneHandle, kinds: &mut Vec<String>, logged: &mut bool, want: &str| {
        let deadline = std::time::Instant::now() + Duration::from_secs(5);
        while std::time::Instant::now() < deadline {
            drain(h, kinds, logged);
            if kinds.last().is_some_and(|k| k.ends_with(want)) {
                return;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        panic!("state {want} never reached the stream, saw: {kinds:?}");
    };

    let call = h.place_call(&first_ua(&h), "sip:bob@example.com").unwrap();
    wait_state(&h, &mut kinds, &mut logged, "Outgoing { ringing: false }");

    engine.emit(EngineEvent::CallEstablished { id: call });
    wait_state(&h, &mut kinds, &mut logged, "Active");
    h.toggle_hold(&call.to_string()).unwrap();
    wait_state(&h, &mut kinds, &mut logged, "Held");
    h.toggle_hold(&call.to_string()).unwrap();
    wait_state(&h, &mut kinds, &mut logged, "Active");
    h.send_dtmf(&call.to_string(), '5').unwrap();
    h.hangup(&call.to_string()).unwrap();
    engine.emit(EngineEvent::CallClosed {
        id: call,
        reason: "normal".into(),
    });

    let deadline = std::time::Instant::now() + Duration::from_secs(5);
    while !logged && std::time::Instant::now() < deadline {
        drain(&h, &mut kinds, &mut logged);
        if !logged {
            std::thread::sleep(Duration::from_millis(20));
        }
    }
    assert!(logged, "dial→…→hangup must end with CallLogged");
    let joined = kinds.join("\n");
    for want in ["Outgoing { ringing: false }", "Active", "Held", "Active"] {
        assert!(
            joined.contains(want),
            "transition {want} missing from stream:\n{joined}"
        );
    }
    let pos = |w: &str| joined.find(w).unwrap();
    assert!(
        pos("Outgoing { ringing: false }") < pos("Active") && pos("Held") > pos("Active"),
        "transitions out of order:\n{joined}"
    );
    // History logged exactly once, outgoing with contact name denormalized.
    let recents = h.recent_calls(10).unwrap();
    assert_eq!(recents.len(), 1, "one logged call, got {recents:?}");
    assert_eq!(recents[0].direction, "outgoing");
    assert!(recents[0].started_at.ends_with('Z'), "UTC timestamp");
    h.shutdown();
}

/// Ticket #40 (expand): the FFI `callEnded` payload carries the end facts
/// beside the identity — end reason, direction, connected flag, start and
/// duration — in the JSON the shells decode.
#[test]
fn call_ended_event_carries_its_end_facts() {
    let (h, engine) = spawn(ScriptEngine::default(), "ended-facts");
    h.save_account(form("alice")).unwrap();
    wait_for(|| !h.snapshot().unwrap_or_default().accounts.is_empty());
    let ua = first_ua(&h);

    let call = h.place_call(&ua, "sip:bob@example.com").unwrap();
    wait_for(|| {
        has_call_state(
            &h.snapshot().unwrap(),
            softphone_ffi::CallStateDto::Outgoing { ringing: false },
        )
    });
    engine.emit(EngineEvent::CallEstablished { id: call });
    wait_for(|| has_call_state(&h.snapshot().unwrap(), softphone_ffi::CallStateDto::Active));
    engine.emit(EngineEvent::CallClosed {
        id: call,
        reason: "Call terminated".into(),
    });

    let mut found = None;
    let deadline = std::time::Instant::now() + Duration::from_secs(5);
    while found.is_none() && std::time::Instant::now() < deadline {
        for e in h.poll_events().unwrap() {
            if let softphone_ffi::EventDto::CallEnded {
                call: ended_call, ..
            } = &e
            {
                if ended_call == &call.to_string() {
                    found = Some(e);
                }
            }
        }
        if found.is_none() {
            std::thread::sleep(Duration::from_millis(20));
        }
    }
    let ended = found.expect("the ended event must reach poll_events");
    match &ended {
        softphone_ffi::EventDto::CallEnded {
            peer,
            end,
            direction,
            connected,
            started_at,
            duration_secs,
            ..
        } => {
            assert_eq!(peer, "sip:bob@example.com");
            assert_eq!(
                end,
                &softphone_ffi::EndDto::Remote {
                    reason: "Call terminated".into()
                }
            );
            assert_eq!(direction, "outgoing");
            assert!(*connected, "an established call connected");
            assert!(started_at.ends_with('Z'), "UTC start: {started_at}");
            assert_eq!(*duration_secs, Some(0), "closed at once");
        }
        other => panic!("expected CallEnded, got {other:?}"),
    }
    // The wire names the shells decode.
    let json = serde_json::to_string(&ended).unwrap();
    for field in [
        "\"kind\":\"callEnded\"",
        "\"end\":{",
        "\"direction\":\"outgoing\"",
        "\"connected\":true",
        "\"startedAt\":",
        "\"durationSecs\":0",
    ] {
        assert!(json.contains(field), "{field} missing from {json}");
    }
    h.shutdown();
}

fn first_account_state_of(s: &softphone_ffi::SnapshotDto) -> String {
    s.accounts
        .first()
        .map(|a| format!("{:?}", a.state))
        .unwrap_or_default()
}

/// The far-end-ringing marker (outgoing-call-ringback change) survives into
/// the snapshot DTO, serialized as `state:{kind:"outgoing", ringing:true}`.
#[test]
fn the_ringing_marker_serializes_into_the_snapshot_call() {
    let (h, engine) = spawn(ScriptEngine::default(), "ringing");
    h.save_account(form("alice")).unwrap();
    wait_for(|| !h.snapshot().unwrap_or_default().accounts.is_empty());
    let ua = first_ua(&h);

    let call = h.place_call(&ua, "sip:bob@example.com").unwrap();
    // No 180 yet: dialing is not ringing.
    wait_for(|| {
        h.snapshot().is_ok_and(|s| {
            has_call_state(&s, softphone_ffi::CallStateDto::Outgoing { ringing: false })
        })
    });

    engine.emit(EngineEvent::CallRinging { id: call });
    wait_for(|| {
        h.snapshot().is_ok_and(|s| {
            has_call_state(&s, softphone_ffi::CallStateDto::Outgoing { ringing: true })
        })
    });
    let snap = h.snapshot().unwrap();
    let call_row = snap
        .calls
        .iter()
        .find(|c| c.id == call.to_string())
        .unwrap();
    let json = serde_json::to_string(&call_row.state).unwrap();
    assert!(
        json.contains("\"kind\":\"outgoing\"") && json.contains("\"ringing\":true"),
        "the marker must cross as JSON, got {json}"
    );

    // Answered: the marker is gone with the outgoing state.
    engine.emit(EngineEvent::CallEstablished { id: call });
    wait_for(|| {
        h.snapshot()
            .is_ok_and(|s| has_call_state(&s, softphone_ffi::CallStateDto::Active))
    });
    h.shutdown();
}

/// The exact `decline.pcap` close text crosses the FFI as typed JSON: the
/// class the window keys its label and tone on, plus the raw pieces.
#[test]
fn the_decline_close_serializes_with_class_code_and_cause() {
    let (h, engine) = spawn(ScriptEngine::default(), "decline");
    h.save_account(form("alice")).unwrap();
    wait_for(|| !h.snapshot().unwrap_or_default().accounts.is_empty());
    let ua = first_ua(&h);

    let call = h.place_call(&ua, "sip:bob@example.com").unwrap();
    engine.emit(EngineEvent::CallRinging { id: call });
    wait_for(|| {
        h.snapshot().is_ok_and(|s| {
            has_call_state(&s, softphone_ffi::CallStateDto::Outgoing { ringing: true })
        })
    });
    engine.emit(EngineEvent::CallClosed {
        id: call,
        reason: "603 Decline,Q.850;cause=16".into(),
    });
    wait_for(|| {
        h.snapshot().is_ok_and(|s| {
            s.calls.iter().any(|c| {
                let json = serde_json::to_string(&c.state).unwrap_or_default();
                json.contains("\"kind\":\"failed\"")
                    && json.contains("\"class\":\"declined\"")
                    && json.contains("\"code\":603")
                    && json.contains("\"cause\":16")
            })
        })
    });
    h.shutdown();
}

#[test]
fn dtmf_on_an_unknown_call_is_an_error_not_silence() {
    // Core contract: DTMF outside Active is an error the shell can show, and
    // the engine never sees the digit. With ids, a stale/wrong id is the
    // same story.
    let (h, engine) = spawn(ScriptEngine::default(), "dtmf");
    let err = h
        .send_dtmf("99", '5')
        .expect_err("inactive DTMF must error");
    assert!(
        err.contains("not active") || err.contains("no such call"),
        "got: {err}"
    );
    assert!(
        !engine.cmds().iter().any(|c| c.contains("dtmf")),
        "the engine must never see the digit: {:?}",
        engine.cmds()
    );
    h.shutdown();
}

#[test]
fn incoming_call_events_carry_the_account_and_call_ids() {
    let (h, engine) = spawn(ScriptEngine::default(), "incoming");
    h.save_account(form("alice")).unwrap();
    wait_for(|| !h.snapshot().unwrap_or_default().accounts.is_empty());
    let ua: UAId = first_ua(&h).parse().unwrap();
    engine.emit(EngineEvent::IncomingCall {
        ua,
        id: 7,
        peer: "sip:carol@example.com".into(),
    });
    let ua_str = ua.to_string();
    wait_for(|| {
        h.poll_events().unwrap().iter().any(|e| {
            matches!(
                e,
                softphone_ffi::EventDto::IncomingCall { ua, call, peer }
                    if ua.as_str() == ua_str.as_str()
                        && call == "7"
                        && peer == "sip:carol@example.com"
            )
        })
    });
    // And the call shows up in the snapshot bound to its account.
    let snap = h.snapshot().unwrap();
    let row = snap.calls.iter().find(|c| c.id == "7").expect("call 7");
    assert_eq!(row.account_id, ua_str.as_str());
    assert_eq!(row.peer, "sip:carol@example.com");
    h.shutdown();
}

#[test]
fn simultaneous_incoming_calls_cross_ffi_with_independent_accounts() {
    let dir = temp_dir("simultaneous-incoming");
    let id_a = softphone_core::AccountId::new_v4();
    let id_b = softphone_core::AccountId::new_v4();
    let store = MemStore::default();
    seed_enabled_account(
        &dir,
        &id_a.to_string(),
        "alice",
        "sip.a.example.com",
        store.clone(),
    );
    seed_enabled_account(
        &dir,
        &id_b.to_string(),
        "bob",
        "sip.b.example.com",
        store.clone(),
    );
    let engine = ScriptEngine::default();
    let h = spawn_in(engine.clone(), &dir, store);
    wait_for(|| h.snapshot().map(|s| s.accounts.len()).unwrap_or(0) == 2);
    let accounts = h.snapshot().unwrap().accounts;
    let ua_a = accounts
        .iter()
        .find(|a| a.address == "sip:alice@sip.a.example.com")
        .expect("Alice is registered")
        .id
        .clone();
    let ua_b = accounts
        .iter()
        .find(|a| a.address == "sip:bob@sip.b.example.com")
        .expect("Bob is registered")
        .id
        .clone();

    engine.emit(EngineEvent::IncomingCall {
        ua: ua_a.parse().unwrap(),
        id: 21,
        peer: "sip:carol@example.com".into(),
    });
    engine.emit(EngineEvent::IncomingCall {
        ua: ua_b.parse().unwrap(),
        id: 22,
        peer: "sip:dave@example.com".into(),
    });
    wait_for(|| h.snapshot().map(|s| s.calls.len()).unwrap_or(0) == 2);

    let calls = h.snapshot().unwrap().calls;
    let first = calls.iter().find(|c| c.id == "21").expect("call 21");
    let second = calls.iter().find(|c| c.id == "22").expect("call 22");
    assert_eq!(first.account_id, ua_a);
    assert_eq!(second.account_id, ua_b);
    assert_eq!(first.state, softphone_ffi::CallStateDto::Incoming);
    assert_eq!(second.state, softphone_ffi::CallStateDto::Incoming);

    h.answer("22").expect("answer Bob's caller");
    wait_for(|| {
        h.snapshot().is_ok_and(|s| {
            s.calls
                .iter()
                .any(|c| c.id == "22" && c.state == softphone_ffi::CallStateDto::Active)
        })
    });
    let calls = h.snapshot().unwrap().calls;
    assert_eq!(
        calls.iter().find(|c| c.id == "21").unwrap().state,
        softphone_ffi::CallStateDto::Incoming,
        "answering B leaves A ringing"
    );
    h.answer("21").expect("answer Alice's caller");
    wait_for(|| {
        h.snapshot().is_ok_and(|s| {
            s.calls
                .iter()
                .filter(|c| c.state == softphone_ffi::CallStateDto::Active)
                .count()
                == 2
        })
    });
    assert!(
        !engine.cmds().iter().any(|c| c.starts_with("reject_busy")),
        "one account must not busy-reject the other"
    );
    h.shutdown();
}

#[test]
fn list_calls_reports_the_live_calls() {
    let (h, engine) = spawn(ScriptEngine::default(), "listcalls");
    h.save_account(form("alice")).unwrap();
    wait_for(|| !h.snapshot().unwrap_or_default().accounts.is_empty());
    let ua = first_ua(&h);
    assert!(h.list_calls().unwrap().is_empty(), "no calls yet");

    let a = h.place_call(&ua, "sip:bob@example.com").unwrap();
    let b = h.place_call(&ua, "sip:carol@example.com").unwrap();
    wait_for(|| h.list_calls().map(|c| c.len()).unwrap_or(0) == 2);
    let calls = h.list_calls().unwrap();
    let ids: Vec<&str> = calls.iter().map(|c| c.id.as_str()).collect();
    assert!(ids.contains(&a.to_string().as_str()) && ids.contains(&b.to_string().as_str()));
    assert!(
        calls.iter().all(|c| c.account_id == ua),
        "each call names its account"
    );
    // Answering by id touches only that call.
    engine.emit(EngineEvent::CallEstablished { id: a });
    wait_for(|| {
        h.list_calls().is_ok_and(|c| {
            c.iter()
                .any(|c| c.id == a.to_string() && c.state == softphone_ffi::CallStateDto::Active)
        })
    });
    h.shutdown();
}

#[test]
fn second_incoming_while_active_stays_busy() {
    let (h, engine) = spawn(ScriptEngine::default(), "busy");
    h.save_account(form("alice")).unwrap();
    wait_for(|| !h.snapshot().unwrap_or_default().accounts.is_empty());
    let ua: UAId = first_ua(&h).parse().unwrap();
    engine.emit(EngineEvent::IncomingCall {
        ua,
        id: 1,
        peer: "sip:carol@example.com".into(),
    });
    wait_for(|| {
        h.snapshot()
            .is_ok_and(|s| has_call_state(&s, softphone_ffi::CallStateDto::Incoming))
    });
    h.answer("1").unwrap();
    // Second ring while active: busy-reject, current call untouched.
    engine.emit(EngineEvent::IncomingCall {
        ua,
        id: 2,
        peer: "sip:dave@example.com".into(),
    });
    // The 486 is the phone's now, not baresip's: the engine has to be asked
    // to send it, or the second caller rings until the local timeout.
    wait_for(|| engine.cmds().iter().any(|c| c == "reject_busy 2"));
    let snap = h.snapshot().unwrap();
    assert!(
        snap.calls
            .iter()
            .any(|c| c.id == "1" && c.state == softphone_ffi::CallStateDto::Active),
        "first call stays active, got {:?}",
        snap.calls
    );
    h.shutdown();
}

#[test]
fn history_and_contacts_crud() {
    let (h, engine) = spawn(ScriptEngine::default(), "crud");
    h.save_account(form("alice")).unwrap();
    wait_for(|| !h.snapshot().unwrap_or_default().accounts.is_empty());
    let ua: UAId = first_ua(&h).parse().unwrap();

    let c = h
        .add_contact("Alice", "sip:alice@example.com", true)
        .unwrap();
    assert_eq!(h.list_contacts().unwrap().len(), 1);
    assert_eq!(
        h.contact_name("sip:alice@example.com").unwrap().as_deref(),
        Some("Alice"),
        "caller-ID resolves"
    );
    h.update_contact(c.id, "Alice A", "sip:alice@example.com", false)
        .unwrap();
    assert_eq!(h.list_contacts().unwrap()[0].name, "Alice A");
    h.delete_contact(c.id).unwrap();
    assert!(h.list_contacts().unwrap().is_empty());
    assert!(h.delete_contact(c.id).is_err(), "double delete errors");

    // Ended call lands in history with direction + UTC timestamp.
    engine.emit(EngineEvent::IncomingCall {
        ua,
        id: 1,
        peer: "sip:carol@example.com".into(),
    });
    wait_for(|| {
        h.snapshot()
            .is_ok_and(|s| has_call_state(&s, softphone_ffi::CallStateDto::Incoming))
    });
    h.reject("1").unwrap();
    engine.emit(EngineEvent::CallClosed {
        id: 1,
        reason: "declined".into(),
    });
    wait_for(|| h.recent_calls(10).unwrap().len() == 1);
    let recents = h.recent_calls(10).unwrap();
    assert_eq!(recents[0].direction, "missed");
    assert!(recents[0].started_at.ends_with('Z'));
    assert!(recents[0].duration_secs.is_none(), "missed has no duration");
    assert_eq!(
        recents[0].account_address.as_deref(),
        Some("sip:alice@sip.example.com"),
        "history rows carry the owning account's AOR"
    );

    h.clear_history().unwrap();
    assert!(h.recent_calls(10).unwrap().is_empty());
    h.clear_history().unwrap();
    assert!(h.recent_calls(10).unwrap().is_empty(), "nothing comes back");
    h.shutdown();
}

#[test]
fn audio_devices_list_and_defaults() {
    let (h, engine) = spawn(ScriptEngine::default(), "audio");
    assert!(h.audio_devices().unwrap().is_empty(), "no devices yet");
    engine.set_audio(vec![
        AudioDevice {
            name: "Mic".into(),
            has_input: true,
            has_output: false,
            is_default_input: true,
            is_default_output: false,
        },
        AudioDevice {
            name: "Speakers".into(),
            has_input: false,
            has_output: true,
            is_default_input: false,
            is_default_output: true,
        },
    ]);
    let devs = h.audio_devices().unwrap();
    assert_eq!(devs.len(), 2);
    // Selecting a preference round-trips through the engine without error.
    h.set_call_audio(Some("Mic"), Some("Speakers")).unwrap();
    h.shutdown();
}

/// The message-waiting count rides the snapshot and the presence update
/// rides the event stream, both with the spellings the web UI reads
/// (presence-mwi spec).
#[cfg(feature = "unproven")]
#[test]
fn presence_and_voicemail_reach_the_window() {
    let engine = ScriptEngine::default();
    let h = {
        let phone = softphone_core::phone::Phone::new(Box::new(engine.clone()));
        PhoneHandle::spawn_test(phone, temp_dir("presence"), MemStore::default()).unwrap()
    };
    h.add_contact("Alice", "alice@example.com", false).unwrap();
    h.add_contact("Bob", "1234", false).unwrap();
    let alice = h
        .list_contacts()
        .unwrap()
        .into_iter()
        .find(|c| c.name == "Alice")
        .expect("contact saved")
        .id;

    // Registering asks for the SIP contact only: a bare number has no host
    // to send a SUBSCRIBE to. The account must exist first.
    h.save_account(form("alice")).unwrap();
    let ua: UAId = first_ua(&h).parse().unwrap();
    engine.emit_all([EngineEvent::Registered(ua)]);
    wait_for(|| {
        engine
            .cmds()
            .iter()
            .any(|c| c == "subscribe sip:alice@example.com")
    });
    assert!(
        !engine.cmds().iter().any(|c| c.contains("1234")),
        "the phone-number contact must never be subscribed"
    );

    // A presence update crosses as an event carrying the contact id.
    engine.emit_all([EngineEvent::Presence {
        target: "sip:alice@example.com".into(),
        status: softphone_core::engine::PresenceStatus::Busy,
    }]);
    wait_for(|| {
        h.poll_events().unwrap().iter().any(|e| {
            matches!(
                e,
                softphone_ffi::EventDto::PresenceStatus { contact_id, status }
                    if *contact_id == alice && status == "busy"
            )
        })
    });

    // The count follows the server, both ways.
    engine.emit_all([EngineEvent::MwiUpdate { unheard: 3 }]);
    wait_for(|| h.snapshot().unwrap().voicemail_unheard == 3);
    engine.emit_all([EngineEvent::MwiUpdate { unheard: 0 }]);
    wait_for(|| h.snapshot().unwrap().voicemail_unheard == 0);
    h.shutdown();
}

/// Register + dial + answer via script, leaving call A active as engine
/// call id 1 (the machine adopts the first event's id).
#[cfg(feature = "unproven")]
fn active_call(h: &PhoneHandle, engine: &ScriptEngine) {
    h.save_account(form("alice")).unwrap();
    wait_for(|| !h.snapshot().unwrap_or_default().accounts.is_empty());
    let ua = first_ua(&h);
    let ua_num: UAId = ua.parse().unwrap();
    engine.emit(EngineEvent::Registered(ua_num));
    let call = h.place_call(&ua, "sip:bob@example.com").unwrap();
    engine.emit(EngineEvent::CallEstablished { id: call });
    wait_for(|| {
        h.snapshot().is_ok_and(|s| {
            s.calls
                .iter()
                .any(|c| c.id == call.to_string() && c.state == softphone_ffi::CallStateDto::Active)
        })
    });
}

#[cfg(feature = "unproven")]
#[test]
fn blind_transfer_sends_refer_and_a_refusal_keeps_the_call() {
    let (h, engine) = spawn(ScriptEngine::default(), "xfer-blind");
    active_call(&h, &engine);
    let call = h.list_calls().unwrap()[0].id.clone();

    h.transfer(&call, "sip:dave@example.com").unwrap();
    assert_eq!(
        engine.cmds().last().map(String::as_str),
        Some(format!("transfer {call} sip:dave@example.com").as_str())
    );

    // The REFER was refused: a notice, not an end — the call keeps its
    // audio and the user can retry.
    let call_num = call.parse::<u64>().unwrap();
    engine.emit(EngineEvent::TransferFailed {
        id: call_num,
        reason: "486 Busy Here".into(),
    });
    wait_for(|| {
        h.poll_events().unwrap().iter().any(|e| {
            matches!(
                e,
                softphone_ffi::EventDto::Notice { text } if text == "486 Busy Here"
            )
        })
    });
    assert!(h
        .snapshot()
        .unwrap()
        .calls
        .iter()
        .any(|c| c.state == softphone_ffi::CallStateDto::Active));
    h.shutdown();
}

#[cfg(feature = "unproven")]
#[test]
fn attended_transfer_complete_round_trip() {
    let (h, engine) = spawn(ScriptEngine::default(), "xfer-complete");
    active_call(&h, &engine);
    let ua = first_ua(&h);
    let call_a = h.list_calls().unwrap()[0].id.clone();

    // First half: the consultation dial goes out and call A is held, with
    // the snapshot carrying the consultation on call A for the UI. The
    // consultation call is engine id 2 (the next id after call A's 1).
    h.transfer_consult(&call_a, "sip:carol@example.com")
        .unwrap();
    let call_b = 2u64;
    wait_for(|| {
        h.snapshot().is_ok_and(|s| {
            s.calls
                .iter()
                .any(|c| c.id == call_a && c.state == softphone_ffi::CallStateDto::Held)
        })
    });
    let consult = h
        .snapshot()
        .unwrap()
        .calls
        .into_iter()
        .find(|c| c.id == call_a)
        .unwrap()
        .consultation
        .expect("consultation is up");
    assert_eq!(consult.peer, "sip:carol@example.com");
    assert!(!consult.answered, "nothing to complete yet");

    // The engine names the consultation call; the target answering offers
    // the completion (answered gates it in the snapshot).
    engine.emit_all([EngineEvent::CallEstablished { id: call_b }]);
    wait_for(|| {
        h.snapshot().is_ok_and(|s| {
            s.calls
                .iter()
                .any(|c| c.id == call_a && c.consultation.as_ref().is_some_and(|c| c.answered))
        })
    });

    // Second half: both legs handed over (primary call_a, consultation call_b).
    h.transfer_complete(&call_a).unwrap();
    assert_eq!(
        engine.cmds().last().map(String::as_str),
        Some(format!("transfer_complete {call_a} {call_b}").as_str())
    );

    // Either leg may close first; the primary's close owns the ending.
    engine.emit(EngineEvent::CallClosed {
        id: call_b,
        reason: "normal".into(),
    });
    engine.emit(EngineEvent::CallClosed {
        id: call_a.parse::<u64>().unwrap(),
        reason: "Call transfered".into(),
    });
    wait_for(|| {
        h.poll_events()
            .unwrap()
            .iter()
            .any(|e| matches!(e, softphone_ffi::EventDto::CallLogged))
    });
    assert!(
        !h.snapshot()
            .unwrap()
            .calls
            .iter()
            .any(|c| !matches!(c.state, softphone_ffi::CallStateDto::Ended { .. })),
        "both legs left the app"
    );
    let _ = ua;
    h.shutdown();
}

#[cfg(feature = "unproven")]
#[test]
fn attended_transfer_cancel_round_trip() {
    let (h, engine) = spawn(ScriptEngine::default(), "xfer-cancel");
    active_call(&h, &engine);
    let call_a = h.list_calls().unwrap()[0].id.clone();

    h.transfer_consult(&call_a, "sip:carol@example.com")
        .unwrap();
    let call_b = 2u64;
    engine.emit_all([EngineEvent::CallEstablished { id: call_b }]);
    wait_for(|| {
        h.snapshot().is_ok_and(|s| {
            s.calls
                .iter()
                .any(|c| c.id == call_a && c.consultation.as_ref().is_some_and(|c| c.answered))
        })
    });

    // Cancel hangs the consultation up by id and returns call A to active.
    h.transfer_cancel(&call_a).unwrap();
    assert_eq!(
        engine.cmds().last().map(String::as_str),
        Some(format!("transfer_cancel {call_b}").as_str())
    );
    wait_for(|| {
        h.snapshot().is_ok_and(|s| {
            s.calls
                .iter()
                .any(|c| c.id == call_a && c.state == softphone_ffi::CallStateDto::Active)
        })
    });

    // The consultation's close lands later and is swallowed: the user
    // asked for it, so there is no failure notice and call A is untouched.
    engine.emit(EngineEvent::CallClosed {
        id: call_b,
        reason: "normal".into(),
    });
    wait_for(|| {
        h.snapshot().is_ok_and(|s| {
            s.calls
                .iter()
                .all(|c| c.id != call_b.to_string() || c.consultation.is_none())
        })
    });
    assert!(
        !h.poll_events()
            .unwrap()
            .iter()
            .any(|e| matches!(e, softphone_ffi::EventDto::CallEnded { .. } if e_call_of(e) == Some(call_b.to_string()))),
        "the cancelled consultation's close is not a call end"
    );
    h.shutdown();
}

#[cfg(feature = "unproven")]
fn e_call_of(e: &softphone_ffi::EventDto) -> Option<String> {
    match e {
        softphone_ffi::EventDto::CallEnded { call, .. } => Some(call.clone()),
        _ => None,
    }
}

#[test]
fn c_abi_snapshot_and_event_cross_the_boundary() {
    use softphone_ffi::{
        softphone_create_null, softphone_destroy, softphone_free_string, softphone_list_calls,
        softphone_place_call, softphone_poll_events, softphone_register, softphone_snapshot,
        softphone_version,
    };
    use std::ffi::{CStr, CString};

    assert_eq!(softphone_version(), 1);
    let dir = temp_dir("cabi");
    let dir_c = CString::new(dir.to_str().unwrap()).unwrap();
    // Null engine: the ABI is exercised without audio hardware or keychain.
    let handle = softphone_create_null(dir_c.as_ptr());
    assert!(!handle.is_null(), "create must succeed");

    let read = |p: *mut std::ffi::c_char| {
        assert!(!p.is_null());
        let s = unsafe { CStr::from_ptr(p) }.to_string_lossy().into_owned();
        softphone_free_string(p);
        s
    };
    // Snapshot crosses as JSON with the accounts array, no legacy fields.
    let snap = read(softphone_snapshot(handle));
    assert!(snap.contains("\"accounts\":[]"), "got {snap}");
    assert!(!snap.contains("\"account\":"), "legacy fields gone: {snap}");

    // Register via the C ABI (password in the JSON form, in-memory only).
    let form = serde_json::json!({"server":"sip.example.com","username":"bob","password":"secret","displayName":null,"transport":"udp","stunServer":null});
    let form_c = CString::new(form.to_string()).unwrap();
    let r = read(softphone_register(handle, form_c.as_ptr()));
    assert!(r.contains("\"ok\""), "register must succeed, got {r}");

    // The registered account appears in the snapshot; its id addresses
    // place_call across the boundary.
    let deadline = std::time::Instant::now() + Duration::from_secs(5);
    let mut ua_json = None;
    while std::time::Instant::now() < deadline && ua_json.is_none() {
        let snap = read(softphone_snapshot(handle));
        let v: serde_json::Value = serde_json::from_str(&snap).unwrap();
        if let Some(account) = v["ok"]["accounts"].as_array().and_then(|a| a.first()) {
            ua_json = Some(account["id"].as_str().unwrap().to_string());
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    let ua = ua_json.expect("registered account reaches the snapshot");
    // Events cross as JSON (poll until the state change arrives).
    let deadline = std::time::Instant::now() + Duration::from_secs(5);
    let mut saw_snapshot = false;
    while std::time::Instant::now() < deadline && !saw_snapshot {
        let evs = read(softphone_poll_events(handle));
        saw_snapshot = evs.contains("\"kind\":\"snapshot\"");
        std::thread::sleep(Duration::from_millis(20));
    }
    assert!(saw_snapshot, "a snapshot event must cross the C ABI");

    // place_call is id-addressed across the C ABI and the list comes back.
    let ua_c = CString::new(ua.clone()).unwrap();
    let dest_c = CString::new("sip:bob@example.com").unwrap();
    let r = read(softphone_place_call(handle, ua_c.as_ptr(), dest_c.as_ptr()));
    assert!(
        r.contains("\"ok\""),
        "place_call with a real ua works, got {r}"
    );
    let calls = read(softphone_list_calls(handle));
    let v: serde_json::Value = serde_json::from_str(&calls).unwrap();
    assert_eq!(
        v["ok"].as_array().map(|a| a.len()),
        Some(1),
        "one live call listed, got {calls}"
    );

    // Invalid UTF-8 / null inputs are typed errors, not crashes.
    let bad = read(softphone_place_call(
        std::ptr::null(),
        std::ptr::null(),
        dir_c.as_ptr(),
    ));
    assert!(
        bad.contains("\"error\""),
        "null handle must error, got {bad}"
    );

    softphone_destroy(handle);
    softphone_destroy(std::ptr::null_mut()); // no-op, must not crash
}

#[test]
fn multi_account_and_settings_verbs_round_trip() {
    use softphone_ffi::{GlobalSettingsDto, StoredAccountDto};
    let (phone, _engine) = spawn(ScriptEngine::default(), "multiacct");

    // Start empty.
    assert_eq!(phone.list_accounts().expect("list").len(), 0);

    // Save two accounts (stored in the file store; not enabled yet).
    let a = StoredAccountDto {
        server: "sip.a.example.com".into(),
        username: "alice".into(),
        display_name: Some("Alice".into()),
        transport: "udp".into(),
        stun_server: None,
        position: None,
        forwarding: None,
    };
    let id_a = softphone_core::AccountId::new_v4().to_string();
    phone
        .save_account_form(&id_a, a, Some("pw-a".into()))
        .expect("save A");

    let b = StoredAccountDto {
        server: "sip.b.example.com".into(),
        username: "bob".into(),
        display_name: None,
        transport: "tcp".into(),
        stun_server: None,
        position: None,
        forwarding: None,
    };
    let id_b = softphone_core::AccountId::new_v4().to_string();
    phone
        .save_account_form(&id_b, b, Some("pw-b".into()))
        .expect("save B");

    let listed = phone.list_accounts().expect("list");
    assert_eq!(listed.len(), 2);

    // Get an account by id returns full settings + not-enabled.
    let got_a = phone.get_account(&id_a).expect("get A").expect("A exists");
    assert_eq!(got_a.settings.username, "alice");
    assert!(!got_a.enabled, "fresh account is not enabled");

    // Enable B: multi-account — A untouched.
    phone.set_account_enabled(&id_b, true).expect("enable B");
    let listed2 = phone.list_accounts().expect("list");
    let a2 = listed2.iter().find(|i| i.id == id_a).unwrap();
    let b2 = listed2.iter().find(|i| i.id == id_b).unwrap();
    assert!(!a2.enabled, "A still disabled (was never enabled)");
    assert!(b2.enabled, "B enabled after enabling B");

    // Enabling A does not disturb B — both lines active.
    phone.set_account_enabled(&id_a, true).expect("enable A");
    let listed3 = phone.list_accounts().expect("list");
    assert!(
        listed3.iter().find(|i| i.id == id_a).unwrap().enabled
            && listed3.iter().find(|i| i.id == id_b).unwrap().enabled,
        "both enabled after enabling A (multi-account)"
    );

    // Global settings round-trip via the enabled_accounts vec.
    let gs = GlobalSettingsDto {
        enabled_accounts: vec![id_a.clone()],
        stun_server: Some("stun.example.net:19302".into()),
    };
    phone.set_global_settings(gs).expect("set settings");
    let got = phone.get_global_settings().expect("get settings");
    assert_eq!(got.enabled_accounts, vec![id_a.clone()]);
    assert_eq!(got.stun_server.as_deref(), Some("stun.example.net:19302"));

    // Delete B; list shrinks back to one.
    phone.delete_account_by_id(&id_b).expect("delete B");
    assert_eq!(phone.list_accounts().expect("list").len(), 1);
    phone.shutdown();
}

#[test]
fn forwarding_rules_survive_the_dto_contract() {
    use softphone_core::config::Forwarding;
    use softphone_ffi::StoredAccountDto;
    let (phone, _engine) = spawn(ScriptEngine::default(), "fwd");
    let id = softphone_core::AccountId::new_v4().to_string();
    let rules = Forwarding {
        unconditional_target: "1002".into(),
        ..Default::default()
    };
    let form = |forwarding: Option<Forwarding>| StoredAccountDto {
        server: "sip.example.com".into(),
        username: "dave".into(),
        display_name: None,
        transport: "udp".into(),
        stun_server: None,
        position: None,
        forwarding,
    };
    // Save with rules: they must come back through the boundary verbatim.
    phone
        .save_account_form(&id, form(Some(rules.clone())), Some("pw".into()))
        .expect("save with rules");
    let got = phone.get_account(&id).expect("get").expect("exists");
    assert_eq!(got.settings.forwarding.as_ref(), Some(&rules));

    // A form that omits the field (old shell) must NOT wipe the rules.
    phone
        .save_account_form(&id, form(None), None)
        .expect("save without field");
    let kept = phone.get_account(&id).expect("get").expect("exists");
    assert_eq!(kept.settings.forwarding.as_ref(), Some(&rules));

    // An explicit all-empty object means "rules are off" and does clear.
    phone
        .save_account_form(&id, form(Some(Forwarding::default())), None)
        .expect("save explicit off");
    let off = phone.get_account(&id).expect("get").expect("exists");
    assert_eq!(
        off.settings.forwarding.as_ref(),
        Some(&Forwarding::default())
    );
    phone.shutdown();
}

#[test]
fn forwarding_rules_travel_the_settings_draft_and_json_contract() {
    // `softphone_account_settings` is a raw JSON string across the C ABI:
    // prove the camelCase contract the header documents, and that a form
    // without the field cannot wipe stored rules.
    use softphone_core::config::Forwarding;
    let (phone, _engine) = spawn(ScriptEngine::default(), "fwdjson");
    let rules = Forwarding {
        busy_target: "sip:voicemail@example.com".into(),
        rings: 25,
        ..Default::default()
    };
    let mut f = form("erin");
    f.forwarding = Some(rules.clone());
    phone.save_account(f).expect("save");
    wait_for(|| {
        !phone
            .snapshot()
            .map(|s| s.accounts.is_empty())
            .unwrap_or(true)
    });
    let settings = phone.account_settings().expect("settings").expect("some");
    assert_eq!(settings.forwarding.busy_target, "sip:voicemail@example.com");
    assert_eq!(settings.forwarding.rings, 25);
    let json = serde_json::to_string(&settings.forwarding).unwrap();
    assert!(json.contains("\"busyTarget\""), "got {json}");

    // A pre-forwarding form (field absent) keeps the rules.
    phone.save_account(form("erin")).expect("resave");
    let kept = phone.account_settings().expect("settings").expect("some");
    assert_eq!(kept.forwarding, rules, "omitted rules must not clear them");
    phone.shutdown();
}

#[test]
fn accounts_and_settings_persist_across_relaunch() {
    use softphone_ffi::{GlobalSettingsDto, StoredAccountDto};
    let dir = temp_dir("relaunch");

    // First launch: create + enable an account; set network settings.
    {
        let phone = spawn_in(ScriptEngine::default(), &dir, MemStore::default());
        let id = softphone_core::AccountId::new_v4().to_string();
        let form = StoredAccountDto {
            server: "sip.example.com".into(),
            username: "carol".into(),
            display_name: Some("Carol".into()),
            transport: "udp".into(),
            stun_server: None,
            position: Some(0),
            forwarding: None,
        };
        phone
            .save_account_form(&id, form, Some("pw-carol".into()))
            .expect("save");
        phone.set_account_enabled(&id, true).expect("enable");
        let gs = GlobalSettingsDto {
            enabled_accounts: vec![id],
            stun_server: Some("stun.other.net:3478".into()),
        };
        phone.set_global_settings(gs).expect("set settings");
        phone.shutdown();
    }

    // Simulated relaunch: a fresh spawn against the same dir must see the
    // persisted account, its enabled state, and the network settings.
    {
        let phone = spawn_in(ScriptEngine::default(), &dir, MemStore::default());
        let accounts = phone.list_accounts().expect("list");
        assert_eq!(accounts.len(), 1, "account persists across relaunch");
        assert!(
            accounts[0].enabled,
            "enabled state persists across relaunch"
        );

        let gs = phone.get_global_settings().expect("get settings");
        assert_eq!(gs.stun_server.as_deref(), Some("stun.other.net:3478"));
        assert_eq!(gs.enabled_accounts.len(), 1, "enabled list persists");
        phone.shutdown();
    }

    let _ = std::fs::remove_dir_all(&dir);
}

/// Editing an enabled account to a different AOR must unregister the old
/// line before the new one registers: `register_account` is an upsert on
/// the AOR, so an AOR-changing edit would otherwise stack the new UA next
/// to the still-live old one (prior Spec review finding).
#[test]
fn editing_an_enabled_account_to_a_new_aor_unregisters_the_old_line() {
    let dir = temp_dir("aor-edit-form");
    let id = softphone_core::AccountId::new_v4();
    let h = spawn_in(ScriptEngine::default(), &dir, MemStore::default());
    let stored = softphone_ffi::StoredAccountDto {
        server: "sip.a.example.com".into(),
        username: "alice".into(),
        display_name: None,
        transport: "udp".into(),
        stun_server: None,
        position: None,
        forwarding: None,
    };
    h.save_account_form(&id.to_string(), stored.clone(), Some("pw".into()))
        .expect("save the account");
    h.set_account_enabled(&id.to_string(), true)
        .expect("enable");
    wait_for(|| h.snapshot().map(|s| s.accounts.len()).unwrap_or(0) == 1);

    let edited = softphone_ffi::StoredAccountDto {
        username: "bob".into(),
        ..stored.clone()
    };
    h.save_account_form(&id.to_string(), edited, Some("pw".into()))
        .expect("edit to a new AOR");

    let snap = h.snapshot().unwrap();
    let addrs: Vec<&str> = snap.accounts.iter().map(|a| a.address.as_str()).collect();
    assert_eq!(
        addrs,
        vec!["sip:bob@sip.a.example.com"],
        "the old AOR must not stay registered after the edit, got {addrs:?}"
    );
    h.shutdown();
}

/// The legacy delete must unregister the line even when reading the stored
/// credential fails: a delete that leaves the AOR registered is the bug
/// (prior review finding). The AOR comes from the account file, which stays
/// readable when the password store does not.
#[test]
fn legacy_delete_unregisters_even_when_the_stored_password_is_gone() {
    use softphone_core::persistence::PasswordStore;

    let dir = temp_dir("legacy-delete-no-credential");
    let store = MemStore::default();
    let h = spawn_in(ScriptEngine::default(), &dir, store.clone());
    h.save_account(form("alice")).expect("save legacy account");
    wait_for(|| h.snapshot().map(|s| s.accounts.len()).unwrap_or(0) == 1);

    // The credential read now fails: the password is gone from the store,
    // so the legacy load reports an error even though account.json is
    // intact and still names the AOR.
    store.delete("alice").expect("drop the stored password");

    h.delete_account().expect("delete still succeeds");

    let snap = h.snapshot().unwrap();
    let addrs: Vec<&str> = snap.accounts.iter().map(|a| a.address.as_str()).collect();
    assert!(
        addrs.is_empty(),
        "a delete that leaves the line registered is the bug, got {addrs:?}"
    );
    h.shutdown();
}
