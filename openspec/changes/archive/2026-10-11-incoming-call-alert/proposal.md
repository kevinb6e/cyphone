# Proposal

## Why

A call that arrives while the user is doing something else has to reach them,
and today it barely does — in three ways, one of which is a feature that was
never built and two of which were bugs.

**Nothing rings.** An incoming call appears in the window and changes the tray
tooltip, and makes no sound at all. A softphone that is silent is a softphone
the user finds out about too late: the window is behind whatever they were
doing, and the only signal is a tooltip. Every other phone they own rings; this
one does not.

**The incoming-call notification never fired.** It is posted only when the
window is unfocused, and the code asked that question *after* the incoming call
had already brought the window forward and focused it — so the answer was
always "focused", and the alert gated on it was dead. Fixed as a bug in
`bdfb2fa`; this change pins the behaviour so it cannot regress.

**The notification named the URI, not the caller.** The body was the peer the
core carries, `sip:user@host:port`, where `desktop-integration` asks for the
caller name/number. The number is fixed; the contact name is not wired, because
the owner thread cannot reach the contacts database without a round-trip onto
itself.

## What Changes

- **A ring signal on incoming calls**, repeated while the call rings and
  stopped the instant it leaves `incoming`. No ring for the outgoing leg:
  ringback, when there is any, is the network's.
- **The window raise and the notification are both for the same event, and
  neither cancels the other.** An incoming call brings the window forward *and*
  posts the alert, whatever the user was looking at.
- **The alert names the caller** — the contact name when the local contact book
  has one, otherwise the number, never the SIP URI.
- **The alert is shown in the app's language**, as every other string is. The
  notification titles and bodies are currently English in a French app.

### Not in this change

No custom or per-contact ringtones, and no ringtone picker. One signal, in the
app's own sound.

No reading of the OS silent / do-not-disturb state and no volume control. The
ring sounds when a call rings; respecting the desktop's own audio policy is a
larger piece of work and belongs with a preferences screen.

No ringback for outgoing calls. baresip already renders it from the network's
early media; the app adds nothing and should not duplicate it.

No vibration and no mobile shell — there is no mobile target.

No change to the engine. The ring is the shell's, because the shell is what
knows the window, the tray and the notification, and because the signal has to
stop on a state transition the shell already observes.

## Impact

- `app/src-tauri/src/tone.rs` or a sibling module — the ring pattern, alongside
  the DTMF synthesis the shell already owns.
- `app/src-tauri/src/host.rs` — start and stop on the call state, the
  notify-before-raise order, and the caller label.
- `app/src-tauri/src/model.rs` — nothing, unless the caller label rides the
  event rather than being resolved on the owner thread.
- `apple/Sources/SoftphoneMac/**` — the same policy when the Swift shell is
  brought to parity. Not this change; recorded so the two do not drift.
- `openspec/changes/*/specs/call-control`, `.../desktop-integration` — the
  deltas below.

### Ordering

The `call-control` delta here adds a requirement beside `telephone-ui-redesign`'s
"Outgoing calls" and "Incoming calls", and the `desktop-integration` delta
modifies a requirement `bootstrap-softphone` introduces. As with
`codecs-and-sidebar`, both of those changes must archive before this one, since
their requirements are still in their change rather than in `openspec/specs/`.
`openspec validate` reports this as an INFO, not an error.
