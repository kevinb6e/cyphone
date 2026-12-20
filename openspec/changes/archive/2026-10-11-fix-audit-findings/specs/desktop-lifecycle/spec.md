# Spec Delta

## ADDED Requirements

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
