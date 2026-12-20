import { test } from "node:test";
import assert from "node:assert/strict";

import { untestedFrom } from "./features.ts";

// The safety property: a build that says nothing shows nothing. Everything
// else about this gate is a convenience for whoever is testing it.
test("a build with no flag hides the unproven surfaces", () => {
  assert.equal(untestedFrom(undefined), false);
  assert.equal(untestedFrom({}), false);
  assert.equal(untestedFrom({ VITE_SHOW_UNTESTED: "0" }), false);
  assert.equal(untestedFrom({ VITE_SHOW_UNTESTED: "true" }), false);
  assert.equal(untestedFrom({ VITE_SHOW_UNTESTED: "1" }), true);
});
