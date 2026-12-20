# app-i18n Specification

## Purpose
How the shell says things: one flat table of user-visible strings per
locale, applied to the markup, so changing a word is a data change rather than
a code change. No string reaches the screen without coming from the table.

## Requirements

### Requirement: French is the shipped locale

Every user-visible string SHALL be rendered through `t()` and SHALL resolve
from the French string table. No user-visible literal SHALL be written into
`index.html`, a DOM module, or a Rust command's error message. Placeholders in
a string SHALL be written `{name}` and SHALL be substituted by `t()`;
interpolation SHALL replace every occurrence of a placeholder, and a string
with a placeholder that is not supplied SHALL render with the placeholder
visible rather than silently dropping the surrounding text.

#### Scenario: Nothing reaches the screen untranslated

- **WHEN** any screen is rendered
- **THEN** every visible string — section names, button labels, placeholders,
  empty states, error notices and status words — comes from the French table

#### Scenario: Interpolation substitutes values

- **WHEN** a notice reads `"Appel entrant de {peer}"` and `t()` is called with
  `peer` set to `"René LUPINSONNIERE"`
- **THEN** the rendered notice is `Appel entrant de René LUPINSONNIERE`

#### Scenario: A repeated placeholder is substituted everywhere

- **WHEN** a string contains the same placeholder twice
- **THEN** both occurrences are replaced

#### Scenario: A missing value is visible, not silent

- **WHEN** `t()` is called for a string containing a placeholder, and the value
  for that placeholder is not supplied
- **THEN** the placeholder is left in the rendered text, so the gap is visible
  rather than producing a sentence with a word missing

### Requirement: One key per string, one table

The string table SHALL be a single flat record of keys to French strings, and a
key SHALL appear exactly once. `t()` SHALL return the key itself for an
unknown key, so a missing translation is visible on screen and in a screenshot
rather than rendering as an empty string. No module SHALL carry its own local
dictionary; a second copy is the failure mode this table exists to prevent.

#### Scenario: An unknown key is visible

- **WHEN** `t()` is called with a key that is not in the table
- **THEN** the key is returned as the text, not an empty string

#### Scenario: No duplicated dictionary

- **WHEN** the frontend is searched for user-visible literals
- **THEN** every one of them is a `t()` call, and there is exactly one string
  table in the app
