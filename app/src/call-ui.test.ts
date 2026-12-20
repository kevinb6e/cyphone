import { test } from "node:test";
import assert from "node:assert/strict";

import { api } from "./api.ts";
import {
  adoptIncomingCall,
  callScreenState,
  endText,
  focusedCall,
  pruneCallScreenStates,
  reconcileFocusedCallId,
  sendDtmfKey,
  syncCallTimers,
  timerStart,
  type CallScreenState,
} from "./call-ui.ts";
import { errText } from "./notice.ts";
import type { CallDto, CallDtoState } from "./types.ts";

// The reported bug: the in-call clock kept the first call's start, so every
// later call showed the running total instead of its own duration.

test("the clock starts when the call becomes active", () => {
  assert.equal(timerStart(null, "active", 1_000), 1_000);
});

test("re-rendering during a call does not restart the clock", () => {
  assert.equal(timerStart(1_000, "active", 5_000), 1_000);
});

test("a call that ends clears the start", () => {
  // `ended` is the state every call leaves through, and the one the call
  // screen never renders. Miss it and the start outlives the call.
  assert.equal(timerStart(1_000, "ended", 9_000), null);
});

test("the next call starts from zero, not from the last call's start", () => {
  const first = timerStart(null, "active", 1_000);
  const afterEnd = timerStart(first, "ended", 9_000);
  assert.equal(timerStart(afterEnd, "active", 20_000), 20_000);
});

test("nothing but active is timed", () => {
  for (const kind of ["idle", "outgoing", "incoming", "held"] as const) {
    assert.equal(timerStart(1_000, kind, 5_000), null, kind);
  }
});

// The core now rejects a DTMF key pressed with no active call; the rejection
// arrives as a UiError passthrough (no code, the detail alone) and must reach
// the banner, not vanish.

test("a failed DTMF send surfaces the error string", async () => {
  const failure = { code: null, detail: "cannot send DTMF: the call is not active" };
  const original = api.sendDtmf;
  api.sendDtmf = () => Promise.reject(failure);
  try {
    let shown: unknown = null;
    sendDtmfKey(1, "5", (e) => {
      shown = e;
    });
    await new Promise((resolve) => setTimeout(resolve, 0));
    assert.deepEqual(shown, failure, "the keypad must hand the rejection to showErr");
    assert.equal(errText(shown), "cannot send DTMF: the call is not active");
  } finally {
    api.sendDtmf = original;
  }
});

// decline.pcap: a `603 Decline` after `180 Ringing` is a refusal, not a
// generic failure — the banner names it without the raw engine text.
test("a declined call names the refusal", () => {
  const state: CallDtoState = {
    kind: "ended",
    end: {
      kind: "failed",
      reason: "603 Decline,Q.850;cause=16",
      class: "declined",
      code: 603,
      cause: 16,
    },
  };
  assert.match(endText(state), /refus|declined/i);
});

const callRow = (id: string, kind: CallDtoState["kind"], accountId = "7"): CallDto => ({
  id,
  accountId,
  accountAddress: `sip:line-${accountId}@example.com`,
  peer: `sip:caller-${id}@example.com`,
  state: kind === "ended" ? { kind: "ended", end: { kind: "missed" } } : { kind },
  muted: false,
  held: false,
  consultation: null,
});

test("an incoming call on another line does not steal the focused call screen", () => {
  const active = callRow("1", "active");
  const ringing = callRow("2", "incoming", "8");

  assert.equal(reconcileFocusedCallId([active, ringing], "1"), "1");
  assert.equal(focusedCall([active, ringing], "1")?.id, "1", "the focused call stays on screen");
});

test("an incoming call event focuses its own call only when nothing is focused", () => {
  // Spec #46: focus is set on incoming — by the event's own call id, not by
  // snapshot order — but an incoming call on another line must not steal
  // the screen from the call already focused.
  assert.equal(adoptIncomingCall(null, "2"), "2");
  assert.equal(adoptIncomingCall("1", "2"), "1", "the focused call keeps the screen");
});

test("an incoming call takes focus when nothing is focused", () => {
  const ringing = callRow("2", "incoming", "8");
  assert.equal(reconcileFocusedCallId([ringing], null), "2");
});

test("focus is retained for the ended row, then cleared when the row leaves", () => {
  const ended = callRow("1", "ended");
  const ringing = callRow("2", "incoming", "8");

  assert.equal(
    reconcileFocusedCallId([ended, ringing], "1"),
    "1",
    "the ended row stays focused for its one snapshot so the end reason shows",
  );
  assert.equal(
    reconcileFocusedCallId([ringing], "1"),
    "2",
    "once the ended row is gone the still-ringing call takes focus",
  );
  assert.equal(reconcileFocusedCallId([], "1"), null, "focus clears when its call is gone");
  assert.equal(
    reconcileFocusedCallId([ended], null),
    null,
    "an ended call nobody focused is not adopted",
  );
});

test("each call keeps its own timer start while both are active", () => {
  const starts = new Map<string, number>();
  const first = callRow("1", "active");
  const second = callRow("2", "active");

  syncCallTimers(starts, [first, second], 1_000);
  syncCallTimers(starts, [first, second], 5_000);
  assert.equal(starts.get("1"), 1_000);
  assert.equal(starts.get("2"), 1_000);

  const heldFirst: CallDto = { ...first, state: { kind: "held" }, held: true };
  syncCallTimers(starts, [heldFirst, second], 6_000);
  assert.equal(starts.has("1"), false, "held clears only its own call's start");
  assert.equal(starts.get("2"), 1_000, "the other call's clock is untouched");

  syncCallTimers(starts, [first, second], 7_000);
  assert.equal(starts.get("1"), 7_000, "the first call restarts from its own active edge");
  assert.equal(starts.get("2"), 1_000);

  syncCallTimers(starts, [second], 8_000);
  assert.equal(starts.has("1"), false, "a call that leaves the snapshot drops its start");
});

test("transfer, keypad and diagnostics state are kept per call, never per screen", () => {
  const states = new Map<string, CallScreenState>();
  const first = callScreenState(states, "1");
  first.transferOpen = true;
  first.transferTarget = "sip:1002@example.com";
  first.dtmfOpen = true;

  const second = callScreenState(states, "2");
  assert.equal(second.transferOpen, false, "a second call does not inherit the transfer screen");
  assert.equal(second.transferTarget, "", "a second call does not inherit the typed target");
  assert.equal(second.dtmfOpen, false, "a second call does not inherit the open keypad");
  assert.equal(second.diagOpen, false);

  second.diagOpen = true;
  assert.equal(callScreenState(states, "1").transferTarget, "sip:1002@example.com");
  assert.equal(callScreenState(states, "1").diagOpen, false);

  pruneCallScreenStates(states, [callRow("2", "active"), callRow("3", "ended")]);
  assert.deepEqual([...states.keys()], ["2"], "absent and ended calls drop their screen state");
});
