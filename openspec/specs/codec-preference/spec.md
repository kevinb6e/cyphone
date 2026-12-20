# codec-preference Specification

## Purpose
Which audio codecs a call may negotiate, and in what order they are preferred.
The list is what the running build registered, not a table compiled into the
shell.

## Requirements

### Requirement: Audio codec selection and priority

The app SHALL offer, per account, an ordered list of audio codecs from which
a priority order can be chosen. The list SHALL be the codecs the running build
actually registered, reported by the engine, and SHALL NOT be a list compiled
into the shell. The chosen order SHALL persist with the account and SHALL be
applied when the account next registers.

An account with no chosen order SHALL leave the engine's own default order
untouched. A codec name SHALL be rejected if it carries a comma, a semicolon,
a quote, whitespace or an angle bracket, because the engine splits the
preference on commas and the string is built next to other account fields.

A stored order naming a codec the build does not have SHALL NOT fail
registration. The engine ignores names it does not recognise, so the rest of
the order still applies.

#### Scenario: The list reflects the build, not a hardcoded table

- **WHEN** the Codecs card is opened
- **THEN** it lists exactly the audio codecs the running build registered, in
  the order the engine prefers them, and no codec that this build lacks

#### Scenario: Choosing an order persists and applies

- **WHEN** the user moves a codec up and saves the account
- **THEN** the order is stored with the account and applied when the account
  next registers

#### Scenario: No choice means no change

- **WHEN** an account has never had its order changed
- **THEN** no preference is sent to the engine and the engine's default order
  is used

#### Scenario: A preference survives a rebuild that loses a codec

- **WHEN** an account's stored order names a codec this build does not have
- **THEN** registration still succeeds, the remaining order applies, and the
  card shows the missing codec as unavailable rather than hiding it

#### Scenario: A malformed codec name is refused

- **WHEN** an account is saved with a codec name containing a comma, a
  semicolon, a quote, whitespace or an angle bracket
- **THEN** the save is refused and nothing is written

### Requirement: Codec ordering is a pure, tested rule

Moving a codec in the list SHALL be decided by a pure function over the
order, so that no move can produce a duplicate, a gap, an out-of-range
position, or a mutation of the array it was given. Moving the first codec up
and moving the last codec down SHALL leave the order unchanged.

#### Scenario: A move is clamped at both ends

- **WHEN** the first codec is moved up, or the last is moved down
- **THEN** the order is unchanged

#### Scenario: A move swaps exactly one pair

- **WHEN** the second codec is moved up
- **THEN** it and the one above it exchange places, and every other codec
  keeps its position

#### Scenario: A move does not mutate its input

- **WHEN** an order is moved
- **THEN** the array passed in is unchanged

### Requirement: Wideband codecs are compiled in when their library is present

The build SHALL compile in G.722 and Opus, each gated on its library being
found at build time. A codec the build did not compile in SHALL NOT be offered
by the card, and the build SHALL NOT fail because one is missing.

One computation SHALL decide both which codec modules are compiled and which
are loaded. baresip loads only the modules its config names, so a codec that is
built and not named is in the archive and absent from the engine — with no
error anywhere, and nothing left to notice but the card silently not offering
it. Naming the modules from the same place that chose to build them is what
prevents that, and it SHALL be checked.

G.729 SHALL NOT be offered. baresip 4.11.0 has no G.729 module, so there is
nothing to enable; adding it means a new codec plugin against libbcg729 rather
than a build flag. This is a limit of the engine, not of the shell.

#### Scenario: A codec library is present

- **WHEN** the build finds the header for Opus or G.722
- **THEN** the module is compiled in, loaded, and reported by the engine

#### Scenario: A codec library is absent

- **WHEN** a codec's header is not found
- **THEN** the build succeeds without that codec, neither requesting its module
  nor adding its library to the link line, and the card does not offer it

#### Scenario: A compiled-in codec is never left unloaded

- **WHEN** any codec module is compiled in
- **THEN** the engine reports a codec for it
