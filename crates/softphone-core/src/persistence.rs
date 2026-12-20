//! Account persistence (sip-account spec, M2 task 3.4).
//!
//! Split storage with a hard guarantee:
//!
//! - a JSON file in the app config dir holds everything except the
//!   password — the serialized struct simply has no password field, so the
//!   password can never end up in the file;
//! - the password lives in a separate `credentials` file (file-backed store,
//!   `FilePasswordStore`) with owner-only `0o600` permissions, or in the OS
//!   credential store (macOS Keychain / Windows Credential Manager / Secret
//!   Service) via the `keyring` crate (`KeychainStore`).
//!
//! Threat model: `credentials` is **cleartext at rest**. The `0o600` mode
//! only blocks *other* OS users; any process running as the same user can
//! read the passwords. This is the same protection level most SIP clients
//! offer, but weaker than the OS credential store — prefer `KeychainStore`
//! on platforms where it is usable.
//!
//! Storage logic is written against the [`PasswordStore`] trait so tests run
//! headless with an in-memory store; production uses [`FilePasswordStore`].

use std::collections::HashMap;
use std::io::Write;
use std::path::{Path, PathBuf};

#[cfg(unix)]
use std::os::unix::fs::OpenOptionsExt;

use serde::{Deserialize, Serialize};

use crate::account::AccountState;
use crate::config::{AccountConfig, Transport};
use crate::engine::{AccountStatus, UAId};

/// Subdirectory under the OS config dir where the account file lives.
const APP_DIR: &str = "cyphone";

/// The same directory under the app's previous name. An install from before
/// the rename keeps its account, contacts and history by being moved once.
const LEGACY_APP_DIR: &str = "softphone";

/// File name of the account JSON.
const ACCOUNT_FILE: &str = "account.json";

/// File name of the JSON credentials map (`FilePasswordStore`).
const CREDENTIALS_FILE: &str = "credentials";

/// keyring service name for this application.
const KEYRING_SERVICE: &str = "softphone";

/// Subdirectory under the config dir holding per-account `<uuid>.json` files.
const ACCOUNTS_DIR: &str = "accounts";

/// Stable account identifier (UUID v4).
pub type AccountId = uuid::Uuid;

/// Serialized account settings — deliberately has no password field.
///
/// Populated from [`AccountConfig`] on the legacy single-account path; the
/// multi-account UI form fills `codecs` and `position`. Both are
/// `serde(default)` so legacy files deserialize cleanly, and keys written by
/// older builds that the engine never consumed are ignored on load.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct StoredAccount {
    pub server: String,
    pub username: String,
    pub display_name: Option<String>,
    pub transport: Transport,
    pub stun_server: Option<String>,
    /// Ordered audio codec preference, engine-spelled (`name/srate/ch`).
    /// Absent or empty means the engine's own order — which is why the
    /// default is an empty list rather than a built-in one.
    #[serde(default)]
    pub codecs: Vec<String>,
    /// Display-order position for the accounts list.
    #[serde(default)]
    pub position: Option<u32>,
    /// Call-forwarding rules. Absent in files written before the feature —
    /// the default is every rule off.
    #[serde(default)]
    pub forwarding: crate::config::Forwarding,
}

impl StoredAccount {
    fn from_config(c: &AccountConfig) -> Self {
        Self {
            server: c.server.clone(),
            username: c.username.clone(),
            display_name: c.display_name.clone(),
            transport: c.transport,
            stun_server: c.stun_server.clone(),
            codecs: c.codecs.clone(),
            forwarding: c.forwarding.clone(),
            position: None,
        }
    }

    pub fn into_config(self, password: String) -> AccountConfig {
        AccountConfig {
            server: self.server,
            username: self.username,
            password,
            display_name: self.display_name,
            transport: self.transport,
            stun_server: self.stun_server,
            codecs: self.codecs,
            forwarding: self.forwarding,
        }
    }
}

/// Password storage abstraction (OS credential store in production, memory
/// in tests).
pub trait PasswordStore: Send + Sync {
    /// Store the password for the username.
    fn save(&self, username: &str, password: &str) -> Result<(), String>;
    /// Load the password; `None` when nothing is stored.
    fn load(&self, username: &str) -> Result<Option<String>, String>;
    /// Remove the stored password.
    fn delete(&self, username: &str) -> Result<(), String>;
}

/// Real credential store backed by the OS keychain (`keyring` crate).
///
/// The service name is configurable so tests can use an isolated service
/// instead of the production one.
#[derive(Debug, Clone)]
pub struct KeychainStore {
    service: String,
}

impl KeychainStore {
    /// Store under a custom keyring service (used by the ignored
    /// real-keychain test to avoid touching real credentials).
    fn with_service(service: &str) -> Self {
        Self {
            service: service.to_string(),
        }
    }
}

impl Default for KeychainStore {
    fn default() -> Self {
        Self::with_service(KEYRING_SERVICE)
    }
}

impl PasswordStore for KeychainStore {
    fn save(&self, username: &str, password: &str) -> Result<(), String> {
        keyring::Entry::new(&self.service, username)
            .and_then(|e| e.set_password(password))
            .map_err(|e| e.to_string())
    }

    fn load(&self, username: &str) -> Result<Option<String>, String> {
        let entry = match keyring::Entry::new(&self.service, username) {
            Ok(e) => e,
            Err(e) => return Err(e.to_string()),
        };
        match entry.get_password() {
            Ok(p) => Ok(Some(p)),
            // No credential = nothing stored, not an error.
            Err(keyring::Error::NoEntry) => Ok(None),
            Err(e) => Err(e.to_string()),
        }
    }

