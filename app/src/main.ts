// Boot, event routing and the render dispatcher. Each section renders itself
// from its own module; what lives here is the state they share and the wiring
// between them. Split out of a 638-line render-everything file so the
// decisions could be tested in pure modules (design.md).
import { listen } from "@tauri-apps/api/event";

// Web Awesome (screen-by-screen adoption, PR 1: Settings account editor):
// theme first so our token bridge in styles.css layers over it, then the
// cherry-picked components this screen uses. Shell, keypad and lists stay
// hand-rolled; a library has no SIP dialer in it.
import "@awesome.me/webawesome/dist/styles/themes/default.css";
import "@awesome.me/webawesome/dist/styles/color/palettes/bright.css";
import "@awesome.me/webawesome/dist/components/avatar/avatar.js";
import "@awesome.me/webawesome/dist/components/badge/badge.js";
import "@awesome.me/webawesome/dist/components/button/button.js";
import "@awesome.me/webawesome/dist/components/dropdown/dropdown.js";
import "@awesome.me/webawesome/dist/components/dialog/dialog.js";
import "@awesome.me/webawesome/dist/components/dropdown-item/dropdown-item.js";
import "@awesome.me/webawesome/dist/components/input/input.js";
import "@awesome.me/webawesome/dist/components/option/option.js";
import "@awesome.me/webawesome/dist/components/select/select.js";
import "@awesome.me/webawesome/dist/components/spinner/spinner.js";
import "@awesome.me/webawesome/dist/components/switch/switch.js";
import type WaAvatarElement from "@awesome.me/webawesome/dist/components/avatar/avatar.js";
import type WaButtonElement from "@awesome.me/webawesome/dist/components/button/button.js";
import type WaDropdownElement from "@awesome.me/webawesome/dist/components/dropdown/dropdown.js";
import type WaDialogElement from "@awesome.me/webawesome/dist/components/dialog/dialog.js";
import type WaDropdownItemElement from "@awesome.me/webawesome/dist/components/dropdown-item/dropdown-item.js";
import type WaInputElement from "@awesome.me/webawesome/dist/components/input/input.js";
import type WaSelectElement from "@awesome.me/webawesome/dist/components/select/select.js";
import type WaSwitchElement from "@awesome.me/webawesome/dist/components/switch/switch.js";

import "./tokens.css";
import "./styles.css";
import { disable as disableAutostart, enable as enableAutostart } from "@tauri-apps/plugin-autostart";

import { api } from "./api.ts";
import {
  adoptIncomingCall,
  buildKeypad,
  callScreenState,
  endText,
  focusedCall,
  prettyPeer,
  pruneCallScreenStates,
  reconcileFocusedCallId,
  renderCallStatus,
  sendDtmfKey,
  setContactsCache,
  syncCallTimers,
  DIAL_KEYS,
  type CallScreenState,
} from "./call-ui.ts";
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
  isDraftTarget,
  outgoingAccount,
  outgoingIdOf,
  selectedAccountStatus,
  storedAccounts,
  withSelectionFallback,
  type FormTarget,
} from "./account-card.ts";
import { identityLabel, statusLine, type RegFailure } from "./account-status.ts";
import { createContacts } from "./contacts.ts";
import { createDialer } from "./dialer.ts";
import { metricsForCall, paintDiagnostics, pruneMetrics } from "./diagnostics.ts";
import { showUntested } from "./features.ts";
import { initials } from "./format.ts";
import { createHistory } from "./history.ts";
import { createJournal } from "./journal.ts";
import { applyI18n, getLocale, locales, localeNames, setLocale, storedLocale, storeLocale, t, type Locale } from "./i18n.ts";
import {
  buildTabs,
  currentSection,
  onSectionSwitch,
  repaintNav,
  switchSection,
  wireNav,
  type SectionId,
} from "./nav.ts";
import { bindBanner, noticeText, showBanner, showError, showErr } from "./notice.ts";
import { loadRemoteData, type RemoteData } from "./remote-data.ts";
import { dialable } from "./peer.ts";
import {
  createAudio,
  createCodecs,
  fillAccountForm,
  fillForwarding,
  wireAccount,
  saveCodecOrder,
  wireForwardingSave,
  type ForwardingFields,
} from "./settings.ts";
import { transferPanel } from "./transfer.ts";
import { voicemailChip } from "./presence-view.ts";
import { readAutostart, readMinimizeToTray, writeAutostart, writeMinimizeToTray } from "./shell-settings.ts";
import { unavailableNotices } from "./hotkeys.ts";
import type {
  AccountListItemDto,
  AccountSettings,
  AccountStatusDto,
  CallDto,
  CallMetrics,
  ContactDto,
  ShellStrings,
  UiEvent,
  UiSnapshot,
} from "./types.ts";

const $ = <T extends HTMLElement>(id: string) => {
  const el = document.getElementById(id);
  if (!el) throw new Error(`missing element #${id}`);
  return el as T;
};

/// True inside the Tauri webview (v2 always injects `__TAURI_INTERNALS__`;
/// plain browsers for screenshots/dev get the shell without backend calls).
function isTauri(): boolean {
  return typeof window !== "undefined" && "__TAURI_INTERNALS__" in window;
}

