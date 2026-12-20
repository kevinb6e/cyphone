# Proposal

## Status

Built and tested, shipped switched off. Call transfer, call forwarding,
contact presence and message-waiting are gated on the `unproven` cargo feature
(`crates/softphone-core/src/features.rs`) and hidden in the shell
(`app/src/features.ts`): none of them has been run against a real PBX yet, so
no shipped build sends a REFER, a forwarding rule, a presence SUBSCRIBE or
loads the engine's message-summary module. The Asterisk harness and a live PBX
run are what turn them on.

## Why

The desktop shell is missing the everyday softphone features users expect: launch at login, global hotkeys that work while the window sits in the tray, call transfer and forwarding, presence and voicemail-waiting state from the server, and a minimize that gets out of the way. Five gaps found in the desktop audit, all user-visible.

## What Changes

- Launch-at-login setting (default off) in the Tauri shell, toggled from Settings.
- Global hotkeys for answer, hang up, and show/hide window, effective while the window is hidden or unfocused.
- Blind and attended transfer of the active call from the in-call screen.
- Call forwarding rules (unconditional, busy, no-answer) configured in Settings and applied to the account.
- Presence: subscribe to the status of contacts and show it in the contacts list.
- Voicemail waiting (MWI): core receives the account's `message-summary` notifications and exposes the count (the Keypad chip that displays it is already specced in `ui-shell`).
- Minimize hides the window to the tray instead of the taskbar. A Settings toggle controls it, default on.
- No chat: unchanged v1 scope (`openspec/config.yaml`).

## Capabilities

### New Capabilities

- `call-transfer`: blind and attended transfer of the active call, including the held consultation call and failure handling.
- `call-forwarding`: user-configured forwarding rules (unconditional, busy, no-answer) carried to the engine account.
- `presence-mwi`: core-side event subscriptions and state for contact presence and message-waiting indications.

### Modified Capabilities

- `desktop-integration`: adds requirements for launch at login and global hotkeys.
- `desktop-lifecycle`: adds a requirement for minimize-to-tray, controlled by a setting.
- `call-control`: the single-active-call requirement is amended to permit one held consultation call during attended transfer.

## Impact

- Core: `crates/baresip-sys` (engine hooks for transfer, forward URI, presence/MWI NOTIFY), `crates/softphone-core` (state and use cases), `crates/softphone-ffi` (new API surface for both shells).
- Tauri shell `app/`: Settings additions (autostart, minimize toggle, forwarding rules), in-call transfer controls, contacts presence display, hotkey and autostart plugins.
- Dependencies: `tauri-plugin-global-shortcut`, `tauri-plugin-autostart` (or equivalent OS calls).
- Scope note: shell-side features (autostart, hotkeys, minimize) land in the Tauri shell (`app/`), which ships Windows and Linux per `platform-targets`. The macOS SwiftUI shell (`apple/`) wires the core-side features (transfer, forwarding, presence, MWI) in a follow-up; its own hotkey/autostart/tray parity is a separate change.
- `call-control` change: during attended transfer the app holds call A while consulting call B. Second incoming calls stay rejected with 486.
