// call-diagnostics spec: the numbers a call reports about itself, and the words
// they are read with.

import { test } from "node:test";
import assert from "node:assert/strict";

import { metricRows, metricsForCall, pruneMetrics } from "./diagnostics.ts";
import { setLocale } from "./i18n.ts";
import type { CallDto, CallMetrics } from "./types.ts";

const metrics = (over: Partial<CallMetrics> = {}): CallMetrics => ({
  txCodec: "opus/48000/2",
  rxCodec: "opus/48000/2",
  secure: true,
  rxPackets: 1200,
  txPackets: 1180,
  rxErrors: 3,
  txErrors: 0,
  rxBitrate: 64100,
  txBitrate: 66040,
  jbufLost: 2,
  jbufLate: 1,
  jbufOos: 4,
  jbufDuplicates: 0,
  ...over,
});

const value = (m: CallMetrics, label: string): string | undefined =>
  metricRows(m).find((r) => r.label === label)?.value;

test("the codec, the encryption and the counters are all there", () => {
  setLocale("en");
  const rows = metricRows(metrics());
  assert.deepEqual(
    rows.map((r) => r.value),
    ["opus/48000/2", "encrypted", "2", "5", "64 / 66", "1200 / 1180"],
  );
});

test("an unencrypted call says so rather than leaving the row out", () => {
  // A missing row reads as "nobody checked"; the spec asks for it either way.
  setLocale("en");
  assert.equal(value(metrics({ secure: false }), "Encryption"), "not encrypted");
});

test("the received codec gets a row only when it differs", () => {
  setLocale("en");
  assert.ok(!metricRows(metrics()).some((r) => r.label === "Receiving codec"));
  const asymmetric = metricRows(metrics({ rxCodec: "PCMU/8000/1" }));
  assert.ok(asymmetric.some((r) => r.label === "Receiving codec"));
  assert.ok(asymmetric.some((r) => r.value === "PCMU/8000/1"));
});

test("a codec the engine has not named yet is not a blank field", () => {
  setLocale("en");
  assert.equal(value(metrics({ txCodec: null, rxCodec: null }), "Sending codec"), "none");
});

test("late and out of order are one number, because both mean a rough path", () => {
  setLocale("en");
  assert.equal(value(metrics({ jbufLate: 3, jbufOos: 4 }), "Late or out of order"), "7");
});

test("bitrates are written in kbit/s, rounded", () => {
  setLocale("en");
  assert.equal(value(metrics({ rxBitrate: 64100, txBitrate: 66040 }), "Bitrate in / out (kbit/s)"), "64 / 66");
  assert.equal(value(metrics({ rxBitrate: 400, txBitrate: 0 }), "Bitrate in / out (kbit/s)"), "0 / 0");
});

test("no reading is not a reading of zeroes", () => {
  // The engine's counters are all `u32`, so "nothing measured yet" and "nothing
  // went wrong" are the same value there. For the panel they are not: a call
  // whose media is still coming up has not earned a row of zeroes.
  assert.deepEqual(metricRows(null), []);
  // But a call that has been measured and lost nothing does show zeroes.
  assert.equal(value(metrics({ jbufLost: 0, jbufLate: 0, jbufOos: 0 }), "Lost frames"), "0");
});

test("every word follows the language, and the numbers do not", () => {
  setLocale("fr");
  const fr = metricRows(metrics({ secure: false }));
  assert.equal(fr[0]!.label, "Codec émis");
  assert.equal(fr[1]!.value, "non chiffré");
  assert.equal(fr[1]!.label, "Chiffrement");
  setLocale("en");
  const en = metricRows(metrics({ secure: false }));
  assert.equal(en[0]!.label, "Sending codec");
  assert.equal(en[1]!.value, "not encrypted");
  // The codec is the engine's spelling in both, because it is a name and not a
  // word.
  assert.equal(fr[0]!.value, en[0]!.value);
  setLocale("fr");
});

const call = (id: string): CallDto => ({
  id,
  accountId: "1",
  accountAddress: "sip:alice@example.com",
  peer: `sip:peer-${id}@example.com`,
  state: { kind: "active" },
  muted: false,
  held: false,
  consultation: null,
});

test("each call reads only its own metrics", () => {
  const readings = new Map([
    ["1", metrics({ rxPackets: 1 })],
    ["2", metrics({ rxPackets: 2 })],
  ]);

  assert.equal(metricsForCall(readings, call("1"))?.rxPackets, 1);
  assert.equal(metricsForCall(readings, call("2"))?.rxPackets, 2);
  assert.equal(metricsForCall(readings, null), null);
});

test("metrics are pruned when their call leaves the snapshot", () => {
  const readings = new Map([
    ["1", metrics({ rxPackets: 1 })],
    ["2", metrics({ rxPackets: 2 })],
  ]);

  pruneMetrics(readings, [call("2")]);

  assert.deepEqual([...readings.keys()], ["2"]);
});
