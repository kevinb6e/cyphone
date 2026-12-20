# Proposal

## Why

A softphone fails in ways the user cannot see, and then forgets them.

The top bar shows the *current* registration state, so a failure that has since
been retried away is gone. A banner lasts twenty seconds and then takes the
reason with it. The engine reports its own problems — an audio device that
disappeared, a transport that refused — and each of those is a line on screen
for as long as it takes to read and then nothing. `LOG_LEVEL=debug` is not part
of the desktop shell's vocabulary, and the process's stderr is not somewhere a
user can look.

The result is that "it doesn't work" has nothing behind it. The evidence has
already scrolled past, and the one moment the user could have captured it is
the moment they were least able to.

## What Changes

- **A *Journal* section in the sidebar**, holding what went wrong, newest
  first: the time, the phrase the app named it with, and the text whatever
  failed actually said.
- **Every failure the app shows is recorded as it is shown** — a command that
  rejected, a notice from the engine, a registration that was refused. Nothing
  is recorded that the user was not shown, so the journal is a short list of
  real events rather than a debug trace.
- **Every call that connected is recorded when it ends**, with what it was and
  how it went: the direction, how long the media was up, the codec that was
  negotiated and whether it was encrypted. That is the answer to "was it bad
  because it fell back to G.711 over a lossy link?", and it is what the history
  — which lists that a call happened — cannot say.
- **The last entries survive a restart**, because the failure worth reading is
  usually the one that came before the app was restarted.
- **The user can clear it**, and copy an entry out, because the point is to be
  able to hand it to someone.

### Not in this change

No engine log. baresip's own verbose output is a separate, much larger piece of
work — it needs a log callback plumbed through the engine seam — and it is a
developer tool rather than something a user reads.

No levels, no filtering, no search. The list is bounded and short enough to
read; a filter is a feature for a list that is neither.

No crash reports, no telemetry, nothing leaves the machine. The journal is a
file in the app's own config directory and the section that renders it.

## Impact

- `app/src-tauri/src/journal.rs` — new: the entries, the bounded file, the two
  commands.
- `app/src-tauri/src/lib.rs`, `host.rs`, `commands.rs` — record a failure where
  it is produced, and where the window is told about it.
- `app/src/journal.ts` — new: the section.
- `app/src/main.ts`, `nav.ts`, `index.html`, `i18n.ts` — the fifth section, its
  shortcut and its strings.
- `openspec/specs/error-log` — new capability; `openspec/specs/ui-shell` — the
  sidebar now carries a fifth section, so its navigation requirement changes.
