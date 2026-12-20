## 1. Offline build

- [x] 1.1 Let `baresip-sys/build.rs` take `LIBRE_SRC_DIR`/`BARESIP_SRC_DIR`, check the pinned version, and skip the download
- [x] 1.2 Prove it: release build with `--offline` and the proxy pointed at a closed port
- [x] 1.3 Resolve the baresip share dir at run time from `BARESIP_SHARE_DIR`, and skip `audio_path`/`ring_aufile` when nothing holds a ringtone
- [x] 1.4 Test the share lookup: a candidate without a ringtone is skipped

## 2. Package tree

- [x] 2.1 Rename the Tauri identifier to `io.github.kevinb6e.Softphone`
- [x] 2.2 Write the manifest: GNOME runtime, rust and node extensions, the two source trees, both source lists, and the install commands
- [x] 2.3 Write the AppStream metainfo with a release entry, a content rating, and two screenshots
- [x] 2.4 Write the desktop entry
- [x] 2.5 Add 256 and 512 icons under the app id
- [x] 2.6 Generate `cargo-sources.json` and `node-sources.json` from the lock files
- [x] 2.7 Capture the two screenshots at 400×760 from the built frontend

## 3. Before submitting

- [ ] 3.1 `flatpak-builder --user --install --force-clean` completes, and the installed app places a call
- [ ] 3.2 Tag the release the manifest names (`v0.1.0`), and point the manifest's `tag` at it
- [ ] 3.3 Refresh the screenshots if the shell changes after this branch
- [ ] 3.4 Open the Flathub pull request against `flathub/flathub:new-pr` with this tree
