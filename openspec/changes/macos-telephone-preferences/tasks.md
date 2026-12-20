# Tasks

## 1. Core: multi-account persistence

- [x] 1.1 Extend `StoredAccount` with optional fields: `description`,
      `sip_address`, `registrar`, `reregistration_time`,
      `plus_substitution` (bool + string), `proxy` (host/port),
      `ip_version`, `update_ip`, `position` — all `serde(default)`.
- [x] 1.2 Add `accounts/<uuid>.json` storage: `list_accounts`,
      `save_account_at(id)`, `delete_account_at(id)`, `get_account(id)`
      in `persistence.rs`, keeping the password in `FilePasswordStore`
      keyed by username.
- [x] 1.3 Add `settings.json` with `enabled_account: Option<Uuid>`;
      `set_enabled` enforces single-enabled invariant.
- [x] 1.4 Add `migrate_legacy_account`: move existing `account.json` to
      `accounts/<uuid>.json` + mark enabled; run at spawn. Test: legacy
      file migrates, password preserved.
- [x] 1.5 Tests: single-enabled invariant, reorder positions persist,
      delete removes credentials entry, migration round-trip.

## 2. FFI verbs (additive, no ABI break)

- [x] 2.1 `softphone_list_accounts`, `softphone_get_account`,
      `softphone_save_account`, `softphone_delete_account`,
      `softphone_set_account_enabled` — thin wrappers; update
      `softphone_ffi.h` + `module.modulemap` (three-file contract).
- [x] 2.2 `set_account_enabled(true)` unregisters the previously enabled
      account and registers the new one via the existing spawn/register
      path.
- [x] 2.3 Global settings verbs: `softphone_get_global_settings` /
      `softphone_set_global_settings` (transport port, STUN, ICE, DNS SRV,
      outbound proxy) over `settings.json`.

## 3. macOS UI: window + panes

- [x] 3.1 Replace `PreferencesView` with toolbar-pane `TabView`:
      General / Accounts / Sound / Network with Telephone-matching icons
      and order.
- [x] 3.2 General pane: four checkboxes (`@AppStorage`): format numbers,
      pause media, auto-close call windows, call waiting. Wire pause-media
      + auto-close behavior; other two persist only.

## 4. macOS UI: Accounts pane

- [x] 4.1 Left list: accounts, + (add sheet: Full Name / Domain /
      User Name / Password with invalid-data indicators), − (confirm
      sheet), drag-to-reorder (writes `position`).
- [x] 4.2 Right tab view: Account Information tab — Enable checkbox
      (locks fields + "Disable account to change settings." label),
      Description, Full Name, Domain, User Name, Password (secure, never
      prefilled, empty-on-save keeps stored), SIP Address, Registrar,
      Re-registration time, "+" substitution checkbox + field.
- [x] 4.3 Per-account Network tab: Use proxy + host/port (5060/5061
      placeholder), UDP/TCP/TLS radio, IPv4/IPv6 radio, update-IP
      checkbox.
- [x] 4.4 Advanced tab: placeholder pane, marked reserved.
- [x] 4.5 Relocate "Password storage" picker + Keychain error text into
      the Accounts pane; keep file-primary/keychain-backup behavior and
      last-saved-username cleanup (existing `swift-keychain` contract).

## 5. macOS UI: Sound + Network panes

- [x] 5.1 Sound pane: input/output/ringtone-output device pop-ups from
      `PhoneViewModel.devices`, ringtone picker (system sounds), "Use
      G.711 only" checkbox; persist, apply on next call, unplug fallback
      to system default.
- [x] 5.2 Network pane: transport port, STUN host/port, Use ICE, Use DNS
      SRV, outbound proxy host/port + clear button; STUN applied on save,
      rest persisted with "not yet active" caption.

## 6. Verification

- [x] 6.1 `swift build` + `swift test` green; xcodeproj regenerated
      (`gen-xcodeproj.py --check`).
- [ ] 6.2 Manual: add two accounts, toggle enable, verify only one
      registers; delete account, verify keychain backup gone; relaunch,
      verify all panes persist.
- [ ] 6.3 Visual pass against Telephone.app preferences screenshots for
      pane order, labels, and field order.
