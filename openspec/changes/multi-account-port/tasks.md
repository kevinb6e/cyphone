# Tasks

## 1. baresip-sys: multi-UA boundary

- [x] 1.1 Owner-loop state: `HashMap<UAId, *mut ua>` + reverse map; dense ids
      in `exec_add`; `remove_account(UAId)`, `place_call(UAId, dest)`.
      Verify: `cargo build -p baresip-sys`; existing runtime tests pass.
- [x] 1.2 Event attribution for every register/call/ringing/progress event in
      the split-out event module. Verify: two-account scripted-event test.
- [x] 1.3 Per-call liveness map `*mut call → CallId`, cleared on
      `BEVENT_CALL_CLOSED`. Verify: headless two-account call-control test.
- [x] 1.4 `call_max_calls` = 4. Verify: config assertion test.

## 2. softphone-core: per-account/per-call state

- [x] 2.1 `Engine`/`Phone`: multi-account maps, id-tagged verbs, `PhoneEvent`
      gains ids, per-account presence/forwarding/retry records where main
      holds them on the phone. Confirm the product decisions flagged in
      design.md if not settleable from the specs. Verify: two-account
      lifecycle tests (port from parked `cc3e005`/`25e0a26`).
- [x] 2.2 Persistence: `enabled_accounts` vec + one-way old-file upgrade,
      no dual-write. Verify: old JSON loads as vec-of-one; set-union
      semantics; disable-last clears.
- [x] 2.3 History DB: idempotent `account_address` column. Verify: legacy
      open + reopen + new rows tagged.

## 3. softphone-ffi + host

- [x] 3.1 `dto.rs`: plural snapshot, id-addressed verbs, events with ids —
      final shape, no legacy fields. Verify: snapshot serde tests; boundary
      two-account test in `handle.rs`.
- [x] 3.2 Contract header synced in the same commit.
- [x] 3.3 Tauri host: spawn registers all enabled; notifications from the
      plural shape. Verify: `cargo test --manifest-path app/src-tauri/Cargo.toml`.

## 4. Shells

- [x] 4.1 TS shell on main's current TS. Verify: `cd app && npm run build`.
- [x] 4.2 Swift Shared/Mac (DTOs, preferences, windows) on the renamed
      targets. Verify on macOS: `swift build`, `swift test`, xcodebuild;
      on Linux: `gen-xcodeproj.py --check` and say the Swift compile was
      not verified.
- [ ] 4.3 Confirm the tray/presence/forwarding-per-account product
      decisions from design.md with the developer.

## 5. Verification

- [x] 5.1 Rust gates green (`cargo test && cargo clippy --workspace
      --all-targets && cargo fmt --check`, `cargo machete`).
      Recorded 2026-12-05 on Linux: test, clippy and fmt green. `cargo
      machete` is not installed on this host, so that one check was not
      run.
- [x] 5.2 Two-line Asterisk integration test runs green (port
      `two_lines_concurrent_calls_and_history`); recorded here.
      Recorded 2026-12-05: green against Asterisk 23.5.0 in Docker
      (`andrius/asterisk:latest`, host 192.168.1.20) with one far-end CLI
      phone per line (1003/1004). The run found and fixed a real bug:
      `exec_add` registered the UA before inserting it into the
      attribution maps, so the first REGISTERING event was dropped as
      unattributed; pinned by `the_first_registering_event_is_attributed`.
- [ ] 5.3 Specs applied and change archived.

## 6. Review fixes

- [x] 6.1 Account removal emits `CallClosed` for its live calls (before
      `ua_destroy`, which flushes them without events) and stops an
      unregistered/failed client synchronously, so disabling a line no longer
      leaves a stuck call or corrupts the allocator during an in-flight
      REGISTER. Verify: `cargo test -p baresip-sys --test account_removal`.
- [x] 6.2 `Phone::register_account` is an upsert on the AOR: an unchanged save
      is a no-op and a changed one replaces the old handle, so Settings,
      codec and forwarding saves stop stacking a second UA. Verify:
      `re_saving_an_account_keeps_one_registration`.
