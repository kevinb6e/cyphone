## MODIFIED Requirements

### Requirement: Sidebar navigation shell

The app SHALL present a single window that defaults to 1180×760 and SHALL
remain usable down to 960×620. A left sidebar SHALL provide access to three
sections under a *Téléphone* group — Téléphone, Historique, Annuaire — a
*Diagnostic* group holding Journal, and *Paramètres* pinned to the bottom of the
sidebar. The sidebar SHALL be present at every width. It SHALL hide during call
states (incoming and active calls), so a call owns the whole window. Keyboard
shortcuts SHALL switch between the sections, using the platform's own modifier:
⌘1–⌘5 on macOS, Ctrl+1–Ctrl+5 on Windows and Linux, and SHALL act on the
sections that exist.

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
- **THEN** Ctrl+1–Ctrl+5 switch sections, and ⌘ does nothing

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
