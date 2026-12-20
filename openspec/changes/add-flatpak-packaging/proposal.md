# Flatpak packaging for the Linux shell

## Why

The Linux build of the Tauri shell installs nothing today: `cargo build` leaves
a binary in `target/` with three runtime dependencies that only exist on the
machine that built it — `ring.wav`, baresip's share dir, and the frontend assets
that the bundler normally writes. Distributing it through Flathub is the
shortest path to a Linux install that a user can actually run, and Flathub's
build sandbox has no network, which forces every one of those dependencies to be
declared instead of fetched.

## What Changes

- baresip and libre sources may be handed to the build (`LIBRE_SRC_DIR`,
  `BARESIP_SRC_DIR`) instead of downloaded, so a sandboxed builder can supply
  the tarballs it already unpacked.
- baresip's share dir is resolved at run time (`BARESIP_SHARE_DIR`) with the
  build path as a fallback, and the account config omits `audio_path` and
  `ring_aufile` when no share dir holds a ringtone, instead of pointing at a
  directory that a packaged app does not have.
- The Tauri identifier becomes `io.github.kevinb6e.Softphone`, a reverse-DNS id this
  project controls, because the Flatpak id, the desktop file name, and the
  window class all derive from it.
- A `flatpak/` tree holds the manifest, the AppStream metainfo, the desktop
  entry, the icons, and the two generated source lists.
- Screenshots for the metainfo live in `docs/screenshots/`.

## Impact

- Affected specs: new `flatpak-distribution` capability.
- Affected code: `crates/baresip-sys/build.rs`, `crates/baresip-sys/src/lib.rs`,
  `app/src-tauri/tauri.conf.json`, new `flatpak/`, `docs/screenshots/`.
- Not in scope: Flatpak replaces neither the macOS app nor the Windows build;
  the identifier change does not move user data, because the config dir is
  `~/.config/softphone` and is independent of the bundler identifier.
- Known sandbox limits, recorded in `flatpak/README.md`: global hotkeys cannot
  work without a portal-supported shortcut backend, and autostart has no
  Flatpak equivalent.
