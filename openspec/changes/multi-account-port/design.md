# Design

## Approach

Port, do not merge. The parked branch rewrites whole files (`softphone-ffi/src/lib.rs`,
`baresip-sys/src/lib.rs`, `softphone-core/src/phone.rs`, `persistence.rs`) that main
has since split or heavily rewritten. Take main's file structure, apply the parked
branch's semantics commit by commit where main still matches, and re-home elsewhere.

Phases land as separate commits, each green on its own (`cargo test` + the gates
in AGENTS.md), per principle-sequence-verifiable-units.

## Phase 1 — baresip-sys (ported from tasks 1.1–1.4 of the parked change)

- Owner-loop state generalizes to `HashMap<UAId, *mut ua>` + reverse map; dense
  ids minted in `exec_add`; `remove_account`, `place_call(id, dest)`.
- Event attribution in `bevent_handler` resolves `bevent_get_ua` → `UAId`
  (main already added CallRinging/Progress events there — attribute those too).
- Per-call liveness map `*mut call → CallId`, cleared on `BEVENT_CALL_CLOSED`.
- `call_max_calls` → 4.
- Modules to change: `crates/baresip-sys/src/{runtime,config}`, and the event
  handler main split off (~check current layout at port time).

## Phase 2 — softphone-core (tasks 2.1–2.4)

- `Phone` currently holds one `self.account`. Generalize to the parked branch's
  maps: `HashMap<UAId, (AccountConfig, RegistrationState, retry_at)>` and
  `HashMap<CallId, CallRecord>` (CallRecord carries the machine, owning UAId,
  peer, started-at, direction).
- Main added per-phone single-account state that must become per-account
  records: presence targets (`presence-mwi`), forwarding rules (the
  `config.forwarding.cleaned()` logic in `register_account`), and the retry
  machinery. Decision requested of the developer if it is not factually
  settleable: forwarding/presence/MWI subscribe-actions run per enabled
  account, each scoped to its own AOR; `features::UNPROVEN` gating stays.
- Persistence: `GlobalSettings.enabled_accounts: Vec<AccountId>`; old-file
  upgrade is the parked branch's `LegacyEnabled` probe (proven); no dual-write.
- History DB: additive nullable `account_address` column, idempotent migration
  (port 2.4 verbatim).

## Phase 3 — softphone-ffi + Tauri host (tasks 3.1–3.4)

- Port the DTOs and verbs into `dto.rs`/`handle.rs` at their final multi-account
  shape: plural `accounts`/`calls`; id-addressed `place_call`/`answer`/`hangup`
  /`set_mute`/`set_hold`/`send_dtmf`; `active_accounts` plural helper; events
  carry ids. No legacy fields, no dual-write — the parked branch's post-cleanup
  shape is the port target (commit `b3128d1`).
- Sync the FFI contract header in the same commit; module.modulemap unchanged.
- Tauri host: spawn registers all enabled; notifications (missed-call, incoming)
  re-derived from the plural shape as the parked branch's `b3128d1` host code did.

## Phase 4 — shells

- TS shell (`app/src/main.ts` types + render at their current renamed shape):
  the parked branch's `b3128d1` TS diffs port nearly verbatim — main did not
  restructure the TS render pipeline.
- Swift: `DTOs.swift` plural-only `Snapshot`, `GlobalSettings.enabledAccounts`,
  preferences without the `loadedEnabledAccount` fallback; guards stay
  `#if canImport`. Apple gates can only run on a macOS host; run
  `gen-xcodeproj.py --check` on Linux and say so.
- Product decisions to confirm with the developer before deleting
  main's single-account UI affordances: tray/menu-bar account switching,
  hotkey account routing, forwarding UI per account.

## Phase 5 — verification

- All gates from AGENTS.md (Rust on Linux; Apple on macOS).
- Port + run the two-line integration test; record results here.
- Multi-account disable/enable regression tests port from the parked branch
  (`cc3e005`, `ff-round-trip`).

## Phase 6 — production account-list fix

- Legacy migration keeps its `Option<AccountId>` API but reuses exactly one
  matching AOR's UUID. The existing per-account row is authoritative on a
  retry: its settings, position and enabled state are not overwritten. More
  than one match is ambiguous: log it, write nothing, and leave `account.json`
  for explicit consolidation. A failed new write/enable rolls back its partial
  row and leaves the legacy file for an idempotent retry.
- Tauri owns no legacy account write path. `list_accounts` returns flat
  camelCase rows with the stable UUID, stored form fields, enabled flag and
  live registration; save/delete/enable take that UUID. New rows start
  enabled; edits preserve enabled state and position. A failed create rolls
  back its file, credential and any new UA so retry still sees a create.
- Credentials are keyed by username, not AOR. Core refuses a save that would
  reuse a username on a different server before writes, so legacy FFI and
  Tauri saves agree; migration applies the same guard. In the Tauri shell, a
  save or enable that would give two stored rows the same AOR is also refused:
  one live UA cannot carry two configs.
- Enabled-set order assigns one owner per AOR at Tauri startup. Later enabled
  duplicates are skipped with `failed/duplicate` and never borrow the owner's
  handle. Disabling, deleting or moving the owner while a later enabled
  duplicate exists is refused before any write; later duplicates can safely be
  disabled, deleted or moved to a unique AOR. Another stored row keeps a
  shared password alive, and unregistration on disable reads the stored AOR,
  not the credential. FFI duplicate ownership is a separate follow-up.
