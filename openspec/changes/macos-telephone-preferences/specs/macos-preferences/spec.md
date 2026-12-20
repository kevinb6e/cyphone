## Purpose

The macOS app's Preferences window: a toolbar-pane settings surface that
replicates Telephone.app's preferences 1:1 (General / Accounts / Sound /
Network) and persists all account, audio, and network settings.

## ADDED Requirements

### Requirement: Toolbar-pane structure

The Preferences window SHALL present four panes — General, Accounts, Sound,
Network — switchable via a toolbar, matching Telephone.app's pane order and
icons. The window SHALL open via ⌘, and via the app's Settings menu item.

#### Scenario: Open preferences

- **WHEN** the user presses ⌘,
- **THEN** the Preferences window opens showing the last-used pane.

#### Scenario: Switch panes

- **WHEN** the user clicks a toolbar item (General, Accounts, Sound,
  Network)
- **THEN** the corresponding pane replaces the window content without
  closing the window.

### Requirement: General pane

The General pane SHALL contain exactly four checkboxes: "Automatically
format phone numbers", "Pause media during call", "Automatically close
call windows", "Call waiting". Their state SHALL persist across launches.

#### Scenario: Toggle persists

- **WHEN** the user toggles any General checkbox and relaunches the app
- **THEN** the checkbox shows the toggled state.

### Requirement: Accounts pane layout

The Accounts pane SHALL show a left-hand account list with add (+) and
remove (−) controls and drag-to-reorder, and a right-hand tab view with
"Account Information", "Network", and "Advanced" tabs, matching
Telephone.app's layout.

#### Scenario: Add account

- **WHEN** the user clicks + and completes the setup sheet (Full Name,
  Domain, User Name, Password)
- **THEN** the account appears in the list, selected, with its settings
  editable in the right-hand tabs.

#### Scenario: Remove account

- **WHEN** the user selects an account, clicks −, and confirms the sheet
- **THEN** the account, its persisted settings, and its stored password
  (including any Keychain backup) are removed.

### Requirement: Account Information tab

The tab SHALL contain, in order: "Enable this account" checkbox;
Description; Full Name; Domain; User Name; Password (secure field); SIP
Address (optional); Registrar. While an account is enabled, the fields
SHALL be disabled and the label "Disable account to change settings."
SHALL be shown, matching Telephone.app. The Password field SHALL never
prefill the stored password; an empty field on save keeps the stored one.

#### Scenario: Enabled account locks editing

- **WHEN** an account is enabled
- **THEN** its fields are non-editable and the "Disable account to change
  settings." label is visible.

#### Scenario: Save keeps stored password

- **WHEN** the user edits a non-password field and saves with the Password
  field empty
- **THEN** the previously stored password remains stored and registration
  still succeeds.

### Requirement: Per-account Network tab

The tab SHALL contain: "Use proxy" checkbox with host and port fields
(port placeholder "5060"/"5061" per transport); UDP/TCP/TLS transport
radio buttons; IPv4/IPv6 radio buttons; an update-IP-address checkbox.
Transport selection SHALL map to the account's SIP transport.

#### Scenario: Transport selection persists

- **WHEN** the user selects TLS for an account and relaunches the app
- **THEN** the account's transport is TLS and the radio shows TLS.

### Requirement: Sound pane

The Sound pane SHALL contain pop-up pickers for sound input device, sound
output device, ringtone output device, and ringtone, plus a "Use G.711
only" checkbox. Device selections SHALL take effect on the next call
without app restart and SHALL persist.

#### Scenario: Device selection persists

- **WHEN** the user picks an input device and relaunches the app
- **THEN** the picker shows that device and the next call uses it.

#### Scenario: Device unplugged

- **WHEN** the persisted device is absent at call time
- **THEN** the app falls back to the system default device.

### Requirement: Global Network pane

The Network pane SHALL contain: transport port, STUN server host and port,
"Use ICE" checkbox, "Use DNS SRV" checkbox, outbound proxy host and port
with a clear button. STUN settings SHALL be applied to the engine on save.
Controls whose function is not supported by the core SHALL persist their
values and be marked as not yet active.

#### Scenario: STUN applied

- **WHEN** the user sets a STUN server and saves
- **THEN** subsequent registration and calls use that STUN server.

### Requirement: Single-registration constraint

Only one account MAY be enabled (registered) at a time. Enabling one
account SHALL disable any other. Non-enabled accounts SHALL persist as
drafts.

#### Scenario: Enable second account

- **WHEN** account A is enabled and the user enables account B
- **THEN** account A is disabled and unregistered, and account B registers.
