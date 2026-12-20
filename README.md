# Cyphone

A free SIP softphone: one Rust core, thin native shells on top.

[![License: GPL-3.0-only](https://img.shields.io/badge/license-GPL--3.0--only-blue)](LICENSE)
[![Status: alpha](https://img.shields.io/badge/status-alpha-orange)](#status)

## Status

Alpha. The macOS app registers a SIP account, places and answers calls, and
keeps call history. The Tauri shell shares the same core and builds for
macOS and Linux; the Windows build does not compile yet (the baresip C build
in `crates/baresip-sys/build.rs` still assumes a Unix toolchain). No release
has been run against a SIP server yet. iOS and Android are planned on the
same core.

## Features

### Calls

- Register and enable a SIP account over UDP, TCP, or TLS
- Place, answer, reject, mute, hold, and send DTMF on calls
- Reorder audio codecs and choose audio devices in Settings
- Keep call history and contacts with favourites in SQLite
- Show a diagnostic journal of failures for support

### Desktop

- Tray icon that shows registration and call state
- `sip:` and `tel:` links open the app from a browser
- Notifications for incoming and missed calls
- French and English interface

## Requirements

| Component | Requirement |
|---|---|
| All components | Rust stable from [rustup](https://rustup.rs/), CMake 3.16 or newer, `curl`, `tar` |
| macOS app | Full Xcode, `brew install openssl@3` |
| Tauri shell | Linux: WebKitGTK 4.1 and libayatana-appindicator. Windows: WebView2 and the MSVC build tools (not yet sufficient — the Windows build does not compile, see Status) |

Install commands for each platform are in
[docs/development.md](docs/development.md#prerequisites-all-platforms).

## Build and test

```sh
cargo build     # the first build downloads and compiles baresip. Takes minutes.
cargo test
```

`cargo test` covers the core, the FFI, and the shell's Rust side. The shell's
frontend has its own gate:

```sh
cd app && npm ci && npm run lint && npm run typecheck && npm test
```

Install [go-task](https://taskfile.dev) to run the Rust, Apple, and shell
checks with one command:

```sh
task check
```

The Apple checks (`task apple`) need a macOS host with Xcode. On Linux, check
the Xcode project without building it:

```sh
python3 apple/scripts/gen-xcodeproj.py --check
```

## Run

### macOS app

```sh
cd apple
./scripts/build-rust.sh     # stages the FFI static library for SwiftPM
swift build
open Softphone.xcodeproj    # then press Cmd-R
```

Both build systems share the same sources. A new `.swift` file needs no
project edit, because the project uses synchronized folder groups. The
details are in [apple/docs/XCODE.md](apple/docs/XCODE.md).

### Tauri shell

```sh
cd app
npm ci
npm run tauri dev           # develop
npm run tauri build         # installers for the host platform
```

Installers land in `app/src-tauri/target/release/bundle/` (deb + AppImage on
Linux). Never package a plain `cargo build --release` binary: without the
tauri `custom-protocol` feature the installed app fails with "Connection
refused". Artifact paths, version bumping, and install/verify steps:
[docs/build-and-packaging.md](docs/build-and-packaging.md).

### Headless CLI

```sh
cp .env.example .env        # fill in SOFTPHONE_SIP_SERVER / _USERNAME / _PASSWORD
set -a && source .env && set +a
cargo run -p softphone-cli
```

`.env` is gitignored. Never commit real credentials.

## Test a call against Asterisk

The opt-in integration test drives two accounts through Asterisk in Docker:
registration, call setup, audio, and hangup. It needs Docker and a routable
host address, because loopback does not work for baresip.

```sh
SOFTPHONE_IT_ASTERISK_IMAGE=<registry>/asterisk:latest \
SOFTPHONE_IT_HOST_IP=$(ipconfig getifaddr en0) \
cargo test -p softphone-cli --test asterisk_lifecycle -- --ignored --nocapture
```

Without the two environment variables the test reports a skip.

## How it fits together

```text
shells    apple/          SwiftUI app, calls the core over the C ABI
          app/            Tauri 2 + TypeScript, links the core crate directly
          softphone-cli   headless reference client, calls the core directly
core      softphone-core  engine trait, event loop, SQLite history and contacts
          baresip-sys     builds and binds baresip from pinned sources
media     baresip, libre  SIP signalling, RTP, codecs, audio drivers (C)
```

`softphone-core` holds the domain, the event loop, and SQLite persistence.
`baresip-sys` builds and binds baresip and holds all `unsafe`, except the
pointer handling in the C ABI layer. Shells stay thin and platform specific.
[docs/architecture.md](docs/architecture.md) describes the layers, the FFI
contract, and what iOS and Android need.

## Documentation

| Document | Covers |
|---|---|
| [docs/architecture.md](docs/architecture.md) | Layers, FFI contract, portability |
| [docs/development.md](docs/development.md) | Setup, build, and test per component |
| [docs/build-and-packaging.md](docs/build-and-packaging.md) | Binary and installer outputs, packaging rules, version bumping |
| [docs/release.md](docs/release.md) | Release checklist (tag, changelog, artifacts, Flatpak) |
| [apple/docs/XCODE.md](apple/docs/XCODE.md) | The generated Xcode project |
| [CONTRIBUTING.md](CONTRIBUTING.md) | Workflow, TDD, required checks |
| [AGENTS.md](AGENTS.md) | Working rules for contributors and coding agents |
| [openspec/](openspec/) | Capability specs and change proposals |

## Contributing

Read [CONTRIBUTING.md](CONTRIBUTING.md) before you open a change. File bugs
and feature requests in the [issue tracker](https://github.com/kevinb6e/softphone/issues).
Use conventional commits. New behavior starts from a failing test.

## License

GPL-3.0-only. See [LICENSE](LICENSE). Contributions follow the
[Contributor Covenant](CODE_OF_CONDUCT.md).
