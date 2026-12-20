# Tasks

## 1. Project scaffolding

- [x] 1.1 Create `linux/` directory with `Cargo.toml` depending on `softphone-ffi` (path), `gtk4`, `libadwaita`, `notify-rust`, `ksni`; verify `cargo build` in `linux/` links against `softphone-ffi`
- [x] 1.2 No `build.rs` needed: the path dependency links the `softphone-ffi` rlib directly in-process (safe-Rust `PhoneHandle`, no staticlib staging, no `unsafe`); verify FFI linkage via `cargo build`
- [x] 1.3 Create `linux/src/main.rs` with a minimal `gtk4::Application` that initializes and shows an empty window; verify the app launches and displays a window

## 2. Main window + FFI consumption

- [x] 2.1 Implement FFI initialization (`softphone_init`) on app start and shutdown (`softphone_shutdown`) on app exit; verify init/shutdown round-trip with no leaks
- [x] 2.2 Implement 200 ms snapshot polling via `glib::timeout_add` and render account state + registration status in the main window; verify the UI reflects registering→registered transitions
- [x] 2.3 Build the dial field + Call/Hang-up button with enablement based on registration state; verify dialing places a call through the FFI and the button toggles to Hang-up
- [x] 2.4 Build the recents list (day-grouped, direction icons, duration, tap-to-redial); verify recents populate after a call ends and clicking an entry pre-fills the dial field

## 3. Call-controller window

- [x] 3.1 Implement call-controller window that auto-opens on ring/dial and closes on call end; verify it opens for incoming and outgoing calls
- [x] 3.2 Build incoming-call UI (answer/decline with keyboard equivalents); verify answer transitions to active-call UI and decline returns to idle
- [x] 3.3 Build active-call UI (timer, mute toggle, hold/resume, DTMF keypad, hangup); verify each control sends the correct FFI intent and the timer updates each second

## 4. Preferences window

- [x] 4.1 Build Accounts pane (server, username, password, display name, transport, STUN; save→register; delete); verify save→register→registered flow and password stored in platform secure store
- [x] 4.2 Build Audio pane (input/output device pickers with unplug-fallback notice); verify device selection persists and unplug triggers fallback notice

## 5. Desktop integration

- [x] 5.1 Implement `sip:`/`tel:` URL scheme handling via `.desktop` file and `gtk4::Application` command-line handling; verify opening a `sip:` link focuses the app and pre-fills the dial field
- [x] 5.2 Implement `libnotify` notifications for incoming (when unfocused) and missed calls; verify notifications appear with caller identification
- [x] 5.3 Implement tray indicator (libappindicator3 or XDG portal fallback) showing registration state; verify tray icon reflects registered/unregistered state
- [x] 5.4 Add `.desktop` file with `MimeType=x-scheme-handler/sip;x-scheme-handler/tel;` and install instructions; verify the file passes `desktop-file-validate`

## 6. CI + verification

- [x] 6.1 Add GitHub Actions job for Linux native build (Ubuntu runner with GTK4/libadwaita dev packages); verify CI builds the `linux/` crate cleanly
- [ ] 6.2 End-to-end test: register, place/receive calls, hold/mute/DTMF, recents populated, caller-ID, device fallback, `sip:` link prefill, notifications; verify manually against the native-linux-ui spec scenarios
- [ ] 6.3 Parity check: same account used alternately from the Tauri app and the native Linux app shows identical recents, contacts, and settings; verify by inspection
