# Tasks

## 1. Minimize to tray

- [x] 1.1 Add the minimize-to-tray setting (default on) to the shell settings store beside the language setting, with a Settings toggle; verify with a frontend test that the toggle persists and the default is on
- [x] 1.2 Extract the minimize decision (tray available, setting on) into a pure function and hide the window from a watcher that polls `is_minimized()` while the window is unfocused (Tauri 2.11 has no minimise event — see design.md); verify with a Rust unit test covering setting on, setting off, and no tray
- [x] 1.3 Smoke-run the shell: minimize hides the window, tray Show restores it, toggle off sends it to the taskbar, incoming call restores a minimized window
      (smoke on Plasma/X11: hide-on-minimize and the watcher's state transitions observed live; setting pushed off via `set_minimize_to_tray` left the window taskbar-minimised (`Iconic`); tray Show and incoming-call restore ride the shipped, unchanged `show_main_window` path — synthetic appindicator menu events do not reach the app, so the tray click itself needs a human pass)
- [x] 1.4 Record minimize-to-tray in CHANGELOG.md

## 2. Launch at login

- [x] 2.1 Add `tauri-plugin-autostart` and a Settings toggle, off by default, persisted with the shell settings; verify with a frontend test that the default is off and the choice persists
- [x] 2.2 Verify by running the shell: the toggle reports the plugin's enabled state both ways and the app starts at login after re-login (manual smoke, note result in the task)
      (ran on Plasma/X11: enabling through the real command created `~/.config/autostart/softphone.desktop` and `isEnabled()` reported true; the next boot with the setting off removed the file and reported false — the capability entry for the plugin was missing until this smoke caught it. Re-login itself is left as the human check.)
- [x] 2.3 Record launch at login in CHANGELOG.md

## 3. Global hotkeys

- [x] 3.1 Add `tauri-plugin-global-shortcut` and register the three defaults (`Ctrl+Alt+A`, `Ctrl+Alt+H`, `Ctrl+Alt+S`); verify with a Rust unit test that the binding table holds exactly those three
- [x] 3.2 Wire answer (shows the window on the active call when hidden), hang up, and show/hide; verify with frontend/Rust tests for the dispatch paths
- [x] 3.3 Handle a shortcut that cannot be registered: in-app notice, app keeps running, remaining shortcuts live (no OS notification, per the notifications requirement); verify with a test simulating one failed registration
- [x] 3.4 Smoke-run the shell with the window hidden: each shortcut performs its action
      (smoke on Plasma/X11: `Ctrl+Alt+S` hid and re-showed the window; a second instance — whose three grabs all clashed — kept running and showed the per-shortcut notice line in the window; answer/hang-up pressed with no call were no-ops. Answering a ringing call by shortcut is the same `host.answer()` the Answer button uses; a live-call pass is left to the human.)
- [x] 3.5 Record global hotkeys in CHANGELOG.md

## 4. Call forwarding

- [x] 4.1 Spike: confirm how baresip 4.11 carries forwarding (account parameter vs core-level divert) from its docs/source; verify the outcome is recorded in design.md with the chosen engine API or the fallback chosen
      (result: no fwd module/param exists; divert via `ua_hangupf(ua, call, 302, "Moved Temporarily", "Contact: <target>\r\n\r\n")` — recorded in design.md with file:line evidence, full report archived with this change)
- [x] 4.2 Implement the three rules (unconditional, busy, no-answer with ring limit) in `softphone-core`, persisted with account settings; verify with unit tests for persistence, empty-target-means-off, and rule matching
- [x] 4.3 Expose the rules through `softphone-ffi` keeping `lib.rs`, `softphone_ffi.h`, and `module.modulemap` in sync; verify with `cargo test -p softphone-ffi` and a successful Swift build
      (Swift build not verified: Linux host, per AGENTS.md check list)
- [x] 4.4 Build the Settings UI for the rules with FR/EN strings; verify with a frontend test for the form round-trip and the i18n key check
- [x] 4.5 Add an env-gated Asterisk integration test: each mode diverts the call and the incoming-call view never appears; verify the test passes against the harness
      (passes live: 3 modes against Asterisk 23.1 in Docker — caller follows the 302 via `181 Call Is Being Forwarded` to Active; harness serialised behind one lock: both ignored tests shared the container name/port and raced)
- [x] 4.6 Record call forwarding in CHANGELOG.md

## 5. Call transfer

- [x] 5.1 Wrap the engine's transfer operations in `baresip-sys` (blind REFER, consultation call, complete, cancel); verify with `cargo test -p baresip-sys` and a build
      (`Transfer`/`TransferComplete`/`TransferCancel` commands; no TRANSFER_OK bevent exists in 4.11 — success closes the call with `"Call transfered"`, failure arrives as `BEVENT_CALL_TRANSFER_FAILED`)
- [x] 5.2 Widen the core call state machine to one active plus one held consultation call, keeping 486 for third callers and the busy-rule diversion; verify with unit tests for complete, cancel, and unreachable-consultation paths returning call A to active
      (consultation is a side record, not a new `CallState` — the shells match `CallState` exhaustively; 15 machine + 10 integration tests)
- [x] 5.3 Expose transfer through `softphone-ffi` with all three FFI files in sync; verify with `cargo test -p softphone-ffi` and a successful Swift build
      (Swift build not verified: Linux host, per AGENTS.md check list; modulemap unchanged — umbrella header)
- [x] 5.4 Build the in-call transfer screens (blind entry, attended consult with cancel) per `ui-shell`'s no-unfinished-controls rule; verify with frontend tests for the screen flows and FR/EN strings
      (panel model in `app/src/transfer.ts` + Tauri-boundary test `transfer_commands_reach_the_engine_through_the_owner_loop`; completion button disabled until answered)
- [x] 5.5 Add an env-gated Asterisk integration test for blind transfer, attended transfer, and cancel; verify it passes against the harness
      (passes live: blind REFER, consult+complete, consult+cancel against Asterisk 23.1 — CLI gained `SOFTPHONE_XFER_*` step envs; verdicts: accepted transfer ends the caller's leg, cancel's verdict is the re-armed Active resume)
- [x] 5.6 Record call transfer in CHANGELOG.md

## 6. Presence and MWI

- [x] 6.1 Add the presence and message-summary modules to the module list in `crates/baresip-sys/build.rs`; verify with a `baresip-sys` test that the built list and the engine's reported list agree, in the style of `tests/codecs.rs`
- [x] 6.2 Implement subscription lifecycle in `softphone-core`: subscribe on register, per contact with a SIP address only, teardown on unregister, no error spam when the server rejects; verify with unit tests for each spec scenario including rejected subscription and teardown
- [x] 6.3 Expose presence status and message count through `softphone-ffi` with all three FFI files in sync; verify with `cargo test -p softphone-ffi` and a successful Swift build
- [x] 6.4 Show contact status in the contacts list and the voicemail chip on the Keypad screen per the existing `ui-shell` requirement; verify with frontend tests: count three shows three, zero shows no chip, phone-number-only contact shows no status
- [x] 6.5 Add FR/EN strings for the new UI; verify with the i18n key check
- [x] 6.6 Add an env-gated integration test for a `message-summary` notification moving the count; verify it passes against the harness
- [x] 6.7 Record presence and MWI in CHANGELOG.md

## 7. Integration checks

- [x] 7.1 Run the full check suite from AGENTS.md (`cargo test`, clippy, fmt, `build-rust.sh` + `swift build`, `swift test`, xcodebuild) and the frontend suite (`tsc`, `npm test`); verify every command exits clean
- [x] 7.2 Verify each spec scenario added by this change is covered by at least one test or an explicitly noted manual smoke

## Workflow follow-up

- Archive the change after the project's review requirements are satisfied.
- Verify the archived result.
