# ui-shell Specification

## Purpose
The window the app presents: its sections and how they are navigated, the
layout ranges it survives, and the rules that keep it honest about what it can
do.

## Requirements

### Requirement: Editing a form survives background state changes

A form SHALL hold what the user has typed. A state change arriving from the
core SHALL NOT overwrite a field the user is editing, and SHALL NOT clear a
password field. The form SHALL be refilled from stored settings only when the
stored settings themselves change, or when the user opens the screen.

#### Scenario: Typing while registration is retrying

- **WHEN** the account is failing to register and the user types into the Settings form
- **THEN** every character stays in the field, and no retry clears it

#### Scenario: Typing a password

- **WHEN** the user types a password into the Settings form and the core reports a state change
- **THEN** the password field still holds what was typed

#### Scenario: The stored settings change

- **WHEN** the account is saved and the stored settings are reloaded
- **THEN** the form shows the newly stored values

### Requirement: The shell renders only content it ships with

The shell SHALL execute and render only content packaged with the application.
Remote content SHALL NOT be loaded, and the application SHALL declare this as
an enforced policy rather than relying on the absence of such content today.

#### Scenario: No remote content is loaded

- **WHEN** the shell starts and renders any screen
- **THEN** all scripts, styles and images come from the application bundle, and the policy forbids any other origin

#### Scenario: A value from the network in the user interface

- **WHEN** a value originating outside the application — a peer address, a
  contact name, a history entry — is displayed
- **THEN** it is rendered as text, and cannot introduce markup or script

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

### Requirement: No unfinished controls

A control SHALL NOT be shown unless it does something. Controls for unbuilt
features SHALL be absent from the markup rather than rendered disabled, dimmed
or otherwise greyed out, so that every visible control in a shipping build
works.

#### Scenario: Nothing is greyed out

- **WHEN** the active call screen is shown
- **THEN** every control on it performs its action, and no dimmed placeholder is present

### Requirement: Call quality readout

During an active call the app SHALL show a compact quality indicator beside the
call timer, derived from the jitter-buffer counters the engine already
maintains (`c_jitter`, `c_delay`, `n_flush`). It SHALL convey relative quality
and SHALL NOT block dialling, DTMF or hang-up if the counters are unavailable.

#### Scenario: Quality is visible while talking

- **WHEN** a call is connected
- **THEN** the timer is accompanied by a quality indicator that reflects the current jitter-buffer counters

#### Scenario: Missing counters do not break the call

- **WHEN** the counters cannot be read
- **THEN** the call continues and the indicator is omitted rather than showing a false reading

### Requirement: Voicemail

The app SHALL surface a message-waiting indication from the account's
`message-summary` subscription — a count reachable from the Keypad screen and a
list of messages. It SHALL be presented as a chip on the Keypad screen and
SHALL NOT add a fifth tab.

#### Scenario: A waiting message is visible

- **WHEN** the account has one or more unheard messages
- **THEN** a voicemail chip on the Keypad screen shows the count

#### Scenario: No messages, no chip

- **WHEN** there are no messages
- **THEN** no voicemail chip is drawn, rather than a chip reading zero

### Requirement: Keypad tones

Each keypad press SHALL produce an audible local tone carrying that key's DTMF
frequencies, on the Keypad screen and for DTMF sent during a call. A missing or
unusable audio output SHALL leave the keypad silent without affecting dialling,
and presses SHALL NOT queue without bound.

#### Scenario: A press sounds its DTMF pair

- **WHEN** the user presses a keypad key
- **THEN** a short tone containing that key's two DTMF frequencies plays locally

#### Scenario: Silent when the output is unusable

- **WHEN** no audio output device can be opened
- **THEN** the keypad stays silent and dialling, calling and DTMF to the far end continue to work

#### Scenario: Keys pressed in a burst do not pile up

- **WHEN** keys are pressed faster than the tones play
- **THEN** queued audio is bounded, so the keypad does not drift behind the finger

### Requirement: Sidebar navigation shell

The app SHALL present a single window that defaults to 1180×760 and SHALL
remain usable down to 960×620. A left sidebar SHALL provide access to three
sections under a *Téléphone* group — Téléphone, Historique, Annuaire — with
*Paramètres* pinned to the bottom of the sidebar. The sidebar SHALL be present
at every width. It SHALL hide during call states (incoming and active calls),
so a call owns the whole window. Keyboard shortcuts SHALL switch between the
sections, using the platform's own modifier: ⌘1–⌘4 on macOS, Ctrl+1–Ctrl+4 on
Windows and Linux, and SHALL act on the sections that exist.

The sidebar SHALL carry a control in its header that collapses it to an icon
rail and expands it again, as the MaxiPBX console does. Collapsed, the sidebar
SHALL be the same rail the compact width uses, section labels revealed on hover
and on focus, and the control SHALL remain the first row so the way back is
always in the same place. The control SHALL expose its state to assistive
technology and SHALL be reachable by keyboard.

The collapse state SHALL have three values — collapsed, expanded, and *follow
the window*. An untouched sidebar SHALL follow the window, so it stays
collapsed below 1100 px and expanded at or above it. Once the user has used the
control, their choice SHALL win at every width until they use it again.
Toggling SHALL change the collapsed state, never merely mirror the window.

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

#### Scenario: The sidebar collapses and expands on demand

- **WHEN** the user activates the header control
- **THEN** the sidebar collapses to the icon rail and the control reflects the
  new state
- **AND** activating it again restores the expanded sidebar

#### Scenario: An explicit choice outlives a resize

- **WHEN** the sidebar is expanded at a width below 1100 px by the user's own
  choice, or collapsed at a width above it
- **THEN** a window resize SHALL NOT reverse that choice

#### Scenario: An untouched sidebar follows the window

- **WHEN** the user has never used the control and the window crosses 1100 px
- **THEN** the sidebar collapses or expands with the width

#### Scenario: The collapsed rail keeps every section reachable

- **WHEN** the sidebar is collapsed at any width
- **THEN** every section is still activated by its entry, and its label is
  revealed on hover and on focus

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
