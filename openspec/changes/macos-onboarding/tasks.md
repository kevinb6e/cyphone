# Tasks

## 1. Onboarding sheet

- [ ] 1.1 Add `@State private var showOnboarding = false` to `ContentView`;
      set `true` in `onAppear` when `model.listAccounts()` returns empty.
- [ ] 1.2 Implement `OnboardingSheet` view: app icon area, tagline, "Open
      Preferences" primary button (calls `openSettingsWindow()`, dismisses),
      "Skip for now" tertiary button (dismisses only).
- [ ] 1.3 Attach `.sheet(isPresented: $showOnboarding) { OnboardingSheet() }`
      to `ContentView`.
- [ ] 1.4 Auto-dismiss sheet when `model.snapshot?.account.kind` transitions
      to `.registered` (account added + registered while sheet open).

## 2. Import from Telephone.app (conditional)

- [ ] 2.1 Detect `~/Library/Preferences/com.tlphn.Telephone.plist` existence
      in `OnboardingSheet.onAppear`; surface "Import" button only when found.
- [ ] 2.2 Implement `TelephoneImporter`: parse plist with
      `PropertyListSerialization`, extract first account (SIPAddress, Username,
      Domain, FullName), build `StoredAccountForm`, call `model.saveAccountForm`.
- [ ] 2.3 On import success dismiss sheet; on failure show inline error + keep
      sheet open so user can fall back to "Open Preferences".

## 3. Empty-state keypad overlay

- [ ] 3.1 In `KeypadView`, wrap content in a `ZStack`; overlay
      `KeypadEmptyState` view (phone.slash icon + label + Preferences button)
      when `model.listAccounts()` is empty.
- [ ] 3.2 `KeypadEmptyState` reacts to `model.snapshot` changes — hides as
      soon as an account becomes available (no manual refresh needed).

## 4. Verification

- [ ] 4.1 `swift build` green; no new warnings.
- [ ] 4.2 Manual: delete config dir, launch — sheet appears, "Open Preferences"
      opens Settings and dismisses sheet.
- [ ] 4.3 Manual: Telephone.app not installed — "Import" button absent.
- [ ] 4.4 Manual: existing config — no sheet on launch, no empty-state overlay.
- [ ] 4.5 Manual: add account while sheet open — sheet auto-dismisses.
