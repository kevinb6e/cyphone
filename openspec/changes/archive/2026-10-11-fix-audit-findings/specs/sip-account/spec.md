# Spec Delta

## ADDED Requirements

### Requirement: One password rule for every shell

Resolving the effective password for an account — a newly typed password wins,
otherwise the stored one is reused, and an error when neither exists — SHALL be
implemented once and used by every shell. The account's username SHALL be
compared and used in the same form it is stored in, so that leading or trailing
whitespace cannot make a stored password appear absent.

#### Scenario: Saving with the stored password and an untrimmed username

- **WHEN** the user edits an existing account, leaves the password field blank, and the username field differs from the stored username only by surrounding whitespace
- **THEN** the stored password is reused and the account is saved

#### Scenario: No password anywhere

- **WHEN** the user saves a new account with an empty password field and no password is stored
- **THEN** the save is refused with a message saying a password is required

#### Scenario: The same edit in either shell

- **WHEN** the same account edit is performed in the desktop shell and through the FFI
- **THEN** both accept or refuse it for the same reason

### Requirement: A configuration the shell accepts is one the engine accepts

Account configuration SHALL be validated by one rule, used both before the
configuration is persisted and where it is composed into the engine's account
line. The two SHALL NOT be able to disagree about which values are acceptable.
A display name SHALL NOT be able to introduce a line break or an unescaped
quote into the engine's account line.

#### Scenario: A rejected configuration is never reported as saved

- **WHEN** the user saves a configuration containing a character the engine cannot carry
- **THEN** the save is refused before it is persisted, and no account is written

#### Scenario: A multi-line display name

- **WHEN** a display name containing a line break is entered
- **THEN** it is refused rather than passed into the engine's account line

#### Scenario: The single account remains editable

- **WHEN** the user edits and re-saves an account that is already registered
- **THEN** the new configuration is validated by the same rule and registration restarts
