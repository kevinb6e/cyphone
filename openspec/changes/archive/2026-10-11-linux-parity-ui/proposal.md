# Linux parity UI

## Why

The native Linux shell (`linux-native-development`) shipped as one compact
window: dial field, recents list, a call controller, and Preferences. That
covers placing a call, but not what Telephone, Bria or Zoiper users expect
from a softphone: a contact book with caller-ID and search, and navigation
between a keypad, the call log and that address book.

The Tauri shell already carries this UX (`telephone-ui-redesign`: tabs for
Keypad / Recents / Contacts / Settings, avatars, contact names resolved for
caller-ID). The GTK shell is the odd one out, so the two Linux front-ends do
not feel like the same product.

Everything needed already exists below the UI: `softphone-core` has the
contacts table and `find_by_number()`, and `softphone-ffi` exposes
`list_contacts()`, `search_contacts()`, `add_contact()`, `update_contact()`,
`delete_contact()` and `contact_name()`. This change is therefore UI work
over the existing boundary — no new core surface.

## What Changes

- Main window becomes tabbed, using libadwaita's `AdwViewStack` +
  `AdwViewSwitcher` (the native idiom — no hand-rolled tab bar): **Keypad**,
  **Recents**, **Contacts**.
- **Contacts page**: search field, alphabetical sections with letter headers,
  avatar initials, add and delete, click a row to pre-fill the dial field.
- **Caller-ID**: recents rows and the call controller show the contact's name
  for a known number. Resolution happens locally against a single
  `list_contacts()` fetch per refresh, not one FFI round-trip per row.
- Preferences keeps its own window (simplest thing that works here); it does
  not become a fourth tab yet.

## Non-goals

- Multiple simultaneous calls, call waiting, transfer, conference — a
  separate change with its own core work.
- Contact editing beyond add/delete, and importing external address books.
- Video, chat, voicemail.

## Capabilities

### Modified Capabilities

- `native-linux-ui`: the compact main window gains tab navigation and a
  contacts surface, and recents/call-controller rows resolve caller-ID
  against the local contact book.