const els = {
  app: $("app"),
  status: $("tb-status"),
  statusText: $("tb-status-text"),
  avatar: $<WaAvatarElement>("tb-avatar"),
  avatarButton: $<WaButtonElement>("tb-avatar-btn"),
  accountDropdown: $<WaDropdownElement>("account-dropdown"),
  tabBar: $("tab-bar"),
  codecList: $("codec-list"),
  banner: $<HTMLDivElement>("banner"),
  bannerText: $<HTMLSpanElement>("banner-text"),
  dialInput: $<WaInputElement>("dial-input"),
  voicemailChip: $("voicemail-chip"),
  voicemailCount: $("voicemail-count"),
  historyList: $("history-list"),
  historyChips: $("history-chips"),
  historySearch: $<WaInputElement>("history-search"),
  historyCap: $("history-cap"),
  btnClearHistory: $<WaButtonElement>("btn-clear-history"),
  contactList: $("contacts-list"),
  contactChips: $("contact-chips"),
  contactSearch: $<WaInputElement>("contact-search"),
  contactForm: $<HTMLFormElement>("contact-form"),
  contactFormTitle: $("contact-form-title"),
  btnAddContact: $<WaButtonElement>("btn-add-contact"),
  btnContactCancel: $<WaButtonElement>("btn-contact-cancel"),
  btnContactDelete: $<WaButtonElement>("btn-contact-delete"),
  journalList: $("journal-list"),
  journalEmpty: $<HTMLParagraphElement>("journal-empty"),
  btnClearJournal: $<WaButtonElement>("btn-clear-journal"),
  incomingCaller: $("incoming-caller"),
  incomingCallerSub: $("incoming-caller-sub"),
  btnAnswer: $<WaButtonElement>("btn-answer"),
  btnReject: $<WaButtonElement>("btn-reject"),
  btnDiag: $<WaButtonElement>("btn-diag"),
  diagUnit: $("ctrl-diag-unit"),
  diag: $("call-diag"),
  diagRows: $("call-diag-rows"),
  diagEmpty: $<HTMLParagraphElement>("call-diag-empty"),
  callSpinner: $("call-spinner"),
  callState: $("call-state"),
  callPeer: $("call-peer"),
  btnMute: $<WaButtonElement>("btn-mute"),
  btnHold: $<WaButtonElement>("btn-hold"),
  btnDtmf: $<WaButtonElement>("btn-dtmf-toggle"),
  btnHangup: $<WaButtonElement>("btn-hangup"),
  callDialpad: $("call-dialpad"),
  incomingAvatar: $<WaAvatarElement>("incoming-avatar"),
  callAvatar: $<WaAvatarElement>("call-avatar"),
  callTransfer: $("call-transfer"),
  btnTransfer: $<WaButtonElement>("btn-transfer"),
  transferUnit: $("ctrl-transfer-unit"),
  transferBlind: $("transfer-blind"),
  transferTarget: $<WaInputElement>("transfer-target"),
  btnTransferSend: $<WaButtonElement>("btn-transfer-send"),
  btnTransferConsult: $<WaButtonElement>("btn-transfer-consult"),
  btnTransferBack: $<WaButtonElement>("btn-transfer-back"),
  transferConsult: $("transfer-consult"),
  transferConsultPeer: $("transfer-consult-peer"),
  transferConsultStatus: $("transfer-consult-status"),
  btnTransferComplete: $<WaButtonElement>("btn-transfer-complete"),
  btnTransferCancel: $<WaButtonElement>("btn-transfer-cancel"),
  confirmDialog: $<WaDialogElement>("confirm-dialog"),
  confirmMessage: $("confirm-message"),
  btnConfirmOk: $<WaButtonElement>("btn-confirm-ok"),
  btnConfirmCancel: $<WaButtonElement>("btn-confirm-cancel"),
  accountForm: $<HTMLFormElement>("account-form"),
  formError: $<HTMLDivElement>("form-error"),
  codecError: $<HTMLDivElement>("codec-error"),
  fwdSection: $("fwd-section"),
  fwdUnconditional: $<WaInputElement>("fwd-unconditional"),
  fwdBusy: $<WaInputElement>("fwd-busy"),
  fwdNoAnswer: $<WaInputElement>("fwd-no-answer"),
  fwdRings: $<WaInputElement>("fwd-rings"),
  fwdError: $<HTMLDivElement>("fwd-error"),
  btnSaveForwarding: $<WaButtonElement>("btn-save-forwarding"),
  accountList: $("account-list"),
  btnAddAccount: $<WaButtonElement>("btn-add-account"),
  btnCancelAccount: $<WaButtonElement>("btn-cancel-account"),
  btnDeleteAccount: $<WaButtonElement>("btn-delete-account"),
  accountFormTitle: $("account-form-title"),
  accountDetails: $<HTMLDetailsElement>("account-details"),
  accountSwitchRow: $("account-switch-row"),
  accountEnabled: $<WaSwitchElement>("account-enabled"),
  audioInput: $<WaSelectElement>("audio-input"),
  audioOutput: $<WaSelectElement>("audio-output"),
  localeSelect: $<WaSelectElement>("locale-select"),
  minimizeTray: $<WaSwitchElement>("minimize-tray"),
  autoStart: $<WaSwitchElement>("auto-start"),
  views: {
    dialer: $("view-dialer"),
    history: $("view-history"),
    contacts: $("view-contacts"),
    journal: $("view-journal"),
    settings: $("view-settings"),
    incoming: $("view-incoming"),
    call: $("view-call"),
  } as Record<string, HTMLElement>,
};

// --- shared state ---------------------------------------------------------
let snapshot: UiSnapshot = {
  accounts: [],
  calls: [],
  voicemailUnheard: 0,
};
/// Explicit focus for the single call screen, by CallDto.id. Set on
/// placing/answering, adopted for an incoming call while nothing is
/// focused, and cleared when that call's row leaves the snapshot.
let focusedCallId: string | null = null;
/// The stored account list as one load state: loading, failed (with its
/// error text), or the ready rows. An array plus a loaded flag plus a
/// separate error string could disagree — loading read as "no accounts"
/// and the snapshot's first line stood in until the flag flipped.
let accountState: RemoteData<AccountListItemDto[]> = { kind: "loading" };
/// What the Settings form edits and which line speaks for the app, in one
/// value: a new-account draft (carrying the outgoing line it returns to —
/// it blanks the form and the codec/forwarding saves only, never that line)
/// or the selected stored line. A boolean paired with a separate selection
/// id could disagree; this cannot.
let formTarget: FormTarget = { kind: "existing", id: null };
/// Read generations for the account list. Snapshot-triggered re-reads race
/// each other and explicit refreshes: only the newest of each kind may
/// publish its rows, or a slow earlier answer reverts a fresher list. An
/// explicit refresh always publishes (its codec refresh and error report
/// ride along); a snapshot re-read started before one defers to it.
let snapshotAccountsSeq = 0;
let explicitAccountsSeq = 0;
const SELECTED_ACCOUNT_KEY = "cyphone.account.selected";

/** The stored account the top bar, dialer and next call speak for. An open
 * new-account draft does not replace it: the draft edits the Settings form
 * only, so a registered line stays registered (and dialable) while another
 * line is being added. Blanking this on draft made the header read
 * "unregistered" over a card reading "Connecté". */
function currentAccount(): AccountListItemDto | null {
  return outgoingAccount(storedAccounts(accountState), outgoingIdOf(formTarget));
}

/** Live status for the top bar and dialer: the selected stored line's, once
 * the stored list is ready. Before that there is nothing honest to name —
 * the snapshot's first account by position is a line nobody picked. */
function currentStatus(): AccountStatusDto | null {
  return selectedAccountStatus(accountState, outgoingIdOf(formTarget));
}
/// The single call screen's call: the explicitly focused one. Focus is set
/// when a call is placed, answered, or arrives while nothing is focused
/// (see reconcileFocusedCallId on snapshot ingress), and cleared when that
/// call's row leaves the snapshot — never by picking the newest live call.
function currentCall(): CallDto | null {
  return focusedCall(snapshot.calls, focusedCallId);
}

