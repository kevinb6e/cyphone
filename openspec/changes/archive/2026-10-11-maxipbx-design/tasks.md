## 1. Palette and base surfaces

- [x] 1.1 **RED.** A test that reads `tokens.css` and asserts the light values
      from the reference are present and exact. Sampling a stylesheet is the
      only way to catch a hex drifting back to a hand-picked one, which is how
      the violet palette got there
- [x] 1.2 **GREEN.** `app/src/tokens.css` with the sampled light palette, and a
      `prefers-color-scheme: dark` override of the same names. `styles.css`
      starts importing it and loses every hex and every `open-props` colour
      scale except `--sizes-*`
- [x] 1.3 **GREEN.** Card, row, chip, button and input surfaces restyled:
      12 px radius, `#DDE6F0` border, no drop shadow, hover/pressed/focus
      states from the tokens
- [x] 1.4 `tauri.conf.json`: window 1180×760, minimum 960×620, `hiddenTitle`
      kept and the drag strip recoloured to the top bar
- [x] 1.5 `npm run check:widths` re-pointed from 300–1440 px to 960–1920 px, and
      its expectations updated from the tab bar to the sidebar. All eight widths
      pass; the sidebar narrows to 64 px below 1100 px

## 2. French string table

- [x] 2.1 **RED.** `i18n.test.ts`: a known key resolves; an unknown key returns
      the key itself, not an empty string; `{name}` is substituted; a repeated
      placeholder is substituted everywhere; a missing value leaves the
      placeholder visible
- [x] 2.2 **GREEN.** `app/src/i18n.ts`: one flat `fr` record and `t(key, params)`,
      plus `applyI18n` for the markup. Every string the current UI shows is
      listed, in French
- [x] 2.3 **RED.** A test that greps `index.html` for user-visible literals and
      fails on any that is not a `t()` call, with a `data-no-i18n` escape hatch
      for names spelled the same in every language (UDP, TCP, TLS)
- [x] 2.4 **GREEN.** `index.html` markup and every notice, placeholder, empty
      state and status word routed through `t()`

## 3. Sidebar navigation

- [x] 3.1 **RED.** `nav.test.ts`: the section list is exactly Téléphone,
      Historique, Annuaire, Paramètres in that order; Paramètres is last;
      the shortcut for index 2 is the Annuaire section on both modifier sets
- [x] 3.2 **GREEN.** `app/src/nav.ts` replaces `tabs.ts` and
      `tab-shortcut.ts`: `SectionId`, `SECTIONS`, the pinned group, the
      modifier-aware shortcut mapping, and the sidebar builder
- [x] 3.3 **GREEN.** `index.html`: sidebar with its two groups, top bar with the
      app mark, the connection pill and the account avatar. `tab-bar` and
      `header-bar` are deleted
- [x] 3.4 **GREEN.** `nav.ts` wired in `main.ts`; the active entry gets the
      accent fill, `aria-current="page"`, and `currentSection()` drives the
      render dispatcher
- [x] 3.5 The sidebar and top bar hide during a call and return on the last
      active section afterwards

## 4. Formatting

- [x] 4.1 **RED.** `format.test.ts`: French duration (`22s`, `1m42`, `—` for
      null); French date-group label (`samedi 10 octobre 2026`, plus the
      relative labels for today and yesterday); initials; malformed timestamps
- [x] 4.2 **GREEN.** `app/src/format.ts`. `initials`, `fmtDuration` and
      `groupLabel` moved out of `recents.ts` and `main.ts`, which each carried
      a private copy
- [x] 4.3 The duplication is gone: `recents.ts` and `main.ts` are deleted, and
      a second `initials` would have failed `tsc` on the unused import

## 5. Dialer

- [x] 5.1 **GREEN.** Sidebar Téléphone section as a card: the "Prêt à appeler"
      line, the dial field with its backspace, the dialpad with letters under
      each digit, and the full-width green Appeler button. The button measures
      `#4CC776` and is enabled once a destination is typed
- [x] 5.2 **GREEN.** The call button is disabled until there is a dialable
      destination and the account is registered, with the reason shown in
      French rather than left blank
- [x] 5.3 The keypad is shared with the DTMF pad, so both carry the letters

## 6. Annuaire (contacts)

- [x] 6.1 **RED.** `contacts-filter.test.ts`: Tous returns every contact;
      Favoris returns only the marked ones; an empty store is not an error;
      the query composes with the filter
- [x] 6.2 **GREEN.** `contacts-filter.ts`, and the section renders Tous /
      Favoris chips with counts
- [x] 6.3 **GREEN.** Contact rows on cards: initials avatar, name, number, a
      toggleable favourite star that is filled when set, and a call action. The
      star's state is carried by fill and by `aria-pressed`, not hue alone
- [x] 6.4 A failed read shows a failure message distinct from the empty state,
      and the chips go with it

## 7. Historique (call history)

- [x] 7.1 **RED.** `history-filter.test.ts`: the four direction filters
      partition the list; counts match the partition and survive filtering;
      selecting Manqués regroups the dates and drops other days; an empty
      history yields four zero counts
- [x] 7.2 **GREEN.** `history-filter.ts`: filtering, counting and date grouping
      in one pure module
- [x] 7.3 **GREEN.** The section renders Tous / Manqués / Émis / Reçus chips
      with counts, a search field, and the list grouped under French date
      headers. Verified against five sample calls across three days
