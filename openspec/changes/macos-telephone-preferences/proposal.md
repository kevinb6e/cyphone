## Why

The macOS app (`apple/Sources/SoftphoneMac`) currently has a single-form
Preferences window (`PreferencesView.swift`) with Accounts + Audio tabs that
only exposes a subset of what the core supports. Telephone.app (our reference
UX) has a mature, toolbar-based Preferences window — General / Accounts /
Sound / Network — that users of macOS softphones already know. Replicating it
1:1 gives us a proven, familiar settings surface and full coverage of the
account and network knobs.

## What Changes

- **Preferences window becomes toolbar-pane based** (Telephone.app structure):
  four panes — General, Accounts, Sound, Network — replacing the current
  two-tab Form. **BREAKING** for the current `PreferencesView` layout only;
  no data or FFI changes.
- **General pane** (new): checkboxes "Automatically format phone numbers",
  "Pause media during call", "Automatically close call windows",
  "Call waiting". Stored via `@AppStorage`; only media-pause and call-window
  behavior are wired in this change, the rest persist for future use.
- **Accounts pane** (rewritten): left-hand account list (add via sheet,
  remove via confirmation sheet, drag-to-reorder) + right-hand tab view
  (Account Information / Network / Advanced):
  - Account Information: "Enable this account" checkbox (locks editing with
    "Disable account to change settings." label), Description, Full Name,
    Domain, User Name, Password (keychain/file store note), SIP Address,
    Registrar, Re-registration time, "+"-substitution checkbox + replacement
    field.
  - Network (per-account): Use proxy checkbox + host/port, UDP/TCP/TLS
    radio, IPv4/IPv6 radio, update-IP checkbox.
  - Advanced: reserved pane (empty for now, marked as such).
- **Sound pane**: input / output / ringtone-output device pop-ups, ringtone
  picker, "Use G.711 only" checkbox (persisted; codec restriction requires a
  core flag — noted as follow-up if missing).
- **Network pane** (global): transport port, STUN host + port, Use ICE,
  Use DNS SRV, outbound proxy host + port + clear button. Fields that have
  no core support yet are persisted and clearly marked inert in the UI copy.
- Single-account core limitation: the account list UI supports N accounts,
  but the core registers one account; additional accounts persist as drafts
  and only one may be "enabled" at a time.

## Capabilities

### New Capabilities

- `macos-preferences`: the toolbar-based Preferences window for the macOS
  app — pane structure, account list management, per-account and global
  settings persistence, and which controls are live vs persisted-only.

### Modified Capabilities

- `swift-keychain`: password storage note text and per-account password
  field move into the new Accounts pane; the existing file-primary /
  keychain-backup model and `useKeychain` toggle are preserved and
  relocated, not changed in behavior.
