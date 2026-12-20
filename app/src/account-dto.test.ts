// Keep the shell's account DTO in step with the core's serialization. This
// is the FFI-into-a-shell boundary check, done without a compiler bridge:
// the core's Rust field names are read off the structs, converted to
// camelCase (both types carry `#[serde(rename_all = "camelCase")]`), and
// compared with the TS interfaces.
import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";

const persistence = readFileSync(
  new URL("../../crates/softphone-core/src/persistence.rs", import.meta.url),
  "utf8",
);
const config = readFileSync(
  new URL("../../crates/softphone-core/src/config.rs", import.meta.url),
  "utf8",
);
const tauriModel = readFileSync(new URL("../src-tauri/src/model.rs", import.meta.url), "utf8");
const ts = readFileSync(new URL("./types.ts", import.meta.url), "utf8");

function structBody(src: string, name: string): string {
  const start = new RegExp(`(?:pub struct|export interface) ${name} \\{`).exec(src);
  assert.ok(start, `no struct ${name} — did it move or rename?`);
  const end = src.slice(start.index).match(/\n\}/);
  assert.ok(end, `unterminated struct ${name}`);
  return src.slice(start.index + start[0].length, start.index + (end?.index ?? 0));
}

function fields(body: string, capture: RegExp): string[] {
  const out: string[] = [];
  for (const line of body.split("\n")) {
    const m = capture.exec(line);
    if (m) out.push(m[1]!);
  }
  return out;
}

function camel(name: string): string {
  return name.replace(/_([a-z0-9])/g, (_, c: string) => c.toUpperCase());
}

const RUST_FIELD = /^\s*pub (\w+):/;
const TS_FIELD = /^\s+(\w+)(\?)?:/;

const pairs: [name: string, rust: string[], tss: string[]][] = [
  [
    "AccountSettings",
    fields(structBody(persistence, "AccountSettings"), RUST_FIELD).map(camel),
    fields(structBody(ts, "AccountSettings"), TS_FIELD),
  ],
  [
    "AccountForm",
    fields(structBody(persistence, "AccountForm"), RUST_FIELD).map(camel),
    fields(structBody(ts, "AccountForm"), TS_FIELD),
  ],
  [
    "Forwarding",
    fields(structBody(config, "Forwarding"), RUST_FIELD).map(camel),
    fields(structBody(ts, "ForwardingDto"), TS_FIELD),
  ],
  [
    "AccountListItemDto",
    fields(structBody(tauriModel, "AccountListItemDto"), RUST_FIELD).map(camel),
    fields(structBody(ts, "AccountListItemDto"), TS_FIELD),
  ],
];

for (const [name, rustFields, tsFields] of pairs) {
  test(`the shell's ${name} interface names what the core carries`, () => {
    // A renamed or dropped field on either side reaches the form as
    // undefined, which reads as "empty" — the quiet bug this catches. JSON
    // field order is not significant, so compare as sorted sets.
    assert.deepEqual([...tsFields].sort(), [...rustFields].sort());
  });
}
