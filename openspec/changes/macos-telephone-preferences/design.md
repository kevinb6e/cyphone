# Design: macOS Telephone-style Preferences

## Context

`PreferencesView.swift` is today one `TabView` with a Form per tab
(Accounts / Audio), single account, username-keyed password store. The
target is Telephone.app's `PreferencesController` structure, verified from
its source (64characters/Telephone): four toolbar panes, and an Accounts
pane split into a left list + right tab view (Account Information /
Network / Advanced).

## Approach

### Window & navigation

SwiftUI `TabView` with `.windowToolbarStyle()`-style top switching does
not give a real preferences toolbar; use a `TabView` with `tabItem`s
backed by SF Symbols (General: `gearshape`, Accounts: `person.crop.circle`,
Sound: `speaker.wave.2`, Network: `network`) — visually equivalent to
Telephone's toolbar panes, zero custom chrome. ⌘, already routes to this
window via `Settings` scene if we migrate; otherwise keep the current
window entry point.

### State & persistence split

- **App-level toggles** (General pane: format numbers, pause media,
  auto-close call windows, call waiting): `@AppStorage` — no core round
  trip.
- **Audio devices & ringtone** (Sound pane): existing device list from
  `PhoneViewModel.devices`; persist choices in `@AppStorage`, apply via
  the existing `setCallAudio` path on save / next call. Ringtone picker
  lists `NSSound` system sounds; ringtone output defaults to output
  device.
- **Accounts** (the real work): see below.
- **Global network** (Network pane): STUN host/port already flow to the
  engine via `AccountForm.stunServer` → extend with global settings via
  new keys in a `settings.json` written by core; transport port, ICE,
  DNS SRV, outbound proxy are persisted now and applied as core support
  lands (baresip supports all four — follow-up core flags).

### Multi-account model (core change, small)

Today: one `account.json`. Telephone's list UI needs N accounts with one
registered. Minimal change in `softphone-core::persistence`:

- `accounts/<uuid>.json` per account (same `StoredAccount` shape, plus
  `description`, `registrar`, `reregistration_time`, `plus_substitution`,
  `proxy`, `ip_version`, `update_ip` — all optional, serde-defaulted).
- `settings.json` holds `{ "enabled_account": "<uuid>" }` — at most one
  enabled; enabling one disables the rest (spec requirement).
- Passwords stay in `FilePasswordStore`, keyed by username as today;
  deletion removes both file entry and Keychain backup (existing
  `swift-keychain` behavior, keyed by last-saved username).
- New FFI verbs: `list_accounts`, `get_account(id)`, `save_account(form)`,
  `delete_account(id)`, `set_enabled(id, bool)`. `set_enabled(true)`
  triggers unregister-old + register-new through the existing spawn path.

Legacy migration: on first run, if `account.json` exists, move it to
`accounts/<uuid>.json` and mark it enabled. One-time, in
`restore_password_from_keychain`'s neighbor: `migrate_legacy_account`.

### Field mapping (Telephone 1:1)

| Telephone control | Ours | Core support |
|---|---|---|
| Enable this account | same | new (`set_enabled`) |
| Description | same | new field |
| Full Name | `displayName` | existing |
| Domain | `server` (split host) | existing |
| User Name | `username` | existing |
| Password | password (secure, never prefilled) | existing |
| SIP Address (optional) | new optional field | stored, display only |
| Registrar | new optional field | stored; applied when core gains registrar override (baresip default = domain) |
| Re-registration time | new field | stored; baresip default 3600 — apply when exposed |
| "+" substitution + field | checkbox + field | stored; dial-time transform in UI layer (trivial) |
| Use proxy + host/port | checkbox + fields | stored; baresip outbound proxy per account — follow-up |
| UDP/TCP/TLS radio | `transport` | existing |
| IPv4/IPv6 radio | new field | stored; engine `af` option exists (`EngineOptions.af`) |
| Update IP checkbox | 3-state | stored; applied with ICE work |
| Sound in/out/ringtone-out/ringtone | pop-ups | in/out existing; ringtone new (playback only) |
| Use G.711 only | checkbox | stored; codec filter follow-up in engine options |
| Transport port / STUN / ICE / DNS SRV / outbound proxy | fields + clear | STUN existing; rest persisted, applied as core flags land |

"Persisted but inert" controls get a footnote caption in the pane, so the
UI never silently lies.

## Risks

- **Multi-account FFI surface** is the bulk of the work; keep the verbs
  thin over existing persistence functions.
- **Reorder**: persist explicit `position` on each account JSON (simplest,
  no list file).
- **Regression**: the old `PreferencesView` is fully replaced — keep
  `storedPasswordNote` semantics (never prefill password) in the new
  Password field.

## Non-goals

- Actual multi-account simultaneous registration (core stays single-UA).
- ICE / codec filtering / outbound-proxy engine wiring (persist now,
  wire later — tracked in tasks).
- Any change to Tauri app, FFI ABI beyond additive verbs, or
  `baresip-sys`.
