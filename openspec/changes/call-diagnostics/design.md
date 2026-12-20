# Design

## Decision 1 — The numbers are pushed, not polled

The obvious shape is a command the window calls once a second. It is the wrong
one here, because the shell *already* emits a live-quality event while a call is
up — the journal needs the same reading to describe a finished call, since the
counters die with the media stream (see the `error-log` change, Decision 5).

So the panel draws `UiEvent::CallMetrics` as it arrives, about once a second,
and this change adds no command, no poll and no second source of truth. A
snapshot could not carry it: snapshots are emitted when state *changes*, and a
call that is simply working does not change, so a panel reading a snapshot would
show the call's first second forever.

## Decision 2 — Rows are built by a pure function

`metricRows(metrics)` returns `{ label, value }` pairs and takes no DOM, in the
style of `history-filter.ts` and `journal.ts`. Two reasons, both practical: the
decisions worth testing are in it — whether the received codec gets a row, how a
bitrate is written, what an unmeasured call says — and the strings it produces
have to come from the table like every other string in the app.

## Decision 3 — A toggle, and the keypad yields

The panel cannot be always-on. The call screen shares one card with the peer,
the timer, four controls, the keypad and the End button, and the spec has
required since the redesign that End never moves; a permanently-open stats block
would push it. So the figures sit behind a *Détails* control.

Keypad and panel want the same room, so they are mutually exclusive: opening one
closes the other. The alternative — both at once — is a card that grows past the
window at the minimum height, which is exactly the failure the keypad's own
"push rather than replace" rule was written to avoid.

## Decision 4 — The control is offered only for a call with media

`active` and `held` have media and therefore numbers. An unanswered incoming call
has neither, and a control that opens a panel saying "there is nothing here" is
worse than a control that is not there — the same rule the redesign applied to
every dimmed placeholder.

## Decision 5 — Unmeasured is not zero

Every field of `CallMetrics` is a `u32` counter, so "no measurement" and "zero"
are the same value in the engine's shape. For the first second of a call that is
almost true and it is the wrong answer for the panel: *0 packets lost* is a fact
about a call that has been talking, and *nothing to report yet* is a different
statement. The window therefore keeps a distinct "no reading" state — the
absence of a reading rather than a reading of zeroes — and says so.
