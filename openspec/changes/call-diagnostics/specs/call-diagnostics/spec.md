## Purpose

What the call is actually doing, while it is doing it: the codec that
negotiated, whether the media is encrypted, and what the jitter buffer and the
bitrate say about the path between the two ends — the numbers a person needs to
turn "the audio is bad" into something they can act on.

## ADDED Requirements

### Requirement: A call shows its own numbers

While a call is up, the shell SHALL make the call's own quality figures readable
from the call screen: the codec being sent, the codec being received, whether
the media is encrypted, the frames the jitter buffer lost, the frames that
arrived late or out of order, and the bitrate in each direction. They SHALL be
read from the engine at the moment they are shown, and SHALL NOT be derived,
smoothed, or averaged over the call.

A figure the engine has not produced yet — a call whose media is still coming up
— SHALL read as unmeasured rather than as zero, because zero packets lost is a
fact and "nothing to report yet" is not.

#### Scenario: The negotiated codec is readable

- **WHEN** a call is up and the panel is opened
- **THEN** the codec being sent is shown, and the codec being received is shown
  as well when it differs from it

#### Scenario: Encryption is stated either way

- **WHEN** a call is up
- **THEN** the panel says whether the media is encrypted, whether or not it is —
  an unencrypted call must not simply leave the field out

#### Scenario: A call whose media is not up says so

- **WHEN** the panel is opened before the engine has measured anything
- **THEN** it says the call is still being measured rather than showing zeroes

#### Scenario: The numbers follow the call

- **WHEN** the call's figures change while the panel is open
- **THEN** what is shown follows them, without the panel being closed and
  reopened

### Requirement: The panel does not crowd the call

The numbers SHALL be behind a control on the call screen rather than always
shown, and opening them SHALL NOT move the control that ends the call. Opening
them SHALL close the keypad, and opening the keypad SHALL close them.

#### Scenario: The call screen is unchanged until asked

- **WHEN** a call is up and the panel has not been asked for
- **THEN** the call screen shows what it always showed, and the figures are not
  on it

#### Scenario: End stays where it is

- **WHEN** the panel is opened during an active call
- **THEN** the control that ends the call is still visible and still in the same
  place

#### Scenario: Two panels never share the room

- **WHEN** the keypad is open and the panel is asked for
- **THEN** the keypad closes, and the reverse is true as well

### Requirement: The figures are only offered when they exist

The panel SHALL be offered for a call that has media and SHALL NOT be offered
for one that has none. An incoming call that has not been answered has no media
and no figures to show.

#### Scenario: An active call offers it

- **WHEN** a call is active or held
- **THEN** the control that opens the panel is available

#### Scenario: A ringing call does not

- **WHEN** a call is ringing and has not been answered
- **THEN** the control is not offered, because there is nothing for it to show