/// This call's own pad/transfer state; another call's is never lent to it.
function currentScreenState(): CallScreenState | null {
  const call = currentCall();
  return call ? callScreenState(callScreenById, call.id) : null;
}
/// Whether a stored account exists. Disabled stored accounts count: they
/// must remain visible rather than looking like a fresh install. Only a
/// ready list can say so; loading and failed have no stored list to count.
function hasAccount(): boolean {
  return hasStoredAccount(accountState);
}
/// Presence per contact id, fed by the engine's updates (presence-mwi
/// spec): the list reads it on every paint, so a status arriving while the
/// screen is open still lands there.
const presenceByContact = new Map<number, string>();
let accountSettings: AccountSettings | null = null;
/// The selected id + stored-settings key the form was last filled from.
/// Registration state and engine handles are deliberately excluded.
let formFilledFrom: string | null = null;
let lastRegFailure: RegFailure | null = null;
/// An enable toggle is in flight. Snapshot repaints must not reset the
/// switch from stored state until it lands, or the switch visibly flips
/// back and forth while the command runs.
let accountTogglePending = false;

function readSelectedAccount(): string | null {
  try {
    return localStorage.getItem(SELECTED_ACCOUNT_KEY);
  } catch {
    return null;
  }
}

function storeSelectedAccount(id: string | null): void {
  try {
    if (id === null) localStorage.removeItem(SELECTED_ACCOUNT_KEY);
    else localStorage.setItem(SELECTED_ACCOUNT_KEY, id);
  } catch {
    // Selection persistence is best-effort; the current session still works.
  }
}

function syncSelectedAccount(): void {
  const next = withSelectionFallback(formTarget, storedAccounts(accountState));
  if (outgoingIdOf(next) !== outgoingIdOf(formTarget)) {
    storeSelectedAccount(outgoingIdOf(next));
  }
  formTarget = next;
  const selected = currentAccount();
  accountSettings = selected ? accountFormSettings(selected) : null;
}

/** Re-read the merged rows after a snapshot changed the live lines: the
 *  core merges stored settings with live registration on every read, so the
 *  rows arrive current without the UI re-deriving state by handle or
 *  address. Quiet by design — a failed re-read keeps the last rows (the
 *  next live change retries, and an explicit refresh still reports its
 *  failure) instead of repainting the list as failed mid-call. A snapshot
 *  arriving while the stored list is loading or failed invents no rows
 *  for a state that has none. */
async function refreshAccountsFromSnapshot(): Promise<void> {
  if (accountState.kind !== "ready") return;
  const seq = ++snapshotAccountsSeq;
  const explicit = explicitAccountsSeq;
  let rows: AccountListItemDto[];
  try {
    rows = await api.listAccounts();
  } catch {
    return;
  }
  if (seq !== snapshotAccountsSeq || explicit !== explicitAccountsSeq) return;
  if (accountState.kind !== "ready") return;
  accountState = { kind: "ready", data: rows };
  syncSelectedAccount();
  render();
}

function selectAccount(id: string): void {
  formTarget = { kind: "existing", id };
  storeSelectedAccount(id);
  lastRegFailure = null;
  formFilledFrom = null;
  els.accountForm.reset();
  // Choosing a line always shows its editor: filling a collapsed form would
  // read as the tap doing nothing.
  els.accountDetails.open = true;
  syncSelectedAccount();
  render();
}

function startNewAccount(): void {
  formTarget = draftTarget(formTarget);
  // Keep the previous outgoing id — and its live settings — until a save
  // commits. The draft blanks the form only (see formAccount); abandoning it
  // must not forget the user's line, on this boot or the next.
  lastRegFailure = null;
  formFilledFrom = null;
  els.accountForm.reset();
  els.accountDetails.open = true;
  render();
}

/** Abandon the new-account draft: the form goes back to the selected line
 * and its stored settings, unchanged. */
function cancelNewAccount(): void {
  formTarget = { kind: "existing", id: outgoingIdOf(formTarget) };
  formFilledFrom = null;
  els.accountForm.reset();
  syncSelectedAccount();
  render();
}

function accountSaved(id: string): void {
  formTarget = { kind: "existing", id };
  storeSelectedAccount(id);
  formFilledFrom = null;
  void refreshAccounts();
}

async function refreshAccounts(): Promise<void> {
  const seq = ++explicitAccountsSeq;
  const loaded = await loadRemoteData(() => api.listAccounts());
  // A newer explicit refresh superseded this one while it was in flight;
  // its rows are already on their way or landed.
  if (seq !== explicitAccountsSeq) return;
  accountState = loaded;
  if (accountState.kind === "ready") {
    syncSelectedAccount();
  } else if (accountState.kind === "failed") {
    // The banner as before; the list itself renders the failed state from
    // `accountState` on every repaint, until a retry succeeds.
    showError(accountState.error ?? "");
  }
  refreshCodecs();
  render();
}

async function toggleAccount(id: string, enabled: boolean): Promise<void> {
  accountTogglePending = true;
  try {
    await api.setAccountEnabled(id, enabled);
    await refreshAccounts();
  } catch (err) {
    accountTogglePending = false;
    showErr(err);
    // The switch already flipped: repaint puts it back on the stored state.
    render();
    return;
  }
  accountTogglePending = false;
}

/** The one confirmation dialog (wa-dialog): resolves true only from the
 *  confirm button. Dismissal (Escape, backdrop) resolves false via
 *  wa-after-hide, so no caller can hang on a closed dialog. */
let confirmResolve: ((ok: boolean) => void) | null = null;

function confirmDialog(message: string): Promise<boolean> {
  return new Promise((resolve) => {
    confirmResolve?.(false);
    confirmResolve = resolve;
    els.confirmMessage.textContent = message;
    els.confirmDialog.open = true;
  });
}

function settleConfirm(ok: boolean): void {
  els.confirmDialog.open = false;
  confirmResolve?.(ok);
  confirmResolve = null;
}

async function deleteAccount(id: string): Promise<void> {
  if (!(await confirmDialog(t("settings.deleteConfirm")))) return;
  try {
    await api.deleteAccount(id);
    if (outgoingIdOf(formTarget) === id) formTarget = clearOutgoingSelection(formTarget);
    await refreshAccounts();
    showBanner(t("notice.accountDeleted"));
  } catch (err) {
    showErr(err);
  }
}
let lastCallKind = "idle";
/// Timer starts and pad/transfer state keyed by CallDto.id: the screen state
/// the snapshot cannot carry, because it is the user's, not the call's.
/// Switching focus restores the focused call's own; a call's entries drop
/// when it ends or leaves the snapshot (prune on snapshot ingress).
const callTimers = new Map<string, number>();
const callScreenById = new Map<string, CallScreenState>();
/// Live readings keyed by CallDto.id. A missing reading and "all zeroes" are
/// different statements, and simultaneous calls never lend each other numbers.
const metricsByCall = new Map<string, CallMetrics>();

// --- sections -------------------------------------------------------------
const dialer = createDialer({
  input: els.dialInput,
  clear: $<WaButtonElement>("dial-clear"),
  pad: $("dialpad"),
  call: $<WaButtonElement>("btn-call"),
  hint: $("dial-hint"),
  placeCall: (dest) => void placeCall(dest),
});

const history = createHistory({
  list: els.historyList,
  chips: els.historyChips,
  search: els.historySearch,
  cap: els.historyCap,
  clearButton: els.btnClearHistory,
  clear: () => api.clearHistory(),
  confirm: confirmDialog,
  fail: showErr,
  redial,
});

