// Types mirroring the Rust DTOs in app/src-tauri/src/model.rs.
// Keep the two in sync by hand; there is no codegen (deliberate — small surface).

export type AccountDto =
  | { kind: "unregistered" }
  | { kind: "registering" }
  | { kind: "registered" }
  | { kind: "failed"; code: string };

export type EndDto =
  | { kind: "local" }
  | { kind: "missed" }
  | { kind: "remote"; reason: string }
  | { kind: "failed"; reason: string; class: string; code: number | null; cause: number | null };

/** One account in a snapshot: engine id (echoed into the id-addressed
 *  verbs), AOR, registration state (multi-account port). */
export interface AccountStatusDto {
  id: string;
  address: string;
  state: AccountDto;
}

/** One call in a snapshot. `id` addresses every call verb; `accountId`
 *  names the owning account. A just-ended row is present for one snapshot
 *  (state `ended`) so its reason and missed alert are shown. */
export interface CallDto {
  id: string;
  accountId: string;
  accountAddress: string;
  peer: string;
  state: CallDtoState;
  muted: boolean;
  /** On hold (`state` is `held`), as the call view's hold chrome reads it. */
  held: boolean;
  /** The attended-transfer consultation while one is up. `answered` gates
   *  the completion button — completing an unanswered consultation would
   *  REFER the peer to a phone nobody picked up. */
  consultation: { peer: string; answered: boolean } | null;
}

/** The call's state tag inside a snapshot row (the `state` field).
 *  `ringing` = the server answered the INVITE with 180 Ringing; the shell
 *  keys the local ringback tone on it (outgoing-call-ringback). */
export type CallDtoState =
  | { kind: "idle" }
  | { kind: "outgoing"; ringing: boolean }
  | { kind: "incoming" }
  | { kind: "active" }
  | { kind: "held" }
  | { kind: "ended"; end: EndDto };

/** Every tracked account and live call, each with its id. There is no
 *  singular account/call/peer/muted field (multi-account port). */
export interface UiSnapshot {
  accounts: AccountStatusDto[];
  calls: CallDto[];
  /** Unheard voicemail messages the server's message-summary reported;
   *  0 draws no chip (ui-shell voicemail spec). Engine-global: the last
   *  count heard on any line. */
  voicemailUnheard: number;
}

export type UiEvent =
  | { kind: "snapshot"; state: UiSnapshot }
  | { kind: "incomingCall"; call: string; peer: string; caller: string }
  | { kind: "callLogged" }
  | { kind: "callMetrics"; call: string; metrics: CallMetrics }
  /** A watched contact's presence changed (presence-mwi spec). */
  | { kind: "presenceStatus"; contactId: number; status: string }
  | { kind: "notice"; code: string | null; detail: string | null }
  /** Forwarded by the host mapping (ticket #40); the window renders account
   *  state from the snapshot and ignores this kind for now. */
  | { kind: "registrationFailed"; ua: string; code: string }
  /** End facts beside the identity (ticket #40); the window closes the call
   *  view from the snapshot row and ignores this kind for now. `caller` is
   *  filled on the owner thread for the shell's missed-call alert. */
  | {
      kind: "callEnded";
      ua: string;
      call: string;
      peer: string;
      caller: string;
      end: EndDto;
      direction: "outgoing" | "incoming";
      connected: boolean;
      startedAt: string;
      durationSecs: number | null;
    };

/** Call-forwarding rules as the core stores them. An empty target means
 *  that rule is off. */
export interface ForwardingDto {
  unconditionalTarget: string;
  busyTarget: string;
  noAnswerTarget: string;
  /** Ringing seconds before the no-answer rule diverts. */
  rings: number;
}

export interface AccountSettings {
  server: string;
  username: string;
  displayName: string | null;
  transport: "udp" | "tcp" | "tls";
  stunServer: string | null;
  /** Ordered codec preference, engine-spelled. Empty = engine's own order. */
  codecs: string[];
  hasPassword: boolean;
  forwarding: ForwardingDto;
}

