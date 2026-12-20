## Purpose

Exposes the complete softphone core (SIP account, calls, history, contacts, audio, persistence) to non-Rust UI toolkits through one stable, versioned foreign-function boundary, starting with Swift on Apple platforms.

## ADDED Requirements

### Requirement: Stable versioned FFI boundary

The system SHALL expose a stable FFI boundary over `softphone-core` covering: library init/shutdown, account management, call intents, state snapshots and event stream, call-history queries, contacts CRUD and caller-ID lookup, audio-device listing and selection, and persisted settings. The boundary SHALL carry an explicit version; breaking changes bump the major version, and additive changes bump the minor version. The public surface SHALL be memory-safe by construction — no consumer handles raw pointers without an owning wrapper.

#### Scenario: Swift client drives a full call

- **WHEN** a Swift client inits the library, registers an account, places a call, and hangs up
- **THEN** every operation returns a typed result, state changes arrive as events, and no memory leaks or crashes occur across the boundary

#### Scenario: Strings and nullability across the boundary

- **WHEN** the core returns optional strings (peer, contact name, error reason)
- **THEN** null and empty are distinguished per the documented contract and all returned strings are valid UTF-8

### Requirement: Account management via FFI

The boundary SHALL expose the full account lifecycle: query current settings, save settings (server, username, password, display name, transport, STUN), delete the account, register, and unregister. Passwords SHALL be stored in the platform's secure credential store, never in plaintext files, and SHALL never appear in snapshots or events. Registration state (unregistered, registering, registered, failed with reason) SHALL be observable through snapshots, and automatic retry after a network failure SHALL be surfaced as state, not hidden.

#### Scenario: Save account and register

- **WHEN** the client saves valid account settings with a password
- **THEN** the password lands in the platform secure store, registration starts, and the snapshot stream reports registering then registered

#### Scenario: Auth failure surfaces reason

- **WHEN** the server rejects registration with an authentication error
- **THEN** the snapshot reports failed with the authentication reason and no automatic retry is armed

### Requirement: Call intents via FFI

The boundary SHALL expose call intents: place call (accepting SIP URIs, bare numbers, `tel:` destinations, and feature codes, resolved exactly as the core resolves them), answer, reject, hangup, toggle mute, toggle hold, and send DTMF. Every intent SHALL return a typed success or typed error. Core call rules SHALL be enforced identically for FFI clients: mute and DTMF apply only while active, hold toggles active/held, and a second incoming call during an active call is busy-rejected.

#### Scenario: Dialpad number routes through the registered server

- **WHEN** the client places a call to a bare number while registered
- **THEN** the core dials the number through the registered account's server, identically to the Tauri UI

#### Scenario: Rejected intent returns typed error

- **WHEN** the client sends DTMF while no call is active
- **THEN** the intent returns a typed not-possible error and core state is unchanged

### Requirement: Snapshots and event stream

The boundary SHALL expose a queryable state snapshot (account state, call state with peer, mute flag, whether an account exists) and a stream of typed events (snapshot changes, incoming call, call ended, call logged, transient notices). Event delivery SHALL preserve order, SHALL NOT drop events under load, and SHALL NOT block the core's owner thread when a consumer is slow.

#### Scenario: Full call surfaces every transition

- **WHEN** a call is placed, established, held, resumed, and hung up
- **THEN** the event stream carries each state change in order and the final snapshot query agrees with the last event

#### Scenario: Call-logged event after a call ends

- **WHEN** any call ends
- **THEN** a call-logged event is emitted so the client can refresh its recents view

### Requirement: History and contacts via FFI

The boundary SHALL expose: recent calls (newest first, with peer, direction, start time, duration, and denormalized contact name), contacts list/search/add/update/delete, and caller-ID lookup by number. History logging (direction classification, UTC timestamps, missed calls carrying no duration, the 100-entry cap) SHALL remain entirely core-side so every client shows identical recents.

#### Scenario: Contact added via FFI appears in caller-ID

- **WHEN** the client adds a contact and a call then arrives from that contact's number
- **THEN** the history row and caller-ID lookup resolve the contact's name

### Requirement: Audio devices via FFI

The boundary SHALL expose listing input/output audio devices and selecting the preferred devices. Selection SHALL take effect for subsequent calls and, where the platform allows, rebind live audio; a selected device that disappears SHALL fall back to the OS default rather than failing the call.

#### Scenario: Selected device unplugged mid-call

- **WHEN** the selected input device is unplugged during a call
- **THEN** audio falls back to the OS default device and the client is notified via a notice event

### Requirement: Persistence parity across clients

The boundary SHALL reuse the core's persistence so account settings, history, and contacts behave identically regardless of client. On desktop-class platforms the native app SHALL share the core's existing config location; on iOS the equivalent app-container location SHALL be used. A user switching between the Tauri app and the native macOS app SHALL see the same account, recents, and contacts.

#### Scenario: Shared data between desktop clients

- **WHEN** a user adds a contact in the native macOS app and later opens the Tauri app
- **THEN** the contact and the full call history are present

### Requirement: Memory and threading contract

Objects crossing the boundary SHALL have explicit ownership (create/destroy pairs or reference-counted handles). Callbacks SHALL arrive on a documented, serialized thread; the core SHALL never block a foreign UI thread and a foreign callback SHALL never run on the core's audio path. All `unsafe` code SHALL stay inside the boundary implementation crate.

#### Scenario: Event callback under load

- **WHEN** network events arrive rapidly during an active call
- **THEN** callbacks are serialized, none is dropped, and neither the UI thread nor the audio thread is blocked
