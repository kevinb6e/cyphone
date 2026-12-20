import { test } from "node:test";
import assert from "node:assert/strict";

import { dialable } from "./peer.ts";

test("a full SIP address becomes its number", () => {
  assert.equal(dialable("sip:600@pbx.example.com"), "600");
});

test("a bare user@host becomes its number", () => {
  assert.equal(dialable("600@pbx.example.com"), "600");
});

test("a number with no host is already dialable", () => {
  assert.equal(dialable("600"), "600");
});

test("a scheme with no host still yields the number", () => {
  assert.equal(dialable("sip:600"), "600");
});

test("a user part that is not a number is kept", () => {
  assert.equal(dialable("sip:bob@example.com"), "bob");
});

test("tel: keeps the plus", () => {
  assert.equal(dialable("tel:+33123456789"), "+33123456789");
});

test("a port is dropped with the host", () => {
  assert.equal(dialable("sips:600@host:5060"), "600");
});

test("URI parameters are dropped", () => {
  assert.equal(dialable("sip:600@host;transport=tcp"), "600");
  assert.equal(dialable("sip:600;transport=tcp"), "600");
});

test("angle brackets are addressing, not address", () => {
  assert.equal(dialable("<sip:600@host>"), "600");
});

test("surrounding whitespace goes", () => {
  assert.equal(dialable("  sip:600@host  "), "600");
});

test("something with no user part is handed back, not emptied", () => {
  // Better a field holding a strange string the user can clear than a field
  // that silently swallowed their click.
  assert.equal(dialable("sip:@host"), "sip:@host");
  assert.equal(dialable("sip:host.example.com"), "host.example.com");
});

test("empty stays empty", () => {
  assert.equal(dialable(""), "");
  assert.equal(dialable("   "), "");
});
