// The Historique section: filter chips with counts, then the calls grouped
// under their date. All of the deciding lives in history-filter.ts and
// format.ts; this file only puts the result on screen.

import { api } from "./api.ts";
import { prettyPeer } from "./call-ui.ts";
import {
  DIRECTION_CLASS,
  DIRECTION_ICON,
  emptyState,
  icon,
  must,
  renderChips,
  rowShell,
} from "./components.ts";
import { fmtDuration, fmtTime } from "./format.ts";
import {
  FILTERS,
  countByDirection,
  filterByDirection,
  groupByDay,
  type HistoryFilter,
} from "./history-filter.ts";
import { t } from "./i18n.ts";
import { dialable } from "./peer.ts";
import { loadRemoteData, type RemoteData } from "./remote-data.ts";
import type { RecentCallDto } from "./types.ts";

const CAP = 200;

export interface HistoryDeps {
  list: HTMLElement;
  chips: HTMLElement;
  search: { value: string | null; addEventListener(type: string, listener: () => void): void };
  cap: HTMLElement;
  clearButton: { disabled: boolean; addEventListener(type: string, listener: () => void): void };
  clear: () => Promise<void>;
  /** Injected so tests can answer the dialog. */
  confirm: (message: string) => Promise<boolean>;
  /** A failed delete goes to the shell's banner; `failed` only paints over an empty list. */
  fail: (e: unknown) => void;
  redial: (peer: string) => void;
}

