// The tab bar's section list and its shortcut rule.
//
// Folds in what was `tabs.ts` and `tab-shortcut.ts`; the shortcut rule is the
// part that has to stay tested — it once accepted only ⌘, so Windows and Linux
// had no shortcut at all. The tab bar is one row of five entries, so there is
// nothing to collapse and no second level to reveal.

import { icon } from "./components.ts";
import { t, type StringKey } from "./i18n.ts";

export type SectionId = "dialer" | "history" | "contacts" | "journal" | "settings";

export interface Section {
  id: SectionId;
  /** The table key, not the label: a label resolved at import would be frozen
   *  in the language the app happened to start in. */
  labelKey: StringKey;
  icon: string;
}

/** The order is the shortcut order and the tab order: ⌘2 is the second entry
 *  here, and the third entry is the third tab. */
export const SECTIONS: readonly Section[] = [
  { id: "dialer", labelKey: "section.dialer", icon: "phone" },
  { id: "history", labelKey: "section.history", icon: "clock" },
  { id: "contacts", labelKey: "section.contacts", icon: "people" },
  { id: "journal", labelKey: "section.journal", icon: "log" },
  { id: "settings", labelKey: "section.settings", icon: "gear" },
];

export function sectionByIndex(i: number): SectionId | null {
  return SECTIONS[i]?.id ?? null;
}

/**
 * The section index a keypress selects, or null if it selects nothing.
 *
 * macOS takes ⌘ and nothing else; everywhere else takes Ctrl and nothing
 * else (ui-shell spec). Alt excludes on both, because Alt+1 on Linux is a
 * workspace switch and this app is not going to fight it for the key.
 */
export function shortcutIndex(
  e: { key: string; metaKey: boolean; ctrlKey: boolean; altKey: boolean },
  isMac: boolean,
): number | null {
  if (e.altKey) return null;
  if (isMac ? !e.metaKey || e.ctrlKey : !e.ctrlKey || e.metaKey) return null;
  if (e.key.length !== 1 || e.key < "1" || e.key > "9") return null;
  const index = Number(e.key) - 1;
  return index < SECTIONS.length ? index : null;
}

/// The Tauri webview reports the host OS in its user agent, so the platform's
/// own modifier needs nothing added to the sidecar.
export function isMacHost(ua: string): boolean {
  return ua.includes("Mac");
}

// --- live navigation state -------------------------------------------------

let current: SectionId = "dialer";
let onSwitch: (s: SectionId) => void = () => {};

export function currentSection(): SectionId {
  return current;
}

export function onSectionSwitch(fn: (s: SectionId) => void): void {
  onSwitch = fn;
}

export function switchSection(id: SectionId): void {
  current = id;
  markActive(id);
  onSwitch(id);
}

/** Mark the current tab, and only it. Split out because the tab bar is
 *  rebuilt when the language changes, and a rebuilt bar has no current entry
 *  until this runs again. */
export function markActive(id: SectionId): void {
  for (const el of document.querySelectorAll<HTMLElement>("[data-section]")) {
    const on = el.dataset.section === id;
    el.classList.toggle("active", on);
    if (on) el.setAttribute("aria-current", "page");
    else el.removeAttribute("aria-current");
  }
}

// --- rendering -------------------------------------------------------------

/** Build the tabs from SECTIONS. Derived from the list rather than written
 *  out, so adding a section is one entry in SECTIONS. */
export function buildTabs(bar: HTMLElement): void {
  bar.textContent = "";
  for (const s of SECTIONS) bar.appendChild(tab(s));
}

function tab(s: Section): HTMLElement {
  const b = document.createElement("wa-button");
  b.setAttribute("type", "button");
  b.setAttribute("appearance", "plain");
  b.setAttribute("variant", "neutral");
  b.className = "tab";
  b.dataset.section = s.id;
  // The stack is a light-DOM wrapper: WA's internal button row layout cannot
  // be overridden from outside (::part flex rules lose to the shadow tree),
  // so icon-over-label stacking is ours to declare here.
  const stack = document.createElement("span");
  stack.className = "tab-stack";
  stack.appendChild(icon(s.icon));
  const label = document.createElement("span");
  label.className = "tab-label";
  label.textContent = t(s.labelKey);
  stack.appendChild(label);
  b.appendChild(stack);
  // Wired here rather than in one pass afterwards, so rebuilding the bar for
  // a language change cannot leave tabs that look right and do nothing.
  b.addEventListener("click", () => switchSection(s.id));
  return b;
}

export function wireNav(): void {
  const ua = typeof navigator === "undefined" ? "" : navigator.userAgent;
  const isMac = isMacHost(ua);
  document.addEventListener("keydown", (e) => {
    const idx = shortcutIndex(e, isMac);
    if (idx === null) return;
    const id = sectionByIndex(idx);
    if (id === null) return;
    e.preventDefault();
    switchSection(id);
  });
  switchSection("dialer");
}

/**
 * Redraw the tabs after the language changed.
 *
 * The bar is rebuilt, its labels and its accessible names with it. The
 * listeners are not touched: each tab is wired as `buildTabs` creates it.
 */
export function repaintNav(bar: HTMLElement): void {
  buildTabs(bar);
  markActive(current);
}