    fn delete(&self, username: &str) -> Result<(), String> {
        let entry = match keyring::Entry::new(&self.service, username) {
            Ok(e) => e,
            Err(e) => return Err(e.to_string()),
        };
        match entry.delete_credential() {
            Ok(()) => Ok(()),
            Err(keyring::Error::NoEntry) => Ok(()),
            Err(e) => Err(e.to_string()),
        }
    }
}

/// File-backed password store: serializes `{"<username>": "<password>"}`
/// to `<dir>/credentials` with owner-only `0o600` permissions on Unix.
///
/// This is the default store in production — every Rust construction site
/// builds a `FilePasswordStore`. Writes are atomic: the map goes to a temp
/// file created with `OpenOptions::mode(0o600)` (no umask window) and is
/// `rename`d over `credentials`, so a crash can never leave a truncated file
/// and a pre-existing file with looser permissions is always replaced by a
/// fresh `0o600` one. An empty map is never persisted — the file is removed
/// entirely when the last entry is deleted.
#[derive(Debug, Clone)]
pub struct FilePasswordStore {
    dir: PathBuf,
}

impl FilePasswordStore {
    pub fn new(dir: &Path) -> Self {
        Self {
            dir: dir.to_path_buf(),
        }
    }

    fn credentials_file(&self) -> PathBuf {
        self.dir.join(CREDENTIALS_FILE)
    }

    /// Read the full credentials map; an absent file is treated as empty.
    fn read_map(&self) -> std::io::Result<HashMap<String, String>> {
        match std::fs::read_to_string(self.credentials_file()) {
            Ok(raw) => serde_json::from_str::<HashMap<String, String>>(&raw)
                .map_err(|e| std::io::Error::new(std::io::ErrorKind::InvalidData, e)),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(HashMap::new()),
            Err(e) => Err(e),
        }
    }

    /// Write the full credentials map atomically: temp file (created
    /// `0o600` on Unix) + rename over the target.
    fn write_map(&self, map: &HashMap<String, String>) -> std::io::Result<()> {
        std::fs::create_dir_all(&self.dir)?;
        let json = serde_json::to_string(map)
            .map_err(|e| std::io::Error::new(std::io::ErrorKind::InvalidData, e))?;
        let tmp = self.dir.join(".credentials.tmp");
        let mut opts = std::fs::OpenOptions::new();
        opts.write(true).create(true).truncate(true);
        #[cfg(unix)]
        opts.mode(0o600);
        let mut file = opts.open(&tmp)?;
        file.write_all(json.as_bytes())?;
        drop(file);
        // Atomic on POSIX and Windows (rename over existing target); the
        // destination always ends up with the temp file's fresh `0o600` mode.
        std::fs::rename(&tmp, self.credentials_file())?;
        Ok(())
    }
}

impl PasswordStore for FilePasswordStore {
    fn save(&self, username: &str, password: &str) -> Result<(), String> {
        let mut map = self
            .read_map()
            .map_err(|e| format!("cannot read credentials: {e}"))?;
        map.insert(username.to_string(), password.to_string());
        self.write_map(&map)
            .map_err(|e| format!("cannot write credentials: {e}"))
    }

    fn load(&self, username: &str) -> Result<Option<String>, String> {
        let map = self
            .read_map()
            .map_err(|e| format!("cannot read credentials: {e}"))?;
        Ok(map.get(username).cloned())
    }

    fn delete(&self, username: &str) -> Result<(), String> {
        let mut map = self
            .read_map()
            .map_err(|e| format!("cannot read credentials: {e}"))?;
        if map.remove(username).is_none() {
            return Ok(()); // idempotent: nothing to remove
        }
        if map.is_empty() {
            // Empty-map cleanup: remove the file entirely — never persist `{}`
            // or `null`. The file is simply absent when there are no secrets.
            match std::fs::remove_file(self.credentials_file()) {
                Ok(()) => Ok(()),
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
                Err(e) => Err(format!("cannot remove empty credentials file: {e}")),
            }
        } else {
            self.write_map(&map)
                .map_err(|e| format!("cannot write credentials: {e}"))
        }
    }
}

/// Default app config directory: `<OS config dir>/cyphone`.
///
/// A pre-rename `<OS config dir>/softphone` is moved into place on the first
/// launch, so a rename does not cost the user their account.
pub fn default_config_dir() -> PathBuf {
    let base = dirs::config_dir();
    let dir = base
        .as_ref()
        .map(|d| d.join(APP_DIR))
        .unwrap_or_else(|| PathBuf::from(APP_DIR));
    if let Some(base) = base {
        adopt_legacy_dir(&base.join(LEGACY_APP_DIR), &dir);
    }
    dir
}

/// Move `legacy` to `new` when `new` does not exist yet. Best effort: a
/// failed move must not stop the app from starting with a fresh directory.
fn adopt_legacy_dir(legacy: &Path, new: &Path) {
    if new.exists() || !legacy.exists() {
        return;
    }
    let _ = std::fs::rename(legacy, new);
}

/// Path of the account JSON inside the config dir.
fn account_file(dir: &Path) -> PathBuf {
    dir.join(ACCOUNT_FILE)
}

