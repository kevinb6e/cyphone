// error-log spec: the section renders what the shell recorded, and every word
// in it is looked up when it is drawn rather than stored — which is what lets
// an entry recorded in French read in English.

import { test } from "node:test";
import assert from "node:assert/strict";

import { setLocale } from "./i18n.ts";
import { createJournal, journalRows } from "./journal.ts";
import type { JournalCall, JournalEntry, JournalFailure } from "./types.ts";

const failure = (over: Partial<JournalFailure> = {}): JournalEntry => ({
  kind: "failure",
  at: "2026-10-11T09:05:00Z",
  code: null,
  detail: null,
  ...over,
});

const call = (over: Partial<JournalCall> = {}): JournalEntry => ({
  kind: "call",
  at: "2026-10-11T09:05:00Z",
  peer: "600",
  direction: "outgoing",
  seconds: 102,
  codec: "opus/48000/2",
  secure: true,
  ...over,
});

test("a failure row carries the time and the failure", () => {
  const rows = journalRows([
    failure({ code: "error.password", detail: "a password is required" }),
  ]);
  assert.equal(rows.length, 1);
  assert.equal(rows[0]!.text, "Mot de passe manquant ou illisible (a password is required)");
  assert.ok(rows[0]!.time.startsWith("2026/10/11 "), rows[0]!.time);
});

test("an entry's phrase is looked up now, not stored then", () => {
  const rows = () => journalRows([failure({ code: "error.accountRefused", detail: null })]);
  setLocale("fr");
  assert.equal(rows()[0]!.text, "Le compte a été refusé");
  setLocale("en");
  assert.equal(rows()[0]!.text, "The account was refused");
  setLocale("fr");
});

test("a detail is passed through in whatever language it arrived", () => {
  setLocale("en");
  const rows = journalRows([failure({ code: null, detail: "database is locked" })]);
  assert.equal(rows[0]!.text, "database is locked");
  setLocale("fr");
});

test("a code with no phrase in the table is shown as itself", () => {
  setLocale("fr");
  const rows = journalRows([failure({ code: "error.somethingNew", detail: null })]);
  assert.equal(rows[0]!.text, "error.somethingNew");
});

/// error-log spec: a call that connected is recorded with what it was and how
/// it went. The entry stores numbers and names; every word here is looked up.
test("a call row reads as a sentence in the app's language", () => {
  setLocale("fr");
  assert.equal(
    journalRows([call()])[0]!.text,
    "Émis · 600 · 1m42 · opus/48000/2 · chiffré",
  );
  setLocale("en");
  assert.equal(
    journalRows([call()])[0]!.text,
    "Outgoing · 600 · 1m42 · opus/48000/2 · encrypted",
  );
  setLocale("fr");
});

test("an incoming call that was not encrypted says both", () => {
  setLocale("fr");
  const rows = journalRows([call({ direction: "incoming", secure: false })]);
  assert.equal(rows[0]!.text, "Reçus · 600 · 1m42 · opus/48000/2 · non chiffré");
});

test("a call with no codec reading says so rather than leaving a gap", () => {
  // A call that ended before the media came up has no codec. An empty field in
  // the middle of the line reads as a rendering bug.
  setLocale("en");
  const rows = journalRows([call({ codec: null, seconds: null })]);
  assert.equal(rows[0]!.text, "Outgoing · 600 · — · codec unknown · encrypted");
});

test("rows keep the order they are given, which is newest first", () => {
  // The shell hands them over newest first and the section does not re-sort:
  // one ordering, decided where the entries are made, not two that can differ.
  const rows = journalRows([
    failure({ code: "c" }),
    call({ peer: "b" }),
    failure({ code: "a" }),
  ]);
  assert.deepEqual(
    rows.map((r) => r.text),
    ["c", "Outgoing · b · 1m42 · opus/48000/2 · encrypted", "a"],
  );
});

test("an empty journal has no rows, which is how the section knows", () => {
  assert.deepEqual(journalRows([]), []);
});

test("an unparsable stamp is shown as it arrived rather than dropped", () => {
  // A log line is worth more mangled than missing.
  assert.equal(journalRows([failure({ at: "whenever" })])[0]!.time, "whenever");
});

// The journal's load state: one value, so a failed read never paints as an
// empty journal and a repaint cannot bring the empty state back over it.

class FakeEl {
  children: FakeEl[] = [];
  className = "";
  hidden = false;
  disabled = false;
  private ownText = "";
  private attrs = new Map<string, string>();
  private listeners = new Map<string, Array<() => void>>();
  readonly tagName: string;

  constructor(tagName: string) {
    this.tagName = tagName;
  }

  get textContent(): string {
    return this.ownText + this.children.map((c) => c.textContent).join("");
  }

  set textContent(v: string | null) {
    this.ownText = v ?? "";
    this.children = [];
  }

  setAttribute(name: string, value: string): void {
    this.attrs.set(name, value);
  }

  appendChild(child: FakeEl): FakeEl {
    this.children.push(child);
    return child;
  }

  append(...nodes: FakeEl[]): void {
    this.children.push(...nodes);
  }