- The TS shell keeps stored rows separate from snapshot status. It prefers the
  row's owned engine handle but reattaches a non-duplicate row by AOR when a
  registration retry mints a fresh handle; `failed/duplicate` rows never
  borrow one. The explicit outgoing UUID persists in localStorage.
  Opening Add account keeps that UUID until a save commits, so abandoning the
  form does not forget the line. Form refill keys exclude registration state
  and engine handles so retries do not erase input. Form and account-list
  errors use the shared `errText` mapping, so conflict codes are localized
  instead of rendering as `[object Object]`. Production duplicate
  consolidation is a separate,
  explicitly-approved data operation; the app does not delete duplicates
  automatically.

## Review addendum — retry rebuilds and local-main fixes (2026-12-18)

Status: approved by the developer on 2026-12-18; removal mechanism revised to
synthetic closes after source and real-engine evidence disproved the native path.

### Intent and evidence

PR #19's explicit account-removal fix also runs when the real engine rebuilds
an account for a network retry. That rebuild can destroy live calls, contradicting
local main's intended retry contract. The stack also lacks local-main commits
`2828ed6` (named-call metrics) and `6c77e50` (live-call handle remap).

Pinned baresip 4.11.0 `src/ua.c` settles the event ordering. `ua_destructor`
can emit `BEVENT_CALL_CLOSED` at lines 51-55, but `ua_destroy` first runs
`list_flush(&ua->calls)` at lines 410-416 and only then dereferences the UA.
The destructor therefore sees an empty list during immediate destruction. A
real-engine test that moved `forget_ua` after `ua_destroy` still observed no
close, confirming the source reading. PR #19's synthetic close is necessary
for immediate explicit removal; the earlier review claim that its comments
were false was itself incorrect. Local main's retry contract currently lives
in commit `6c77e50` and its pinning test, not in the specs; this addendum and
the delta-spec update become the written contract.

### Decision and behavior

- Port bottom-up, PR #18 then #19/#20/#21, as normal commits. No merge commits
  or force-pushes; the developer still merges each PR manually. PR #18 is draft
  until this work is verified.
- On each branch keep main's order and content split: adapt `2828ed6`, then
  `6c77e50`, then a separate retry-deferral commit. The first contains the remap
  implementation and fake support required by the second's test; do not invent a
  new split while resolving conflicts.
- Automatic network retry defers in `Phone::fire_due_retries`. Before clearing
  `retry_at` or calling `Engine::register_account`, a line with any live call
  keeps its current UA and call records, stays `Failed(Unreachable)`, and rearms
  a local `RETRY_BASE` check. No remove/add/register engine command and no call
  close occur. Once the line has no live call, the next due check rebuilds and
  remaps. Explicit disable, delete, and account-edit operations stay immediate.
- `remap_account` retains local main's live-call rewrite for any non-deferred
  engine rebuild covered by the `Ok(Some(fresh))` contract.
- The three common commits are `2828ed6`, `6c77e50`, and retry deferral. PR
  #19's synthetic explicit-removal fix remains a separate PR #19 concern; the
  disproven PR #18 native-removal task is cancelled.
- Explicit account removal keeps PR #19's synthetic `take_ua`/`Account removed`
  events: take the removed UA's tracked calls and emit exactly one close per
  call before `ua_destroy`. Automatic busy retries never reach this path because
  of the scheduler guard. Comments must state the actual flush-before-destructor
  ordering rather than claiming either that `ua_destructor` never emits closes
  or that immediate `ua_destroy` delivers them.

### Approaches considered

- **Phone scheduler guard (chosen):** one policy owner, identical fake/real
  behavior, no Engine trait change, explicit operations untouched.
- **Engine-trait deferred outcome (rejected):** new cross-layer outcomes and
  duplicated call-owner policy in real and fake engines.
- **Synthetic removal closes (chosen):** preserves immediate explicit removal
  and reports each call once before the call list is flushed.
- **Native removal closes (rejected):** `ua_destroy` flushes the list before the
  destructor can emit. **Graceful per-call hangup (rejected for this fix):** changes
  network and user-visible behavior instead of preserving explicit removal.

### Verification and documents

- Add a fake-engine boundary test proving a due retry with an active call sends
  no register/remove/add command, preserves both ids, and emits no call close;
  after the call closes and the retry is due, exactly one rebuild occurs. Update
  local main's automatic-retry scenario to this contract and retain focused
  coverage for remap during a non-deferred rebuild.
- Retain named-call metrics tests at core and Tauri boundaries.
- Real-engine removal tests on PR #19 assert exactly one synthetic `Account
  removed` close for the removed line, no duplicate, other lines untouched, and
  the existing mid-REGISTER allocator case. Add a local-hangup/immediate-remove
  case for the existing synchronous `ua_hangup` invariant. No deterministic
  real-network failure injection exists here; do not claim a live-network retry
  test. Evidence is the fake-engine policy boundary plus these real-engine
  teardown boundaries.
- Update the multi-account delta spec, CHANGELOG, and this design together;
  propagate with gates and fresh reviews at every layer.

## Explicitly out of scope

- Archiving `bootstrap-softphone` / other in-flight changes (chains the
  archive flow; separate housekeeping).
- Any new account-scoped feature work beyond making main's existing features
  per-account.
