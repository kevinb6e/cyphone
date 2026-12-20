# Proposal

## Why

A full-repository audit found thirteen findings. Three are bugs a user meets in
the first hour of using the phone: the Settings form is erased while they type
into it, Quit can wait forever with no other way out, and every button takes up
to 200 ms to be heard by the phone core. The rest are mostly one rule written
twice — the password rule, the account-config rule, the request/response
helper — which is the shape that grows a real bug the next time one copy is
edited and the other is not.

Why now: two of the three bugs sit in code the last two changes touched.
`background-tray` made Quit the only exit, which is what turns an unbounded
join into an unkillable process. `unified-shell` rewrote the in-call screen and
the account screen, which is where the form is filled from the render path.

## What Changes

- **The Settings form stops being erased.** Filling the account form becomes an
  explicit act instead of a side effect of every render, which is what
  currently clears the password field on each registration retry.
- **Quit gets a bound.** The shutdown path joins the audio owner thread with no
  timeout anywhere. The wait becomes bounded and the process exits regardless,
  so a stalled teardown can no longer leave an app with no window, no working
  menu item and no way out but `kill -9`.
- **The shell's owner loop stops sleeping on commands.** The Tauri owner loop
  drains commands and then sleeps a full poll tick, so a command arriving just
  after the drain waits it out. The sibling loop in `softphone-ffi` fixed
  exactly this and carries a test proving the cost. The Tauri loop gets the
  same shape.
- **One password rule, one config rule, one request/response helper.** Three
  rules currently exist in two copies each. Each becomes one function with one
  home. The password copies already disagree on trimming, which is why this is
  a bug fix and not only a tidy-up.
- **Account file and credential I/O move to the owner thread** in the Tauri
  shell, which is where the FFI shell already keeps it. Today the Tauri
  commands read-modify-write the credentials map on their own threads.
- **A failed list read stops looking like an empty list.** Recents and Contacts
  render "No calls yet" when the core is gone, so a dead owner thread and a
  new install are indistinguishable.
- **The webview gets a content security policy.** The shell loads nothing
  remote; the policy states that as a rule rather than as a convention.
- **The frontend joins the gate.** Thirty tests and a typecheck exist, and no
  CI job runs either. The 628-line render module has no tests at all, which is
  why the first bug above shipped.
- **Delete `linux/`.** Its requirement already exists in `platform-targets`
  ("Retired shells") and its one blocker — porting the tray into the Tauri
  shell — is done and committed. 2,332 tracked lines and a CI job leave with
  it, along with two dependencies only it used.
- **`credentials.txt` becomes owner-only.** It is mode 0644 at the repository
  root, holding the PBX password in clear, while the app's own credential file
  is carefully 0600 with an atomic rename.
- **Four small deletions and corrections:** the unused `run_forever`, seven
  debug prints left in the call-end path, `[linux]` log prefixes inside a
  cross-platform module, and a comment in `db.rs` that stopped being true.

## Capabilities

### New Capabilities

- `shell-transport`: the boundary between a desktop shell and the phone core —
  a command is answered without waiting for a poll tick, account file and
  credential I/O is serialized on the owner thread, and a read that failed is
  reported instead of rendered as an empty result.

### Modified Capabilities

`openspec/specs/` is still empty, so these are deltas against the in-flight
change that owns each capability; the paths are already used elsewhere in
`openspec/changes/`.

- `ui-shell`: the account form is not overwritten while the user is editing it,
  and the shell renders only content it ships with.
- `desktop-lifecycle`: quitting is bounded — the app exits even when engine
  teardown does not return.
- `sip-account`: the password-resolution rule and the account-config validation
  rule each exist once, and a configuration the shell accepts is one the engine
  accepts.

## Impact

- `app/src/main.ts`: `fillForm` leaves the render path; a signature check gates
  it. One new test file for the render/snapshot path.
- `app/src-tauri/src/host.rs`: the owner loop takes `recv_timeout`; the three
  hand-rolled round-trips collapse into the shared helper; `shutdown` gains a
  bound.
- `app/src-tauri/src/lib.rs`: the tray Quit and `ExitRequested` handlers stop
  blocking on an unbounded join.
- `app/src-tauri/src/commands.rs`: `save_account` and `delete_account_cmd`
  forward to the owner thread; the duplicated password rule is deleted.
- `app/src-tauri/tauri.conf.json`: a CSP.
- `crates/baresip-sys/src/lib.rs`: `Baresip::shutdown` polls `is_finished`
  against a deadline instead of joining outright; `account_line` calls the
  core's validator instead of carrying its own copy.
- `crates/softphone-core/src/config.rs`: the one validation rule, tightened for
  the display name.
- `crates/softphone-core/src/phone.rs`: debug prints and `run_forever` removed.
- `crates/softphone-ffi/src/lib.rs`: the shared password rule and the shared
  account-load path move into `softphone-core` so both shells call one
  function.
- `.github/workflows/ci.yml`: a frontend job; the Linux GTK job removed.
- `linux/`: deleted. `notify-rust` and `ksni` leave `Cargo.lock` with it.
- `README.md`, `AGENTS.md`: the shell layout stops presenting `linux/` as a
  supported shell.
- `credentials.txt`: mode 0600 (untracked, gitignored, never committed).

Two conflicts this change surfaces rather than settles:

- `file-password-storage` is tracked at 0/21 tasks although its code is in the
  tree and in use. Its spec deltas are the authority for *which* credential
  store is used; this change only moves *where the rule and the I/O live*, and
  touches the same three call sites. One of the two should be archived before
  the other is applied.
- `unified-shell` task 4.3 already owns the deletion of `linux/`. This change
  carries it as a task so it is not lost, but the requirement stays in
  `platform-targets`; nothing is restated here.
