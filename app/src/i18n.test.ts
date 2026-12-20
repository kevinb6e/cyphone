import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";

import {
  en,
  fr,
  defaultLocale,
  isLocale,
  keyMismatch,
  locales,
  localeNames,
  parseLocale,
  setLocale,
  t,
} from "./i18n.ts";

test("a known key resolves to its French string", () => {
  setLocale("fr");
  assert.equal(t("section.dialer"), "Téléphone");
  assert.equal(t("section.history"), "Historique");
});

test("the same key resolves to the same language the app is in", () => {
  setLocale("en");
  assert.equal(t("section.dialer"), "Phone");
  assert.equal(t("section.history"), "History");
  setLocale("fr");
  assert.equal(t("section.dialer"), "Téléphone");
});

test("an unknown key returns the key itself, not an empty string", () => {
  // A missing translation must be visible in a screenshot. An empty string
  // renders as blank space and gets "fixed" by whoever finds it next.
  setLocale("fr");
  assert.equal(t("nope.not.here"), "nope.not.here");
});

test("a placeholder is substituted", () => {
  setLocale("fr");
  assert.equal(t("notice.incoming", { peer: "René" }), "Appel entrant de René");
});

test("a repeated placeholder is substituted everywhere", () => {
  setLocale("fr");
  const record = fr as Record<string, string>;
  const k = "test.repeat";
  record[k] = "{a} and {a}";
  assert.equal(t(k, { a: "x" }), "x and x");
  delete record[k];
});

test("a missing value leaves the placeholder visible", () => {
  // Not empty and not "null": the gap has to be readable.
  setLocale("fr");
  assert.equal(t("notice.incoming"), "Appel entrant de {peer}");
});

test("every value is a non-empty string, in every locale", () => {
  for (const table of [fr, en]) {
    for (const [k, v] of Object.entries(table)) {
      assert.equal(typeof v, "string", `${k} is not a string`);
      assert.notEqual(v.trim(), "", `${k} is empty`);
    }
  }
});

test("the locales hold exactly the same keys", () => {
  // A locale that is a partial translation falls back to another language
  // halfway through a sentence, which reads as a bug rather than as a
  // missing translation. The type on `en` catches a missing key at build
  // time; this catches one added to `en` alone, and any key left behind.
  assert.deepEqual(keyMismatch(), { missing: [], extra: [] });
});

test("a stored language is read back, and anything else means the default", () => {
  assert.equal(parseLocale("en"), "en");
  assert.equal(parseLocale("fr"), "fr");
  assert.equal(parseLocale(null), defaultLocale);
  assert.equal(parseLocale(""), defaultLocale);
  // A language this build no longer ships must not leave the app blank.
  assert.equal(parseLocale("de"), defaultLocale);
  assert.equal(isLocale("de"), false);
  assert.equal(isLocale(null), false);
});

test("French is what an app nobody has configured opens in", () => {
  assert.equal(defaultLocale, "fr");
});

test("every language names itself in its own language", () => {
  // A picker whose entries are translated is a picker you cannot read when
  // you are in the wrong language.
  assert.deepEqual(localeNames, { fr: "Français", en: "English" });
  for (const l of locales) {
    assert.notEqual(localeNames[l].trim(), "", `${l} has no name`);
  }
});

test("every key the markup asks for exists in every locale", () => {
  // index.html is structure: each of its `data-i18n*` keys has to resolve, or
  // the element renders the key itself — which is how a typo in the markup
  // gets shipped.
  const html = readFileSync(new URL("../index.html", import.meta.url), "utf8");
  const keys = [...html.matchAll(/data-i18n(?:-placeholder|-aria|-label)?="([^"]+)"/g)].map(
    (m) => m[1]!,
  );
  assert.ok(keys.length > 40, `expected the markup's keys, found ${keys.length}`);
  for (const key of keys) {
    assert.ok(key in fr, `${key} is not in the French table`);
    assert.ok(key in en, `${key} is not in the English table`);
  }
});

