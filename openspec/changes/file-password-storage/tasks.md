# Tasks — File-Based Password Storage + Swift Keychain Opt-In

## 1. Rust: FilePasswordStore + restore

- [ ] 1.1 Add `FilePasswordStore` to `crates/softphone-core/src/persistence.rs`: implements `PasswordStore`, stores passwords in `<dir>/credentials` as JSON `{"username": "password"}`; the file is CREATED with `0o600` via `OpenOptions` (no post-write chmod — no umask window); unit tests: round-trip save/load/delete, password never in `account.json`, empty-map cleanup, permissions assertion
- [ ] 1.2 Add a core restore step (e.g. `restore_password_from_keychain(dir, reader)`): when `account.json` names a username the `credentials` file lacks, read it via the `keyring` crate (service `"softphone"`) and backfill the file; read failure = log and continue (never fails spawn); unit tests with a stubbed reader
- [ ] 1.3 Change `PhoneHandle::spawn()` in `crates/softphone-ffi/src/lib.rs` to use `FilePasswordStore::new(&dir)` and run the restore step; verify existing FFI tests still pass with `cargo test -p softphone-ffi`
- [ ] 1.4 Add spec deltas under `openspec/changes/file-password-storage/specs/`: `file-password-store/spec.md`, `swift-keychain/spec.md`, `core-ffi/spec.md` (modify persistence + persistence-parity requirements: file store default, restore fallback, Keychain delete symmetry), matching the delta format used by `native-apple-clients/`
- [ ] 1.5 Run `cargo test --workspace` to confirm no regressions; verify all tests green

## 2. Swift: KeychainHelper

- [ ] 2.1 Add `apple/Sources/SoftphoneMac/KeychainHelper.swift`: static methods `save(service:account:password:)`, `load(service:account:) -> String?`, `delete(service:account:)` using Security framework (`SecItemAdd`/`SecItemCopyMatching`/`SecItemUpdate`/`SecItemDelete`); service constant = `"softphone"` matching the existing `keyring` entries
- [ ] 2.2 Wire `KeychainHelper.delete` call sites: on "Use Keychain" disable and on account delete in `PreferencesView.swift` — a stale entry must never resurrect a deleted or changed password
- [ ] 2.3 Verify `swift build` (from `apple/`) compiles clean with the new file

## 3. Tauri shell parity

- [ ] 3.1 Swap `KeychainStore::default()` → `FilePasswordStore::new(default_config_dir())` in `app/src-tauri/src/host.rs` (`PhoneHost::spawn`) and `commands.rs` (`get_account_settings`, `save_account`, `delete_account_cmd`); restore step runs ONLY in `PhoneHost::spawn` — command handlers never trigger a Keychain read
- [ ] 3.2 Make `delete_account_cmd` also delete the Keychain entry via `keyring` (service `"softphone"`, username from `account.json`); update the `app/index.html` hint copy ("stored in your OS keychain" → file storage default)
- [ ] 3.3 Verify: `cargo build` in `app/src-tauri`; manual save → relaunch → registers without prompt

## 4. Swift: Preferences UI

- [ ] 4.1 Add "Password storage" `Picker` to `PreferencesView.swift` Accounts tab: "Local file" (default) / "macOS Keychain" options, bound to `UserDefaults "useKeychain"`; caption below explaining trade-off per mode
- [ ] 4.2 On save: if Keychain enabled, also call `KeychainHelper.save` with the password before clearing it; surface a Keychain save failure to the user instead of swallowing it
- [ ] 4.3 On mode switch: switching to Keychain takes effect on next save (file stays primary; Keychain is populated then — no Swift-side read of the `credentials` file); switching to file-only calls `KeychainHelper.delete` immediately

## 5. Verification

- [ ] 5.1 `cargo test --workspace` all green; `cargo clippy --workspace --all-targets` and `cargo fmt --check` clean
- [ ] 5.2 `cd apple && swift build` compiles clean
- [ ] 5.3 Manual: fresh install → save account → quit → relaunch → auto-registers without Keychain prompt
- [ ] 5.4 Manual: existing install with password in Keychain (old build) → update → relaunch → core restore backfills the file and registers; note whether the ACL change on the rebuilt binary causes a one-time prompt or `errSecItemNotFound` [INFERENCE — verify]
- [ ] 5.5 Manual: enable Keychain in Preferences → save → delete `credentials` file → relaunch → core restore reads the Swift-written Keychain item (service `"softphone"`) and registers
- [ ] 5.6 Manual: disable Keychain → save → verify password only in `credentials` file and the Keychain entry is gone, no prompt
- [ ] 5.7 Manual: delete account → verify `credentials` file entry AND Keychain item are gone
