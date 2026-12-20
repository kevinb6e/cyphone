// Direction filtering, counting and date grouping for the Historique section.
//
// Pure: the same list in, the same view out, no DOM and no IPC. Every count
// is taken over the *whole* list, never over the filtered one — a chip that
// counted after filtering would collapse to 1 the moment another chip is
// picked, which is what makes a chip bar unreadable.

import { dayLabel } from "./format.ts";
import type { RecentCallDto } from "./types.ts";

export type HistoryFilter = "all" | "missed" | "outgoing" | "incoming";

export const FILTERS: readonly HistoryFilter[] = ["all", "missed", "outgoing", "incoming"] as const;

export type DirectionCounts = Record<HistoryFilter, number>;

export function countByDirection(list: RecentCallDto[]): DirectionCounts {
  const counts: DirectionCounts = { all: list.length, missed: 0, outgoing: 0, incoming: 0 };
  for (const c of list) counts[c.direction] += 1;
  return counts;
}

export function filterByDirection(list: RecentCallDto[], filter: HistoryFilter): RecentCallDto[] {
  return filter === "all" ? [...list] : list.filter((c) => c.direction === filter);
}

export interface DayGroup {
  label: string;
  calls: RecentCallDto[];
}

/**
 * Group under a date header, newest day first.
 *
 * The core has no date-range query, so grouping happens here rather than in
 * SQL; at the 200-row cap the list is short enough that the difference is not
 * measurable. A copy is sorted by timestamp first, because grouping on label
 * equality alone would emit the same day twice if two calls on one day ever
 * straddle another day — and a caller that changes the sort should not be able
 * to make the headers lie.
 */
export function groupByDay(list: RecentCallDto[], now: Date = new Date()): DayGroup[] {
  const ordered = [...list].sort((a, b) => Date.parse(b.startedAt) - Date.parse(a.startedAt));
  const groups: DayGroup[] = [];
  for (const c of ordered) {
    const label = dayLabel(c.startedAt, now);
    const last = groups[groups.length - 1];
    if (last && last.label === label) last.calls.push(c);
    else groups.push({ label, calls: [c] });
  }
  return groups;
}