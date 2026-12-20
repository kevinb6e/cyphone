# Tasks

One finding per commit, red before green. Sections 1 and 2 are independent;
3 depends on 2 because it changes the strings 2 introduces.

## 1. The ring (finding 3a: nothing rings)

- [x] 1.1 **RED.** Add the pure decision to `app/src-tauri/src/tone.rs` or a
      sibling: given the call kind and whether a ring is already playing, is
      the ring playing now. Test it — entering `incoming` starts it; a second
      `incoming` render does not restart it; `active`, `held`, `ended` and
      `idle` stop it; an outgoing call never starts it. This is the
      `account-status.ts` / `timerStart` shape, so it needs no audio device to
      test.
- [x] 1.2 **GREEN.** The repeating pattern — two bursts, a pause — with a stop
      that takes effect immediately rather than at the end of the current
      burst.
- [x] 1.3 Drive it from the call state on the owner thread, next to where the
      tray tooltip is already refreshed from the snapshot. The ring must not go
      through the engine's audio path (design.md Decision 1).

## 2. The alert names the caller, and is not cancelled by the raise

- [x] 2.1 **RED.** Extend the host test that covers the caller label: a SIP
      URI becomes its number, a `sips:` URI likewise, a bare address likewise,
      a contact-book hit becomes the name, and a missing entry falls back to
      the number rather than to an empty body.
- [x] 2.2 Resolve the label in `owner_loop`'s poll, where `Phone` and its
      database are reachable, and carry it on the event. The notification
      handler formats; it does not look anything up — it runs on the owner
      thread and cannot round-trip to itself (design.md Decision 5).
- [x] 2.3 **RED.** A test that the notify decision is taken on the focus state
      from *before* the window is raised. This is the bug fixed in `bdfb2fa`;
      the test is what stops it coming back.
- [x] 2.4 Confirm the ordering holds for the missed-call path too, where the
      notification is driven by the snapshot rather than by the event.

## 3. The alert is in the app's language

- [x] 3.1 Move the notification titles and bodies onto the same string table
      the rest of the shell reads, so no user-facing text is English in a
      French app.

## 4. Look at it running (finding 3)

- [ ] 4.1 An incoming call rings with the window hidden, with it visible, and
      with it focused on another section; the ring stops on answer and on
      reject, and does not continue into the call.
- [ ] 4.2 An incoming call while the window is hidden posts the notification
      *and* brings the window forward; answering from the notified state works.
- [ ] 4.3 A missed call names the caller in the notification, and a call from
      a number in the contact book shows the contact's name.
