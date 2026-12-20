## Why

The Tauri shell is now the one app for every desktop platform. It still looks
like the app it replaced: a violet, phone-shaped, bottom-tabbed column built for
a 340×520 window. That shape was right while the GTK and SwiftUI shells were
being retired. It is wrong now, for two reasons.

**It does not match the product.** MaxiPBX is the PBX this app talks to, and
its own softphone and web console share one design language — a light blue-grey
page, white cards, a blue action colour, a green call button, a left sidebar.
Ours shares none of it. Screenshots of MaxiPBX were examined; a user who
has used the PBX console finds our app unfamiliar, and our app looks like a
different product from the one they administer.

**It does not fit a desktop window.** A bottom tab bar with four icon-and-label
items is a phone pattern. The MaxiPBX web console solves the same problem on a
desktop window with a left sidebar, and that is the pattern to copy.

The UI is also English while the product is French.

## What Changes

- **Left sidebar navigation replaces the bottom tab bar.** Sections grouped
  under *Téléphone*, *Historique*, *Annuaire*, with *Paramètres* pinned at the
  bottom, as in the MaxiPBX console. Keyboard shortcuts move from
  Ctrl/⌘+1–4 to the same, still bound to the sections that exist.
- **The MaxiPBX palette and component set.** Page `#E8EEF5`, white cards,
  `#2563EB` action blue, `#4CC776` call green, `#0F172A`/`#64748B` text,
  `#DDE6F0` borders. Replaces the violet palette.
- **A desktop-sized window.** 1180×760 by default, 960×620 minimum. The
  reference is a 1571×999 console; the app was a 340×520 phone.
- **French, through a string table.** Every user-visible string goes through
  `t()`, so a second language is a data change rather than a re-sweep of the
  DOM.
- **Call history gains what the core already knows.** Direction filters with
  live counts (*Tous / Manqués / Émis / Reçus*) and date grouping. Both come
  from fields the core already stores and already returns.
- **Contacts gain a favourites filter.** `ContactDto.favorite` exists and is
  already persisted; nothing reads it yet in a list.
- **`app/src` is split by section.** `main.ts` stops being a 638-line
  render-everything module and becomes boot plus event routing.

### Not in this change

The MaxiPBX softphone also shows a **Chat** tab, **presence** (*Disponible*,
status message, photo), **parking spots**, a **caller-ID** picker (*Appeler en
tant que*), **call statistics**, a **date-range** picker and **iPhone history
import**. None of these have a backend. They are recorded as follow-ups rather
than stubbed — a tab that renders sample data reads as a feature that works.

The contacts chips *Collègues* and *Entreprise* are likewise absent: the core
stores one boolean, not tags. Only *Tous* and *Favoris* ship.

`apple/` (SwiftUI), `crates/` and the FFI are untouched. The native macOS
shell has four changes in flight against it.

### Ordering

The `ui-shell` delta in this change is a `MODIFIED` of requirements that
`unified-shell` introduced but which are not yet in `openspec/specs/`. Archiving
this change before `unified-shell` will be refused; `unified-shell` archives
first. `openspec validate` reports this as an INFO, not an error.

## Impact

- `app/src/main.ts` — slimmed to boot, event routing and the render
  dispatcher; section rendering moves out.
- `app/src/` — new `i18n.ts`, `nav.ts`, `format.ts`, `history.ts`,
  `dialer.ts`, `settings.ts`; `recents.ts` and `tabs.ts` retired;
  `contacts.ts` extended.
- `app/src/styles.css` — rewritten against the new tokens.
- `app/src/tokens.css` — new; the palette lives here alone.
- `app/index.html` — sidebar and top bar replace the tab bar and header.
- `app/src-tauri/tauri.conf.json` — window size, title bar, colours.
- `app/src/types.ts` — `TabId` becomes `SectionId`.
- Tests: `npm test` grows from 35 cases; `npm run check:widths` is re-pointed
  at desktop widths.