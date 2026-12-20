## RENAMED Requirements

- FROM: `### Requirement: French is the shipped locale`
- TO: `### Requirement: Every string resolves from the active locale's table`

## MODIFIED Requirements

### Requirement: Every string resolves from the active locale's table

Every user-visible string SHALL be rendered through `t()` and SHALL resolve
from the table of the active locale. The shipped locales SHALL be French and
English, and French SHALL be the locale a user who has not chosen gets. No
user-visible literal SHALL be written into `index.html`, a DOM module, or a
phrase the shell generates for itself. Placeholders in a string SHALL be
written `{name}` and SHALL be substituted by `t()`; interpolation SHALL replace
every occurrence of a placeholder, and a string with a placeholder that is not
supplied SHALL render with the placeholder visible rather than silently
dropping the surrounding text.

Text the SIP engine produces SHALL be shown as it arrives, in whatever language
it arrives in. It is not the shell's to translate, and substituting a phrase of
our own for a cause we did not name would be worse than passing it through.

#### Scenario: Nothing reaches the screen untranslated

- **WHEN** any screen is rendered
- **THEN** every visible string — section names, button labels, placeholders,
  empty states, error notices and status words — comes from the table of the
  active locale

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

#### Scenario: A string the engine produced is passed through

- **WHEN** the engine reports a failure whose text the shell has no phrase for
- **THEN** the engine's own text is shown as it arrived, unchanged

#### Scenario: A failure the shell can name is a phrase, not a sentence

- **WHEN** a command fails for a reason the shell knows — a password that is
  missing, a transport it does not have — and the layer below adds its own text
- **THEN** the failure crosses as a code with that text beside it, and the
  window renders its own phrase for the code in the active language, with the
  text appended as it arrived

### Requirement: One key per string, one table

The string tables SHALL be one flat record per locale, keyed identically, and a
key SHALL appear exactly once in each. `t()` SHALL return the key itself for an
unknown key, so a missing translation is visible on screen and in a screenshot
rather than rendering as an empty string. No module SHALL carry its own local
dictionary — not a second copy of the table, and not a subset of it for the
shell to use — because a second copy is the failure mode this table exists to
prevent.

#### Scenario: An unknown key is visible

- **WHEN** `t()` is called with a key that is not in the table
- **THEN** the key is returned as the text, not an empty string

#### Scenario: No duplicated dictionary

- **WHEN** the frontend is searched for user-visible literals
- **THEN** every one of them is a `t()` call, and there is exactly one string
  table per locale in the app

#### Scenario: The locales hold the same keys

- **WHEN** the keys of every shipped locale are compared
- **THEN** they are the same set, so no locale is a partial translation that
  falls back to another

## ADDED Requirements

### Requirement: The interface language is a setting

The Paramètres section SHALL offer the shipped languages, each written in its
own language rather than translated into the active one, and SHALL mark the
active one as chosen. Choosing a language SHALL apply it to the running window
at once — every visible string, including the ones already on screen — and
SHALL be remembered, so the app opens in the chosen language next time. A user
who has never chosen SHALL get French.

#### Scenario: Switching applies at once

- **WHEN** the user chooses another language
- **THEN** every string on screen changes before the picker is used again, with
  no restart and no reload

#### Scenario: The choice outlives the window

- **WHEN** the user chooses a language, quits, and starts the app again
- **THEN** the app opens in that language

#### Scenario: The language names are not translated

- **WHEN** the picker is shown in either language
- **THEN** it reads *Français* and *English* in both, because someone in the
  wrong language cannot read the way out of it

#### Scenario: No choice means French

- **WHEN** the app is opened on a machine that has never chosen a language
- **THEN** the interface is French

### Requirement: How a date and a time are written

A date the window writes SHALL be written `YYYY/MM/DD` — the timestamp's own
local date, in that order — and a time SHALL be written `HH:MM` on a 24-hour
clock. Both SHALL be the same in every language and SHALL NOT follow a locale's
own conventions: a date and a clock that cannot be read as a different day or a
different hour by someone who expects the convention they were raised on are
what a two-language app needs, and the American `MM/DD/YYYY` and the 12-hour
clock are precisely what they avoid. *Today* and *Yesterday* SHALL remain
strings from the table, because they are words rather than formatting.

#### Scenario: A date and a time read the same way in both languages

- **WHEN** the history shows a call from three days ago at a quarter past two
- **THEN** its heading is `2026/10/09` and its time is `14:05`, in French and
  in English alike

#### Scenario: Every part is padded

- **WHEN** a call is from the second of January at five past nine in the morning
- **THEN** its heading is `2027/01/02` and its time is `09:05`, so a column of
  dates and times lines up

#### Scenario: The two day words are still table strings

- **WHEN** a call is from today or yesterday
- **THEN** its heading is the table's word for it, in the active locale

### Requirement: The shell's own text follows the language

Every phrase the shell produces for itself SHALL come from the same table the
window renders, in the active locale: the tray tooltip and its menu, the titles
and bodies of operating-system notifications, and the phrase shown when
registration fails. The shell SHALL NOT hold a dictionary of its own, and a
failure SHALL cross from the engine to the window as something the window can
name rather than as a finished English sentence.

#### Scenario: The tray speaks the chosen language

- **WHEN** the language is changed
- **THEN** the tray tooltip and its menu are in the new language, without a
  restart

#### Scenario: A notification is in the chosen language

- **WHEN** an incoming call arrives while the language is English
- **THEN** the notification's title and body are English

#### Scenario: A registration failure reads as a sentence

- **WHEN** registration fails because the credentials were rejected
- **THEN** the status line reads a phrase from the table in the active locale,
  and not an engine's or a core's English words
