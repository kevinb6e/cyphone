## ADDED Requirements

### Requirement: Password storage control relocation

The "Password storage" picker (Local file / macOS Keychain backup) and the
Keychain error text SHALL live in the Accounts pane of the new Preferences
window, next to the account Password field, instead of the old two-tab
form. Behavior is unchanged: the file store remains primary, the Keychain
toggle remains an opt-in backup, and disabling the toggle deletes the
Keychain backup for the last-saved username immediately.

#### Scenario: Toggle off removes backup

- **WHEN** the user switches Password storage from "macOS Keychain" to
  "Local file" for a saved account
- **THEN** the Keychain backup entry for that account's username is
  deleted and cannot resurrect the password on next launch.

#### Scenario: Account removal cleans backup

- **WHEN** the user removes an account from the Accounts pane
- **THEN** both the file-store password and any Keychain backup for the
  account's last-saved username are deleted.
