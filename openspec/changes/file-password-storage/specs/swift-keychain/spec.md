## Purpose

Lets the native macOS app opt into the macOS Keychain as a password backup, managed entirely in Swift via the native Security framework, independent of the Rust `keyring` crate.

## ADDED Requirements

### Requirement: Opt-in Keychain backup from Swift

The native macOS app SHALL offer a "Password storage" preference (default: local file). When Keychain mode is enabled, saving an account SHALL write the password to both the `credentials` file (via Rust) and the Keychain; a Keychain write failure SHALL be surfaced to the user, not silently dropped. The service name SHALL be `"softphone"` with the SIP username as the account key, matching the items the Rust `keyring` crate reads.

#### Scenario: Keychain save failure is visible

- **WHEN** the user saves with Keychain enabled and `SecItemAdd`/`SecItemUpdate` fails
- **THEN** the UI shows an error naming the failure, and the file store still holds the password so registration is unaffected

### Requirement: Keychain delete is symmetric with save

The app SHALL delete the Keychain item when the user disables Keychain mode or deletes the account, so no stale entry can resurrect a removed or replaced password.

#### Scenario: Disabling Keychain clears the backup

- **WHEN** the user switches "Password storage" back to "Local file" and saves
- **THEN** the Keychain item for the username is deleted and the password exists only in the `credentials` file

#### Scenario: Account delete clears both stores

- **WHEN** the user deletes the account
- **THEN** both the `credentials` file entry and the Keychain item are removed
