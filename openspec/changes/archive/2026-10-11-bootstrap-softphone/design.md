# Design: Rust + baresip + Tauri 2 softphone

## Context

See proposal.md — Why. Greenfield repo. Maintainer is a Rust beginner; every decision below is biased toward "hard to get wrong" over "maximally elegant". The one genuinely risky component is the C FFI layer, so the whole design is shaped around isolating it.

## Goals / Non-Goals

**Goals:**

- Safe-Rust-only application code; all `unsafe` quarantined in `baresip-sys`
- Headless-testable core: account and call logic testable without audio hardware or a SIP server
- macOS-first shipping path, with Windows/Linux reachable by CI configuration rather than rewrites
- An FFI layer small enough (~500 lines) to be reviewed or replaced wholesale

**Non-Goals:**

- No pure-Rust SIP stack (no mature option exists; not our project)
- No swapping-engines abstraction layer beyond the natural crate seam (YAGNI: one engine)
- No auto-updater, crash reporting, or telemetry in v1

## Decisions

### 1. baresip as the SIP/media engine

baresip provides SIP signaling, RTP, ICE/STUN/TURN, TLS/SRTP, WebRTC AEC (echo cancellation), and cross-platform audio modules (CoreAudio, WASAPI, ALSA/PulseAudio). It is BSD-licensed and designed to be embedded as a library.

Alternatives considered: PJSIP (Telephone's engine — equally capable but GPLv2, larger API surface, pjlib thread-registration footgun for FFI, painful Windows build); Linphone SDK (most batteries but AGPLv3, heavyweight); sipsorcery/C# (Windows-only audio device layer, restrictive license rider, no AEC); pure-Rust stacks (parser-only, no media).

### 2. FFI via `bindgen`, quarantined in `baresip-sys`

`baresip-sys` is the only crate containing `unsafe`. It vendored-builds baresip with CMake (`cmake` crate) and exposes a deliberately small safe-ish API surface: init, account add/remove, call place/answer/hangup/mute/hold/DTMF, and a single event callback. `bindgen` generates raw bindings at build time; a thin hand-written layer on top converts C strings/enums to Rust types immediately at the boundary.

Rationale: a ~500-line boundary is auditable and replaceable. Alternatives: binding pjsua-lib (similar size, worse thread model), cxx (C++ only), writing bindings by hand without bindgen (drift risk).

Threading rule: baresip's event loop runs on one dedicated thread owned by `baresip-sys`. All calls into baresip are dispatched to that thread via a channel; all baresip events leave that thread via a channel. No shared mutable state crosses the boundary. This sidesteps the entire class of FFI threading bugs.

### 3. `softphone-core`: safe Rust domain layer

Account and Call as explicit state machines (`enum`-based, transition functions return new state + effects). Engine events feed the state machines; UI intents go through use-case functions (`RegisterAccount`, `PlaceCall`, …). The core depends on `baresip-sys` only behind a minimal internal trait seam used for test fakes — not a public plugin API.

Rationale: mirrors Telephone's proven Domain/UseCases split; unit tests run headless in milliseconds. Alternative: letting the Tauri layer own state (fast start, untestable, rejected).

### 4. Tauri 2 UI, frontend in plain TypeScript

The UI is a thin shell: it renders state streamed from the core via Tauri events and sends user intents via Tauri commands. Plain TypeScript + minimal DOM, no frontend framework (the UI is a dialpad, a form, and a call window — a framework is overhead for this surface).

Rationale: native webview per OS, small binaries, strong community appeal. Alternatives: egui/iced (native Rust UI, immature accessibility), Qt via Rust bindings (heavyweight, licensing friction), Electron (memory footprint).

### 5. Milestone-gated delivery with an FFI spike first

M1 proves bindgen + CMake build + registration + a real audio call against the maintainer's SIP server, from a CLI, before any UI exists. If M1 stalls beyond its budget, the documented fallback is PySide6 + Linphone SDK.

### 6. Engineering practices (see tasks.md §0)

Single source of truth: tasks.md §0 "Working agreements".

## Risks / Trade-offs

- [FFI bugs (lifetimes, audio-thread callbacks) block a Rust-beginner maintainer] → M1 spike first with a hard time budget; single-owner-thread rule (Decision 2); fallback plan documented
- [baresip CMake build fragility across 3 OSes] → pin a baresip release tarball, cache build artifacts in CI, treat Windows build as its own task with time budget
- [macOS signing/notarization friction] → start Apple Developer setup in parallel with M2, not at release time
- [Speakerphone echo on Linux despite AEC module] → document headset recommendation; tune baresip AEC config behind a setting
- [Beginner-friendly code vs idiomatic-Rust pressure from contributors] → CONTRIBUTING states the simplicity rule explicitly

## Open Questions

- Project name and icon (needed by M5 at the latest; placeholder: working title in repo README)
- Whether to ship Homebrew cask / Scoop / AUR packaging in M6 or defer to post-v1
