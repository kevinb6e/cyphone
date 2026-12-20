// Incoming + active call screens: the controls, the timer, and the shared
// keypad builder. Strings come from the one table in i18n.ts.
import { api } from "./api.ts";
import { t } from "./i18n.ts";
import type { CallDto, CallDtoState, ContactDto } from "./types.ts";

export const DIAL_KEYS = ["1", "2", "3", "4", "5", "6", "7", "8", "9", "*", "0", "#"];

/// The letters under each digit, as the reference shows them: 2 reads ABC
/// through to 9 reading WXYZ, and 0 reads `+` because that is how it is used
/// to dial out. 1, * and # carry nothing in this layout.
export const DIAL_LETTERS: Record<string, string> = {
  "2": "ABC",
  "3": "DEF",
  "4": "GHI",
  "5": "JKL",
  "6": "MNO",
  "7": "PQRS",
  "8": "TUV",
  "9": "WXYZ",
  "0": "",
};

let contactsCache: ContactDto[] = [];

export function setContactsCache(list: ContactDto[]): void {
  contactsCache = list;
}

/// Caller-ID: contact name on an exact number or SIP user-part match (same
/// rule as the core's contacts::find_by_number), else the stripped URI.
export function prettyPeer(peer: string | null): string {
  if (!peer) return "—";
  const bare = peer.replace(/^sip:/i, "");
  const user = bare.split("@")[0];
  const hit = contactsCache.find(
    (c) => c.number === peer || c.number === bare || (user !== "" && c.number === user),
  );
  if (hit) return hit.name;
  const at = bare.lastIndexOf("@");
  return at > 0 ? bare.slice(0, at) : bare;
}

/** The call on screen: the one `focusedId` names, never a heuristic pick.
 * The shell has one call screen, not a multi-call picker, so focus is
 * explicit state (set on placing/answering/incoming), not "newest live". */
export function focusedCall(calls: readonly CallDto[], focusedId: string | null): CallDto | null {
  if (focusedId === null) return null;
  return calls.find((call) => call.id === focusedId) ?? null;
}

/**
 * Focus from an incoming-call event: the event's own call id takes focus
 * when nothing is focused yet, so the ringing call shown is the one that
 * rang — not whichever live row a snapshot lists first. A call already
 * focused keeps the screen (`incoming on another line never steals`, spec
 * #46); snapshot reconciliation below remains the fallback when the event
 * is missed or its row has not landed.
 */
export function adoptIncomingCall(focusedId: string | null, callId: string): string {
  return focusedId ?? callId;
}

/**
 * Reconcile explicit focus against a fresh snapshot. The focused call keeps
 * focus while its row is present — including as `ended`, for the one
 * snapshot its end reason is shown — so a second line ringing cannot steal
 * an active call screen. Once that row leaves, focus clears and the first
 * live call (snapshot order) takes it: an incoming that arrived while busy
 * surfaces then, not sooner. With nothing focused, the first live call is
 * adopted, which is how an incoming call takes the screen when idle.
 */
export function reconcileFocusedCallId(
  calls: readonly CallDto[],
  focusedId: string | null,
): string | null {
  if (focusedId !== null && calls.some((call) => call.id === focusedId)) return focusedId;
  return calls.find((call) => call.state.kind !== "ended")?.id ?? null;
}

export function endText(c: CallDtoState): string {
  if (c.kind !== "ended") return "";
  switch (c.end.kind) {
    case "local":
      return t("call.ended");
    case "missed":
      return t("call.missed");
    case "remote":
      return t("call.endedReason", { reason: c.end.reason });
    case "failed":
      switch (c.end.class) {
        case "declined":
          return t("call.declined");
        case "busy":
          return t("call.busy");
        case "notFound":
          return t("call.notFound");
        case "unreachable":
          return t("call.unreachable");
        default:
          return t("call.failed", { reason: c.end.reason });
      }
  }
}

export function renderCallStatus(
  callState: HTMLElement,
  spinner: HTMLElement,
  kind: CallDtoState["kind"],
  activeSince: number | null,
): void {
  spinner.hidden = kind !== "outgoing";
  if (kind === "outgoing") {
    callState.textContent = t("dialer.calling");
  } else if (kind === "held") {
    callState.textContent = t("dialer.hold");
  } else if (kind === "active" && activeSince !== null) {
    const s = Math.max(0, Math.floor((Date.now() - activeSince) / 1000));
    callState.textContent = `${String(Math.floor(s / 60)).padStart(2, "0")}:${String(s % 60).padStart(2, "0")}`;
  } else {
    callState.textContent = "";
  }
}

