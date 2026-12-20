# Tasks

One finding per commit, red before green. Section 1 is the log itself and can be
tested without a window; sections 2 and 3 are the two halves of showing it.

## 1. The journal, and what goes in it

- [x] 1.1 **RED.** `app/src-tauri/src/journal.rs`: an entry, a bounded list
      (200), append that drops the oldest, read and clear. Test the bound at the
      boundary — appending one more than it holds leaves the newest and drops
      the oldest — and test that a file that cannot be read comes back empty
      rather than as an error.
- [x] 1.2 **GREEN.** The file beside the account: one JSON array, rewritten
      whole on append (design.md Decision 3). Test round-trip through a temp
      directory.
- [x] 1.3 **RED.** Record where a failure is raised: a command's error on its
      way out of `PhoneHost::roundtrip`, a notice in the owner loop, a refused
      registration on the transition into `Failed` and not once per snapshot.
      Test the registration case specifically — three snapshots, one entry.
- [x] 1.4 `get_journal` and `clear_journal`, and the DTO the window reads.

      Recording a command's failure lives in `roundtrip` rather than in each
      command: every command routes through it, so one added later cannot
      forget, and the journal stays a side effect of telling the user rather
      than a second path that could disagree with what the window was told.

## 2. The section

- [x] 2.1 **RED.** `app/src/journal.ts`: render the entries newest first, each
      with its time, its phrase from the table and its detail. Test that an
      entry with a code the table does not know shows the code, that an entry
      with no code shows only its detail, and that an empty journal says so.
- [x] 2.2 The fifth section: `nav.ts`, `index.html`, the *Diagnostic* group,
      ⌘5/Ctrl+5, and its strings in both tables. The `ui-shell` delta already
      says five.
- [x] 2.3 The clear control, confirmed before it removes anything, and the
      re-read after clearing so the list is what the file says.

      Side effect worth knowing: the pinned Paramètres was ⌘4 and is now ⌘5,
      because the pinned entry is drawn by position and Journal sits above it.
      The `ui-shell` requirement and `nav.test.ts` both say so.

## 3. Calls, too

- [x] 3.1 **RED.** An entry becomes one of two shapes — a failure, or a call
      with its peer, direction, duration, codec and encryption. Test that both
      round-trip through the file and that a call entry holds no rendered
      wording: the words are looked up when the section is drawn, so an entry
      recorded in French reads in English.
- [x] 3.2 **RED.** Record a call that connected when it ends, from the last
      measurement taken while it was still up — and only for calls that
      connected, and only once however many states it passed through.
- [x] 3.3 The live measurement itself: `CallMetrics` on the engine seam, read
      from baresip's own stream counters about once a second while a call is
      up, and pushed as an event. **Pushed, not polled**: a snapshot is emitted
      only when state changes, and a call that is simply working does not
      change, so a panel reading a snapshot would show the first second of the
      call forever.
- [x] 3.4 The call row in the section, and its strings in both tables.

## 4. Look at it running

- [ ] 4.1 Fail a save with a blank password and read the entry: phrase in the
      app's language, the core's sentence beside it.
- [ ] 4.2 Switch the language with the journal on screen and confirm the
      phrases change and the details do not.
- [ ] 4.3 Make a call that works and read its entry: direction, duration, codec
      and encryption, with the codec being the one that negotiated.
- [ ] 4.4 Clear it, restart, and confirm it is still empty.
- [ ] 4.5 Refuse the registration confirmation and confirm nothing was removed.
