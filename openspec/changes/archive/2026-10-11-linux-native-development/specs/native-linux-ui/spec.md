# Spec Delta

## Purpose

Native Linux desktop shell for the softphone, consuming the same `softphone-ffi` C ABI as the macOS SwiftUI app, with GTK4/libadwaita UI and Linux desktop integration.

## ADDED Requirements

### Requirement: Compact main window

The system SHALL present a compact main window with a dial field (SIP URI, bare number, or `tel:` destination), a Call/Hang-up button whose enablement reflects registration state, and a recents list (day-grouped, direction icons, duration, tap-to-redial).

#### Scenario: Dial and place a call

- **WHEN** the user enters a number or SIP URI and presses Enter or clicks Call
- **THEN** the core places the call through the registered account and the call-controller window opens

#### Scenario: Recents tap-to-redial

- **WHEN** the user clicks a recents entry
- **THEN** the dial field is pre-filled with that entry's address and the user can place the call

### Requirement: Call-controller window

The system SHALL open a call-controller window on ring or dial, showing answer/decline for incoming calls and active-call controls (timer, mute, hold/resume, DTMF keypad, hangup) for outgoing calls. The window SHALL close when the call ends.

#### Scenario: Incoming call answer and decline

- **WHEN** an incoming call arrives and the call-controller window is visible
- **THEN** the user can answer or decline, and declining returns to idle state

#### Scenario: Active call controls

- **WHEN** a call is active
- **THEN** the user can toggle mute, toggle hold, send DTMF tones, and hang up, with the timer updating each second

### Requirement: Preferences window

The system SHALL provide a Preferences window with an Accounts pane (server, username, password, display name, transport, STUN; save→register; delete) and an Audio pane (input/output device pickers with unplug-fallback notice).

#### Scenario: Save account and register

- **WHEN** the user fills in account settings and clicks Save
- **THEN** the password is stored in the platform secure store, registration starts, and the UI reflects registering→registered state

#### Scenario: Audio device fallback

- **WHEN** the selected audio device is unplugged
- **THEN** audio falls back to the OS default device and a notice is shown

### Requirement: Native desktop integration

The system SHALL register a `sip:` and `tel:` URL scheme handler, send desktop notifications for incoming and missed calls, and provide a tray indicator showing registration state.

#### Scenario: URL scheme prefill

- **WHEN** the user opens a `sip:` or `tel:` link
- **THEN** the app launches (or focuses) with the dial field pre-filled with the address

#### Scenario: Incoming call notification

- **WHEN** an incoming call arrives and the window is unfocused
- **THEN** a desktop notification is shown with the caller identification

### Requirement: FFI consumption via C ABI

The Linux shell SHALL consume `softphone-ffi` through its C ABI, using the same snapshot-in/intents-out pattern as the macOS SwiftUI app, with no direct dependency on `softphone-core` internals.

#### Scenario: Snapshot polling

- **WHEN** the UI polls for a state snapshot
- **THEN** the FFI returns a JSON snapshot with account state, call state, and registration status

#### Scenario: Intent dispatch

- **WHEN** the UI sends a call intent (place, answer, hangup, mute, hold, DTMF)
- **THEN** the FFI returns a typed success or typed error result
