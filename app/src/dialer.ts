// The Téléphone section: the dial field, the keypad, and the green Appeler
// button. The keypad itself is built by call-ui.ts, shared with the DTMF pad.

import { buildKeypad, playKeyTone } from "./call-ui.ts";
import { t } from "./i18n.ts";
import type { AccountDto } from "./types.ts";

/** The dial field as used here: a wa-input host in the app, a fake in tests.
 *  Only value/focus/events are touched — never the shadow input. */
export interface DialField {
  value: string | null;
  focus(): void;
  addEventListener(type: string, listener: (e: Event) => void): void;
}

export interface DialerDeps {
  input: DialField;
  /** Visibility, not `hidden`: the backspace slot stays reserved so the
   *  centered dial text does not jump sideways on the first keypress. */
  clear: { style: { visibility: string }; addEventListener(type: string, listener: () => void): void };
  pad: HTMLElement;
  call: { disabled: boolean; addEventListener(type: string, listener: () => void): void };
  hint: HTMLElement;
  placeCall: (dest: string) => void;
}

const UNREGISTERED: AccountDto = { kind: "unregistered" };

export function createDialer(deps: DialerDeps) {
  let account = UNREGISTERED;
  const text = (): string => deps.input.value ?? "";

  function paint(): void {
    const dest = text().trim();
    const registered = account.kind === "registered";
    // Never leave a disabled button unexplained: the reason is the one thing
    // that tells a new user what to do next.
    deps.call.disabled = dest === "" || !registered;
    deps.clear.style.visibility = text() === "" ? "hidden" : "visible";
    deps.hint.textContent =
      registered
        ? ""
        : account.kind === "failed"
          ? t("dialer.registrationFailed")
          : t("dialer.noAccount");
  }

  function wire(): void {
    buildKeypad(deps.pad, (key) => {
      playKeyTone(key);
      deps.input.value = text() + key;
      deps.input.focus();
      paint();
    });
    deps.call.addEventListener("click", () => deps.placeCall(text().trim()));
    deps.input.addEventListener("input", paint);
    deps.input.addEventListener("keydown", (e) => {
      if ((e as KeyboardEvent).key === "Enter") deps.placeCall(text().trim());
    });
    // One character at a time, not a clear-all: the same key the retired GTK
    // shell had, and the reason its icon is a backspace rather than an X.
    deps.clear.addEventListener("click", () => {
      deps.input.value = text().slice(0, -1);
      deps.input.focus();
      paint();
    });
  }

  return {
    wire,
    paint(next: AccountDto) {
      account = next;
      paint();
    },
    /** Put a peer in the field and focus it — redial, or a deep link. */
    prefill(dest: string) {
      deps.input.value = dest;
      deps.input.focus();
      paint();
    },
  };
}