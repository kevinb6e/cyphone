# multi-account deltas

## ADDED Requirements

### Requirement: Any subset of accounts may be enabled

The user SHALL be able to enable or disable each stored account
independently, with no mutual exclusion; every enabled account is
registered on spawn and unregistered when disabled, without disturbing
other lines.

#### Scenario: Enable a second account

- **WHEN** the user enables account B while account A is enabled
- **THEN** B registers and A stays enabled and registered

#### Scenario: Disable one of several

- **WHEN** accounts A and B are enabled and the user disables B
- **THEN** B is removed from the enabled set and unregistered; A remains
  enabled and registered

#### Scenario: Disable a line with a live call

- **WHEN** accounts A and B are enabled and A has a live call, and the user
  disables A
- **THEN** A's call is reported closed and logged to history, A's record is
  gone, and B stays registered with its calls untouched

#### Scenario: Re-save an enabled account

- **WHEN** the user saves the same settings for an enabled account, or edits
  its settings
- **THEN** the account keeps or replaces its single engine handle; a second
  UA with the same AOR is never added

### Requirement: Every stored account is visible and addressable

The shell SHALL list every stored account, including disabled accounts, by its
stable persisted UUID. Each row SHALL show the account identity and current
registration state; save, enable, disable and delete SHALL address that UUID,
not a list position or legacy single-account file. The user SHALL be able to
choose the outgoing line explicitly, and that choice SHALL survive a restart.

#### Scenario: Registered account without a legacy settings file

- **WHEN** an account exists under `accounts/<uuid>.json` but no legacy
  `account.json` exists
- **THEN** Settings still shows its name, address and registration state, and
  the user can edit, disable or delete that exact row

#### Scenario: Disabled account remains visible

- **WHEN** the user disables the selected account
- **THEN** its row remains visible as `unregistered`, its explicit selection is
  preserved, and it cannot place an outgoing call

#### Scenario: Choose the outgoing line from the top-bar account menu

- **WHEN** more than one account is stored and the user picks another stored
  line in the top-bar account menu (the circle at the top right)
- **THEN** the same stable UUID selection used by Settings changes, and the
  next call uses that line's current engine handle; an offline choice remains
  selected but cannot dial
- **WHEN** only one account is stored
- **THEN** no account menu or dialer picker is shown anywhere: the line in
  use is the only line there is

#### Scenario: Add account reveals its form

- **WHEN** the user activates Add account
- **THEN** the form scrolls into view and its server field receives focus,
  without replacing the persisted outgoing choice before a save
- **AND** the header, dialer and next call keep speaking for the previously
  selected line while the draft is open: a draft edits the form only and
  SHALL NOT blank a registered line's live state

#### Scenario: The editor carries enable and delete

- **WHEN** the user opens a stored account's editor in Settings
- **THEN** the account list rows carry no enable or delete controls of their
  own — a row only selects its line — and the editor shows the enable switch
  and the delete action for the open account
- **AND** rarely used fields (display name, transport, NAT/STUN) sit under an
  "Avancé" disclosure, collapsed by default but filled and submitted either
  way

#### Scenario: Registration changes during editing

- **WHEN** a registration retry or engine-handle change arrives while the user
  edits the selected account
- **THEN** the form keeps the user's input; only a different selected account
  or different stored settings refill it

#### Scenario: Registration retry replaces the engine handle

- **WHEN** the engine removes a line's old handle and registers a fresh one
  under the same AOR
- **THEN** a non-duplicate row follows the fresh handle and recovers its live
  state, while a row marked `failed/duplicate` still cannot borrow that handle

### Requirement: Legacy account migration is idempotent

Legacy `account.json` migration SHALL reuse the UUID of exactly one stored
account with the same AOR instead of minting a fresh UUID on every save. An
existing per-account row is authoritative on a retry: its newer settings,
position and enabled state SHALL NOT be overwritten or changed. Only a genuinely
new migration mints and enables a row. Ambiguous duplicates SHALL NOT be
resolved by choosing a survivor implicitly. A failed new write or enable SHALL
roll back its partial row and leave the legacy file for a later retry.

#### Scenario: One matching stored AOR

- **WHEN** legacy migration finds exactly one stored account with the same
  username and server
- **THEN** that account keeps its UUID, settings, position and enabled state,
  and only the legacy file is removed

#### Scenario: No matching stored AOR

- **WHEN** legacy migration finds no stored account with the same username and
  server
- **THEN** one account is written and enabled, and the legacy file is removed
  only after both writes succeed

#### Scenario: Legacy username belongs to another server

- **WHEN** a new legacy migration would reuse a username already stored for a
  different server
- **THEN** migration is refused, no account or enabled-state write occurs, and
  the legacy file remains for explicit resolution

#### Scenario: Duplicate matching stored AORs

- **WHEN** legacy migration finds more than one stored account with the same
  AOR
- **THEN** no survivor is chosen, no duplicate is written, the failure is
  logged, and `account.json` remains for an explicit consolidation and retry

### Requirement: Duplicate AORs have one owner and no accidental teardown

