# platform-targets Specification

## Purpose
Which platform families this project ships a shell for, and which of its
earlier shells were retired and why.

## Requirements

### Requirement: One shell per platform family

Each platform SHALL have exactly one shell. Windows and Linux SHALL ship the
Tauri shell in `app/`; macOS and iOS SHALL ship the native SwiftUI app in
`apple/`. No platform SHALL carry two competing UI implementations, and no
shell SHALL hold logic that belongs in `softphone-core` or `softphone-ffi`,
which remain the single source of behaviour for every shell.

#### Scenario: Linux release

- **WHEN** the Linux build is produced
- **THEN** it is the Tauri shell, and no second Linux UI is built or maintained

#### Scenario: Apple release

- **WHEN** the macOS or iOS build is produced
- **THEN** it is the native SwiftUI app, and the Tauri shell is not shipped on that platform

#### Scenario: A feature is added

- **WHEN** behaviour changes in the core
- **THEN** it reaches every shell through `softphone-ffi`, and each shell wires the interface for it rather than reimplementing the behaviour

### Requirement: Retired shells

A shell SHALL be deleted from the repository — source, workspace membership,
CI job and documentation — once its replacement has been shown to build and
run on the platform it served. Until that proof exists, the retired shell is
kept, not removed.

#### Scenario: Removing a shell

- **WHEN** a shell is retired
- **THEN** the replacement has been built and run on that platform first
- **AND** the workspace, CI and docs no longer reference the removed shell

### Requirement: Mobile

Android SHALL be started only from a spike that produces a build running on a
device or emulator; the outcome of that spike SHALL be recorded before any
Android interface work begins. iOS SHALL NOT be built from the Tauri shell,
because background calling there requires CallKit and PushKit, which the
native Apple shell owns.

#### Scenario: Android spike

- **WHEN** the Android spike is attempted
- **THEN** its result is recorded in the change, and Android interface work follows only from a build that runs

#### Scenario: An iOS background call

- **WHEN** a call arrives while the iOS app is not in the foreground
- **THEN** it is delivered through the native Apple shell, not through a Tauri build
