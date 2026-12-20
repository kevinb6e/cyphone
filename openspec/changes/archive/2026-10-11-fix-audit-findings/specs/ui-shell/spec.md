# Spec Delta

## ADDED Requirements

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