const contacts = createContacts({
  list: els.contactList,
  chips: els.contactChips,
  search: els.contactSearch,
  form: els.contactForm,
  formTitle: els.contactFormTitle,
  addButton: els.btnAddContact,
  cancelButton: els.btnContactCancel,
  deleteButton: els.btnContactDelete,
  call: (number) => void placeCall(number),
  confirm: confirmDialog,
  onChanged: setContactsCache,
  showErr,
  // Presence has only been proven against a stand-in peer, so the line stays
  // out until the gate opens (features.ts).
  statusFor: showUntested ? (id) => presenceByContact.get(id) ?? null : () => null,
});

const audio = createAudio(els.audioInput, els.audioOutput, showBanner, showErr);
// Codec reorders persist themselves (system-preference style), serialized so
// rapid chevron clicks land in click order instead of racing each other.
let codecSaveChain: Promise<void> = Promise.resolve();
const codecs = createCodecs(els.codecList, showErr, () => {
  codecSaveChain = codecSaveChain.then(() =>
    saveCodecOrder({
      error: els.codecError,
      order: () => codecs.order(),
      accountId: () => formAccountId(formTarget),
      current: () => accountSettings,
    }),
  );
});

const journal = createJournal({
  list: els.journalList,
  empty: els.journalEmpty,
  clearButton: els.btnClearJournal,
  load: () => api.getJournal(),
  clear: () => api.clearJournal(),
  confirm: confirmDialog,
});

/// Reload the codec card from the build's list and the account's stored order.
/// A new-account draft has no stored order yet, and its card must not borrow
/// the selected line's.
function refreshCodecs(): void {
  void codecs.refresh(isDraftTarget(formTarget) ? [] : (accountSettings?.codecs ?? []));
}

// --- language -------------------------------------------------------------

/** One option per shipped language, each written in its own language — a
 *  picker whose entries are translated is a picker you cannot read when you
 *  are in the wrong one. */
function fillLanguage(
  select: { value: unknown; textContent: string | null; appendChild(child: Node): void },
  active: Locale,
): void {
  select.textContent = "";
  for (const locale of locales) {
    const option = document.createElement("wa-option") as unknown as { value: string; textContent: string };
    option.value = locale;
    option.textContent = localeNames[locale];
    select.appendChild(option as unknown as Node);
  }
  select.value = active;
}

/**
 * Draw the app again in the language it is now in.
 *
 * `applyI18n` covers the strings that live in the markup. Everything the
 * modules built from the table — the tab bar's entries, the section on
 * screen, the codec card — has to be drawn again too, or it sits
 * there in the old language until the section is left and re-entered, which is
 * the version of this that looks like it works.
 */
function repaint(): void {
  applyI18n();
  repaintNav(els.tabBar);
  render();
  const section = currentSection();
  if (section === "history") void history.refresh();
  if (section === "contacts") void contacts.refresh();
  if (section === "journal") void journal.refresh();
  if (section === "settings") {
    refreshCodecs();
    void audio.refresh();
  }
}

function setLanguage(locale: Locale): void {
  setLocale(locale);
  storeLocale(locale);
  document.documentElement.lang = locale;
  repaint();
  // The shell's own words — the tray, its menu, a notification — come from the
  // same table, so it has to be told again. Best effort: a shell that cannot
  // be reached is not a reason to leave the window in the old language.
  void pushShellStrings();
}

/** The phrases the shell draws for itself, read out of the active table. */
function shellStrings(): ShellStrings {
  return {
    trayRegistered: t("shell.trayRegistered"),
    trayRinging: t("shell.trayRinging"),
    trayUnregistered: t("shell.trayUnregistered"),
    menuShow: t("shell.menuShow"),
    menuQuit: t("shell.menuQuit"),
    alertIncoming: t("call.incoming"),
    alertMissed: t("call.missed"),
    alertUnknown: t("call.unknown"),
  };
}

async function pushShellStrings(): Promise<void> {
  if (!isTauri()) return;
  try {
    await api.setShellStrings(shellStrings());
  } catch (err) {
    console.warn("shell strings not delivered", err);
  }
}

/** The window choices live here and are obeyed in the Rust shell, so the
 *  shell is handed the stored value on boot and on every change — best
 *  effort, like the shell's words. */
async function pushWindowSettings(): Promise<void> {
  if (!isTauri()) return;
  try {
    await api.setMinimizeToTray(els.minimizeTray.checked);
  } catch (err) {
    console.warn("window settings not delivered", err);
  }
}

/** The autostart registration belongs to the OS, but the choice is the
 *  window's: the plugin is told at boot and on every change what the
 *  stored setting says. */
async function pushAutostart(): Promise<void> {
  if (!isTauri()) return;
  try {
    if (readAutostart(localStorage)) await enableAutostart();
    else await disableAutostart();
  } catch (err) {
    console.warn("autostart not delivered", err);
  }
}

// --- render ---------------------------------------------------------------
function inCallView(): boolean {
  const k = currentCall()?.state.kind ?? "idle";
  return k === "outgoing" || k === "active" || k === "held" || k === "incoming";
}

function currentScreen(): SectionId | "incoming" | "call" {
  const k = currentCall()?.state.kind ?? "idle";
  if (k === "incoming") return "incoming";
  if (k === "outgoing" || k === "active" || k === "held") return "call";
  return currentSection();
}

/** One checkable dropdown item per stored line under the top-bar circle.
 * Rebuilt only when rows or selection change, so a snapshot repaint cannot
 * replace the item under the pointer while the user is choosing. Open/close,
 * outside click, Escape and arrow keys are the dropdown's own behavior; with
 * one line the dropdown is disabled and the circle is a plain label. */
function renderAccountDropdown(): void {
  const accounts = storedAccounts(accountState);
  const picker = accountPickerVisible(accounts);
  // WA dropdowns have no disabled state; the trigger button carries it, and
  // styles.css keeps its opacity so a lone line's disc does not grey out.
  els.avatarButton.disabled = !picker;
  els.avatarButton.withCaret = picker;
  const key = JSON.stringify(
    accounts.map((account) => {
      const m = accountCardModel(account, outgoingIdOf(formTarget));
      return [m.id, m.name, m.detail, m.state, m.selected];
    }),
  );
  if (els.accountDropdown.dataset.menuKey === key) return;
  els.accountDropdown.dataset.menuKey = key;
  for (const child of [...els.accountDropdown.querySelectorAll("wa-dropdown-item")]) child.remove();
  for (const account of accounts) {
    const m = accountCardModel(account, outgoingIdOf(formTarget));
    const item = document.createElement("wa-dropdown-item") as WaDropdownItemElement;
    item.type = "checkbox";
    item.checked = m.selected;
    item.value = m.id;
    const label = document.createElement("span");
    label.className = "account-menu-label";
    const name = document.createElement("span");
    name.className = "account-name";
    name.textContent = m.name;
    const detail = document.createElement("span");
    detail.className = "account-detail";
    detail.textContent = m.detail;
    const state = document.createElement("span");
    state.className = "account-state";
    state.dataset.state = m.stateKind;
    state.textContent = m.state;
    label.append(name, detail, state);
    item.appendChild(label);
    els.accountDropdown.appendChild(item);
  }
}

