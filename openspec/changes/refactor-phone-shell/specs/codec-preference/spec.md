# Spec Delta

## MODIFIED Requirements

### Requirement: Audio codec selection and priority

The app SHALL offer, per account, an ordered list of audio codecs from which
a priority order can be chosen. The list SHALL be the codecs the running build
actually registered, reported by the engine, and SHALL NOT be a list compiled
into the shell. The chosen order SHALL persist with the account and SHALL be
applied when the account next registers.

An account with no stored order SHALL show a default preference: Opus, G722,
PCMA, then PCMU, matched by codec name so a build that reports a different
sample rate or channel count still matches. Any other registered codec SHALL
follow those four in the engine's own order. The shown order is what a save
stores, so the first save of an account stores that default.

A codec name SHALL be rejected if it carries a comma, a semicolon, a quote,
whitespace or an angle bracket, because the engine splits the preference on
commas and the string is built next to other account fields.

A stored order naming a codec the build does not have SHALL NOT fail
registration. The engine ignores names it does not recognise, so the rest of
the order still applies.

#### Scenario: The list reflects the build, not a hardcoded table

- **WHEN** the Codecs card is opened
- **THEN** it lists exactly the audio codecs the running build registered and
  no codec that this build lacks, except one a stored order named and the build
  does not have, which is shown as unavailable at the end

#### Scenario: An untouched account starts from the default preference

- **WHEN** the account has no stored order
- **THEN** the list shows Opus, G722, PCMA, and PCMU first, and any other
  registered codec after them in the engine's order

#### Scenario: Choosing an order persists and applies

- **WHEN** the user moves a codec up and saves the codecs
- **THEN** the order is stored with the account and applied when the account
  next registers

#### Scenario: Dragging a codec moves it to the dropped position

- **WHEN** the user drags a codec row by its grip and releases over another row
- **THEN** the dragged codec takes that row's position, the order the card
  hands back follows the pointer, and the chevrons still move the same rows

#### Scenario: No choice means no change

- **WHEN** an account has no stored order and is never saved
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
