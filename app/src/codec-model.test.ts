import { test } from "node:test";
import assert from "node:assert/strict";

import { DEFAULT_NAMES, codecRows, codecOrder } from "./codec-model.ts";
import type { CodecDto } from "./types.ts";

const build: CodecDto[] = [
  { id: "PCMU/8000/1", name: "PCMU", srate: 8000, ch: 1 },
  { id: "PCMA/8000/1", name: "PCMA", srate: 8000, ch: 1 },
  { id: "G722/16000/1", name: "G722", srate: 16000, ch: 1 },
];

test("an untouched account starts from the default preference", () => {
  // Not the engine's order: baresip lists G722 before Opus, and this build has
  // no Opus at all, so only the three it does have appear, in priority order.
  const rows = codecRows(build, []);
  assert.deepEqual(
    rows.map((r) => r.id),
    ["G722/16000/1", "PCMA/8000/1", "PCMU/8000/1"],
  );
  assert.ok(rows.every((r) => r.available));
});

test("the default preference puts Opus first, then G722, PCMA, PCMU", () => {
  const full: CodecDto[] = [
    { id: "PCMU/8000/1", name: "PCMU", srate: 8000, ch: 1 },
    { id: "opus/48000/2", name: "opus", srate: 48000, ch: 2 },
    { id: "G722/16000/1", name: "G722", srate: 16000, ch: 1 },
    { id: "PCMA/8000/1", name: "PCMA", srate: 8000, ch: 1 },
    { id: "SPEEX/16000/1", name: "SPEEX", srate: 16000, ch: 1 },
  ];
  assert.deepEqual(DEFAULT_NAMES, ["opus", "G722", "PCMA", "PCMU"]);
  const rows = codecRows(full, []);
  assert.deepEqual(
    rows.map((r) => r.name),
    ["opus", "G722", "PCMA", "PCMU", "SPEEX"],
    "a codec outside the default list comes after it",
  );
});

test("the default wins over the engine's order but not over a stored one", () => {
  const stored = ["PCMU/8000/1", "PCMA/8000/1", "G722/16000/1"];
  assert.equal(codecOrder(codecRows(build, stored))[0], "PCMU/8000/1");
  assert.equal(codecOrder(codecRows(build, []))[0], "G722/16000/1");
});

test("a stored order is shown in that order", () => {
  const rows = codecRows(build, ["G722/16000/1", "PCMU/8000/1", "PCMA/8000/1"]);
  assert.deepEqual(
    rows.map((r) => r.id),
    ["G722/16000/1", "PCMU/8000/1", "PCMA/8000/1"],
  );
});

test("details come from the build, not from the stored string", () => {
  const rows = codecRows(build, ["G722/16000/1"]);
  const g722 = rows.find((r) => r.id === "G722/16000/1")!;
  assert.equal(g722.name, "G722");
  assert.equal(g722.srate, 16000);
  assert.equal(g722.ch, 1);
});

test("a codec the build lacks is shown, marked unavailable, at the end", () => {
  // The bug this stops: silently dropping it would tell the user their order
  // took effect when the engine never saw the entry at all.
  const rows = codecRows(build, ["OPUS/48000/2", "PCMU/8000/1"]);
  const opus = rows.at(-1)!;
  assert.equal(opus.id, "OPUS/48000/2");
  assert.equal(opus.available, false);
  assert.equal(opus.name, "OPUS", "an unavailable row still shows its name");
  assert.ok(
    rows.slice(0, -1).every((r) => r.available),
    "the available codecs stay usable",
  );
});

test("a build codec the stored order omits is still listed and usable", () => {
  // baresip offers only the codecs named in the preference, so a codec that
  // vanished from the list could never be moved back in. It stays here.
  const rows = codecRows(build, ["PCMU/8000/1"]);
  assert.equal(rows.length, build.length);
  assert.ok(rows.some((r) => r.id === "PCMA/8000/1" && r.available));
  assert.ok(rows.some((r) => r.id === "G722/16000/1" && r.available));
});

test("a build with no codecs yields no rows rather than an error", () => {
  assert.deepEqual(codecRows([], []), []);
  // A stored preference against an empty build still shows what was asked
  // for, all unavailable.
  const rows = codecRows([], ["PCMU/8000/1"]);
  assert.equal(rows.length, 1);
  assert.equal(rows[0]!.available, false);
});

test("the order handed back is what the engine will be sent", () => {
  const rows = codecRows(build, ["G722/16000/1", "PCMU/8000/1", "PCMA/8000/1"]);
  assert.deepEqual(codecOrder(rows), ["G722/16000/1", "PCMU/8000/1", "PCMA/8000/1"]);
});

test("an unavailable codec is never handed back to the engine", () => {
  // Screening happens in core too, but sending a codec this build lacks would
  // be a lie the user cannot see. Unavailable rows are display only.
  const rows = codecRows(build, ["OPUS/48000/2", "PCMU/8000/1"]);
  assert.deepEqual(codecOrder(rows), ["PCMU/8000/1", "PCMA/8000/1", "G722/16000/1"]);
});
