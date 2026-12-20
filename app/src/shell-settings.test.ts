import { test } from "node:test";
import assert from "node:assert/strict";

import {
  AUTOSTART_KEY,
  MINIMIZE_TO_TRAY_KEY,
  readAutostart,
  readMinimizeToTray,
  writeAutostart,
  writeMinimizeToTray,
  type Store,
} from "./shell-settings.ts";

function fakeStore(): Store {
  const map: Record<string, string> = {};
  return {
    getItem: (k) => map[k] ?? null,
    setItem: (k, v) => {
      map[k] = v;
    },
  };
}

test("minimising hides to the tray until the user says otherwise", () => {
  // The spec default is on, and an empty store is a user who never chose.
  assert.equal(readMinimizeToTray(fakeStore()), true);
  assert.equal(readMinimizeToTray(null), true);
});

test("the choice persists, and only an explicit off reads as off", () => {
  const store = fakeStore();
  writeMinimizeToTray(store, false);
  assert.equal(store.getItem(MINIMIZE_TO_TRAY_KEY), "0");
  assert.equal(readMinimizeToTray(store), false);
  writeMinimizeToTray(store, true);
  assert.equal(readMinimizeToTray(store), true);
});

test("launch at login is off until the user turns it on", () => {
  // The other setting's default is on; this one is off, and only an
  // explicit "1" says otherwise.
  assert.equal(readAutostart(fakeStore()), false);
  assert.equal(readAutostart(null), false);
  const store = fakeStore();
  writeAutostart(store, true);
  assert.equal(store.getItem(AUTOSTART_KEY), "1");
  assert.equal(readAutostart(store), true);
  writeAutostart(store, false);
  assert.equal(readAutostart(store), false);
});
