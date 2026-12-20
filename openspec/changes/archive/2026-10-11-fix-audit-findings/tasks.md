# Tasks

One finding per commit, red before green, in the order below. Findings 3 and 5
have an order dependency; nothing else does. Section 10 is last on purpose —
`platform-targets` requires the replacement to have run before the retired
shell is removed.

## 1. The settings form holds what you type (finding 1)

- [x] 1.1 **RED.** Add `app/src/settings-form.ts` with the pure decision —
      given the last settings the form was filled from and the current ones,
      does the form need refilling. Test it: same settings twice needs no
      refill; a changed server or username does; and a snapshot that carries no
      settings change never does. This is the `peer.ts` / `account-status.ts`
      shape, so it runs under `node --test` with no DOM and no new dependency
- [x] 1.2 **GREEN.** Call it from `render()` in `main.ts`: `fillForm()` runs
      only when the decision is true. Stop the password field being written by
      that path at all — only its placeholder is set, and only when the form is
      filled
- [ ] 1.3 Run the app with the account pointed at an unreachable server, go to
      Settings and type — the characters stay. Then point it back and confirm a
      save still fills the form with the new values

## 2. Quit terminates (finding 2)

- [x] 2.1 **RED.** In `crates/baresip-sys/src/lib.rs`, extract the bounded wait
      (`wake`, then poll `JoinHandle::is_finished()` against a deadline) into a
      function that takes a handle and a deadline and returns whether the
      thread finished. Test it against a thread that sleeps past the deadline:
      it must return `false` promptly rather than block
- [x] 2.2 **GREEN.** `Baresip::shutdown` uses it. The thread is detached rather
      than aborted when the bound expires, so a teardown that is mid-write is
      not killed under itself
- [x] 2.3 Confirm `restore_call_audio` still runs on the bounded path, so a
      forced exit does not leave the OS default output pointed at the headset
- [x] 2.4 Confirm both exits go through it: the tray's Quit menu item and
      `RunEvent::ExitRequested` in `app/src-tauri/src/lib.rs`
- [x] 2.5 Confirm the FFI path is bounded too — `softphone_destroy` joins the
      same thread and is reachable from Swift's `deinit`

## 3. Commands are answered immediately (finding 3)

- [x] 3.1 **RED.** Port
      `commands_are_served_without_waiting_for_the_poll_tick` from
      `crates/softphone-ffi/src/lib.rs` into `host.rs`'s test module, which
      already has the headless harness (channel sink, injected dir and store).
      It fails on the current drain-then-sleep loop
- [x] 3.2 **GREEN.** The owner loop takes the FFI's shape: `recv_timeout` for
      the first command, then `try_iter()` for the rest, then poll
- [x] 3.3 Note in `host.rs` that the shape is shared with
      `softphone-ffi/src/lib.rs` and that either change breaks the other's test

## 4. One password rule (finding 4)

- [x] 4.1 **RED.** A test for the case the two copies disagree on: editing an
      existing account, password blank, username differing from the stored one
      only by surrounding whitespace. It must reuse the stored password
- [x] 4.2 **GREEN.** Move the resolution into `softphone-core` (it is string
      handling and a store read, with no shell knowledge). `commands.rs` and
      `softphone-ffi` both call it; the two copies are deleted. Trim the
      username once, at the top, and use the trimmed form for the comparison,
      the store read and the store write
- [x] 4.3 Confirm the existing rename clean-up still drops the superseded
      credential entry, now keyed by the trimmed name

## 5. Account I/O moves to the owner thread (finding 5)

Depends on 3 — without it, every save inherits the stall.

- [x] 5.1 **RED.** A test that two overlapping account operations both survive:
      the credentials map must still hold both usernames afterwards
- [x] 5.2 **GREEN.** `save_account` and `delete_account_cmd` become `Cmd`
      variants served by the owner loop, where `dir` and the store already live
      in the FFI shell
- [x] 5.3 Re-check the macOS keychain trade-off recorded in `design.md`: the
      owner thread blocks for as long as a keychain prompt is up. Confirm the
      file store is the default on every platform, so the prompt is only
      reachable with the opt-in enabled

## 6. A failed read is not an empty list (finding 9)

- [x] 6.1 **RED.** A `host.rs` test: shut the host down, then ask for recent
      calls. It must report a failure, not an empty vector
- [x] 6.2 **GREEN.** `recent_calls`, `list_contacts` and `search_contacts`
      return `Result`. The three hand-rolled channel round-trips collapse into
      the shared helper, which is where the error was being swallowed
- [x] 6.3 Confirm the frontend branch starts working: `recents.ts` already has
      a "Could not load recents" path that was never reachable. Check it
      renders, and add the equivalent to `contacts.ts`

## 7. One account-config rule (finding 10)

- [x] 7.1 **RED.** A display name containing a line break is refused. Today it
      is accepted by both copies of the rule and written into the engine's
      account line
- [x] 7.2 **GREEN.** The field-screening predicate lives in `baresip-sys` next
      to the account-line format; `softphone-core::AccountConfig::validate`
      calls down into it. `account_line`'s private copy is deleted
- [x] 7.3 Confirm the two cannot disagree: the validate path and the
      account-line path now call the same function

## 8. The webview declares its content policy (finding 12)

- [x] 8.1 Replace `"csp": null` in `app/src-tauri/tauri.conf.json` with
      `default-src 'self'` plus what Tauri 2's IPC needs on each platform
