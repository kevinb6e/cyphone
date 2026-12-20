// Tests for the codec reorder rule, which lives in settings.ts next to its
// single caller (ported from codec-order.test.ts when that module was merged).

import assert from "node:assert/strict";
import { test } from "node:test";

import { codecMove } from "./settings.ts";

const order = ["opus", "g722", "pcmu", "pcma"];

test("moving one direction swaps exactly the adjacent pair", () => {
  assert.deepEqual(codecMove(order, 1, -1), ["g722", "opus", "pcmu", "pcma"]);
  assert.deepEqual(codecMove(order, 3, -1), ["opus", "g722", "pcma", "pcmu"]);
  assert.deepEqual(codecMove(order, 0, 1), ["g722", "opus", "pcmu", "pcma"]);
  assert.deepEqual(codecMove(order, 2, 1), ["opus", "g722", "pcma", "pcmu"]);
});

test("every other codec keeps its position", () => {
  const next = codecMove(order, 2, -1);
  assert.equal(next[3], order[3]);
  assert.equal(new Set(next).size, order.length, "a move cannot duplicate");
});

test("the ends are clamped, not wrapped", () => {
  assert.deepEqual(codecMove(order, 0, -1), order);
  assert.deepEqual(codecMove(order, order.length - 1, 1), order);
});

test("a move does not mutate the order it was given", () => {
  const before = [...order];
  codecMove(order, 2, -1);
  codecMove(order, 1, 1);
  assert.deepEqual(order, before);
});

test("a move on a list too short to move is a no-op", () => {
  assert.deepEqual(codecMove([], 0, -1), []);
  assert.deepEqual(codecMove([], 0, 1), []);
  assert.deepEqual(codecMove(["opus"], 0, -1), ["opus"]);
  assert.deepEqual(codecMove(["opus"], 0, 1), ["opus"]);
});

test("an out-of-range position is a no-op rather than a crash", () => {
  assert.deepEqual(codecMove(order, -1, -1), order);
  assert.deepEqual(codecMove(order, 99, 1), order);
});
