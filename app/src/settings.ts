// The Paramètres section and the audio-device plumbing.
//
// The device list is still read from the core rather than held here; what
// lives here is the choice of which device to prefer, and the fallback when
// the preferred one is unplugged mid-call.

import { api } from "./api.ts";
import { icon } from "./components.ts";
import { codecOrder, codecRows, type CodecRow } from "./codec-model.ts";
import { t } from "./i18n.ts";
import { errText } from "./notice.ts";
import type { AccountForm, AccountSettings, AudioDeviceDto, CodecDto, ForwardingDto } from "./types.ts";

/* Codec reorder rule, from codec-order.ts (deleted in favour of living with
   its single caller): move one codec one place, never a gap or a duplicate,
   never across an end. A move past an end, or out of range, is a no-op. */
export function codecMove(order: readonly string[], index: number, direction: -1 | 1): string[] {
  const to = index + direction;
  const carried = order[index];
  const swapped = order[to];
  if (carried === undefined || swapped === undefined) {
    return [...order];
  }
  const next = order.slice();
  next[index] = swapped;
  next[to] = carried;
  return next;
}

const INPUT_KEY = "softphone.audio.input";
const OUTPUT_KEY = "softphone.audio.output";

function stored(key: string): string | null {
  try {
    return localStorage.getItem(key) || null;
  } catch {
    return null;
  }
}

export interface AccountDeps {
  form: HTMLFormElement;
  error: HTMLElement;
  accountId: () => string | null;
  notice: (text: string) => void;
  fail: (e: unknown) => void;
  onSaved: (id: string) => void;
  /// The codec order to submit with the form. The card owns it, and it is not
  /// an input, so it cannot be read out of the form the way the fields are.
  codecs: () => string[];
}

/** Fill the form from the persisted settings.
 *
 *  The password field's *value* is never written by this path — only its
 *  placeholder — so a refill cannot clear what the user is typing into it
 *  (ui-shell spec). */
export function fillAccountForm(
  form: HTMLFormElement,
  account: AccountSettings | null,
  reveal = false,
): void {
  if (!account) {
    form.reset();
    const pw = form.elements.namedItem("password") as HTMLInputElement | null;
    if (pw) pw.placeholder = t("settings.password");
    if (reveal) {
      // The editor sits below the account list inside the same card. Without
      // this, Add changes state but gives no visible feedback when that list
      // fills the window, so reveal the server field itself, not the card top.
      const server = form.elements.namedItem("server") as HTMLInputElement | null;
      server?.scrollIntoView({ block: "start" });
      server?.focus({ preventScroll: true });
    }
    return;
  }
  const set = (name: string, value: string) => {
    const input = form.elements.namedItem(name) as HTMLInputElement | HTMLSelectElement | null;
    if (input) input.value = value;
  };
  set("server", account.server);
  set("username", account.username);
  set("displayName", account.displayName ?? "");
  set("transport", account.transport);
  set("stunServer", account.stunServer ?? "");
  const pw = form.elements.namedItem("password") as HTMLInputElement | null;
  if (pw) pw.placeholder = account.hasPassword ? t("settings.passwordKept") : t("settings.password");
}

/** The forwarding card's elements. The card lives outside the account form
 *  (its rules save on their own button), so they arrive as a record. */
export interface ForwardingInputs {
  // wa-input hosts: only the value property is read or written here.
  unconditional: { value: string | null };
  busy: { value: string | null };
  noAnswer: { value: string | null };
  rings: { value: string | null };
}

/** Fill the forwarding card from the persisted rules. */
export function fillForwarding(inputs: ForwardingInputs, account: AccountSettings | null): void {
  if (!account) {
    inputs.unconditional.value = "";
    inputs.busy.value = "";
    inputs.noAnswer.value = "";
    inputs.rings.value = "20";
    return;
  }
  inputs.unconditional.value = account.forwarding.unconditionalTarget;
  inputs.busy.value = account.forwarding.busyTarget;
  inputs.noAnswer.value = account.forwarding.noAnswerTarget;
  inputs.rings.value = String(account.forwarding.rings);
}

export function wireAccount(deps: AccountDeps): void {
  deps.form.addEventListener("submit", async (e) => {
    e.preventDefault();
    deps.error.hidden = true;
    const f = deps.form;
    const value = (name: string) => (f.elements.namedItem(name) as HTMLInputElement | null)?.value ?? "";
    const form: AccountForm = {
      server: value("server"),
      username: value("username"),
      displayName: value("displayName") || null,
      // wa-select reads null while no option is chosen; the core accepts
      // only udp/tcp/tls, so a select with no default falls back to udp.
      transport:
        (f.elements.namedItem("transport") as HTMLSelectElement | null)?.value || "udp",
      stunServer: value("stunServer") || null,
      codecs: deps.codecs(),
      password: value("password") || null,
    };
    try {
      const id = await api.saveAccount(deps.accountId(), form);
      deps.onSaved(id);
      deps.notice(t("notice.accountSaved"));
    } catch (err) {
      deps.error.textContent = errText(err);
      deps.error.hidden = false;
    }
  });
}

