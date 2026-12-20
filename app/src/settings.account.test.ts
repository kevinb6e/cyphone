import assert from "node:assert/strict";
import { test } from "node:test";

import { fillAccountForm } from "./settings.ts";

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
