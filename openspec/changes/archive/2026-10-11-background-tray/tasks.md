# Tasks

## 1. The tray exists

- [x] 1.1 Add the `tray-icon` feature to the Tauri dependency and build a tray
      icon in `setup`, with a Show / Quit menu
- [x] 1.2 Record whether the tray was actually created, in app state — the
      close handler needs to know (task 2.2)
- [x] 1.3 Show the window on left-click as well as from the menu

## 2. Close hides, quit quits

- [x] 2.1 `CloseRequested` on the main window hides it instead of closing
- [x] 2.2 Only prevent the close when the tray exists; otherwise let it close
      and take the existing quit path
- [x] 2.3 Confirm `ExitRequested` still unregisters — it is now the only exit

## 3. A call brings it back

- [x] 3.1 On an incoming call, show and focus the window if it is hidden
- [x] 3.2 Confirm nothing else shows it: call end, notices, registration change — **done 2026-10-10**: the emit closure in `host.rs` has one arm that calls `show_main_window`, and it matches `UiEvent::IncomingCall` alone. Not a check that passed, a shape that cannot do otherwise

## 4. The tray carries the state

- [x] 4.1 Set the tooltip from the snapshot the owner thread already emits
- [x] 4.2 Registered / not registered, and ringing / idle

## 5. Verification

- [x] 5.1 `cargo test`, `clippy`, `fmt` — **passed 2026-10-10**: `cargo test -p softphone` 9 passed, `cargo clippy -p softphone --all-targets` clean, `cargo fmt --check` clean. The only warning is in `baresip-sys`'s generated `share_path.rs`, which is not this change
- [ ] 5.2 Manual pass on this machine (needs you: it is your desktop and your PBX): close, confirm the process lives and
      stays registered, call it, confirm the window returns, then Quit and
      confirm the process is gone and the account unregistered
- [ ] 5.3 Suppress the tray and confirm close quits rather than hiding
- [ ] 5.4 `openspec/specs/` gains the capability once this change is archived
