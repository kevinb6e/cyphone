# Tasks

Decisions taken 2026-10-10, from the five questions in `mockup.html`:

1. Tauri for Windows/Linux, native `apple/` kept for macOS and iOS.
2. Bottom tab bar on every width.
3. Two panes above 900 px, single column below.
4. Keypad letters on phone widths only.
5. React Native: no.

Re-confirmed 2026-10-10, against `design.html` Q1: **decision 2 stands — one
bottom tab bar at every width.** The GNOME Calls rebuild had moved navigation
into the title bar; that is reverted. What GNOME Calls still supplies to the
desktop window is the title bar itself, flat keypad keys and denser list rows.
The desktop and wide frames in `design.html` now use the same `.tabs` markup as
the phone frames. 

Q2, same day: **keep the keys as drawn** — circles on the phone, the flat
10 px-radius keys on the desktop. No change to the pad CSS or markup.

Q3–Q6, same day. All six questions on `design.html` are now answered:

- **Q3 Contacts: the list.** As drawn, at every width.
- **Q4 Switchboard: no, not as drawn.** See the scope note below.
- **Q5 In-call keypad pushes the controls down**, on both widths. The desktop
  frame already did; the phone in-call frame is redrawn to match.
  — **Superseded 2026-10-10**: see the note below the list. On the phone the
  keypad now replaces the control row, which is what a phone does and what
  gives the pad enough height to be usable.
- **Q6 Hide until it works.** Transfer, Audio and Add Call appear in no frame
  and will appear in no build. Nothing ships greyed-out.

**Q5 superseded, 2026-10-10.** Q5 settled on the keypad pushing the controls
down rather than replacing them. On the phone that turned out to be wrong in
practice: with the control row still on screen the pad had too little height,
so its keys came out *smaller* than the dialer's, and End floated between the
two. The phone now replaces the control row while the pad is open, with Hide
beside End to get it back — the behaviour every phone has. The desktop window
keeps the pushed-down arrangement, where there is height to spare.

**Scope added by Q4.** Two rows of the baresip ledger are promoted into v1, on
the grounds that both are passthroughs of what the core already computes:

- the **call-quality bars** — jitter-buffer counters (`c_jitter`, `c_delay`,
  `n_flush`), drawn beside the call timer;
- the **voicemail chip** — the `mwi` module is compiled in and only unwired.

Neither becomes a switchboard screen. Favourites and BLF need a new C module
(`dialog` is absent from `modules/presence/`) and parked calls need a feature
`baresip.h` does not model at all; both stay on the roadmap, blocked.

## 1. Record the decision

- [x] 1.1 `proposal.md` states the two-shell split and the reason `apple/` stays native
- [x] 1.2 Spec deltas for `ui-shell` (responsive layout, keypad tones) and `platform-targets` (one shell per platform family)
- [ ] 1.3 Update `README.md` and `AGENTS.md` where they describe the shell layout — `linux/` is still presented as a supported shell

## 2. Responsive layout in `app/`

- [x] 2.1 Breakpoints in `app/src/styles.css`: phone (< 520 px), window (520–899), wide (≥ 900). One markup set, sizes from the media queries only — **done 2026-10-10**: all three ranges are named in the file. The window range is deliberately empty: the phone arrangement already fits it, and a third arrangement would be a second layout to keep in step
- [x] 2.2 Narrow window (340 px) renders as it does today — this is a regression check on the existing shell, not new work — **passed 2026-10-10**: the key size is behind `min-height: 600px`, so 340×520 keeps its 60 px keys and the view still fits the 520 px window with no vertical overflow. One intended difference: it now shows keypad letters, because 340 px is a phone width and decision 4 puts letters there. That is 2.3, not a regression
- [x] 2.3 Phone width: larger keypad targets, round call key, letters under the digits — **done 2026-10-10**: letters come from a `::after` per key, so `call-ui.ts` and `index.html` are untouched; 1, \*, 0 and # need no exception because a rule with no `content` draws no box. Keys grow 60 → 68 px once the window is also ≥ 600 px tall. The call key was already round. Verified by screenshot at 340, 400 and 519 px
- [ ] 2.4 Wide width: recents and contacts gain a detail pane instead of stretching
- [x] 2.5 No horizontal scrolling at any width from 320 to 1440 px; the tab bar stays reachable at every one — **passed 2026-10-10**: `app/scripts/check-widths.mjs` (npm run check:widths) drives headless Chrome over the DevTools protocol and reports sideways scroll and tab-bar position per width. All 12 widths from 320 to 1440 pass. It passed before this change too — nothing sets a `min-width` yet — so it is a guard for 2.4 rather than a fix
- [x] 2.6 `app/src/tabs.ts` keeps one tab bar for all widths (decision 2) — verify `Cmd/Ctrl+1..4` still switches on desktop — **bug found and fixed 2026-10-10**: the guard was `if (!e.metaKey …) return`, so ⌘ worked and Ctrl did nothing — Windows and Linux had no tab shortcut at all, which is the opposite of the spec's "Ctrl+1–Ctrl+4 switch tabs, and ⌘ does nothing". The rule moved to `app/src/tab-shortcut.ts` so it could be tested without a DOM; 8 `node --test` cases, and the old predicate fails the Windows/Linux ones (checked directly). `navigator.userAgent` supplies the platform, so nothing was added to the sidecar