/// Return the conflict when saving `stored` would overwrite the password of
/// another account with the same username on a different server. Credentials
/// are keyed by username, so same-AOR duplicates may share one, but two
/// servers cannot hold different passwords under that key yet.
pub fn credential_conflict(
    dir: &Path,
    id: Option<&AccountId>,
    stored: &StoredAccount,
) -> Result<Option<String>, String> {
    for (other_id, other) in list_accounts(dir)? {
        if Some(&other_id) != id
            && other.username == stored.username
            && other.server != stored.server
        {
            return Ok(Some(format!(
                "username `{}` is already used on server `{}`; the credential store keys passwords by username",
                stored.username, other.server
            )));
        }
    }
    Ok(None)
}

/// Return the conflict when another stored row already owns this AOR. The
/// engine has one live UA per AOR, so a second row with different settings
/// would silently re-key that UA or tear it down on a failed save. Existing
/// duplicates remain readable and can be disabled, deleted or changed to a
/// unique AOR; this guard stops new or in-place duplicate saves.
pub fn aor_conflict(
    dir: &Path,
    id: Option<&AccountId>,
    stored: &StoredAccount,
) -> Result<Option<String>, String> {
    for (other_id, other) in list_accounts(dir)? {
        if Some(&other_id) != id
            && other.username == stored.username
            && other.server == stored.server
        {
            return Ok(Some(format!(
                "SIP address `sip:{}@{}` is already stored by account {other_id}",
                stored.username, stored.server
            )));
        }
    }
    Ok(None)
}

/// Persist an account: settings to `dir/account.json`, password to the
/// credential store. The file never contains the password.
pub fn save_account(
    dir: &Path,
    config: &AccountConfig,
    store: &dyn PasswordStore,
) -> Result<(), String> {
    config
        .validate()
        .map_err(|_| "invalid account configuration".to_string())?;
    let stored = StoredAccount::from_config(config);
    if let Some(conflict) = credential_conflict(dir, None, &stored)? {
        return Err(conflict);
    }
    std::fs::create_dir_all(dir).map_err(|e| format!("cannot create config dir: {e}"))?;
    let json = serde_json::to_string_pretty(&stored)
        .map_err(|e| format!("cannot serialize account: {e}"))?;
    std::fs::write(account_file(dir), json).map_err(|e| format!("cannot write config: {e}"))?;
    store
        .save(&config.username, &config.password)
        .map_err(|e| format!("cannot store password: {e}"))
}

/// Load the persisted account, if any (settings + password from the store).
/// `None` when nothing was persisted (or only half of it exists — treat
/// that as no account rather than returning a password-less config).
pub fn load_account(
    dir: &Path,
    store: &dyn PasswordStore,
) -> Option<Result<AccountConfig, String>> {
    let file = account_file(dir);
    let raw = std::fs::read_to_string(&file).ok()?;
    let stored: StoredAccount = match serde_json::from_str(&raw) {
        Ok(s) => s,
        Err(e) => return Some(Err(format!("cannot parse config: {e}"))),
    };
    match store.load(&stored.username) {
        Ok(Some(password)) => Some(Ok(stored.into_config(password))),
        Ok(None) => Some(Err("password missing from credential store".into())),
        Err(e) => Some(Err(format!("cannot read password: {e}"))),
    }
}

/// Load the legacy account's stored settings from `account.json` without
/// touching the credential store. A delete uses this to name the AOR it
/// must unregister even when the password read fails — a delete that
/// leaves the line registered is worse than a missing password.
pub fn load_account_file(dir: &Path) -> Option<StoredAccount> {
    let raw = std::fs::read_to_string(account_file(dir)).ok()?;
    serde_json::from_str(&raw).ok()
}

/// Remove the persisted account (file + password).
pub fn delete_account(dir: &Path, store: &dyn PasswordStore) -> Result<(), String> {
    let mut errors = Vec::new();
    if let Ok(raw) = std::fs::read_to_string(account_file(dir)) {
        if let Ok(stored) = serde_json::from_str::<StoredAccount>(&raw) {
            if let Err(e) = store.delete(&stored.username) {
                errors.push(format!("cannot delete password: {e}"));
            }
        }
    }
    match std::fs::remove_file(account_file(dir)) {
        Ok(()) => {}
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
        Err(e) => errors.push(format!("cannot delete config: {e}")),
    }
    if errors.is_empty() {
        Ok(())
    } else {
        Err(errors.join("; "))
    }
}

/// Path of the per-account JSON file `<dir>/accounts/<uuid>.json`.
fn account_file_at(dir: &Path, id: &AccountId) -> PathBuf {
    dir.join(ACCOUNTS_DIR).join(format!("{id}.json"))
}

/// Persist an account under `accounts/<id>.json` + password in the store.
///
/// Unlike the legacy `save_account`, this accepts the full `StoredAccount`
/// (including UI-only fields) so the multi-account form can round-trip them.
/// The file never contains the password.
pub fn save_account_at(
    dir: &Path,
    id: &AccountId,
    stored: &StoredAccount,
    password: &str,
    store: &dyn PasswordStore,
) -> Result<(), String> {
    if let Some(conflict) = credential_conflict(dir, Some(id), stored)? {
        return Err(conflict);
    }
    std::fs::create_dir_all(dir.join(ACCOUNTS_DIR))
        .map_err(|e| format!("cannot create accounts dir: {e}"))?;
    let json = serde_json::to_string_pretty(stored)
        .map_err(|e| format!("cannot serialize account: {e}"))?;
    std::fs::write(account_file_at(dir, id), json)
        .map_err(|e| format!("cannot write config: {e}"))?;
    store
        .save(&stored.username, password)
        .map_err(|e| format!("cannot store password: {e}"))
}

