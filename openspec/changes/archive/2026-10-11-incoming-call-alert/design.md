# Design

## Decision 1 — The ring is the shell's, not the engine's

baresip can be told to render ringtone (`ringtone` / `ausine` modules), and
that was the first candidate. Rejected: the signal has to stop the moment the
call leaves `incoming`, and the shell is what observes that transition. Routing
it through the engine also puts it on the same audio path as the call itself,
where a half-established call can already be holding the device. The shell
already owns local audio feedback for the keypad, so the ring belongs beside
it, and the engine keeps being only what talks SIP.

## Decision 2 — The Tauri shell produces it in Rust, beside the DTMF synthesis

The two candidates are the Rust shell (`tone.rs`, which already synthesizes
DTMF pairs through `cpal`), and the frontend, where Web Audio would do it in a
few lines with no Rust dependency at all — the frontend is the natural home for
presentation, and that is the cheaper of the two.

Rejected anyway: the ring must sound while the window is **hidden**, and that
is exactly the window state in which a webview throttles or suspends its timers
and audio graph. A ring that is reliable only when the window is visible is not
a ring. Rust-side synthesis has no such state, and it starts from a module that
already exists.

If the frontend route is ever taken, the hidden-window case is the first thing
to verify, not the last.

## Decision 3 — The pattern repeats on a fixed interval, and stops on a signal

The signal is two short bursts with a pause, repeating. What matters for the
spec is only that it repeats and that it stops when the state leaves
`incoming`; the exact waveform is not a contract. The player is owned by the
owner thread so that "stop" is not a message that can queue behind a slow poll
tick — the same reason the sound is not sent through the engine.

## Decision 4 — Order between notifying and raising is part of the requirement

`handle_notifications` ran *after* `show_main_window`, which focuses the
window, so the "only when unfocused" check was always false by the time it was
asked and an incoming call never posted anything. Fixing the order fixes the
bug, but the order is not an implementation detail to be rediscovered: the two
behaviours are for the same event and different situations — the window is
raised because the call must be answerable, the notification is posted because
the user may be looking somewhere else entirely. Neither is allowed to cancel
the other, so the requirement states it.

## Decision 5 — The caller's name is resolved where the contact book is

`handle_notifications` runs on the owner thread — it is called from the closure
`owner_loop` emits through. It therefore cannot resolve a contact name by
sending a command to the phone, because it *is* the phone's thread and the
reply would never be served.

So the label is resolved in `owner_loop`'s poll, where `Phone` and its database
are in hand, and carried on the event to the sink. The handler formats; it does
not look anything up.

This is also where the fallback rule lives: contact name, else the number, else
nothing readable left to show — which must still not produce an empty body, the
way `prettyPeer` and `dialer` both refuse to hand back an empty string where
the user clicked.

## Decision 6 — Out of scope, deliberately

No reading of the OS do-not-disturb or silent state, and no volume control.
Both are preferences, and the preferences screen is where they belong; a ring
that consults them from nowhere is a ring with an invisible setting. No
per-contact ringtones. No ringback for outgoing calls — that is the network's
early media and baresip already renders it.

The Swift shell is not touched here, but the policy is written to be one both
shells can honour, so the two do not drift while it is being built.