- [x] 6.3 A closed call stays in exactly one snapshot as `ended` (reason and
      missed alert), while the live maps drop it immediately. Shell
      `currentCall` prefers a live call so the row cannot hide another line.
      Verify: core ended-snapshot test and the host owner-loop test.
- [x] 6.4 Tauri missed alerts are per ended call id and name the caller the
      incoming call resolved; the call journal tracks each live call by id.
      Verify: `two_missed_calls_alert_with_their_own_callers`.
- [x] 6.5 FFI history rows carry `accountAddress` (Swift's field was always
      nil without it). Verify: `history_and_contacts_crud`.
- [x] 6.6 Remove the dead `adopt_enabled_account` legacy path and stale
      phase comments. Verify: `cargo test --workspace`.
- [x] 6.7 Legacy migration reuses exactly one matching AOR's UUID without
      overwriting its newer settings or enabled state, refuses ambiguous
      duplicates and cross-server username conflicts, and rolls back a failed
      new write/enable while leaving `account.json` for retry. Verify: the six
      `migrate_legacy_account` tests, including reuse-preservation, conflict
      and rollback cases proven red against the old migration.
- [x] 6.8 Tauri account IPC uses stable UUIDs for list/save/delete/enable and
      never writes legacy `account.json`; Settings lists every stored row,
      supports add/edit/enable/delete, persists the explicit outgoing line,
      and keeps form input across registration updates. Verify: host CRUD
      tests, Rust↔TS DTO boundary test, and 168 frontend tests.
- [x] 6.9 Duplicate AOR rows cannot unregister a UA needed by another enabled
      row or delete/rename away a shared password; a disabled row never
      borrows another row's live handle. Verify:
      `a_disabled_duplicate_does_not_borrow_the_enabled_aor_handle`,
      `renaming_one_duplicate_keeps_the_shared_password`, and
      `delete_account_at_keeps_a_password_shared_by_another_account`.
- [x] 6.10 Disabling unregisters from the stored AOR even when the password is
      missing. Verify: `disabling_unregisters_even_when_the_password_is_missing`
      failed before the fix and passes after it.
- [x] 6.11 Independent-review fixes: core refuses cross-server username
      credential clobber; failed creates roll back so retry registers; unit
      tests cannot delete real OS-keyring entries; abandoning Add preserves the
      outgoing selection. Verify:
      `save_account_at_rejects_a_cross_server_username_credential_clobber`,
      `save_rejects_a_cross_server_username_credential_clobber`, and
      `a_failed_create_rolls_back_and_retry_registers` failed before their
      fixes and pass after them; host suite 63/63 and frontend 168/168.
- [x] 6.12 Tauri refuses duplicate-AOR saves and enables before they can re-key
      or tear down another row's live UA; migration refuses the analogous
      cross-server credential conflict; form errors use localized `errText`.
      Verify: `save_refuses_a_duplicate_aor_without_touching_the_live_account`,
      `enabling_a_duplicate_aor_is_refused`, and
      `migrate_legacy_account_refuses_a_cross_server_username_conflict` failed
      before their fixes and pass after them.
- [x] 6.13 Tauri startup assigns one owner per AOR in enabled-set order, skips
      later duplicates with a visible conflict, and refuses owner handoff
      during disable/delete/AOR-move. Snapshot merge prefers the owned handle
      and reattaches non-duplicates by AOR after a retry. Verify: `startup_keeps_the_first_enabled_aor_and_marks_later_duplicates`
      and the three `canonical_duplicate` tests failed before their fixes and
      pass after them; the frontend duplicate-merge test failed against the
      old address-based merge. Host 63/63, frontend 168/168.
- [x] 6.14 Registration retries reattach fresh engine handles without letting
      duplicate rows borrow them; the handoff guard fires only for the canonical
      owner, not middle rows in a 3+ chain. Verify: the frontend retry test and
      `a_middle_duplicate_can_be_disabled_before_the_last_one` failed before
      their fixes and pass after them.