/// Load the raw `StoredAccount` settings for an account by ID (no password).
/// `None` when no file exists for `id`. Used by the FFI `get_account` verb to
/// return full settings without touching the credential store.
pub fn load_account_at(dir: &Path, id: &AccountId) -> Option<StoredAccount> {
    let raw = std::fs::read_to_string(account_file_at(dir, id)).ok()?;
    serde_json::from_str(&raw).ok()
}

/// Load a single account by ID (settings + password from the store).
/// `None` when no file exists for `id`.
/// `Some(Err)` when the file is corrupt or the password is missing.
pub fn get_account(
    dir: &Path,
    id: &AccountId,
    store: &dyn PasswordStore,
) -> Option<Result<AccountConfig, String>> {
    let raw = std::fs::read_to_string(account_file_at(dir, id)).ok()?;
    let stored: StoredAccount = match serde_json::from_str(&raw) {
        Ok(s) => s,
        Err(e) => return Some(Err(format!("cannot parse config: {e}"))),
    };
    match store.load(&stored.username) {
        Ok(Some(password)) => Some(Ok(stored.into_config(password))),
        Ok(None) => Some(Err("password missing from credential store".into())),
        Err(e) => Some(Err(format!("cannot read password: {e}"))),
    }
}

/// Delete an account by ID from `accounts/<id>.json` + its password from the
/// store. The password is kept while another stored account uses the same
/// username: duplicate AORs share one credential. File-absent is Ok
/// (idempotent). Password deletion errors are collected but don't abort file
/// deletion.
pub fn delete_account_at(
    dir: &Path,
    id: &AccountId,
    store: &dyn PasswordStore,
) -> Result<(), String> {
    let mut errors = Vec::new();
    let path = account_file_at(dir, id);
    if let Ok(raw) = std::fs::read_to_string(&path) {
        if let Ok(stored) = serde_json::from_str::<StoredAccount>(&raw) {
            let shared = match list_accounts(dir) {
                Ok(accounts) => accounts
                    .iter()
                    .any(|(other_id, other)| other_id != id && other.username == stored.username),
                Err(e) => {
                    // Keep the credential when sharing cannot be determined.
                    errors.push(format!("cannot check shared password: {e}"));
                    true
                }
            };
            if !shared {
                if let Err(e) = store.delete(&stored.username) {
                    errors.push(format!("cannot delete password: {e}"));
                }
            }
        }
    }
    match std::fs::remove_file(&path) {
        Ok(()) => {}
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
        Err(e) => errors.push(format!("cannot delete config: {e}")),
    }
    if errors.is_empty() {
        Ok(())
    } else {
        Err(errors.join("; "))
    }
}

/// List all persisted accounts with their IDs, sorted by `position` (accounts
/// without an explicit position sort last, by username).
///
/// Passwords are never included — the caller checks the credential store
/// separately if needed.
pub fn list_accounts(dir: &Path) -> Result<Vec<(AccountId, StoredAccount)>, String> {
    let acc_dir = dir.join(ACCOUNTS_DIR);
    let entries = match std::fs::read_dir(&acc_dir) {
        Ok(e) => e,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(e) => return Err(format!("cannot read accounts dir: {e}")),
    };
    let mut results: Vec<(AccountId, StoredAccount)> = Vec::new();
    for entry in entries {
        let entry = entry.map_err(|e| format!("cannot enumerate accounts: {e}"))?;
        let name = entry.file_name();
        let name = name
            .to_str()
            .ok_or_else(|| "non-UTF-8 account filename".to_string())?;
        if !name.ends_with(".json") {
            continue;
        }
        let id_str = &name[..name.len() - 5];
        let id = id_str
            .parse::<AccountId>()
            .map_err(|e| format!("invalid account id `{id_str}`: {e}"))?;
        let raw = std::fs::read_to_string(entry.path())
            .map_err(|e| format!("cannot read account file: {e}"))?;
        let stored: StoredAccount =
            serde_json::from_str(&raw).map_err(|e| format!("cannot parse account: {e}"))?;
        results.push((id, stored));
    }
    results.sort_by(|(_, a), (_, b)| {
        a.position
            .unwrap_or(u32::MAX)
            .cmp(&b.position.unwrap_or(u32::MAX))
            .then_with(|| a.username.cmp(&b.username))
    });
    Ok(results)
}

/// Reorder accounts: assigns sequential `position` values (0, 1, 2, …) to the
/// given ID sequence, persisting each account JSON.
pub fn reorder_accounts(dir: &Path, ids: &[AccountId]) -> Result<(), String> {
    for (i, id) in ids.iter().enumerate() {
        let path = account_file_at(dir, id);
        let raw = std::fs::read_to_string(&path).map_err(|e| format!("cannot read {id}: {e}"))?;
        let mut stored: StoredAccount =
            serde_json::from_str(&raw).map_err(|e| format!("cannot parse {id}: {e}"))?;
        stored.position = Some(i as u32);
        let json = serde_json::to_string_pretty(&stored)
            .map_err(|e| format!("cannot serialize {id}: {e}"))?;
        std::fs::write(&path, json).map_err(|e| format!("cannot write {id}: {e}"))?;
    }
    Ok(())
}

