# Design

## Decision 1 — The journal records what the user was shown, and nothing else

The obvious thing to log is everything the engine says. That is what
`LOG_LEVEL=debug` is for, it needs a log callback plumbed through the engine
seam, and it produces a file nobody who is not a developer can read.

So the rule is narrower and sharper: if the shell put a failure in front of the
user, it is in the journal; if it did not, it is not. That is exactly the set of
things a user can report and a maintainer wants to see — the rejected command,
the notice from the engine, the refused registration — and it is a list short
enough to read.

The consequence is that the journal is not a diagnostic tool for the parts of
the app that fail *silently*. There are none deliberately, and if one appears
the answer is to stop failing silently rather than to log harder.

## Decision 2 — An entry stores a code, not a sentence

An entry is `{ at, code, detail }`. `code` is the table key the shell named the
failure with — `error.password`, `error.accountRefused` — and `detail` is what
the layer below said.

Storing the code rather than the rendered phrase is what lets an entry recorded
in French read in English after the user changes language, which is the whole
reason the app has a string table. It also means the file holds no translations
to keep in step with the tables.

An entry with no code is a failure that belongs entirely to a layer below:
baresip, the filesystem, SQLite. Those are shown as they arrived, in the
journal exactly as in the banner.

## Decision 3 — A file beside the account, bounded, rewritten whole

`journal.json` in the config directory, next to `account.json`. The filename
says json and the shape is the array the section renders, one entry each,
`at` first.

Rewritten whole on every append rather than appended to line by line. The list
is capped at 200 entries — roughly the last few days of a phone that is
misbehaving — so the file is tens of kilobytes and a rewrite is a few
milliseconds on the owner thread, next to account writes that already do more.
Appending would need its own reader, its own truncation and its own idea of what
a partial line means; a whole-file write is one function.

A journal that cannot be read or written is never fatal. The section shows what
it has, the app calls, and the reason is on stderr — which is the same rule the
database already follows, and for the same reason: a phone that refuses to make
calls because its log is broken is worse than one with no log.

## Decision 4 — The section is a fifth entry, with the fifth shortcut

Journal sits under its own *Diagnostic* group rather than in the phone's, because
it is not a way to use the phone — it is where you go when the phone did not
work. Giving it a group of its own keeps that visible without hiding it.

It takes ⌘5/Ctrl+5 like every other entry takes its number, which means the
`ui-shell` requirement that names the range has to say five. The alternative —
a sidebar entry with no shortcut — makes "⌘1–⌘4 switch between the sections"
quietly false the moment there are five sections, which is worse than a spec
line to change.

## Decision 5 — A call is recorded from a measurement made while it was up

baresip's quality counters belong to the media stream, and the stream goes when
the call does. So a call's entry is written from the *last reading taken while
it was still up*: the shell samples the engine about once a second for as long
as a call is in `active` or `held`, keeps the latest, and writes the entry when
the call ends.

The sample is pushed to the window as an event rather than folded into the
snapshot, and that is not an implementation detail: snapshots are emitted only
when state *changes*, and a call that is simply working does not change. A panel
reading a snapshot would show the first second of the call forever. It is also
every declaration of a field the shell can read out of baresip without guessing
— which is why the same event is what the live panel draws.

Only calls that connected get an entry. A call that rang out negotiated nothing
and produced no counters; the history lists it, and a journal line saying
"nothing was measured" is noise.

## Decision 6 — Recording happens where the failure is raised

A command's error is recorded in `commands.rs`, on the way out, with a one-line
helper around the `map_err`. A notice is recorded in the owner loop where it is
emitted. A refused registration is recorded on the transition into `Failed`,
because a failed snapshot repeats on every poll tick and a journal that grows
while the user stares at a broken top bar is not a journal.

Every one of those places already has the failure in `{code, detail}` form —
the same shape the window is shown — so recording is a side effect of telling
the user, not a second path that could disagree with it.
