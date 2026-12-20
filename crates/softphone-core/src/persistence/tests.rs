use super::*;
use std::collections::HashMap;
use std::sync::Mutex;

/// Unique scratch directory for the rename-migration tests.
fn scratch(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("cyphone-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

#[test]
fn a_pre_rename_config_dir_is_adopted_once() {
    // The rename must not cost an existing install its account.
    let base = scratch("adopt");
    let legacy = base.join("softphone");
    std::fs::create_dir_all(&legacy).unwrap();
    std::fs::write(legacy.join("account.json"), "{}").unwrap();
    let new = base.join("cyphone");

    adopt_legacy_dir(&legacy, &new);

    assert!(
        new.join("account.json").exists(),
        "files moved with the dir"
    );
    assert!(!legacy.exists(), "the old dir is gone, not copied");
}

#[test]
fn an_existing_config_dir_is_never_overwritten() {
    let base = scratch("no-clobber");
    let legacy = base.join("softphone");
    let new = base.join("cyphone");
    std::fs::create_dir_all(&legacy).unwrap();
    std::fs::create_dir_all(&new).unwrap();
    std::fs::write(new.join("account.json"), "new").unwrap();

    adopt_legacy_dir(&legacy, &new);

    assert_eq!(
        std::fs::read_to_string(new.join("account.json")).unwrap(),
        "new"
    );
    assert!(legacy.exists(), "a newer install's dir stays untouched");
}

/// In-memory password store for headless tests.
#[derive(Debug, Default)]
struct MemoryStore(Mutex<HashMap<String, String>>);

#[test]
fn resolve_password_reuses_stored_for_whitespace_username() {
    let store = MemoryStore::default();
    store.save("alice", "secret").unwrap();
    // Caller trims the username once at the top; the stored password
    // must still be found when the typed form differs only by whitespace.
    let username = "  alice  ".trim();
    let pw = resolve_password(Some("alice"), true, None, username, &store).unwrap();
    assert_eq!(pw, "secret");
}

#[test]
fn resolve_password_typed_wins() {
    let store = MemoryStore::default();
    store.save("alice", "secret").unwrap();
    let pw = resolve_password(Some("alice"), true, Some("new"), "alice", &store).unwrap();
    assert_eq!(pw, "new");
}

#[test]
fn resolve_password_none_anywhere_is_refused() {
    let store = MemoryStore::default();
    let err = resolve_password(None, false, None, "alice", &store).unwrap_err();
    assert!(err.contains("password is required"));
}

impl PasswordStore for MemoryStore {
    fn save(&self, username: &str, password: &str) -> Result<(), String> {
        self.0
            .lock()
            .unwrap()
            .insert(username.into(), password.into());
        Ok(())
    }
    fn load(&self, username: &str) -> Result<Option<String>, String> {
        Ok(self.0.lock().unwrap().get(username).cloned())
    }
    fn delete(&self, username: &str) -> Result<(), String> {
        self.0.lock().unwrap().remove(username);
        Ok(())
    }
}

fn temp_dir(tag: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("softphone-core-test-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    d
}

fn test_account() -> AccountConfig {
    AccountConfig {
        server: "sip.example.com".into(),
        username: "alice".into(),
        password: "hunter2-secret".into(),
        display_name: Some("Alice".into()),
        transport: Transport::Tcp,
        stun_server: Some("stun.example.net".into()),
        codecs: vec!["PCMU/8000/1".into(), "PCMA/8000/1".into()],
        forwarding: crate::config::Forwarding::default(),
    }
}

#[test]
fn save_and_load_round_trips() {
    let dir = temp_dir("roundtrip");
    let store = MemoryStore::default();
    save_account(&dir, &test_account(), &store).expect("save");

    let loaded = load_account(&dir, &store)
        .expect("load")
        .expect("no load error");
    assert_eq!(loaded, test_account());
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn password_never_appears_in_the_config_file() {
    let dir = temp_dir("nopass");
    let store = MemoryStore::default();
    save_account(&dir, &test_account(), &store).expect("save");

    let raw = std::fs::read_to_string(dir.join("account.json")).expect("file");
    assert!(
        !raw.contains("hunter2-secret"),
        "password must never be written to the config file; got: {raw}"
    );
    assert!(
        raw.contains("sip.example.com"),
        "settings must be in the file"
    );
    assert!(raw.contains("alice"), "username must be in the file");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn load_returns_none_when_no_file() {
    let dir = temp_dir("empty");
    let store = MemoryStore::default();
    assert!(load_account(&dir, &store).is_none());
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn load_reports_missing_password() {
    let dir = temp_dir("nopw");
    let store = MemoryStore::default();
    save_account(&dir, &test_account(), &store).expect("save");
    // Wipe the store, keep the file: load must surface the gap.
    let empty = MemoryStore::default();
    let res = load_account(&dir, &empty).expect("file exists");
    assert!(
        res.is_err(),
        "missing password must be an error, not a silent account"
    );
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn delete_removes_file_and_password() {
    let dir = temp_dir("delete");
    let store = MemoryStore::default();
    save_account(&dir, &test_account(), &store).expect("save");
    delete_account(&dir, &store).expect("delete");
    assert!(load_account(&dir, &store).is_none(), "nothing left to load");
    assert!(!dir.join("account.json").exists());
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn edit_flow_overwrites() {
    let dir = temp_dir("edit");
    let store = MemoryStore::default();
    save_account(&dir, &test_account(), &store).expect("save 1");
    let edited = AccountConfig {
        server: "sip.other.com".into(),
        password: "new-secret".into(),
        ..test_account()
    };
    save_account(&dir, &edited, &store).expect("save 2");
    let loaded = load_account(&dir, &store).expect("load").expect("ok");
    assert_eq!(loaded, edited);
    let raw = std::fs::read_to_string(dir.join("account.json")).expect("file");
    assert!(
        !raw.contains("new-secret"),
        "edited password still leaks: {raw}"
    );
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn stored_account_ignores_keys_removed_from_the_dto() {
    // Files written by older builds carry settings that were persisted
    // and then dropped before reaching the engine; they must be ignored
    // on load rather than fail the parse.
    let legacy = r#"{"server":"sip.example.com","username":"alice","display_name":"Alice","transport":"Udp","stun_server":"stun.example.net","description":"Primary work line","sip_address":"sip:alice@example.com","registrar":"registrar.example.com","reregistration_time":1800,"plus_substitution":true,"plus_substitution_pattern":"+1234","proxy_host":"proxy.example.com","proxy_port":5061,"ip_version":"ipv4","update_ip":true}"#;
    let stored: StoredAccount = serde_json::from_str(legacy).expect("parse");
    assert_eq!(stored.server, "sip.example.com");
    assert!(stored.codecs.is_empty());
    assert_eq!(stored.position, None);
    // A file from before forwarding means every rule is off, not invalid.
    assert!(!stored.forwarding.any_active());
}

#[test]
fn stored_account_round_trips() {
    let stored = StoredAccount {
        server: "sip.example.com".into(),
        username: "alice".into(),
        display_name: Some("Alice".into()),
        transport: Transport::Tcp,
        stun_server: Some("stun.example.net".into()),
        codecs: vec!["PCMU/8000/1".into(), "PCMA/8000/1".into()],
        position: Some(2),
        forwarding: crate::config::Forwarding {
            unconditional_target: "1002".into(),
            busy_target: String::new(),
            no_answer_target: "sip:vm@example.com".into(),
            rings: 45,
        },
    };
    let json = serde_json::to_string(&stored).expect("serialize");
    let round: StoredAccount = serde_json::from_str(&json).expect("re-parse");
    assert_eq!(round, stored);
}

// ── FilePasswordStore ──────────────────────────────────────────

#[test]
fn file_store_round_trips() {
    let dir = temp_dir("file-rt");
    let store = FilePasswordStore::new(&dir);
    store.save("alice", "secret-pw").expect("save");
    assert_eq!(store.load("alice").expect("load"), Some("secret-pw".into()));
    store.delete("alice").expect("delete");
    assert_eq!(store.load("alice").expect("load after delete"), None);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn file_store_overwrites_existing_entry() {
    let dir = temp_dir("file-overwrite");
    let store = FilePasswordStore::new(&dir);
    store.save("alice", "old").expect("save old");
    store.save("alice", "new").expect("save new");
    assert_eq!(store.load("alice").expect("load"), Some("new".into()));
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn file_store_password_never_in_account_json() {
    let dir = temp_dir("file-nopass");
    let store = FilePasswordStore::new(&dir);
    save_account(&dir, &test_account(), &store).expect("save");

    let raw = std::fs::read_to_string(dir.join("account.json")).expect("file");
    assert!(
        !raw.contains("hunter2-secret"),
        "password must never be written to the config file; got: {raw}"
    );
    assert!(
        raw.contains("alice"),
        "account settings must be in the file"
    );
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn file_store_empty_map_removes_file() {
    let dir = temp_dir("file-empty");
    let store = FilePasswordStore::new(&dir);
    store.save("alice", "pw-alice").expect("save alice");
    store.save("bob", "pw-bob").expect("save bob");
    store.delete("alice").expect("delete alice");
    // File still exists (bob remains).
    assert!(dir.join("credentials").exists());
    store.delete("bob").expect("delete bob");
    // Empty-map cleanup: file must be absent.
    assert!(
        !dir.join("credentials").exists(),
        "credentials file should be removed when empty"
    );
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn file_store_delete_is_idempotent() {
    let dir = temp_dir("file-idem");
    let store = FilePasswordStore::new(&dir);
    // Deleting a non-existent username on a non-existent file is fine.
    store.delete("nobody").expect("delete absent");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn file_store_round_trips_through_save_account() {
    let dir = temp_dir("file-account");
    let store = FilePasswordStore::new(&dir);
    save_account(&dir, &test_account(), &store).expect("save");

    let loaded = load_account(&dir, &store).expect("load").expect("ok");
    assert_eq!(loaded, test_account());
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn file_store_permissions_are_600() {
    let dir = temp_dir("file-perms");
    let store = FilePasswordStore::new(&dir);
    store.save("alice", "secret").expect("save");

    let path = dir.join("credentials");
    let meta = std::fs::metadata(&path).expect("credentials file must exist");
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mode = meta.permissions().mode() & 0o777;
        assert_eq!(
            mode, 0o600,
            "credentials file must be created 0o600, got {mode:o}"
        );
    }
    let _ = std::fs::remove_dir_all(&dir);
}

#[cfg(unix)]
#[test]
fn file_store_tightens_preexisting_loose_permissions() {
    use std::os::unix::fs::PermissionsExt;
    let dir = temp_dir("file-perms-fix");
    std::fs::create_dir_all(&dir).unwrap();
    // Pre-create with world-readable junk, as if planted by another tool.
    let path = dir.join("credentials");
    std::fs::write(&path, "{}").unwrap();
    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o644)).unwrap();

    let store = FilePasswordStore::new(&dir);
    store.save("alice", "secret").expect("save");

    let mode = std::fs::metadata(&path).unwrap().permissions().mode() & 0o777;
    assert_eq!(
        mode, 0o600,
        "save must tighten stale permissions, got {mode:o}"
    );
    let _ = std::fs::remove_dir_all(&dir);
}

// ── restore_password_from_keychain ─────────────────────────────

#[test]
fn restore_backfills_when_file_lacks_password() {
    let dir = temp_dir("restore-missing");
    let file_store = FilePasswordStore::new(&dir);
    // Simulate a legacy install: account.json exists, keychain has the pw,
    // file store does not.
    save_account(&dir, &test_account(), &MemoryStore::default()).expect("seed account.json");
    // account.json is now on disk; credentials file is absent (MemoryStore
    // held the password, not the file).
    assert!(!dir.join("credentials").exists());

    // Stubbed keychain reader holds the password under "alice".
    let keyring = MemoryStore::default();
    keyring.save("alice", "hunter2-secret").unwrap();

    let restored = restore_password_from_keychain(&dir, &keyring);
    assert_eq!(restored, Some("alice".into()));
    assert!(dir.join("credentials").exists());
    assert_eq!(
        file_store.load("alice").expect("load"),
        Some("hunter2-secret".into())
    );
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn restore_no_op_when_file_already_has_password() {
    let dir = temp_dir("restore-present");
    let store = FilePasswordStore::new(&dir);
    // File store already has the password.
    save_account(&dir, &test_account(), &store).expect("seed with file store");
    // Stubbed keyring has a *different* password — must NOT be used.
    let keyring = MemoryStore::default();
    keyring.save("alice", "wrong-keychain").unwrap();

    let restored = restore_password_from_keychain(&dir, &keyring);
    assert_eq!(restored, None);
    // The file-store password is untouched.
    assert_eq!(
        store.load("alice").expect("load"),
        Some("hunter2-secret".into())
    );
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn restore_noop_when_no_account_json() {
    let dir = temp_dir("restore-no-json");
    let keyring = MemoryStore::default();
    let r = restore_password_from_keychain(&dir, &keyring);
    assert_eq!(r, None);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn restore_silently_skips_on_keychain_error() {
    let dir = temp_dir("restore-err");
    // Seed account.json but NOT the credentials file.
    save_account(&dir, &test_account(), &MemoryStore::default()).expect("seed");
    assert!(!dir.join("credentials").exists());

    // Stubbed reader that always errors.
    struct FailingReader;
    impl PasswordStore for FailingReader {
        fn save(&self, _: &str, _: &str) -> Result<(), String> {
            Err("simulated keyring failure".into())
        }
        fn load(&self, _: &str) -> Result<Option<String>, String> {
            Err("simulated keyring failure".into())
        }
        fn delete(&self, _: &str) -> Result<(), String> {
            Err("simulated keyring failure".into())
        }
    }

    // Must NOT panic / return Err — just log and return None.
    let r = restore_password_from_keychain(&dir, &FailingReader);
    assert_eq!(r, None);
    assert!(!dir.join("credentials").exists());
    let _ = std::fs::remove_dir_all(&dir);
}

/// Real-OS verification for 3.4: saves to the actual keychain and
/// asserts the file has no password. Needs an unlocked credential
/// store, so it is ignored by default (run with `--ignored` on a
/// logged-in desktop). Uses a throwaway service + username so it never
/// touches a real saved account, and cleans up on every exit path.
#[test]
#[ignore = "touches the real OS credential store"]
fn real_keychain_round_trip() {
    let service = format!("softphone-test-{}", std::process::id());
    let username = format!("it-user-{}", std::process::id());
    let store = KeychainStore::with_service(&service);
    let dir = temp_dir("keychain");
    let cfg = AccountConfig {
        username: username.clone(),
        ..test_account()
    };

    // Best-effort cleanup on any exit path (panic or assertion).
    struct Cleanup {
        dir: PathBuf,
        store: KeychainStore,
        username: String,
    }
    impl Drop for Cleanup {
        fn drop(&mut self) {
            let _ = delete_account(&self.dir, &self.store);
            let _ = self.store.delete(&self.username);
            let _ = std::fs::remove_dir_all(&self.dir);
        }
    }
    let _cleanup = Cleanup {
        dir: dir.clone(),
        store: store.clone(),
        username: username.clone(),
    };

    save_account(&dir, &cfg, &store).expect("save to real keychain");
    let raw = std::fs::read_to_string(dir.join("account.json")).expect("file");
    assert!(
        !raw.contains("hunter2-secret"),
        "password leaked into file: {raw}"
    );
    let loaded = load_account(&dir, &store)
        .expect("file exists")
        .expect("load ok");
    assert_eq!(loaded, cfg);
}

// ── Multi-account storage ──────────────────────────────────────

fn stored_with_new_fields() -> StoredAccount {
    StoredAccount {
        server: "sip.example.com".into(),
        username: "alice".into(),
        display_name: Some("Alice".into()),
        transport: Transport::Tcp,
        stun_server: Some("stun.example.net".into()),
        codecs: vec!["PCMU/8000/1".into(), "PCMA/8000/1".into()],
        position: Some(0),
        forwarding: Default::default(),
    }
}

#[test]
fn save_and_get_account_round_trips_with_new_fields() {
    let dir = temp_dir("multi-rt");
    let store = MemoryStore::default();
    let id = AccountId::new_v4();
    save_account_at(&dir, &id, &stored_with_new_fields(), "pw-123", &store).expect("save");
    let loaded = get_account(&dir, &id, &store)
        .expect("get returns Some")
        .expect("no load error");
    assert_eq!(loaded.server, "sip.example.com");
    assert_eq!(loaded.username, "alice");
    assert_eq!(loaded.password, "pw-123");
    // Password must never be in the file.
    let raw =
        std::fs::read_to_string(dir.join("accounts").join(format!("{id}.json"))).expect("file");
    assert!(!raw.contains("pw-123"));
    // The form-only fields survive the round-trip.
    assert!(raw.contains("PCMU/8000/1"));
    assert!(raw.contains("\"position\": 0"));
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn list_accounts_sorted_by_position() {
    let dir = temp_dir("multi-list");
    let store = MemoryStore::default();
    // position 2
    let id_a = AccountId::new_v4();
    save_account_at(
        &dir,
        &id_a,
        &StoredAccount {
            position: Some(2),
            ..stored_with_new_fields()
        },
        "pw",
        &store,
    )
    .expect("save A");
    // position 0
    let id_b = AccountId::new_v4();
    save_account_at(
        &dir,
        &id_b,
        &StoredAccount {
            position: Some(0),
            ..stored_with_new_fields()
        },
        "pw",
        &store,
    )
    .expect("save B");
    // no position
    let id_c = AccountId::new_v4();
    let mut c = stored_with_new_fields();
    c.position = None;
    save_account_at(&dir, &id_c, &c, "pw", &store).expect("save C");

    let list = list_accounts(&dir).expect("list");
    assert_eq!(list.len(), 3);
    // Sorted by position: B (0), A (2), C (None→last).
    assert_eq!(list[0].0, id_b);
    assert_eq!(list[1].0, id_a);
    assert_eq!(list[2].0, id_c);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn save_account_at_rejects_a_cross_server_username_credential_clobber() {
    let dir = temp_dir("multi-credential-conflict");
    let store = MemoryStore::default();
    let first = AccountId::new_v4();
    let second = AccountId::new_v4();
    save_account_at(&dir, &first, &stored_with_new_fields(), "first-pw", &store)
        .expect("save first server");
    let mut other_server = stored_with_new_fields();
    other_server.server = "sip2.example.com".into();

    let err = save_account_at(&dir, &second, &other_server, "second-pw", &store)
        .expect_err("one username cannot hold two server passwords");

    assert!(err.contains("already used"), "unexpected error: {err}");
    assert_eq!(
        store.load("alice").expect("first password"),
        Some("first-pw".into())
    );
    assert_eq!(list_accounts(&dir).expect("only first account").len(), 1);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn delete_account_at_removes_file_and_password() {
    let dir = temp_dir("multi-del");
    let store = MemoryStore::default();
    let id = AccountId::new_v4();
    save_account_at(&dir, &id, &stored_with_new_fields(), "secret-pw", &store).expect("save");
    assert!(dir.join("accounts").join(format!("{id}.json")).exists());
    assert_eq!(store.load("alice").expect("load"), Some("secret-pw".into()));

    delete_account_at(&dir, &id, &store).expect("delete");
    assert!(!dir.join("accounts").join(format!("{id}.json")).exists());
    assert_eq!(store.load("alice").expect("load after delete"), None);

    // Idempotent — second delete is fine.
    delete_account_at(&dir, &id, &store).expect("delete again");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn delete_account_at_keeps_a_password_shared_by_another_account() {
    let dir = temp_dir("multi-del-shared-password");
    let store = MemoryStore::default();
    let first = AccountId::new_v4();
    let second = AccountId::new_v4();
    save_account_at(&dir, &first, &stored_with_new_fields(), "secret-pw", &store)
        .expect("save first");
    save_account_at(
        &dir,
        &second,
        &stored_with_new_fields(),
        "secret-pw",
        &store,
    )
    .expect("save duplicate");

    delete_account_at(&dir, &first, &store).expect("delete first duplicate");

    assert_eq!(
        store.load("alice").expect("shared password remains"),
        Some("secret-pw".into())
    );
    assert!(get_account(&dir, &second, &store)
        .expect("duplicate still exists")
        .is_ok());

    delete_account_at(&dir, &second, &store).expect("delete last duplicate");
    assert_eq!(store.load("alice").expect("last delete"), None);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn list_accounts_empty_dir_returns_empty() {
    let dir = temp_dir("multi-empty");
    assert_eq!(list_accounts(&dir).expect("list").len(), 0);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn reorder_accounts_writes_sequential_positions() {
    let dir = temp_dir("multi-reorder");
    let store = MemoryStore::default();
    let id_a = AccountId::new_v4();
    let id_b = AccountId::new_v4();
    save_account_at(
        &dir,
        &id_a,
        &StoredAccount {
            position: Some(0),
            ..stored_with_new_fields()
        },
        "pw",
        &store,
    )
    .expect("save A");
    save_account_at(
        &dir,
        &id_b,
        &StoredAccount {
            position: Some(1),
            ..stored_with_new_fields()
        },
        "pw",
        &store,
    )
    .expect("save B");

    // Reorder: B first, A second.
    reorder_accounts(&dir, &[id_b, id_a]).expect("reorder");

    let list = list_accounts(&dir).expect("list");
    assert_eq!(list[0].0, id_b);
    assert_eq!(list[1].0, id_a);
    // Verify persisted positions.
    let ra: StoredAccount = serde_json::from_str(
        &std::fs::read_to_string(dir.join("accounts").join(format!("{id_b}.json"))).unwrap(),
    )
    .unwrap();
    let rb: StoredAccount = serde_json::from_str(
        &std::fs::read_to_string(dir.join("accounts").join(format!("{id_a}.json"))).unwrap(),
    )
    .unwrap();
    assert_eq!(ra.position, Some(0));
    assert_eq!(rb.position, Some(1));
    let _ = std::fs::remove_dir_all(&dir);
}

// ── Global settings ──────────────────────────────────────────────

#[test]
fn settings_default_when_no_file() {
    let dir = temp_dir("settings-default");
    let s = load_settings(&dir);
    assert!(s.enabled_accounts.is_empty());
    assert_eq!(s.stun_server, None);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn settings_round_trip() {
    let dir = temp_dir("settings-rt");
    let id = AccountId::new_v4();
    let s = GlobalSettings {
        enabled_accounts: vec![id],
        stun_server: Some("stun.example.net:19302".into()),
    };
    save_settings(&dir, &s).expect("save");
    let loaded = load_settings(&dir);
    assert_eq!(loaded, s);
    let _ = std::fs::remove_dir_all(&dir);
}

/// Enabling is set-union: several accounts may be enabled at once, and
/// enabling twice keeps one entry. Disabling removes only that entry.
#[test]
fn set_enabled_is_a_set_union() {
    let dir = temp_dir("set-enabled");
    let id_a = AccountId::new_v4();
    let id_b = AccountId::new_v4();

    // Enable A, then B: both stay enabled (multiple registrations allowed).
    let changed = set_enabled(&dir, &id_a, true).expect("enable A");
    assert!(changed);
    let changed = set_enabled(&dir, &id_b, true).expect("enable B");
    assert!(changed);
    assert_eq!(load_settings(&dir).enabled_accounts, vec![id_a, id_b]);

    // Enable A again: no change to write back.
    let changed = set_enabled(&dir, &id_a, true).expect("enable A again");
    assert!(!changed, "double-enable is a no-op");
    assert_eq!(load_settings(&dir).enabled_accounts, vec![id_a, id_b]);

    // Disable A: B remains.
    let changed = set_enabled(&dir, &id_a, false).expect("disable A");
    assert!(changed);
    assert_eq!(load_settings(&dir).enabled_accounts, vec![id_b]);

    // Disable B again: cleared (the vec is now empty).
    let changed = set_enabled(&dir, &id_b, false).expect("disable B");
    assert!(changed);
    assert!(load_settings(&dir).enabled_accounts.is_empty());
    // Disabling once more still succeeds and still changes nothing.
    let changed = set_enabled(&dir, &id_b, false).expect("disable B again");
    assert!(!changed, "disable of a disabled account changes nothing");
    let _ = std::fs::remove_dir_all(&dir);
}

/// One-way upgrade: a settings file written by the single-account build
/// carries `enabled_account` (not a vec). Loading must hand that account
/// over to `enabled_accounts`, so the old installation's line comes back
/// enabled — and after the next save the file is in the new shape (the
/// upgrade is one-way: no dual-write, `enabled_account` is never written).
#[test]
fn old_settings_file_upgrades_to_enabled_accounts() {
    let dir = temp_dir("settings-legacy");
    let id = AccountId::new_v4();
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(
        dir.join("settings.json"),
        format!(
            "{{\n  \"enabled_account\": \"{id}\",\n  \"stun_server\": \"stun.example.net:19302\"\n}}"
        ),
    )
    .unwrap();

    let s = load_settings(&dir);
    assert_eq!(
        s.enabled_accounts,
        vec![id],
        "the old single enabled account must surface as vec-of-one"
    );
    assert_eq!(
        s.stun_server.as_deref(),
        Some("stun.example.net:19302"),
        "the legacy probe must not discard the rest of the file"
    );

    // The upgrade is one-way: a save writes the new shape only.
    save_settings(&dir, &s).expect("save");
    let raw = std::fs::read_to_string(dir.join("settings.json")).unwrap();
    assert!(
        !raw.contains("enabled_account\""),
        "the legacy key must never be written back: {raw}"
    );
    assert!(raw.contains("enabled_accounts"));
    assert_eq!(load_settings(&dir).enabled_accounts, vec![id]);
    let _ = std::fs::remove_dir_all(&dir);
}

/// A new-shape settings file loads as-is, and a file that is neither shape
/// (garbage) falls back to defaults rather than losing the account list.
#[test]
fn garbage_settings_fall_back_to_defaults() {
    let dir = temp_dir("settings-garbage");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("settings.json"), "not json").unwrap();
    let s = load_settings(&dir);
    assert!(s.enabled_accounts.is_empty());
    assert_eq!(s.stun_server, None);
    let _ = std::fs::remove_dir_all(&dir);
}

// ── Legacy migration ─────────────────────────────────────────────

#[test]
fn migrate_legacy_account_moves_file_and_enables() {
    let dir = temp_dir("migrate-legacy");
    let store = MemoryStore::default();
    // Write a legacy account.json + its password in the store.
    let config = test_account();
    save_account(&dir, &config, &store).expect("save legacy");

    let id = migrate_legacy_account(&dir).expect("migration runs");

    // Legacy file is gone; account file exists under accounts/<uuid>.json.
    assert!(!dir.join("account.json").exists());
    assert!(dir.join("accounts").join(format!("{id}.json")).exists());
    // New account is enabled.
    assert_eq!(load_settings(&dir).enabled_accounts, vec![id]);
    // Password preserved keyed by username.
    assert_eq!(
        store.load(&config.username).expect("load"),
        Some(config.password.clone())
    );
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn migrate_legacy_account_reuse_preserves_newer_settings_and_disabled_state() {
    let dir = temp_dir("migrate-reuse");
    let store = MemoryStore::default();
    let config = test_account();
    save_account(&dir, &config, &store).expect("save first legacy account");
    let first = migrate_legacy_account(&dir).expect("first migration runs");

    // The user consolidates in the multi-account UI after a failed or
    // ambiguous migration: newer settings win and a deliberate disable stays.
    let mut newer = StoredAccount::from_config(&config);
    newer.display_name = Some("New UI name".into());
    newer.codecs = vec!["PCMA/8000/1".into()];
    save_account_at(&dir, &first, &newer, &config.password, &store)
        .expect("newer per-account settings");
    set_enabled(&dir, &first, false).expect("user disables survivor");
    let stale = AccountConfig {
        display_name: Some("Stale legacy name".into()),
        ..config.clone()
    };
    save_account(&dir, &stale, &store).expect("legacy file remains");

    let second = migrate_legacy_account(&dir).expect("retry reuses the stable id");

    assert_eq!(second, first);
    assert!(!dir.join("account.json").exists());
    let accounts = list_accounts(&dir).expect("list migrated accounts");
    assert_eq!(accounts.len(), 1, "a repeated migration adds no duplicate");
    assert_eq!(accounts[0].1.display_name.as_deref(), Some("New UI name"));
    assert_eq!(accounts[0].1.codecs, vec!["PCMA/8000/1"]);
    assert!(
        load_settings(&dir).enabled_accounts.is_empty(),
        "migration never re-enables a deliberate disable"
    );
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn migrate_legacy_account_refuses_ambiguous_duplicates() {
    let dir = temp_dir("migrate-ambiguous");
    let store = MemoryStore::default();
    let config = test_account();
    let stored = StoredAccount::from_config(&config);
    let first = AccountId::new_v4();
    let second = AccountId::new_v4();
    save_account_at(&dir, &first, &stored, &config.password, &store).expect("first duplicate");
    save_account_at(&dir, &second, &stored, &config.password, &store).expect("second duplicate");
    save_account(&dir, &config, &store).expect("legacy account");

    assert_eq!(migrate_legacy_account(&dir), None);
    assert!(
        dir.join("account.json").exists(),
        "legacy file stays for retry"
    );
    assert_eq!(list_accounts(&dir).expect("list accounts").len(), 2);
    assert!(load_settings(&dir).enabled_accounts.is_empty());
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn migrate_legacy_account_refuses_a_cross_server_username_conflict() {
    let dir = temp_dir("migrate-credential-conflict");
    let store = MemoryStore::default();
    let config = test_account();
    let existing = AccountId::new_v4();
    save_account_at(
        &dir,
        &existing,
        &StoredAccount::from_config(&config),
        &config.password,
        &store,
    )
    .expect("existing server account");
    let legacy = AccountConfig {
        server: "sip2.example.com".into(),
        ..config.clone()
    };
    std::fs::write(
        dir.join("account.json"),
        serde_json::to_string_pretty(&StoredAccount::from_config(&legacy)).unwrap(),
    )
    .expect("leftover legacy file");

    assert_eq!(migrate_legacy_account(&dir), None);

    assert!(dir.join("account.json").exists());
    assert_eq!(list_accounts(&dir).expect("no conflict written").len(), 1);
    assert!(load_settings(&dir).enabled_accounts.is_empty());
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn migrate_legacy_account_keeps_legacy_when_enabling_fails() {
    let dir = temp_dir("migrate-enable-error");
    let store = MemoryStore::default();
    let config = test_account();
    save_account(&dir, &config, &store).expect("legacy account");
    // A directory at settings.json makes the enabled-set write fail after the
    // account file has been migrated. The legacy file must remain for retry.
    std::fs::create_dir(dir.join("settings.json")).expect("block settings file");

    assert_eq!(migrate_legacy_account(&dir), None);
    assert!(dir.join("account.json").exists());
    assert!(
        list_accounts(&dir)
            .expect("partial migration rolls back")
            .is_empty(),
        "a failed new migration leaves no half-created account"
    );
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn migrate_legacy_account_noop_when_absent() {
    let dir = temp_dir("migrate-noop");
    assert_eq!(migrate_legacy_account(&dir), None);
    let _ = std::fs::remove_dir_all(&dir);
}

/// Editing the legacy account to a different AOR must not leave the old
/// line registered: `register_account` replaces only a handle whose AOR
/// matches, so without an explicit unregister the old AOR's UA stays up
/// next to the new one (prior Spec review finding).
#[test]
fn editing_the_legacy_account_to_a_new_aor_unregisters_the_old_line() {
    let dir = temp_dir("aor-edit");
    let store = MemoryStore::default();
    let engine = crate::testing::FakeEngine::default();
    let mut phone = crate::phone::Phone::new(Box::new(engine.clone()));

    let form = |user: &str| AccountForm {
        server: "sip.example.com".into(),
        username: user.into(),
        display_name: None,
        transport: "udp".into(),
        stun_server: None,
        codecs: None,
        forwarding: None,
        password: Some("secret".into()),
    };

    save_account_on_owner(&mut phone, &dir, &store, form("alice")).expect("first save");
    let old_ua = phone
        .find_ua("alice", "sip.example.com")
        .expect("the first save registers the line");

    save_account_on_owner(&mut phone, &dir, &store, form("bob")).expect("edit to a new AOR");

    assert_eq!(
        phone.find_ua("alice", "sip.example.com"),
        None,
        "the old AOR must not stay registered after the edit"
    );
    assert!(
        phone.find_ua("bob", "sip.example.com").is_some(),
        "the new AOR is registered"
    );
    assert!(
        engine
            .commands()
            .contains(&crate::testing::FakeCommand::RemoveAccount(old_ua)),
        "the old handle was unregistered before the new one registered"
    );
    let _ = std::fs::remove_dir_all(&dir);
}

// ── Merged account rows (ticket #44) ─────────────────────────────

fn live_alice(state: crate::account::AccountState) -> crate::engine::AccountStatus {
    crate::engine::AccountStatus {
        id: 7,
        address: "sip:alice@sip.example.com".into(),
        state,
        config: test_account(),
    }
}

#[test]
fn merged_rows_elect_the_first_enabled_row_as_the_aor_owner() {
    // Stored order puts the duplicate first; enabled-set order elects.
    let owner = AccountId::new_v4();
    let duplicate = AccountId::new_v4();
    let disabled = AccountId::new_v4();
    let stored = vec![
        (duplicate, stored_with_new_fields()),
        (owner, stored_with_new_fields()),
        (disabled, stored_with_new_fields()),
    ];
    let live = vec![live_alice(crate::account::AccountState::Registered)];

    let rows = merge_accounts(stored, &[owner, duplicate], &live);

    assert_eq!(rows.len(), 3);
    let by_id = |id: AccountId| rows.iter().find(|r| r.id == id).expect("row present");
    assert_eq!(
        by_id(owner).presence,
        AccountPresence::Tracked {
            handle: Some(7),
            state: crate::account::AccountState::Registered,
        }
    );
    assert!(by_id(owner).enabled());
    assert_eq!(by_id(owner).address(), "sip:alice@sip.example.com");
    assert_eq!(
        by_id(duplicate).presence,
        AccountPresence::DuplicateOf(owner)
    );
    assert!(by_id(duplicate).enabled());
    // A disabled row never borrows the owner's live handle.
    assert_eq!(by_id(disabled).presence, AccountPresence::Disabled);
    assert!(!by_id(disabled).enabled());
    assert_eq!(by_id(disabled).address(), "sip:alice@sip.example.com");
}

#[test]
fn merged_row_for_an_enabled_owner_without_a_live_handle_is_tracked_unregistered() {
    let owner = AccountId::new_v4();

    let rows = merge_accounts(vec![(owner, stored_with_new_fields())], &[owner], &[]);

    assert_eq!(
        rows[0].presence,
        AccountPresence::Tracked {
            handle: None,
            state: crate::account::AccountState::Unregistered,
        }
    );
    assert!(rows[0].enabled());
}

#[test]
fn merged_accounts_loads_stored_rows_and_enabled_set_from_disk() {
    let dir = temp_dir("merged-from-disk");
    let store = MemoryStore::default();
    let owner = AccountId::new_v4();
    let other = AccountId::new_v4();
    save_account_at(&dir, &owner, &stored_with_new_fields(), "pw", &store).expect("save owner");
    save_account_at(&dir, &other, &stored_with_new_fields(), "pw", &store).expect("save other");
    set_enabled(&dir, &owner, true).expect("enable owner");
    let live = vec![live_alice(crate::account::AccountState::Registering)];

    let rows = merged_accounts(&dir, &live).expect("merged rows");

    let owner_row = rows.iter().find(|r| r.id == owner).expect("owner row");
    assert_eq!(
        owner_row.presence,
        AccountPresence::Tracked {
            handle: Some(7),
            state: crate::account::AccountState::Registering,
        }
    );
    let other_row = rows.iter().find(|r| r.id == other).expect("other row");
    assert_eq!(other_row.presence, AccountPresence::Disabled);
    assert_eq!(other_row.stored.username, "alice");
    let _ = std::fs::remove_dir_all(&dir);
}
