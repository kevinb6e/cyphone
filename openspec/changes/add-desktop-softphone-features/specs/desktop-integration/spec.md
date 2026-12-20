# Spec Delta

## ADDED Requirements

### Requirement: Global hotkeys

The system SHALL register three shortcuts that work whether or not the window is shown or focused: answer an incoming call, hang up the active call, and show/hide the main window. The defaults are `Ctrl+Alt+A` (answer), `Ctrl+Alt+H` (hang up), and `Ctrl+Alt+S` (show/hide). Answering by shortcut while the window is hidden SHALL show the window on the active call.

#### Scenario: Answer while the window is hidden

- **WHEN** a call rings with the window hidden and the user presses the answer shortcut
- **THEN** the call is answered and the window appears on the active-call screen

#### Scenario: Hang up from anywhere

- **WHEN** a call is active, the window is unfocused, and the user presses the hang-up shortcut
- **THEN** the call ends

#### Scenario: Show and hide the window

- **WHEN** the user presses the show/hide shortcut
- **THEN** a hidden window is shown and focused, and a shown window is hidden

### Requirement: Launch at login

Settings SHALL offer a launch-at-login toggle, off by default, scoped to the current user. While it is on, the app starts when the user logs in; while it is off, it does not. Toggling it takes effect at the next login and is remembered across restarts. The app SHALL start normally in both states, whether or not it was launched at login.

#### Scenario: Enabled, then next login

- **WHEN** the user turns launch at login on, logs out, and logs back in
- **THEN** the app is running after the login completes

#### Scenario: Disabled means no autostart

- **WHEN** the user turns launch at login off and logs in again
- **THEN** the app is not started by the login

#### Scenario: Started at login behaves normally

- **WHEN** the app was started at login and an incoming call arrives
- **THEN** the call is received exactly as when the app was started by hand

### Requirement: A shortcut that cannot be registered

A shortcut that is already taken by another application SHALL leave a visible in-app notice, SHALL NOT stop the app, and SHALL NOT disable the other shortcuts.

#### Scenario: A shortcut already taken

- **WHEN** another application has registered `Ctrl+Alt+A` before the app starts
- **THEN** the user is told the answer shortcut is unavailable, the app keeps running, and the other two shortcuts still work
