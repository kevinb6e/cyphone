## Purpose

Integrates the softphone with the desktop OS: contacts lookup for caller names, `sip:`/`tel:` URL handling, system notifications, and audio input/output device selection.

## ADDED Requirements

### Requirement: Contacts lookup

The system SHALL look up incoming caller numbers and dialed numbers in the OS contacts store (macOS Contacts first; Windows/Linux best-effort) and display the contact name when found. The system MUST request OS contacts permission and MUST function normally when permission is denied (numbers shown as-is).

#### Scenario: Known caller

- **WHEN** an incoming call arrives from a number present in the user's contacts
- **THEN** the incoming-call view and notification show the contact name and number

#### Scenario: Permission denied

- **WHEN** the user denies contacts permission
- **THEN** calls work normally and numbers are displayed without names

### Requirement: URL scheme handling

The system SHALL register as a handler for `sip:` and `tel:` URLs. Opening such a URL MUST prefill the dialpad with the contained address; if a call is not active, the user confirms before the call is placed.

#### Scenario: Click sip: link in browser

- **WHEN** the user clicks a `sip:alice@example.com` link in another app
- **THEN** the softphone comes to the foreground with `alice@example.com` prefilled in the dialpad

### Requirement: System notifications

The system SHALL use OS-native notifications for incoming calls and missed calls. Notifications MUST NOT be used for anything else in v1.

#### Scenario: Incoming call while unfocused

- **WHEN** an incoming call arrives while the app window is not focused
- **THEN** an OS notification shows the caller name/number

### Requirement: Audio device selection

The system SHALL list available audio input and output devices and let the user choose which to use for calls, persisting the choice. If the selected device disappears (unplugged), the system MUST fall back to the OS default device and inform the user.

#### Scenario: Headset unplugged mid-call

- **WHEN** the selected audio device is disconnected during an active call
- **THEN** audio continues on the OS default device and a notice is shown
