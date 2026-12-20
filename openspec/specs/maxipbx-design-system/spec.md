# maxipbx-design-system Specification

## Purpose
The MaxiPBX look, held as tokens rather than as values sprinkled through the
stylesheets: the sampled palette, the card surfaces, and the keyboard and
accessible behaviour that carries them.

## Requirements

### Requirement: MaxiPBX palette

Every colour in the app SHALL come from a token in `tokens.css`, sampled from
the MaxiPBX screens they were sampled from. The light palette SHALL be exactly:
page `#E8EEF5`, surface `#FFFFFF`, surface-alt `#EEF4FC`, border `#DDE6F0`,
text `#0F172A`, secondary text `#475569`, caption text `#64748B`, accent
`#2563EB`, pressed accent `#1D4ED8`, call green `#4CC776`, danger `#DC2626`.
No component SHALL hardcode a hex value, and the dark palette SHALL be a
`prefers-color-scheme` override of the same token names. A token that exists
only in the dark theme SHALL NOT be introduced, because a component reading it
would have no value in the light theme, and the light theme is the reference.

#### Scenario: One source for every colour

- **WHEN** any component is restyled
- **THEN** it references a token, and no hex literal appears outside
  `tokens.css`

#### Scenario: Dark mode keeps the same structure

- **WHEN** the OS asks for a dark theme
- **THEN** the same components render against the dark token values, with the
  accent and call green unchanged, and no component requires a dark-specific
  rule

### Requirement: Card-based surfaces

Content SHALL sit on white cards over the page background, separated by a
`#DDE6F0` border and a radius of 12 px. Cards SHALL NOT use drop shadows;
separation comes from the border and the page/card contrast. Interactive rows
SHALL carry a hover and a pressed state, and the pressed state SHALL be the
`#EEF4FC` surface rather than a shadow or a transform.

#### Scenario: Separation without shadows

- **WHEN** a list of rows is shown on a card
- **THEN** the rows are separated by borders or spacing, and no row casts a
  shadow

#### Scenario: Every interactive row acknowledges the pointer

- **WHEN** the pointer moves over a list row
- **THEN** the row's background changes, and the same change happens on focus

### Requirement: Keyboard furniture matches the reference

The dialpad SHALL show the letters for each digit underneath it, the Appeler
button SHALL be a full-width green pill, and the dial field SHALL carry a
backspace control that is offered only when there is a character to delete.
Every icon SHALL be an inline SVG path in `index.html`, and the app SHALL NOT
depend on an icon package.

#### Scenario: Letters under the digits

- **WHEN** the dialpad is shown
- **THEN** 2 reads ABC, 3 reads DEF, through to 9 reading WXYZ, and 0 reads +
- **AND** * and # carry no letters

#### Scenario: The backspace appears only when useful

- **WHEN** the dial field is empty
- **THEN** the backspace control is not shown

#### Scenario: No icon dependency

- **WHEN** the app is built
- **THEN** every icon resolves to an inline SVG path already present in the
  markup, with no icon package in the dependency list

### Requirement: Accessibility basics survive the redesign

Text on every surface SHALL meet WCAG AA at its rendered size. Interactive
controls SHALL have an accessible name. Focus SHALL be visible on every
interactive element. Icon-only controls SHALL carry a label for assistive
technology. The accent SHALL NOT be the only thing distinguishing a selected
nav entry, a selected filter chip, or a favourites star from its unselected
state — each SHALL also carry a fill change, a weight change or a check glyph.

#### Scenario: Selection is not colour-only

- **WHEN** a filter chip is selected
- **THEN** it differs from an unselected chip by fill and by text weight, not by
  hue alone

#### Scenario: Every icon-only control is named

- **WHEN** a control renders an icon and no visible text
- **THEN** it carries an `aria-label` naming the action