## 3. Keypad tones in the Tauri shell

The GTK shell is the only shell with keypad tones. They move rather than get
rewritten: `linux/src/tone.rs` is already tested against the DTMF table.

- [x] 3.1 Move the tone module into `app/src-tauri/src/`, tests included, and expose it as a command — **done 2026-10-10**: `git mv linux/src/tone.rs app/src-tauri/src/tone.rs`, so it moved rather than got rewritten. Its tests came with it and run in the crate (the module owns its own DTMF table, so nothing was adapted). `cpal` followed it into `app/src-tauri/Cargo.toml`; the only new wiring is `tone::KeypadTones` in managed state and a `play_keypad_tone` command
- [x] 3.2 Call it from the keypad and from in-call DTMF in `app/src/` — **done 2026-10-10**: the dialpad calls it directly, and `sendDtmfKey` calls it for in-call DTMF, which covers the on-screen pad and the physical digits together
- [x] 3.3 Tones stay optional: a machine with no usable output keeps a silent, working keypad — **done 2026-10-10**: `KeypadTones::new` falls back to a silent queue on any failure, and `playKeyTone` swallows its rejection so a tone that fails never raises a banner over a working call

## 4. Linux ships the Tauri build

- [x] 4.1 **Gate for the rest of this change:** build and run `app/` on this machine's Linux desktop, and confirm the window appears under Wayland (`WAYLAND_DEBUG=1` shows `wl_surface.attach`) — **passed 2026-10-10**: standalone debug binary, native Wayland, 330 `wl_surface.attach` and 331 commits in 12 s, no errors on stderr (only `xdg-mime` looking for `qtpaths`)
- [x] 4.2 Package it (`tauri build`, deb/AppImage) and check the bundle launches without the dev server — **passed 2026-10-10**: `--bundles deb` on the release profile produced `softphone_0.1.0_amd64.deb` (6.5 MB, `/usr/bin/softphone` + `sip:`/`tel:` desktop entry). The binary extracted from that deb runs with no dev server and no vite process: 224 `wl_surface.attach`, 225 commits in 12 s, exit 124. AppImage left out on purpose — its bundler downloads tooling on first run, and the deb already proves the packaging path
- [ ] 4.3 Delete `linux/` and the CI job that builds it, once 4.1 and 4.2 pass. **Section 3 is done and `tone.rs` has moved, but this still waits**: the GTK shell's other native feature — the tray icon (`linux/src/tray.rs`: registered/ringing state, with commands) — has no counterpart in the Tauri app yet, and deleting first would turn that port into a rewrite from git history. Port the tray, then delete
- [ ] 4.4 Confirm nothing else imports it: workspace `Cargo.toml` members, `Taskfile.yml`, docs

## 5. Windows

- [ ] 5.1 Cross-compile check in CI (the matrix already lists Windows)
- [ ] 5.2 Confirm the notification and deep-link plugins have Windows implementations, or note what is missing

## 6. Android (spike, not a commitment)

- [ ] 6.1 `tauri android init`, build, run on a device or emulator
- [ ] 6.2 Decide from what the spike shows; do not start Android UI work before this

## 7. Verification

- [ ] 7.1 `cargo test` at the workspace root, `cargo clippy --workspace --all-targets`, `cargo fmt --check`
- [x] 7.2 `npm run build` in `app/` (TypeScript + Vite) clean — passed 2026-10-10, `tsc && vite build` produced `dist/` with no errors
- [ ] 7.3 Manual pass on Linux: dial a call, hear keypad tones, receive a call, check recents and contacts at all three widths
- [ ] 7.4 Apple shell unaffected: `apple/` builds and its tests pass after the moves in section 3
