# Proposal

## Why

The app is French by construction, and it is not, quite. `fr` is a module
constant, `t()` reads it, and `format.ts` pins `fr-FR` in constants built at
import — so the table is a table of one language and nothing can change it at
runtime. Every other user of the app reads English.

Worse, a handful of strings never reach the table at all:

- the tray tooltip and its menu are English prose written in Rust;
- the notification titles were English until this branch;
- the status the top bar shows when registration fails is
  `RegFailure::reason()` — the literal strings `"authentication failed"` and
  `"server unreachable"`, produced by the core and rendered verbatim. A French
  user with a wrong password reads *authentication failed — nouvelle
  retry (5s)*.

So "full translation support" is two jobs, not one: make the locale a thing
the user chooses, and make everything the app says go through the table that
already exists. The second job is the one that is currently failing.

## What Changes

- **A *Langue* setting.** Paramètres gains a control offering the shipped
  languages, each named in its own language — *Français*, *English* — because a
  language picker whose entries are translated is a picker you cannot read when
  you are in the wrong one. Choosing one applies to the running window at once,
  with no restart, and is remembered.
- **A second table, same shape.** `t()` resolves from the active locale's
  table; the existing French table is joined by an English one with exactly the
  same keys. A missing key still renders as the key itself, and a locale that
  is missing a key is a bug caught by a test rather than a silent fallback to
  French.
- **The date and the clock are fixed; the words are not.** Both stamps are
  `YYYY/MM/DD` and `HH:MM` on a 24-hour clock, in every language: an ordered
  date and a 24-hour clock cannot be read as a different day or hour by someone
  raised on the other convention, which the American `MM/DD/YYYY` and `2:05 PM`
  can. `Intl` and the locale tag it needed are gone. *Today* and *Yesterday*
  stay table strings — they are words, not arithmetic.
- **A failure is named by the shell and quoted by whoever caused it.** The
  notices and the errors a command rejects with carry a code the window
  translates plus the text from the layer below — the engine's, the
  filesystem's, SQLite's — shown as it arrived.
- **The shell says what the window says.** The tray tooltip, its menu, the OS
  notification titles and bodies, and the phrases behind a registration failure
  come from the same table, in the active locale. The shell does not get a
  second dictionary to drift.
- **Engine text passes through.** What baresip or the SIP response produces is
  shown as it arrives, appended to a shell phrase. Translating it is not
  possible and inventing a replacement would be worse.

### Not in this change

No third language. The mechanism makes one a data file — a test proves that —
but writing one is a translation job, not an engineering one.

No translation of what the engine says. No translation of the app's own name or
of the bundle metadata the OS shows. No right-to-left support.

No change to the SIP engine, the FFI, or the Apple shells. The core keeps
producing its status *codes*; only the Tauri shell's presentation of them
changes, and it does so in the shell's own files.

## Impact

- `app/src/i18n.ts` — the locale registry, the second table, `t()` and
  `applyI18n()` off the active locale.
- `app/src/format.ts` — both stamps fixed and hand-written; `Intl` gone.
- `app/src/account-status.ts`, `app/src/notice.ts` — the status line and the
  error path stop rendering engine prose.
- `app/src/main.ts`, `app/index.html`, `app/src/styles.css` — the *Langue* card
  and the re-render on change.
- `app/src-tauri/src/lib.rs`, `host.rs`, `model.rs` — the tray, the
  notifications, the status phrase and every command error come from strings the
  window supplies or codes it translates; `UiError` replaces `String` on the
  command surface.
- `app/src/types.ts`, `app/src/api.ts` — the DTO changes.
- `openspec/specs/app-i18n` — the deltas below.
