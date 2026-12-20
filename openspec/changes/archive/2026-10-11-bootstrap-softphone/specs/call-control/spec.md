## Purpose

Places and receives audio calls over the registered SIP account, with in-call controls (mute, hold, DTMF) and call state visible to the user at all times.

## ADDED Requirements

### Requirement: Outgoing calls

The system SHALL let the user place an audio call to any SIP address or phone number entered in the dialpad. While the call is being established the system MUST show an `outgoing ringing` state; on answer it MUST show `active` with a running call timer.

#### Scenario: Call answered by remote party

- **WHEN** the user enters a destination and starts the call, and the remote party answers
- **THEN** the call becomes `active`, two-way audio flows, and a call timer starts

#### Scenario: Call rejected or unreachable

- **WHEN** the remote party rejects the call or the destination does not exist
- **THEN** the call ends and the user sees a human-readable reason derived from the SIP response code

### Requirement: Incoming calls

The system SHALL alert the user to incoming calls with a system notification and an in-app incoming-call view offering answer and reject actions. The alert MUST show the caller's number and, when available, a contact name (see desktop-integration).

#### Scenario: User answers

- **WHEN** an incoming call arrives and the user clicks answer
- **THEN** the call becomes `active` with two-way audio and the alert is dismissed

#### Scenario: User rejects

- **WHEN** an incoming call arrives and the user clicks reject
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
