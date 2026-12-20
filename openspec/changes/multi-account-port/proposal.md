# Proposal

## Why

`main` outgrew the parked `feat/multi-account-registration` branch since it
forked: `softphone-ffi` and `baresip-sys` were split into modules, the core
went through a hardening pass (panic-safe FFI, DTMF errors, test-support
gating), shipped presence/MWI/forwarding/ringback, and got renamed (Cyphone).
A direct merge fails in 55 files and most conflicts are architectural, not
textual. The parked branch still holds the proven multi-account design and a
green two-line integration test; this change ports that work onto the current
`main` architecture. Source material: `feat/multi-account-registration` (kept
unmerged, read-only).

## What Changes

- Port the multi-UA boundary into the split `baresip-sys` modules: `HashMap` of
  `ua` handles keyed by a dense `UAId`, event attribution, per-call liveness
  map, `call_max_calls` 4 (from the parked branch, re-homed).
- Port the per-account/per-call state into `softphone-core::phone` alongside
  the features main added since (presence, MWI, forwarding) — these become
  per-account data, not globals resolved against one "selected account".
- Port the FFI DTOs (plural `accounts`/`calls`, id-addressed verbs) into
  `dto.rs`/`handle.rs`; snapshot/verbs stay camelCase JSON, no legacy fields
  (the parked branch already removed them — port the post-cleanup shape).
- Port the Tauri host + TS shell changes and the Swift Shared/Mac layers onto
  the renamed, feature-extended shells. The Tauri Settings view lists every
  stored account by stable UUID, including disabled rows and live registration
  state, with an explicit persisted outgoing-line choice.
- Make legacy account migration idempotent: reuse one matching AOR, refuse
  ambiguous duplicates, and preserve shared UA/credential safety until the
  user explicitly consolidates duplicate rows.
- Persist `enabled_accounts: Vec<AccountId>` with the one-way upgrade from the
  old single `enabled_account` key; no dual-write (never shipped).
- Real-engine verification: the two-line Asterisk integration test
  (`two_lines_concurrent_calls_and_history`) ports over and must stay green.

## Capabilities

### New Capabilities

- `multi-account`: any subset of stored accounts may be enabled and
  registered; calls and call/registration events carry the owning account;
  history rows record the account AOR. Presence/MWI scoping remains an open
  product decision below, not an implicitly per-account event contract.

### Modified Capabilities

- `sip-account`: enables become a set (`enabled_accounts`), not one value;
  legacy settings files upgrade on load.

## Impact

- `crates/baresip-sys` (runtime/event modules), `crates/softphone-core`
  (phone, persistence), `crates/softphone-ffi` (dto/handle), Tauri host +
  `app/src`, `apple/Sources/**`.
- Product follow-ups the port must decide (listed in design.md, not silently
  chosen): tray/menu-bar account picker, forwarding/presence/MWI scoping per
  account, hotkey port-account routing.
- No dependency changes.
