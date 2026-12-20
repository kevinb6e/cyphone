// Turning a stored peer into something the dial field can hold.
//
// Call history stores whatever the far end sent: `sip:600@pbx.example.com`.
// Putting that in the dial field is worse than useless — it is not a number,
// it cannot be edited into one, and the field's own hint says "Number or SIP
// address" while offering a string that is neither in a form a person types.
// Re-dialling wants the user part: `600`.
//
// Split out of main.ts so it can be tested without a DOM.

/// The user part of a SIP or tel URI, or the input unchanged when there is no
/// user part to take. Deliberately lossy in one direction only: it never
/// invents anything and never returns empty for a non-empty input, so a peer
/// it does not understand still reaches the dial field intact.
export function dialable(peer: string): string {
  let s = peer.trim();
  if (s === "") return "";

  // <sip:600@host> — the angle brackets are addressing, not part of the URI.
  if (s.startsWith("<") && s.endsWith(">")) s = s.slice(1, -1);

  const scheme = /^(sips?|tels?):/i.exec(s);
  if (scheme) s = s.slice(scheme[0].length);

  // URI parameters belong to the address, not to what you dial.
  const semi = s.indexOf(";");
  if (semi >= 0) s = s.slice(0, semi);

  const at = s.lastIndexOf("@");
  const user = at >= 0 ? s.slice(0, at) : s;

  // `sip:@host` and friends: nothing to dial, so hand back what came in
  // rather than an empty field.
  return user === "" ? peer : user;
}
