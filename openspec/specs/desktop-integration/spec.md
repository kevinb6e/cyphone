# desktop-integration Specification

## Purpose
Integrates the softphone with the desktop OS: contacts lookup for caller names, `sip:`/`tel:` URL handling, system notifications, and audio input/output device selection.

## Requirements

### Requirement: Contacts lookup

The system SHALL look up incoming caller numbers and dialed numbers in the OS contacts store (macOS Contacts first; Windows/Linux best-effort) and display the contact name when found. The system MUST request OS contacts permission and MUST function normally when permission is denied (numbers shown as-is).

#### Scenario: Known caller

- **WHEN** an incoming call arrives from a number present in the user's contacts
- **THEN** the incoming-call view and notification show the contact name and number

#### Scenario: Permission denied

- **WHEN** the user denies contacts permission
- **THEN** calls work normally and numbers are displayed without names

### Requirement: URL scheme handling

The system SHALL register as a handler for `sip:` and `tel:` URLs. Opening such a URL MUST prefill the destination field with the contained address, focus it, and bring the app to the foreground; if a call is not active, the user confirms before the call is placed.

#### Scenario: Click sip: link in browser

- **WHEN** the user clicks a `sip:alice@example.com` link in another app
- **THEN** the softphone comes to the foreground with `alice@example.com` prefilled and focused in the destination field

### Requirement: System notifications

The system SHALL use OS-native notifications for incoming calls and missed
calls, and for nothing else. An incoming call SHALL post its notification
whenever the app is not focused at the moment the call arrives, and bringing
the window forward SHALL NOT suppress it — an alert dropped because the app has
just raised itself is an alert the user never sees. The notification SHALL
name the caller: the contact name when the local contact book has one,
otherwise the number it was reached at, and never the SIP URI the core carries
between calls. Titles and bodies SHALL be written in the app's language.

#### Scenario: Incoming call while unfocused

- **WHEN** an incoming call arrives while the app window is not focused
- **THEN** an OS notification names the caller

#### Scenario: Bringing the window forward keeps the alert

- **WHEN** an incoming call arrives while the window is hidden and the app then
  shows and focuses it
- **THEN** the notification is posted as well

#### Scenario: The caller is named, not addressed

- **WHEN** an incoming call arrives from `sip:600@pbx.example.com` and the
  contact book holds no entry for it
- **THEN** the notification names `600`, and never `sip:600@pbx.example.com`

#### Scenario: A known caller is named

- **WHEN** an incoming call arrives from a number the local contact book holds
- **THEN** the notification shows that contact's name

#### Scenario: Missed call

- **WHEN** an incoming call ends unanswered
- **THEN** a missed-call notification names the caller

#### Scenario: Nothing else notifies

- **WHEN** a call ends normally, registration changes, or the app raises a
  notice of its own
- **THEN** no OS notification is posted for it

### Requirement: Audio device selection

The system SHALL list available audio input and output devices and let the user choose which to use for calls via two selects (Input device, Output device) in the Sound section of Settings, each offering a "System default" choice. The selection SHALL persist across restarts by being promoted to the OS default device. If the selected device disappears (unplugged), the system MUST fall back to the OS default device and inform the user.

#### Scenario: Headset unplugged mid-call

- **WHEN** the selected audio device is disconnected during an active call
- **THEN** audio continues on the OS default device and a notice is shown

#### Scenario: Choose a headset for calls

- **WHEN** the user picks an input and output device in Settings
- **THEN** those devices become the OS defaults, the engine's audio follows them, and the choice survives an app restart
