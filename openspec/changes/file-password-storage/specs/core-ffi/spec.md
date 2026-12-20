## Purpose

Modifies the core-ffi persistence and persistence-parity requirements: the default password backend becomes the file store, and the Keychain becomes a restore fallback plus an opt-in Swift-managed backup.

## MODIFIED Requirements

### Requirement: Account management via FFI

The boundary SHALL expose the full account lifecycle: query current settings, save settings (server, username, password, display name, transport, STUN), delete the account, register, and unregister. Passwords SHALL be stored in the file-backed credential store (see `file-password-store` capability), SHALL never appear in snapshots or events, and SHALL be restored from the Keychain (service `"softphone"`) only when the credentials file lacks the persisted username. Registration state (unregistered, registering, registered, failed with reason) SHALL be observable through snapshots, and automatic retry after a network failure SHALL be surfaced as state, not hidden.

#### Scenario: Save account and register

- **WHEN** the client saves valid account settings with a password
- **THEN** the password lands in the file-backed credential store with owner-only permissions, registration starts, and the snapshot stream reports registering then registered

#### Scenario: Auth failure surfaces reason

- **WHEN** the server rejects registration with an authentication error
- **THEN** the snapshot reports failed with the authentication reason and no automatic retry is armed

### Requirement: Persistence parity across clients

The boundary SHALL reuse the core's persistence so account settings, history, and contacts behave identically regardless of client. On desktop-class platforms the native app and the Tauri app SHALL share the core's existing config location, the same file-backed password store, and the same Keychain-backfill fallback; on iOS the equivalent app-container location SHALL be used. A user switching between the Tauri app and the native macOS app SHALL see the same account, recents, and contacts.

#### Scenario: Shared data between desktop clients

- **WHEN** a user adds a contact in the native macOS app and later opens the Tauri app
- **THEN** the contact and the full call history are present

#### Scenario: Password saved by one desktop client works in the other

- **WHEN** an account (with Keychain mode on) is saved in the native macOS app and the user then launches the Tauri app
- **THEN** the Tauri app's spawn backfills its `credentials` file from the shared Keychain item and auto-registers without re-prompting
