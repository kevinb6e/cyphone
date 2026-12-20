# Design

## Context

See proposal.md (Why). Current state: `softphone-ffi` exposes the full `Phone` surface via a hand-rolled C ABI (owner thread, JSON snapshots, 200 ms poll). The macOS SwiftUI app consumes it via a SwiftPM package. `baresip-sys` already builds baresip on Linux with ALSA/PulseAudio. The Tauri app currently serves Linux via webview. Repo constraints: all `unsafe` quarantined in boundary crates; the maintainer is a Rust beginner, so explicit beats clever.

## Goals / Non-Goals

**Goals:**
- A native Linux GTK4/libadwaita shell consuming `softphone-ffi` — same C ABI, same snapshot-in/intents-out pattern as macOS
- Linux desktop integration: `libnotify` notifications, `sip:`/`tel:` URL scheme, tray indicator, `.desktop` file
- Reuse the core, FFI, and baresip unchanged — zero changes to existing crates

**Non-Goals:**
- Replacing the Tauri app on Linux (it stays as a fallback/alternative)
- Windows native shell (Tauri continues to serve Windows)
- Video, chat, or mobile features
- Flatpak/Snap packaging (can follow later)

## Decisions

### 1. GTK4 + libadwaita, not Qt or GTK3

GTK4 with libadwaita gives modern GNOME integration (header bars, adaptive layout, dark style) with the simplest Rust binding story (`gtk4-rs`). Qt would pull in a massive C++ toolchain and complex build; GTK3 is end-of-life. libadwaita provides the adaptive widgets that make a compact telephone window feel native on GNOME, and it degrades gracefully on other desktops (KDE, XFCE).

**Alternative considered:** Tauri with a Linux-native shell — rejected because the entire point is avoiding webview overhead and gaining native desktop integration.

### 2. Rust GTK bindings (`gtk4-rs`), not C FFI or Python

The Linux shell is written in Rust using `gtk4-rs` and `libadwaita-rs`. This keeps the entire codebase in Rust, reuses the existing `softphone-ffi` crate as-is, and gives compile-time safety over the GTK object model. The FFI boundary is the same C ABI the macOS app uses — no new bindings layer needed.

**Alternative considered:** C with raw GTK — rejected because it would be unmaintainable for a Rust-beginner maintainer and would duplicate the FFI consumption logic already proven in Swift.

### 3. Same FFI consumption pattern as macOS SwiftUI

The Linux app polls `softphone_snapshot()` on a 200 ms `glib::timeout` (matching the proven `PhoneHost` rhythm), dispatches intents via the FFI C ABI, and renders from the JSON snapshot. This is the exact pattern the macOS app uses, so behavior parity is testable and the FFI contract is validated on two independent toolkits.

### 4. Audio via existing baresip ALSA/PulseAudio path

No new audio work — `baresip-sys` already builds baresip with the ALSA module on Linux. PipeWire works through the PulseAudio compatibility layer. The FFI's audio-device listing and selection cover device picker and unplug-fallback.

### 5. Desktop integration via standard XDG mechanisms

- **Notifications:** `libnotify` via the `notify-rust` crate
- **URL scheme:** `.desktop` file with `MimeType=x-scheme-handler/sip;x-scheme-handler/tel;`
- **Tray:** `libappindicator3` (or the XDG StatusNotifier portal fallback)
- **Single-instance:** `gtk4::Application` with a unique application ID handles this natively

### 6. Project structure: `linux/` directory with Cargo.toml

A new `linux/` directory at the repo root containing a Cargo.toml that depends on `softphone-ffi` (path dependency), `gtk4`, `libadwaita`, `notify-rust`, and `libappindicator`. The binary links `libsoftphone_ffi.a` via `build.rs` or `cargo:rustc-link-lib`. No changes to the workspace `Cargo.toml` members list — `linux/` is a standalone crate that references the workspace crates by path.

**Alternative considered:** Adding `linux/` as a workspace member — rejected because it would require GTK4 dev packages on every CI job and every developer machine, even those only building the core or Tauri app.

## Risks / Trade-offs

- [GTK4/libadwaita version fragmentation across distros] → target GTK4 ≥ 4.6 and libadwaita ≥ 1.4; CI builds on Ubuntu 24.04 which has recent enough versions; document the minimum in the README
- [Tray indicator API fragmentation (StatusNotifier vs XDG portal)] → use `libappindicator3` with a graceful fallback to no tray if unavailable; the app is fully functional without it
- [Two Linux apps to maintain (Tauri + native)] → Tauri remains the fallback; the native app is the recommended Linux shell. Identical FFI-level tests keep behavior from drifting.
- [Rust GTK bindings lag upstream GTK] → pin to `gtk4-rs` 0.9.x (stable API); avoid bleeding-edge GTK features

## Migration Plan

Purely additive: new `linux/` directory, no changes to existing crates. The Tauri app continues to serve Linux unchanged. Rollback = remove the `linux/` directory. No data migration: the native app reads the same config dir the Tauri app already uses.

## Open Questions

None blocking. The exact tray indicator approach (libappindicator3 vs pure XDG portal) can be settled during implementation based on what the CI runner supports.
