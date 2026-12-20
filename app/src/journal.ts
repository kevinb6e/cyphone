// The Journal: what went wrong, newest first.
//
// The shell records the failures it shows and hands them over; this renders
// them. The row building is split out as a pure function for the same reason
// the history's filtering is — the DOM half is wiring, and the half with a
// decision in it can be tested with `node --test`.

import { fmtDuration, fmtStamp } from "./format.ts";
import { t } from "./i18n.ts";
import { noticeText } from "./notice.ts";
import { loadRemoteData, type RemoteData } from "./remote-data.ts";
import type { JournalEntry } from "./types.ts";

/** One entry as it is drawn. */
export interface JournalRow {
  /** The moment, as the app writes one. */
  time: string;
  /** The wording, in the language the app is in *now*, from data the entry
   *  stored: a key and someone else's text for a failure, the numbers
   *  themselves for a call. */
  text: string;
  /** A failure reads differently from a call that merely ended. */
  failed: boolean;
}

/**
 * One entry's line.
 *
 * A failure is its phrase plus the text that arrived with it. A call is its
 * direction, its peer, how long it lasted, the codec and whether it was
 * encrypted — every one of those looked up or formatted here, because the
 * entry stored the words for none of them.
 */
export function entryText(e: JournalEntry): string {
  if (e.kind === "failure") return noticeText(e.code, e.detail);
  return t("journal.callEnded", {
    direction: t(e.direction === "incoming" ? "dir.incoming" : "dir.outgoing"),
    peer: e.peer,
    duration: fmtDuration(e.seconds),
    codec: e.codec ?? t("journal.codecUnknown"),
    encryption: t(e.secure ? "journal.encrypted" : "journal.unencrypted"),
  });
}

/** The rows for a journal, in the order it arrives — the shell hands them over
 *  newest first, so there is nothing to sort and nothing to get wrong. */
export function journalRows(entries: JournalEntry[]): JournalRow[] {
  return entries.map((e) => ({
    time: fmtStamp(e.at),
    text: entryText(e),
    failed: e.kind === "failure",
  }));
}

export interface JournalDeps {
  list: HTMLElement;
  empty: HTMLElement;
  clearButton: { disabled: boolean; addEventListener(type: string, listener: () => void): void };
  load: () => Promise<JournalEntry[]>;
  clear: () => Promise<void>;
  /** Injected so the confirmation is not a hole in the test. */
  confirm: (message: string) => Promise<boolean>;
}

export function createJournal(deps: JournalDeps) {
  // One load state, not rows plus a failed flag: paint reads only this, so a
  // repaint cannot bring the empty state back over a failed read.
  let load: RemoteData<JournalRow[]> = { kind: "loading" };

  function paint(): void {
    deps.list.textContent = "";
    if (load.kind === "loading") {
      deps.empty.hidden = true;
      deps.clearButton.disabled = true;
      return;
    }
    if (load.kind === "failed") {
      deps.empty.hidden = true;
      deps.clearButton.disabled = true;
      // A journal that cannot be read is not an empty journal: saying "nothing
      // has failed" over a broken read is the same lie the history refuses.
      // One failed state with a retry, in place of a fake row plus the same
      // message again in the banner.
      const box = document.createElement("p");
      box.className = "empty failed";
      box.textContent = t("journal.failed");
      const retry = document.createElement("wa-button");
      retry.setAttribute("type", "button");
      retry.setAttribute("appearance", "plain");
      retry.setAttribute("variant", "brand");
      retry.textContent = t("common.retry");
      retry.addEventListener("click", () => void refresh());
      box.appendChild(retry);
      deps.list.appendChild(box);
      return;
    }
    const rows = load.data;
    deps.empty.hidden = rows.length > 0;
    deps.clearButton.disabled = rows.length === 0;
    for (const row of rows) {
      const el = document.createElement("div");
      el.className = row.failed ? "journal-row failed" : "journal-row";
      const text = document.createElement("span");
      text.className = "journal-text";
      text.textContent = row.text;
      const time = document.createElement("span");
      time.className = "journal-time";
      // A time is not a sentence: it is rendered with `dir="ltr"` semantics by
      // being its own element, and never translated.
      time.textContent = row.time;
      el.append(text, time);
      deps.list.appendChild(el);
    }
  }

  async function refresh(): Promise<void> {
    // As in history: a ready journal stays on screen while its re-read is
    // in flight; only a not-yet-ready one enters loading. A landed failure
    // still replaces ready with the failed state (single-state model).
    if (load.kind !== "ready") load = { kind: "loading" };
    load = await loadRemoteData(async () => journalRows(await deps.load()));
    paint();
  }

  function wire(): void {
    deps.clearButton.addEventListener("click", async () => {
      if (!(await deps.confirm(t("journal.clearConfirm")))) return;
      void deps.clear().then(refresh, () => {
        load = { kind: "failed" };
        paint();
      });
    });
  }

  return { refresh, paint, wire };
}
