## Why

A clean install of the macOS app presents the full dialing UI immediately, but
the call button is always disabled and the only hint is a status bar caption
("No account — open Preferences (⌘,)"). Users have no guidance to add an
account, no explanation of why the keypad is inert, and no nudge toward the
settings that must be filled in before the app is useful. First-run experience
is friction-free for existing users (config dir already populated) and opaque
for everyone else.

## What Changes

- **Zero-account detection at launch**: `ContentView` checks `listAccounts()`
  on first appear. If empty, it presents a modal sheet before the user can
  interact with the keypad.
- **Onboarding sheet** (macOS-native, not a wizard): a single sheet with the
  app icon, a one-line tagline, and two primary actions:
  - "Open Preferences" — calls `openSettingsWindow()`, dismisses sheet.
  - "Import from Telephone.app" (conditional) — shown only when
    `~/Library/Preferences/com.tlphn.Telephone.plist` exists; copies the
    first account found into the softphone config.
- **Empty-state keypad overlay**: even after the onboarding sheet is dismissed
  (user may close it without acting), the keypad tab shows an inert empty-state
  placeholder instead of a disabled keypad when no account is configured. The
  placeholder repeats "Add an account in Preferences (⌘,)" with a button.
- **No repeated nag**: once an account exists the sheet never shows again.
  `UserDefaults` is NOT used for the guard — the account list itself is the
  source of truth. If the user deletes all accounts the sheet reappears on
  next launch.

## Capabilities

### New Capabilities

- `macos-onboarding`: first-launch sheet and keypad empty-state for the macOS
  app when no account is configured.

### Modified Capabilities

- `macos-preferences`: no structural change; `openSettingsWindow()` already
  works (fixed in feat/professional-ui-refactor); onboarding sheet calls it.
