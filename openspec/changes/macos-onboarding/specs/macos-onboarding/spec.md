# Capability: macos-onboarding

First-launch experience for the macOS app when no SIP account is configured.

## Trigger

Sheet is shown when `listAccounts()` returns an empty list on the first
`ContentView.onAppear` of a session. Condition re-evaluated each launch; the
account list itself is the guard (no `UserDefaults` flag).

## Sheet behaviour

- Presented modally over `ContentView` as a SwiftUI `.sheet`.
- "Open Preferences" → `openSettingsWindow()` + dismiss sheet.
- "Import from Telephone.app" → visible only when
  `~/Library/Preferences/com.tlphn.Telephone.plist` exists; imports first
  account (no password) + dismiss sheet.
- "Skip for now" → dismiss sheet only; keypad empty-state remains.
- Sheet auto-dismisses when account registration succeeds while sheet is open.

## Empty-state overlay

- Shown inside `KeypadView` whenever `listAccounts()` is empty.
- Displays `phone.slash` symbol, short label, "Open Preferences" button.
- Removed immediately when an account exists (reactive to model changes).

## Import contract

- Source: `~/Library/Preferences/com.tlphn.Telephone.plist`, key `Accounts[0]`.
- Fields mapped: `SIPAddress→sipAddress`, `Username→username`,
  `Domain→server`, `FullName→displayName`.
- Password: NOT imported (not in plist); account saved with `password: nil`,
  user must set it in Preferences.
- On parse failure: inline error in sheet, sheet stays open.

## Out of scope

- iOS onboarding (separate platform, different UX conventions).
- Multiple-account import.
- iCloud/MDM provisioning.
