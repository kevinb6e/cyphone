# Design

## Context

See `proposal.md` for motivation. The constraints that shape the approach:

- Two desktop shells share one core: the Tauri shell (`app/`) links
  `softphone-core` directly and talks to it over Tauri commands; the FFI shell
  (`softphone-ffi`) exposes a C ABI over the same core. Both run a **phone
  owner thread** with a command channel and a poll loop.
- Those two owner loops are near-copies that have already drifted once:
  `softphone-ffi`'s loop was rewritten to take `recv_timeout` and carries a
  regression test for it (`commands_are_served_without_waiting_for_the_poll_tick`);
  `app/src-tauri/src/host.rs` still drains and then sleeps.
- The same drift exists in the account layer: the password rule, the
  account-config validation rule, and the "load the enabled account" path are
  each written twice.
- `openspec/specs/` is empty, so every capability delta in this change stands
  against the in-flight change that owns it.
- The repository rule is TDD red→green, and a bug fix ships a
  failing-before/passing-after test. Two of the must-fix findings are pure
  frontend and have no test file to fail in yet.

## Goals / Non-Goals

**Goals:**

- Each of the thirteen audit findings is closed by a change that is small
  enough to review in one sitting, in a commit that is green on its own.
- The two owner loops stop being places where a fix lands in one and not the
  other. Where they must stay separate, the shared part moves down into
  `softphone-core`.
- Every must-fix finding gets a test that fails before the fix.

**Non-Goals:**

- Unifying the two owner loops into one type. They differ in the shell-facing
  side (Tauri events versus a JSON event queue), and one shell is about to be
  deleted; a shared abstraction over two callers, one of which is leaving, is
  not worth building. The *rules* move down; the loops stay.
- Changing which credential store is used. That is `file-password-storage`'s
  decision, not this change's.
- Reworking the frontend architecture. `main.ts` keeps its shape; the form fill
  moves off the render path and the render path gets tested as it is.
- Reopening the `unified-shell` port of `linux/`. This change deletes the
  directory; it does not port anything else out of it, because the tray was the
  last thing and it is already in.

## Decisions

**1. Fill the form when the settings change, not when anything renders.**

`render()` currently calls `fillForm()` on the Settings tab, so any snapshot
reassigns every field. The alternative — comparing field values before
assigning and skipping when unchanged — still cannot tell "the user typed
this" from "the settings say this", and would still clear the password field on
the first keystroke after a snapshot. The decision is an explicit signal
instead: `fillForm()` is called from `render()` only when a signature of the
stored settings differs from the last signature filled. The password field is
never written by that path at all, only its placeholder.

Alternative considered: stop emitting snapshots while the Settings tab is open.
Rejected — it hides a real state change from the header and the account-state
line, which are the two things on that screen the user is looking at.

`main.ts` itself stays untested, by design. It is a 628-line render module
with no DOM harness, and the first bug in this change shipped precisely
because nothing covered it. The fix is therefore to keep decisions *out* of
it: the form-fill decision lives in `settings-form.ts`, a pure function over
two settings objects, tested under `node --test` with no DOM and no new
dependency. That is the pattern `peer.ts`, `tab-shortcut.ts` and
`account-status.ts` already follow — test the decision, not the renderer.

**2. Bound the shutdown wait in `baresip-sys`, not in the shells.**

`Baresip::shutdown` calls `wake()` then `join()`. The bound belongs there
because three callers depend on it (`host.rs`, `softphone-ffi`, and
`Baresip::drop`) and because the shells cannot cancel a join they do not own.
The implementation is `wake()`, then poll `JoinHandle::is_finished()` against a
deadline, then return either way — detaching the thread is preferable to
aborting a process that may be mid-write.

Alternative considered: `std::process::exit` from the tray handler without
joining. Rejected — it skips `restore_call_audio`, and leaves the user's OS
default audio device pointed at the headset they were using.

**3. The owner loop takes the FFI's shape.**

`rx.recv_timeout(POLL_SLEEP)` for the first command, then `try_iter()` for
whatever else is queued, then poll. This is not a new design: it is copying a
shape that already exists one crate over and has a test. Porting the FFI's test
to `host.rs` is part of the change, so the two cannot drift again silently.

**4. One rule, one home: `softphone-core`.**

The password rule and the account-load path move into `softphone-core` (they
are already only persistence + string handling, with no shell knowledge), and
both `commands.rs` and `softphone-ffi` call them. The account-config validation
rule already exists in `softphone-core/src/config.rs`; `account_line` in
`baresip-sys` starts calling it, and its private copy is deleted.

