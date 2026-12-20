# shell-transport Specification

## Purpose
The boundary between a desktop shell and the phone core: how a shell asks the
core to act, how long it waits for the answer, and what it receives when the
core cannot answer at all.

## Requirements

### Requirement: Commands are answered without waiting for a poll tick

A command from a shell SHALL be picked up and answered as soon as it is sent,
and SHALL NOT wait for the core's idle poll interval to elapse. This applies to
the commands a user waits on directly — placing, answering and ending a call,
mute, hold and DTMF — where the delay is audible to the far end.

#### Scenario: Placing a call

- **WHEN** the user presses Call
- **THEN** the core receives the command immediately, without waiting out an idle poll interval

#### Scenario: Answering a ringing call

- **WHEN** the user answers an incoming call
- **THEN** the call is answered immediately, so the caller does not hear extra ringing

### Requirement: Account configuration is written on the core's owner thread

Reads and writes of the account file and the credential store SHALL be
serialized on the core's owner thread, and SHALL NOT be performed concurrently
by shell command threads. Two account operations SHALL NOT be able to interleave
their read and their write.

#### Scenario: Overlapping account operations

- **WHEN** two account operations are sent before the first completes
- **THEN** they are performed one after the other, and neither loses the other's write

#### Scenario: Credential store is read-modify-written under one owner

- **WHEN** a password is stored for one username while another is already stored
- **THEN** both remain in the credential store

### Requirement: A failed read is not rendered as an empty result

A read that fails, or that cannot reach the core at all, SHALL be reported as a
failure. It SHALL NOT be returned as an empty collection, so that a broken
connection to the core cannot be shown to the user as "there is nothing here".

#### Scenario: The core is unreachable

- **WHEN** a shell asks for recent calls and the core does not answer
- **THEN** the Shell reports that the list could not be loaded

#### Scenario: There genuinely are no calls

- **WHEN** a shell asks for recent calls and the core answers with none
- **THEN** the shell shows its empty-state text
