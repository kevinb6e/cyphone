## Purpose

Provides a native iOS softphone as a faithful port of the Tauri v2 tab shell to iPhone — same tabs, same call screens, same styling — with the iOS-mandated platform integration (CallKit, PushKit, audio session) a port alone cannot deliver.

## ADDED Requirements

### Requirement: iOS tab shell at Tauri v2 parity

The system SHALL provide a native iOS SwiftUI app with the same four tabs as the Tauri app, in the same order: Keypad (dial field, dial pad, call button with the same enablement rule, Enter-to-call equivalent, hint text by registration state), Recents (day-grouped history with direction icons, duration, tap-to-redial, live refresh on call-logged), Contacts (list with favorites, search, add/edit/delete form, caller-ID on incoming calls and recents), and Settings (account form with save→register and delete, profile card; audio section simplified to speaker routing with transport/STUN kept in a collapsible section). Styling SHALL use the same flat tokens (accent `#5865f2`, call `#23a55a`, danger `#da373c`, light `#f2f3f5` / dark `#313338`).

#### Scenario: Foreground call flow on iPhone

- **WHEN** the user places and ends a call in the foreground on a device
- **THEN** the full flow (dial, establish, timer, mute/hold/DTMF, hangup) works with two-way audio

#### Scenario: Recents and contacts at parity

- **WHEN** calls end and contacts change on the iOS app
- **THEN** recents populate with correct directions/durations and caller-ID resolves, identically to the Tauri app

### Requirement: iOS dark call screens with speaker

The system SHALL present dark full-screen modal call screens (not a separate window): incoming with answer/decline, active with timer, mute, hold, DTMF keypad, speaker toggle, and hangup.

#### Scenario: Speaker toggle mid-call

- **WHEN** the user toggles speaker during an active call
- **THEN** audio routes to the speaker without dropping the call

### Requirement: iOS CallKit integration

The iOS app SHALL integrate CallKit so calls appear in the system call UI, on the lock screen, and in the system Recents, and so answer/decline actions from the system UI drive the shared core. Call state changes SHALL be reported to CallKit so the system UI always reflects reality (including failed and remotely ended calls).

#### Scenario: Answer from the lock screen

- **WHEN** an incoming call is presented by CallKit on the lock screen and the user answers
- **THEN** the call connects with two-way audio and the in-app call screen agrees with the system UI

#### Scenario: Outgoing call in system Recents

- **WHEN** the user places an outgoing call
- **THEN** the call appears in the iOS system Recents with the destination

### Requirement: iOS background incoming calls via PushKit

The iOS app SHALL register for VoIP pushes, report the device token to the push gateway, and present pushes through CallKit. When no gateway is configured the app SHALL degrade to foreground-only incoming calls without crashing or spamming errors. The push gateway itself is out of scope for this change; the client contract (token upload, push payload → CallKit presentation) SHALL be documented.

#### Scenario: Incoming call on locked phone

- **WHEN** a VoIP push for an incoming call arrives while the phone is locked
- **THEN** the system call screen appears and answering connects two-way audio

#### Scenario: Push arrives with core not registered

- **WHEN** a VoIP push arrives while the core is unregistered
- **THEN** the app re-registers and answers within the CallKit answer timeout, or reports the call as failed to CallKit

### Requirement: iOS audio-session and interruption handling

The iOS app SHALL configure the audio session for VoIP, activate it in step with CallKit, and handle interruptions (GSM calls, Siri, alarms) by holding or muting the SIP call gracefully and restoring (or leaving held, user-confirmable) when the interruption ends. Route changes (headset, Bluetooth, speaker) SHALL rebind audio without dropping the call.

#### Scenario: GSM call interrupts a SIP call

- **WHEN** a GSM call interrupts an active SIP call
- **THEN** the SIP call is held and resumes (or stays held, user-confirmable) when the interruption ends

#### Scenario: Bluetooth headset connected mid-call

- **WHEN** a Bluetooth headset connects during an active call
- **THEN** audio routes to the headset without dropping the call