function renderTopbar(): void {
  const current = currentStatus();
  const ext = accountSettings?.username ?? current?.address ?? "";
  const status = statusLine(
    current?.state ?? { kind: "unregistered" },
    lastRegFailure,
    Date.now(),
    identityLabel(ext),
    hasAccount(),
  );
  lastRegFailure = status.failure;
  els.status.dataset.state = status.dot;
  els.statusText.textContent = status.text === "" ? t("reg.unregistered") : status.text;
  // The avatar names the same account the pill does, so it appears with one.
  const name = hasAccount() ? accountSettings?.displayName || ext : "";
  els.avatar.initials = name === "" ? "?" : initials(name);
  // With more than one stored line the circle switches the outgoing line;
  // with one it is a plain label and must not offer a choice.
  const picker = accountPickerVisible(storedAccounts(accountState));
  const avatarLabel = picker ? `${t("settings.outgoing")} : ${name}` : t("bar.avatar");
  els.avatarButton.setAttribute("aria-label", avatarLabel);
  els.avatarButton.title = picker ? t("settings.outgoing") : "";
  els.avatar.label = avatarLabel;
}

function render(): void {
  renderTopbar();
  // No account, no rules to save: the button would submit fields that are not
  // on screen. A new-account draft is the same case for the selected line's
  // card, even though that line itself stays live. (Codec order needs no
  // such gate: it auto-saves on reorder against the stored account.)
  els.btnSaveForwarding.disabled = isDraftTarget(formTarget) || accountSettings === null;
  const screen = currentScreen();
  // A call owns the window: no header, no tab bar, nothing to click but the
  // call controls (ui-shell spec). styles.css hides them on this class.
  document.body.classList.toggle("in-call", screen === "incoming" || screen === "call");
  for (const [id, el] of Object.entries(els.views)) el.hidden = id !== screen;

  const current = currentCall();
  const kind = current?.state.kind ?? "idle";
  if (current && kind === "ended" && lastCallKind !== "ended") {
    showBanner(endText(current.state), 5000);
  }
  lastCallKind = kind;

  // Every call's start, keyed by id and synced on every state, not only the
  // call screen. `ended` is not a call screen — the window is back on the
  // dialer by then — so when this lived in the branch below, a call that
  // ended never cleared the timer's start. The next call then inherited it
  // and the clock showed the sum of both calls, growing forever. Starts are
  // per call now: a call active in the background starts its own clock when
  // it goes active, and ending/focusing another call never touches it.
  syncCallTimers(callTimers, snapshot.calls, Date.now());

  renderAccountDropdown();
  dialer.paint(currentStatus()?.state ?? { kind: "unregistered" });
  // Voicemail chip: the server's count, never a zero (ui-shell spec) — the
  // snapshot carries whatever message-summary last reported.
  const vm = voicemailChip(snapshot.voicemailUnheard ?? 0);
  els.voicemailChip.hidden = !showUntested || !vm.show;
  els.voicemailCount.textContent = vm.count;

  if (screen === "incoming") {
    const peer = current?.peer ?? null;
    const name = prettyPeer(peer);
    els.incomingCaller.textContent = name;
    els.incomingAvatar.initials = initials(name);
    els.incomingAvatar.label = name;
    // Sub shows the address without its scheme; a full sip: URI under a
    // contact name is noise, and it duplicates the name when there is none.
    const raw = (peer ?? "").replace(/^sips?:/i, "");
    els.incomingCallerSub.hidden = raw === "" || raw === name;
    els.incomingCallerSub.textContent = raw;
  }

  if (screen === "call") {
    const peerName = prettyPeer(current?.peer ?? null);
    els.callPeer.textContent = peerName;
    els.callAvatar.initials = initials(peerName);
    els.callAvatar.label = peerName;
    els.btnMute.setAttribute("aria-pressed", current?.muted ? "true" : "false");
    els.btnHold.setAttribute("aria-pressed", kind === "held" ? "true" : "false");
    els.btnMute.disabled = kind !== "active";
    els.btnHold.disabled = !(kind === "active" || kind === "held");
    els.btnDtmf.disabled = kind !== "active";
    // The transfer screen: mode decided by open-state, the call's
    // consultation and the target field (transfer.ts), applied here. All
    // three are this call's own (callScreenState): the field is restored
    // from the focused call's typed target, never left over from another.
    els.btnTransfer.disabled = kind !== "active";
    const screenState = currentScreenState();
    if (screenState && els.transferTarget.value !== screenState.transferTarget) {
      els.transferTarget.value = screenState.transferTarget;
    }
    els.btnTransfer.setAttribute("aria-pressed", String(screenState?.transferOpen ?? false));
    const consultation = current?.consultation ?? null;
    const panel = transferPanel(screenState?.transferOpen ?? false, consultation, screenState?.transferTarget ?? "");
    els.callTransfer.hidden = !showUntested || panel.mode === "hidden";
    els.transferBlind.hidden = panel.mode !== "blind";
    const consulting = panel.mode === "consulting" || panel.mode === "consultAnswered";
    els.transferConsult.hidden = !consulting;
    els.btnTransferSend.disabled = !panel.canStart;
    els.btnTransferConsult.disabled = !panel.canStart;
    if (consulting && consultation) {
      els.transferConsultPeer.textContent = prettyPeer(consultation.peer);
      els.transferConsultStatus.textContent = panel.statusKey ? t(panel.statusKey) : "";
      els.btnTransferComplete.disabled = panel.mode !== "consultAnswered";
    }
    // Only a call with media has numbers to show — and only that call's
    // diagnostics pad closes for it; another call's open pad is untouched.
    const hasMedia = kind === "active" || kind === "held";
    els.diagUnit.hidden = !hasMedia;
    if (!hasMedia && screenState) screenState.diagOpen = false;
    paintDiagnostics(els.diagRows, els.diagEmpty, metricsForCall(metricsByCall, current));
    renderCallStatus(
      els.callState,
      els.callSpinner,
      kind,
      current ? (callTimers.get(current.id) ?? null) : null,
    );
    // The keypad, diagnostics and transfer share the card (opening one
    // closes the others for this call); visibility is painted from this
    // call's state each render so a focus switch restores its own pads.
    if (screenState) {
      els.callDialpad.hidden = !screenState.dtmfOpen;
      els.btnDtmf.setAttribute("aria-pressed", String(screenState.dtmfOpen));
      els.views.call?.classList.toggle("dtmf", screenState.dtmfOpen);
      els.diag.hidden = !screenState.diagOpen;
      els.btnDiag.setAttribute("aria-pressed", String(screenState.diagOpen));
      els.views.call?.classList.toggle("diag-open", screenState.diagOpen);
    }
  }
  // No call screen: nothing per-call resets here. A call's timers, metrics
  // and pad state drop when it ends or leaves the snapshot (pruned on
  // snapshot ingress), never because a screen changed; the call view is
  // hidden by the screen toggle above either way.

  if (screen === "settings") {
    const draft = isDraftTarget(formTarget);
    // Refill only when the selected id or stored settings change. Registration
    // retries and engine-handle changes never erase what the user typed.
    const key = accountFormKey(formAccount(storedAccounts(accountState), formTarget));
    // Refill only from a ready list (or a draft, which blanks the form):
    // while loading or failed there is no stored account to fill from, and
    // refilling "null" would reset whatever the user is typing over a
    // transient read failure.
    if (formFilledFrom !== key && (draft || accountState.kind === "ready")) {
      fillAccountForm(els.accountForm, draft ? null : accountSettings, draft);
      fillForwarding(
        {
          unconditional: els.fwdUnconditional,
          busy: els.fwdBusy,
          noAnswer: els.fwdNoAnswer,
          rings: els.fwdRings,
        },
        draft ? null : accountSettings,
      );
      formFilledFrom = key;
    }
    // The editor heading says whose form this is: the draft's, or the
    // selected line's. The draft is also the only mode with a way back out
    // short of saving (below), so Cancel shows only there.
    const current = currentAccount();
    els.accountFormTitle.textContent = draft
      ? t("settings.newAccount")
      : (current?.displayName || current?.username || t("settings.connection"));
    els.btnCancelAccount.hidden = !draft;
    // Enable and delete belong to the open account's editor. A draft has no
    // stored line to switch or remove, so both controls leave with it;
    // otherwise they speak for the selected line, switch included.
    els.accountSwitchRow.hidden = draft || !current;
    if (!accountTogglePending) els.accountEnabled.checked = current?.enabled ?? false;
    els.accountEnabled.disabled = draft || !current || accountTogglePending;
    els.btnDeleteAccount.hidden = draft || !current;
    renderAccountList();
  }
}

