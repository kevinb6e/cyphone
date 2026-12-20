import { test } from "node:test";
import assert from "node:assert/strict";

import {
  accountCardModel,
  accountFormKey,
  accountFormSettings,
  accountPickerVisible,
  clearOutgoingSelection,
  dialableAccountId,
  draftTarget,
  formAccount,
  formAccountId,
  hasStoredAccount,
  outgoingAccount,
  outgoingIdOf,
  selectAccountId,
  selectedAccountStatus,
  storedAccounts,
  withSelectionFallback,
  type FormTarget,
} from "./account-card.ts";
import type { AccountListItemDto } from "./types.ts";

const forwarding = {
  unconditionalTarget: "",
  busyTarget: "",
  noAnswerTarget: "",
  rings: 20,
};

const registered: AccountListItemDto = {
  id: "account-a",
  server: "voip.example.com",
  username: "1001",
  displayName: "Alice Martin",
  transport: "tls",
  stunServer: null,
  codecs: ["PCMU/8000/1"],
  hasPassword: true,
  forwarding,
  position: 0,
  enabled: true,
  address: "sip:1001@voip.example.com",
  state: { kind: "registered" },
  ua: "7",
};

const disabled: AccountListItemDto = {
  ...registered,
  id: "account-b",
  username: "1002",
  displayName: null,
  position: 1,
  enabled: false,
  address: "sip:1002@voip.example.com",
  state: { kind: "unregistered" },
  ua: null,
};

test("an account row names its identity and registration state", () => {
  const m = accountCardModel(registered, registered.id);
  assert.equal(m.name, "Alice Martin");
  assert.equal(m.detail, "sip:1001@voip.example.com");
  assert.equal(m.state, "Connecté");
  assert.equal(m.stateKind, "registered");
  assert.equal(m.enabled, true);
  assert.equal(m.canDial, true);
  assert.equal(m.selected, true);
});

test("a disabled account stays visible and cannot dial", () => {
  const m = accountCardModel(disabled, registered.id);
  assert.equal(m.name, "1002");
  assert.equal(m.detail, "sip:1002@voip.example.com");
  assert.equal(m.state, "Non enregistré");
  assert.equal(m.enabled, false);
  assert.equal(m.canDial, false);
  assert.equal(m.selected, false);
});

test("a merged duplicate row is rendered as received and cannot dial", () => {
  // The core merge already withheld the owner's handle from this row; the
  // UI renders that verdict rather than re-deriving it from a snapshot.
  const duplicate: AccountListItemDto = {
    ...registered,
    id: "duplicate",
    state: { kind: "failed", code: "duplicate" },
    ua: null,
  };

  const m = accountCardModel(duplicate, null);
  assert.equal(m.state, "adresse SIP en double — enregistrement ignoré");
  assert.equal(m.stateKind, "failed");
  assert.equal(m.canDial, false);

  const ready = { kind: "ready", data: [registered, duplicate] } as const;
  assert.equal(dialableAccountId(ready, duplicate.id), null);
  assert.deepEqual(selectedAccountStatus(ready, duplicate.id)?.state, {
    kind: "failed",
    code: "duplicate",
  });
  assert.equal(dialableAccountId(ready, registered.id), "7");
});

test("selection keeps an explicit id and otherwise prefers a registered line", () => {
  assert.equal(selectAccountId([disabled, registered], disabled.id), disabled.id);
  assert.equal(selectAccountId([disabled, registered], null), registered.id);
  assert.equal(selectAccountId([disabled, registered], "missing"), registered.id);
  assert.equal(selectAccountId([disabled], null), disabled.id);
  assert.equal(selectAccountId([], null), null);
});

test("the form settings exclude live state and engine handles", () => {
  const settings = accountFormSettings(registered);
  assert.deepEqual(settings, {
    server: registered.server,
    username: registered.username,
    displayName: registered.displayName,
    transport: registered.transport,
    stunServer: registered.stunServer,
    codecs: registered.codecs,
    hasPassword: registered.hasPassword,
    forwarding: registered.forwarding,
  });
  assert.equal("id" in settings, false);
  assert.equal("state" in settings, false);
  assert.equal("ua" in settings, false);
});

test("registration updates do not change the form refill key", () => {
  const before = accountFormKey(registered);
  const after = accountFormKey({
    ...registered,
    state: { kind: "failed", code: "unreachable" },
    ua: null,
  });
  assert.equal(after, before);
  assert.notEqual(accountFormKey({ ...registered, displayName: "Changed" }), before);
  assert.equal(accountFormKey(null), "new");
});

test("the account picker shows only when a choice exists", () => {
  assert.equal(accountPickerVisible([]), false);
  assert.equal(accountPickerVisible([registered]), false);
  assert.equal(accountPickerVisible([registered, disabled]), true);
});

