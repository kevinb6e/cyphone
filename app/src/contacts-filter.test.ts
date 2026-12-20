import { test } from "node:test";
import assert from "node:assert/strict";

import { filterContacts, countFavorites } from "./contacts-filter.ts";
import type { ContactDto } from "./types.ts";

const c = (id: number, name: string, number: string, favorite: boolean): ContactDto => ({
  id,
  name,
  number,
  favorite,
});

const book: ContactDto[] = [
  c(1, "Zoé Durand", "2001", false),
  c(2, "Alice Martin", "1001", true),
  c(3, "Alice", "0601234567", false),
];

test("Tous returns every contact", () => {
  assert.equal(filterContacts(book, "all").length, 3);
});

test("Favoris returns only the marked contacts", () => {
  const favorites = filterContacts(book, "favorites");
  assert.equal(favorites.length, 1);
  assert.equal(favorites[0]!.name, "Alice Martin");
});

test("a query narrows by name or by number", () => {
  assert.equal(filterContacts(book, "all", "zoe").length, 1);
  assert.equal(filterContacts(book, "all", "1001").length, 1);
  assert.equal(filterContacts(book, "all", "zzz").length, 0);
});

test("a query that matches nothing is empty, not an error", () => {
  assert.deepEqual(filterContacts(book, "all", "zzz"), []);
});

test("the filter and the query compose", () => {
  assert.equal(filterContacts(book, "favorites", "alice").length, 1);
  assert.equal(filterContacts(book, "favorites", "zoe").length, 0);
});

test("the query is trimmed and case-insensitive", () => {
  assert.equal(filterContacts(book, "all", "  ZOE  ").length, 1);
  assert.equal(filterContacts(book, "all", "durand").length, 1);
});

test("the favourites count is over the whole book, not the filtered list", () => {
  assert.equal(countFavorites(book), 1);
  assert.equal(filterContacts(book, "all", "martin").length, 1);
  assert.equal(countFavorites(book), 1);
});

test("an empty book is not an error", () => {
  assert.deepEqual(filterContacts([], "all"), []);
  assert.equal(countFavorites([]), 0);
});

test("filtering does not mutate the book", () => {
  const before = [...book];
  filterContacts(book, "favorites", "x");
  assert.deepEqual(book, before);
});