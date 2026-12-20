## ADDED Requirements

### Requirement: Persistent call history

The system SHALL persist the last 100 calls in a local SQLite database. Each entry records the peer address, direction (outgoing, incoming, or missed), start timestamp, and duration in seconds. When a call ends, a new entry SHALL be logged automatically; older entries beyond the 100-row cap SHALL be pruned.

#### Scenario: Call ends and is logged

- **WHEN** an active or missed call ends
- **THEN** an entry is added to the history with the correct direction, timestamp, and duration
- **AND** if more than 100 entries exist, the oldest are deleted

#### Scenario: App restarts

- **WHEN** the app is closed and reopened
- **THEN** previously logged calls remain visible in the Recents screen

### Requirement: Recents screen

The system SHALL display a Recents tab showing call history grouped by date (Today, Yesterday, then calendar dates). Each row shows the peer name (resolved from contacts when available), direction icon, time, and duration. Missed calls SHALL be visually distinguished (red text). Tapping a row SHALL initiate a call to that number.

#### Scenario: Tap to redial

- **WHEN** the user taps a recent call entry
- **THEN** the dialer is prefilled with that number and the Keypad tab is shown

#### Scenario: New call appears in recents

- **WHEN** a call ends while the Recents tab is visible
- **THEN** the list refreshes to include the new entry without manual action
