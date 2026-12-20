import { test } from "node:test";
import assert from "node:assert/strict";

import { identityLabel, reasonText, statusLine, statusWord, type RegFailure } from "./account-status.ts";
import { setLocale } from "./i18n.ts";

const T0 = 1_000_000;

test("registered names the account", () => {
  const s = statusLine({ kind: "registered" }, null, T0, "ext. 1001", true);
  assert.equal(s.dot, "registered");
  assert.equal(s.text, "Connecté · ext. 1001");
});

test("registering for the first time says so", () => {
  const s = statusLine({ kind: "registering" }, null, T0, "ext. 1001", true);
  assert.equal(s.dot, "registering");
  assert.equal(s.text, "Enregistrement…");
});

test("a failure is shown with its reason", () => {
  const s = statusLine({ kind: "failed", code: "unreachable" }, null, T0, "", true);
  assert.equal(s.dot, "failed");
  assert.equal(s.text, "serveur injoignable");
  assert.deepEqual(s.failure, { code: "unreachable", at: T0 });
});

test("re-rendering while failed does not restart the clock", () => {
  // Otherwise the retry counter restarts every time the snapshot ticks.
  const first = statusLine({ kind: "failed", code: "unreachable" }, null, T0, "", true);
  const later = statusLine(
    { kind: "failed", code: "unreachable" },
    first.failure,
    T0 + 30_000,
    "",
    true,
  );
  assert.deepEqual(later.failure, { code: "unreachable", at: T0 });
});

test("a retry keeps showing the failure instead of pretending to connect", () => {
  // The core re-enters `registering` on every automatic retry, so this is the
  // state the header spends almost all of its time in.
  const failed = statusLine({ kind: "failed", code: "unreachable" }, null, T0, "", true);
  const retrying = statusLine({ kind: "registering" }, failed.failure, T0 + 12_000, "", true);
  assert.equal(retrying.dot, "registering");
  assert.equal(retrying.text, "serveur injoignable — nouvelle tentative (12s)");
});

test("recovering clears the remembered failure", () => {
  const failed = statusLine({ kind: "failed", code: "unreachable" }, null, T0, "", true);
  const back = statusLine({ kind: "registering" }, failed.failure, T0 + 1_000, "", true);
  assert.ok(back.failure, "still remembered while retrying");
  const up = statusLine({ kind: "registered" }, back.failure, T0 + 2_000, "ext. 1001", true);
  assert.equal(up.failure, null);
  // And a later blip starts a fresh clock rather than reusing the old one.
  const again = statusLine(
    { kind: "failed", code: "unreachable" },
    up.failure,
    T0 + 90_000,
    "",
    true,
  );
  assert.deepEqual(again.failure, { code: "unreachable", at: T0 + 90_000 });
});

test("unregistered with an account is silent", () => {
  // Deliberately offline: the keypad's own hint says what to do.
  const s = statusLine({ kind: "unregistered" }, null, T0, "ext. 1001", true);
  assert.equal(s.dot, "unregistered");
  assert.equal(s.text, "");
});

test("a different reason replaces the remembered one", () => {
  const auth: RegFailure = { code: "authentication", at: T0 };
  const s = statusLine(
    { kind: "failed", code: "unreachable" },
    auth,
    T0 + 5_000,
    "",
    true,
  );
  assert.deepEqual(s.failure, { code: "unreachable", at: T0 + 5_000 });
});

test("no account is not configured, and never claims a connection", () => {
  // The reported bug: the header said "Connecté" with no account configured,
  // then "Enregistrement…" once the engine moved on. Neither is about an
  // account, so neither may be shown.
  for (const acct of [
    { kind: "registered" } as const,
    { kind: "registering" } as const,
    { kind: "unregistered" } as const,
    { kind: "failed", code: "unreachable" } as const,
  ]) {
    const s = statusLine(acct, null, T0, "", false);
    assert.equal(s.dot, "unregistered", `${acct.kind} must not read as connected`);
    assert.equal(s.text, "Non configuré", `${acct.kind} must read as not configured`);
  }
});

test("no account and an offline account are different states", () => {
  // "Non enregistré" is about an account that exists and is down; with no
  // account there is nothing to be down. Telling the two apart is the whole
  // point of taking `hasAccount` here.
  assert.equal(statusLine({ kind: "unregistered" }, null, T0, "", false).text, "Non configuré");
  assert.equal(statusLine({ kind: "unregistered" }, null, T0, "ext. 1001", true).text, "");
});

test("a connection the header cannot name is still a connection", () => {
  // Settings that could not be read: there is an account and it is up, we just
  // do not know its extension. "Connecté" with no dangling separator beats
  // "Connecté · ".
  const s = statusLine({ kind: "registered" }, null, T0, "", true);
  assert.equal(s.dot, "registered");
  assert.equal(s.text, "Connecté");
});

test("deleting the account drops the remembered failure with it", () => {
  // The failure is about an account that is gone; carrying it forward would
  // make the next account inherit a stranger's error.
  const failed = statusLine({ kind: "failed", code: "unreachable" }, null, T0, "", true);
  assert.ok(failed.failure, "the failure is remembered while the account exists");
  const gone = statusLine({ kind: "unregistered" }, failed.failure, T0 + 1_000, "", false);
  assert.equal(gone.dot, "unregistered");
  assert.equal(gone.failure, null, "nothing to remember without an account");
});

test("Settings spells the state out where the header shows a dot", () => {
  assert.equal(statusWord({ kind: "registered" }, null), "Connecté");
  assert.equal(statusWord({ kind: "unregistered" }, null), "Non enregistré");
  assert.equal(statusWord({ kind: "registering" }, null), "Enregistrement…");
  assert.equal(
    statusWord({ kind: "registering" }, { code: "unreachable", at: T0 }),
    "serveur injoignable",
  );
});

test("an extension is labelled as one, anything else is not", () => {
  assert.equal(identityLabel("1001"), "ext. 1001");
  assert.equal(identityLabel("ada@example.com"), "ada@example.com");
  assert.equal(identityLabel("ada"), "ada");
  assert.equal(identityLabel(""), "");
});

test("the status line is the app's own words, in the app's language", () => {
  // The core hands over a code, not a sentence. It used to hand over
  // "server unreachable" — English prose, rendered verbatim in a French
  // window, under a French "nouvelle tentative" beside it.
  setLocale("en");
  assert.equal(
    statusLine({ kind: "failed", code: "unreachable" }, null, T0, "", true).text,
    "server unreachable",
  );
  setLocale("fr");
  assert.equal(
    statusLine({ kind: "failed", code: "unreachable" }, null, T0, "", true).text,
    "serveur injoignable",
  );
});

test("a code with no phrase is shown as itself", () => {
  // A reason added in the core before the table knows it must be visible, or
  // nobody will notice it is untranslated. Rendering nothing, or the previous
  // reason, would both be worse than the bare code.
  setLocale("fr");
  assert.equal(reasonText("somethingNew"), "somethingNew");
  assert.equal(
    statusLine({ kind: "failed", code: "somethingNew" }, null, T0, "", true).text,
    "somethingNew",
  );
});
