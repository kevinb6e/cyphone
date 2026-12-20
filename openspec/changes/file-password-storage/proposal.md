## Why

The Rust `keyring` crate accesses the macOS Keychain for SIP password storage. On unsigned development builds this triggers a system Keychain access prompt on every launch, forcing the user to re-authorize or re-enter the password each time. Signed production builds work silently, but the dev experience is broken — and iOS Keychain support in the `keyring` crate is unproven (design.md Decision 8 already flags this as a risk, with a `security-framework` fallback noted).

Moving to file-based storage by default eliminates the prompt entirely. Keychain becomes an opt-in feature managed from Swift using the native Security framework, giving better platform integration and avoiding the `keyring` crate's cross-platform abstractions on Apple targets.

## What Changes

- **Rust core**: add a `FilePasswordStore` implementing the existing `PasswordStore` trait. Passwords are stored in a separate `credentials` file (never in `account.json` — the hard guarantee that account settings and secrets live in different stores is preserved), created with owner-only `0o600` permissions. `FilePasswordStore` becomes the default at every Rust construction site: `PhoneHandle::spawn()` in `softphone-ffi` and the Tauri shell (`PhoneHost::spawn()` + account commands), replacing `KeychainStore`.
- **Swift layer**: add a `KeychainHelper` using the native Security framework (`SecItemAdd`/`SecItemCopyMatching`/`SecItemUpdate`/`SecItemDelete`). When the user enables "Use Keychain" in Preferences, the password is saved to both the local file (for Rust) and the Keychain (as a backup). Disabling Keychain or deleting the account deletes the Keychain entry, so no stale item can resurrect a removed password. Keychain save failures are surfaced to the user, not swallowed.
- **Restore/migration in core**: at spawn, if `account.json` exists but the `credentials` file has no entry for its username, Rust reads the password from the Keychain (`keyring` crate, service `"softphone"` — the same items the old `KeychainStore` and the new Swift `KeychainHelper` write) and writes it to the file. One self-gating code path covers the legacy upgrade and Keychain-backup restore for both desktop clients — no per-app migration code, no `UserDefaults` flag.
- **UI**: a "Password storage" picker in the Accounts Preferences pane with "Local file" (default) and "macOS Keychain" options, plus a caption explaining the trade-off.
- **Tauri shell**: `app/src-tauri` swaps its `KeychainStore::default()` call sites to `FilePasswordStore`, its delete command also clears the Keychain entry, and the "stored in your OS keychain" hint copy is updated.

## Capabilities

### New Capabilities
- `file-password-store`: file-based credential storage as the default password backend, eliminating OS credential-store prompts on unsigned builds.
- `swift-keychain`: opt-in Keychain management from Swift via the native Security framework, independent of the Rust `keyring` crate.

### Modified Capabilities
- `core-ffi` persistence: `PhoneHandle::spawn()` and the Tauri `PhoneHost`/commands use `FilePasswordStore` instead of `KeychainStore`; core restores the password from the Keychain when the file lacks it. The `PasswordStore` trait and `KeychainStore` remain available for tests and the restore fallback.

## Impact

- `softphone-core/src/persistence.rs`: additive — new `FilePasswordStore` struct, no changes to existing types or tests.
- `softphone-ffi/src/lib.rs`: `spawn()` selects `FilePasswordStore` and runs the restore step.
- `app/src-tauri/src/{host.rs,commands.rs}`: store construction swapped to `FilePasswordStore`; `delete_account_cmd` also deletes the Keychain entry; `app/index.html` hint copy updated.
- `apple/Sources/SoftphoneMac/`: new `KeychainHelper.swift`, modified `PreferencesView.swift`. `SoftphoneMacApp.swift` needs no changes — the core restore step replaces the launch-time migration.
- No new Rust dependencies. The `keyring` crate stays in `Cargo.toml` as the restore/migration fallback reader (invoked only when the `credentials` file lacks the entry) and for Tauri's Keychain delete; it also backs `KeychainStore` in tests. The default save/load path is file-only on every platform.
- No FFI API changes. The backend is not invisible to shells, though: each client constructs its own store, so this change touches every construction site (ffi `spawn()`, Tauri `host.rs`, Tauri `commands.rs`) rather than one shared factory.
