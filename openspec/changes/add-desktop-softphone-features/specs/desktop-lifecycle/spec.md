# Spec Delta

## ADDED Requirements

### Requirement: Minimize puts the window in the tray

Minimizing the main window SHALL hide it to the tray rather than leave it on the taskbar, controlled by a Settings toggle that is on by default. With the toggle off, minimize behaves as the OS does by default. When no tray icon exists, minimize MUST fall back to the normal taskbar minimize, so the window is never hidden with no way back; on desktops that report no minimize state to the application (some Wayland compositors), the same fallback applies. A window hidden by minimize is restored by the same routes as a window hidden by close: tray Show, the show/hide shortcut, or an incoming call.

#### Scenario: Minimize with the default setting

- **WHEN** the user minimizes the window with the toggle on
- **THEN** the window disappears from the taskbar, the tray icon stays, and tray Show brings the window back

#### Scenario: Toggle off restores taskbar minimize

- **WHEN** the user turns the toggle off and minimizes
- **THEN** the window goes to the taskbar and is restored from there

#### Scenario: No tray, no disappearing window

- **WHEN** no tray icon could be created and the user minimizes
- **THEN** the window goes to the taskbar as usual, never hidden with no route back

#### Scenario: A call finds a minimized window

- **WHEN** the window is minimized to the tray and an incoming call arrives
- **THEN** the window is shown on the incoming-call screen
