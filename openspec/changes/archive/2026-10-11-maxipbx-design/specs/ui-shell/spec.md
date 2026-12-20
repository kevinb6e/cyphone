## REMOVED Requirements

### Requirement: Tab-based navigation shell

**Reason**: The MaxiPBX redesign replaced the bottom tab bar with a left
sidebar, and the phone-shaped 340×520 window with a desktop window that starts
at 1180×760. Nothing about a tab bar survives the redesign, and its scenarios
describe taps and a 340 px layout that no longer exist.

**Migration**: Every tab is a sidebar section — Keypad → Téléphone, Recents →
Historique, Contacts → Annuaire, Settings → Paramètres — and the platform's
1–4 shortcuts still switch between them.

### Requirement: Responsive layout

**Reason**: The layout ranges are now the desktop window's — compact below
1100 px, standard above — rather than the phone's below-520 px range, and the
page is no longer laid out down to 320 px. Replaced by *Layout ranges* below,
which drops the phone-width scenario rather than keeping a range the window
cannot reach.

**Migration**: The compact range narrows the sidebar to an icon rail with its
labels revealed on hover or focus; nothing below 960 px is a supported window
size.

## MODIFIED Requirements

### Requirement: In-call screens

The incoming and active call screens SHALL take the whole window: the top bar
and the sidebar SHALL both be hidden for their duration, and both SHALL return
on the last active section when the call ends. Opening the DTMF keypad during a
call SHALL push the control row down rather than replace it, so Mute and Hold
stay reachable and the End button keeps its position. The End button SHALL be
the one control that never moves.

#### Scenario: The call owns the window

- **WHEN** an incoming or active call begins
- **THEN** the top bar and the sidebar are hidden and the call screen fills the window

#### Scenario: The keypad pushes rather than replaces

- **WHEN** the user opens the DTMF keypad during a call
- **THEN** the control row moves down and the End button does not move

## ADDED Requirements

### Requirement: Sidebar navigation shell

The app SHALL present a single window that defaults to 1180×760 and SHALL
remain usable down to 960×620. A left sidebar SHALL provide access to three
sections under a *Téléphone* group — Téléphone, Historique, Annuaire — with
*Paramètres* pinned to the bottom of the sidebar. The sidebar SHALL be present
at every width. It SHALL hide during call states (incoming and active calls),
so a call owns the whole window. Keyboard shortcuts SHALL switch between the
sections, using the platform's own modifier: ⌘1–⌘4 on macOS, Ctrl+1–Ctrl+4 on
Windows and Linux, and SHALL act on the sections that exist.

#### Scenario: Section switching

- **WHEN** the user clicks a sidebar entry or presses the platform's section
  shortcut
- **THEN** the corresponding screen is shown and the entry is marked current

#### Scenario: The active entry is unmistakable

- **WHEN** a section is current
- **THEN** its entry shows the accent fill and the accent text colour, and
  carries `aria-current="page"`

#### Scenario: Call interrupts navigation

- **WHEN** an incoming or outgoing call begins
- **THEN** the sidebar hides and the call screen takes the full window
- **AND** when the call ends, the sidebar reappears on the last active section

#### Scenario: Shortcut follows the platform

- **WHEN** the shell runs on Windows or Linux
- **THEN** Ctrl+1–Ctrl+4 switch sections, and ⌘ does nothing

### Requirement: Layout ranges

One markup set SHALL serve every window size, with sizes and arrangement coming
from breakpoints rather than from a second layout. Two ranges SHALL be
supported: a compact range below 1100 px, where section headings truncate and
the sidebar narrows to icons with their labels revealed on hover, and a
standard range at 1100 px and above. The page SHALL NOT scroll horizontally at
any width from 960 px to 1920 px, and the sidebar SHALL stay reachable at every
width.

#### Scenario: Compact window

- **WHEN** the window is narrower than 1100 px
- **THEN** the sidebar narrows, the section labels are revealed on hover or
  focus rather than always visible, and no section becomes unreachable

#### Scenario: No horizontal scrolling

- **WHEN** the window is resized across the full range from 960 px to 1920 px
- **THEN** no screen scrolls sideways and no control is pushed out of reach

### Requirement: Call history filters and date grouping

The Historique section SHALL offer direction filters — Tous, Manqués, Émis,
Reçus — each showing the count of calls it matches, and SHALL group the visible
calls under their calendar date. The counts SHALL be computed from the same
list the section renders, so a filter count can never disagree with the rows
beneath it. Selecting a filter SHALL NOT discard the other filters' counts, and
the date grouping SHALL be recomputed for the filtered list rather than
computed once for the whole history.

#### Scenario: Counts match the rows

- **WHEN** the history contains 12 calls, all outgoing
- **THEN** Tous shows 12, Émis shows 12, and Manqués and Reçus each show 0

#### Scenario: Filtering regroups rather than hides the headers

- **WHEN** the user selects Manqués and missed calls exist on two different days
- **THEN** two date headers are shown, one per day, and no other day's calls appear

#### Scenario: An empty history is not an error

- **WHEN** the history is empty
- **THEN** the section shows an empty-state message, and every filter shows a
  count of 0

### Requirement: Contacts favourites filter

The Annuaire section SHALL offer Tous and Favoris filters, and SHALL report a
failed read as a failure rather than as an empty list. A contact marked
favourite SHALL be shown with a filled star that can be toggled, and the filter
count SHALL reflect the stored favourite flag.

#### Scenario: Favourites narrows the list

- **WHEN** three contacts are stored, one of them marked favourite, and the user
  selects Favoris
- **THEN** only the marked contact is listed

#### Scenario: A failed read is not an empty list

- **WHEN** the contacts cannot be read
- **THEN** the section shows a failure message that is distinct from the
  empty-state message
