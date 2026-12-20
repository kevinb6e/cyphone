# Tasks

One finding per commit, red before green, in this order: the event has to
exist before anything can hear it, and the tone before anything can play it.

## 1. The engine reports the 180

- [ ] 1.1 **RED.** `crates/softphone-core/tests/` (fake engine,
      `fake_engine.rs`): a `CallRinging` event sets the far-end-ringing marker
      on the snapshot; `CallEstablished`/`CallClosed` clear it. Run, watch it
      fail (no such event or marker today). In
      `crates/softphone-ffi/tests/ffi_boundary.rs` (stub `ScriptEngine`): the
      marker serializes into `SnapshotDto.call` — no real SIP there, so no
      180 is asserted at this boundary.
- [ ] 1.2 **GREEN.** First confirm against the pinned baresip v4.11.0 tarball
      which bevent fires on a UAC `180 Ringing` and whether it also fires on
      `183` without SDP (no status code on the bevent) — record the answer in
      design.md Decision 3. Then `crates/baresip-sys/src/lib.rs`
      `bevent_handler` maps it to a new `Event::CallRinging { id }` carrying
      the tracked call id; `softphone-core` exposes `EngineEvent::CallRinging`
      and the `StateSnapshot` marker (`CallState`/`CallDto` shape change, e.g.
      `Outgoing { ringing: bool }`). If the marker instead rides a new
      `EventDto` variant in `softphone-ffi`, sync the three-file FFI contract
      (`lib.rs` ↔ `softphone_ffi.h` ↔ `module.modulemap`) in the same commit.
- [ ] 1.3 Core marker transitions with the fake engine (true between 180 and
      200, false before and after); the live 180-before-200 case goes in
      `crates/softphone-cli/tests/asterisk_lifecycle.rs` (Docker/Asterisk
      harness, `--ignored`) — `softphone-core/tests/` has no live SIP.

## 2. The tone

- [ ] 2.1 **RED.** `app/src-tauri/src/tone.rs` test: the ringback cycle is
      440 Hz + 480 Hz for 2 s then silence for 4 s at the stream rate, with
      the same fade rules as the keypad sines.
- [ ] 2.2 **GREEN.** `ringback_samples(rate)` rendering one 6 s cycle, and a
      `set_ringback(bool)` on `LocalAudio` with its **own queue and its own
      repeater thread** — today `set_ringing(false)` does `queue.clear()` on
      the single shared queue (tone.rs:236-238), so sharing it would let
      stopping one tone wipe the other's in-flight samples. Test that
      `set_ringing(false)` leaves queued ringback samples intact and vice
      versa.

## 3. The shell wires it

- [ ] 3.1 **RED.** `host/tests.rs`: `ringback_wanted` is true only for an
      outgoing call whose far-end-ringing marker is set — false for a dialing
      call, false for incoming/active/held. Also update
      `the_ring_follows_the_call_state` (`host/tests.rs:962`, whose
      "an outgoing call's ringback is the network's" assertion this change
      supersedes) and the `shell.rs:12-13` doc comment.
- [ ] 3.2 **GREEN.** `host/shell.rs` + `lib.rs`: start/stop the ringback on
      the snapshot exactly like `set_ring` (`host/mod.rs:166`); stop
      immediately on established/closed/hangup; only the incoming ring sounds
      if both would. Ripple the `CallDto` shape through `model.rs` and the
      frontend `UiCall` type. No new user-facing string — `outgoing ringing`
      is the existing visual.

## 4. Parity and bookkeeping

- [ ] 4.1 macOS shell plays the same pattern on the same FFI surface
      (`DTMFPlayer.swift` shape), behind `#if canImport(...)` shields as usual.
- [ ] 4.2 `openspec validate` green; CHANGELOG entry lands with the code
      commit (`feat(call): ringback tone on 180 Ringing, US cadence`), and the
      delta archives into `openspec/specs/call-control`.