  addEventListener(type: string, listener: () => void): void {
    const list = this.listeners.get(type) ?? [];
    list.push(listener);
    this.listeners.set(type, list);
  }

  click(): void {
    for (const fn of this.listeners.get("click") ?? []) fn();
  }

  findByText(tag: string, text: string): FakeEl | null {
    if (this.tagName === tag && this.textContent.includes(text)) return this;
    for (const c of this.children) {
      const hit = c.findByText(tag, text);
      if (hit) return hit;
    }
    return null;
  }
}

(globalThis as { document?: unknown }).document = {
  createElement: (tag: string) => new FakeEl(tag),
  createElementNS: (_ns: string, tag: string) => new FakeEl(tag),
};

function makeJournal(load: () => Promise<JournalEntry[]>) {
  setLocale("en");
  const list = new FakeEl("div");
  const empty = new FakeEl("p");
  empty.hidden = true;
  const clearButton = new FakeEl("button");
  const journal = createJournal({
    list: list as unknown as HTMLElement,
    empty: empty as unknown as HTMLElement,
    clearButton,
    load,
    clear: async () => {},
    confirm: async () => true,
  });
  return { journal, list, empty, clearButton };
}

test("before the first read lands, the journal does not claim nothing failed", () => {
  const { journal, list, empty, clearButton } = makeJournal(async () => []);
  journal.paint();
  assert.equal(empty.hidden, true);
  assert.equal(list.textContent, "");
  assert.equal(clearButton.disabled, true);
});

test("a failed read shows the failure with retry, before and after a repaint", async () => {
  const { journal, list, empty, clearButton } = makeJournal(async () => {
    throw new Error("core down");
  });
  await journal.refresh();
  assert.ok(list.textContent.includes("The journal could not be read."), list.textContent);
  assert.ok(list.findByText("wa-button", "Retry"), "retry button present");
  assert.equal(empty.hidden, true);
  assert.equal(clearButton.disabled, true);

  journal.paint();
  assert.ok(list.textContent.includes("The journal could not be read."), list.textContent);
  assert.ok(list.findByText("wa-button", "Retry"), "retry button still present after repaint");
  assert.equal(empty.hidden, true);
});

test("retrying a failed read lands on the empty state when the journal is empty", async () => {
  let down = true;
  const { journal, list, empty } = makeJournal(async () => {
    if (down) throw new Error("core down");
    return [];
  });
  await journal.refresh();
  const retry = list.findByText("wa-button", "Retry");
  assert.ok(retry);
  down = false;
  retry.click();
  await new Promise((r) => setTimeout(r, 0));
  assert.equal(empty.hidden, false);
  assert.equal(list.textContent, "");
});

test("refreshing a ready journal keeps its rows on screen while the read is in flight", async () => {
  let release: (entries: JournalEntry[]) => void = () => {};
  let pendingRead = false;
  const { journal, list, empty, clearButton } = makeJournal(async () => {
    if (pendingRead) {
      return await new Promise<JournalEntry[]>((resolve) => {
        release = resolve;
      });
    }
    return [failure({ detail: "database is locked" })];
  });
  await journal.refresh();
  assert.ok(list.textContent.includes("database is locked"), list.textContent);
  assert.equal(clearButton.disabled, false);

  pendingRead = true;
  const pending = journal.refresh();
  // A repaint landing mid-refresh must not blank the rows already on
  // screen: only the first load shows the loading state.
  journal.paint();
  assert.ok(
    list.textContent.includes("database is locked"),
    `rows blanked mid-refresh: ${list.textContent}`,
  );
  assert.equal(empty.hidden, true, "ready rows stay shown, not the empty state");
  assert.equal(clearButton.disabled, false);

  release([]);
  await pending;
  assert.equal(empty.hidden, false, "the landed empty read shows the empty state");
});

test("a read failing after a ready journal replaces it with the failed state, once it lands", async () => {
  let fail: (e: unknown) => void = () => {};
  let mode: "ready" | "pending" = "ready";
  const { journal, list, clearButton } = makeJournal(async () => {
    if (mode === "ready") return [failure({ detail: "database is locked" })];
    return await new Promise<JournalEntry[]>((_resolve, reject) => {
      fail = reject;
    });
  });
  await journal.refresh();
  assert.ok(list.textContent.includes("database is locked"), list.textContent);

  mode = "pending";
  const pending = journal.refresh();
  journal.paint();
  assert.ok(list.textContent.includes("database is locked"), "ready rows stay during the re-read");
  assert.equal(clearButton.disabled, false);

  fail(new Error("core down"));
  await pending;
  assert.ok(list.textContent.includes("The journal could not be read."), list.textContent);
  assert.equal(clearButton.disabled, true);
});

test("an empty but successful read still shows the empty state, repaint included", async () => {
  const { journal, list, empty } = makeJournal(async () => []);
  await journal.refresh();
  assert.equal(empty.hidden, false);
  assert.equal(list.textContent, "");
  journal.paint();
  assert.equal(empty.hidden, false);
  assert.equal(list.findByText("wa-button", "Retry"), null);
});
