## Context

The M3 redesign (proposal.md / design.md) delivered the Telephone.app shell: 4-screen state-based switching, Mac-native tokens, field-first dialing. This v2 evolves it into a full-featured softphone with tab navigation, call history, contacts, and a distinctive visual identity. The frontend remains plain TypeScript + CSS (no framework); the backend gains SQLite persistence for history and contacts.

Visual reference: `ux-draft.html` (committed, interactive mockup of all 6 screens).

## Goals / Non-Goals

- Goals: tab-based navigation with 6 screens, persistent call history, local contacts with caller-ID, Discord-inspired flat palette, modular frontend code.
- Non-Goals: macOS Contacts.app integration (future), call transfer/conference (controls shown dimmed), voicemail, multiple accounts, contact sync, call recording.

## Decisions

### Navigation: bottom tab bar

4 tabs: Keypad, Recents, Contacts, Settings. Tab bar uses SVG icons (24×22px) with 10px labels. Active tab highlighted with `--accent`. Tab bar hides completely during call states (incoming + active) — call screens are full-window. Keyboard: ⌘1–⌘4 switch tabs. Tab state persists in memory only (no localStorage — always opens on Keypad).

Implementation: new `src/tabs.ts` module. Exports `switchTab(id)`, `currentTab()`, `wireTabBar()`. Main's `render()` delegates to tab-specific renderers. The existing `currentScreen()` function gains a tab dimension: `currentScreen()` returns `'keypad' | 'recents' | 'contacts' | 'settings' | 'incoming' | 'call'`.

### Header bar: Skype-style identity strip

Replaces the chip + gear button. Sits below the drag-only titlebar. Solid accent background (`#5865f2` in both themes — flat, no gradients, no shadows, per ui-shell spec). Contains:
- Avatar circle (36px, initials from display name or username, white text on 20% white bg)
- Display name (15px/600 white)
- Status line (11.5px, dim white): green dot (7px, `--call`) + "Registered" / orange dot + "Registering…" / red dot + "Failed" / gray dot + "Offline"
- Optional right-side action buttons (e.g., add-contact button on Contacts tab)

The drag region (titlebar) is 28px, solid dark background, contains only traffic lights. No interactive elements in titlebar.

### Palette: Discord flat tokens

Light theme:
```
--bg: #f2f3f5          --bg-raise: #ffffff       --bg-secondary: #e3e5e8
--border: transparent   --text: #060607           --text-dim: #4e5058
--accent: #5865f2       --call: #23a55a           --danger: #da373c
--warn: #f0b232         --header-bg: #5865f2
--shadow: none          --tab-bg: #f2f3f5
```

Dark theme:
```
--bg: #313338           --bg-raise: #2b2d31       --bg-secondary: #1e1f22
--border: transparent   --text: #f2f3f5           --text-dim: #b5bac1
--accent: #5865f2       --call: #23a55a           --danger: #da373c
--header-bg: #5865f2    --tab-bg: #2b2d31
--shadow: none
```

Call screens (both themes): `--call-bg: #1e1f22` (light) / `#111214` (dark), white text, `rgba(255,255,255,0.1)` control circles.

### Call history (Recents)

**Data model** — new table in softphone-core SQLite:
```sql
CREATE TABLE call_history (
  id INTEGER PRIMARY KEY AUTOINCREMENT,
  peer TEXT NOT NULL,
  direction TEXT NOT NULL CHECK(direction IN ('outgoing','incoming','missed')),
  started_at TEXT NOT NULL,  -- ISO 8601
  duration_secs INTEGER,     -- NULL for missed
  contact_name TEXT           -- denormalized from contacts at log time
);
CREATE INDEX idx_history_started ON call_history(started_at DESC);
```

Capped at 100 rows: on insert, delete oldest beyond 100.

**Rust API** — `softphone-core/src/history.rs`:
- `CallHistory::new(db: &Connection)` — creates table if absent
- `log_call(peer, direction, started_at, duration_secs, contact_name)` — insert + prune
- `recent_calls(limit: usize) -> Vec<RecentCall>` — ordered by `started_at DESC`

**Tauri commands**: `get_recents` returns `Vec<RecentCallDto>`. Call logging triggered in `host.rs` when call ends (Ended event).

**Frontend** — `src/recents.ts`:
- Fetches on tab switch + on `call-logged` event
- Groups by date: "Today", "Yesterday", then `MMM D` format
- Each row: avatar (initials), name (red if missed), direction icon (colored arrow), time, duration
- Click row → fill dialer + switch to keypad tab

### Contacts