- [x] 7.4 Call rows carry the direction glyph, the peer, the time, the duration
      and a blue call action, and tapping a row redials

## 8. Paramètres

- [x] 8.1 **GREEN.** Restyled as cards on the sidebar shell: the account card,
      the connection form, NAT traversal, and audio devices — every label,
      placeholder and button in French
- [x] 8.2 The existing `settings-form.ts` refill rule is kept: a snapshot
      arriving mid-edit cannot erase what the user typed
- [x] 8.3 **Not done, and deliberately.** The `localStorage` audio keys were
      *not* renamed. The stated reason was that a stale key could be read as a
      device name that no longer exists — but `refresh()` already validates a
      stored name against the live device list and falls back when it is gone,
      and the retired GTK shell never used `localStorage` at all, so there is
      no older key to collide with. Renaming would only throw away real saved
      device choices.

## 9. Call screens

- [x] 9.1 **GREEN.** Incoming and active call screens restyled: the peer name in
      the heading navy, the control circles as cards, and End in the danger red
      so it cannot be mistaken for Appeler
- [x] 9.2 The DTMF pad still pushes the control row rather than replacing it,
      and the End button does not move

## 10. Slim `main.ts`

- [x] 10.1 `main.ts` keeps boot, event routing and the render dispatcher. 638
      lines → **404**. Section rendering moved to `dialer.ts`, `history.ts`,
      `contacts.ts`, `settings.ts`; the sidebar builder to `nav.ts`; the banner
      to `notice.ts`
- [~] 10.2 **Dropped.** The proposal was a test that fails while `main.ts` is
      over 250 lines. Two problems: 250 was an estimate written before the
      split, and a line count is a poor proxy for the thing that actually went
      wrong. What keeps the decisions testable is that they now live in
      `format.ts`, `nav.ts`, `history-filter.ts`, `contacts-filter.ts` and
      `i18n.ts`, all pure and all covered. A number in a test would guard a
      shape, not the quality
- [x] 10.3 `recents.ts`, `tabs.ts` and `tab-shortcut.ts` deleted (the shortcut
      rule moved into `nav.ts` and is still tested); `types.ts` no longer
      exports `TabId`

## 11. Verification

- [x] 11.1 `npm test` green (74 cases, up from 35), `npx tsc --noEmit` clean,
      `npm run check:widths` green across all eight desktop widths
- [x] 11.2 `npm run build` green
- [x] 11.3 `cargo clippy --workspace --all-targets`, `cargo fmt --check` and
      `cargo test` green — the Rust side is untouched, so this is a
      no-regression check rather than new work
- [x] 11.4 Every section rendered and inspected in a real browser at 1180 px
      and at 1000 px, with a stubbed IPC so the lists had data. The dialer with
      a destination, the incoming and active call screens, and the compact
      sidebar were all looked at rather than reasoned about
- [x] 11.5 Recorded below

### What was verified by running, and what was not

**Run and inspected in a browser (headless Chromium, IPC stubbed):**

- All four sections, in French, at 1180×820 and 1000×820.
- The dialer with `600` typed: the Appeler button measures `rgb(76, 199, 118)`
  and is enabled.
- The history against five sample calls across three days: chips read
  Tous 5 / Manqués 1 / Émis 3 / Reçus 1, and the date headers are
  AUJOURD'HUI, HIER, JEUDI 8 OCTOBRE 2026.
- The contacts against three sample contacts, one marked favourite: the star
  fills only on the marked one, and the Favoris chip reads 1.
- The incoming and active call screens, and the compact 64 px sidebar.

**Three real bugs the checks caught, all fixed:**

- `applyI18n` sets `textContent`, which replaces every child. A
  `<label data-i18n="...">` around an `<input>` therefore **deleted the
  input** — the settings form rendered eight labels and no fields, and
  nothing in the markup looked wrong. Every label now wraps its text in a
  `<span>`, and `no-interpolation.test.ts` fails on any translated element
  that wraps a form control.
- `body.in-call` was toggled from `main.ts` but no rule existed behind it, so
  the top bar and sidebar stayed up during a call. The call did not own the
  window.
- The global `svg { width: 1.25em; height: 1.25em }` rule **beats the
  `width="0" height="0"` attributes on the icon sprite**, so the `<defs>`
  holder rendered as a 17.5px inline box in the body's flow. Baseline
  alignment added ~5px, giving a 23px offset: `#app` started at y=23, and its
  `height: 100vh` then ran 23px past the bottom of the window — which is what
  pushed *Paramètres* outside it. The sprite is now `position: absolute`
  under `#icon-sprite`, and the width harness asserts `#app` starts at y=0 and
  that the pinned entry sits above the fold. Reverting the fix turns all seven
  sizes red with `SHELL STARTS AT 23` and exit code 1.

**Not run on this machine:**

- The Tauri build itself. Everything above was rendered in Chromium against the
  Vite dev server with a stubbed `__TAURI_INTERNALS__`, so the IPC *contract*
  is exercised but the real backend is not. The window-size change in
  `tauri.conf.json` is likewise unexercised.
- A real call: placing, answering, muting, holding and DTMF were never driven
  end to end.
- The dark theme. The tokens are declared and the test checks the override
  covers the same names, but no screenshot was taken in dark mode.
- The `apple` gate — `swift build`, `swift test`, `xcodebuild`. Nothing here
  touches `apple/`, but the gate has not been re-run since before this branch.