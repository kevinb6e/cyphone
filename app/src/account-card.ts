// What each Settings account row and the outgoing-line selector show.
// Rows arrive merged from the core — stored settings plus presence — and
// are rendered as received; live state is the backend's to report, by
// re-reading the list, never by re-deriving it here from a snapshot.

import { statusWord } from "./account-status.ts";
import { initials } from "./format.ts";
import { t } from "./i18n.ts";
import { readyData, type RemoteData } from "./remote-data.ts";
import type { AccountDto, AccountListItemDto, AccountSettings, AccountStatusDto } from "./types.ts";

export interface AccountCardModel {
  id: string;
  name: string;
  detail: string;
  initials: string;
  state: string;
  stateKind: AccountDto["kind"];
  enabled: boolean;
  canDial: boolean;
  selected: boolean;
}

export function accountCanDial(account: AccountListItemDto): boolean {
  return account.enabled && account.ua !== null && account.state.kind === "registered";
}

export function accountCardModel(
  account: AccountListItemDto,
  selectedId: string | null,
): AccountCardModel {
  const name = account.displayName || account.username || t("settings.none");
  const state = statusWord(account.state, null);
  return {
    id: account.id,
    name,
    detail: account.address,
    initials: initials(name),
    state,
    stateKind: account.state.kind,
    enabled: account.enabled,
    canDial: accountCanDial(account),
    selected: account.id === selectedId,
  };
}

/** A line choice exists only with more than one stored account: with one
 * line the picker would offer the line already in use, so neither the top-bar
 * menu nor the dialer shows one. */
export function accountPickerVisible(accounts: readonly AccountListItemDto[]): boolean {
  return accounts.length > 1;
}

/** The stored rows a ready load produced; loading and failed have none to
 *  show, and must not be read as an empty stored list by chrome that only
 *  needs "which lines exist" (picker, form, dropdown). */
export function storedAccounts(
  state: RemoteData<AccountListItemDto[]>,
): AccountListItemDto[] {
  return readyData(state) ?? [];
}

/** Whether a stored line exists. Only a ready, non-empty list says so:
 *  before the read settles — or when it failed — there is no stored list
 *  to count, and a snapshot's lines are not stored lines. */
export function hasStoredAccount(state: RemoteData<AccountListItemDto[]>): boolean {
  return storedAccounts(state).length > 0;
}

/** Live status for the header and dialer: the explicitly selected stored
 *  line's, and nothing otherwise. Before the stored list loads there is no
 *  status to name — borrowing the snapshot's first account by position
 *  showed a line the user never picked, and a disabled selection could be
 *  silently replaced by it. */
export function selectedAccountStatus(
  state: RemoteData<AccountListItemDto[]>,
  selectedId: string | null,
): AccountStatusDto | null {
  const selected = outgoingAccount(storedAccounts(state), selectedId);
  if (selected === null) return null;
  return { id: selected.ua ?? "", address: selected.address, state: selected.state };
}

/** The engine handle the next call dials from: the selected line's, once
 *  the stored list is ready and that line can dial. No other line, and no
 *  snapshot account, is borrowed while the list is still loading. */
export function dialableAccountId(
  state: RemoteData<AccountListItemDto[]>,
  selectedId: string | null,
): string | null {
  const selected = outgoingAccount(storedAccounts(state), selectedId);
  return selected !== null && accountCanDial(selected) ? selected.ua : null;
}

/** The account the header, dialer and next call speak for. Unchanged by an
 * open new-account draft, which edits the form only. */
export function outgoingAccount(
  accounts: readonly AccountListItemDto[],
  selectedId: string | null,
): AccountListItemDto | null {
  return accounts.find((account) => account.id === selectedId) ?? null;
}

/** What the Settings form is editing: a new-account draft, or the selected
 *  stored line. One value, so the form cannot be blank while targeting a
 *  line, nor filled from a line while drafting. A draft still carries the
 *  outgoing line it returns to: opening it edits the form only and must
 *  not forget the user's line (see `outgoingIdOf`). `existing` with a null
 *  id is the no-line-yet state — before the stored list loads, or a fresh
 *  install — whose blank form saves as a new account. */
export type FormTarget =
  | { kind: "draft"; outgoingId: string | null }
  | { kind: "existing"; id: string | null };

/** The line the header, dialer and next call speak for, draft or not. */
export function outgoingIdOf(target: FormTarget): string | null {
  return target.kind === "draft" ? target.outgoingId : target.id;
}

/** The stored line a form save (account, forwarding, codecs) targets:
 *  null creates a new account — a draft, or no line selected yet. */
export function formAccountId(target: FormTarget): string | null {
  return target.kind === "draft" ? null : target.id;
}

export function isDraftTarget(target: FormTarget): boolean {
  return target.kind === "draft";
}

/** Open a draft over the current outgoing line; drafting again is a no-op. */
export function draftTarget(target: FormTarget): FormTarget {
  return target.kind === "draft" ? target : { kind: "draft", outgoingId: target.id };
}

/** Drop the outgoing line (it was deleted) without changing form mode:
 *  selection fallback on the next read picks the line that takes its place. */
export function clearOutgoingSelection(target: FormTarget): FormTarget {
  return target.kind === "draft"
    ? { kind: "draft", outgoingId: null }
    : { kind: "existing", id: null };
}

/** The account whose settings the form may show now: none while a
 * new-account draft is open, so the draft starts blank. */
export function formAccount(
  accounts: readonly AccountListItemDto[],
  target: FormTarget,
): AccountListItemDto | null {
  return target.kind === "draft" ? null : outgoingAccount(accounts, target.id);
}

/** Keep an explicit selection even when that line is offline. Only a missing
 * selection falls back, first to a dialable line and then to any stored one. */
export function selectAccountId(
  accounts: readonly AccountListItemDto[],
  selectedId: string | null,
): string | null {
  if (selectedId !== null && accounts.some((account) => account.id === selectedId)) {
    return selectedId;
  }
  return (
    accounts.find(accountCanDial)?.id ?? accounts[0]?.id ?? null
  );
}

/** The form target once the outgoing line is re-checked against the stored
 *  rows: an explicit selection survives (offline included), a missing one
 *  falls back — all within the same form kind, so a draft stays a draft
 *  whose return address now points at the fallback line. */
export function withSelectionFallback(
  target: FormTarget,
  accounts: readonly AccountListItemDto[],
): FormTarget {
  const nextId = selectAccountId(accounts, outgoingIdOf(target));
  return target.kind === "draft"
    ? { kind: "draft", outgoingId: nextId }
    : { kind: "existing", id: nextId };
}

/** The form-only projection. Live state and engine handles deliberately stay
 * out so a registration retry cannot make the settings form look changed. */
export function accountFormSettings(account: AccountListItemDto): AccountSettings {
  return {
    server: account.server,
    username: account.username,
    displayName: account.displayName,
    transport: account.transport,
    stunServer: account.stunServer,
    codecs: account.codecs,
    hasPassword: account.hasPassword,
    forwarding: account.forwarding,
  };
}

/** Changes only when the selected id or its stored form settings change. */
export function accountFormKey(account: AccountListItemDto | null): string {
  if (account === null) return "new";
  return JSON.stringify({ id: account.id, settings: accountFormSettings(account) });
}
