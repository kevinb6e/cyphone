# Proposal

## Why

A call that sounds bad is a call with no explanation anywhere in the app. The
window says the call is up, the timer runs, and the audio is hollow, or
chopping, or the far end's voice arrives half a second late. Everything that
would say *why* — which codec was actually negotiated, whether the media is
encrypted at all, whether the jitter buffer is throwing frames away — exists
inside baresip at that moment and is reachable through its own API. Nothing in
the shell asks for it, so the user is left with a qualitative complaint and
nothing to act on.

The two answers that change what a user does next are both one number away:

- **the codec that negotiated**, because a call that fell back to G.711 when the
  account was ordered for Opus is a setting somebody broke, not a network
  problem, and it is invisible without asking;
- **whether the media is encrypted**, because a softphone that silently runs
  unencrypted over a network that was supposed to be SRTP is a security
  question, not a quality one.

## What Changes

- **A *Détails* control on the active call**, beside Mute, Hold and the keypad,
  opening a compact panel of the numbers baresip keeps: the codec being sent and
  the one being received, whether the media is encrypted, frames the jitter
  buffer lost, frames that arrived late or out of order, and the bitrate in each
  direction.
- **It updates while the call runs**, about once a second, from the engine's own
  counters — not the first second's, and not an average over the call.
- **Opening it closes the keypad**, because both take the same room and the End
  button is not allowed to move.

### Not in this change

No history of these numbers. The journal records one entry per call that
connected, with the codec and the encryption; this is the live view, and the two
answer different questions.

No charts, no graphs, no thresholds, no warnings. A number a user cannot act on
is a number that makes a screen busier.

No settings. The codec order is the Codecs card, the encryption is the account's,
and this panel reports what happened rather than offering to change it.

## Impact

- `app/src/diagnostics.ts` — new: the rows, and the panel that draws them.
- `app/src/call-ui.ts` — the *Détails* control joins the call controls.
- `app/src/main.ts`, `app/index.html`, `app/src/styles.css`, `app/src/i18n.ts` —
  the panel, its toggle and its strings.
- `openspec/specs/call-diagnostics` — new capability.

Nothing below the window changes: the engine seam already reports these counters
and pushes them about once a second (see the `error-log` change), so this draws
them and adds no plumbing.
