## Why

The Tauri webview UI ships macOS first but cannot reach iOS at all, and even on macOS it cannot match native platform integration: CallKit-style calling, lock-screen/control-center audio, native notifications with actions, Contacts.framework caller-ID, menu-bar presence, and proper App Store / notarized distribution. The Rust core (`softphone-core` + `baresip-sys`) already owns all SIP, account, call, history, contacts, and persistence logic behind a UI-agnostic `Phone` facade — but it has no stable FFI boundary, so today only Tauri commands can consume it. Why now: the v2 UI shell and v2 features (recents, contacts, deep links, notifications) just landed, so the full feature contract is frozen and ready to mirror natively.

## What Changes

- Add `softphone-ffi`: a thin, stable, versioned FFI layer over `softphone-core` exposing the complete `Phone` surface — lifecycle, account management (register/unregister/save/delete with secure password storage), call intents (place/answer/reject/hangup/mute/hold/DTMF), snapshots + event stream, call history, contacts CRUD + caller-ID, audio-device list/select, and persistence. No logic moves — pure boundary; `unsafe` stays quarantined per the repo rule.
- Add a shared Swift package (`SoftphoneCore`) wrapping the generated bindings with an MVVM view-model layer (snapshot in, intents out) consumed by both Apple apps.
- New native **macOS** SwiftUI app in the Telephone.app tradition (compact, minimal, macOS-idiomatic): one compact main window (dial field + Call/Hang-up + recents list with tap-to-redial), a separate small call-controller window (incoming answer/decline with Return/Escape equivalents; active timer, mute, hold, DTMF, hangup), and a standard Preferences window (`Cmd+,`) for accounts (save→register, delete) and audio devices (pickers + unplug fallback). No in-app contacts tab — caller-ID comes from the local SQLite book plus system Contacts enrichment behind permission gating. Plus `sip:`/`tel:` URL-scheme prefill, native notifications (incoming when unfocused, missed), and menu-bar presence.
- New native **iOS** SwiftUI app as a faithful port of the Tauri v2 tab shell to iPhone: same four tabs (Keypad/Recents/Contacts/Settings, the Settings audio section simplified to speaker routing with transport/STUN kept collapsible), same dark call screens as a full-screen modal plus a speaker toggle, same flat Discord styling — plus CallKit (system call UI, lock screen, system Recents), PushKit (background incoming calls), and audio-session interruption handling (GSM/Siri → hold/resume).
- Document the cross-platform reuse matrix: what each platform reuses verbatim (core, audiounit on Apple OSes) vs what needs per-OS work (audio modules, mobile background VoIP, push gateway).

macOS ships first; iOS follows once the shared core + Swift package are proven on macOS.

## Capabilities

### New Capabilities
- `core-ffi`: stable, versioned FFI boundary over `softphone-core` (lifecycle, account, calls, snapshots/events, history, contacts, audio, persistence) consumable from Swift now and Kotlin later.
- `native-macos-ui`: Telephone-style minimal macOS app — compact main window, separate call-controller window, Preferences for accounts/audio, URL schemes, notifications, menu bar.
- `native-ios-ui`: iOS app as a faithful Tauri-v2-tab-shell port (Keypad/Recents/Contacts/simplified-Settings, dark call screens + speaker, same styling) with CallKit/PushKit/audio-session integration.

### Modified Capabilities
- None (no existing spec behavior changes; the Tauri UI keeps working unchanged against the same core).

## Impact

- New crates/dirs: `softphone-ffi` (Rust boundary crate), `apple/` workspace containing the shared Swift package, `native-macos/`, and `native-ios/` Xcode targets.
- `softphone-core`: additive only — expose any accessors the FFI needs (no state-machine or behavior changes); iOS targets added to its build matrix.
- `baresip-sys`: add iOS device + simulator targets to `build.rs`; validate the audiounit module under iOS background-audio rules.
- Dependencies: UniFFI (if the task-1 spike picks it over a hand-rolled C ABI), Xcode 16+, Apple Developer Program membership (required for PushKit, CallKit testing on device, notarization).
- New external system (tracked separately, client side only here): a push gateway that translates SIP INVITEs to APNs VoIP pushes for iOS.
- CI: new jobs for the FFI crate tests and the iOS cross-compile check.