The dependency direction decides where. `softphone-core` depends on
`baresip-sys`, so `baresip-sys` cannot call up into the core's validator. The
predicate therefore lives in `baresip-sys`, next to the account-line format it
protects, and `softphone-core::AccountConfig::validate` calls down into it.
The alternative — moving the account-line composition up into
`softphone-core` — was rejected because it would move the FFI/unsafe-adjacent
format knowledge out of the crate that exists to hold it.

**5. Account writes are commands on the owner thread.**

`save_account` and `delete_account_cmd` gain `Cmd` variants and are served by
the owner loop, where `dir` and the store already live in the FFI shell. This
is what makes decision 4's shared rule safe: the shared function is called from
one thread, not two. It also means the fix for finding 3 must land first, or
every save inherits the 200 ms stall.

**6. A failed read returns a failure, not an empty list.**

`recent_calls`, `list_contacts` and `search_contacts` return
`Result<Vec<_>, String>` from `PhoneHost`, and the Tauri commands surface that.
The frontend already distinguishes the two cases (`recents.ts` has a
"Could not load recents" branch) — it is just never reached, because the error
is swallowed before it gets there. So the frontend change is small and the
existing branch starts working.

**7. CSP is set from `'self'` and verified by running the shell.**

`"csp": null` becomes an explicit policy. The starting point is
`default-src 'self'` plus whatever Tauri 2's IPC needs on each platform
(`ipc:` and `http://ipc.localhost` on the Linux/Windows webview). The exact
string is verified by launching the shell and exercising a call, not by
reasoning — a CSP that breaks IPC would break everything, and this is the one
item in the change that cannot be checked by a unit test.

**8. `linux/` is deleted last, and only after the Tauri build has run here.**

`platform-targets` requires the replacement to have been built and run on the
platform before the retired shell is removed. The Tauri build has been built
and run on this machine. The deletion is still the last task in the change, so
that a failure in any earlier task leaves the fallback shell in place.

## Risks / Trade-offs

- **A bounded shutdown can skip unregistering.** If teardown does not return
  within the bound, the registration is left to expire at the server, so a call
  may still be routed to a phone that is no longer running for up to
  `regint`. Mitigation: the bound is generous (seconds, not milliseconds) and
  the unregister is attempted before it starts; the case only arises when
  teardown is already broken. The alternative — waiting forever — is worse,
  and is what makes the app unkillable today.
- **A CSP that is too tight breaks the shell entirely.** Mitigation: it is the
  last frontend task and it is verified by running the app, with the previous
  value one line away in git.
- **Moving account I/O to the owner thread serializes it behind the poll
  loop.** A keychain prompt on macOS happens inside that call, so the owner
  thread blocks for as long as the prompt is up — no calls, no events, no
  poll. That is a real cost, and it is the case that made the FFI shell
  serialize here in the first place. Mitigation: bounded by the user's own
  answer to the prompt, and the file store is the default, so the keychain path
  is only reached on macOS with the opt-in enabled. If it proves a problem, the
  fix is to move the store call off the owner thread and keep only the file
  write on it — a design change, so it is recorded here rather than assumed.
- **Trimming the username changes behaviour for existing accounts.** An account
  stored with a trailing space in its username will now be compared trimmed,
  so its stored password is found where it previously was not. That is the
  intended fix, but it means the credential-store key changes for anyone who
  has such an account. Mitigation: the store is keyed by username and the
  change writes the trimmed key; a stale untrimmed entry is cleaned up on the
  same save, as the existing rename path already does.
- **Two capabilities in this change belong to other changes' spec files**
  (`sip-account` is bootstrapped in `bootstrap-softphone`, `desktop-lifecycle`
  in `background-tray`, `ui-shell` partly in `unified-shell`). Mitigation:
  every delta here is an ADDED requirement, never a MODIFIED one, so nothing
  collides with an in-flight block; the conflicts are named in the proposal.

## Migration Plan

- No data migration. The only on-disk effect is the trimmed credential-store
  key described above, which is written on the next save and cleaned up in the
  same operation.
- Rollback is per-commit: each finding is one commit and one is independently
  revertible. The only order dependency is that the owner-loop fix (finding 3)
  lands before the account-I/O move (finding 5); both are in the same section
  of the task list and neither is a prerequisite for any other.
- `credentials.txt` is a permissions change on an untracked, gitignored file —
  nothing to roll back.

## Open Questions

- Whether the form-fill signature is a serialized comparison or a small
  explicit version counter. Both are a few lines and neither changes the spec;
  decide while writing the test.
