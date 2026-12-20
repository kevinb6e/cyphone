# sip-account Specification

## Purpose
Configuring, storing and registering a SIP account — from the Settings form,
through the credential store, to the registration state the shell displays.

## Requirements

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

### Requirement: SIP account configuration

The system SHALL let the user configure one SIP account with: SIP server address, username, password, display name (optional), transport protocol (UDP, TCP, or TLS), and a STUN server (optional). The system MUST persist the configuration across restarts and MUST NOT store the password in plaintext.

#### Scenario: Successful account setup

- **WHEN** the user enters server, username, password and saves
- **THEN** the system persists the account, stores the password in the OS credential store (macOS Keychain / Windows Credential Manager / Secret Service), and begins registration

#### Scenario: Edit existing account

- **WHEN** the user edits account settings and saves
- **THEN** the system unregisters with the old settings, persists the new settings, and registers again

### Requirement: Registration lifecycle

The system SHALL register the account with the configured SIP server on app start (when an account exists) and SHALL unregister on quit. The system MUST display one of these registration states at all times: `unregistered`, `registering`, `registered`, `failed`.

#### Scenario: Successful registration

- **WHEN** the account is configured and the SIP server accepts the credentials
- **THEN** the state becomes `registered` and the user can place and receive calls

#### Scenario: Authentication failure

- **WHEN** the SIP server rejects the credentials (401/403 after auth attempt)
- **THEN** the state becomes `failed` with an "authentication failed" reason and the system does not retry with the same credentials

#### Scenario: Network failure with retry

- **WHEN** the SIP server is unreachable (DNS failure, timeout, no route)
- **THEN** the state becomes `failed` with a "server unreachable" reason and the system retries with exponential backoff, capped at 5 minutes between attempts

### Requirement: One merged account list in the core

Stored accounts, the enabled set and live registration SHALL be merged into
rows once, in the core, and both shells SHALL consume those rows. Each row
carries the stored settings plus one presence: `disabled`, `duplicate-of`
(another enabled row owns this AOR), or `tracked` with the live handle and
registration state when the engine has one. The election of which enabled
row owns an AOR SHALL exist in exactly one place: enabled-set order, first
row wins. A disabled row and a later duplicate SHALL NOT borrow the owner's
live handle or state.

#### Scenario: Two enabled rows share an AOR

- **WHEN** two enabled stored accounts carry the same username and server
- **THEN** the first in enabled-set order is `tracked` with the live handle
  and state, and the later row is `duplicate-of` that row

#### Scenario: A disabled row beside a live sibling

- **WHEN** a disabled stored account shares an AOR with a live enabled one
- **THEN** the disabled row reports `disabled` with no handle, never the
  sibling's live state

#### Scenario: An enabled owner the engine has not started

- **WHEN** the owning row is enabled but no live line exists for its AOR
- **THEN** the row is `tracked` with no handle and `unregistered` state

### Requirement: NAT traversal

The system SHALL use the configured STUN server (or ICE if no STUN server is configured) so that calls work behind consumer NAT.

#### Scenario: Registration behind NAT

- **WHEN** the user is behind NAT and a STUN server is configured
- **THEN** registration and call media use the discovered external address and calls have two-way audio
