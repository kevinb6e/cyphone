// The Historique section's load state: one value decides what paints, so a
// failed read cannot show as an empty list and a repaint cannot resurrect
// chip counts over a failure.

import { test } from "node:test";
import assert from "node:assert/strict";

import { api } from "./api.ts";
import { createHistory } from "./history.ts";
import { setLocale } from "./i18n.ts";
import type { RecentCallDto } from "./types.ts";

class FakeEl {
  children: FakeEl[] = [];
  className = "";
  hidden = false;
  disabled = false;
  dataset: Record<string, string> = {};
  title = "";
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

  appendChild<T extends FakeEl>(child: T): T {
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

const asEl = (el: FakeEl) => el as unknown as HTMLElement;

function makeHistory() {
  setLocale("en");
  const list = new FakeEl("div");
  const chips = new FakeEl("div");
  const cap = new FakeEl("p");
  cap.hidden = true;
  const clearButton = new FakeEl("button");
  const history = createHistory({
    list: asEl(list),
    chips: asEl(chips),
    search: { value: null, addEventListener: () => {} },
    cap: asEl(cap),
    clearButton,
    clear: async () => {},
    confirm: async () => true,
    fail: () => {},
    redial: () => {},
  });
  return { history, list, chips, cap, clearButton };
}

const stubRecents = (impl: () => Promise<RecentCallDto[]>) => {
  api.getRecents = impl;
};

test("before the first read lands, nothing paints as empty or failed", () => {
  const { history, list, chips, clearButton } = makeHistory();
  history.paint();
  assert.equal(list.textContent, "");
  assert.equal(chips.textContent, "");
  assert.equal(clearButton.disabled, true);
});

test("a failed read shows the failure with retry, before and after a repaint", async () => {
  stubRecents(async () => {
    throw new Error("core down");
  });
  const { history, list, chips, cap, clearButton } = makeHistory();
  await history.refresh();
  assert.ok(list.textContent.includes("History could not be loaded."), list.textContent);
  assert.ok(list.findByText("wa-button", "Retry"), "retry button present");
  assert.equal(chips.textContent, "");
  assert.equal(cap.hidden, true);
  assert.equal(clearButton.disabled, true);

  history.paint();
  assert.ok(list.textContent.includes("History could not be loaded."), list.textContent);
  assert.ok(list.findByText("wa-button", "Retry"), "retry button still present after repaint");
  assert.equal(chips.textContent, "", "repaint must not resurrect chip counts over the failure");
  assert.equal(cap.hidden, true);
  assert.equal(clearButton.disabled, true);
});

test("retrying a failed read lands on the empty state when the list is empty", async () => {
  let down = true;
  stubRecents(async () => {
    if (down) throw new Error("core down");
    return [];
  });
  const { history, list } = makeHistory();
  await history.refresh();
  const retry = list.findByText("wa-button", "Retry");
  assert.ok(retry);
  down = false;
  retry.click();
  await new Promise((r) => setTimeout(r, 0));
  assert.ok(list.textContent.includes("No calls."), list.textContent);
  assert.ok(!list.textContent.includes("could not be loaded"), list.textContent);
});

test("refreshing a ready list keeps chips and list on screen while the read is in flight", async () => {
  stubRecents(async () => []);
  const { history, list, chips } = makeHistory();
  await history.refresh();
  assert.ok(chips.textContent.includes("All"), chips.textContent);
  assert.ok(list.textContent.includes("No calls."), list.textContent);

  let release: (rows: RecentCallDto[]) => void = () => {};
  stubRecents(
    () =>
      new Promise<RecentCallDto[]>((resolve) => {
        release = resolve;
      }),
  );
  const pending = history.refresh();
  // A repaint landing mid-refresh (a search keystroke, say) must not blank
  // what is already on screen: only the first load shows the loading state.
  history.paint();
  assert.ok(chips.textContent.includes("All"), `chips blanked mid-refresh: ${chips.textContent}`);
  assert.ok(list.textContent.includes("No calls."), list.textContent);

  release([]);
  await pending;
  assert.ok(chips.textContent.includes("All"), chips.textContent);
});

test("a read failing after a ready list replaces it with the failed state, once it lands", async () => {
  stubRecents(async () => []);
  const { history, list, chips } = makeHistory();
  await history.refresh();

  let fail: (e: unknown) => void = () => {};
  stubRecents(
    () =>
      new Promise<RecentCallDto[]>((_resolve, reject) => {
        fail = reject;
      }),
  );
  const pending = history.refresh();
  history.paint();
  assert.ok(chips.textContent.includes("All"), "ready list stays while the re-read is in flight");

  fail(new Error("core down"));
  await pending;
  assert.ok(list.textContent.includes("History could not be loaded."), list.textContent);
  assert.equal(chips.textContent, "");
});

test("an empty but successful read still shows the empty state, repaint included", async () => {
  stubRecents(async () => []);
  const { history, list, chips } = makeHistory();
  await history.refresh();
  assert.ok(list.textContent.includes("No calls."), list.textContent);
  assert.equal(list.findByText("wa-button", "Retry"), null);
  assert.ok(chips.textContent.includes("All"), chips.textContent);
  history.paint();
  assert.ok(list.textContent.includes("No calls."), list.textContent);
});
