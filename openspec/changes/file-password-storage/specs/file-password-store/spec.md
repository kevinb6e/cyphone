## Purpose

Stores SIP account passwords in a plain file in the app config dir instead of the OS credential store, so unsigned development builds never trigger Keychain prompts and iOS can reuse the same backend.

## ADDED Requirements

### Requirement: File-backed password store is the default backend

The system SHALL store account passwords in a `credentials` file inside the app config dir as a JSON object keyed by username, created with owner-only permissions (`0o600`) at file-creation time, and SHALL use this store as the default backend in every Rust construction site (`softphone-ffi` `PhoneHandle::spawn()`, Tauri `PhoneHost::spawn()` and account commands). The password SHALL never be written to `account.json` or cross the FFI/UI boundary. Deletion of an account SHALL remove the password entry; an empty map SHALL leave the file absent or empty rather than a JSON `null`.

#### Scenario: Password round-trips through the file

- **WHEN** an account is saved and the app relaunches
- **THEN** the password is restored from the `credentials` file, `account.json` contains no password material, and the file has owner-only permissions

#### Scenario: Delete removes the secret

- **WHEN** the account is deleted
- **THEN** the `credentials` entry for the username is removed and no copy of the password remains in the config dir

### Requirement: Keychain backfill on spawn

The system SHALL, when `account.json` names a username that has no entry in the `credentials` file, attempt to read the password from the Keychain (service `"softphone"`) and backfill the file. A failed or empty Keychain read SHALL be logged and skipped — it SHALL never fail spawn, and the failure path SHALL leave the user with a password-less account that can be re-entered.

#### Scenario: Legacy upgrade migrates once

- **WHEN** an existing install has its password in the Keychain (written by the previous `keyring`-based store) and the app is updated
- **THEN** the first launch backfills the `credentials` file from the Keychain and auto-registers without the user re-entering the password

#### Scenario: Broken Keychain read never breaks launch

- **WHEN** the Keychain read fails (missing item, ACL prompt denied, OS error)
- **THEN** spawn proceeds, the event is logged, and the account registers without a password until the user re-enters it