/// Migrate a legacy single-account `account.json` into the new `accounts/`
/// multi-account layout.
///
/// On first run after the multi-account change, the existing `account.json`
/// (its password already in the credential store, keyed by username) is moved
/// to `accounts/<uuid>.json` and marked enabled in `settings.json`. When one
/// matching per-account row already exists, that row is authoritative: its
/// settings and enabled state are preserved and only the legacy file is
/// removed. Returns the account ID when the legacy file was handled, or `None`
/// when no legacy file exists or migration must be retried.
pub fn migrate_legacy_account(dir: &Path) -> Option<AccountId> {
    let legacy = account_file(dir);
    let raw = std::fs::read_to_string(&legacy).ok()?;
    let stored: StoredAccount = serde_json::from_str(&raw).ok()?;
    let existing = match list_accounts(dir) {
        Ok(accounts) => accounts,
        Err(e) => {
            eprintln!("[persistence] cannot inspect accounts before legacy migration: {e}");
            return None;
        }
    };
    let matches: Vec<_> = existing
        .into_iter()
        .filter(|(_, candidate)| {
            candidate.username == stored.username && candidate.server == stored.server
        })
        .collect();
    if matches.len() > 1 {
        // Choosing a survivor would discard settings. Leave the legacy file
        // for a retry after the duplicate accounts have been consolidated.
        eprintln!(
            "[persistence] legacy migration found {} accounts with the same AOR; leaving account.json untouched",
            matches.len()
        );
        return None;
    }
    if matches.is_empty() {
        match credential_conflict(dir, None, &stored) {
            Ok(Some(conflict)) => {
                eprintln!("[persistence] legacy migration refused: {conflict}");
                return None;
            }
            Ok(None) => {}
            Err(e) => {
                eprintln!("[persistence] cannot check legacy credential conflict: {e}");
                return None;
            }
        }
    }
    let (id, is_new) = match matches.into_iter().next() {
        Some((id, _)) => (id, false),
        None => (AccountId::new_v4(), true),
    };
    if is_new {
        // Persist a genuinely new account without touching the credential
        // store — the password is already there from the legacy save.
        let json = serde_json::to_string_pretty(&stored).ok()?;
        let destination = account_file_at(dir, &id);
        if let Err(e) = std::fs::create_dir_all(dir.join(ACCOUNTS_DIR)) {
            eprintln!("[persistence] cannot create accounts dir for legacy migration: {e}");
            return None;
        }
        if let Err(e) = std::fs::write(&destination, json) {
            let _ = std::fs::remove_file(&destination);
            eprintln!("[persistence] cannot write migrated account {id}: {e}");
            return None;
        }
        // Mark the migrated account enabled (set-union). If that write fails,
        // roll back the new file so the retry still sees a genuinely new
        // migration rather than a disabled half-created row.
        if let Err(e) = set_enabled(dir, &id, true) {
            if let Err(cleanup) = std::fs::remove_file(&destination) {
                eprintln!("[persistence] cannot roll back migrated account {id}: {cleanup}");
            }
            eprintln!("[persistence] cannot enable migrated account {id}: {e}");
            return None;
        }
    } else {
        // A matching per-account row already owns the settings and enabled
        // state. This is a retry after a partial migration or explicit
        // consolidation; overwriting it or re-enabling it would discard newer
        // user choices. Only the legacy file remains to be removed.
        eprintln!(
            "[persistence] legacy migration reuses account {id}; keeping its settings and enabled state"
        );
    }
    if let Err(e) = std::fs::remove_file(&legacy) {
        if e.kind() != std::io::ErrorKind::NotFound {
            eprintln!("[persistence] cannot remove migrated legacy account: {e}");
            return None;
        }
    }
    Some(id)
}

/// File name of the global settings JSON.
const SETTINGS_FILE: &str = "settings.json";

/// App-level configuration persisted in `settings.json`.
///
/// `enabled_accounts` is the set of accounts that should be registered (any
/// number of them — each registers its own UA). `stun_server` is the global
/// STUN host.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct GlobalSettings {
    /// IDs of the enabled accounts. An empty vec means all are disabled.
    /// Defaulting lets the legacy probe below read the old singular key
    /// without discarding unrelated fields such as `stun_server`.
    #[serde(default)]
    pub enabled_accounts: Vec<AccountId>,
    /// STUN server host (e.g. `stun.example.net:19302`).
    pub stun_server: Option<String>,
}

fn settings_file(dir: &Path) -> PathBuf {
    dir.join(SETTINGS_FILE)
}

/// Load global settings from `settings.json`. Returns defaults when the file
/// is absent.
///
/// One-way upgrade: a file written by the single-account build carries
/// `enabled_account: <uuid>` instead of the vec. That account is handed over
/// to `enabled_accounts` (so the old installation's line comes back
/// enabled) and never written back — no dual-write, the old key is gone
/// after the next save.
pub fn load_settings(dir: &Path) -> GlobalSettings {
    let raw = std::fs::read_to_string(settings_file(dir));
    match raw {
        Ok(raw) => {
            // A new-shape file parses directly. When that parse fails for
            // garbage, defaults apply; when it *succeeds* but the enabled
            // list is empty, the legacy single-account key is probed (the
            // one-way upgrade: an old file's enabled account comes back on).
            let mut settings = serde_json::from_str::<GlobalSettings>(&raw).unwrap_or_else(|e| {
                eprintln!("[persistence] cannot parse settings.json, using defaults: {e}");
                GlobalSettings::default()
            });
            if settings.enabled_accounts.is_empty() {
                let legacy: Option<LegacyEnabled> = serde_json::from_str(&raw).unwrap_or(None);
                if let Some(id) = legacy.and_then(|l| l.enabled_account) {
                    settings.enabled_accounts = vec![id];
                }
            }
            settings
        }
        Err(_) => GlobalSettings::default(),
    }
}

