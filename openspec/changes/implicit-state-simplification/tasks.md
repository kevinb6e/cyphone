# Tasks

Retroactive record: each ticket was implemented TDD-first on its own
worktree branch and merged into the integration branch
`refactor/implicit-state-simplification` (PR #50). Checked here at merge
time, after the fact.

- [x] #38 refactor(core): delete dead adapter account map, name the register outcome
- [x] #39 refactor(core): make Phone side-markers explicit
- [x] #40 feat(core): carry call-end facts on the ended event (expand)
- [x] #41 refactor(host): consume call-end facts, delete shadow bookkeeping (contract)
- [x] #42 refactor(core): registration retry timer inside the account machine
- [x] #43 refactor(core): consultation and redirect as machine states
- [x] #44 feat(core): build merged account list in core (expand)
- [x] #45 refactor(app): UI stops re-merging accounts; form target enum
- [x] #46 feat(app): explicit focused call in UI
- [x] #47 refactor(app): RemoteData load state for history and journal
- [x] #48 refactor(app): RemoteData load state for contacts and account form
- [x] #49 refactor(apple): derive call overlay directly from snapshot

## Integration-branch review fixes

- [x] Refusal-journal dedupe: the account machine announces a registration
      refusal once per outage (until Registered, explicit re-register, or a
      failure-kind change), so the host journals from the event with no
      carried set (ticket #41).
- [x] `DeferRetry` due guard in the account machine (no-op before due).
- [x] `mapRemoteData` deleted (no production callers); history/journal
      refresh via `loadRemoteData`, keeping ready data on screen in flight.
- [x] Incoming call id forwarded through the Tauri event to the window's
      focus handling; snapshot reconciliation kept as fallback.
- [x] Enabled-AOR check over the core's merged rows.
- [x] Docs, changelog and this record.
