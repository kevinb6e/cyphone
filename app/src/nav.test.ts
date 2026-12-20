import { test } from "node:test";
import assert from "node:assert/strict";

import { SECTIONS, sectionByIndex, shortcutIndex, isMacHost } from "./nav.ts";
import { defaultLocale, locales, setLocale, t } from "./i18n.ts";

const ids = SECTIONS.map((s) => s.id);

test("the section list is the five the shell can back", () => {
  assert.deepEqual(ids, ["dialer", "history", "contacts", "journal", "settings"]);
});

test("the tab order is the shortcut order", () => {
  for (const [i, s] of SECTIONS.entries()) {
    assert.equal(sectionByIndex(i), s.id, `tab ${i} and shortcut ${i + 1} disagree`);
  }
  assert.equal(ids[ids.length - 1], "settings");
});

test("every section carries a table key and an icon key", () => {
  for (const s of SECTIONS) {
    assert.notEqual(s.labelKey, "", `${s.id} has no label key`);
    assert.notEqual(s.icon, "", `${s.id} has no icon`);
  }
});

test("a section's label is translated when the tab bar is built, not at import", () => {
  // The label used to be resolved once, at module load, which pinned the whole
  // tab bar to whatever language the app started in.
  for (const locale of locales) {
    setLocale(locale);
    for (const s of SECTIONS) {
      assert.notEqual(t(s.labelKey), s.labelKey, `${s.labelKey} is missing from ${locale}`);
    }
  }
  setLocale(defaultLocale);
});

test("shortcut index maps 1-5 onto the section list", () => {
  assert.equal(shortcutIndex({ key: "2", metaKey: false, ctrlKey: true, altKey: false }, false), 1);
  assert.equal(sectionByIndex(1), "history");
  assert.equal(sectionByIndex(2), "contacts");
  assert.equal(sectionByIndex(3), "journal");
  // Journal sits above Paramètres, so Paramètres takes the fifth tab and ⌘5.
  assert.equal(sectionByIndex(4), "settings");
});

test("macOS takes Command and nothing else", () => {
  const cmd = { key: "1", metaKey: true, ctrlKey: false, altKey: false };
  assert.equal(shortcutIndex(cmd, true), 0);
  assert.equal(shortcutIndex({ ...cmd, metaKey: false, ctrlKey: true }, true), null);
  assert.equal(shortcutIndex({ ...cmd, altKey: true }, true), null);
});

test("Windows and Linux take Control, and Command does nothing", () => {
  const ctrl = { key: "1", metaKey: false, ctrlKey: true, altKey: false };
  assert.equal(shortcutIndex(ctrl, false), 0);
  assert.equal(shortcutIndex({ ...ctrl, metaKey: true, ctrlKey: false }, false), null);
  assert.equal(shortcutIndex({ ...ctrl, altKey: true }, false), null);
});

test("a bare digit is not a shortcut", () => {
  assert.equal(shortcutIndex({ key: "1", metaKey: false, ctrlKey: false, altKey: false }, false), null);
});

test("a digit outside the section count selects nothing", () => {
  assert.equal(shortcutIndex({ key: "6", metaKey: false, ctrlKey: true, altKey: false }, false), null);
});

test("the host platform is read from the user agent", () => {
  assert.equal(isMacHost("Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7)"), true);
  assert.equal(isMacHost("Mozilla/5.0 (Windows NT 10.0; Win64; x64)"), false);
  assert.equal(isMacHost("Mozilla/5.0 (X11; Linux x86_64)"), false);
});