# Proposal

## Why

The desktop shell spends its window on chrome meant for a wide console: a
240 px sidebar, a separate top bar, and a 1180×760 default window. A softphone
is used beside other windows and in the corner of the screen, and its everyday
actions are five destinations with one list each. The sidebar costs width on
every screen and buys nothing that a bottom tab bar does not, since there is no
second level of navigation to show.

## What Changes

- Replace the sidebar with a bottom tab bar carrying all five sections
  (Téléphone, Historique, Annuaire, Journal, Paramètres), each with its icon
  and visible label.
- Drop the collapse control and the three-state collapse memory with it. One
  layout serves every width, so there is nothing to collapse.
- Default window becomes 400×760, minimum 360×620 (was 1180×760, minimum
  960×620).
- Content sits in one 520 px column, centred when the window is wider.
- Keep the header for app mark, registration state, and avatar, at 48 px.
- Header and tab bar hide during call states, as before.
- Shortcuts extend to ⌘1–⌘5 / Ctrl+1–Ctrl+5 and now match the tab order.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `ui-shell`: the sidebar navigation requirement is replaced by a phone-shaped
  tab bar requirement, and the layout ranges requirement moves from the
  960–1920 px sidebar range to a 360–1920 px single-column range.

## Impact

- Frontend only: `app/index.html`, `app/src/styles.css`, `app/src/nav.ts`,
  `app/src/main.ts`, `app/src/tokens.css`, `app/src/i18n.ts`.
- Deletes `app/src/sidebar.ts` and `app/src/sidebar.test.ts`: the collapse
  state machine has no caller once the sidebar is gone.
- `app/src-tauri/tauri.conf.json`: window geometry.
- No core, FFI, or Swift changes.