export interface CodecSaveDeps {
  error: HTMLElement;
  order: () => string[];
  accountId: () => string | null;
  current: () => AccountSettings | null;
}

/** Save the codec order, on its own. Reordering applies immediately, like a
 *  system preference, so there is no button and no success notice: the order
 *  lives on the account, so this resubmits the account's stored fields with
 *  a null password, which the core reads as "keep the stored one". Splitting
 *  it from the account form is what lets each section own itself: a codec
 *  change no longer asks the user to confirm their password and server on
 *  the way. A failure shows in the section's error line; the next visit
 *  restores the stored order. */
export async function saveCodecOrder(deps: CodecSaveDeps): Promise<void> {
  const account = deps.current();
  const id = deps.accountId();
  if (!account || id === null) return;
  deps.error.hidden = true;
  try {
    await api.saveAccount(id, {
      server: account.server,
      username: account.username,
      displayName: account.displayName,
      transport: account.transport,
      stunServer: account.stunServer,
      password: null,
      codecs: deps.order(),
    });
  } catch (err) {
    deps.error.textContent = errText(err);
    deps.error.hidden = false;
  }
}

export interface ForwardingFields {
  unconditional: string;
  busy: string;
  noAnswer: string;
  rings: string;
}

/** Ring limit in seconds. The number input clamps, a hand-typed value may
 *  not: anything unparseable or out of range falls back to the default,
 *  because a rule with no sensible limit is a rule that never fires. */
export function ringsSeconds(raw: string): number {
  const n = Number(raw);
  if (!Number.isFinite(n) || n <= 0) return 20;
  return Math.min(120, Math.max(5, Math.round(n)));
}

/** The rules as the form states them: trimmed, and an empty target means
 *  that rule is off. */
export function forwardingFromFields(f: ForwardingFields): ForwardingDto {
  return {
    unconditionalTarget: f.unconditional.trim(),
    busyTarget: f.busy.trim(),
    noAnswerTarget: f.noAnswer.trim(),
    rings: ringsSeconds(f.rings),
  };
}

export interface ForwardingSaveDeps {
  button: { disabled: boolean; addEventListener(type: string, listener: () => void): void };
  error: HTMLElement;
  fields: () => ForwardingFields;
  accountId: () => string | null;
  current: () => AccountSettings | null;
  notice: (text: string) => void;
  onSaved: (id: string) => void;
}

/** Save the forwarding rules on their own button — same split from the
 *  account form as the codec order, same null password: the rules live on
 *  the account, but changing them must not resubmit the credentials. */
export function wireForwardingSave(deps: ForwardingSaveDeps): void {
  deps.button.addEventListener("click", async () => {
    const account = deps.current();
    const id = deps.accountId();
    if (!account || id === null) return;
    deps.error.hidden = true;
    try {
      const savedId = await api.saveAccount(id, {
        server: account.server,
        username: account.username,
        displayName: account.displayName,
        transport: account.transport,
        stunServer: account.stunServer,
        password: null,
        forwarding: forwardingFromFields(deps.fields()),
      });
      deps.onSaved(savedId);
      deps.notice(t("notice.forwardingSaved"));
    } catch (err) {
      deps.error.textContent = errText(err);
      deps.error.hidden = false;
    }
  });
}

/** A wa-select host as the audio picker uses it: value plus wa-option
 *  children. Structural on purpose — the module never touches the shadow. */
export interface OptionSelect {
  value: string | string[] | null;
  textContent: string | null;
  appendChild(child: Node): void;
  querySelectorAll(selector: string): NodeListOf<Element>;
  addEventListener(type: string, listener: () => void): void;
}

