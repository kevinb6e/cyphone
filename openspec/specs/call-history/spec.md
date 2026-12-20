# call-history Specification

## Purpose
The record of what the phone did: every call logged with its direction, peer,
duration, owning account and — for a call that never connected — its failure
class, and the Historique section that reads it back with its filters and
date grouping.

## Requirements

### Requirement: Persistent call history

The system SHALL persist the last 100 calls in a local SQLite database. Each entry records the peer address, direction (outgoing, incoming, or missed), start timestamp, and duration in seconds. Each entry also records the owning account's AOR, and — for a call that never connected — the failure class, the SIP status code when the close carried one, and the close text as the engine reported it. When a call ends, a new entry SHALL be logged automatically; older entries beyond the 100-row cap SHALL be pruned.

#### Scenario: Call ends and is logged

- **WHEN** an active or missed call ends
- **THEN** an entry is added to the history with the correct direction, timestamp, and duration
- **AND** if more than 100 entries exist, the oldest are deleted

#### Scenario: A call that never connected is logged with its failure

- **WHEN** an outgoing call is refused or fails before connecting (a `603` refusal, a `486` busy line, an unknown peer, an unreachable destination)
- **THEN** the entry carries the failure class (`declined`, `busy`, `notFound`, `unreachable`, or `other`), the SIP status code when the close carried one, and the engine's close text
- **AND** connected, missed, and locally ended calls carry none of these failure fields

#### Scenario: App restarts

- **WHEN** the app is closed and reopened
- **THEN** previously logged calls remain visible in the Recents screen

### Requirement: Recents screen

The system SHALL display a Recents tab showing call history grouped by date (Today, Yesterday, then calendar dates). Each row shows the peer name (resolved from contacts when available), direction icon, time, and duration. A row for a call that never connected also shows its failure label next to the peer — the localized class name, or for class `other` the engine's close text (falling back to the SIP code). Missed calls SHALL be visually distinguished (red text). Tapping a row SHALL initiate a call to that number.

#### Scenario: Tap to redial

- **WHEN** the user taps a recent call entry
- **THEN** the dialer is prefilled with that number and the Keypad tab is shown

#### Scenario: New call appears in recents

- **WHEN** a call ends while the Recents tab is visible
- **THEN** the list refreshes to include the new entry without manual action

### Requirement: Clear call history

The system SHALL let the user delete every logged call at once, after a confirmation, from the Recents screen. The rows are removed from the store, so a cleared history is not restored on the next start.

#### Scenario: Clear the history

- **WHEN** the user confirms clearing the history
- **THEN** every logged call is deleted from the store and the Recents screen shows its empty state
- **AND** an existing call log is not restored on the next start
