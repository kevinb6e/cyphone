import assert from "node:assert/strict";
import { test } from "node:test";

import { api } from "./api.ts";
import { fillAccountForm, wireAccount } from "./settings.ts";

function formHarness(events: string[]): HTMLFormElement {
  const server = {
    focus: (options?: FocusOptions) => events.push(`focus:${options?.preventScroll}`),
    scrollIntoView: (options?: ScrollIntoViewOptions) =>
      events.push(`scroll:${options?.block}`),
  } as HTMLInputElement;
  const password = { placeholder: "" } as HTMLInputElement;
  return {
    reset: () => events.push("reset"),
    elements: {
      namedItem: (name: string) => {
        if (name === "server") return server;
        if (name === "password") return password;
        return null;
      },
    },
  } as unknown as HTMLFormElement;
}

test("revealing a new account scrolls to its server field and focuses it", () => {
  const events: string[] = [];
  const form = formHarness(events);

  fillAccountForm(form, null, true);

  assert.deepEqual(events, ["reset", "scroll:start", "focus:true"]);
});

test("an ordinary account-form refill does not steal focus", () => {
  const events: string[] = [];
  const form = formHarness(events);

  fillAccountForm(form, null);

  assert.deepEqual(events, ["reset"]);
});

test("submitting a new account whose transport select has no value sends udp", async () => {
  // wa-select reads null until an option is chosen; the core accepts only
  // udp/tcp/tls, so the form must fall back to the first option.
  const sent: { id: string | null; form: Record<string, unknown> }[] = [];
  const original = api.saveAccount;
  api.saveAccount = (async (id: string | null, form: Record<string, unknown>) => {
    sent.push({ id, form });
    return "new-account-id";
  }) as typeof api.saveAccount;
  try {
    const listeners = new Map<string, (e: Event) => Promise<void>>();
    const form = {
      addEventListener: (type: string, l: (e: Event) => Promise<void>) =>
        listeners.set(type, l),
      elements: {
        namedItem: (name: string) =>
          name === "transport"
            ? { value: null }
            : { value: name === "server" ? "sip.example.com" : name === "username" ? "alice" : "" },
      },
    } as unknown as HTMLFormElement;
    wireAccount({
      form,
      error: { hidden: true, textContent: "" } as unknown as HTMLElement,
      accountId: () => null,
      notice: () => {},
      fail: () => {},
      onSaved: () => {},
      codecs: () => ["opus"],
    });
    const submit = listeners.get("submit");
    assert.ok(submit);
    await submit({ preventDefault: () => {} } as unknown as Event);

    assert.equal(sent.length, 1);
    assert.equal(sent[0].id, null);
    assert.equal(sent[0].form.transport, "udp");
    assert.equal(sent[0].form.server, "sip.example.com");
  } finally {
    api.saveAccount = original;
  }
});