/// Old single-account settings shape, for the one-way upgrade only.
#[derive(Deserialize)]
struct LegacyEnabled {
    #[serde(default)]
    enabled_account: Option<AccountId>,
}

/// Persist global settings to `settings.json`.
pub fn save_settings(dir: &Path, settings: &GlobalSettings) -> Result<(), String> {
    std::fs::create_dir_all(dir).map_err(|e| format!("cannot create config dir: {e}"))?;
    let json = serde_json::to_string_pretty(settings)
        .map_err(|e| format!("cannot serialize settings: {e}"))?;
    std::fs::write(settings_file(dir), json).map_err(|e| format!("cannot write settings: {e}"))
}

/// Enable or disable an account (subset semantics).
///
/// Enabling adds `id` to the set if absent; disabling removes it. No
/// mutual-exclusion is enforced — any number of accounts may be enabled at
/// once. Returns `true` if the account's enabled state actually changed, so
/// callers know whether to (de)register it from the engine.
pub fn set_enabled(dir: &Path, id: &AccountId, enable: bool) -> Result<bool, String> {
    let mut settings = load_settings(dir);
    let changed = if enable {
        if settings.enabled_accounts.contains(id) {
            false
        } else {
            settings.enabled_accounts.push(*id);
            true
        }
    } else {
        let len = settings.enabled_accounts.len();
        settings.enabled_accounts.retain(|x| x != id);
        settings.enabled_accounts.len() != len
    };
    if changed {
        save_settings(dir, &settings)?;
    }
    Ok(changed)
}

/// How one stored account appears in the merged account list: the one place
/// the AOR ownership election is decided (ticket #44).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AccountPresence {
    /// Not in the enabled set: no live line, and it never borrows one.
    Disabled,
    /// Enabled, but an earlier enabled row owns this AOR's single live UA;
    /// carries that owner's stored account id.
    DuplicateOf(AccountId),
    /// Enabled and owns its AOR. `handle`/`state` mirror the live line when
    /// the engine has one; an owner the engine has not started yet carries
    /// `None`/`Unregistered` rather than borrowing a sibling's handle.
    Tracked {
        handle: Option<UAId>,
        state: AccountState,
    },
}

/// One stored account plus its merged presence — the row shape both shells
/// render instead of re-deriving enabled/duplicate/live state themselves.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MergedAccount {
    pub id: AccountId,
    pub stored: StoredAccount,
    pub presence: AccountPresence,
}

impl MergedAccount {
    /// Whether the row is in the enabled set (a duplicate is enabled too —
    /// it is the later row for an AOR someone else already owns).
    pub fn enabled(&self) -> bool {
        !matches!(self.presence, AccountPresence::Disabled)
    }

    /// The row's AOR as `sip:user@server`, from its stored settings. A live
    /// line matched by [`merge_accounts`] has this same address, so shells
    /// need no second spelling for the tracked case.
    pub fn address(&self) -> String {
        format!("sip:{}@{}", self.stored.username, self.stored.server)
    }
}

/// Merge stored accounts, the enabled set and the live lines into rows.
///
/// Election rule, stated once here: enabled-set order is the ownership
/// order — the first enabled row for an AOR owns its one live UA, later
/// enabled rows for the same AOR are [`AccountPresence::DuplicateOf`] that
/// row, and a disabled row is [`AccountPresence::Disabled`] even when a
/// sibling with the same AOR is live. Row order follows `stored` (callers
/// pass [`list_accounts`]'s display order); election follows
/// `enabled_accounts`, never display order.
pub fn merge_accounts(
    stored: Vec<(AccountId, StoredAccount)>,
    enabled_accounts: &[AccountId],
    live: &[AccountStatus],
) -> Vec<MergedAccount> {
    let stored_by_id: HashMap<&AccountId, &StoredAccount> =
        stored.iter().map(|(id, account)| (id, account)).collect();
    let mut owners: HashMap<(String, String), AccountId> = HashMap::new();
    for id in enabled_accounts {
        if let Some(owner) = stored_by_id.get(id) {
            owners
                .entry((owner.username.clone(), owner.server.clone()))
                .or_insert(*id);
        }
    }
    stored
        .into_iter()
        .map(|(id, account)| {
            let presence = if !enabled_accounts.contains(&id) {
                AccountPresence::Disabled
            } else {
                let aor = (account.username.clone(), account.server.clone());
                match owners.get(&aor) {
                    Some(owner) if *owner != id => AccountPresence::DuplicateOf(*owner),
                    _ => {
                        let live = live.iter().find(|candidate| {
                            candidate.config.username == account.username
                                && candidate.config.server == account.server
                        });
                        AccountPresence::Tracked {
                            handle: live.map(|candidate| candidate.id),
                            state: live
                                .map(|candidate| candidate.state)
                                .unwrap_or(AccountState::Unregistered),
                        }
                    }
                }
            };
            MergedAccount {
                id,
                stored: account,
                presence,
            }
        })
        .collect()
}

/// [`merge_accounts`] over the accounts and settings persisted in `dir`.
pub fn merged_accounts(dir: &Path, live: &[AccountStatus]) -> Result<Vec<MergedAccount>, String> {
    let stored = list_accounts(dir)?;
    let enabled = load_settings(dir).enabled_accounts;
    Ok(merge_accounts(stored, &enabled, live))
}

