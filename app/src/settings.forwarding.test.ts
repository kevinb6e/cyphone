import { test } from "node:test";
import assert from "node:assert/strict";

import { forwardingFromFields, ringsSeconds } from "./settings.ts";
import type { AccountSettings } from "./types.ts";

const stored: AccountSettings = {
  server: "sip.example.com",
  username: "alice",
  displayName: null,
  transport: "udp",
  stunServer: null,
  codecs: [],
  hasPassword: true,
  forwarding: {
    unconditionalTarget: "1002",
    busyTarget: "",
    noAnswerTarget: "vm@example.com",
    rings: 30,
  },
};

test("the card round-trips the stored rules", () => {
  const f = stored.forwarding;
  assert.deepEqual(
    forwardingFromFields({
      unconditional: f.unconditionalTarget,
      busy: f.busyTarget,
      noAnswer: f.noAnswerTarget,
      rings: String(f.rings),
    }),
    f,
  );
});

test("an empty target is the rule being off, not an invalid rule", () => {
  const off = forwardingFromFields({
    unconditional: "  ",
    busy: "",
    noAnswer: "",
    rings: "",
  });
  assert.deepEqual(off, {
    unconditionalTarget: "",
    busyTarget: "",
    noAnswerTarget: "",
    rings: 20,
  });
});

test("a hand-typed ring limit stays inside the usable range", () => {
  assert.equal(ringsSeconds("999"), 120);
  assert.equal(ringsSeconds("1"), 5);
  assert.equal(ringsSeconds("30"), 30);
  // Unparseable falls back to the default: a rule that fires after zero
  // seconds is a rule that never rings at all.
  assert.equal(ringsSeconds("soon"), 20);
});