The engine has one live UA per AOR and the credential store keys passwords by
username. Enabled-set order SHALL assign one owning row per AOR at startup.
Later enabled duplicates SHALL be skipped with a visible `duplicate` failure
and SHALL NOT borrow the owner's handle or re-key its config. An operation
that would hand the owner's UA to a later enabled duplicate SHALL be refused
before files, credentials, enabled state or registrations change. Later
duplicates can safely be disabled, deleted or changed to a unique AOR. No
duplicate operation SHALL delete a password still used by another stored row.
Disabling the last enabled row SHALL unregister its UA even when its password
is missing. Disable SHALL resolve the stored AOR and sibling rows before
persisting enabled state. An unreadable row SHALL return an error without a
partial disable, and a retry SHALL unregister a live UA even when an earlier
attempt already changed the enabled setting.

#### Scenario: Two enabled duplicates at startup

- **WHEN** two enabled rows have the same AOR and different stored configs
- **THEN** only the first enabled row reaches the engine, a conflict notice is
  emitted, and the later row shows `failed/duplicate` with no UA

#### Scenario: Disable or delete the later duplicate

- **WHEN** the user disables or deletes the later enabled duplicate
- **THEN** the owner keeps its own live UA and the later row leaves the enabled
  set without changing the owner's config

#### Scenario: Hand off the owner to a later duplicate

- **WHEN** the user disables, deletes or moves the owning row while a later
  enabled duplicate still exists
- **THEN** the operation is refused with a localized conflict and the owner's
  file, password, enabled state and live UA remain unchanged

#### Scenario: Delete or rename one duplicate

- **WHEN** the user deletes one duplicate or changes a later duplicate to a
  unique AOR
- **THEN** every remaining row with the old username keeps its stored password

#### Scenario: Disable with a missing password

- **WHEN** the user disables an enabled account whose credential is missing
- **THEN** its live UA is still unregistered using the stored AOR

#### Scenario: Disable with unreadable stored state

- **WHEN** the account or a sibling row cannot be read before a disable
- **THEN** the operation returns an error and leaves enabled state and live UAs unchanged
- **AND** repairing the row and retrying unregisters the intended live UA

### Requirement: Account saves are credential-safe and retryable

A save SHALL NOT overwrite another server's password merely because two
accounts share a username. A save or enable that would give two stored rows
the same AOR SHALL be refused before files, credentials or live registrations
change; existing duplicates remain visible, later duplicates can be disabled,
deleted or changed to a unique AOR, and owner handoff is refused until those
later rows are consolidated. A failed first registration SHALL NOT leave a
half-saved row that a retry mistakes for a deliberately disabled account.
Abandoning the Add-account form SHALL NOT erase the persisted outgoing-line
choice.

#### Scenario: Same username on two servers

- **WHEN** the user saves an account whose username is already stored for a
  different server
- **THEN** the save is refused before any file, credential or registration is
  changed, and the error explains the credential conflict

#### Scenario: Duplicate AOR save or enable

- **WHEN** the user saves or enables a row whose SIP address already belongs
  to another stored row
- **THEN** the operation is refused with a localized conflict, the first row's
  live UA and password are unchanged, and changing the duplicate to a unique
  AOR remains available as the consolidation path

#### Scenario: Retry after a failed first registration

- **WHEN** the engine refuses the first add and the user retries the same form
- **THEN** the failed attempt leaves no account file or new credential, and the
  retry creates, enables and registers the account

#### Scenario: Abandon Add account

- **WHEN** the user opens Add account and then selects an existing row without
  saving
- **THEN** the previous outgoing-line selection remains persisted
- **WHEN** the user opens Add account and activates Cancel instead
- **THEN** the draft is discarded, the form returns to the selected line's
  stored settings, and no account is created or changed

### Requirement: Concurrent calls across accounts

The user SHALL be able to have concurrent live calls on different enabled
accounts, each attributed to its line.

#### Scenario: Second line rings while the first is active

- **WHEN** a call is active on one account and a call arrives on another
- **THEN** the incoming call is attributed to the receiving account and both
  calls can proceed

#### Scenario: Two lines ring at once

- **WHEN** incoming calls arrive on accounts A and B before either is answered
- **THEN** both stay `incoming` with their own account and call ids, and each
  can be answered independently without busy-rejecting the other

### Requirement: Registration retry preserves live calls

Automatic network retry SHALL NOT rebuild an account's UA while any call on
that line is live. The line SHALL keep its current UA and call IDs, remain
`Failed(Unreachable)`, and rearm the local retry check without closing the
call. Once the line is idle, the next due retry SHALL attempt the existing
rebuild and handle remap. Explicit disable, delete, and account-edit operations
SHALL NOT be deferred.

#### Scenario: Retry is due during an active call

- **WHEN** a network-failure retry becomes due while the account has a live call
- **THEN** no register, remove, or add command reaches the engine, both IDs stay unchanged, and no call-close event is emitted

#### Scenario: Retry is due after the call ends

- **WHEN** the line has no live call and the deferred retry becomes due
- **THEN** the existing rebuild and handle remap is attempted exactly once

### Requirement: History records the owning account

Every call-history entry SHALL record the owning account's AOR.

#### Scenario: Two accounts make calls

- **WHEN** each of two enabled accounts completes a call
- **THEN** each history row is tagged with the AOR of its own account