function renderAccountList(): void {
  const list = els.accountList;
  list.textContent = "";
  if (accountState.kind === "loading") {
    const loading = document.createElement("p");
    loading.className = "empty";
    loading.textContent = t("settings.accountsLoading");
    list.appendChild(loading);
    return;
  }
  if (accountState.kind === "failed") {
    const failed = document.createElement("p");
    failed.className = "empty failed";
    failed.textContent = accountState.error ?? "";
    const retry = document.createElement("wa-button");
    retry.setAttribute("type", "button");
    retry.setAttribute("appearance", "plain");
    retry.setAttribute("variant", "brand");
    retry.textContent = t("common.retry");
    retry.addEventListener("click", () => void refreshAccounts());
    failed.appendChild(retry);
    list.appendChild(failed);
    return;
  }
  const accounts = accountState.data;
  if (accounts.length === 0) {
    const empty = document.createElement("p");
    empty.className = "empty";
    empty.textContent = t("settings.noAccounts");
    list.appendChild(empty);
    return;
  }
  for (const account of accounts) {
    const m = accountCardModel(account, outgoingIdOf(formTarget));
    const row = document.createElement("div");
    row.className = m.selected ? "account-row selected" : "account-row";
    row.dataset.accountId = m.id;
    row.dataset.state = m.stateKind;

    const pick = document.createElement("wa-button");
    pick.setAttribute("type", "button");
    pick.setAttribute("appearance", "plain");
    pick.setAttribute("variant", "neutral");
    pick.className = "account-pick";
    pick.setAttribute("aria-pressed", String(m.selected));
    pick.setAttribute("aria-label", `${t("settings.outgoing")} ${m.name}`);
    pick.addEventListener("click", () => selectAccount(m.id));
    const avatar = document.createElement("span");
    avatar.className = "account-avatar";
    avatar.textContent = m.initials;
    const info = document.createElement("span");
    info.className = "account-info";
    const name = document.createElement("span");
    name.className = "account-name";
    name.textContent = m.name;
    // One subtitle line carries state and address together, state keeping
    // its colour; enable and delete live in the editor below, not as
    // competing buttons on the row.
    const subtitle = document.createElement("span");
    subtitle.className = "account-subtitle";
    const state = document.createElement("span");
    state.className = "account-state";
    state.dataset.state = m.stateKind;
    state.textContent = m.state;
    const detail = document.createElement("span");
    detail.className = "account-detail";
    detail.textContent = m.detail;
    subtitle.append(state, detail);
    info.append(name, subtitle);
    // Row layout lives on our wrapper: WA's internal row cannot be flipped
    // from ::part (see nav.ts).
    const stack = document.createElement("span");
    stack.className = "account-pick-stack";
    stack.append(avatar, info);
    pick.appendChild(stack);

    const check = document.createElement("span");
    check.className = "account-check";
    check.hidden = !m.selected;
    check.setAttribute("aria-hidden", "true");
    check.innerHTML = '<svg viewBox="0 0 24 24"><use href="#i-check"/></svg>';
    row.append(pick, check);
    list.appendChild(row);
  }
}

// --- actions --------------------------------------------------------------
function redial(peer: string): void {
  dialer.prefill(dialable(peer));
  switchSection("dialer");
  render();
}

async function placeCall(dest: string): Promise<void> {
  if (!dest) return;
  // Only the explicit selection dials, and only once the stored list is
  // ready: while it loads (or failed), no snapshot line is borrowed by
  // position to stand in for a selection nobody made.
  const ua = dialableAccountId(accountState, outgoingIdOf(formTarget));
  if (ua === null) return;
  try {
    // Placing focuses the new call explicitly; the snapshot that follows
    // keeps it (see reconcileFocusedCallId) instead of picking a newest.
    focusedCallId = await api.placeCall(Number(ua), dest);
    dialer.prefill("");
  } catch (err) {
    showErr(err);
  }
}

/// The id of the call the call screens act on, or null when none is up.
function currentCallId(): number | null {
  const call = currentCall();
  return call ? Number(call.id) : null;
}

/// Open or close the keypad for the focused call. The keypad, the transfer
/// screen and the numbers share the card and would together push End past
/// the fold, so opening one closes the other two — for this call only.
/// Visibility itself is painted by render() from the call's state (which
/// also tightens the card's gaps while the pad is open, keeping Raccrocher
/// above the fold at the minimum height).
function setDtmfPad(open: boolean): void {
  const state = currentScreenState();
  if (!state) return;
  state.dtmfOpen = open;
  if (open) {
    state.transferOpen = false;
    state.diagOpen = false;
    els.btnDtmf.blur();
  }
  render();
}

