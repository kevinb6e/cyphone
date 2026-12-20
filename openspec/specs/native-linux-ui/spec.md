# native-linux-ui Specification

## Purpose
Native Linux desktop shell for the softphone, consuming the same `softphone-ffi` C ABI as the macOS SwiftUI app, with GTK4/libadwaita UI and Linux desktop integration.

## Requirements

### Requirement: Compact main window

The system SHALL present a main window with tab navigation between a Keypad
page (dial field, Call/Hang-up button whose enablement reflects registration
state), a Recents page (day-grouped call history with direction, duration and
tap-to-redial) and a Contacts page. Registration and call state SHALL remain
visible while any page is shown.

#### Scenario: Dial and place a call

- **WHEN** the user enters a number or SIP URI on the Keypad page and presses Enter or clicks Call
- **THEN** the core places the call through the registered account and the call-controller window opens

#### Scenario: Recents tap-to-redial

- **WHEN** the user clicks a recents entry
- **THEN** the dial field is pre-filled with that entry's address, the Keypad page is shown, and the user can place the call

#### Scenario: Switch pages mid-call

- **WHEN** a call is active and the user switches to the Contacts page
- **THEN** the call state and registration status stay visible and the call is unaffected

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

### Requirement: Contacts page

The system SHALL provide a contacts page listing the local address book with
a search field, alphabetical sections, avatar initials and the contact's
number. The user SHALL be able to add a contact (name and number), delete a
contact, and click a row to pre-fill the dial field.

#### Scenario: Search narrows the list

- **WHEN** the user types into the contacts search field
- **THEN** the list shows only contacts whose name or number matches, case-insensitively, and an empty query restores the full list

#### Scenario: Add and delete a contact

- **WHEN** the user adds a contact with a name and number
- **THEN** it appears in the list immediately and persists across restarts
- **AND WHEN** the user deletes a contact
- **THEN** it disappears from the list and no longer resolves for caller-ID

#### Scenario: Call from the contact book

- **WHEN** the user clicks a contact row
- **THEN** the dial field is pre-filled with that contact's number and the Keypad page is shown

### Requirement: Caller identification

The system SHALL resolve a peer address to a contact name by matching against
the local contact book, tolerating the `sip:`/`sips:` scheme and phone-number
formatting differences, and SHALL show that name in the recents list and in
the call-controller window. Unknown peers SHALL show their normalized
address.

#### Scenario: Known caller shows a name

- **WHEN** a call is logged or received from a number that matches a contact
- **THEN** the recents row and the call controller show the contact's name instead of the raw address

#### Scenario: Formatting differences still match

- **WHEN** a contact is stored as `+1 555 0100` and the call arrives from `sip:+15550100@example.com`
- **THEN** the contact is resolved and its name is shown

#### Scenario: Unknown caller falls back to the address

- **WHEN** no contact matches the peer
- **THEN** the normalized address (scheme stripped, lowercased) is shown

### Requirement: Dial display

The Keypad dial field SHALL read as a phone number display — large, centred
text — while still accepting typed input, and SHALL carry its own delete
control inside the field. The delete control SHALL be visible only while the
field is not empty, and SHALL remove one character per press.

#### Scenario: Delete appears with the first character

- **WHEN** the dial field is empty
- **THEN** no delete control is shown
- **AND WHEN** the user enters a character by keypad or keyboard
- **THEN** the delete control appears and pressing it removes the last character

#### Scenario: Delete is char-wise

- **WHEN** the field holds a multi-byte character and the user presses delete
- **THEN** that character is removed whole, leaving the rest of the field intact

### Requirement: Keypad press feedback

Each keypad press SHALL produce an audible local tone carrying that key's DTMF
frequencies, for keys pressed on the Keypad page and for DTMF sent during a
call. A missing or unusable audio output SHALL leave the keypad silent without
affecting dialling, and presses SHALL NOT queue without bound.

#### Scenario: A press sounds its DTMF pair

- **WHEN** the user presses a keypad key
- **THEN** a short tone containing that key's two DTMF frequencies plays locally

#### Scenario: Silent when the output is unusable

- **WHEN** no audio output device can be opened
- **THEN** the keypad stays silent and dialling, calling and DTMF to the far end continue to work

#### Scenario: Keys pressed in a burst do not pile up

- **WHEN** keys are pressed faster than the tones play
- **THEN** queued audio is bounded, so the keypad does not drift behind the finger
