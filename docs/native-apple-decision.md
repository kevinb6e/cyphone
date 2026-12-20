# Decision: native Apple apps (SwiftUI macOS + iOS) over the shared Rust core

Status: accepted. Plan: `openspec/changes/native-apple-clients/`.

## Why native

The Tauri webview ships macOS first but cannot reach iOS and cannot match
platform integration on macOS: system call UI, menu-bar presence, Contacts
(with permission gating), native notifications, `sip:`/`tel:` URL schemes.
SwiftUI gives both Apple apps from one UI paradigm (macOS tab shell at v2
parity; iPhone-adapted shell) while all SIP/call/history logic stays in Rust.

iOS specifics: the OS suspends background sockets, so production incoming
calls go server-push → PushKit → CallKit → (re)register + answer. The app
ships the client side (push registration, CallKit provider, audio-session
handling); the push gateway is a separate server component. Without it the
app degrades to foreground-only. Needs an Apple Developer account.

## Rust reuse, per crate

- `softphone-core` (safe Rust, no `unsafe`): reuses **verbatim**. The
  `Phone` facade already exposes everything a UI needs — lifecycle
  (`new`, `with_db`, `start`/`stop`), account (`register_account`,
  `unregister`), call intents (`place_call`, `answer`, `reject`,
  `hangup`, `toggle_mute`, `toggle_hold`, `send_dtmf`), snapshots +
  `PhoneEvent` stream, history (`recent_calls`), contacts
  (`list/search/add/update/delete_contact`, `contact_name` for
  caller-ID). Additive accessors only; no state-machine changes.
  Validate on Apple targets: `rusqlite` bundled C build, `keyring` vs
  native Keychain, `dirs` sandbox mapping.
- `baresip-sys` (all `unsafe` lives here): reuses **verbatim on macOS**
  (audiounit path + CoreAudio device enumeration already ship). iOS
  needs validation: cross-compile for device/simulator, audiounit under
  the background-audio entitlement, single-owner-thread rule unchanged.
  `build.rs` already selects per OS (`wasapi` / `alsa;pulse` /
  `audiounit`); Android (`OpenSL`/`AAudio` + NDK) is documented-only,
  no code in this change.
- `app/src-tauri`: **pattern reuse, not code**. Its commands are the
  reference mapping (`snapshot in, intents out`) the Swift view-model
  mirrors. Tauri stays the Windows/Linux path; behavior stays identical
  because both UIs render core snapshots.
- `softphone-cli`: **precedent** — the headless consumer proving the
  core works without a UI. The Swift FFI tests play the same role.
- `persistence` + `db`: reuse verbatim (`account.json` split storage,
  `softphone.db` WAL next to it); on iOS the config dir maps to the app
  sandbox and the password goes to the Keychain (via `keyring` if it
  supports iOS, else a Swift Keychain call — spike decides).

## FFI layer

New `softphone-ffi` crate between core and Swift: library
init/shutdown, `Phone` lifecycle, account/call intents with typed
errors, snapshot query + event stream, history/contacts, audio devices.
No logic moves — pure boundary. Surface is the `Phone`-level facade,
never the `CallMachine`/`AccountRegistration` internals. The boundary
is versioned (major bump on breakage); objects crossing it have explicit
ownership; callbacks are serialized on a documented thread and never
block the UI thread; `unsafe` stays inside the boundary crate next to
`baresip-sys`, preserving the repo's quarantine rule. UniFFI is the
default (generated Swift + future Kotlin bindings from one IDL);
task 1.1 spikes it against hand-rolled C ABI on event-stream ergonomics
and records the winner, with the 200 ms poll loop as fallback.
