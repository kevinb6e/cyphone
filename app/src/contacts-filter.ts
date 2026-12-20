// The Annuaire filter: Tous / Favoris, plus the search box.
//
// `ContactDto.favorite` has been persisted since the contacts table landed
// and nothing ever read it in a list. Pure, so it is tested directly.

import type { ContactDto } from "./types.ts";

export type ContactsFilter = "all" | "favorites";

/**
 * Lowercase and strip diacritics.
 *
 * A French directory is typed without accents — nobody types `zoe` with the
 * acute when searching, and every keyboard this runs on makes it awkward. So
 * `Zoé Durand` has to be found by `zoe`, and NFD + dropping the
 * combining marks is what does that. `normalize` is doing real work here, not
 * decoration.
 */
export const fold = (s: string): string =>
  s.normalize("NFD").replace(/[̀-ͯ]/g, "").trim().toLowerCase();

export function countFavorites(book: ContactDto[]): number {
  return book.reduce((n, c) => n + (c.favorite ? 1 : 0), 0);
}

export function filterContacts(
  book: ContactDto[],
  filter: ContactsFilter,
  query = "",
): ContactDto[] {
  const q = fold(query);
  return book.filter((c) => {
    if (filter === "favorites" && !c.favorite) return false;
    if (q === "") return true;
    return fold(c.name).includes(q) || fold(c.number).includes(q);
  });
}