/// Open or close the transfer screen for the focused call. Its contents are
/// recomputed by render() from the panel model; this only moves the flag.
function setTransferScreen(open: boolean): void {
  const state = currentScreenState();
  if (!state) return;
  state.transferOpen = open;
  if (open) {
    state.dtmfOpen = false;
    state.diagOpen = false;
  }
  els.btnTransfer.blur();
  render();
}

/// Open or close the focused call's live numbers, closing its keypad and
/// transfer screen for the same room-sharing reason.
function setDiagPad(open: boolean): void {
  const state = currentScreenState();
  if (!state) return;
  state.diagOpen = open;
  if (open) {
    state.dtmfOpen = false;
    state.transferOpen = false;
    els.btnDiag.blur();
  }
  render();
}

// --- events ---------------------------------------------------------------
function onUiEvent(ev: UiEvent): void {
  switch (ev.kind) {
    case "snapshot": {
      // A snapshot that only moved calls owes no account re-read: the merged
      // rows change only when the live lines do. When they do, the backend
      // re-merges on the next list read (see refreshAccountsFromSnapshot).
      const liveAccountsChanged =
        JSON.stringify(ev.state.accounts) !== JSON.stringify(snapshot.accounts);
      snapshot = ev.state;
      // Focus reconciles only here, on real snapshot ingress: an explicit
      // placement (its id already set, row not yet in a snapshot) must not
      // be clobbered by a render in between.
      focusedCallId = reconcileFocusedCallId(snapshot.calls, focusedCallId);
      pruneMetrics(metricsByCall, snapshot.calls);
      pruneCallScreenStates(callScreenById, snapshot.calls);
      if (liveAccountsChanged) void refreshAccountsFromSnapshot();
      syncSelectedAccount();
      render();
      break;
    }
    case "incomingCall":
      // Focus the ringing call by the id the event carries (when nothing
      // is focused yet); the next snapshot reconciles as the fallback.
      focusedCallId = adoptIncomingCall(focusedCallId, ev.call);
      showBanner(t("notice.incoming", { peer: prettyPeer(ev.peer) }), 5000);
      render();
      break;
    case "callLogged":
      if (currentScreen() === "history") void history.refresh();
      break;
    case "presenceStatus":
      // The status lands in the map and the open list repaints — no
      // reopen, no refetch (presence-mwi spec).
      presenceByContact.set(ev.contactId, ev.status);
      contacts.paint();
      break;
    case "callMetrics":
      // Keep each reading with its own call; the panel draws only the current
      // call's reading as events arrive.
      metricsByCall.set(ev.call, ev.metrics);
      paintDiagnostics(
        els.diagRows,
        els.diagEmpty,
        metricsForCall(metricsByCall, currentCall()),
      );
      break;
    case "notice":
      showError(noticeText(ev.code, ev.detail));
      break;
  }
}

