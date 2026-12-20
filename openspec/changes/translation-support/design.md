# Design

## Decision 1 — The window owns the language; the shell borrows its words

The string tables live in the webview, so the choice of language lives there
too: `localStorage`, next to `softphone.sidebar` and the two audio-device keys.
The alternative — a `ui.json` in the config dir, read by Rust — would put the
same fact in a second place, and the tray would still be built before the
window exists.

That leaves the shell's own text. The tray tooltip and menu, the notification
titles and bodies, and the status phrase behind a failed registration are
produced in Rust, which has no table. Two ways to give it one:

- a dictionary compiled into the shell, keyed by locale — six or so phrases in
  two languages, plus a drift test to keep them equal to the window's;
- the window pushes the phrases it has, and the shell formats them.

The second, because the app's own spec already forbids the first: *no module
SHALL carry its own local dictionary*. A Rust dictionary is a second copy of
the table, and a subset of a table is exactly what that requirement was written
to prevent. It also deletes work: the two French notification titles and the
`alert-strings.test.ts` drift guard this branch just added go away, because
there is no longer a second copy to drift.

The cost is a window at startup where the shell has no phrases yet — between
the process starting and the webview calling. The default locale's words are
the fallback, which is what a user who has not chosen gets anyway, and the gap
is shorter than the time it takes a webview to load. Nothing is shown in the
wrong language that would not have been shown in that language regardless.

## Decision 2 — Both stamps are fixed, and `Intl` is gone

The date is `YYYY/MM/DD` and the clock is `HH:MM` on a 24-hour clock, in both
languages. Neither goes through `Intl` any more, and `i18n.ts` no longer has a
locale tag for it to use.

The reason is the same for both: the one property a two-language app needs from
a stamp is that it cannot be read as a different day or a different hour by
someone raised on the other convention. That is what `2026/10/09` and `14:05`
give, and what the American `MM/DD/YYYY` and `2:05 PM` do not.

It also costs nothing today: `fr-FR` and `en-GB` both read a 24-hour clock, so
the per-locale formatter was writing the same string twice and caching it. The
formatter, the tag and the cache are gone rather than kept for a locale nobody
ships. Should one that reads `2:05 PM` ever arrive, `format.ts` is one function
deep and the spec names the behaviour to restore.

The day words are still the exception, and still in the table. *Aujourd'hui* is
not arithmetic: it is a word, and it is the only part of a heading that differs
between the two languages.

## Decision 3 — A failure crosses as a code, not as a sentence

`AccountState::Failed(kind)` becomes `AccountDto::Failed { code }` — a stable
identifier the window turns into a key — instead of `kind.reason()`, which is
the core's English sentence `"authentication failed"`. The top bar renders the
code through `t()`, and `t()`'s existing rule that an unknown key renders as
the key is the fallback: a code the table does not know is visible on screen,
which is how it gets noticed.

The core keeps `RegFailure::reason()`, and the FFI and the Apple shells keep
using it — this is a change to what the *Tauri shell* puts on screen, not to
what the core says. Nothing below `app/` moves.

## Decision 4 — Every failure carries a code and the engine's detail

Two things fail in the shell and reach the window: the transient notices
(`UiEvent::Notice`) and the errors a command rejects with. Both used to carry
finished English prose composed in Rust —
`format!("cannot start registration: {e}")`, `"unknown transport …"`, the
core's `"a password is required …"` — and a French window showed it verbatim.

Both are now the same shape: a `code` the window turns into a phrase from its
table, and an optional `detail` shown as it arrived. A failure that belongs
entirely to a layer below — baresip, the filesystem, SQLite — has `code: None`
and is shown as it came. `UiError::from` makes `?` carry such an error out of
the core unchanged, which is why the shell never has to invent a phrase for
something it does not understand.

Where the shell cannot tell *why* something failed, it does not guess: the
password rule is the core's and stays there, and the shell only labels the step
it was in when the rule refused. What stays in English is what belongs to
somebody else, and `detail` is where it is quarantined.

## Decision 5 — English is British

The codebase writes *colour*, *behaviour* and *initialise*. A second locale that
disagrees with the prose around it would be odd, and the English table is a
translation someone has to read. Nothing in the code depends on the tag any
more — the stamps are fixed — so this is now only about the words.

## Decision 6 — The picker sits in the same card as everything else

The *Langue* card follows the settings card pattern, with a `<select>` holding
an option per shipped language. Two constraints on it, both already leaning on
tests that exist:

- the entries are written in their own language, not translated, because a
  picker you cannot read in the language you are stuck in is not a way out;
- the card's label cannot be a `data-i18n` element *wrapping* the select —
  `applyI18n` sets `textContent`, which deletes children, and
  `no-interpolation.test.ts` guards exactly that. The label is a sibling.
