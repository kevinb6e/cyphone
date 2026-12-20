# Tasks

## 0. Working agreements (apply to every task below)

- TDD per task where automatable: RED (write the failing test, run `cargo test`, confirm it fails for the right reason) → GREEN (minimal code to pass) → REFACTOR (clean up while green). Tasks verified manually (audio by ear in 2.3/2.4, UI flows against a real call in 4.3/4.4, device/permission checks in §5, Gatekeeper install in 6.2) are exempt from RED; manual verification complements automated tests, never replaces them. `cargo test`, `cargo clippy --workspace --all-targets -- -D warnings`, and `cargo fmt --check` must be clean before marking any task done.
- Subagent review gate: after each milestone (§1–§7; §1 reviewed retroactively before M1 started), dispatch a code-reviewer subagent on the milestone diff. Critical findings block the next milestone; Important findings are fixed before the next milestone starts; Minor findings are recorded as checkboxes under `## Review findings` at the end of this file.

## 1. Repository & build scaffolding

- [x] 1.1 Create cargo workspace (`softphone-core`, `baresip-sys`) and verify `cargo build` succeeds on an empty skeleton
- [x] 1.2 Add baresip as a pinned release tarball + CMake build in `baresip-sys/build.rs` (via `cmake` crate) and verify `cargo build` produces a linked static lib on macOS
- [x] 1.3 Generate `bindgen` bindings for baresip's public headers and verify the bindings compile
- [x] 1.4 Add `.gitignore` (target/, node_modules/, dist/), README, LICENSE (GPLv3), CONTRIBUTING, CODE_OF_CONDUCT and verify repo passes a fresh-clone build

## 2. M1 — FFI spike (go/no-go gate)

- [x] 2.1 Implement the single-owner-thread wrapper in `baresip-sys` (baresip event loop on one thread; commands in / events out via channels) and verify with a unit test that init/shutdown round-trips without crash
- [x] 2.2 Expose safe functions: account add/remove, call place/answer/hangup and verify against the real SIP server from a Rust CLI binary that registration reaches `registered`
- [x] 2.3 Place a real audio call from the CLI to a test number and verify two-way audio by ear
- [x] 2.4 Receive an incoming call in the CLI, answer it, verify two-way audio by ear
- [x] 2.5 Go/no-go review: if 2.1–2.4 took over 2 weeks or are blocked by FFI bugs, document findings and switch to the PySide6+Linphone fallback (design.md Decision 5)

## 3. M2 — `softphone-core` domain layer

- [x] 3.1 Implement Account registration state machine (`unregistered`/`registering`/`registered`/`failed`) per sip-account spec and verify with unit tests covering all transitions incl. auth-failure vs network-failure retry
- [x] 3.2 Implement Call state machine (idle/outgoing/incoming/active/held/ended) per call-control spec and verify with unit tests for every scenario in the spec
- [x] 3.3 Wire core to `baresip-sys` behind the internal trait seam; verify with an integration test using two local accounts through Asterisk in Docker that a full call lifecycle passes headlessly
- [x] 3.4 Persist account config (JSON in app config dir) with password in the OS credential store (`keyring` crate) and verify password never appears in the config file
- [x] 3.5 Enable ICE/STUN: load the `ice`/`stun` modules in `baresip-sys`'s config when the account sets `stun_server` (today `medianat=ice` warns "medianat not found" because the modules aren't loaded) and verify against a server behind NAT that the call's SDP carries ICE candidates

## 4. M3 — Tauri UI

- [x] 4.1 Scaffold Tauri 2 app with plain TypeScript frontend and verify window opens showing core state streamed via Tauri events
- [x] 4.2 Build account setup form (server/username/password/transport/STUN) and verify saving triggers registration and state is displayed per sip-account spec
- [x] 4.3 Build dialpad + outgoing call flow and verify placing a call to a real number from the UI works end-to-end
- [x] 4.4 Build incoming-call view (answer/reject) and call window (timer, mute, hold, DTMF pad, hang up) and verify all in-call controls against a real call

## 5. M4 — Desktop integration (macOS)

