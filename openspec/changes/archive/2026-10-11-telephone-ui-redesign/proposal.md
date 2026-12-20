## Why

The M3 redesign delivered a clean Telephone.app-inspired shell, but modern softphones (Bria, Zoiper, 3CX, iPhone Phone app) offer substantially more surface area: call history, contacts, and tabbed navigation. Users expect to redial recent calls and manage contacts without leaving the app. The current 4-screen, state-switched architecture cannot accommodate these features without a structural change.

## What Changes

- **Navigation**: bottom tab bar (Keypad / Recents / Contacts / Settings) replaces state-based screen switching for idle screens. Tab bar hides during call states (incoming + active). Keyboard shortcuts ⌘1–⌘4 switch tabs.
- **Header bar**: Skype-style colored bar below the drag region with user avatar (initials), display name, and registration status dot. Replaces the in-header chip + gear button. Titlebar becomes drag-only (traffic lights, no interactive elements).
- **Palette**: Discord-inspired flat tokens — Blurple `#5865f2` accent/header, green `#23a55a` call, red `#da373c` danger. Light `#f2f3f5` / dark `#313338` backgrounds. Replaces Mac-native system blue tokens.
- **Recents screen** (new): date-grouped call history list (Today / Yesterday / date). Shows direction (outgoing/incoming/missed), duration, timestamp. Tap to redial. Backed by SQLite in softphone-core (last 100 calls).
- **Contacts screen** (new): search bar, alphabetical sections with letter headers, add button. Local SQLite contacts with name, number, favorite flag. Contact names resolve for caller-ID in recents and incoming call screens.
- **Settings redesign**: profile card at top (avatar + name + status), iOS-style grouped rows with colored icons and chevrons, toggle switches for preferences. Replaces the sheet-card layout.
- **Call screens**: dark background (`#1e1f22`), no tab bar, 3×2 circular control grid (Mute / Hold / Keypad / Transfer / Audio / Add Call), large circular hangup button. Transfer + Add Call dimmed for M4. No inline audio picker (managed in Settings).
- **Incoming call**: dark background, caller name large (28px light weight), Decline (red circle) and Answer (green circle) with labels below. No ring animation.
- **Code split**: `main.ts` (550 lines) splits into `tabs.ts`, `recents.ts`, `contacts.ts`, `call-ui.ts`. Main becomes boot + event routing only.

## Capabilities

### Modified Capabilities

- `ui-shell`: screen structure changes from 4 state-switched screens to 6 screens with tab navigation. Header redesigned. Theme tokens replaced.
- `call-control`: active call controls change from row of pill buttons to 3×2 circular grid. In-call audio picker removed. Incoming call gains dark-screen layout with circular answer/decline buttons.
- `desktop-integration`: audio device selection moves from in-call picker + settings to settings-only. Contact names used for caller-ID resolution.

### New Capabilities

- `call-history`: persistent call log (SQLite, 100 rows), date-grouped recents list, tap-to-redial.
- `contacts`: local contact book (SQLite), search, alphabetical list, add/edit/delete, caller-ID resolution.
