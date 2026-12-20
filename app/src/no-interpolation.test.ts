// ui-shell spec: a value from outside the app — a peer address, a contact
// name, a history entry — must be rendered as text and cannot introduce
// markup or script. Every value goes through textContent; an innerHTML
// assignment may only carry static markup.
import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";

const FILES = ["main.ts", "history.ts", "contacts.ts", "components.ts", "dialer.ts", "call-ui.ts", "settings.ts"];

/// Every module that builds DOM, plus the ones that render text into it.
const DOM_FILES = [...FILES, "account-card.ts", "account-status.ts", "nav.ts", "format.ts", "notice.ts", "journal.ts", "diagnostics.ts", "codec-model.ts", "peer.ts"];

test("no innerHTML assignment interpolates a value", () => {
  for (const file of FILES) {
    const src = readFileSync(new URL(file, import.meta.url), "utf8");
    for (const m of src.matchAll(/innerHTML\s*=\s*([^;]*);/g)) {
      assert.ok(
        !m[1]!.includes("${"),
        `${file}: innerHTML must carry static markup only, found:\n${m[0]}`,
      );
    }
  }
});

test("no translated element wraps a form control", () => {
  // applyI18n sets `textContent`, which replaces every child. A <label
  // data-i18n="..."> around an <input> therefore deletes the input — the
  // settings form rendered eight labels and no fields, and nothing in the
  // markup looked wrong.
  const html = readFileSync(new URL("../index.html", import.meta.url), "utf8");
  const offenders = [...html.matchAll(/<([\w-]+)[^>]*\bdata-i18n\b[^>]*>([\s\S]*?)<\/\1>/g)]
    .filter((m) => /<(input|select|textarea|wa-input|wa-select|wa-switch|wa-textarea)\b/.test(m[2]!))
    .map((m) => m[1]);
  assert.deepEqual(offenders, [], `data-i18n element wraps a form control: ${offenders.join(", ")}`);
});

test("no user-visible string is written into the markup", () => {
  // index.html is structure only: every visible string comes from the one
  // table in i18n.ts (app-i18n spec). Text between a > and a < is a literal.
  // `data-no-i18n` is the one escape hatch, for names that are spelled the
  // same in every language (UDP, TCP, TLS) — it is greppable on purpose,
  // rather than a hole in the regex.
  const html = readFileSync(new URL("../index.html", import.meta.url), "utf8");
  const body = html.slice(html.indexOf("<body>"));
  const scanned = body.replace(/<([\w-]+)[^>]*\bdata-no-i18n\b[^>]*>[\s\S]*?<\/\1>/g, "");
  const literals = [...scanned.matchAll(/>([^<>{}]*[A-Za-zÀ-ÿ][^<>{}]*)</g)]
    .map((m) => m[1]!.trim())
    .filter((s) => s !== "");
  assert.deepEqual(literals, [], `index.html has literal text: ${literals.join(" | ")}`);
});

test("no user-visible attribute is written into the markup", () => {
  // The markup check above reads text between a `>` and a `<`, so an
  // attribute walks straight past it: the banner's close button shipped with
  // `aria-label="Fermer"` and stayed French in English. Accessible names and
  // placeholders come from `data-i18n-aria` and `data-i18n-placeholder`.
  const html = readFileSync(new URL("../index.html", import.meta.url), "utf8");
  const offenders = [...html.matchAll(/(?<!data-i18n-)\b(title|aria-label|placeholder|alt)="([^"]+)"/g)]
    .map((m) => `${m[1]}="${m[2]}"`);
  assert.deepEqual(offenders, [], `index.html has a literal attribute: ${offenders.join(", ")}`);
});

test("no module writes a user-visible literal", () => {
  // Every string the app shows comes from the table, and a literal assigned to
  // text or to an accessible name is the one kind of untranslated string the
  // markup checks cannot see — it never appears in index.html. Values built
  // from `t()` or from an interpolation are the point; anything else is prose
  // that will stay French in English.
  const ASSIGNMENTS = [
    /\.(?:textContent|innerText|placeholder|title)\s*=\s*([^;\n]+)/g,
    /setAttribute\(\s*"((?:aria-label|title|placeholder))"\s*,\s*([^)\n]+)/g,
  ];
  const prose: string[] = [];
  for (const file of DOM_FILES) {
    const src = readFileSync(new URL(file, import.meta.url), "utf8");
    for (const pattern of ASSIGNMENTS) {
      for (const m of src.matchAll(pattern)) {
        const value = (m[2] ?? m[1]!).trim();
        // A variable or a call is already translated or is data; only a
        // literal is a string that can be wrong. Clearing a node, or handing
        // it a `t()` lookup or an interpolation, is what all of these are for.
        if (!/^["'`]/.test(value)) continue;
        if (/^(""|''|``)$/.test(value)) continue;
        if (value.includes("t(") || value.includes("${")) continue;
        prose.push(`${file}: ${value}`);
      }
    }
  }
  assert.deepEqual(prose, [], `untranslated text written into the DOM:\n  ${prose.join("\n  ")}`);
});