## Context

See proposal.md (Why). Current state: `softphone-core`'s `PasswordStore` trait abstracts credential storage with two implementations — `KeychainStore` (production, via the `keyring` crate) and `MemoryStore` (tests). `PhoneHandle::spawn()` in `softphone-ffi` hardcodes `KeychainStore::default()`. The `StoredAccount` struct deliberately has no password field; passwords go to the credential store keyed by username. Account settings live in `~/Library/Application Support/softphone/account.json`. On startup, `spawn()` loads both and auto-registers.

The `keyring` crate wraps macOS Security framework but triggers Keychain access prompts on unsigned builds. Decision 8 of `native-apple-clients/design.md` already flagged the `keyring` iOS gap and noted a `security-framework` fallback — this change goes further: file storage by default, Keychain opt-in from Swift.

## Goals / Non-Goals

**Goals:**
- Zero Keychain prompts on unsigned dev builds (file-based storage default).
- Opt-in Keychain from Swift using native Security framework.
- Seamless upgrade for existing users (auto-migrate from Keychain to file).
- Preserve the hard guarantee: passwords never appear in `account.json`.

**Non-Goals:**
- Removing the `keyring` crate entirely (still used by `KeychainStore` for non-Apple platforms).
- Encrypted file storage (the `credentials` file is plaintext JSON with `0o600` permissions — same security posture as any app-local file; encryption is a future enhancement).
- Multi-account support (the map format future-proofs for it, but the UI stays single-account).
- Changing the FFI API surface (storage backend is internal).

## Decisions

### 1. FilePasswordStore stores passwords in a separate `credentials` file

The password goes to `<configDir>/credentials` as a JSON object `{"<username>": "<password>"}`. Not in `account.json` — that struct (`StoredAccount`) has no password field by construction, and that guarantee must hold regardless of storage backend. The map format (vs bare string) keeps the `PasswordStore` trait contract (keyed by username) and future-proofs for multi-account without schema migration.

File permissions: the file is CREATED with `0o600` via `std::fs::OpenOptions` `.create(true).mode(0o600)` on Unix, not chmod'd after write — a post-write chmod leaves a window where the file has umask permissions while the secret is already on disk.

### 2. Rust defaults to FilePasswordStore; KeychainStore stays available

`PhoneHandle::spawn()` (ffi) and the Tauri shell (`host.rs` `PhoneHost::spawn()`, `commands.rs` `get_account_settings`/`save_account`/`delete_account_cmd`) change from `KeychainStore::default()` to `FilePasswordStore::new(&dir)`. The `KeychainStore` struct, `PasswordStore` trait, and all existing tests remain untouched — still used by tests and as the Keychain reader below.

Alternative (make the store configurable via FFI at runtime) was rejected: it adds `Cmd` variants, mutable store in the owner thread, and mode persistence in Rust — all for a feature that's simpler to implement entirely in Swift. The Rust side stays dumb: read password from file, restore from Keychain if the file lacks it, done.

### 3. Keychain managed from Swift, not Rust

Swift uses the native Security framework (`SecItemAdd`, `SecItemCopyMatching`, `SecItemUpdate`, `SecItemDelete`) via a `KeychainHelper` utility. The Keychain is a **secondary store** managed by Swift; the `credentials` file is always the primary store for Rust. Delete is symmetric with save — a stale Keychain entry must never resurrect a removed password:

- **On save with Keychain enabled** (PreferencesView): Swift sends the account form to Rust (which saves to file), then saves the password to Keychain via `KeychainHelper`. A Keychain save failure is surfaced to the user (alert with the OS status), not silently dropped.
- **On disabling Keychain** (mode switch or subsequent save): Swift calls `KeychainHelper.delete` so no stale entry survives the preference change.
- **On account delete**: Swift calls `KeychainHelper.delete` after the Rust delete clears the file. (Tauri's delete command does the same via `keyring`.)
- **On launch** (SoftphoneMacApp.init): no Keychain code runs in Swift — the core's restore step (Decision 5) covers a missing file entry. Rust starts and auto-registers from the file.

This keeps Rust simple (file + one restore read) and gives Swift full control over Keychain writing, signing, access groups, and error handling. `SoftphoneMacApp.init()` needs no migration logic; `PreferencesView` and `KeychainHelper` are its only touch points.

### 4. "Use Keychain" toggle stored in UserDefaults, not Rust

The "Use Keychain" toggle is a Swift-side `UserDefaults.standard.bool(forKey: "useKeychain")` preference. It never crosses the FFI boundary. Rationale: it controls Swift behavior only (whether to also save to and delete from Keychain). Rust doesn't need to know.

### 5. Restore: core backfills the credentials file from the Keychain

Rust runs one restore step inside `spawn()` (both shells) at startup, gated by itself — no `UserDefaults` flag, no separate migration code in any client. Per-command store construction (Tauri `commands.rs`) builds only the `FilePasswordStore` — never restores — so a failed or absent Keychain item is retried at most once per launch, not once per command:

1. Parse `account.json` to get the username. No file or no username → nothing to do.
2. If the `credentials` file already has an entry for that username → done.
3. Otherwise read the Keychain via the `keyring` crate (`service "softphone"`, the username as account — the same items the old `KeychainStore` wrote and Swift's `KeychainHelper` writes).
4. If found, write it to the `credentials` file (created `0o600`).

This covers both the legacy upgrade (old `keyring`-written item, file absent) and the Keychain-backup restore (task 5.5's delete-the-file scenario) for both desktop clients, because they share one config dir and one code path. Runs once effectively — after the first success the entry exists, so step 2 short-circuits.

Caveat: the old `keyring` items are ACL-bound to the binary that wrote them, so on an unsigned rebuild `SecItemCopyMatching` may return `errSecItemNotFound` or trigger a one-time Keychain prompt [INFERENCE — verify manually]. If the read fails or returns nothing, spawn proceeds with a password-less account and the user re-enters the password once; the failure is logged, never a crash.
