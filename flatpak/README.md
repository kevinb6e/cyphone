# Flatpak

`io.github.kevinb6e.Cyphone.yml` is the manifest Flathub would build. Everything the
manifest installs lives here or in `docs/screenshots/`.

| File | Role |
|---|---|
| `io.github.kevinb6e.Cyphone.yml` | The manifest: runtime, permissions, sources, install commands |
| `io.github.kevinb6e.Cyphone.metainfo.xml` | AppStream metadata, including the two screenshots |
| `io.github.kevinb6e.Cyphone.desktop` | Desktop entry |
| `icons/hicolor/{256,512}x*/apps/` | Icons, named after the app id |
| `cargo-sources.json` | Vendored crates, generated from `Cargo.lock` |
| `node-sources.json` | npm tarballs, generated from `app/package-lock.json` |

## Build it locally

```sh
flatpak install flathub org.gnome.Sdk//49 org.gnome.Platform//49 \
  org.freedesktop.Sdk.Extension.rust-stable org.freedesktop.Sdk.Extension.node20
flatpak install flathub org.flatpak.Builder        # provides flatpak-builder

flatpak run org.flatpak.Builder --user --install --force-clean \
  --repo=repo build-dir flatpak/io.github.kevinb6e.Cyphone.yml
flatpak run io.github.kevinb6e.Cyphone
```

The source entry names the release tag (`tag: v0.1.0`). Until that tag exists,
swap it for a `branch:` locally, or the build stops at checkout. The release
checklist in [docs/release.md](../docs/release.md) keeps the tag in sync.

## Regenerate the source lists

Both are generated, never hand-edited. Run them whenever a lock file changes:

```sh
python3 flatpak-cargo-generator.py Cargo.lock -o flatpak/cargo-sources.json
flatpak-node-generator npm app/package-lock.json -o flatpak/node-sources.json
```

`flatpak-cargo-generator.py` comes from
[flatpak-builder-tools](https://github.com/flatpak/flatpak-builder-tools);
`flatpak-node-generator` is `pipx install ./node` in that repository.

## Screenshots

`docs/screenshots/phone-shell.png` and `call-screen.png` were captured from the
built frontend at 400×760, 2× scale: `npm run build` in `app/`, serve `dist/`,
open it in a headless browser at that size, and capture. Re-do them when the
shell changes enough to date the picture.

## How the build differs from a developer build

- baresip and libre come from the two archives the manifest declares, not from
  GitHub. `build.rs` reads `LIBRE_SRC_DIR`/`BARESIP_SRC_DIR` and refuses a
  directory that does not name the pinned version.
- Crates come from `cargo/vendor`, through a `.cargo/config.toml` the build
  writes. `npm ci --offline` reads the npm cache the sources fill.
- `cargo build`, not `tauri build`: there is no bundler step to unpack, the
  install is a list of `install -D` commands. The build passes
  `--features tauri/custom-protocol`, which `tauri build` normally adds: without
  it the `tauri` crate compiles in `dev` mode and the webview opens
  `build.devUrl` (`http://localhost:1420`) instead of the embedded frontend, so
  the installed app fails with "Could not connect to localhost" when no dev
  server is running.
- `finish-args` set `BARESIP_SHARE_DIR` and `APP_RESOURCE_DIR` to
  `/app/share/softphone`, which holds `ring.wav` for both baresip's menu module
  and the shell's ringtone.

## Submitting to Flathub

1. Tag the release per [docs/release.md](../docs/release.md) — tag, changelog
   entry, `task app:package`, and set the manifest's `tag:` to the new tag.
2. Fork `flathub/flathub`, check out `new-pr`, and create a branch.
3. Make a directory named `io.github.kevinb6e.Cyphone/` and put in it: the manifest,
   `cargo-sources.json`, `node-sources.json`, and a `flatpak/` directory holding
   the metainfo, the desktop entry, and the icons — the manifest's install paths
   keep their `flatpak/` prefix, so no edits are needed.
4. Add a `flathub.json` only if something must be excluded; nothing here does.
5. Open the pull request against `new-pr`. A reviewer will build it and comment.

Flathub rebuilds on every release. Bump `runtime-version` when GNOME drops the
one in use; the two `.json` source lists are regenerated in the same commit.

## What the sandbox cannot do

- **Global hotkeys.** X11 grabs and raw Wayland listeners are both unavailable
  inside the sandbox. The portal's `GlobalShortcuts` interface is the supported
  path and is not wired up.
- **Launch at login.** There is no Flatpak equivalent of dropping a file in
  `~/.config/autostart`; `org.freedesktop.portal.Background` is the direction,
  also not wired up.
- **Tray** works only where a StatusNotifier watcher exists, and only because
  the manifest asks for `org.kde.StatusNotifierWatcher`.

These are the same three features in the desktop shell spec that depend on host
integration; a Flatpak build is where that shows up.
