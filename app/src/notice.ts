// The one notice on screen.
//
// Showing a second replaces the first — there is a single element, so nothing
// can pile up — and restarts the clock, so a short notice arriving after a
// long one does not inherit the long one's deadline.

import { t } from "./i18n.ts";

const ERROR_MS = 20_000;

let banner: HTMLElement;
let bannerText: HTMLElement;
let timer: ReturnType<typeof setTimeout> | null = null;

/**
 * A notice from the core, as one line.
 *
 * The shell sends a code for the half of the message it wrote and the text it
 * was handed for the half it did not — an engine message, a file error. The
 * code is translated here; the detail is passed through in whatever language
 * it arrived, which is the only honest thing to do with it (app-i18n spec).
 */
export function noticeText(code: string | null, detail: string | null): string {
  const phrase = code ? t(code) : "";
  if (!detail) return phrase;
  return phrase === "" ? detail : `${phrase} (${detail})`;
}

export function bindBanner(el: HTMLElement, text: HTMLElement): void {
  banner = el;
  bannerText = text;
  // The cross is inside the notice, so its click bubbles to this one handler
  // and needs no wiring of its own — which also means a keyboard user gets it
  // for free, since a focused button fires click on Enter and Space.
  banner.addEventListener("click", dismiss);
}

export function showBanner(text: string, ms = 6000): void {
  bannerText.textContent = text;
  banner.hidden = false;
  if (timer) clearTimeout(timer);
  timer = setTimeout(dismiss, ms);
}

/// Anything that went wrong. Longer than an ordinary notice, because a failure
/// is the one worth reading, and the one most likely to have happened while
/// the user was looking somewhere else.
export function showError(text: string): void {
  showBanner(text, ERROR_MS);
}

/// A rejected command, as one line.
///
/// The shell sends a code for the half of the failure it wrote and the text it
/// was handed for the half it did not — the engine's words, the filesystem's,
/// SQLite's. The code is translated here; the detail is passed through in
/// whatever language it arrived in, which is the only honest thing to do with
/// it (app-i18n spec). A plain string is also accepted, because a rejection
/// from outside the command surface has no code to carry.
export function showErr(err: unknown): void {
  showError(errText(err));
}

/** The same decision as `showErr`, without the DOM — so it can be tested. */
export function errText(err: unknown): string {
  if (isUiError(err)) return noticeText(err.code, err.detail);
  return String(err);
}

function isUiError(err: unknown): err is { code: string | null; detail: string | null } {
  return (
    typeof err === "object" &&
    err !== null &&
    !Array.isArray(err) &&
    "code" in err &&
    "detail" in err
  );
}

export function dismiss(): void {
  banner.hidden = true;
  if (timer) {
    clearTimeout(timer);
    timer = null;
  }
}