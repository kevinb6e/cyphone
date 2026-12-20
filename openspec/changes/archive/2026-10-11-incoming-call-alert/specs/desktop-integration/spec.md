## MODIFIED Requirements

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
