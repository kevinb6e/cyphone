## MODIFIED Requirements

### Requirement: Outgoing calls

The system SHALL let the user place an audio call to any SIP address or phone number entered in the destination field of the dialpad screen. The destination field SHALL accept typed and pasted text, place the call on Enter, and be accompanied by a collapsible numeric pad (collapsed by default) whose keys append to the field. While the call is being established the system MUST show an `outgoing ringing` state; on answer it MUST show `active` with a running call timer.

#### Scenario: Call answered by remote party

- **WHEN** the user enters a destination and starts the call, and the remote party answers
- **THEN** the call becomes `active`, two-way audio flows, and a call timer starts

#### Scenario: Call rejected or unreachable

- **WHEN** the remote party rejects the call or the destination does not exist
- **THEN** the call ends and the user sees a human-readable reason derived from the SIP response code

#### Scenario: Keyboard and pad entry equivalent

- **WHEN** the user types digits into the destination field or clicks pad keys
- **THEN** both produce the same destination value and either can start the call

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
