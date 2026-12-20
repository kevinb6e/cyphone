# Retry Deferral and Local-Main Port Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Preserve live calls during automatic registration retry, port local main's named-call metrics and handle-remap fixes, and keep PR #19's explicit account-removal closes synthetic and exactly-once on every stacked branch.

**Architecture:** `Phone::fire_due_retries` owns the defer policy and checks `account_busy` before any engine call. Immediate explicit removal on PR #19 takes the removed UA's tracked calls and emits one synthetic `Account removed` close before `ua_destroy` flushes them. Three common commits originate on PR #18 and propagate bottom-up as normal commits.

**Tech Stack:** Rust workspace, baresip 4.11.0, fake/real engine boundaries, Tauri host tests, TypeScript frontend tests, OpenSpec.

**Spec:** `openspec/changes/multi-account-port/design.md` (Review addendum, approved 2026-12-18).

**Status:** Tasks 1–2 complete; Task 3 cancelled; Task 4 (PR #18) complete — READY at `c379846`; Task 5 (PR #19) complete — READY at `4d58530`; Task 6 (PR #20, `pr17/03-call-failures`): propagation done at `abd7662` and the PR #20-specific fix round landed at `6612e7f`..`b4f3720` (one-shot tone queue with ring-stop red-green test, pure ended-row sweep helper with owner-loop boundary test, call-history spec account/failure fields, parse-format comment corrections, CHANGELOG #20 tags) with all gates green; step 2 stays open until fresh Standards/Spec reviews close. Task 7 (PR #21): steps 1 and 3 complete at `0981735` (45-commit propagation plus the `bc34f11` CHANGELOG retag); step 2 in progress — the fresh Standards/Spec reviews returned With-fixes (FFI disable path violated the retry-safe-disable spec), the fix round landed at `a05c9c8` with red-green FFI boundary tests, gates re-run green, and re-review is pending. Task 8 pending.

## Global Constraints

- TDD: watch each new regression test fail for the intended reason before production code; run the full relevant suite after green.
- Each commit is green and Conventional Commit formatted, with the Mistral Vibe co-author heredoc. Refactors stay in separate commits. Conflicted cherry-picks use `--no-commit` and pass focused tests before each adapted commit.
- No merge commits, force-pushes, agent PR merges, production-config changes, or deletion of `.audit/`/`decline.pcap`.
- All `unsafe` remains within the existing baresip-sys/FFI exceptions; FFI header, `lib.rs`, and module map stay in sync.
- Never hand-edit `apple/Softphone.xcodeproj`; run `python3 apple/scripts/gen-xcodeproj.py --check`.
- Behavior changes update OpenSpec, docs, and CHANGELOG together. Common fixes landed by PR #18 keep `#18`; later PR-specific fixes use their own PR number.
- Linux evidence only: do not claim Swift compile/tests, xcodebuild, `cargo machete`, real-browser, or live-network retry verification.

## Review Focus

- **Due retry with an active call:** no register/remove/add command, stable UA/call ids, no close event, registration remains `Failed(Unreachable)` — Task 2.
- **Last call ends:** the next due check performs exactly one rebuild and preserves backoff/state behavior — Task 2.
- **Explicit removal with a live call:** exactly one synthetic `Account removed` close, no duplicate, other accounts untouched — Task 5.
- **Local hangup followed immediately by removal:** the existing synchronous `ua_hangup` invariant holds and teardown remains allocator-safe — Task 5.
- **Two calls/accounts:** metrics belong to the named call and any non-deferred remap rewrites every live call owner — Tasks 1–3.

### Task 1: Port named-call metrics and remap support to PR #18

**Files:**
- Modify: `crates/baresip-sys/src/{lib.rs,runtime.rs}`, `crates/softphone-core/src/{baresip.rs,engine.rs,phone.rs,testing.rs}`, `app/src-tauri/src/host/{mod.rs,tests.rs}`
- Create: `crates/softphone-core/tests/call_metrics.rs`
- Test: existing core/Tauri metrics suites

**Interfaces:**
- Consumes: PR #18 at `9b960fc` and local-main commit `2828ed6`.
- Produces: `Engine::call_metrics(CallId)`, `Phone::call_metrics(CallId)`, `FakeEngine::remap_next_register()`, and `remap_account` live-call rewriting.

- [x] **Step 1:** Preserve the approved design and plan diffs, switch the shared checkout to `pr17/01-initial-port`, and restore the design addendum there. Confirm only `.audit/` and `decline.pcap` remain untracked apart from the intentional plan file.
- [x] **Step 2:** Start `git cherry-pick --no-commit 2828ed6`. Adapt its runtime/metrics hunks to PR #18 while preserving the initial port's plural ownership model.
- [x] **Step 3:** Run `cargo test -p softphone-core --test call_metrics`, `cargo test -p softphone-core`, and `cargo test -p cyphone metrics_measure_the_named_call_not_the_newest`. Expected: PASS; any conflict omission is fixed before proceeding. Commit `2828ed6` with its original subject and the required co-author trailer.
- [x] **Step 4:** Start `git cherry-pick --no-commit 6c77e50`. Run `cargo test -p softphone-core --test phone_lifecycle retry_that_rebuilds_the_account_remaps_live_calls_to_the_new_handle` and `cargo test -p softphone-core`. Expected: PASS before the deferral commit changes that scenario. Commit the pick separately.
- [x] **Step 5:** Run `cargo fmt --check` and confirm both commits are present in main's original order.

### Task 2: Prove retry deferral on PR #18

**Files:**
- Modify: `crates/softphone-core/src/phone.rs`, `crates/softphone-core/tests/phone_lifecycle.rs`
- Test: `retry_with_a_live_call_defers_rebuild_until_the_call_ends` and a focused private `remap_account` unit test

**Interfaces:**
- Consumes: Task 1's `FakeEngine::remap_next_register` and `FakeCommand` log.
- Produces: no new public interface; `fire_due_retries` keeps `retry_at = Some(now + RETRY_BASE)` when `account_busy(id)` is true.

- [x] **Step 1:** Add the public boundary test. With an active call and a due network retry, assert no `RegisterAccount`, `RemoveAccount`, or `AddAccount` command; unchanged account/call ids; no `CallClosed`; and `Failed(RegFailure::Unreachable)`. Then close the call, advance past `RETRY_BASE`, and assert exactly one rebuild.
- [x] **Step 2:** Run `cargo test -p softphone-core --test phone_lifecycle retry_with_a_live_call_defers_rebuild_until_the_call_ends`. Expected: FAIL because the current scheduler calls `RegisterAccount` and remaps while the call is live.
- [x] **Step 3:** Add the focused unit test inside `phone.rs` that calls private `remap_account` directly after creating a live call. Assert the account and snapshot call move to the fresh handle and a second INVITE on that handle is busy-rejected. This preserves non-deferred remap coverage without a test-only production hook.
- [x] **Step 4:** Implement the minimal guard in `fire_due_retries`: before clearing `retry_at` or stepping `RegInput::Retry`, rearm `now + RETRY_BASE` and continue when `account_busy(id)` is true.
- [x] **Step 5:** Run both focused tests and the full `phone_lifecycle` suite. Expected: PASS. Update the old automatic-retry remap scenario to the approved defer contract rather than leaving a contradictory test.

### Task 3: Cancelled — native explicit-removal closes on PR #18

- [x] **Step 1:** Source inspection and a real-engine red test disproved the native approach: `ua_destroy` flushes `ua->calls` before `mem_deref`, so `ua_destructor` sees an empty list. Moving `forget_ua` afterward still produced no close.
- [x] **Step 2:** The developer approved keeping PR #19's synthetic `Account removed` events. Restore PR #18's uncommitted `runtime.rs` edit, move the discarded native-expectation test into this plan's git-ignored workspace, and make no PR #18 removal commit. Synthetic test/comment corrections move to Task 5.

### Task 4: Land documents and verify PR #18

**Files:**
- Modify: `openspec/changes/multi-account-port/{design.md,specs/multi-account/spec.md}`, `CHANGELOG.md`, `docs/architecture.md`, `docs/development.md`, `COORDINATION.md` as applicable

- [x] **Step 1:** Confirm the Task 2 delta-spec scenarios and CHANGELOG entry are present, land the approved design/plan and coordination notes, and correct accurate function counts/docs. Explicit-removal spec changes stay in PR #19's Task 5.
- [x] **Step 2:** Run `cargo test && cargo clippy --workspace --all-targets && cargo fmt --check`.
- [x] **Step 3:** Run `cd app && npm run lint && npm run typecheck && npm test`, `cargo test --workspace --features unproven`, `python3 apple/scripts/gen-xcodeproj.py --check`, and `git diff --check`.
- [ ] **Step 4:** Push with `git push origin HEAD:pr17/01-initial-port` (fast-forward only). Ask fresh Standards and Spec subagents to review the new range; fix valid findings and repeat affected gates. Round 1 done (`bdf682c`..`1269c51`, both re-reviews clean); round 2 fixed the host `readings` growth (`prune_readings`) and fake divert/transfer_cancel liveness, with the finished-call journal attribution deferred to PR #19 per user decision (PR #18's CHANGELOG claims live diagnostics only).
- [ ] **Step 5:** Update PR #18's body with exact evidence and mark it ready only when both reviews are clean.

### Task 5: Propagate the three common commits and synthetic removal evidence to PR #19

**Files:** Same common files plus PR #19's existing `crates/baresip-sys/tests/account_removal.rs` and synthetic removal implementation.

- [x] **Step 1:** Switch to `pr17/02-lifecycle-fixes` and cherry-pick the three PR #18 commits in order. Resolve `runtime.rs` by keeping named-call metrics, retry deferral, `ua_stop_register`, and PR #19's synthetic `take_ua`/`Account removed` path.
- [x] **Step 2:** Strengthen the real-engine removal tests: exactly one synthetic `Account removed` close, other-line preservation, mid-REGISTER allocator safety, and local-hangup/immediate-remove. Remove `PROBE` prints, fix the zero-elapsed filename helper, and correct comments to the verified flush-before-destructor ordering.
- [ ] **Step 3:** Run the focused core/baresip/Tauri tests, then all PR #19 gates. Push fast-forward and obtain fresh Standards/Spec reviews.
- [x] **Step 4:** Keep PR #19's separate AOR-edit, legacy-delete, documentation-count, CHANGELOG, and shell-selector fixes as their own reviewed commits; do not hide them inside the common port picks.
- [x] **Step 5:** Add a host owner-loop boundary test that observes a metrics reading's retirement end-to-end (round-2 Standards review): at PR #18's base `prune_readings`'s wiring has no observable effect because the ended-row branch is dead, but once PR #19's lifecycle fix lands an `Ended` row carries its reading through the snapshot, so drive the loop and assert the reading is consumed by `take_reading_for_ended` and pruned afterwards. Also land the finished-call journal attribution CHANGELOG entry here (deferred from PR #18 by user decision).

### Task 6: Propagate and verify PR #20

- [x] **Step 1:** Switch to `pr17/03-call-failures`, cherry-pick the common commits, and resolve `phone.rs`/host hunks without dropping typed failure classes or the ended-call sweep. (Done by the propagation child at `abd7662`; conflicts and the deliberate dialled-gated failure tone recorded in COORDINATION.md.)
- [ ] **Step 2:** Run focused retry/removal/failure tests and all PR #20 gates. Push fast-forward and obtain fresh Standards/Spec reviews. (Gates green and fast-forward push done at `abd7662` and again after the fix round; the fresh Standards/Spec reviews are still pending — this step stays open until they close.)
- [x] **Step 3:** Land PR #20's separate verified findings independently: one Clear-history CHANGELOG line (verified exactly one), call-history failure/account fields (`7a16d8d`), separate one-shot tone queue with red/green ring-stop test (`6612e7f`), a pure ended-call sweep helper with Tauri boundary tests (`53d9f0d`), accurate parse-format comments (`025a543`), and PR #20 CHANGELOG tags (`b4f3720`).

### Task 7: Propagate and verify PR #21

- [x] **Step 1:** Switch to the PR #21 worktree, cherry-pick the common commits and PR #20 fixes, and resolve account/call UI and host hunks without reverting `d75bf7a` or the outgoing-account selector.
- [ ] **Step 2:** Run focused account/disable/retry/removal/failure tests and all PR #21 gates. Push fast-forward with `git push origin HEAD:pr17/04-account-management` and obtain fresh Standards/Spec reviews.
- [x] **Step 3:** Normalize CHANGELOG tags by the PR that actually lands each entry; keep the single-call-screen limitation and all platform verification limitations explicit.

### Task 8: Final stack evidence

- [ ] **Step 1:** Confirm every branch is fast-forward pushed, each PR body links the stack and records exact gates/reviews, and `COORDINATION.md` records shared-file claims and conflict decisions.
- [ ] **Step 2:** Re-run affected checks after the last edit on each branch. Report any unrun macOS, machete, browser, or live-network check explicitly.
- [ ] **Step 3:** Leave original PR #17 open and intact with links to #18 → #19 → #20 → #21. Mark no PR ready while a valid blocker remains; the developer performs every merge and base retarget.
