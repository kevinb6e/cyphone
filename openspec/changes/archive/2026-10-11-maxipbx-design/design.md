# Design

## Where the colours come from

Three MaxiPBX screens were examined and they do not agree, so
this change had to pick rather than copy.

| Reference | Accent | Page | Notes |
|---|---|---|---|
| Softphone (iOS, `IMG_2965`–`2969`) | `#2563EB` | `#E8EEF5` | Blue on every action |
| Web console (`…00-46-26 MaxiPBX`) | `#0066FF` | `#F1F4F7` | Green `#4CC776`, navy sidebar `#1B2433` |
| Installer wizard (`…Installation du PBX`) | `#1657B8` | `#F1F4F9` | Heading `#294464` |

Values were sampled from the PNGs, not eyeballed. The softphone wins the accent
because it is the app being rebuilt and `#2563EB` is on every action there; the
console contributes the green, the card structure and the sidebar layout; the
installer contributes nothing but confirms the range.

The full light palette, all sampled:

```
--bg          #E8EEF5   page
--surface     #FFFFFF   cards, rows, sidebar items
--surface-2   #EEF4FC   sidebar, chips, selected rows
--border      #DDE6F0   dividers, card edges
--text        #0F172A   headings
--text-2      #475569   body
--text-3      #64748B   captions, placeholders
--accent      #2563EB   primary action, selected nav, links
--accent-ink  #1D4ED8   pressed
--call        #4CC776   Appeler / Raccrocher
--danger      #DC2626
```

## Dark theme

The reference has no dark theme. Rather than ship light-only, the dark values
are the console's navy `#1B2433` as the page and a lifted surface above it,
keeping the accent and the green — both already clear their contrast on a dark
page. Dark is secondary: every token has a light value that the reference
actually shows, and dark is a `prefers-color-scheme` override of the same
names.

## French, and why a string table now

MaxiPBX is French throughout, and so is the team that will use this. Retyping
French into the DOM would make the next language a re-sweep of every module,
which is the mistake that produced the two English/notice-string pairs already
in `main.ts`. So `t()` and a `fr` record, now, while the strings are being
typed anyway.

`{name}` interpolation is supported because several notices interpolate a
value (`"Appel entrant de {peer}"`); concatenating them in French would break
on an adjective agreeing with the value.

Locale is a constant, not a setting. The reference has a language picker, but
that picker is for the PBX console's tenants, not for a desktop app whose
audience is one team. Making it a setting means persisting a preference, and
the preference has exactly one value.

## Sidebar, not a tab bar

Chosen over keeping the bottom bar. A desktop window is wide; a bottom bar
wastes the horizontal axis that the console spends on a list and a detail pane
side by side. It is also the shell MaxiPBX already ships on desktop, so matching
it is the point of the exercise.

The section list is derived from what the core can do, not from the console's
list. The console shows *Messagerie*, *Réunions*, *Omni*, *Support*,
*Enregistrements*, *Composteur* and *Statistiques*. Those are server features;
we have none of them, so they are not shipped empty.

## Keeping the DOM out of decisions

`main.ts` is 638 lines because rendering decisions and boot live in one file.
The pattern this repo already uses — `peer.ts`, `tab-shortcut.ts`,
`account-status.ts`, `settings-form.ts` — is to put the decision in a pure
module and test it with `node --test`, no DOM, no new dependency.

So: `nav.ts` owns the section list and shortcut mapping, `format.ts` owns
initials/duration/date-group labels, `history-filter.ts` owns direction
filtering, counting and date grouping, `contacts-filter.ts` owns the favourites
filter, `i18n.ts` owns lookup and interpolation. Each is tested. The DOM
modules render what those decide.

## History filters and date grouping are not new features

`RecentCallDto` already carries `direction` and `startedAt`, and the core
already filters and groups server-side — `recent_calls` takes a limit,
`get_recents` takes a `limit` argument. The chips and the group headers just
expose what is already stored. The counts come from the same list the view
renders, so a chip can never disagree with the rows under it.

Grouping is done in the frontend rather than in SQL because the core has no
date-range query, and adding one for a label is more than the label is worth.
At the 200-row cap the list is short enough to group in memory.

## What is deliberately absent

No component library. The reference is a plain set of cards, chips and
rounded buttons — Tailwind colours and hand-built layout, not a design system
with a runtime. Adding one would be a dependency and a theming layer for a
palette that is nine tokens.

No icon package either. `index.html` already carries inline SVG paths for
every icon it needs and they render identically on all three platforms. A
package would replace six paths with a build step and a licence question.

Open Props is dropped from the import list. Its `--gray-*`/`--violet-*` scales
exist to give the palette a versioned source; this palette is sampled from the
reference, so the scales are no longer where the values come from, and keeping
29 kB of custom properties to express nine fixed colours is dead weight. The
`--sizes-*` scale is kept, because the spacing scale is still doing work.