**Data model** — new table:
```sql
CREATE TABLE contacts (
  id INTEGER PRIMARY KEY AUTOINCREMENT,
  name TEXT NOT NULL,
  number TEXT NOT NULL,
  favorite INTEGER NOT NULL DEFAULT 0,
  created_at TEXT NOT NULL
);
CREATE INDEX idx_contacts_name ON contacts(name COLLATE NOCASE);
```

**Rust API** — `softphone-core/src/contacts.rs`:
- `Contacts::new(db: &Connection)` — creates table if absent
- `list() -> Vec<Contact>` — ordered by name
- `search(query: &str) -> Vec<Contact>` — LIKE on name and number
- `add(name, number, favorite) -> Contact`
- `update(id, name, number, favorite)`
- `delete(id)`
- `find_by_number(number: &str) -> Option<Contact>` — for caller-ID

**Tauri commands**: `get_contacts`, `search_contacts`, `add_contact`, `update_contact`, `delete_contact`.

**Frontend** — `src/contacts.ts`:
- Search bar (filters client-side for responsiveness, falls back to server for large lists)
- Alphabetical sections with letter headers in accent color
- Each row: avatar circle (initials, `--bg-secondary`), name, number
- Click row → fill dialer + switch to keypad tab
- Add button in header bar → inline form (sheet style)
- Caller-ID: `prettyPeer()` in main.ts checks contacts before stripping SIP URI

### Settings redesign

Profile card at top: avatar circle (52px, accent bg), display name (17px/600), detail line (username@server · status).

Grouped rows (iOS style):
- **Account**: SIP Server (blue icon), Transport (indigo icon), STUN Server (yellow icon) — each with chevron, tap opens edit
- **Sound**: Input device (red icon), Output device (green icon) — each with chevron, tap opens picker
- **Preferences**: Start at login (toggle), Notifications (toggle)
- **Danger zone**: Delete Account (centered red text)
- Footer: "Password stored in your OS keychain."

### Active call: circular control grid

3×2 grid of 56px circles on dark bg (`rgba(255,255,255,0.1)` fill, white icons). Active state: white fill, dark icon. Layout:

| Mute | Hold | Keypad |
|------|------|--------|
| Transfer | Audio | Add Call |

Transfer and Add Call: `opacity: 0.3; pointer-events: none` (M4 placeholder).

Below grid: 64px red hangup circle.

No inline audio device picker. Audio device managed in Settings only.

### Incoming call

Dark bg, centered:
- "Incoming Call" label (14px, dim white)
- Caller name (28px, weight 300, white)
- Caller number (15px, dim white)
- Two circular buttons with labels below:
  - Decline: 64px red circle, rotated phone icon
  - Answer: 64px green circle, phone icon

### Code architecture

**File split** (frontend `src/`):

| File | Responsibility | Lines (est.) |
|------|---------------|-------------|
| `main.ts` | Boot, event routing, screen switching | ~120 |
| `tabs.ts` | Tab bar state, ⌘1-4 shortcuts, tab rendering | ~60 |
| `recents.ts` | Recents list rendering, date grouping, fetch | ~100 |
| `contacts.ts` | Contact list, search, CRUD forms, caller-ID | ~150 |
| `call-ui.ts` | Incoming + active call screens, controls, timer | ~130 |
| `api.ts` | Tauri invoke wrappers (extended) | ~40 |
| `types.ts` | DTO types (extended) | ~30 |
| `styles.css` | All styles (extended) | ~600 |

**Backend additions**:

| File | Responsibility |
|------|---------------|
| `softphone-core/src/history.rs` | Call history SQLite CRUD |
| `softphone-core/src/contacts.rs` | Contacts SQLite CRUD |
| `softphone-core/src/db.rs` | Shared SQLite connection setup (if not existing) |
| `app/src-tauri/src/commands.rs` | New Tauri commands (extended) |
| `app/src-tauri/src/model.rs` | New DTOs (extended) |

## Risks / Trade-offs

- SQLite adds a runtime dependency to softphone-core → use `rusqlite` with bundled SQLite (already common in Tauri apps); no external dependency.
- Contacts search with LIKE on small datasets (<1000) is fine; no full-text index needed.
- Transfer/Add Call controls shown dimmed → users may expect them to work. Tooltip "Coming in a future release" mitigates.
- Removing in-call audio picker → if user plugs in headset during call, they must open Settings tab (but can't during call). Mitigated: device-unplug fallback already shows banner and switches to OS default. Consider adding audio device access to the "Audio" control button in a future iteration.
- 550-line main.ts split → mechanical refactor, no logic changes. Risk of import cycle mitigated by one-way dependency: modules depend on api.ts and types.ts, main.ts depends on modules.
