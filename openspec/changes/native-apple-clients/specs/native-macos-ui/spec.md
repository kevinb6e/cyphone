## Purpose

Provides a minimal native macOS softphone in the Telephone.app tradition — a compact main window, a separate call-controller window, and a standard Preferences window — on top of the shared Rust core via the FFI boundary.

## ADDED Requirements

### Requirement: Compact main window with dial field and recents

The system SHALL provide a compact macOS main window (~320pt wide) containing a dial field with a Call/Hang-up button and a recents list below it. The dial field SHALL accept SIP URIs, bare numbers, and `tel:` destinations; the Call button SHALL be enabled only when registered and the field is non-empty, with Enter-to-call and hint text reflecting registration state. Recents rows SHALL show direction icon, caller name (caller-ID) or address, time, and duration, with tap-to-redial, day-grouped, and live refresh on call-logged events.

#### Scenario: Place a call from the main window

- **WHEN** the user enters a destination in the dial field and presses Enter or Call
- **THEN** the call is placed through the shared core and the call-controller window opens with timer and controls

#### Scenario: Registration failure is visible and actionable

- **WHEN** registration fails with an authentication error
- **THEN** the main window shows the failed state with the reason, and fixing settings in Preferences retries registration

### Requirement: Separate call-controller window

The system SHALL open a separate small call-controller window on incoming ring or outgoing dial, and close it when the call ends. The incoming state SHALL show answer/decline with Return/Escape keyboard equivalents; the active state SHALL show a timer, mute, hold/resume, a DTMF keypad, and hangup. The main window SHALL stay usable while the call window is open.

#### Scenario: Keyboard-only call handling

- **WHEN** an incoming call rings and the user presses Return or Escape
- **THEN** the call is answered or declined respectively

#### Scenario: Call window lifecycle

- **WHEN** a call ends for any reason
- **THEN** the call-controller window closes and the main window shows the updated recents

### Requirement: Preferences window for accounts and audio

The system SHALL provide a standard macOS Preferences window (`Cmd+,`) with an Accounts pane (server, username, password, display name, transport, STUN; save→register; delete account; profile/registration status) and an Audio pane (input/output device pickers applied to calls, with an unplug-fallback banner when a selected device disappears, including mid-call).

#### Scenario: Headset unplugged mid-call

- **WHEN** the selected headset is unplugged during an active call
- **THEN** audio continues on the OS default device and a banner explains the fallback

### Requirement: Caller-ID without an in-app contacts tab

The macOS app SHALL have no contacts management UI. Caller-ID SHALL resolve from the local SQLite contact book (shared with the Tauri and iOS apps) first, then from system Contacts behind the system permission, degrading gracefully to raw addresses when permission is denied.

#### Scenario: Contacts permission denied

- **WHEN** the user denies Contacts access
- **THEN** the app works fully with the local contact book and caller-ID falls back to raw addresses

### Requirement: macOS platform integration

The macOS app SHALL integrate with: native notifications for incoming calls (only when the app is unfocused) and missed calls; `sip:` and `tel:` URL schemes that prefill the dial field, including a cold start launched by such a URL; and a menu-bar presence showing registration state with quick actions (show window, quit).

#### Scenario: Cold start from a sip: link

- **WHEN** the app is not running and the user clicks a `sip:alice@example.com` link
- **THEN** the app launches and the dial field is prefilled with `alice@example.com`

#### Scenario: Missed call while away

- **WHEN** an incoming call ends unanswered while the app is unfocused
- **THEN** a missed-call notification is posted naming the caller