/// Restore a missing password from the Keychain into the file store.
///
/// Called at spawn time: reads `account.json` for the username, checks the
/// `FilePasswordStore` for an existing entry, and if absent reads from `reader`
/// (the OS keychain via the `keyring` crate) and backfills the file.
///
/// A failed or empty Keychain read is logged and skipped — it never returns
/// an error, so spawn cannot fail because of a missing or denied keychain
/// item. The user simply re-enters the password once.
pub fn restore_password_from_keychain(dir: &Path, reader: &dyn PasswordStore) -> Option<String> {
    // 1. Parse account.json for the username. No file → nothing to do.
    let file = account_file(dir);
    let raw = std::fs::read_to_string(&file).ok()?;
    let stored: StoredAccount = match serde_json::from_str(&raw) {
        Ok(s) => s,
        Err(e) => {
            eprintln!("[persistence] cannot parse account.json for restore: {e}");
            return None;
        }
    };
    // 2. If the file store already has this username, we're done.
    let file_store = FilePasswordStore::new(dir);
    if file_store
        .load(&stored.username)
        .map(|o| o.is_some())
        .unwrap_or(false)
    {
        return None;
    }
    // 3. Read from the keychain (reader).
    let password = match reader.load(&stored.username) {
        Ok(Some(p)) => p,
        Ok(None) => return None, // no keychain entry; nothing to backfill
        Err(e) => {
            eprintln!("[persistence] keychain read failed, skipping restore: {e}");
            return None;
        }
    };
    // 4. Backfill the credentials file.
    if let Err(e) = file_store.save(&stored.username, &password) {
        eprintln!("[persistence] cannot backfill credentials file: {e}");
    }
    Some(stored.username)
}

/// Account settings for the setup form, without the password.
///
/// The UI must never receive the password over IPC, so this is the only
/// shape that crosses the boundary: everything the form needs to prefill
/// plus whether a password is stored (so the form can leave the password
/// field blank on edit without clobbering the stored one).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AccountDraft {
    pub server: String,
    pub username: String,
    pub display_name: Option<String>,
    pub transport: Transport,
    pub stun_server: Option<String>,
    /// Ordered audio codec preference, engine-spelled. Empty means the user
    /// has expressed none and the engine's own order applies.
    pub codecs: Vec<String>,
    /// Call-forwarding rules as stored.
    pub forwarding: crate::config::Forwarding,
    /// Whether a password exists in the credential store for `username`.
    pub has_password: bool,
}

impl From<&StoredAccount> for AccountDraft {
    fn from(s: &StoredAccount) -> Self {
        Self {
            server: s.server.clone(),
            username: s.username.clone(),
            display_name: s.display_name.clone(),
            transport: s.transport,
            stun_server: s.stun_server.clone(),
            codecs: s.codecs.clone(),
            forwarding: s.forwarding.clone(),
            has_password: false,
        }
    }
}

/// Load account settings for the setup form. `None` when nothing is
/// persisted; `Some(Err)` when the file or credential store is broken. The
/// password is never read out of the store — only its presence is reported.
pub fn load_draft(dir: &Path, store: &dyn PasswordStore) -> Option<Result<AccountDraft, String>> {
    let file = account_file(dir);
    let raw = std::fs::read_to_string(&file).ok()?;
    let stored: StoredAccount = match serde_json::from_str(&raw) {
        Ok(s) => s,
        Err(e) => return Some(Err(format!("cannot parse config: {e}"))),
    };
    let mut draft = AccountDraft::from(&stored);
    match store.load(&stored.username) {
        Ok(Some(_)) => draft.has_password = true,
        Ok(None) => {}
        Err(e) => return Some(Err(format!("cannot read password: {e}"))),
    }
    Some(Ok(draft))
}

/// Resolve the effective password for a save: a newly typed one wins;
/// otherwise the stored one is reused, but only when it exists for this
/// username. `previous_username`/`previous_has_password` describe what is
/// persisted right now; `username` is the already-trimmed form the caller
/// will write. One rule, shared by every shell (sip-account spec).
pub fn resolve_password(
    previous_username: Option<&str>,
    previous_has_password: bool,
    typed: Option<&str>,
    username: &str,
    store: &dyn PasswordStore,
) -> Result<String, String> {
    let typed = typed.map(str::trim).filter(|p| !p.is_empty());
    match typed {
        Some(p) => Ok(p.to_string()),
        None => {
            let stored_here = previous_username == Some(username) && previous_has_password;
            if !stored_here {
                return Err(
                    "a password is required (or leave the field blank only when editing the current account)".into(),
                );
            }
            store
                .load(username)
                .map_err(|e| format!("cannot read stored password: {e}"))?
                .ok_or_else(|| "password missing from credential store".to_string())
        }
    }
}

/// Transport spelling carried by forms and on the wire: `"udp"`, `"tcp"`,
/// `"tls"`.
pub fn transport_name(t: Transport) -> &'static str {
    match t {
        Transport::Udp => "udp",
        Transport::Tcp => "tcp",
        Transport::Tls => "tls",
    }
}

/// Parse the transport spelling a form carries.
pub fn transport_from(s: &str) -> Result<Transport, String> {
    match s {
        "udp" => Ok(Transport::Udp),
        "tcp" => Ok(Transport::Tcp),
        "tls" => Ok(Transport::Tls),
        other => Err(format!("unknown transport {other:?}, want udp/tcp/tls")),
    }
}

/// Trim an optional text field the way every form field is trimmed:
/// surrounding whitespace gone, blank means absent.
pub fn trim_opt(v: Option<String>) -> Option<String> {
    v.map(|s| s.trim().to_string()).filter(|s| !s.is_empty())
}

