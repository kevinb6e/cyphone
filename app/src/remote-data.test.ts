import assert from "node:assert/strict";
import { test } from "node:test";

import { loadRemoteData, readyData, type RemoteData } from "./remote-data.ts";

test("a successful read is ready with its data, even when the data is empty", async () => {
  assert.deepEqual(await loadRemoteData(async () => [] as string[]), { kind: "ready", data: [] });
  assert.deepEqual(await loadRemoteData(async () => [1, 2]), { kind: "ready", data: [1, 2] });
});

test("a failed read is stored failed state carrying the error text", async () => {
  const state = await loadRemoteData(async () => {
    throw { code: null, detail: "database is locked" };
  });
  assert.deepEqual(state, { kind: "failed", error: "database is locked" });
});

test("readyData exposes data only from the ready state", () => {
  assert.deepEqual(readyData({ kind: "ready", data: [1] }), [1]);
  assert.deepEqual(readyData({ kind: "ready", data: [] as number[] }), []);
  assert.equal(readyData({ kind: "loading" } satisfies RemoteData<number[]>), null);
  assert.equal(readyData({ kind: "failed", error: "boom" } satisfies RemoteData<number[]>), null);
});