test("stored accounts exist only in the ready state — loading and failed are not empty lists", () => {
  const ready = { kind: "ready", data: [registered] } as const;
  const empty = { kind: "ready", data: [] } as const;
  const loading = { kind: "loading" } as const;
  const failed = { kind: "failed", error: "boom" } as const;

  assert.deepEqual(storedAccounts(ready), [registered]);
  assert.deepEqual(storedAccounts(empty), []);
  assert.deepEqual(storedAccounts(loading), []);
  assert.deepEqual(storedAccounts(failed), []);

  assert.equal(hasStoredAccount(ready), true);
  assert.equal(hasStoredAccount(empty), false);
  assert.equal(hasStoredAccount(loading), false, "not loaded yet is not 'no account'");
  assert.equal(hasStoredAccount(failed), false, "a failed read is not 'no account'");
});

test("the status line names only the explicitly selected stored account", () => {
  const ready = { kind: "ready", data: [registered, disabled] } as const;
  // No snapshot is consulted any more: before the stored list loads there
  // is no status to show, never the first snapshot account by position.
  assert.equal(selectedAccountStatus({ kind: "loading" }, registered.id), null);
  assert.equal(selectedAccountStatus({ kind: "failed", error: "boom" }, registered.id), null);
  assert.equal(selectedAccountStatus(ready, null), null, "no selection, no borrowed first line");
  assert.equal(selectedAccountStatus(ready, "missing"), null);
  assert.deepEqual(selectedAccountStatus(ready, registered.id), {
    id: "7",
    address: registered.address,
    state: { kind: "registered" },
  });
});

test("only the selected, ready, dialable line can dial — no snapshot fallback", () => {
  const ready = { kind: "ready", data: [registered, disabled] } as const;
  assert.equal(dialableAccountId(ready, registered.id), "7");
  assert.equal(dialableAccountId(ready, disabled.id), null, "a disabled selection stays un-dialable");
  assert.equal(dialableAccountId(ready, null), null, "never the first registered line by position");
  assert.equal(dialableAccountId({ kind: "loading" }, registered.id), null);
  assert.equal(dialableAccountId({ kind: "failed", error: "boom" }, registered.id), null);
});

test("the outgoing account is the explicit selection, draft or not", () => {
  // A new-account draft edits the form only: the selected registered line
  // stays the outgoing account, so header and dialer keep speaking for it.
  assert.equal(outgoingAccount([registered, disabled], registered.id), registered);
  assert.equal(outgoingAccount([registered, disabled], disabled.id), disabled);
  assert.equal(outgoingAccount([registered], "missing"), null);
});

test("the form target is one draft-or-existing value", () => {
  const existing: FormTarget = { kind: "existing", id: registered.id };
  const draft = draftTarget(existing);

  assert.deepEqual(draft, { kind: "draft", outgoingId: registered.id });
  // The draft blanks the form and its saves, never the outgoing line.
  assert.equal(formAccount([registered], draft), null);
  assert.equal(formAccount([registered], existing), registered);
  assert.equal(formAccountId(draft), null);
  assert.equal(formAccountId(existing), registered.id);
  assert.equal(formAccountId({ kind: "existing", id: null }), null);
  assert.equal(outgoingIdOf(draft), registered.id);
  assert.equal(outgoingIdOf(existing), registered.id);
  // Drafting again keeps the same outgoing line.
  assert.deepEqual(draftTarget(draft), draft);
});

test("selection fallback keeps the form kind and prefers a dialable line", () => {
  // An explicit offline selection is kept, even as a draft's return address.
  assert.deepEqual(
    withSelectionFallback({ kind: "draft", outgoingId: disabled.id }, [registered, disabled]),
    { kind: "draft", outgoingId: disabled.id },
  );
  // A missing outgoing line falls back within the same kind.
  assert.deepEqual(
    withSelectionFallback({ kind: "existing", id: "missing" }, [disabled, registered]),
    { kind: "existing", id: registered.id },
  );
  assert.deepEqual(
    withSelectionFallback({ kind: "draft", outgoingId: "missing" }, [disabled, registered]),
    { kind: "draft", outgoingId: registered.id },
  );
  assert.deepEqual(withSelectionFallback({ kind: "existing", id: null }, []), {
    kind: "existing",
    id: null,
  });
});

test("clearing the outgoing selection keeps the form kind", () => {
  assert.deepEqual(clearOutgoingSelection({ kind: "draft", outgoingId: registered.id }), {
    kind: "draft",
    outgoingId: null,
  });
  assert.deepEqual(clearOutgoingSelection({ kind: "existing", id: registered.id }), {
    kind: "existing",
    id: null,
  });
});
