import { test } from "node:test";
import assert from "node:assert/strict";

import { countByDirection, filterByDirection, groupByDay } from "./history-filter.ts";
import type { RecentCallDto } from "./types.ts";

const call = (id: number, direction: RecentCallDto["direction"], day: number): RecentCallDto => ({
  id,
  peer: `600${id}`,
  direction,
  startedAt: new Date(2026, 9, day, 10, 0).toISOString(),
  durationSecs: 20,
  contactName: null,
});

const history: RecentCallDto[] = [
  call(1, "outgoing", 10),
  call(2, "outgoing", 10),
  call(3, "missed", 10),
  call(4, "incoming", 9),
  call(5, "outgoing", 8),
];

test("the four counts partition the whole list", () => {
  assert.deepEqual(countByDirection(history), {
    all: 5,
    missed: 1,
    outgoing: 3,
    incoming: 1,
  });
});

test("counts are taken over the whole list, not the filtered one", () => {
  // This is the bug the chips would otherwise have: a chip whose count is
  // computed after filtering collapses to 1 the moment you pick another chip.
  const missed = filterByDirection(history, "missed");
  assert.equal(missed.length, 1);
  assert.deepEqual(countByDirection(history).outgoing, 3);
});

test("each filter returns exactly the calls it claims", () => {
  assert.equal(filterByDirection(history, "outgoing").length, 3);
  assert.equal(filterByDirection(history, "incoming").length, 1);
  assert.equal(filterByDirection(history, "all").length, 5);
});

test("filtering then grouping drops the days that have nothing left", () => {
  const missed = filterByDirection(history, "missed");
  const groups = groupByDay(missed, new Date(2026, 9, 12));
  assert.equal(groups.length, 1, "only the 10th has a missed call");
  assert.equal(groups[0]!.calls.length, 1);
});

test("grouping keeps the days in order and a day whole", () => {
  const groups = groupByDay(history, new Date(2026, 9, 12));
  assert.equal(groups.length, 3);
  assert.equal(groups[0]!.calls.length, 3, "the 10th");
  assert.equal(groups[1]!.calls.length, 1, "the 9th");
  assert.equal(groups[2]!.calls.length, 1, "the 8th");
});

test("an empty history gives four zero counts and no groups", () => {
  assert.deepEqual(countByDirection([]), { all: 0, missed: 0, outgoing: 0, incoming: 0 });
  assert.deepEqual(groupByDay([], new Date()), []);
});

test("a group is closed once its label changes", () => {
  // Two calls on the same day in different positions must land in one group,
  // not two: the header is emitted on label change, so a list that is not
  // sorted can produce a day twice.
  const unsorted: RecentCallDto[] = [call(1, "outgoing", 10), call(2, "outgoing", 8), call(3, "outgoing", 10)];
  const groups = groupByDay(unsorted, new Date(2026, 9, 12));
  assert.equal(groups.length, 2);
  assert.equal(groups[0]!.calls.length, 2);
});

test("the filter does not mutate the list it was given", () => {
  const before = [...history];
  filterByDirection(history, "missed");
  assert.deepEqual(history, before);
});