/** One stored account in Settings: form settings plus its stable persisted
 * id, enabled flag and current engine registration. `ua` is null while the
 * line is untracked; `state` is always present, including for disabled accounts. */
export interface AccountListItemDto {
  id: string;
  server: string;
  username: string;
  displayName: string | null;
  transport: "udp" | "tcp" | "tls";
  stunServer: string | null;
  codecs: string[];
  hasPassword: boolean;
  forwarding: ForwardingDto;
  position: number | null;
  enabled: boolean;
  address: string;
  state: AccountDto;
  ua: string | null;
}

export interface AccountForm {
  server: string;
  username: string;
  displayName: string | null;
  transport: string;
  stunServer: string | null;
  /** `undefined` leaves the stored order alone; `[]` clears it. */
  codecs?: string[];
  password: string | null; // empty string = keep stored password
  /** `undefined` leaves the stored rules alone. */
  forwarding?: ForwardingDto;
}

/** One audio codec this build registered. `id` is the engine's identity. */
export interface CodecDto {
  id: string;
  name: string;
  srate: number;
  ch: number;
}

export interface AudioDeviceDto {
  name: string;
  hasInput: boolean;
  hasOutput: boolean;
  isDefaultInput: boolean;
  isDefaultOutput: boolean;
}

export interface RecentCallDto {
  id: number;
  peer: string;
  direction: "outgoing" | "incoming" | "missed";
  startedAt: string;
  durationSecs: number | null;
  contactName: string | null;
  /** The owning account's AOR (multi-account attribution). `null` for rows
   *  written before per-line attribution existed. */
  accountAddress: string | null;
  /** Failure class of a call that never connected. Missing/null otherwise
   *  and for rows written before the column existed. */
  failureClass?: string | null;
  /** SIP status code of the failure, when the close carried one. */
  failureCode?: number | null;
  /** The close text as the engine reported it; shown for class "other". */
  failureReason?: string | null;
}

export interface ContactDto {
  id: number;
  name: string;
  number: string;
  favorite: boolean;
}

/**
 * The phrases the Rust shell draws for itself: the tray tooltip and menu, and
 * the titles and bodies of OS notifications.
 *
 * The window owns the string table, so it hands these over rather than letting
 * the shell keep a second copy of a subset of it — the app's own spec forbids
 * exactly that, and a subset of a table is a second copy.
 */
/**
 * An error from a Tauri command. `code` names a phrase in the table and
 * `detail` is text the shell did not write — the engine's, the filesystem's,
 * SQLite's — shown as it arrived. A failure that is entirely someone else's has
 * no code.
 */
export interface UiError {
  code: string | null;
  detail: string | null;
}

/** A call that connected and is over, as the journal records it. Holds the
 *  numbers and the names, never a sentence: the wording is looked up when the
 *  section is drawn. */
export interface JournalCall {
  kind: "call";
  /** ISO 8601 UTC. When the call ended. */
  at: string;
  peer: string;
  direction: "incoming" | "outgoing";
  seconds: number | null;
  /** The codec that was in use at the last reading. */
  codec: string | null;
  secure: boolean;
}

/** A failure the app put in front of the user. */
export interface JournalFailure {
  kind: "failure";
  at: string;
  /** The table key the shell named the failure with, when it could. */
  code: string | null;
  /** What the layer below said, as it arrived. */
  detail: string | null;
}

export type JournalEntry = JournalCall | JournalFailure;

/** Live quality for the call that is up, pushed about once a second. */
export interface CallMetrics {
  txCodec: string | null;
  rxCodec: string | null;
  secure: boolean;
  rxPackets: number;
  txPackets: number;
  rxErrors: number;
  txErrors: number;
  rxBitrate: number;
  txBitrate: number;
  jbufLost: number;
  jbufLate: number;
  jbufOos: number;
  jbufDuplicates: number;
}

export interface ShellStrings {
  trayRegistered: string;
  trayRinging: string;
  trayUnregistered: string;
  menuShow: string;
  menuQuit: string;
  alertIncoming: string;
  alertMissed: string;
  alertUnknown: string;
}

