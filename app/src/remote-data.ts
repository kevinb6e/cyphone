// The one load state every list holds: not-yet-read, read-and-failed, or
// read. The data array and the failure are alternatives inside a single
// value, never parallel variables — a parallel boolean next to an array can
// disagree with it (empty-but-failed repainting as empty), and a failure
// painted straight into the DOM is forgotten by the next repaint. Holding
// the outcome in one value makes both impossible: every paint reads the
// same state the read produced.

import { errText } from "./notice.ts";

export type RemoteData<T> =
  | { kind: "loading" }
  // `error` is the captured failure text, for the lists that show it (the
  // account list does); lists that word the failure themselves at paint
  // time (history, journal, contacts) may omit it.
  | { kind: "failed"; error?: string }
  | { kind: "ready"; data: T };

/** The data of a ready state, and nothing otherwise — loading and failed
 *  must never be readable as an (empty) list. */
export function readyData<T>(state: RemoteData<T>): T | null {
  return state.kind === "ready" ? state.data : null;
}

/** Run one read into its load state, keeping the failure's text with it. */
export async function loadRemoteData<T>(load: () => Promise<T>): Promise<RemoteData<T>> {
  try {
    return { kind: "ready", data: await load() };
  } catch (err) {
    return { kind: "failed", error: errText(err) };
  }
}
