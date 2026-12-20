# Softphone

Free, open-source SIP softphone. One Rust core, native shells per platform.

## Working relationship

- The user drives: they set tempo and direction. Advise and write code with them.
- Simplest method wins — shortest path to target. Reuse what is here before adding, stdlib and native first, question whether the thing needs to exist at all.
- Work test-first: red, green, refactor.
- Bug fix ships with a failing-before/passing-after test.
- Scope: unrelated fix = separate commit; refactor in its own commit. Each commit is green independently.
- Perf change ships numbers before/after.
- Behaviour change updates `openspec/specs/` together, plus a CHANGELOG entry or `NONE`.

## Spec-driven development

All planning lives under `openspec/` — proposals, specs, design, tasks.

- `openspec/specs/` — capability specs. Source of truth for what is built.
- `openspec/changes/` — in-flight changes, with `archive/` holding rationale for past decisions.
- `openspec/config.yaml` — per-artifact rules and operational guidance.

### Superpowers

[obra/superpowers](https://github.com/obra/superpowers) supplies execution rituals on top of OpenSpec: brainstorm before proposing, debug before fixing, verify before claiming done.

Source of truth: `~/.config/opencode/superpowers/skills/`. Which skill runs which stage, and the override that keeps plans in `openspec/changes/<name>/` (never `docs/superpowers/`): see repo-local skill docs once installed.

## Where behaviour is specified

- [AGENTS.md](AGENTS.md) — the working contract: layout, invariants, hard rules, checks. **Canonical body; this file points there.**
- [openspec/specs/](openspec/specs/) — capability specs
- [openspec/changes/](openspec/changes/) — in-flight changes
- [docs/](docs/) — architecture and development docs

## Style

Comments carry the reason behind the code and the failure that motivated it. Explain *why*, not *what*. Prose written to files stays normal English.
