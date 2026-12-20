import assert from "node:assert/strict";
import { test } from "node:test";

import { contactStatusLabel, voicemailChip } from "./presence-view.ts";

test("three unheard messages show three", () => {
  assert.deepEqual(voicemailChip(3), { show: true, count: "3" });
});

test("zero unheard draws no chip rather than a zero", () => {
  assert.equal(voicemailChip(0).show, false);
});

test("a contact with a known status gets its label key", () => {
  assert.equal(contactStatusLabel("available"), "presence.available");
  assert.equal(contactStatusLabel("on_phone"), "presence.onPhone");
});

test("an unsubscribed or unknown contact shows no status", () => {
  // The phone-number-only contact: never subscribed, status unknown.
  assert.equal(contactStatusLabel("unknown"), null);
  assert.equal(contactStatusLabel(null), null);
  assert.equal(contactStatusLabel(undefined), null);
});

test("a status from a future server version draws nothing instead of crashing", () => {
  assert.equal(contactStatusLabel("very_available"), null);
});