/**
 * The timer's start for a state, given the previous one. The start is set on
 * the first `active` and cleared by everything else — including `ended`, which
 * is the state a call leaves through. Anything else lets one call's start
 * carry into the next, and the clock then reads the sum of both.
 */
export function timerStart(
  prev: number | null,
  kind: CallDtoState["kind"],
  now: number,
): number | null {
  if (kind !== "active") return null;
  return prev ?? now;
}

/**
 * Sync every call's timer start against a snapshot, keyed by call id. All
 * live calls are tracked, not only the focused one, so switching focus to a
 * call that has been active in the background shows its real duration
 * instead of starting its clock at the switch.
 */
export function syncCallTimers(
  starts: Map<string, number>,
  calls: readonly CallDto[],
  now: number,
): void {
  const present = new Set<string>();
  for (const call of calls) {
    present.add(call.id);
    const start = timerStart(starts.get(call.id) ?? null, call.state.kind, now);
    if (start === null) starts.delete(call.id);
    else starts.set(call.id, start);
  }
  for (const id of starts.keys()) {
    if (!present.has(id)) starts.delete(id);
  }
}

/** Screen-local state of one call: the pads and the half-filled transfer. */
export interface CallScreenState {
  transferOpen: boolean;
  transferTarget: string;
  dtmfOpen: boolean;
  diagOpen: boolean;
}

function freshCallScreenState(): CallScreenState {
  return { transferOpen: false, transferTarget: "", dtmfOpen: false, diagOpen: false };
}

/** The screen state belonging to `callId`, created closed on first sight.
 * Keyed by call so switching focus restores a call's own pads and typed
 * transfer target instead of inheriting whatever the last call left open. */
export function callScreenState(
  states: Map<string, CallScreenState>,
  callId: string,
): CallScreenState {
  const existing = states.get(callId);
  if (existing) return existing;
  const fresh = freshCallScreenState();
  states.set(callId, fresh);
  return fresh;
}

/** Drop screen state whose call left the snapshot or ended there; engine
 * ids are never reused, so a dropped entry can never be read back. */
export function pruneCallScreenStates(
  states: Map<string, CallScreenState>,
  calls: readonly CallDto[],
): void {
  const live = new Set(
    calls.filter((call) => call.state.kind !== "ended").map((call) => call.id),
  );
  for (const id of states.keys()) {
    if (!live.has(id)) states.delete(id);
  }
}

export function buildKeypad(container: HTMLElement, onKey: (key: string) => void): void {
  container.textContent = "";
  for (const key of DIAL_KEYS) {
    const b = document.createElement("wa-button");
    b.setAttribute("type", "button");
    b.setAttribute("appearance", "outlined");
    b.setAttribute("variant", "neutral");
    b.className = "key";
    // Digit over letters needs a column stack we own: the WA button's row
    // layout cannot be flipped from ::part (see nav.ts).
    const stack = document.createElement("span");
    stack.className = "key-stack";
    stack.textContent = key;
    b.appendChild(stack);
    // The letter group is built as a node rather than interpolated into an
    // innerHTML string: it keeps `no-interpolation.test.ts` honest for every
    // keypad, including ones added later.
    const letters = DIAL_LETTERS[key];
    if (letters) {
      const span = document.createElement("span");
      span.className = "letters";
      span.textContent = letters;
      stack.appendChild(span);
    }
    b.addEventListener("click", () => onKey(key));
    container.appendChild(b);
  }
}

/// The local keypad tone, fire-and-forget. It is feedback, not a command: a
/// press that sounds nothing must still dial, and one that fails to send must
/// not raise a banner over a working call.
export function playKeyTone(key: string): void {
  void api.playTone(key).catch(() => {});
}

/// Send one DTMF digit on the named call (id-addressed, multi-account port).
export function sendDtmfKey(call: number, key: string, showErr: (e: unknown) => void): void {
  playKeyTone(key);
  void api.sendDtmf(call, key).catch(showErr);
}