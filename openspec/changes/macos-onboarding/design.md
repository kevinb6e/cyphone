# Design

## Onboarding sheet

Presented as `.sheet(isPresented:)` on `ContentView`. One-shot per session
(dismissed by user action or by account becoming available). Not a wizard —
one screen, two buttons, done.

```
┌──────────────────────────────────────┐
│                                      │
│           📞  Softphone              │
│                                      │
│   Configure a SIP account to start   │
│   making and receiving calls.        │
│                                      │
│  ┌──────────────────────────────┐    │
│  │      Open Preferences        │    │  ← primary (blue)
│  └──────────────────────────────┘    │
│                                      │
│  ┌──────────────────────────────┐    │
│  │  Import from Telephone.app   │    │  ← shown only when plist found
│  └──────────────────────────────┘    │
│                                      │
│          [ Skip for now ]            │  ← tertiary link
│                                      │
└──────────────────────────────────────┘
```

Sheet width: 340 pt. No window chrome modifications.

## Empty-state keypad overlay

Replaces the keypad content (not the tab bar) when `accounts.isEmpty`.
Centered VStack: system symbol `phone.slash`, one-line explanation, "Open
Preferences" button. Disappears immediately when an account is added.

## Import from Telephone.app (optional fast path)

Read `~/Library/Preferences/com.tlphn.Telephone.plist` with `PropertyListSerialization`.
Keys of interest: `Accounts` array → first entry with `SIPAddress`, `Username`,
`Domain`, `FullName`. Map to `StoredAccountForm`; password is NOT in the plist
(Keychain only) — import creates account with empty password, user fills it in
Preferences. Show result in a brief confirmation or redirect to Preferences if
import fails.

## No-op path (existing config)

`listAccounts()` returns non-empty on first `onAppear` → sheet binding stays
false → no sheet, no overlay. Zero overhead for existing users.
