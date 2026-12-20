# Contributing

## Ground rules

- **Simple, explicit code over clever code.** The maintainer is a Rust
  beginner; avoid fancy generics and macros when plain code works.
- **All `unsafe` lives in `baresip-sys`.** The only exception is the pointer
  handling behind `handle_ref` / `softphone_destroy` in `softphone-ffi` (see
  AGENTS.md). The crate is ~3.8k lines, too big to review wholesale — review
  its `unsafe` blocks (~80, mostly in `runtime.rs`) instead.
- **Conventional commits** (`feat:`, `fix:`, `docs:`, …).
- See [AGENTS.md](AGENTS.md) for the layout, ownership map, and hard rules
  (FFI contract, generated xcodeproj).

## Workflow (TDD, per task)

1. **RED:** write the failing test, run `cargo test`, confirm it fails for
   the right reason.
2. **GREEN:** minimal code to pass.
3. **REFACTOR:** clean up while green.

Before marking any task done, all of these must be clean:

```sh
# Rust core (from repo root)
cargo test && cargo clippy --workspace --all-targets && cargo fmt --check

# macOS app (from apple/)
./scripts/build-rust.sh && swift build && swift test
python3 scripts/gen-xcodeproj.py --check
```

Prefix Swift/xcodebuild commands with
`DEVELOPER_DIR=/Applications/Xcode.app/Contents/Developer` if `xcode-select`
points at the Command Line Tools. See
[docs/development.md](docs/development.md) for full setup.

## Planning

Non-trivial work goes through OpenSpec first
(`openspec/changes/<name>/`): proposal → specs → design → tasks.
Code follows the tasks, in order.

## Questions

Open an issue. Be kind — see [CODE_OF_CONDUCT.md](CODE_OF_CONDUCT.md).
