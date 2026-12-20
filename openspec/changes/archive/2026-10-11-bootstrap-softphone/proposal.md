# Bootstrap open-source SIP softphone

## Why

Telephone.app is a polished macOS SIP softphone, but the distributed build is paid and closed for modification. We want a free, open-source, cross-platform desktop softphone with the same simplicity, owned by the community. No reverse engineering is needed: Telephone is GPLv3 and its architecture (Domain/UseCases layering over a C SIP engine) informs this design; everything here is written from scratch.

## What Changes

- Create a new desktop softphone application: **Rust core + baresip (BSD C SIP engine, FFI) + Tauri 2 UI**
- SIP account management: one account (server, credentials, UDP/TCP/TLS transport, STUN), register/unregister with live status
- Audio calls: outgoing and incoming, with answer/reject/hangup, mute, hold, DTMF
- macOS integration: Contacts caller-name lookup, `sip:`/`tel:` URL handlers, system notifications, audio device selection
- Packaging and community setup: signed/notarized macOS build, GitHub Releases, CI matrix, README/CONTRIBUTING/CoC, then Windows/Linux ports
- Explicit non-goals for v1: video, chat, presence/BLF, multiple accounts, call transfer, conferencing, mobile

## Capabilities

### New Capabilities

- `sip-account`: SIP account configuration, registration lifecycle, and status reporting (via baresip)
- `call-control`: outgoing/incoming audio call lifecycle — place, answer, reject, hang up, mute, hold, DTMF — with state reporting to the UI
- `desktop-integration`: OS-level integration — contacts lookup, `sip:`/`tel:` URL handling, notifications, audio device selection

### Modified Capabilities

(none — greenfield project)

## Impact

- **New repository structure**: cargo workspace (`softphone-core`, `baresip-sys`), Tauri 2 app shell, CMake-based baresip vendored build
- **Dependencies**: baresip (vendored, static), Rust stable toolchain, Tauri 2 (Node.js for frontend tooling), CMake on all dev machines
- **Risk gate**: milestone M1 (FFI spike) is a go/no-go checkpoint; documented fallback is PySide6 + Linphone SDK if the spike stalls
- **License**: GPLv3 for the application (baresip is BSD, so any license is legally possible; GPLv3 chosen so forks stay open)
