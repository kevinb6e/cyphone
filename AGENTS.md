# Agent guide

Context for coding agents (and humans in a hurry). See README.md for the
overview; this file is the working contract.

## Layout

- `crates/` — Rust workspace: `softphone-core` (domain, no unsafe),
  `softphone-ffi` (C ABI), `baresip-sys` (only unsafe, builds baresip),
  `softphone-cli` (headless reference client)
- `apple/` — macOS SwiftUI app. `Package.swift` and the generated
  `Softphone.xcodeproj` share sources; both must build
- `app/` — Tauri 2 desktop shell (TypeScript frontend, links core directly)
- `openspec/` — planning artifacts; `docs/` — architecture/development docs

## Working relationship

- The developer drives: they set tempo and direction. Advise and write code
  with them, not autonomously.
- On request ("ELI8"), explain at ELI8 level: short sentences, one concrete
  analogy, no unexplained jargon, then the single technical takeaway.
- Simplest method wins. Reuse what is here before adding, stdlib and
  platform first, and question whether the thing needs to exist at all.
- TDD per CONTRIBUTING.md: failing test first, watch it fail for the right
  reason, minimal code to green.
- Scope: unrelated fix = separate PR; refactor in its own commit; each
  commit green on its own (`cargo test` plus the checks below).
- A perf change ships numbers before/after (timings, counts); no hot-path
  claim without them.
- A behaviour change updates `openspec/specs/` and the docs together, plus a
  CHANGELOG entry or `NONE` if nothing user-facing changed.
- Behaviour crossing a boundary gets a test at that boundary (FFI
  round-trip, Tauri command, engine integration), not only a unit test of
  the inner function.
- No new dependency without checking what the workspace already pins.
- Comments carry the reason behind the code and the failure that motivated
  it, not a description of what the code shows. Keep the reason short; long
  rationale belongs in `openspec/`.

## Ownership (multi-agent)

- `apple/Sources/SoftphoneMac/**` — UI agent's territory. Others: import
  shields and review fixes only, coordinate in COORDINATION.md first
- `crates/**`, `apple/scripts/**`, `apple/Package.swift` — core/tooling agent
- Shared files (`ContentView.swift`, `SoftphoneMacApp.swift`): announce in
  COORDINATION.md before editing

## Hard rules

- All `unsafe` stays in `baresip-sys`, with one exception: the C ABI layer in
  `softphone-ffi` may hold `unsafe` for pointer conversion, and only behind
  its single `handle_ref` helper (plus the ownership transfer in
  `softphone_destroy`). No other crate may contain `unsafe`.
- FFI contract = three files in sync:
  `crates/softphone-ffi/src/lib.rs` ↔
  `apple/Sources/SoftphoneFFI/include/softphone_ffi.h` ↔ `module.modulemap`.
- Never hand-edit `apple/Softphone.xcodeproj/` — edit
  `apple/scripts/gen-xcodeproj.py`, regenerate, and keep
  `python3 scripts/gen-xcodeproj.py --check` green.
- `Info.plist` `CFBundleExecutable` must equal `PRODUCT_NAME` (currently
  `Softphone`) or codesign fails on launch.
- New Swift sources: wrap `import SoftphoneCore` in `#if canImport(...)`.

## Checks (all must pass before claiming done)

```sh
cargo test && cargo clippy --workspace --all-targets && cargo fmt --check
cargo machete
cd app && npm run lint && npm run typecheck && npm test
cd apple && ./scripts/build-rust.sh && swift build
DEVELOPER_DIR=/Applications/Xcode.app/Contents/Developer swift test
DEVELOPER_DIR=/Applications/Xcode.app/Contents/Developer \
  xcodebuild -project apple/Softphone.xcodeproj -scheme SoftphoneMac \
  -configuration Debug build
```

(`DEVELOPER_DIR` only needed while `xcode-select` points at Command Line
Tools. The Apple checks need a macOS host; on Linux, run
`python3 apple/scripts/gen-xcodeproj.py --check` instead and say the Swift
compile was not verified.) Conventional commits; TDD per CONTRIBUTING.md.

## Issue tracker

Gitea is the tracker, not GitHub. Drive it with the `tea` CLI; run from the
repo root and it infers the instance and repository from the remote.

- Read: `tea issues list --state all`, `tea issues <index>`.
- File: `tea issues create -t … -d …`, or `--description-file -` to pipe
  the body.
- Write: `tea issues edit <index>`, `tea issues close <index>`, `tea comments`.
- Planning: `tea labels`, `tea milestones`.
- An issue is the unit of work: branch from it, and close it from the PR
  body with `Fixes #N`.

## Where behaviour is specified

- `openspec/specs/` — the capability specs. Source of truth for what is built.
- `openspec/changes/` — in-flight changes, with `archive/` holding the
  rationale for past decisions.
- `docs/` — architecture and development docs.

## Changelog

`CHANGELOG.md` follows the Prometheus changelog style
(<https://github.com/prometheus/prometheus/blob/main/CHANGELOG.md>): one
line per entry, `- [TAG] Component: sentence. #PR`, under a
`## <version> / <date>` heading. Every behaviour change lands its entry with
the change, or `NONE` if nothing user-facing changed.

## Style

Chat responses default to caveman **full** mode: no filler, no hedging,
fragments OK, shortest accurate phrasing. Canonical body:
`.claude/skills/caveman/SKILL.md`; switch per-session with
`/caveman lite|full|ultra|off`. Prose written *to files* (comments, docs,
commits) stays normal English — compression applies to chat only.

Caveman is a voice, not broken grammar. It drops filler, articles and
ceremony, and never a negation, a number, a unit, a path or an error string.
Four surfaces drop caveman even mid-session, because a misread costs more
than the tokens saved: a security warning, a confirmation of an irreversible
action, a step order a fragment could scramble, and any question the user
answers. Anything another person reads stays normal English — a commit body,
an issue or PR body, a comment, a doc.

## Agent skills

Skills live in `.agents/skills/` and are symlinked into `.claude/skills/`, so the two paths are one set of files. Each skill's `SKILL.md` is its canonical body.

Install or update one with `caveman tools skills install <name>`, which writes `.claude/skills/<name>/SKILL.md` for Claude Code or `~/.codex/skills/<name>/SKILL.md` for Codex. The vendored tree is committed here, so a reinstall overwrites local edits to it.

The caveman suite (`caveman`, `caveman-commit`, `caveman-review`, `caveman-compress`, ...) compresses agent output on request; each skill's own `SKILL.md` carries its usage, and those files are the source of truth over anything restated elsewhere. `caveman learn` is consent-gated: it proposes each config edit and applies it only on a per-edit yes, and `caveman learn apply` itself stays read-only.

Superpowers (`superpowers-*`) supplies execution rituals on top of OpenSpec, which stays the spec authority: brainstorm before proposing, debug before fixing, verify before claiming done. Which skill runs which stage, the override that keeps plans in `openspec/changes/<name>/` (never `docs/superpowers/`), and the ceremony worth skipping: `docs/openspec-superpowers.md`. Source of truth for the skills is `~/.config/opencode/superpowers/skills/` (git repo — update with `git pull`; upstream is `obra/superpowers`, the Jesse Vincent repo whose skills this install tracks); repo-local links are gitignored shims, reinstall command lives in `.gitignore`.
