/** Contact presence and voicemail state as the views read them
 *  (presence-mwi spec + ui-shell's voicemail requirement).
 */

/** Status vocabulary the core reports. */
export type PresenceStatus =
  | "available"
  | "busy"
  | "away"
  | "on_phone"
  | "offline"
  | "unknown";

/** A status with no words draws nothing: `unknown` is the state of a
 *  contact that was never subscribed (no SIP address) or whose server
 *  never answered, and a dot saying nothing would be decoration. */
const STATUS_KEY: Record<PresenceStatus, string | null> = {
  available: "presence.available",
  busy: "presence.busy",
  away: "presence.away",
  on_phone: "presence.onPhone",
  offline: "presence.offline",
  unknown: null,
};

/** The row's status label key, or null for a contact with nothing to show. */
export function contactStatusLabel(status: string | null | undefined): string | null {
  if (status === null || status === undefined) return null;
  return STATUS_KEY[status as PresenceStatus] ?? null;
}

/** The voicemail chip: the count when there is one, no chip at all at
 *  zero — a chip reading zero is exactly what the spec forbids. */
export function voicemailChip(unheard: number): { show: boolean; count: string } {
  return { show: unheard > 0, count: String(unheard) };
}
