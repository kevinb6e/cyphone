// The Annuaire's load state: a failed read is stored state, so repainting
// (a search keystroke, a presence update) cannot resurrect the empty list
// over it — the failure used to be painted straight into the DOM and the
// next paint() read the cleared array as "no contacts".

import assert from "node:assert/strict";
import { test } from "node:test";

import { api } from "./api.ts";
import { createContacts } from "./contacts.ts";
import { setLocale } from "./i18n.ts";
import type { ContactDto } from "./types.ts";

class FakeEl {
  tag: string;
  children: FakeEl[] = [];
  dataset: Record<string, string> = {};
  className = "";
  hidden = false;
  title = "";
  innerHTML = "";
  #text = "";
  private bySelector = new Map<string, FakeEl>();
  private listeners = new Map<string, () => void>();
  classList = {
    add: () => {},
    remove: () => {},
    toggle: () => {},
    contains: () => false,
  };

  constructor(tag: string) {
    this.tag = tag;
  }

  // The real DOM replaces the children when textContent is assigned;
  // mirror that, so a repaint really starts from empty — a fake that kept
  // the old children would hide exactly the bug these tests exist for.
  get textContent(): string {
    return this.#text + this.children.map((c) => c.textContent).join("");
  }
  set textContent(value: string) {
    this.#text = String(value);
    this.children.length = 0;
  }

  setAttribute(_name: string, _value: string): void {}
  appendChild(child: FakeEl): FakeEl {
    this.children.push(child);
    return child;
  }
  append(...nodes: FakeEl[]): void {
    for (const n of nodes) this.appendChild(n);
  }
  addEventListener(type: string, listener: () => void): void {
    this.listeners.set(type, listener);
  }
  click(): void {
    this.listeners.get("click")?.();
  }
  querySelector(selector: string): FakeEl | null {
    // The real tree holds the matched nodes; attach the stand-in so text
    // written into it (contactRow's setText) is visible in the subtree.
    if (!this.bySelector.has(selector)) {
      const el = new FakeEl(`fake:${selector}`);
      this.bySelector.set(selector, el);
      this.appendChild(el);
    }
    return this.bySelector.get(selector)!;
  }
  querySelectorAll(_selector: string): FakeEl[] {
    return [];
  }
  focus(): void {}
  scrollIntoView(): void {}
  reset(): void {}
}

(globalThis as { document?: unknown }).document = {
  createElement: (tag: string) => new FakeEl(tag),
  createElementNS: (_ns: string, tag: string) => new FakeEl(tag),
};

function findByText(el: FakeEl, text: string): FakeEl | null {
  if (el.textContent === text) return el;
  for (const child of el.children) {
    const hit = findByText(child, text);
    if (hit) return hit;
  }
  return null;
}

const alice: ContactDto = { id: 1, name: "Alice Martin", number: "1001", favorite: true };

function harness() {
  const list = new FakeEl("div");
  const contacts = createContacts({
    list: list as unknown as HTMLElement,
    chips: new FakeEl("div") as unknown as HTMLElement,
    search: { value: "", addEventListener: () => {} },
    form: new FakeEl("form") as unknown as HTMLFormElement,
    formTitle: new FakeEl("h2") as unknown as HTMLElement,
    addButton: { addEventListener: () => {} },
    cancelButton: { addEventListener: () => {} },
    deleteButton: { hidden: true, addEventListener: () => {} },
    call: () => {},
    confirm: async () => true,
    onChanged: () => {},
    showErr: () => {},
  });
  return { contacts, list };
}

async function flush(): Promise<void> {
  await new Promise((resolve) => setTimeout(resolve, 0));
  await new Promise((resolve) => setTimeout(resolve, 0));
}

test("a failed contacts read survives repaints until a successful retry", async () => {
  setLocale("en");
  const original = api.getContacts;
  const { contacts, list } = harness();
  try {
    api.getContacts = () => Promise.reject(new Error("database is locked"));
    await contacts.refresh();
    assert.match(list.textContent, /Contacts could not be loaded\./, "the failed read is shown");

    // The bug: refresh painted the failure itself and stored nothing, so
    // the next paint (search input, presence update) read the cleared
    // array as an empty book.
    contacts.paint();
    assert.match(list.textContent, /Contacts could not be loaded\./, "still failed after a repaint");
    assert.doesNotMatch(list.textContent, /No contacts\./, "a failed read is not an empty list");

    api.getContacts = async () => [alice];
    findByText(list, "Retry")?.click();
    await flush();
    assert.match(list.textContent, /Alice Martin/, "the successful retry renders the book");
    contacts.paint();
    assert.match(list.textContent, /Alice Martin/, "and stays after a repaint");
  } finally {
    api.getContacts = original;
  }
});

test("before the first read settles, the list is loading — not empty", () => {
  setLocale("en");
  const { contacts, list } = harness();
  contacts.paint();
  assert.match(list.textContent, /Loading contacts/, "loading is its own state");
  assert.doesNotMatch(list.textContent, /No contacts\./);
});

test("an empty-but-successful read still shows the empty state, failed nowhere", async () => {
  setLocale("en");
  const original = api.getContacts;
  const { contacts, list } = harness();
  try {
    api.getContacts = async () => [];
    await contacts.refresh();
    assert.match(list.textContent, /No contacts\./);
    contacts.paint();
    assert.match(list.textContent, /No contacts\./, "empty survives a repaint as empty");
    assert.doesNotMatch(list.textContent, /could not be loaded/);
  } finally {
    api.getContacts = original;
  }
});
