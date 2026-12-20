# Design

## Decision 1 — The trigger is the 180 response, surfaced as an engine event

`CallState::Outgoing` alone cannot drive the tone: it covers both "INVITE
sent, no answer yet" and "server said 180", and the requirement is that only
the second one sounds. So the engine gains `EngineEvent::CallRinging { id }`,
emitted when baresip reports the outgoing call received `180 Ringing` from the
SIP server (which bevent baresip v4.11.0 raises for a UAC 180 is confirmed
against the pinned tarball in task 1.2). The phone machine keeps a per-call
"ringing at the far end" marker, set on `CallRinging` and cleared on
`CallEstablished`/`CallClosed`, so the `StateSnapshot` carries it like the
incoming ring's flag; the FFI boundary test asserts the marker survives into
`SnapshotDto`.

## Decision 2 — The tone is the US default ringback, synthesized locally, on its own queue

440 Hz + 480 Hz, 2 s on / 4 s off — the North American ringback cadence,
synthesized in Rust beside the DTMF code in `app/src-tauri/src/tone.rs`, not
loaded from a file and not left to a sound theme. One 6 s cycle (2 s tone,
4 s silence) is rendered once and replayed by its own repeater thread, behind
a second flag (`ringback`) next to `ringing`. Not the ring's shared queue:
`set_ringing(false)` does `queue.clear()` on that one queue (tone.rs:236-238),
so stopping either tone would wipe the other's in-flight samples. Ringback
gets its own queue (or the clear becomes per-source) — same amplitude and
fade rules as the DTMF sines so overlapping tones never clip.

## Decision 3 — Stop on every exit from the ringing state, and never over media

The tone stops on `CallEstablished`, `CallClosed`, and user hangup — the same
signals that stop the incoming ring. It also stops the moment the call's own
media starts, because a `183 Session Progress` with SDP means the network is
already sending ringback audio and mixing the local tone over it would double
the signal. The shell owns start/stop (`ringback_wanted` in
`host/shell.rs`, mirroring `ring_wanted` at shell.rs:14, wired per-snapshot
like `set_ring`), so the tone sounds whether or not the window is shown.

### Task 1.2 finding — pinned against the baresip v4.11.0 tarball (build.rs fetch, verified in `target/.../baresip-4.11.0`)

- A UAC `180 Ringing` **without SDP** fires `BEVENT_CALL_RINGING` — via
  `CALL_EVENT_RINGING` from `sipsess_progr_handler` (src/call.c:2586; the
  emit is at call.c:2642, re-emitted as the bevent in src/ua.c:552-554).
- A `183` **without SDP also fires `BEVENT_CALL_RINGING`**: the handler picks
  RINGING vs PROGRESS by SDP presence, not by status code (call.c:2606-2644 —
  `media` is true only when the 18x body is `application/sdp`/multipart with
  SDP; the `switch (msg->scode)` only sets the internal call state). The bevent
  carries no status code, so 180 and 183-without-SDP are indistinguishable at
  this layer; the spec mandates the tone for 180, and the tone therefore also
  sounds for a 183 without SDP. Accepted deliberately: with no SDP there is
  no early media, so nothing is doubled.
- Any 18x **with SDP** (180 or 183 carrying early media) fires
  `BEVENT_CALL_PROGRESS`, never `BEVENT_CALL_RINGING` — so the local tone never
  starts over early media, and a 180-then-183-with-SDP sequence is stopped by
  mapping `BEVENT_CALL_PROGRESS` to a marker-clearing `CallProgress` event.
- The ringing bevent is **UAC-only**: `sipsess_progr_handler` is registered on
  `sipsess_connect` (call.c:2734), the outgoing-call side; incoming calls use
  `sipsess_accept` (call.c:2520) and never fire it.
- (For contrast, baresip's own `menu` module would play `ringback_aufile` on
  this bevent, modules/menu/menu.c:837-841 — but no `ringback.wav` is shipped,
  which is exactly the silence this change fixes.)

## Decision 4 — The shells play it; the headless CLI only reports it

Tauri shell: the Rust synth above. macOS shell: the same 440+480 / 2 s on /
4 s off pattern through `AVAudioPlayerNode` like `DTMFPlayer.swift`, driven by
the same FFI event, when the Swift shell reaches parity. Headless CLI: the
`CallRinging` event is still emitted (a script can log it), but there is no
output device, so nothing sounds — same position as the incoming ring in
`AudioMode::Headless`.

## Decision 5 — Out of scope, deliberately

No ringback picker, no per-account cadence, no volume control, no OS
silent-mode reading. The spec mandates the tone for `180 Ringing`; whether a
`183` without SDP also raises baresip's ringing indication is confirmed in
task 1.2, not assumed here. No change to call handling itself: the engine
only reports the ringing, the shells render the tone.
