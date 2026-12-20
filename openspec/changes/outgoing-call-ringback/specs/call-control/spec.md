# Spec Delta

## MODIFIED Requirements

### Requirement: Incoming call ring signal

The system SHALL produce a ring signal while an incoming call is ringing, and
SHALL repeat it until the call is answered, rejected, or missed. The signal
SHALL stop as soon as the call leaves the `incoming` state, and SHALL sound
whether or not a window is shown. A ring signal for an outgoing call is
specified separately (see `Outgoing call ringback tone`); the two SHALL NOT
sound at the same time.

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

- **WHEN** the user places a call and no `180 Ringing` has arrived yet
- **THEN** the app produces no ring signal — the tone starts on the 180, not
  on the dial (see `Outgoing call ringback tone`)

## ADDED Requirements

### Requirement: Outgoing call ringback tone

The system SHALL produce a ringback tone while an outgoing call is ringing at
the remote end — from the moment the SIP server answers the outgoing INVITE
with `180 Ringing` — repeated until the call is answered, closed, or
cancelled. The tone SHALL be the US default ringback (440 Hz + 480 Hz, 2 s on
/ 4 s off) and SHALL stop as soon as the call leaves the ringing state.

#### Scenario: The server sends 180 Ringing

- **WHEN** the user places a call and the SIP server answers the INVITE with
  `180 Ringing`
- **THEN** the US ringback tone (440+480 Hz, 2 s on / 4 s off) sounds and
  repeats for as long as the call is ringing

#### Scenario: The call is answered while ringing

- **WHEN** the remote party answers an outgoing call that is ringing
- **THEN** the ringback tone stops immediately and two-way audio flows

#### Scenario: The call fails or is cancelled while ringing

- **WHEN** the outgoing call is rejected, fails, or the user hangs up while
  it is ringing
- **THEN** the ringback tone stops immediately

#### Scenario: No 180 before the call ends

- **WHEN** the user places a call and the call ends (or fails) without the
  server ever sending `180 Ringing`
- **THEN** no ringback tone ever sounds

#### Scenario: Incoming call while an outgoing call rings

- **WHEN** an outgoing call is ringing at the far end and an incoming call
  arrives
- **THEN** only the incoming ring signal sounds; the two never sound at the
  same time

#### Scenario: Early media instead of 180

- **WHEN** the server answers the outgoing INVITE with `183 Session Progress`
  carrying early media, or the call becomes `active`
- **THEN** the network's audio is the signal and no local ringback tone is
  mixed on top of it
