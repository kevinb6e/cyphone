import assert from "node:assert/strict";
import { test } from "node:test";

import { transferPanel } from "./transfer.ts";

test("closed screen shows nothing of the transfer UI", () => {
  const panel = transferPanel(false, null, "sip:bob@example.com");
  assert.equal(panel.mode, "hidden");
});

test("open screen with an empty target cannot start a transfer", () => {
  const panel = transferPanel(true, null, "   ");
  assert.equal(panel.mode, "blind");
  assert.equal(panel.target, "");
  assert.equal(panel.canStart, false, "dead buttons are worse than absent ones");
});

test("a typed target enables both blind actions", () => {
  const panel = transferPanel(true, null, "  1002 ");
  assert.equal(panel.mode, "blind");
  assert.equal(panel.target, "1002");
  assert.equal(panel.canStart, true);
});

test("a ringing consultation owns the screen and offers no completion", () => {
  const panel = transferPanel(true, { peer: "sip:dave@x", answered: false }, "1002");
  assert.equal(panel.mode, "consulting");
  assert.equal(panel.statusKey, "transfer.consulting");
  assert.equal(panel.canStart, false, "no second transfer while one runs");
});

test("the completion appears exactly when the consultation is answered", () => {
  const panel = transferPanel(true, { peer: "sip:dave@x", answered: true }, "");
  assert.equal(panel.mode, "consultAnswered");
  assert.equal(panel.statusKey, "transfer.answered");
});

test("a running consultation wins over a closed screen", () => {
  // The consultation is the call's state, not the user's: it must be
  // reachable (cancel!) even if the open flag was cleared under it.
  const panel = transferPanel(false, { peer: "sip:dave@x", answered: false }, "");
  assert.equal(panel.mode, "consulting");
  assert.equal(panel.statusKey, "transfer.consulting");
});

test("no consultation and closed screen leaves no status line", () => {
  assert.equal(transferPanel(false, null, "").statusKey, null);
});