export function createHistory(deps: HistoryDeps) {
  // One load state, not data plus a failed flag: paint reads only this, so a
  // repaint after a failed read cannot resurrect the empty list or chip
  // counts the failure already cleared.
  let load: RemoteData<RecentCallDto[]> = { kind: "loading" };
  let filter: HistoryFilter = "all";

  function paint(): void {
    if (load.kind !== "ready") {
      deps.clearButton.disabled = true;
      deps.chips.textContent = "";
      deps.cap.hidden = true;
      deps.list.textContent = "";
      if (load.kind === "failed") renderFailedState();
      return;
    }
    const calls = load.data;
    deps.clearButton.disabled = calls.length === 0;
    // Counts come from the whole list, never from the filtered one.
    renderChips(
      deps.chips,
      FILTERS.map((id) => ({ id, label: t(`filter.${id}`), count: countByDirection(calls)[id] })),
      filter,
      (id) => {
        filter = id as HistoryFilter;
        paint();
      },
    );

    const query = (deps.search.value ?? "").trim().toLowerCase();
    const visible = filterByDirection(calls, filter).filter((c) => {
      if (query === "") return true;
      const name = (c.contactName ?? prettyPeer(c.peer)).toLowerCase();
      return name.includes(query) || c.peer.toLowerCase().includes(query);
    });

    // The cap note only means something at the cap; with three calls logged
    // it is noise above the list.
    const capped = calls.length >= CAP;
    deps.cap.hidden = !capped;
    if (capped) deps.cap.textContent = t("history.cap", { n: String(CAP) });
    deps.list.textContent = "";

    if (visible.length === 0) {
      renderEmptyState(calls);
      return;
    }

    for (const group of groupByDay(visible)) {
      const title = document.createElement("h2");
      title.className = "section-title";
      title.textContent = group.label;
      const card = document.createElement("div");
      card.className = "card rows-card";
      for (const c of group.calls) card.appendChild(callRow(c));
      deps.list.append(title, card);
    }
  }

  // A ready list can still be empty two ways that mean different things:
  // nothing was ever logged, or the filter excludes everything. The second
  // gets a way out in place instead of requiring a tab round-trip.
  function renderEmptyState(calls: RecentCallDto[]): void {
    const card = document.createElement("div");
    card.className = "card";
    const message = calls.length === 0 ? t("history.empty") : t("filter.nothing");
    const box = emptyState(card, message);
    if (calls.length > 0) {
      box.appendChild(
        actionButton(t("history.clearSearch"), () => {
          deps.search.value = "";
          filter = "all";
          paint();
        }),
      );
    }
    deps.list.appendChild(card);
  }

  // A failed read is reported, not rendered as an empty list — otherwise a
  // dead core looks exactly like a fresh install. Paint reaches this only
  // from the failed load state, so every repaint lands here too.
  function renderFailedState(): void {
    const card = document.createElement("div");
    card.className = "card";
    const box = emptyState(card, t("history.failed"), true);
    box.appendChild(actionButton(t("common.retry"), () => void refresh()));
    deps.list.appendChild(card);
  }

  function actionButton(label: string, onClick: () => void): HTMLElement {
    const b = document.createElement("wa-button");
    b.setAttribute("type", "button");
    b.setAttribute("appearance", "plain");
    b.setAttribute("variant", "brand");
    b.textContent = label;
    b.addEventListener("click", onClick);
    return b;
  }

  function callRow(c: RecentCallDto): HTMLElement {
    const name = c.contactName ?? prettyPeer(c.peer);
    // The whole row is the one target: a WA button (keyboard path included)
    // carrying a light-DOM stack. The old nested call disc repeated the same
    // action while its "Call" label promised a call the tap never places —
    // tapping a row only composes the number, so the label says so.
    const row = rowShell(c.direction === "missed" ? "missed" : "", true);
    row.setAttribute("aria-label", t("history.composeName", { name }));
    // Static markup only; every value below is set with textContent, so a
    // peer name can never introduce markup (ui-shell spec).
    row.innerHTML =
      `<span class="row-stack">` +
      `<span class="row-av" aria-hidden="true"></span>` +
      `<span class="row-main"><span class="row-name"></span><span class="row-sub"></span><span class="sr-only dir-label"></span>` +
      `<span class="sr-only"></span></span>` +
      `<span class="row-meta"><span class="row-time"></span><span class="row-dur"></span></span>` +
      `<span class="call-disc" aria-hidden="true"></span>` +
      `</span>`;
    // The direction class comes from a lookup over the three the core can
    // return, never from the value interpolated into markup.
    const av = must<HTMLElement>(row, ".row-av");
    av.className = `row-av ${DIRECTION_CLASS[c.direction]}`;
    av.appendChild(icon(DIRECTION_ICON[c.direction]));
    must<HTMLElement>(row, ".call-disc").appendChild(icon("phone"));
    setText(row, ".row-name", name);
    must<HTMLElement>(row, ".row-name").title = name;
    setText(row, ".sr-only", t(`dir.${c.direction}`));
    setText(row, ".row-time", fmtTime(c.startedAt));
    setText(row, ".row-dur", fmtDuration(c.durationSecs));
    // A known contact's number line is the bare number; the full SIP URI
    // only repeats the domain on every row. A failure leads, so the
    // end-of-line ellipsis cuts the address, not the reason.
    const userPart = peerUserPart(c.peer);
    const shown = c.contactName && c.contactName !== userPart ? userPart : c.peer;
    const failure = failureLabel(c);
    setText(row, ".row-sub", failure === null ? shown : `${failure} · ${shown}`);
    must<HTMLElement>(row, ".row-sub").title = c.peer;
    must<HTMLElement>(row, ".row-name").title = name;
    // Direction is a glyph to sighted eyes; spell it for assistive tech.
    setText(row, ".dir-label", t(`dir.${c.direction}`));

    row.addEventListener("click", () => deps.redial(dialable(c.peer)));
    return row;
  }

  async function refresh(): Promise<void> {
    // A refresh of an already-ready list keeps showing it while the read
    // is in flight — blanking chips and rows for every re-read made the
    // section flicker empty. Only a not-yet-ready list enters loading; a
    // landed failure still replaces ready with the failed state, per the
    // single-state model (a repaint cannot resurrect the old rows over it).
    if (load.kind !== "ready") load = { kind: "loading" };
    load = await loadRemoteData(() => api.getRecents(CAP));
    paint();
  }

  function wire(): void {
    deps.search.addEventListener("input", paint);
    deps.clearButton.addEventListener("click", async () => {
      if (!(await deps.confirm(t("history.clearConfirm")))) return;
      void deps
        .clear()
        .then(refresh)
        .catch(deps.fail);
    });
  }

  return { refresh, paint, wire };
}

/// The user part of a peer: `sip:600@host` -> `600`; a bare number is its own.
function peerUserPart(peer: string): string {
  return peer.replace(/^sips?:/i, "").split("@")[0] ?? peer;
}

function failureLabel(c: RecentCallDto): string | null {
  const cls = c.failureClass;
  if (cls == null || cls === "") return null;
  switch (cls) {
    case "declined":
      return t("call.declined");
    case "busy":
      return t("call.busy");
    case "notFound":
      return t("call.notFound");
    case "unreachable":
      return t("call.unreachable");
    default:
      return c.failureReason ?? (c.failureCode != null ? `SIP ${c.failureCode}` : null);
  }
}

function setText(row: HTMLElement, selector: string, text: string): void {
  const el = row.querySelector<HTMLElement>(selector);
  if (el) el.textContent = text;
}