import { test } from "node:test";
import assert from "node:assert/strict";

import { fmtDuration, fmtTime, dayLabel, initials } from "./format.ts";
import { setLocale } from "./i18n.ts";

// Tests that read a formatted date name the language they expect, so the order
// they happen to run in cannot decide the answer.

test("a short duration reads in seconds", () => {
  assert.equal(fmtDuration(8), "8s");
  assert.equal(fmtDuration(22), "22s");
  assert.equal(fmtDuration(59), "59s");
});

test("a long duration reads in minutes and seconds", () => {
  // The reference shows 1m42, not 1 min 42 s. Seconds are padded once there
  // is a minute so a column of durations lines up.
  assert.equal(fmtDuration(102), "1m42");
  assert.equal(fmtDuration(64), "1m04");
  assert.equal(fmtDuration(60), "1m00");
  assert.equal(fmtDuration(3600), "60m00");
});

test("a call that never connected has no duration", () => {
  assert.equal(fmtDuration(null), "—");
});

test("the clock reads exactly the same in both languages", () => {
  // `HH:MM` on a 24-hour clock, fixed: a clock that cannot be read as an
  // evening hour by someone expecting a morning one. `Intl` is not asked,
  // because both shipped languages read a clock this way and a formatter per
  // locale would buy nothing a screenshot can show.
  const d = new Date(2026, 9, 10, 14, 5);
  setLocale("fr");
  assert.equal(fmtTime(d.toISOString()), "14:05");
  setLocale("en");
  assert.equal(fmtTime(d.toISOString()), "14:05");
  setLocale("fr");
});

test("every part of the clock is padded", () => {
  assert.equal(fmtTime(new Date(2026, 9, 10, 9, 5).toISOString()), "09:05");
  assert.equal(fmtTime(new Date(2026, 9, 10, 0, 0).toISOString()), "00:00");
  assert.equal(fmtTime(new Date(2026, 9, 10, 23, 59).toISOString()), "23:59");
});

test("today and yesterday are named, not dated", () => {
  const now = new Date();
  const sameDay = (offsetDays: number) => {
    const d = new Date(now);
    d.setDate(d.getDate() - offsetDays);
    return d.toISOString();
  };
  assert.equal(dayLabel(sameDay(0), now), "Aujourd'hui");
  assert.equal(dayLabel(sameDay(1), now), "Hier");
});

test("the day words are words in both languages, not formatted dates", () => {
  // They come from the table rather than from `Intl`, which would spell the
  // date out instead of saying "Today".
  const now = new Date();
  const sameDay = (offsetDays: number) => {
    const d = new Date(now);
    d.setDate(d.getDate() - offsetDays);
    return d.toISOString();
  };
  setLocale("en");
  assert.equal(dayLabel(sameDay(0), now), "Today");
  assert.equal(dayLabel(sameDay(1), now), "Yesterday");
  setLocale("fr");
});

test("an older day is written YYYY/MM/DD, the same in both languages", () => {
  // Fixed rather than spelled out: an ordered numeric date cannot be read as
  // a different day in a different country. Not the American MM/DD/YYYY,
  // which is the ambiguous reading this avoids.
  const d = new Date(2026, 9, 9);
  const now = new Date(2026, 9, 12);
  setLocale("fr");
  assert.equal(dayLabel(d.toISOString(), now), "2026/10/09");
  setLocale("en");
  assert.equal(dayLabel(d.toISOString(), now), "2026/10/09");
  setLocale("fr");
});

test("every part of the date is padded, so a column lines up", () => {
  const now = new Date(2027, 0, 5);
  assert.equal(dayLabel(new Date(2027, 0, 2).toISOString(), now), "2027/01/02");
});

test("a malformed timestamp does not render NaN", () => {
  setLocale("fr");
  assert.equal(dayLabel("not a date", new Date()), "Plus ancien");
  assert.equal(fmtTime("not a date"), "");
});

test("initials come from the name, uppercased", () => {
  assert.equal(initials("Zoé Durand"), "ZD");
  assert.equal(initials("Alice Martin"), "AM");
  assert.equal(initials("alice"), "AL");
});

test("initials fall back rather than render nothing", () => {
  assert.equal(initials(""), "?");
  assert.equal(initials("   "), "?");
  assert.equal(initials("600"), "60");
});