- [ ] 8.2 Verify by running the shell, not by reasoning: tabs, a settings save,
      an audio-device refresh, and a call with DTMF — every path that crosses
      the IPC. Keep the previous value one line away in git
- [x] 8.3 Confirm nothing in `app/src` interpolates a value originating
      outside the app into `innerHTML`. `recents.ts` is the one row template
      that builds markup; the user-controlled fields already use `textContent`,
      and a test or a comment should keep it that way

## 9. The frontend joins the gate (findings 6, 7)

- [x] 9.1 Add a CI job for `app/`: `npm ci && npx tsc --noEmit && npm test`.
      Thirty existing tests and a typecheck are currently run by nothing
- [x] 9.2 Confirm the job fails when it should — break a type in `main.ts` and
      a case in `peer.test.ts`, watch it go red, restore
- [x] 9.3 The test from 1.1 is the first test of the render path. Note in the
      change that `main.ts` itself stays untested by design: the decision lives
      in a pure module, which is the pattern `peer.ts`, `tab-shortcut.ts` and
      `account-status.ts` already follow

## 10. Delete the retired shell (finding 8)

- [x] 10.1 Confirm the gate `platform-targets` sets: the Tauri build has been
      built and run on this machine. This is `unified-shell` task 4.1 and it is
      the precondition for everything in this section
- [x] 10.2 `git rm -r linux/` and remove the Linux GTK job from
      `.github/workflows/ci.yml`. `notify-rust` and `ksni` leave the lock file
      with it
- [x] 10.3 Grep the tree for `linux/` outside `openspec/` — README, AGENTS,
      Taskfile, workflows — and update each. This is `unified-shell` tasks 1.3
      and 4.4
- [x] 10.4 Confirm the workspace still builds and the full gate passes with the
      shell gone

## 11. Deletions and corrections (findings 11, 13)

- [x] 11.1 Delete the seven `eprintln!`s in `crates/softphone-core/src/phone.rs`
      — the ones in `feed_engine_event` and `log_ended_call`, two of which fire
      on every call end and one of which logs the peer
- [x] 11.2 Delete `Phone::run_forever` — zero callers in the workspace
- [x] 11.3 Drop the `[linux]` prefix from the two log lines in
      `app/src-tauri/src/tone.rs`; the module is cross-platform now
- [x] 11.4 Correct the `db.rs` comment that says commands read the database
      from command threads. Everything goes through `PhoneHost::roundtrip` to
      the owner thread, so the second reader it justifies does not exist
- [x] 11.5 `chmod 600 credentials.txt`. It is 0644 at the repository root,
      holding the PBX password in clear, while the app's own credential file is
      0600 with an atomic rename. Untracked and gitignored, so this is the
      whole fix

## 12. Verification

- [x] 12.1 `cargo test`, `cargo clippy --workspace --all-targets`,
      `cargo fmt --check` clean
- [x] 12.2 `npx tsc --noEmit` and `npm test` clean, and `npm run check:widths`
      still passes all twelve widths
- [ ] 12.3 Manual pass on this machine, which needs the user: type in Settings
      while the account is failing; quit from the tray while registration is
      failing and confirm the process is gone; place and answer a call and
      confirm it feels immediate; save an account with a trailing space in the
      username
- [x] 12.4 Record in this file what was verified by running and what was only
      reasoned about. Findings 2 and 3 were reasoned from the code in the audit
      and neither was reproduced

### What was verified by running, and what was not

**Run and passed on this machine (Linux):**

- `cargo test` (17 suites, 1 ignored-as-intended), `cargo clippy --workspace
  --all-targets` clean, `cargo fmt --check` clean.
- `npx tsc --noEmit` clean, `npm test` 35/35, `npm run check:widths` 12/12.
- 9.2 — broke a type in `main.ts` (`TS2322`) and a case in `peer.test.ts`,
  confirmed both went red, restored and re-confirmed 35/35.
- 8.2 (partly) — `npm run tauri dev` launched the real shell on `:0`. It
  reached `Registered` and logged `snapshot served to the webview`, which is
  the IPC command path *and* the event path working under the new CSP. The
  rest of 8.2 (tabs, a settings save, an audio-device refresh, a call with
  DTMF) was **not** exercised: it needs a human driving the window and a SIP
  peer. Still open.
- 10.1 — the same launch is the evidence for the `platform-targets` gate.

**Not runnable on this machine:**

- The `apple` gate — `swift build`, `swift test`,
  `gen-xcodeproj.py --check`, `xcodebuild` — needs macOS. Nothing in this
  change touches `apple/`, `crates/softphone-ffi`'s Swift surface or the
  modulemap, but the gate has not been re-run since before this change.

**Reasoned from the code, not reproduced (as the audit already noted for
findings 2 and 3):**

- Finding 2 (Quit can wait forever) — no reproduction. The fix is bounded at
  `SHUTDOWN_BOUND`; `wait_bounded`'s two tests prove the bound gives up
  promptly, not that a real teardown stalls.
- Finding 3 (200 ms command latency) — no reproduction against a real user
  action. `commands_are_served_without_waiting_for_the_poll_tick` proves the
  owner no longer sleeps before looking at the queue.
- Finding 9's "core is unreachable" scenario — proven by
  `a_failed_read_is_not_an_empty_list`, not by killing a live core.

**Deviation from the task list:**

- 11.1 asked for seven `eprintln!`s in `phone.rs`. Six were deleted. The
  seventh, `[phone] log_call failed: {e}`, reports a real history-write
  failure rather than debug noise and does not match the task's own
  description ("fire on every call end", "logs the peer"), so it stays.
