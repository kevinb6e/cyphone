# Development setup

## Prerequisites (all platforms)

- Rust stable via [rustup](https://rustup.rs/)
- CMake ≥ 3.16, `curl`, `tar` (baresip is built from pinned source tarballs)

### macOS

```sh
brew install openssl@3
xcode-select --install          # clang for the C build
```

For the native app you also need **full Xcode** (not just Command Line
Tools) at `/Applications/Xcode.app`. If `xcode-select -p` points at the
CLT, prefix CLI commands with:

```sh
export DEVELOPER_DIR=/Applications/Xcode.app/Contents/Developer
```

### Linux (core + Tauri shell)

```sh
# Debian/Ubuntu
sudo apt install build-essential cmake curl libssl-dev \
  libwebkit2gtk-4.1-dev libayatana-appindicator3-dev librsvg2-dev  # Tauri deps
```

### Windows (core + Tauri shell)

> **Status: not yet building.** These are the prerequisites a Windows port
> will need, but `cargo build` fails on Windows today:
> `crates/baresip-sys/build.rs` assumes a Unix toolchain (`.a` archive names,
> `curl`/`tar` shell-outs, Unix OpenSSL library names). Tracked as the M6
> Windows port; do not expect the steps below to produce a working build yet.

Install Rust via rustup, CMake, and the
[Microsoft C++ Build Tools](https://visualstudio.microsoft.com/visual-cpp-build-tools/).
Tauri additionally needs WebView2 (present on Windows 10 1803+ / 11).

## Rust core

```sh
cargo build          # first build downloads + compiles baresip — minutes
cargo test
```

Required checks before every commit:

```sh
cargo test && cargo clippy --workspace --all-targets && cargo fmt --check
```

Frontend checks live in `app/` (`npm run lint`, `npm run typecheck`,
`npm test`) and run under `task app`. `npm run check:widths` is manual only:
it needs a headless Chrome and `APP_URL=http://localhost:5199/` serving
`app/dist`, so it is not part of the gate.

### Headless CLI (smoke-test against a real SIP server)

```sh
cp .env.example .env   # fill in SOFTPHONE_SIP_SERVER / _USERNAME / _PASSWORD
set -a && source .env && set +a
cargo run -p softphone-cli
```

`.env` is gitignored — never commit credentials.

## macOS native app

Two build systems share the same sources; both must stay green:

```sh
cd apple
./scripts/build-rust.sh          # stages target/debug/libsoftphone_ffi.a
swift build && swift test        # SwiftPM path (needs DEVELOPER_DIR if CLT)

python3 scripts/gen-xcodeproj.py # regenerate after project-structure changes
xcodebuild -project Softphone.xcodeproj -scheme SoftphoneMac build
xcodebuild -project Softphone.xcodeproj -scheme SoftphoneMac test
```

Or `open apple/Softphone.xcodeproj` and press ⌘R. Details:
[apple/docs/XCODE.md](../apple/docs/XCODE.md).

Adding a `.swift` file needs **no project changes** — synchronized folder
groups pick it up in both build systems. Source files use
`#if canImport(SoftphoneCore)` around module imports because SwiftPM builds
two modules while the xcodeproj builds one (`Softphone`).

## Tauri desktop app

```sh
cd app
npm ci
npm run tauri dev      # develop
npm run tauri build    # installers for the host platform (Windows not yet building)
```

The shell links `softphone-core` directly (no FFI). Frontend is plain
TypeScript + Vite. For where binaries and installers land, the
custom-protocol packaging rule, version bumping and install/verify steps,
see [build-and-packaging.md](build-and-packaging.md).

### Unproven surfaces are switched off

Call transfer, call forwarding, contact presence and message-waiting are
built, specced and tested — against a stand-in peer, never against a real
PBX — so no shipped build enables them. Two halves, one decision:

- **Core** (`crates/softphone-core/src/features.rs`): the `unproven` cargo
  feature. Off means no REFER, forwarding rules never reach the account, no
  presence SUBSCRIBE, and baresip's `mwi` module is not loaded at all, so the
  server sees none of it. `Phone::transfer*` refuse with a plain error.
- **Frontend** (`app/src/features.ts`): `VITE_SHOW_UNTESTED=1` keeps the
  controls on screen; without it the shell removes them before the first
  paint.

Turn both on together while testing, or the controls are there and the core
refuses them:

```sh
cargo test -p softphone-core -p softphone-ffi -p softphone-cli -p softphone \
  --features unproven
VITE_SHOW_UNTESTED=1 npm run tauri dev
```

The tests for those four features are gated on the same cargo feature, so a
default `cargo test` neither runs nor silently skips them — it does not
build them at all. Remove both gates once the Asterisk scenarios in
`crates/softphone-cli/tests` pass (`cargo test --features unproven --
--ignored`) and a live PBX run has been walked through.

## Configuration and data

Both apps store config/history/contacts in the per-user data directory
(`~/Library/Application Support/softphone` on macOS, platform equivalent
elsewhere). History and contacts are SQLite. Account and credential I/O runs
on the phone owner thread: through the C ABI in the Swift app and directly
through `softphone-core` in Tauri. Alongside legacy save/delete, the FFI
exposes id-addressed list, save, delete and enable operations; enabled account
IDs live in `settings.json` and stored rows under `accounts/`. Disable resolves
the stored AOR and sibling rows before writing enabled state. An unreadable row
returns an error without a partial disable — `error.accountUnreadable` on the
Tauri path, a plain string on the FFI/C-ABI path; a retry still
unregisters a live UA when an earlier attempt already changed the setting.

The Tauri top bar and Settings share one persisted outgoing UUID
(`cyphone.account.selected` in localStorage): with more than one stored line
the top-right account circle opens the menu that switches it, and with one
line no picker is shown at all. Snapshots refresh the engine
handle paired with that stable UUID, and calling reads the latest handle, so a
registration retry does not change the user's choice. Add-account scrolls its
form into view and focuses the server field without replacing that choice;
the draft edits the form only, so the selected line stays live in the header
and dialer until a save commits, and Cancel abandons the draft. Settings
rows only select a line (checkmark on the outgoing one); the enable switch
and delete action live in the selected account's editor, with display name,
transport and NAT/STUN under an "Avancé" disclosure.

Generic controls are Web Awesome web components (adopted screen by screen):
the WA default theme with the bright palette (`wa-palette-bright` on
`<html>`) owns colours, radii and shadows, and `tokens.css` aliases WA
semantic variables under the app's short token names; `wa-dark` is toggled
from `prefers-color-scheme`. Only the type scale is bridged (14px reading
size). Domain pieces stay hand-rolled — keypad geometry, list rows, chips'
layout, tab bar structure — and restyle through those same WA tokens. Final
bundle after the full adoption: JS 97.06 kB gzip, CSS 10.91 kB gzip, versus
19.93/4.35 kB for the vanilla shell; the runtime is paid once, later screens
were nearly free.

Every screen then took an Apple-style pass (grouped sections with external
headers and footers, label-left/control-right rows, 40px+ targets, generous
insets): the dialer fills its height so Appeler never scrolls away, history
groups by day into cards, contacts group favourites then by letter, codec
order saves itself on reorder, and the account editor folds to its title
row. Four parallel subagent audits (dialer/shell, history/journal,
contacts, call screens) produced the change lists this pass implements.

The shell still has one call screen: simultaneous calls keep independent
core/FFI/Tauri controls, and the screen shows the focused call — set when a
call is placed or answered, or when one rings in while nothing is focused —
retained until its row leaves the snapshot. With nothing focused, the first
live call is adopted instead. There is no multi-call picker yet.

Automatic network retry checks `account_busy` before rebuilding a SIP UA. A
busy line keeps its UA and call IDs in `Failed(Unreachable)` and the
registration machine rearms its retry due time by `RETRY_BASE`; the idle line
retries on the next due tick. Explicit disable, delete, and account-edit
operations are not deferred.

## Task runner

Common workflows are in `Taskfile.yml` ([go-task](https://taskfile.dev),
`brew install go-task`). `task` lists all tasks; `task check` runs the
full gate (Rust + shell frontend + Apple) in one command. `task apple:rust` caches
the FFI staticlib build by source checksum, so unchanged Rust skips the
baresip recompile.
