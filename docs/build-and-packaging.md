# Build, binary and package generation

How source turns into a runnable binary and an installable package. The
release checklist itself lives in [release.md](release.md); prerequisites and
the dev-loop checks live in [development.md](development.md). This page is
the map between them.

## The three build targets

| Target | Build command | Output | Status |
|---|---|---|---|
| Rust core (`crates/`) | `cargo build [--release]` | rlibs + `softphone-cli` binary | Linux verified |
| Tauri shell (`app/`) | `npm run tauri build` (in `app/`) | `cyphone` binary + installers | Linux verified |
| Apple app (`apple/`) | `swift build` / `xcodebuild` | macOS app | Deferred (desktop-first) |

The Tauri shell links `softphone-core` directly as a Rust dependency — no
FFI, no separate core artifact to ship. Building the shell builds the core.

## Dev build vs release build

```sh
cd app
npm ci
npm run tauri dev      # Vite dev server + debug binary, hot reload
npm run tauri build    # production binary + installers
```

`tauri build` runs `npm run build` first (`beforeBuildCommand` in
`app/src-tauri/tauri.conf.json`): `tsc && vite build` emits the frontend to
`app/dist/`, which the binary embeds.

## The custom-protocol rule (the one gotcha)

**Never package a plain `cargo build --release` binary.** `tauri build`
compiles the shell with the tauri `custom-protocol` feature, which serves
the embedded frontend from a `tauri://` origin. A plain cargo binary lacks
it, so the webview falls back to `http://localhost:1420` and the installed
app dies with "Connection refused". If an installed build shows that error,
it was packaged wrong — rebuild with `npm run tauri build`.

## Where the artifacts land

All Tauri outputs go under `app/src-tauri/target/release/`:

```
app/src-tauri/target/release/
├── cyphone                     # the raw binary (not installable as-is)
└── bundle/
    ├── deb/cyphone_0.1.0_amd64.deb
    ├── appimage/cyphone_0.1.0_amd64.AppImage
    ├── rpm/ …                  # on Fedora hosts
    ├── msi/ …                  # on Windows hosts
    └── dmg/ …                  # on macOS hosts
```

`bundle.targets = "all"` in `tauri.conf.json` means each host produces the
formats it can: a Linux host makes deb + AppImage, not msi/dmg. Cross-format
packaging needs the matching host (or CI).

The deb installs to:

```
/usr/bin/cyphone                       # launcher binary
/usr/lib/Cyphone/res/ring.wav          # bundled resource
/usr/share/icons/hicolor/…             # icons
/usr/share/applications/…              # desktop entry
```

## Install and verify (Debian/Ubuntu)

```sh
sudo dpkg -i app/src-tauri/target/release/bundle/deb/cyphone_0.1.0_amd64.deb
dpkg -V cyphone        # no output = installed files match the package
which cyphone          # /usr/bin/cyphone
```

`dpkg -V` verifies every installed file against the package manifest — run
it after install to prove the deploy matched the build. Config and data live
in `~/.config/cyphone/`; back that directory up before testing a new build
over an existing install.

## Version bumping

A release version lives in three places; all must move together:

1. `app/src-tauri/Cargo.toml` — `version = "x.y.z"` (the binary's version)
2. `app/src-tauri/tauri.conf.json` — `"version": "x.y.z"` (the package version)
3. `flatpak/io.github.kevinb6e.Cyphone.yml` — `tag: vX.Y.Z` under the source

Plus the `CHANGELOG.md` heading (`## x.y.z / date`) per
[release.md](release.md). The deb/AppImage filenames embed the version, so a
stale `tauri.conf.json` produces a mislabeled package even when the binary is
correct.

## Flatpak

`flatpak/` carries the Flathub manifest. It builds **offline** from pinned
sources: `cargo-sources.json` and `node-sources.json` lock every crate and
npm tarball. Rules:

- `tag:` must name an existing git ref — push the tag before building the
  manifest as committed.
- Any `Cargo.lock` / `package-lock.json` change requires regenerating the
  corresponding `*-sources.json` (see `flatpak/README.md`).
- Local builds before a tag exists swap in a branch ref; `flatpak/README.md`
  has the procedure.

## Windows and macOS packages

Honest status on this Linux host: **not verified**. The Tauri config produces
msi (Windows) and dmg (macOS) on their respective hosts, but two known
blockers exist before Windows builds work end to end:

- `crates/baresip-sys/build.rs` assumes a Unix-like toolchain (pinned source
  tarballs, `curl`/`tar`, C compiler flags).
- No Windows host or CI runner has compiled the workspace yet.

Treat any Windows installer as untested until a Windows build runs green.
The macOS native app (`apple/`) is a separate Swift codebase, deferred under
the desktop-first decision; its build is documented in
[development.md](development.md#macos-native-app).

## Constrained disks

Full debug builds of the workspace peak near 40 GiB (baresip + Tauri + webkit
deps). On a tight disk:

```sh
CARGO_PROFILE_DEV_DEBUG=0 CARGO_INCREMENTAL=0 npm run tauri build
cargo clean        # reclaim target/ entirely when needed
```

Release builds are smaller than dev builds; `cargo clean` before a release
build is a valid way to fit one on disk.