- [ ] 5.1 Contacts lookup via macOS Contacts with permission handling and verify known caller shows name, denied permission degrades gracefully
- [x] 5.2 Register `sip:`/`tel:` URL schemes and verify clicking a `sip:` link in a browser prefills the dialpad
- [x] 5.3 Native notifications for incoming/missed calls and verify notification appears while app unfocused
- [x] 5.4 Audio device picker with persistence and default-device fallback and verify unplugging the selected device mid-call continues audio on the default device

## 6. M5 — macOS release

- [ ] 6.1 GitHub Actions macOS build (with cached baresip artifacts) and verify CI produces a `.dmg` on every tag
- [ ] 6.2 Code signing + notarization and verify a fresh Mac without dev tools installs and runs the `.dmg` without Gatekeeper warnings
- [ ] 6.3 Choose final project name/icon, write README (install, screenshots, build instructions), tag v0.1.0 and verify GitHub Release is published with assets

## 7. M6 — Windows & Linux ports

- [ ] 7.1 baresip CMake build on Windows (MSVC) and verify the M2 integration test passes on Windows CI
- [ ] 7.2 baresip CMake build on Linux (ALSA/PulseAudio modules) and verify the M2 integration test passes on Linux CI
- [ ] 7.3 Windows/Linux credential store + notification + URL-scheme integration and verify per-scenario behavior matches desktop-integration spec
- [ ] 7.4 Platform packaging (NSIS installer, AppImage or deb) and verify v0.2.0 release ships all three OS assets

## Review findings (§1 review; Critical/Important fixed before 2.1)

- [x] 2.1: document the public API on the safe wrapper (bindings ship with `generate_comments(false)`)
- [x] 2.2: add `baresip-sys` dependency to `softphone-core`; touch up README layout with the CLI binary
- [ ] Later: extend `.gitignore` with IDE/`*.orig` noise when it bites

## Review findings (M2 milestone; Critical/Important fixed before M3)

Fixed during the gate:
- [x] M2/C1: network-failure retry was dead end-to-end (Phone dropped `RegEffect::RetryAfter`) — route machine effects through `apply_reg_effects`; regression test arms retry + re-registers
- [x] M2/C2: locally-initiated hangup echoed `CallClosed` and corrupted a fast redial — wrapper suppresses the synchronous echo; wrapper test `local_hangup_emits_no_close_echo`
- [x] M2/I1: CLI never-established dial looped forever in headless mode — added dial deadline + finish on any dialed `CallEnded`
- [x] M2/I2: real-keychain ignored test used the production service/user and could clobber a live credential — isolated service + Drop cleanup
- [x] M2/I3: edit-account save while `Registering` was silently lost — Phone unregisters first when the config changed; identical resave is a no-op
- [x] M2/classify: `classify_reg_failure` substring-matched 401/403 — now matches the leading SIP status code
- [x] M2/DTMF: pinned `dtmfmode=rtp_event` in the account line so RFC 4733 can't silently fall back to SIP INFO
- [x] M2/IT: docker integration test leaked inherited `SOFTPHONE_*` env — hermetic `spawn_phone` clears them

Recorded for later:
- [ ] M2/minor: duplicate `clean()` input-screening in core config vs baresip-sys account_line (no shared validator)
- [ ] M2/minor: `save_account` writes JSON before keychain — keychain failure leaves a half-state file; superseded-username keychain entries are orphaned on username edit
- [ ] M2/minor: wrapper unit tests default to `AudioMode::Native`, opening real audio on CI — default to headless except where the audio device matters

## Review findings (M3 milestone; Critical/Important fixed before M4)

No Critical findings. One Important fixed before M4:
- [x] M3/Imp1: host owner-loop unit test read the developer's real config dir + OS keychain and failed once the app had run — the loop now takes injected `dir`/credential-store args; tests seed a temp dir + in-memory store, incl. a persisted-account-auto-registers-on-start regression test
- [x] M3/Min1: DTMF pad was offered on hold and keyboard DTMF fired while outgoing — UI now gates mute/DTMF on `Active` per the core machine contract (hold toggle stays active↔held)
- [x] M3/Min2: username rename orphaned the old keychain entry — the app save flow deletes the superseded entry (supersedes the M2/minor core finding for the UI path)
- [x] M3/notification: OS-native incoming/missed-call notifications are desktop-integration scope — implemented under 5.3 (tracking checkbox)
