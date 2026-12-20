# Proposal

## Why

Linux users currently get the Tauri webview shell, which works but carries webview overhead, lacks native desktop integration (notifications, tray, system theming), and feels foreign on GNOME/KDE. The Rust core and FFI boundary are already proven on macOS native — the same pattern applies to Linux with GTK4/libadwaita.

## What Changes

- Add a native **Linux** GTK4/libadwaita shell consuming `softphone-ffi` — the same C ABI the macOS SwiftUI app uses
- Compact Telephone-style window: dial field + call/hangup + recents with tap-to-redial
- Call-controller window: answer/decline, active timer, mute, hold, DTMF, hangup
- Preferences: accounts (save→register, delete) + audio device pickers
- Native desktop integration: `libnotify` notifications, `sip:`/`tel:` URL scheme handler, libappindicator tray, desktop file
- Reuses `softphone-core` + `baresip-sys` unchanged; audio via ALSA/PulseAudio/PipeWire (baresip alsa module already builds)

## Capabilities

### New Capabilities
- `native-linux-ui`: GTK4/libadwaita Linux desktop shell — compact main window, call-controller window, preferences, URL scheme, notifications, tray

### Modified Capabilities
- None (no existing spec behavior changes; the Tauri UI keeps working unchanged against the same core).

## Impact

- New dir: `linux/` — GTK4/libadwaita app consuming `softphone-ffi` via FFI
- Dependencies: GTK4, libadwaita, libnotify, libappindicator (or XDG desktop portal equivalents)
- `softphone-ffi`: no changes — the boundary already exposes the full `Phone` surface
- `baresip-sys`: no changes — ALSA/PulseAudio already build on Linux
- CI: new job for the Linux app build (Ubuntu runner with GTK4 dev packages)
