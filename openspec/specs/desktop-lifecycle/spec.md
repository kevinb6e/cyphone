# desktop-lifecycle Specification

## Purpose
What happens to the window and the process when the user closes, quits, or is
called while away. The app is a phone first: it stays registered with no window
shown, and it comes back when it is needed.

## Requirements

### Requirement: Quitting terminates

Once the user has asked the app to quit, the app SHALL terminate. The wait for
the audio engine to release its resources SHALL be bounded, and SHALL NOT be
able to hold the app open indefinitely. A request to quit SHALL always be a
way out of the app.

#### Scenario: Engine teardown does not return

- **WHEN** the user quits and the engine's teardown has not returned after the bound
- **THEN** the app exits anyway, and the process is gone

#### Scenario: Quit while the account is unreachable

- **WHEN** the account is failing to register and the user quits
- **THEN** the app terminates within the bound rather than waiting on the registration in flight

#### Scenario: Quit from the tray with no window shown

- **WHEN** the window is hidden and the user picks Quit from the tray
- **THEN** the app terminates, leaving neither a window nor a tray icon behind

### Requirement: Closing the window hides it

Closing the main window SHALL put it away rather than stop the app. The process
SHALL keep running with its account registered, so a call can still arrive
while no window is shown. Closing SHALL NOT be the way to quit.

#### Scenario: Close keeps the phone on

- **WHEN** the user closes the main window
- **THEN** the window is hidden and the process keeps running
- **AND** the account stays registered and can receive a call

#### Scenario: Nothing is left on screen

- **WHEN** the window has been closed
- **THEN** no window is shown and the app is reachable only from the tray

### Requirement: An incoming call brings the window back

A call arriving while the window is hidden SHALL show the window, so that the
call is answerable. This SHALL happen for incoming calls only; other state
changes SHALL NOT pull the window up in front of whatever the user is doing.

#### Scenario: A call arrives while hidden

- **WHEN** an incoming call arrives and the main window is hidden
- **THEN** the window is shown and focused on the incoming-call screen

#### Scenario: Other events do not steal focus

- **WHEN** the window is hidden and a call ends, a notice is raised, or
  registration state changes
- **THEN** the window stays hidden

### Requirement: The tray is the way back

The app SHALL put a tray icon in the desktop's status area whenever one is
available. The icon SHALL offer Show and Quit. Show SHALL bring the window
back; Quit SHALL stop the app.

#### Scenario: Show restores the window

- **WHEN** the window is hidden and the user picks Show from the tray menu
- **THEN** the window is shown and focused

#### Scenario: Quit stops the app

- **WHEN** the user picks Quit from the tray menu
- **THEN** the app unregisters its account and exits

### Requirement: The tray carries the state

The tray icon's tooltip SHALL distinguish registered from not registered, and
ringing from idle, so the state is readable without opening the window.

#### Scenario: State is readable from the tray

- **WHEN** the account is registered and no call is up
- **THEN** the tooltip says so
- **AND** when a call is ringing, the tooltip says that instead

### Requirement: No tray means no hiding

If no tray icon can be created, the app SHALL NOT hide its window on close.
Closing SHALL quit instead. An app that is running with neither a window nor a
tray icon is unreachable, and that SHALL NOT be a state this app can enter.

#### Scenario: A desktop without a tray

- **WHEN** no tray icon can be created
- **THEN** closing the window quits the app rather than hiding it
- **AND** the account is unregistered on the way out