export function createAudio(
  input: OptionSelect,
  output: OptionSelect,
  notice: (text: string) => void,
  fail: (e: unknown) => void,
) {
  function fill(sel: OptionSelect, names: string[], want: string | null): void {
    const value = want && names.includes(want) ? want : "";
    // Rebuilding the options on every poll would fight the user's scroll
    // position in the open dropdown, so only rebuild when they differ.
    const current = Array.from(sel.querySelectorAll("wa-option"), (o) =>
      o instanceof HTMLElement ? ((o as unknown as { value?: string }).value ?? "") : "",
    );
    if (
      sel.value === value &&
      current.length === names.length + 1 &&
      current[0] === "" &&
      names.every((n, i) => current[i + 1] === n)
    ) {
      return;
    }
    sel.textContent = "";
    const def = document.createElement("wa-option") as unknown as { value: string; textContent: string };
    def.value = "";
    def.textContent = t("settings.systemDefault");
    sel.appendChild(def as unknown as Node);
    for (const n of names) {
      const o = document.createElement("wa-option") as unknown as { value: string; textContent: string };
      o.value = n;
      o.textContent = n;
      sel.appendChild(o as unknown as Node);
    }
    sel.value = value;
  }

  /** Returns true when a stored device was gone and the choice fell back. */
  async function refresh(): Promise<boolean> {
    let devices: AudioDeviceDto[];
    try {
      devices = await api.audioDevices();
    } catch {
      return false;
    }
    let inName = stored(INPUT_KEY);
    let outName = stored(OUTPUT_KEY);
    const inputs = devices.filter((d) => d.hasInput).map((d) => d.name);
    const outputs = devices.filter((d) => d.hasOutput).map((d) => d.name);
    let fellBack = false;
    if (inName && !inputs.includes(inName)) {
      forget(INPUT_KEY);
      inName = null;
      fellBack = true;
    }
    if (outName && !outputs.includes(outName)) {
      forget(OUTPUT_KEY);
      outName = null;
      fellBack = true;
    }
    fill(input, inputs, inName);
    fill(output, outputs, outName);
    if (fellBack) {
      notice(t("audio.unplugged"));
      try {
        await api.setCallAudio(inName, outName);
      } catch (err) {
        fail(err);
      }
    }
    return fellBack;
  }

  async function onChange(): Promise<void> {
    const inName = typeof input.value === "string" && input.value ? input.value : null;
    const outName = typeof output.value === "string" && output.value ? output.value : null;
    try {
      if (inName) localStorage.setItem(INPUT_KEY, inName);
      else forget(INPUT_KEY);
      if (outName) localStorage.setItem(OUTPUT_KEY, outName);
      else forget(OUTPUT_KEY);
    } catch {
      /* persistence is best-effort; the call still routes to the new device */
    }
    try {
      await api.setCallAudio(inName, outName);
      notice(t("audio.switched"));
    } catch (err) {
      fail(err);
    }
  }

  function wire(): void {
    input.addEventListener("change", () => void onChange());
    output.addEventListener("change", () => void onChange());
  }

  async function applyStored(): Promise<void> {
    try {
      await api.setCallAudio(stored(INPUT_KEY), stored(OUTPUT_KEY));
    } catch (err) {
      fail(err);
    }
  }

  return { wire, refresh, applyStored };
}

function forget(key: string): void {
  try {
    localStorage.removeItem(key);
  } catch {
    /* nothing to do; the next refresh tries again */
  }
}

/**
 * The codec card.
 *
 * The build's list comes from the engine and the order from the account; the
 * two are combined by `codec-model.ts`, which is pure and tested without a
 * DOM. All this holds is the arrangement the user has made, and `order()` is
 * what the account form submits.
 *
 * Every codec the build has is always shown. baresip offers only the codecs
 * named in the preference, so a codec that dropped off this list could never
 * be moved back — the list would shrink by one on every save.
 */
