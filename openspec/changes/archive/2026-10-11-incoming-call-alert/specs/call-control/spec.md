## ADDED Requirements

### Requirement: Incoming call ring signal

The system SHALL produce a ring signal while an incoming call is ringing, and
SHALL repeat it until the call is answered, rejected, or missed. The signal
SHALL stop as soon as the call leaves the `incoming` state, and SHALL sound
whether or not a window is shown. The system SHALL NOT produce a ring signal
for an outgoing call.

#### Scenario: A call rings

- **WHEN** an incoming call arrives
- **THEN** a ring signal sounds and repeats for as long as the call rings

#### Scenario: The ring stops when the call does

- **WHEN** the user answers or rejects, or the caller hangs up
- **THEN** the ring signal stops immediately

#### Scenario: A call rings with no window shown

- **WHEN** an incoming call arrives and the main window is hidden
- **THEN** the ring signal still sounds

#### Scenario: Outgoing calls do not ring

- **WHEN** the user places a call
- **THEN** the app produces no ring signal
