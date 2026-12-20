import { test } from "node:test";
import assert from "node:assert/strict";

import { setLocale } from "./i18n.ts";
import { unavailableNotices } from "./hotkeys.ts";

test("each failed binding reads as its own line in the app's language", () => {
  setLocale("en");
  assert.deepEqual(unavailableNotices(["answer", "showHide"]), [
    "The “Answer” shortcut is unavailable — another app holds it; the other shortcuts still work.",
    "The “Show / hide the window” shortcut is unavailable — another app holds it; the other shortcuts still work.",
  ]);
});

test("a name the table does not know is still reported", () => {
  // The shell could gain a binding before this table catches up; the line
  // must say which one failed rather than render "undefined".
  setLocale("fr");
  const [line] = unavailableNotices(["transfer"]);
  assert.match(line ?? "", /transfer/);
  assert.doesNotMatch(line ?? "", /undefined/);
});
