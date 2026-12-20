# Release checklist

There is no automated release workflow yet (tracked as a Gitea issue); a
release is this manual checklist. Run it from the repo root on `main`.

1. **Changelog.** Every user-facing change since the last tag has an entry in
   `CHANGELOG.md` under `## main / unreleased` (or a `NONE` line). Move the
   section to a `## <version> / <date>` heading.
2. **Checks.** `task check` green (Rust + shell frontend + Apple). On Linux,
   also `python3 apple/scripts/gen-xcodeproj.py --check` instead of the Apple
   jobs.
3. **Tag.** `git tag v<version> && git push origin v<version>` (Gitea is the
   tracker remote).
4. **Artifacts.** `task app:package` (i.e. `npm run tauri build` in `app/`)
   produces the deb/AppImage under `target/release/bundle/`. Never package a
   plain `cargo build --release` binary: without the tauri `custom-protocol`
   feature the webview opens `http://localhost:1420` and the installed app
   fails with "Connection refused". Artifact paths, version-bump spots and
   install/verify steps: [build-and-packaging.md](build-and-packaging.md).
5. **Flatpak manifest.** Set `tag:` in `flatpak/io.github.kevinb6e.Cyphone.yml`
   to the new tag — the manifest must name an existing ref to build as
   committed. Regenerate `flatpak/cargo-sources.json` / `node-sources.json` if
   a lock file changed. Until the tag exists, local builds swap in a branch
   (see `flatpak/README.md`).
6. **Flathub.** Follow `flatpak/README.md` → "Submitting to Flathub".
7. **Close the loop.** Close the Gitea issues the release fixes
   (`Fixes #N` in the PR/commit body) and announce the tag.
