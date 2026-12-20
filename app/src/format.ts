// Display formatting. Both stamps are fixed, numeric and the same in every
// language — see `numericDate` and `numericTime` for why.

import { t } from "./i18n.ts";

/** Parse a timestamp from the core. It is ISO UTC with a Z; a local-time
 *  string without a zone needs the T or the browser reads it as UTC and
 *  renders yesterday's call on today's date. */
function parse(iso: string): Date | null {
  const d = new Date(iso.replace(" ", "T"));
  return Number.isNaN(d.getTime()) ? null : d;
}

/** `1m42`, matching the reference. `null` — a call that never connected — is
 *  an em dash rather than `0s`, because `0s` reads as a call that hung up
 *  instantly. The seconds are zero-padded once there is a minute, so `64`
 *  reads `1m04` and the column of durations lines up. */
export function fmtDuration(secs: number | null): string {
  if (secs === null) return "—";
  if (secs < 60) return `${secs}s`;
  return `${Math.floor(secs / 60)}m${String(secs % 60).padStart(2, "0")}`;
}

export function fmtTime(iso: string): string {
  const d = parse(iso);
  return d ? numericTime(d) : "";
}

/// A clock time, as `HH:MM` on a 24-hour clock, in every language.
///
/// Fixed for the same reason the date is: a 24-hour clock cannot be read as an
/// evening hour by someone who expects a 12-hour one, and vice versa. Both
/// shipped languages read a clock the same way today, so asking `Intl` would buy
/// a formatter and two more locale constants for a difference nobody can see.
/// Should a locale that reads `2:05 PM` ever ship, this is where it comes back.
function numericTime(d: Date): string {
  return `${pad(d.getHours())}:${pad(d.getMinutes())}`;
}

/// A date, as `YYYY/MM/DD` in the timestamp's own local date.
///
/// Fixed, in every language, rather than following a locale's conventions: an
/// ordered numeric date cannot be read as a different day in a different
/// country, and that is the one thing a two-language app needs from a date.
/// Deliberately *not* the American `MM/DD/YYYY`, which is the ambiguous
/// reading this exists to avoid.
function numericDate(d: Date): string {
  return `${d.getFullYear()}/${pad(d.getMonth() + 1)}/${pad(d.getDate())}`;
}

const pad = (n: number) => String(n).padStart(2, "0");

/** A moment as the app writes one: the date, then the clock.
 *
 *  Used by the journal, where an entry needs both and the row has no room to
 *  be clever. An unparsable stamp is handed back as it arrived rather than
 *  dropped — a log line is worth more mangled than missing. */
export function fmtStamp(iso: string): string {
  const d = parse(iso);
  return d ? `${numericDate(d)} ${numericTime(d)}` : iso;
}

/** The date header a call sits under. Today and yesterday are named; anything
 *  older is the date itself.
 *
 *  The two words stay in the table rather than becoming arithmetic: "Aujourd'hui"
 *  is a word, not a formatting decision, and it is the only part of a heading
 *  that differs between the two languages. */
export function dayLabel(iso: string, now: Date = new Date()): string {
  const d = parse(iso);
  if (!d) return t("day.older");
  const midnight = (x: Date) => new Date(x.getFullYear(), x.getMonth(), x.getDate()).getTime();
  const days = Math.round((midnight(now) - midnight(d)) / 86_400_000);
  if (days <= 0) return t("day.today");
  if (days === 1) return t("day.yesterday");
  return numericDate(d);
}

/** Two letters for an avatar. Two words give one letter each; a single word
 *  gives its first two characters, because someone who saved a number as a
 *  contact's name ("600") should not get a lone `6`. */
export function initials(name: string): string {
  const words = name.split(/[\s@._-]+/).filter(Boolean);
  const [first, second] = words;
  if (first === undefined) return "?";
  if (second === undefined) return first.slice(0, 2).toUpperCase() || "?";
  return (first.charAt(0) + second.charAt(0)).toUpperCase();
}