// --- wiring ---------------------------------------------------------------
function wire(): void {
  // Before the first applyI18n: the whole document is drawn from the table, so
  // the language has to be settled before anything reads it — otherwise the
  // app paints French and corrects itself a frame later.
  setLocale(storedLocale());
  document.documentElement.lang = getLocale();
  // Web Awesome does not detect the color scheme itself: mirror the media
  // query our own tokens use, so library components flip with the shell.
  const colorScheme = window.matchMedia("(prefers-color-scheme: dark)");
  const applyScheme = (): void => {
    document.documentElement.classList.toggle("wa-dark", colorScheme.matches);
  };
  applyScheme();
  colorScheme.addEventListener("change", applyScheme);
  applyI18n();
  // Surfaces proven only against a stand-in peer are removed before the first
  // paint, not when a call screen happens to render (features.ts).
  if (!showUntested) {
    els.transferUnit.hidden = true;
    els.callTransfer.hidden = true;
    els.voicemailChip.hidden = true;
    els.fwdSection.hidden = true;
    els.btnSaveForwarding.hidden = true;
    els.fwdError.hidden = true;
  }
  fillLanguage(els.localeSelect, getLocale());
  els.localeSelect.addEventListener("change", () => {
    const picked = els.localeSelect.value;
    if (typeof picked === "string" && picked !== getLocale() && (locales as readonly string[]).includes(picked)) {
      setLanguage(picked as Locale);
    }
  });
  els.minimizeTray.checked = readMinimizeToTray(localStorage);
  els.minimizeTray.addEventListener("change", () => {
    writeMinimizeToTray(localStorage, els.minimizeTray.checked);
    void pushWindowSettings();
  });
  els.autoStart.checked = readAutostart(localStorage);
  els.autoStart.addEventListener("change", () => {
    writeAutostart(localStorage, els.autoStart.checked);
    void pushAutostart();
  });
  bindBanner(els.banner, els.bannerText);
  buildTabs(els.tabBar);
  els.btnAddAccount.addEventListener("click", startNewAccount);
  els.btnCancelAccount.addEventListener("click", cancelNewAccount);
  els.btnDeleteAccount.addEventListener("click", () => {
    const account = currentAccount();
    if (account) void deleteAccount(account.id);
  });
  els.btnConfirmOk.addEventListener("click", () => settleConfirm(true));
  els.btnConfirmCancel.addEventListener("click", () => settleConfirm(false));
  els.confirmDialog.addEventListener("wa-after-hide", () => {
    confirmResolve?.(false);
    confirmResolve = null;
  });
  els.accountEnabled.addEventListener("change", () => {
    const account = currentAccount();
    if (account) void toggleAccount(account.id, els.accountEnabled.checked);
  });
  els.accountDropdown.addEventListener("wa-select", (e) => {
    const item = (e as CustomEvent<{ item?: WaDropdownItemElement }>).detail?.item;
    if (item) selectAccount(item.value);
  });

  dialer.wire();
  buildKeypad(els.callDialpad, (key) => {
    const call = currentCallId();
    if (call !== null) sendDtmfKey(call, key, showErr);
  });
  history.wire();
  contacts.wire();
  journal.wire();
  audio.wire();
  wireNav();
  wireForwardingSave({
    button: els.btnSaveForwarding,
    error: els.fwdError,
    fields: (): ForwardingFields => ({
      unconditional: els.fwdUnconditional.value ?? "",
      busy: els.fwdBusy.value ?? "",
      noAnswer: els.fwdNoAnswer.value ?? "",
      rings: els.fwdRings.value ?? "",
    }),
    accountId: () => formAccountId(formTarget),
    current: () => accountSettings,
    notice: showBanner,
    onSaved: accountSaved,
  });
  wireAccount({
    form: els.accountForm,
    error: els.formError,
    accountId: () => formAccountId(formTarget),
    notice: showBanner,
    fail: showErr,
    codecs: () => codecs.order(),
    onSaved: accountSaved,
  });

  onSectionSwitch((section) => {
    if (section === "settings") {
      void audio.refresh();
      void refreshAccounts();
    }
    if (section === "history") void history.refresh();
    if (section === "contacts") void contacts.refresh();
    if (section === "journal") void journal.refresh();
    render();
  });

  // Every call verb names its call: the one the call screen shows.
  const withCall = (verb: (call: number) => Promise<void>) => () => {
    const call = currentCallId();
    if (call !== null) void verb(call).catch(showErr);
  };
  els.btnAnswer.addEventListener(
    "click",
    withCall((call) => {
      focusedCallId = currentCall()?.id ?? String(call);
      return api.answer(call);
    }),
  );
  els.btnReject.addEventListener("click", withCall(api.reject));
  els.btnHangup.addEventListener("click", withCall(api.hangup));
  els.btnMute.addEventListener("click", withCall(api.toggleMute));
  els.btnHold.addEventListener("click", withCall(api.toggleHold));
  els.btnDtmf.addEventListener("click", () =>
    setDtmfPad(!(currentScreenState()?.dtmfOpen ?? false)),
  );
  els.btnDiag.addEventListener("click", () =>
    setDiagPad(!(currentScreenState()?.diagOpen ?? false)),
  );
  els.btnTransfer.addEventListener("click", () =>
    setTransferScreen(!(currentScreenState()?.transferOpen ?? false)),
  );
  els.btnTransferBack.addEventListener("click", () => setTransferScreen(false));
  // Store the typed target on its own call before re-rendering: the two
  // blind actions are enabled by the target field's content (transfer.ts),
  // and a focus switch must restore exactly what was typed for that call.
  els.transferTarget.addEventListener("input", () => {
    const state = currentScreenState();
    if (state) state.transferTarget = els.transferTarget.value ?? "";
    render();
  });
  els.transferTarget.addEventListener("keydown", (e) => {
    if (e.key === "Enter" && !els.btnTransferSend.disabled) els.btnTransferSend.click();
  });
  els.btnTransferSend.addEventListener("click", () => {
    const target = (els.transferTarget.value ?? "").trim();
    if (target.length === 0) return;
    // The screen leaves either way: acceptance ends the call, a refusal
    // arrives as the notice banner with the call still up (call-transfer
    // spec) — keeping the filled target visible after a refusal would read
    // as "sent".
    const call = currentCallId();
    if (call === null) return;
    const state = currentScreenState();
    if (state) state.transferTarget = "";
    setTransferScreen(false);
    void api.transfer(call, target).catch(showErr);
  });
  els.btnTransferConsult.addEventListener("click", () => {
    const target = (els.transferTarget.value ?? "").trim();
    const call = currentCallId();
    if (target.length === 0 || call === null) return;
    // The screen stays and switches to the consultation state the moment
    // the snapshot reports the second leg.
    void api.transferConsult(call, target).catch(showErr);
  });
  els.btnTransferComplete.addEventListener(
    "click",
    withCall(api.transferComplete),
  );
  els.btnTransferCancel.addEventListener("click", withCall(api.transferCancel));

  document.addEventListener("keydown", (e) => {
    // Cmd/Ctrl+F finds the search field of the list on screen, the macOS
    // convention; elsewhere it does nothing (the browser owns it).
    if ((e.metaKey || e.ctrlKey) && e.key.toLowerCase() === "f") {
      const search =
        currentScreen() === "contacts"
          ? els.contactSearch
          : currentScreen() === "history"
            ? els.historySearch
            : null;
      if (search) {
        e.preventDefault();
        search.focus();
      }
      return;
    }
    if (currentScreen() === "incoming") {
      const call = currentCallId();
      if (e.key === "Enter" && call !== null) {
        e.preventDefault();
        focusedCallId = currentCall()?.id ?? String(call);
        void api.answer(call).catch(showErr);
        return;
      }
      if ((e.key === "Escape" || (e.metaKey && e.key === ".")) && call !== null) {
        e.preventDefault();
        void api.reject(call).catch(showErr);
        return;
      }
    }
    if (e.metaKey || e.ctrlKey || e.altKey || !e.key) return;
    const target = e.target as HTMLElement | null;
    if (target && ["INPUT", "TEXTAREA", "SELECT", "WA-INPUT", "WA-TEXTAREA", "WA-SELECT"].includes(target.tagName)) return;
    const call = currentCallId();
    if (
      currentScreen() === "call" &&
      currentCall()?.state.kind === "active" &&
      call !== null &&
      e.key.length === 1 &&
      DIAL_KEYS.includes(e.key)
    ) {
      sendDtmfKey(call, e.key, showErr);
    }
  });

  // The call timer ticks once per second while active. Every 5s during a call
  // the device list refreshes too, so an unplugged headset falls back to the
  // OS default without leaving the call view.
  let tick = 0;
  setInterval(() => {
    const call = currentCall();
    if (call?.state.kind === "active") {
      renderCallStatus(els.callState, els.callSpinner, "active", callTimers.get(call.id) ?? null);
    }
    // The retry line counts seconds since the failure, so it needs the tick.
    if (lastRegFailure && currentStatus()?.state.kind === "registering") renderTopbar();
    tick += 1;
    if (inCallView() && tick % 5 === 0) void audio.refresh();
  }, 1000);
}

// --- boot -----------------------------------------------------------------
async function boot(): Promise<void> {
  wire();
  render();
  if (!isTauri()) return; // plain browser: the shell, no backend.

  // The shell draws the tray and the notifications and has no table of its
  // own, so it is handed the phrases first: until they arrive it says nothing
  // rather than something in the wrong language.
  await pushShellStrings();
  await pushWindowSettings();

  await pushAutostart();
  try {
    snapshot = await api.getSnapshot();
    focusedCallId = reconcileFocusedCallId(snapshot.calls, focusedCallId);
  } catch (err) {
    showErr(err);
  }
  formTarget = { kind: "existing", id: readSelectedAccount() };
  await refreshAccounts();
  try {
    setContactsCache((await api.getContacts()) as ContactDto[]);
  } catch (err) {
    console.warn("caller-ID contact cache unavailable", err);
  }
  try {
    await listen<UiEvent>("phone-event", (e) => onUiEvent(e.payload));
  } catch (err) {
    console.warn("phone-event listener failed", err);
  }
  try {
    // Registration failures are held by the shell until the window can
    // speak: the notice has to be read, not missed at cold start.
    const taken = await api.takeHotkeyFailures();
    if (taken.length > 0) showError(unavailableNotices(taken).join(" · "));
  } catch (err) {
    console.warn("hotkey notice unavailable", err);
  }
  const prefill = (dest: string): void => {
    dialer.prefill(dest);
    switchSection("dialer");
    render();
  };
  try {
    await listen<string>("url-prefill", (e) => prefill(e.payload));
    // Drain a cold-start deep link captured before this listener existed.
    const pending = await api.takeUrlPrefill();
    if (pending) prefill(pending);
  } catch (err) {
    console.warn("url-prefill wiring failed", err);
  }
  window.addEventListener("beforeunload", () => void api.setCallAudio(null, null));
  await audio.applyStored();
  refreshCodecs();
  render();
}

void boot();