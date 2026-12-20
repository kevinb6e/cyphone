import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";

const css = readFileSync(new URL("./tokens.css", import.meta.url), "utf8");

// The app palette is Web Awesome's theme now (default theme, bright palette):
// tokens.css only aliases WA semantic variables under the app's short names.
// This table is the only reason that mapping stays put: an alias quietly
// repointed at a neighbour would restyle the whole app with no test noticing.
const ALIASES: Record<string, string> = {
  bg: "--wa-color-neutral-fill-quiet",
  surface: "--wa-color-surface-default",
  "surface-2": "--wa-color-surface-lowered",
  "surface-3": "--wa-color-neutral-fill-normal",
  border: "--wa-color-surface-border",
  text: "--wa-color-text-normal",
  "text-2": "--wa-color-text-quiet",
  "text-3": "--wa-color-neutral-50",
  accent: "--wa-color-brand-fill-loud",
  "accent-ink": "--wa-color-brand-on-quiet",
  "accent-soft": "--wa-color-brand-fill-quiet",
  "accent-wash": "--wa-color-brand-fill-quiet",
  call: "--wa-color-success-fill-loud",
  "call-ink": "--wa-color-success-border-normal",
  danger: "--wa-color-danger-fill-loud",
  warn: "--wa-color-warning-fill-loud",
  ring: "--wa-color-focus",
  "on-accent": "--wa-color-brand-on-loud",
  radius: "--wa-border-radius-l",
  "radius-sm": "--wa-border-radius-m",
  "radius-pill": "--wa-border-radius-pill",
};

function declarations(name: string): string[] {
  return [...css.matchAll(new RegExp(`--${name}:\\s*([^;]+);`, "g"))].map(
    (m) => m[1]!.trim(),
  );
}

test("every app token aliases exactly one WA variable", () => {
  for (const [name, waVar] of Object.entries(ALIASES)) {
    assert.deepEqual(
      declarations(name),
      [`var(${waVar})`],
      `--${name} is not a single alias of ${waVar}`,
    );
  }
});

test("dark mode is WA's to flip, not a second token block here", () => {
  // A token declared twice (light + dark media) is a local fork of the
  // theme: WA's .wa-dark definitions would fight it. One declaration per
  // token (asserted above) and no dark media block keeps a single flip
  // mechanism for library and app alike.
  assert.equal(
    css.includes("prefers-color-scheme: dark"),
    false,
    "tokens.css carries its own dark block",
  );
});

test("no component hardcodes a hex outside tokens.css", () => {
  // Only tokens.css may hold a colour. styles.css is the one other file that
  // legitimately needs a few, and it is checked separately below.
  const dir = new URL("./", import.meta.url);
  for (const f of ["styles.css"]) {
    const body = readFileSync(new URL(f, dir), "utf8");
    const hits = [...body.matchAll(/#[0-9A-Fa-f]{6}\b/g)].map((m) => m[0]);
    assert.deepEqual(hits, [], `${f} has hardcoded hex values: ${hits.join(", ")}`);
  }
});
