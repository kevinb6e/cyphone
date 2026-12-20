// What the codec card shows, and what it hands back.
//
// Two lists meet here. The engine reports the codecs this build registered;
// the account stores the order the user chose. Neither is a hardcoded table:
// a build without Opus must not offer Opus, and a build that gains one must
// not need a new release of the shell to show it.
//
// The card shows *every* codec the build has, always. baresip offers only the
// codecs named in the preference, so a codec that dropped out of the list
// could never be moved back in — the list would shrink a little each save.

import type { CodecDto } from "./types.ts";

export interface CodecRow {
  /// Engine spelling of the whole identity, e.g. `PCMU/8000/1`.
  id: string;
  /// Codec name alone, e.g. `PCMU`.
  name: string;
  /// Sample rate in Hz, from the build. Zero for a codec this build lacks.
  srate: number;
  /// Channel count, from the build.
  ch: number;
  /// Whether this build registered it. An unavailable row is shown so the
  /// user can see their order named something the engine does not have — but
  /// it is never moved and never sent back. Sending it would be a lie the
  /// user cannot see: the engine would warn and drop it.
  available: boolean;
}

const nameOf = (id: string): string => id.split("/")[0] || id;

/**
 * The order a fresh account starts with: the wideband pair first, then the two
 * narrowband ones. Matched by name rather than by full id, because the build
 * decides the sample rate and the channel count (`opus/48000/2` on a stereo
 * build, `opus/48000/1` on a mono one) and an order keyed by the full id would
 * go stale on the next baresip bump.
 */
export const DEFAULT_NAMES: readonly string[] = ["opus", "G722", "PCMA", "PCMU"];

/** The names folded once, because the engine spells them as the codecs do
 *  (`opus` is lower case, `G722` is not) and the comparison must not care. */
const DEFAULT_RANK = new Map(DEFAULT_NAMES.map((n, i) => [n.toLowerCase(), i] as const));

/** The build's codecs in the default preference, unknown codecs after them in
 *  the engine's own order. */
function defaultOrder(build: readonly CodecDto[]): string[] {
  const rank = (name: string) => DEFAULT_RANK.get(name.toLowerCase()) ?? DEFAULT_NAMES.length;
  return [...build].sort((a, b) => rank(a.name) - rank(b.name)).map((c) => c.id);
}

/**
 * The rows to display: the stored order first, then anything the build has
 * that the order did not name, then anything the order named that the build
 * does not have.
 *
 * The middle group is why the card can be used at all on a partial order:
 * those codecs are still registered and still selectable, and they have to be
 * visible to be moved.
 */
export function codecRows(
  build: readonly CodecDto[],
  preference: readonly string[],
): CodecRow[] {
  const byId = new Map(build.map((c) => [c.id, c] as const));
  const rows: CodecRow[] = [];
  const seen = new Set<string>();
  const missing: CodecRow[] = [];
  const wanted = preference.length > 0 ? preference : defaultOrder(build);

  for (const id of wanted) {
    const codec = byId.get(id);
    if (codec) {
      if (seen.has(id)) continue;
      seen.add(id);
      rows.push({ ...codec, available: true });
    } else if (!missing.some((m) => m.id === id)) {
      missing.push({ id, name: nameOf(id), srate: 0, ch: 0, available: false });
    }
  }

  for (const codec of build) {
    if (!seen.has(codec.id)) rows.push({ ...codec, available: true });
  }

  return [...rows, ...missing];
}

/**
 * The order to persist: every available row, in the order shown. Unavailable
 * rows are left out — they are there to be seen, not to be sent.
 *
 * The result is always the full set of the build's codecs, which is deliberate:
 * a preference naming only some of them disables the rest, and the card has no
 * way to say that. Reordering all of them is the feature.
 */
export function codecOrder(rows: readonly CodecRow[]): string[] {
  return rows.filter((r) => r.available).map((r) => r.id);
}
