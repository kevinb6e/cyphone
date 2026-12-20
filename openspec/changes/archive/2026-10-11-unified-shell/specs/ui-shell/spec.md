## ADDED Requirements

### Requirement: Tab-based navigation shell

The app SHALL present a single window that defaults to 340×520 and SHALL
remain usable down to 300×460 and at any larger width up to a full desktop
window. The bottom tab bar SHALL provide access to four tabs — Keypad,
Recents, Contacts, and Settings — and SHALL be present at every width. The
tab bar SHALL hide during call states (incoming and active calls). Keyboard
shortcuts SHALL switch between tabs, using the platform's own modifier: ⌘1–⌘4
on macOS, Ctrl+1–Ctrl+4 on Windows and Linux.

#### Scenario: Tab switching

- **WHEN** the user clicks a tab or presses the platform's tab shortcut
- **THEN** the corresponding screen is shown and the tab is highlighted

#### Scenario: Call interrupts tabs

- **WHEN** an incoming or outgoing call begins
- **THEN** the tab bar hides and the call screen takes the full window
- **AND** when the call ends, the tab bar reappears on the last active tab

#### Scenario: Shortcut follows the platform

- **WHEN** the shell runs on Windows or Linux
- **THEN** Ctrl+1–Ctrl+4 switch tabs, and ⌘ does nothing

## ADDED Requirements

### Requirement: In-call screens

The incoming and active call screens SHALL take the whole window: the header
bar and the tab bar SHALL both be hidden for their duration, and the tab bar
SHALL return on the last active tab when the call ends. Opening the DTMF keypad
during a call SHALL push the control row down rather than replace it, so Mute
and Hold stay reachable and the End button keeps its position. The End button
SHALL be the one control that never moves.

#### Scenario: The call owns the window

- **WHEN** an incoming or active call begins
- **THEN** the header bar and the tab bar are hidden and the call screen fills the window

#### Scenario: The keypad pushes rather than replaces

- **WHEN** the user opens the keypad during an active call
- **THEN** the DTMF pad appears above the control row, Mute and Hold remain visible, and the End button does not move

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

### Requirement: Responsive layout

One markup set SHALL serve every window size, with sizes and arrangement
coming from breakpoints rather than from a second layout. Three ranges SHALL
be supported: a phone range below 520 px, a window range from 520 to 899 px,
and a wide range at 900 px and above. In the wide range, Recents and Contacts
SHALL show a detail pane beside the list instead of stretching the list. The
page SHALL NOT scroll horizontally at any width from 320 px to 1440 px, and
the tab bar SHALL stay reachable at every width.

#### Scenario: Phone width

- **WHEN** the window is narrower than 520 px
- **THEN** the keypad uses larger touch targets, the call button is round, and the dialpad shows letters under the digits

#### Scenario: Wide window

- **WHEN** the window is 900 px or wider
- **THEN** the list keeps its reading width and the selected entry's detail is shown beside it

#### Scenario: No horizontal scrolling

- **WHEN** the window is resized across the full range from 320 px to 1440 px
- **THEN** no screen scrolls sideways and no control is pushed out of reach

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
