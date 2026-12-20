## ADDED Requirements

### Requirement: A sandboxed build with no network

The Linux package SHALL build inside Flathub's builder, which starts with no
network access. Every source the build needs SHALL be declared in the manifest:
the project at an immutable tag, the baresip and libre tarballs with their
checksums, the vendored crates, and the npm packages. The build SHALL NOT run a
Downloader at build time, and it SHALL fail loudly rather than silently fall
back to downloading when a source is missing.

#### Scenario: Building without a network

- **WHEN** the manifest is built with the network blocked
- **THEN** the build completes, taking baresip and libre from the source dirs the
  manifest declares

#### Scenario: A seeded source is the wrong version

- **WHEN** the build is pointed at a source directory that does not name the
  pinned version
- **THEN** the build stops with a message naming the directory and the version

### Requirement: Nothing at run time points into the build tree

Every file the app reads at run time SHALL live under a path that the installed
package owns. The baresip share dir and the shell's ringtone SHALL be resolved
through a documented override, with the build path only as a last resort for a
developer build, and a missing share dir SHALL leave the account config without
lines that reference it.

#### Scenario: A packaged app starts a call

- **WHEN** the flatpak runs and registers an account
- **THEN** the account config names the installed share dir, not a path inside
  the builder's target directory

#### Scenario: The share dir is absent

- **WHEN** no candidate directory holds a ringtone
- **THEN** the account config carries no `audio_path` or `ring_aufile` line, and
  the app still starts

### Requirement: An identity the package owns

The application id SHALL be a reverse-DNS name the project controls, and the
flatpak id, the desktop file name, the metainfo id, the icon names, and the
AppStream launchable SHALL all be that one string. The metainfo SHALL carry a
summary, a description, a content rating, a release entry, and at least one
screenshot, and SHALL validate with `appstreamcli validate`.

#### Scenario: Checking the metadata

- **WHEN** `appstreamcli validate` runs on the metainfo
- **THEN** it passes without errors, and the id matches the desktop file name
  and the launchable

### Requirement: Only the permissions a softphone needs

The sandbox SHALL ask for network, audio, display, the tray's StatusNotifier
name, and the session keyring, and SHALL NOT request filesystem, home, or
device permissions beyond what rendering needs. A missing optional permission
SHALL degrade a feature, not stop the app.

#### Scenario: No tray on a desktop without StatusNotifier

- **WHEN** the session has no StatusNotifier watcher
- **THEN** the app runs with its window and without a tray icon

#### Scenario: The password reaches the keyring

- **WHEN** an account is saved inside the sandbox
- **THEN** the password is written to the session keyring through the secrets
  service, and no file in the app's data dir holds it
