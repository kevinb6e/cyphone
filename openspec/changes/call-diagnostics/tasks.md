# Tasks

One finding per commit, red before green. The plumbing this draws already exists
— the engine seam reads baresip's counters and the shell pushes them once a
second — so every task here is in the window.

## 1. The rows

- [x] 1.1 **RED.** `app/src/diagnostics.ts`: `metricRows(metrics)` returning the
      label/value pairs, pure and DOM-free. Test that the received codec gets a
      row only when it differs from the sent one, that a bitrate is written in
      kbit/s, and that every word comes from the table.
- [x] 1.2 **GREEN.** The rows themselves, and the strings for them in both
      tables.
- [x] 1.3 An unmeasured call says it is being measured rather than showing
      zeroes (design.md Decision 5). Test it.

## 2. The panel

- [x] 2.1 **RED.** The *Détails* control on the call screen, offered only for a
      call with media, and the panel it opens: markup, a class for the state,
      and the rule that the keypad closes when it opens and the reverse.
- [x] 2.2 Draw the rows from `main.ts`'s `callMetrics` event as it arrives, so
      the panel follows a call rather than freezing on its first second.
- [x] 2.3 Nothing to show when the call ends: the panel closes with the call,
      and the last reading is not left on the screen of the next one.
- [x] 2.4 The styles, so the panel fits the call card at the minimum window
      height without moving the End control.

## 3. Look at it running

- [ ] 3.1 Place a call and open the panel: the negotiated codec, the encryption
      state, and bitrates that move.
- [ ] 3.2 Open the keypad with the panel open, and the reverse.
- [ ] 3.3 Hold the call and confirm the figures are still there when it resumes.
- [ ] 3.4 Answer a call before its media is up and confirm the panel says it is
      measuring rather than showing zeroes.
