# call-control Specification

## Purpose
Places and receives audio calls over the registered SIP account, with in-call controls (mute, hold, DTMF) and call state visible to the user at all times.

## Requirements

### Requirement: Outgoing calls

The system SHALL let the user place an audio call to any SIP address or phone number entered in the destination field of the dialpad screen. The destination field SHALL accept typed and pasted text, place the call on Enter, and be accompanied by a collapsible numeric pad (collapsed by default) whose keys append to the field. While the call is being established the system MUST show an `outgoing ringing` state; on answer it MUST show `active` with a running call timer.

#### Scenario: Call answered by remote party

- **WHEN** the user enters a destination and starts the call, and the remote party answers
- **THEN** the call becomes `active`, two-way audio flows, and a call timer starts

#### Scenario: Call rejected or unreachable

- **WHEN** the remote party rejects the call or the destination does not exist
- **THEN** the call ends and the user sees a localized label for the failure class — `603` names a refusal, `486` a busy line, `404`/`410` an unknown peer, `408`/`480`/5xx an unreachable destination — with a short failure tone; only failures the classes do not name show the raw engine text. The failure class is stored with the history row, so the Historique entry names it after a restart. The failure tone plays to completion independently of the ring and ringback tones: a ring or ringback starting or stopping at the same moment neither cuts it off nor is cut off by it.

#### Scenario: Keyboard and pad entry equivalent

- **WHEN** the user types digits into the destination field or clicks pad keys
- **THEN** both produce the same destination value and either can start the call

#### Scenario: Dialed number written with visual separators

- **WHEN** the user dials a phone number containing visual separators (space, `-`, `.`, parentheses), for example `01 23 45 67 89`, typed, pasted, or taken from a contact
- **THEN** the separators are dropped before the call is placed, so the dialed peer is `0123456789`, while `+`, `*`, `#` and other dialable characters are kept as typed

### Requirement: Incoming calls

The system SHALL alert the user to incoming calls with a system notification and an in-app incoming-call view offering answer and reject actions. The alert MUST show the caller's number and, when available, a contact name (see desktop-integration). The view SHALL accept keyboard equivalents: Enter answers; Escape or Command-period rejects.

#### Scenario: User answers

- **WHEN** an incoming call arrives and the user clicks answer or presses Enter
- **THEN** the call becomes `active` with two-way audio and the alert is dismissed

#### Scenario: User rejects

- **WHEN** an incoming call arrives and the user clicks reject or presses Escape
- **THEN** the system sends a SIP decline response and the call view closes

#### Scenario: Missed call

- **WHEN** an incoming call is not answered before the caller hangs up
- **THEN** the incoming-call view closes and a missed-call notification is shown

### Requirement: In-call controls

The system SHALL provide, during an active call: mute/unmute of the microphone, hold/resume, a DTMF dialpad (digits 0-9, `*`, `#`), and hang up. Mute MUST stop outgoing audio without ending the call. Hold MUST send a hold indication to the remote party (re-INVITE or equivalent) and resume MUST restore two-way audio.

#### Scenario: Mute and unmute

- **WHEN** the user toggles mute during an active call
- **THEN** outgoing audio stops while incoming audio continues, until unmuted

#### Scenario: Hold and resume

- **WHEN** the user places the call on hold and later resumes
- **THEN** the remote party hears hold treatment during hold and two-way audio returns on resume

#### Scenario: DTMF during call

- **WHEN** the user presses dialpad digits during an active call
- **THEN** the corresponding DTMF tones are sent (RFC 4733 telephone-event)

### Requirement: Single active call

The system SHALL support exactly one call at a time in v1. A second incoming call while a call is active MUST be rejected with SIP 486 Busy Here.

#### Scenario: Second caller gets busy

- **WHEN** a call is active and a second incoming call arrives
- **THEN** the second call is rejected with 486 and the active call is unaffected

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
- **THEN** the ringback tone stops immediately and a rejected or failed call
  plays one short failure tone — busy rings 480+620 Hz, other unavailable
  destinations a distinct single-tone pattern, a refusal the triple-beep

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
