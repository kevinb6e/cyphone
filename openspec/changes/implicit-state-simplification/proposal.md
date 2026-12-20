# Proposal

## Why

Retroactive planning record for the implicit-state simplification campaign
(tickets #38–#49). The work was planned as individual Gitea tickets and
implemented before this OpenSpec change existed; this record gathers them in
one place so the reasoning and the ticket map survive outside the tracker.

The campaign's theme: state that existed only implicitly — side markers on
the facade, shadow bookkeeping in the host reconstructing facts from
snapshots, parallel load flags next to list data, an AOR election repeated
in every shell — became explicit, single-owner state: machine fields, facts
carried on the events that report them, one typed load state per list, and
merged account rows built once in the core.

## What Changes

- **Core state machines own more lifecycle** (#38, #39, #42, #43): the dead
  adapter account map is deleted and the register outcome named; `Phone`
  side-markers are explicit; the registration retry timer and busy-line
  deferral are transitions of the account machine; consultation and
  redirect are machine states rather than reconstructed flags.
- **Events carry their facts** (#40, #41): call-end facts (end reason,
  direction, connected, core-recorded start and duration) ride the ended
  event, and the Tauri host consumes them, deleting the shadow maps that
  reconstructed direction, connection and refusals by diffing snapshots.
- **Merged account rows are built in the core** (#44, #45): stored settings,
  enabled state, duplicate-AOR conflicts and live registration merge into
  rows once (`Tracked`, `DuplicateOf`, `Disabled`), so the AOR ownership
  election lives in exactly one place. Both shells consume the merged shape
  and the app's form target is an enum.
- **The UI holds explicit focus and load state** (#46, #47, #48): the call
  screen shows an explicitly focused call instead of the newest live one,
  with timer, diagnostics and transfer state keyed by call id; history,
  journal, contacts and the account form each hold one `RemoteData` load
  state (loading, failed, ready) instead of data plus a parallel flag.
- **The Swift overlay derives from the snapshot directly** (#49), with no
  shadow call record on the Apple side.

### Not in this change

No behaviour change beyond the focused-call retention and the list
loading/retry states recorded in the changelog. Retry cadence,
auth-vs-unreachable policy, journal/alert output and single-call behaviour
are unchanged.

## Implementation record

Implemented ticket by ticket on the integration branch
`refactor/implicit-state-simplification` (one implementer worktree per
ticket, merged in order), landing as PR #50 against `main`. See `tasks.md`
for the ticket map. Code-review fixes on the integration branch (refusal
journal dedupe, the `DeferRetry` due guard, the incoming-call id forwarded
to the window, the enabled-AOR check over merged rows, and keeping ready
lists on screen during a refresh) are recorded in the PR #50 review thread.
