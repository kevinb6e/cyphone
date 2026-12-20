# Tasks

One finding per commit, red before green. Sections 1 and 2 make the language a
setting; section 3 is what makes it true of the shell as well. Section 4 is the
least visible and can be dropped on its own.

## 1. A second table, and the language as a setting

- [x] 1.1 **RED.** Split the table in `app/src/i18n.ts` into one record per
      locale and make `t()` resolve from the active one. Test: both locales
      hold the same keys; `t()` follows `setLocale()`; an unknown key is still
      the key itself; French is what an untouched app gets. The key-parity test
      is the one that stops a locale being a partial translation.
- [x] 1.2 **GREEN.** The English table. It has to be a real translation, not the
      French strings with the accents removed — a reviewer reads it.
- [x] 1.3 Persist the choice in `localStorage`, the way `sidebar.ts` does, and
      read it before the first `applyI18n()`, so the app does not paint French
      and then correct itself.
- [x] 1.4 **RED.** The *Langue* card in `index.html` and its wiring: an option
      per shipped locale, each named in its own language, the active one
      marked. Test that the card's markup survives `applyI18n()` — this is the
      shape that fails silently and deletes the control. (The generic guard in
      `no-interpolation.test.ts` covers this card without being told about it,
      and `i18n.test.ts` checks that every `data-i18n*` key in the markup
      resolves in *every* locale.)
- [x] 1.5 On change: `applyI18n()` again over the document, then re-render what
      the modules built rather than only what `data-i18n` fills — refresh the
      current section, the top bar and the visible banner. A switch that
      translates the chrome and leaves the list in the old language is the
      failure this task exists for.

## 2. How a date and a time are written

- [x] 2.1 **RED.** Take `fr-FR` out of the module constants in
      `app/src/format.ts`, write the date as `YYYY/MM/DD` and the clock as
      `HH:MM` on a 24-hour clock: a test that both read the same in every
      language and that every part is padded.
- [x] 2.2 Delete the per-locale `Intl` formatter and the locale tag it needed
      from `i18n.ts`. There is nothing left to cache once both stamps are
      hand-written, and a formatter that writes the same string for both shipped
      languages is a formatter with nothing to show.
- [x] 2.3 Leave *today* and *yesterday* as table strings, and test that they
      are still words rather than a formatted date.

      **Corrected twice while implementing.** This first asked the spelled-out
      date to follow the locale; then, after that was fixed to `YYYY/MM/DD`, it
      asked the *clock* to follow the locale. Both are now fixed and hand-written
      — see design.md Decision 2 — because the point of the format is that
      `2026/10/09` and `14:05` cannot be read as a different day or hour by
      someone raised on the other convention, and the American `MM/DD/YYYY` and
      `2:05 PM` can. `Intl` is out of `format.ts` entirely.

## 3. The shell's own text

- [x] 3.1 **RED.** The status line. `AccountDto::Failed` carries a code rather
      than `kind.reason()`, and `account-status.ts` renders it through `t()`.
      Test: a rejected password shows a phrase from the table, and a code the
      table does not know shows the code rather than nothing.
- [x] 3.2 Give the shell its words: the window pushes the phrases the tray,
      the menu and the notifications need, and Rust keeps them as state rather
      than as a dictionary (design.md Decision 1). Delete the French
      `ALERT_INCOMING` / `ALERT_MISSED` constants and
      `app/src/alert-strings.test.ts` — there is no second copy for them to
      guard once the shell is fed from the table.
- [x] 3.3 Update the tray tooltip, its menu and the notification titles on a
      language change, without a restart. The tray menu is built at setup, so
      this means updating its items rather than rebuilding them.
- [x] 3.4 Push the phrases as the window's first act, so the shell is never
      holding a language the user did not choose.

      **Corrected while implementing.** This task asked for Rust to fall back
      to the default locale until the push arrives, which means a French subset
      of the table compiled into the shell — and the `app-i18n` requirement
      forbids a second copy of the table, or a subset of it, for exactly this
      reason. So the fallback is the other way round: until the phrases arrive
      the shell says *nothing* rather than the wrong thing. The tray shows the
      app's name alone and an alert is not posted. The window is the only party
      that ever holds a language, which is what makes one table one copy. The
      gap is the time a webview takes to load, and an incoming call cannot
      arrive before the window is up anyway — the window is raised for it.

## 4. Every failure carries a code

- [x] 4.1 **RED.** `UiEvent::Notice` gains a code and an optional detail; a
      test that the shell's half is translatable and the engine's half is
      passed through unchanged.
- [x] 4.2 Move the shell's notice phrases into the table.
- [x] 4.3 **RED.** `UiError` replaces `String` on the command surface. Every
      command and every owner-thread method returns one; `From<String>` carries
      a core error straight out with no code, and the shell labels only the
      failures it can name. Test: the password rule and an unknown transport
      cross with a code and their detail, a dead owner thread crosses with a
      code and nothing to quote, and a passthrough carries no code at all.
- [x] 4.4 The window reads a rejected command as a code plus a detail
      (`errText`), and still renders a plain rejection — a string, an `Error` —
      rather than `[object Object]`.

      Scope, deliberately: only the failures the *shell* can name are coded.
      The password rule stays the core's and is not re-implemented here; the
      shell labels the step it was in when the rule refused. What is left in
      English is what belongs to baresip, the filesystem or SQLite, and it is
      quarantined in `detail` where the window appends it as it arrived.

## 5. Every label, checked

- [x] 5.1 Audit every user-visible string the window produces — markup text,
      attributes, and anything a DOM module assigns. One was wrong:
      `contacts.ts` built its delete confirmation as
      `` `${t("settings.delete")} ${c.name} ?` ``, which bakes French
      typography into the sentence and reads as "Delete René ?" in English. It
      is a table key with a placeholder now.
- [x] 5.2 **RED.** Guards, because an audit is a snapshot and this has to stay
      true: no literal text and no literal `title`/`aria-label`/`placeholder`/
      `alt` in `index.html`, and no DOM module assigning a literal to
      `textContent`, `placeholder` or an accessible name. Each guard was
      checked against a deliberate violation before being kept — the attribute
      one is the shape that shipped `aria-label="Fermer"`.

## 6. Look at it running

- [ ] 6.1 Switch to English and walk every section: no French left, no key
      shown, no empty string.
- [ ] 6.2 Restart in English and confirm the tray, the menu and a notification
      are English too.
- [ ] 6.3 Fail a registration in each language and read the status line, then
      leave the password blank on a fresh account and read the banner.
- [ ] 6.4 Change the language with the history on screen and confirm the
      visible dates and times are redrawn, not only the new ones.
