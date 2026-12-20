## Purpose

What happened, kept: every failure the shell puts in front of the user, and
every call that connected, recorded with the moment and the facts, so that "it
doesn't work" has something behind it after the banner that carried it has gone.

## ADDED Requirements

### Requirement: Every failure shown is recorded

The shell SHALL record an entry for each failure it puts in front of the user —
a command that rejected, a notice from the engine or the core, a registration
that was refused — and SHALL NOT record anything it did not show. An entry SHALL
carry the moment it happened in the same fixed form the rest of the app writes a
time, the phrase the shell named the failure with when it could name one, and
the text the layer below produced.

The record SHALL be bounded. When it is full the oldest entry SHALL be dropped,
never the newest refused.

#### Scenario: A command that failed is recorded

- **WHEN** saving the account fails
- **THEN** the journal holds an entry with the time, the phrase for the failure
  and the text the layer below said

#### Scenario: A notice is recorded

- **WHEN** the engine reports an audio device that disappeared
- **THEN** the journal holds it

#### Scenario: A refusal that is still on screen is recorded once

- **WHEN** registration is refused and the state stays refused across snapshots
- **THEN** the journal holds one entry for it, not one per snapshot

#### Scenario: The log does not grow without bound

- **WHEN** more failures happen than the log holds
- **THEN** the oldest are gone and the newest are there

### Requirement: The journal outlives the window

The journal SHALL be kept on disk in the app's configuration directory, beside
the account, and SHALL be read back at start, so a failure that led to a restart
is still readable after it. A journal that cannot be written SHALL NOT fail
anything else: the app SHALL start and call, and the section SHALL show what it
can.

#### Scenario: A failure survives a restart

- **WHEN** the app records a failure, is quit, and is started again
- **THEN** the entry is still there

#### Scenario: An unwritable journal is not a failure of the app

- **WHEN** the journal file cannot be written
- **THEN** the app still starts and still calls, and the section shows whatever
  it has

### Requirement: A call that connected is recorded

A call that connected and is over SHALL be recorded once, with the peer it was
with, which way it went, how long the media was up, the codec that was in use
and whether the media was encrypted. The codec and the encryption SHALL come
from a measurement taken while the call was still up: those counters belong to
the media stream and do not outlive it.

A call that never connected SHALL NOT be recorded. Nothing was negotiated and
nothing was measured, and the history already lists it.

#### Scenario: A call that worked is in the log

- **WHEN** a call connects, runs for a while and ends
- **THEN** the journal holds one entry naming the peer, the direction, the
  duration, the codec and whether the media was encrypted

#### Scenario: A call that never connected is not

- **WHEN** a call is rejected before the remote party answers, or rings out
- **THEN** the journal holds no call entry for it

#### Scenario: An answer is not one entry per direction

- **WHEN** a call goes from outgoing to active to ended
- **THEN** the journal holds one entry for it, not one for each state

### Requirement: The journal is a section

The journal SHALL be a section of the sidebar, listed with the others and
reachable the same way, showing the newest entry first. Each entry SHALL show its time and what it was,
worded in the active language: for a failure, the phrase the shell named it with
and the text the layer below produced; for a call, its direction, peer, duration,
codec and encryption. An empty journal SHALL say so rather than render an empty
list.

#### Scenario: The section lists what happened, newest first

- **WHEN** the journal holds three entries
- **THEN** all three are listed, the most recent first

#### Scenario: An entry reads in the language the app is in now

- **WHEN** the language is English and the entry was recorded while the app was
  French
- **THEN** the entry's phrase is English, because the phrase is looked up when
  the section is drawn rather than stored as text

#### Scenario: Empty is not an error

- **WHEN** nothing has failed
- **THEN** the section says the journal is empty

### Requirement: The journal can be cleared

The journal SHALL be clearable from its own section, and clearing SHALL ask
before it removes anything. Clearing SHALL empty the stored journal as well as
the list on screen, so the entries do not return on the next start.

#### Scenario: Clearing empties it for good

- **WHEN** the user clears the journal and starts the app again
- **THEN** the journal is still empty

#### Scenario: Clearing is not one click away from losing the evidence

- **WHEN** the user asks to clear the journal and refuses the confirmation
- **THEN** nothing is removed
