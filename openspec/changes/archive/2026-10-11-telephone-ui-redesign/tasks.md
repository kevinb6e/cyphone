# Tasks — v2 Full-Featured UI

## 1. Backend: persistence layer

- [x] 1.1 Add `rusqlite` (bundled) dependency to `softphone-core/Cargo.toml`; create `src/db.rs` with shared connection setup (app data dir, WAL mode, foreign keys on)
- [x] 1.2 `src/history.rs`: `CallHistory` struct — `new()` creates table, `log_call()` inserts + prunes to 100 rows, `recent_calls(limit)` returns `Vec<RecentCall>` ordered by `started_at DESC`
- [x] 1.3 `src/contacts.rs`: `Contacts` struct — `new()` creates table, `list()`, `search(query)`, `add()`, `update()`, `delete()`, `find_by_number()` for caller-ID
- [x] 1.4 Wire into `Phone`: `Phone` holds `CallHistory` + `Contacts`; on call end → `log_call()` with contact name resolution; expose `contacts()` and `history()` accessors
- [x] 1.5 Unit tests for history (insert, prune at 100, ordering) and contacts (CRUD, search, find_by_number)

## 2. Backend: Tauri commands

- [x] 2.1 New commands in `commands.rs`: `get_recents`, `get_contacts`, `search_contacts`, `add_contact`, `update_contact`, `delete_contact`
- [x] 2.2 New DTOs in `model.rs`: `RecentCallDto { peer, direction, started_at, duration_secs, contact_name }`, `ContactDto { id, name, number, favorite }`
- [x] 2.3 New event: `call-logged` emitted from `host.rs` when a call is logged (triggers recents refresh in frontend)

## 3. Frontend: code split

- [x] 3.1 Extract `src/call-ui.ts` from `main.ts`: incoming screen render, active call screen render, call controls, timer, DTMF keypad toggle
- [x] 3.2 Create `src/tabs.ts`: tab bar rendering, `switchTab()`, `currentTab()`, ⌘1-4 keyboard shortcuts, tab state
- [x] 3.3 Slim `main.ts` to boot + event routing + `render()` dispatcher that delegates to tab/call modules
- [x] 3.4 Extend `api.ts` with new commands: `getRecents()`, `getContacts()`, `searchContacts()`, `addContact()`, `updateContact()`, `deleteContact()`
- [x] 3.5 Extend `types.ts` with `RecentCallDto`, `ContactDto`

## 4. Frontend: navigation + header

- [x] 4.1 HTML: add `<nav>` tab bar with 4 tabs (Keypad/Recents/Contacts/Settings), add `<div class="header-bar">` with avatar + name + status
- [x] 4.2 CSS: tab bar styles (grid, icons, active state), header bar styles (solid `#5865f2` bg, avatar, name, status dot)
- [x] 4.3 Wire tab switching in `tabs.ts`; hide tab bar during call states in `render()`
- [x] 4.4 Remove old header chip + gear button; settings now accessed via Settings tab

## 5. Frontend: new screens

- [x] 5.1 `src/recents.ts`: fetch `getRecents()` on tab switch + on `call-logged` event; render date-grouped list; click row → fill dialer + switch tab
- [x] 5.2 `src/contacts.ts`: fetch `getContacts()` on tab switch; render search bar + alphabetical sections; click row → fill dialer; add button opens inline form; wire CRUD
- [x] 5.3 Caller-ID: update `prettyPeer()` in main.ts to check contacts DB (cache contact list, refresh on add/update/delete)

## 6. Frontend: palette + theme

- [x] 6.1 Rewrite CSS tokens per design.md: Discord flat palette (Blurple accent, transparent borders, no shadows)
- [x] 6.2 Header bar: solid `#5865f2` background (both themes), white text/icons
- [x] 6.3 Call screens: dark bg tokens (`--call-bg`, `--call-text`, `--call-dim`, `--call-ctrl`)
- [x] 6.4 Settings: profile card + grouped rows with colored icons, toggles, chevrons

## 7. Frontend: call screens

- [x] 7.1 Active call: 3×2 circular control grid (56px circles), large 64px hangup circle; Transfer + Add Call dimmed
- [x] 7.2 Incoming call: dark bg, caller name 28px/300, two circular answer/decline buttons with labels
- [x] 7.3 Remove in-call audio picker (mic/speaker selects in call view)

## 8. Verification

- [x] 8.1 `npm run build` clean (tsc + vite)
- [x] 8.2 `cargo clippy --workspace --all-targets -- -D warnings` clean
- [x] 8.3 `cargo test --workspace` — history + contacts unit tests pass
- [x] 8.4 Visual verification: all 6 screens render correctly at 340×520 in both light and dark
- [ ] 8.5 Full manual pass against real SIP server: place call, receive call, check recents populated, add contact, verify caller-ID, device switching in settings
