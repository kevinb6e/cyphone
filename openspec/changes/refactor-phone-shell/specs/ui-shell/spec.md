# Spec Delta

## REMOVED Requirements

### Requirement: Sidebar navigation shell

Replaced by `### Requirement: Phone shell navigation`, which keeps the section
set, the shortcuts, and the call-hides-chrome rule, and drops the sidebar, its
collapse control, and the width-driven collapse states.

## ADDED Requirements

### Requirement: Phone shell navigation

The app SHALL present a single window that defaults to 400×760 and SHALL remain
usable down to 360×620. Content SHALL sit in one column no wider than 520 px,
centred when the window is wider. Navigation SHALL be a bottom tab bar with
five entries in shortcut order — Téléphone, Historique, Annuaire, Journal,
Paramètres — each carrying an icon and its visible label.

#### Scenario: Section switching

- **WHEN** the user clicks a tab
- **THEN** the corresponding screen is shown and its tab is marked current

#### Scenario: The current tab is unmistakable

- **WHEN** a section is current
- **THEN** its tab shows the accent colour on both icon and label and carries
  `aria-current="page"`

#### Scenario: Every tab keeps its label

- **WHEN** the window is at its 360 px minimum width
- **THEN** all five tabs stay visible with their labels and none is reduced to
  an unlabelled icon

### Requirement: Section shortcuts

Keyboard shortcuts SHALL switch between the sections, using the platform's own
modifier: ⌘1–⌘5 on macOS and Ctrl+1–Ctrl+5 on Windows and Linux.

#### Scenario: Shortcut follows the platform

- **WHEN** the shell runs on Windows or Linux
- **THEN** Ctrl+1–Ctrl+5 switch sections and ⌘ does nothing

#### Scenario: Shortcut matches the tab order

- **WHEN** the user presses the shortcut for the third section
- **THEN** the third tab is selected, counting from the left

### Requirement: Settings sections save independently

Each Settings section SHALL have its own control, so saving one section never
submits another. The account fields SHALL save and register from the account's
own button. The codec order SHALL save from its own button, which resubmits the
stored account fields without a password. Sound devices and the language SHALL
apply immediately and carry no save button.

#### Scenario: Saving codecs does not ask for the account

- **WHEN** the user changes the codec order and presses the codecs button
- **THEN** the order is stored and the account registers again, without the
  account fields being resubmitted or a password being required

#### Scenario: No account, no order to save

- **WHEN** no account is configured
- **THEN** the codecs button is disabled and presses nothing

### Requirement: Phone shell header

A header above the content SHALL show the app mark, the registration state, and
the account avatar. The header and the tab bar SHALL hide during call states,
incoming and active, so a call owns the whole window.

#### Scenario: Call interrupts navigation

- **WHEN** an incoming or outgoing call begins
- **THEN** the header and the tab bar hide and the call screen takes the whole
  window
- **AND** when the call ends, both return on the last active section

## MODIFIED Requirements

### Requirement: Layout ranges

One markup set SHALL serve every window size, with sizes and arrangement coming
from one layout rather than from a second one. The window SHALL be resizable
from 360 px to 1920 px wide. Below 520 px the content column SHALL fill the
width. At 520 px and above it SHALL stay 520 px and stay centred, so a wide
window adds page margin rather than longer list rows.

#### Scenario: Compact window

- **WHEN** the window is 360 px wide
- **THEN** the column fills the width and every control stays reachable

#### Scenario: Wide window

- **WHEN** the window is wider than 520 px
- **THEN** the content column stays 520 px and centred

#### Scenario: No horizontal scrolling

- **WHEN** the window is resized across the full range from 360 px to 1920 px
- **THEN** no screen scrolls sideways and no control is pushed out of reach