export function createCodecs(
  list: HTMLElement,
  fail: (e: unknown) => void,
  onReorder?: () => void,
) {
  let rows: CodecRow[] = [];

  function detail(row: CodecRow): string {
    if (!row.available) return t("codec.unavailable");
    const ch =
      row.ch === 1
        ? t("codec.mono")
        : row.ch === 2
          ? t("codec.stereo")
          : t("codec.channels", { n: String(row.ch) });
    return `${row.srate} Hz · ${ch}`;
  }

  function rowEl(row: CodecRow, index: number, availableCount: number): HTMLElement {
    const li = document.createElement("li");
    li.className = "codec-row";
    li.dataset.codec = row.id;
    if (!row.available) li.classList.add("unavailable");

    const name = document.createElement("span");
    name.className = "codec-name";
    name.textContent = row.name;

    const sub = document.createElement("span");
    sub.className = "codec-detail";
    sub.textContent = detail(row);

    li.append(name, sub);

    if (row.available) {
      const move = document.createElement("span");
      move.className = "codec-move";
      // The chevron points right as drawn; the two directions are rotations.
      move.append(
        moveButton("up", row.name, index === 0, () => reorder(-1, index)),
        moveButton("down", row.name, index >= availableCount - 1, () =>
          reorder(1, index),
        ),
      );
      li.append(move, dragHandle());
    }
    return li;
  }

  /** The grip. Pointer only: the chevrons beside it are the keyboard path, so
   *  this stays out of the tab order and out of the accessibility tree. */
  function dragHandle(): HTMLElement {
    const h = document.createElement("span");
    h.className = "codec-handle";
    h.setAttribute("aria-hidden", "true");
    h.appendChild(icon("grip"));
    h.addEventListener("pointerdown", (e) => startDrag(e, h));
    return h;
  }

  /**
   * Drag a row to the position the pointer is over.
   *
   * The row is moved in the DOM during the gesture rather than re-rendering the
   * list, because a re-render replaces the element the pointer is captured on
   * and the drag would stop dead on its first move. The model is rebuilt once,
   * on release.
   */
  function startDrag(e: PointerEvent, handle: HTMLElement): void {
    const dragged = handle.closest<HTMLElement>(".codec-row");
    if (!dragged) return;
    e.preventDefault();
    // Capture on the list, never on the row: moving a row in the DOM is an
    // implicit remove and insert, and a remove drops the capture with it, so
    // a row that captured its own pointer stops receiving events after its
    // first move.
    list.setPointerCapture(e.pointerId);
    const availableCount = rows.filter((r) => r.available).length;

    const onMove = (ev: PointerEvent) => {
      const hit = document
        .elementFromPoint(ev.clientX, ev.clientY)
        ?.closest<HTMLElement>(".codec-row");
      if (!hit || hit === dragged) return;
      const kids = [...list.children] as HTMLElement[];
      const to = kids.indexOf(hit);
      const from = kids.indexOf(dragged);
      // The rows a build lacks sit at the end with no handle; nothing may be
      // dropped past the last available row.
      if (to < 0 || from < 0 || to >= availableCount) return;
      list.insertBefore(dragged, to < from ? hit : hit.nextElementSibling);
      dragged.classList.add("dragging");
    };

    const onEnd = () => {
      list.removeEventListener("pointermove", onMove);
      list.removeEventListener("pointerup", onEnd);
      list.removeEventListener("pointercancel", onEnd);
      if (list.hasPointerCapture(e.pointerId)) list.releasePointerCapture(e.pointerId);
      const ids = [...list.querySelectorAll<HTMLElement>(".codec-row")].map(
        (el) => el.dataset.codec ?? "",
      );
      // Rebuild the model from the DOM the drag produced. A drag that never
      // crossed a row leaves the model alone.
      if (dragged.classList.contains("dragging")) {
        applyOrder(ids.filter((id) => id !== ""));
      }
    };

    list.addEventListener("pointermove", onMove);
    list.addEventListener("pointerup", onEnd);
    list.addEventListener("pointercancel", onEnd);
  }

  function moveButton(
    direction: "up" | "down",
    codec: string,
    disabled: boolean,
    onClick: () => void,
  ): HTMLElement {
    const b = document.createElement("wa-button");
    b.setAttribute("type", "button");
    b.setAttribute("appearance", "plain");
    b.setAttribute("variant", "neutral");
    b.setAttribute("size", "s");
    b.className = `codec-btn ${direction}`;
    b.setAttribute("aria-label", t(direction === "up" ? "codec.up" : "codec.down", { name: codec }));
    if (disabled) b.setAttribute("disabled", "");
    b.appendChild(icon("chevron"));
    b.addEventListener("click", onClick);
    return b;
  }

  /// Reorder the movable rows only, so a codec this build lacks — which sits
  /// at the end and has no handle — cannot be moved into the usable part of
  /// the list.
  function reorder(direction: -1 | 1, index: number): void {
    applyOrder(codecMove(movableIds(), index, direction));
  }

  function movableIds(): string[] {
    return rows.filter((r) => r.available).map((r) => r.id);
  }

  /// Rebuild the model from a new order of the available codecs. The
  /// unavailable rows stay last, where they were.
  function applyOrder(ids: readonly string[]): void {
    const byId = new Map(rows.map((r) => [r.id, r] as const));
    const rest = rows.filter((r) => !r.available);
    rows = [
      ...ids
        .map((id) => byId.get(id))
        .filter((r): r is CodecRow => r !== undefined),
      ...rest,
    ];
    render();
    // applyOrder is only reached from a reorder gesture (chevrons, drag
    // release), never from refresh: persisting here is what auto-saves.
    onReorder?.();
  }

  function render(): void {
    const availableCount = rows.filter((r) => r.available).length;
    list.textContent = "";
    list.hidden = rows.length === 0;
    rows.forEach((row, i) => {
      list.appendChild(rowEl(row, i, availableCount));
    });
  }

  /// Read the build's codecs and arrange them in the account's stored order.
  async function refresh(preference: readonly string[]): Promise<void> {
    let build: CodecDto[];
    try {
      build = await api.audioCodecs();
    } catch (err) {
      fail(err);
      return;
    }
    rows = codecRows(build, preference);
    render();
  }

  /// The order to submit with the account.
  function order(): string[] {
    return codecOrder(rows);
  }

  return { refresh, order };
}