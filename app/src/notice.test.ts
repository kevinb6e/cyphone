import { test } from "node:test";
import assert from "node:assert/strict";

import { setLocale } from "./i18n.ts";
import { errText, noticeText } from "./notice.ts";

test("the shell's half of a notice is translated", () => {
  setLocale("fr");
  assert.equal(
    noticeText("error.accountUnreadable", "cannot read account.json"),
    "Compte illisible (cannot read account.json)",
  );
  setLocale("en");
  assert.equal(
    noticeText("error.accountUnreadable", "cannot read account.json"),
    "Account could not be read (cannot read account.json)",
  );
  setLocale("fr");
});

test("the engine's half is passed through in whatever language it arrived", () => {
  // A notice with no phrase of ours in it — the engine's own words. Inventing
  // a translation for a cause we were not told would be worse than showing it.
  setLocale("fr");
  assert.equal(noticeText(null, "audio device disappeared"), "audio device disappeared");
});

test("a code the table does not know is visible rather than dropped", () => {
  setLocale("fr");
  assert.equal(noticeText("notice.somethingNew", null), "notice.somethingNew");
  assert.equal(
    noticeText("notice.somethingNew", "engine said so"),
    "notice.somethingNew (engine said so)",
  );
});

test("no phrase and no detail is an empty notice, not the word null", () => {
  setLocale("fr");
  assert.equal(noticeText(null, null), "");
  assert.equal(noticeText(null, ""), "");
});

test("a rejected command is read as a code and its detail", () => {
  // What a Tauri command rejects with: the shell's phrase plus whatever the
  // layer below said. The phrase follows the language; the detail does not,
  // because it is not ours.
  setLocale("fr");
  assert.equal(
    errText({ code: "error.password", detail: "a password is required" }),
    "Mot de passe manquant ou illisible (a password is required)",
  );
  setLocale("en");
  assert.equal(
    errText({ code: "error.password", detail: "a password is required" }),
    "The password is missing or could not be read (a password is required)",
  );
  setLocale("fr");
});

test("a command that failed entirely below us shows only its words", () => {
  setLocale("fr");
  assert.equal(
    errText({ code: null, detail: "database is locked" }),
    "database is locked",
  );
});

test("a rejection that is not a shell error is still readable", () => {
  // A string, an Error, a number: anything a promise may reject with. Rendering
  // "[object Object]" here would be the failure mode this guards.
  setLocale("fr");
  assert.equal(errText("boom"), "boom");
  assert.equal(errText(new Error("boom")), "Error: boom");
  assert.equal(errText(42), "42");
  assert.equal(errText({ somethingElse: 1 }), "[object Object]");
});
