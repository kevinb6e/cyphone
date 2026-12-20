/** Call-transfer screen state (call-transfer spec).
 *
 *  One panel carries both transfer modes, so the decision "what is on
 *  screen right now" is a pure function of three facts: whether the user
 *  opened the screen, whether a consultation is running, and what the
 *  target field holds. main.ts applies the result to the DOM; this module
 *  is where the screen flows are tested.
 */

/** The consultation leg while one is up, as the snapshot carries it. */
export interface Consultation {
  peer: string;
  answered: boolean;
}

/** What the transfer screen shows. */
export type TransferMode =
  /** Screen closed (or no call): nothing of it on screen. */
  | "hidden"
  /** Target entry for a blind transfer; no consultation running. */
  | "blind"
  /** Consultation dialed, target not answered yet: completing is not
   *  offered (the spec completes after "the consultation call is
   *  answered"). */
  | "consulting"
  /** Consultation target answered: completion offered. */
  | "consultAnswered";

export interface TransferPanel {
  mode: TransferMode;
  /** Target field, trimmed: the address the two blind actions send. */
  target: string;
  /** The blind actions (send, consult first) are usable: a dead button
   *  for an empty target is worse than none (ui-shell no-unfinished-
   *  controls rule). */
  canStart: boolean;
  /** i18n key for the consultation status line, null outside consult. */
  statusKey: "transfer.consulting" | "transfer.answered" | null;
}

/** Derive the whole screen from its inputs. */
export function transferPanel(
  open: boolean,
  consultation: Consultation | null,
  rawTarget: string,
): TransferPanel {
  const target = rawTarget.trim();
  if (consultation) {
    const answered = consultation.answered;
    return {
      // A running consultation owns the screen: falling back to entry
      // mid-transfer would let the user start a second one.
      mode: answered ? "consultAnswered" : "consulting",
      target,
      canStart: false,
      statusKey: answered ? "transfer.answered" : "transfer.consulting",
    };
  }
  return {
    mode: open ? "blind" : "hidden",
    target,
    canStart: target.length > 0,
    statusKey: null,
  };
}
