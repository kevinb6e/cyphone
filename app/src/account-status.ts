// What the account header says.
//
// Split out of main.ts because it is the whole of the rule and it needs no
// DOM, so it can be tested with `node --test`. The rule is: connected names the
// account ("Connecté · ext. 1001"), and connecting and failure are worth
// saying out loud. With no account there is nothing to say at all — the header
// must not claim a connection to an account that is not there.
//
// The remembering of a failure is the substance. `softphone-core` re-enters
// `registering` on every automatic retry, so a server that never answers
// spends nearly all its time in `registering` and the failure itself is on
// screen for about a second. Without carrying it forward the header reads
// "Connecting…" indefinitely, which is what made the old strip feel like a
// lie rather than a status.

import { t } from "./i18n.ts";
import type { AccountDto } from "./types.ts";

export interface RegFailure {
  code: string;
  /// When this failure was first seen, not when it was last rendered.
  at: number;
}

/**
 * Why registration failed, as a sentence.
 *
 * The core sends a stable code — `authentication`, `unreachable` — and the
 * phrase for it comes from the table. A code with no entry is rendered as the
 * code itself rather than as nothing: a new reason has to be visible on screen
 * to be noticed, which is the same rule `t()` already applies to keys.
 */
export function reasonText(code: string): string {
  const key = `reason.${code}`;
  const text = t(key);
  return text === key ? code : text;
}

export interface StatusLine {
  /// Drives the dot's colour.
  dot: "registered" | "registering" | "failed" | "unregistered";
  /// The line under the name. Empty when there is nothing worth saying.
  text: string;
  /// The failure to remember and pass back in on the next call.
  failure: RegFailure | null;
}

/// `last` is the previous call's `failure`, or null. `now` is a clock reading,
/// injected so the retry counter is testable. `identity` is the account's own
/// name for itself, empty when there is none to name. `hasAccount` is the
/// backend's "an account is configured".
export function statusLine(
  acct: AccountDto,
  last: RegFailure | null,
  now: number,
  identity: string,
  hasAccount: boolean,
): StatusLine {
  // No account, so there is nothing a connection could be to. The engine's
  // last state is not evidence of one: it is set and cleared together with the
  // account, and a caller that passes them out of step is asking for a header
  // that claims a connection to an account it cannot name. The account card
  // takes "is there an account" from the same flag, so the two cannot
  // disagree — which is how the card came to read "Aucun compte" next to a
  // header reading "Connecté".
  //
  // And it says *not configured*, not *not registered*: with no account there
  // is nothing that could have registered. The two are different states and
  // the header has no business conflating them.
  if (!hasAccount) {
    return { dot: "unregistered", text: t("reg.notConfigured"), failure: null };
  }

  if (acct.kind === "registered") {
    // The line is built around a name. Without one — settings that could not
    // be read — say only that it is connected, rather than leave the separator
    // dangling after "Connecté".
    return {
      dot: "registered",
      text: identity === "" ? t("reg.registered") : t("bar.connected", { ext: identity }),
      failure: null,
    };
  }

  if (acct.kind === "failed") {
    // Stamp it once. Re-stamping on every render would restart the counter
    // every time the snapshot ticked.
    const failure = last?.code === acct.code ? last : { code: acct.code, at: now };
    return { dot: "failed", text: reasonText(acct.code), failure };
  }

  if (acct.kind === "registering") {
    if (last) {
      const secs = Math.max(1, Math.round((now - last.at) / 1000));
      return {
        dot: "registering",
        text: t("reg.retrying", { reason: reasonText(last.code), secs: String(secs) }),
        failure: last,
      };
    }
    return { dot: "registering", text: t("reg.registering"), failure: null };
  }

  // Unregistered: no account, or deliberately offline. The keypad's own hint
  // already says what to do, so this says nothing rather than "Offline".
  return { dot: "unregistered", text: "", failure: null };
}

/// The same state as a word, for the Settings card. That screen has room and
/// the user is looking at the account on purpose, so it spells the state out
/// where the header shows a dot.
export function statusWord(acct: AccountDto, last: RegFailure | null): string {
  switch (acct.kind) {
    case "registered":
      return t("reg.registered");
    case "failed":
      return reasonText(acct.code);
    case "registering":
      return last ? reasonText(last.code) : t("reg.registering");
    case "unregistered":
      return t("reg.unregistered");
  }
}

/// The account's own name for itself: "ext. 1001" when the username is an
/// extension, otherwise the bare username. Empty when there is no account.
export function identityLabel(username: string): string {
  if (username === "") return "";
  return /^\d+$/.test(username) ? `ext. ${username}` : username;
}