/// Account settings for the setup form, without the password — the IPC
/// shape of [`AccountDraft`] (camelCase, so it crosses to the webview and
/// to Swift unchanged).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AccountSettings {
    pub server: String,
    pub username: String,
    pub display_name: Option<String>,
    pub transport: String,
    pub stun_server: Option<String>,
    /// Ordered audio codec preference, engine-spelled. Empty means the
    /// engine's own order.
    pub codecs: Vec<String>,
    pub has_password: bool,
    /// Call-forwarding rules; see [`crate::config::Forwarding`].
    pub forwarding: crate::config::Forwarding,
}

impl From<&AccountDraft> for AccountSettings {
    fn from(d: &AccountDraft) -> Self {
        Self {
            server: d.server.clone(),
            username: d.username.clone(),
            display_name: d.display_name.clone(),
            transport: transport_name(d.transport).into(),
            stun_server: d.stun_server.clone(),
            codecs: d.codecs.clone(),
            forwarding: d.forwarding.clone(),
            has_password: d.has_password,
        }
    }
}

/// Account fields for a save, as the setup form submits them (password
/// included — in-memory only; it never reaches the file from here).
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AccountForm {
    pub server: String,
    pub username: String,
    pub display_name: Option<String>,
    /// `"udp"`, `"tcp"`, or `"tls"`.
    pub transport: String,
    pub stun_server: Option<String>,
    /// Ordered audio codec preference. `None` leaves the stored order
    /// unchanged, `Some([])` clears it back to the engine's own order — the
    /// same "absent means no opinion" shape as `password`, so a form that
    /// predates the codec card cannot silently reset the preference.
    #[serde(default)]
    pub codecs: Option<Vec<String>>,
    /// Call-forwarding rules. `None` leaves the stored rules unchanged —
    /// the same "absent means no opinion" rule as `codecs`, so a shell
    /// that predates forwarding cannot silently clear a user's rules.
    #[serde(default)]
    pub forwarding: Option<crate::config::Forwarding>,
    /// New password; empty/absent keeps the stored one (requires that one
    /// to exist).
    pub password: Option<String>,
}

/// Why [`save_account_on_owner`] failed. The shell maps this onto its own
/// error codes — only the shell knows what its window can say in the user's
/// language, so the core stops at the cause.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SaveError {
    /// The password rule refused: nothing usable to authenticate with.
    Password(String),
    /// The form named a transport this build does not speak.
    Transport(String),
    /// The engine refused the account.
    Refused(String),
    /// The account file or the credential store failed.
    Store(String),
}

impl std::fmt::Display for SaveError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            SaveError::Password(e)
            | SaveError::Transport(e)
            | SaveError::Refused(e)
            | SaveError::Store(e) => f.write_str(e),
        }
    }
}

impl std::error::Error for SaveError {}

/// Persist + register an account: the account-save glue every shell shares
/// (sip-account spec, "One password rule for every shell"). Run on the
/// engine's owner thread, so the credential read-modify-write is serialized
/// with every other account operation.
pub fn save_account_on_owner(
    phone: &mut crate::phone::Phone,
    dir: &Path,
    store: &dyn PasswordStore,
    form: AccountForm,
) -> Result<(), SaveError> {
    let previous = load_draft(dir, store)
        .transpose()
        .map_err(SaveError::Store)?;
    // Trim the username once; the shared rule compares, reads and writes the
    // trimmed form (sip-account spec: one password rule).
    let username = form.username.trim().to_string();
    let password = resolve_password(
        previous.as_ref().map(|d| d.username.as_str()),
        previous.as_ref().is_some_and(|d| d.has_password),
        form.password.as_deref(),
        &username,
        store,
    )
    .map_err(SaveError::Password)?;
    let config = AccountConfig {
        server: form.server.trim().to_string(),
        username,
        password,
        display_name: trim_opt(form.display_name),
        transport: transport_from(&form.transport).map_err(SaveError::Transport)?,
        stun_server: trim_opt(form.stun_server),
        codecs: match form.codecs {
            // Absent means "no opinion": keep what is stored rather than
            // clearing the user's order.
            None => previous
                .as_ref()
                .map(|d| d.codecs.clone())
                .unwrap_or_default(),
            Some(order) => order,
        },
        forwarding: match form.forwarding {
            None => previous
                .as_ref()
                .map(|d| d.forwarding.clone())
                .unwrap_or_default(),
            Some(rules) => rules,
        },
    };
    save_account(dir, &config, store).map_err(SaveError::Store)?;
    if let Some(old) = previous.as_ref() {
        // Renaming the username orphans the old credentials entry (it is
        // keyed by username); drop it now that the new one is stored.
        if old.username != config.username {
            let _ = store.delete(&old.username);
        }
        // An edit that changes the AOR must not leave the old line
        // registered: `register_account` replaces only a handle whose AOR
        // matches, so without this the old AOR's UA would stay up next to
        // the new one.
        if old.username != config.username || old.server != config.server {
            if let Some(ua) = phone.find_ua(&old.username, &old.server) {
                let _ = phone.unregister(ua);
            }
        }
    }
    // The engine refusing the account is the one failure here that is about
    // the account itself rather than about a file. The registration handle
    // is not returned to the shell: the enabled-account list in
    // `settings.json` is what tells the host which lines to register, and
    // the shell looks handles up via `Phone::find_ua` (multi-account port).
    phone
        .register_account(config)
        .map(|_| ())
        .map_err(|e| SaveError::Refused(e.to_string()))
}

#[cfg(test)]
mod tests;
