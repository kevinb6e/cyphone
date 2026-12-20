# Proposal

## Why

An outgoing call that is progressing well and an outgoing call that is going
nowhere sound exactly the same today: silence. The window shows `outgoing
ringing`, but nothing audible happens until the far end answers or the call
fails. The earlier decision (archived `2026-10-11-incoming-call-alert`) was
that ringback is the network's job and the app should add nothing — but that
only holds when the server sends early media. Plenty of SIP servers and PBXs
answer the INVITE with `180 Ringing` and no SDP, so the caller hears nothing
at all while their phone is supposedly ringing. Every other phone the user
owns plays a ringback in that situation; this one does not.

## What Changes

- **A local ringback tone for outgoing calls**, started when the SIP server
  answers our outgoing INVITE with `180 Ringing`, repeated until the call is
  answered, closed, or cancelled, and stopped the instant the call leaves that
  state. This supersedes the "no ring signal for an outgoing call" clause of
  the incoming-call-alert requirement.
- **The tone is the US default ringback**: 440 Hz + 480 Hz, 2 s on, 4 s off —
  the North American cadence, synthesized locally like the DTMF tones, so no
  sound theme or network audio is required.
- **The trigger is the 180 response, not the dial action.** Placing a call
  makes no sound; receiving `180 Ringing` from the SIP server does. A call
  that fails before any 180 (unreachable, refused) stays silent.
- **The tone never sounds over network audio.** If the server answers with
  `183 Session Progress` carrying early media, the network's audio is the
  signal and no local tone is mixed over it; the local tone also stops the
  moment the call's media starts.

### Not in this change

No ringback picker, no per-account or per-contact ringback tones, no
US-vs-local cadence setting. One tone, the US default, everywhere.

No volume control and no reading of the OS do-not-disturb state — same
position as the incoming ring.

No change to what the engine does with the call itself; the engine only has to
*report* the 180 (see Impact).

No mobile shell — there is no mobile target.

## Impact

- `crates/baresip-sys/src/lib.rs` — the owner-thread bevent handler
  (`bevent_handler`, ~L1597, no ringing arm today) gains the outgoing-call
  ringing indication and emits a new `Event::CallRinging { id }`. Which bevent
  baresip v4.11.0 raises for a UAC 180, and whether it also fires on
  183-without-SDP (the bevent carries no status code), is confirmed against
  the pinned tarball in task 1.2 before the arm is written.
- `crates/softphone-core/src/engine.rs` — `EngineEvent::CallRinging { id }`
  beside `CallPlaced`; `phone.rs` tracks "ringing at the far end" per call and
  `StateSnapshot` carries the marker. That changes the `CallState`/`CallDto`
  shape (`CallState::Outgoing` is a unit variant today, `call.rs:21`), which
  ripples to `SnapshotDto`'s serialized JSON, `app/src-tauri/src/model.rs`
  `CallDto`, and the frontend `UiCall` type. If the marker instead rides a new
  `EventDto` variant in `crates/softphone-ffi/src/lib.rs`, the three-file FFI
  contract (`lib.rs` ↔ `apple/Sources/SoftphoneFFI/include/softphone_ffi.h` ↔
  `module.modulemap`) must be updated in the same commit per AGENTS.md.
- Tests: core tests are `fake_engine.rs`-based (`crates/softphone-core/tests/`
  has no live SIP); the FFI boundary test in
  `crates/softphone-ffi/tests/ffi_boundary.rs` drives a stub `ScriptEngine`, so
  it asserts the marker survives into `SnapshotDto`, not a real 180. The
  live 180-before-200 scenario goes in
  `crates/softphone-cli/tests/asterisk_lifecycle.rs` (the Docker/Asterisk
  harness, `--ignored`).
- `app/src-tauri/src/tone.rs` — a ringback synth next to the DTMF/ring code.
  Not the same queue as today's ring: `set_ringing(false)` does
  `queue.clear()` on the one shared queue (tone.rs:236-238), so the ringback
  gets its own queue (or a per-source clear) and its own 6 s repeater thread;
  the two flags stay independent.
- `app/src-tauri/src/host/shell.rs` + `host/tests.rs` — start/stop on the call
  state, mirroring `ring_wanted` (`shell.rs:14`, wired per-snapshot at
  `host/mod.rs:166` via `set_ring`); this also updates the now-superseded
  assertion in `the_ring_follows_the_call_state` (`host/tests.rs:962`,
  "an outgoing call's ringback is the network's") and the `shell.rs:12-13`
  doc comment.
- `apple/Sources/SoftphoneMac/**` — the same tone and trigger when the Swift
  shell is brought to parity, via the FFI surface.
- `openspec/changes/outgoing-call-ringback/specs/call-control` — the delta:
  modifies `Incoming call ring signal`, adds `Outgoing call ringback tone`.
