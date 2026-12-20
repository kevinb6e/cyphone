## 1. Codec ordering rule (pure, TDD)

- [x] 1.1 Write `app/src/codec-order.test.ts`: a move swaps exactly one
      adjacent pair; the first moved up and the last moved down are both
      no-ops; the input array is not mutated; a move on a one-element or empty
      order is a no-op.
- [x] 1.2 Implement `app/src/codec-order.ts` to satisfy it — a pure `move`
      over an array, no DOM, no engine.

## 2. Engine: apply a codec preference (baresip-sys)

- [x] 2.1 Rust tests that an ordered codec string is comma-joined in order,
      and that a name carrying a comma, semicolon, quote or whitespace is
      refused.
- [x] 2.2 The preference rides the account line the adapter already builds —
      baresip's account parameters *are* where it looks for `audio_codecs` —
      so no new FFI call is needed to set it. Enumerate the build's codecs
      through `baresip_aucodecl()` on the owner thread.
- [x] 2.3 Append `;audio_codecs=` only when the preference is non-empty, so an
      untouched account keeps the engine's own order.
- [x] 2.4 Compile in G.722 and Opus, each gated on its header being present,
      and link exactly the libraries that were found.
- [x] 2.5 Load exactly the modules that were compiled: the build script emits
      the resolved list as `cargo:rustc-env`, `lib.rs` exposes it as
      `CODEC_MODULES`, and the config is generated from it. Assert in the
      integration test that every module in `CODEC_MODULES` is reported by the
      running engine — the failure this prevents is silent.
- [x] 2.6 G.729: not possible, recorded rather than attempted. baresip 4.11.0
      has no G.729 module; it needs a new codec plugin, not a build flag.

## 3. Core: the account carries a codec order

- [x] 3.1 Add `AccountConfig.codecs: Vec<String>` (empty = engine default) and
      screen each name with the existing clean-field rule plus the comma.
- [x] 3.2 Write the config tests first: a clean order passes; a name with a
      comma, semicolon, quote or whitespace fails; an empty order passes and
      means "leave the engine alone"; a codec this build lacks is still valid.
- [x] 3.3 Persist the order with the account, `serde(default)` so absent means
      engine default.

## 4. Desktop surface: expose the codecs

- [x] 4.1 Query the engine's codecs through the host loop, as `audio_devices`
      does.
- [x] 4.2 Add the `audio_codecs` Tauri command and the `CodecDto`; mirror it in
      `app/src/types.ts` and `app/src/api.ts`.
- [x] 4.3 The C ABI is untouched, as design.md decides. A save from the
      Swift shell — which cannot express codecs — carries the stored order
      forward rather than clearing it.

## 5. UI: the Codecs card

- [x] 5.1 Test-first `app/src/codec-model.ts`: the card shows the build's
      codecs in the account's order; a stored name the build lacks is present,
      unavailable and unmovable; a build codec the order omits is still listed;
      the order handed back excludes the unavailable ones.
- [x] 5.2 Render the card in Paramètres: each codec with up and down, the moves
      going through `codec-order.ts`.
- [x] 5.3 French strings for the card, its columns and its unavailable note.

## 6. Sidebar collapse (pure state, TDD)

- [x] 6.1 Write `app/src/sidebar.test.ts`: an untouched sidebar follows the
      window; an explicit choice survives a resize; toggling an untouched
      sidebar sets an explicit value rather than copying the window.
- [x] 6.2 Implement `app/src/sidebar.ts` — `collapsed: boolean | null` and a
      pure `effectiveCollapsed(state, width)`.

## 7. Sidebar collapse (the control)

- [x] 7.1 Add the header row with the toggle to the sidebar markup and style
      the rail so the toggle stays the first row.
- [x] 7.2 Wire the toggle in `main.ts`: read and write the stored choice,
      apply the effective state, keep `aria-expanded` in step.
- [x] 7.3 Extend the width harness with four cases that drive the control
      rather than the window, including a bare resize after an explicit
      choice. Verified to fail when the toggle is inverted.

## 8. Verify

- [x] 8.1 `npx tsc --noEmit`, `npm test` (105), `npm run build`.
- [x] 8.2 `cargo test` (all suites), `cargo clippy --workspace --all-targets`,
      `cargo fmt --check`.
- [x] 8.3 `APP_URL=http://localhost:5199/ node scripts/check-widths.mjs`
      passes at every size, expanded and collapsed.
- [x] 8.4 State the verification limit, below.

### Verification limit

The gates prove the preference reaches the engine and survives a round trip:
a codec list built from the build's own reported codecs is accepted by
`add_account`, and a malformed one is refused. They do **not** prove a live
SIP call negotiates the chosen codec — that needs a peer that offers several
codecs, and nothing here has one. Nor is the Tauri window itself exercised:
everything visual was checked in headless Chromium against the Vite dev
server with a stubbed IPC, so the real webview, the 1180×760 window from
`tauri.conf.json` and dark mode remain unverified.

## 9. Archive

- [ ] 9.1 Archive after `maxipbx-design` (the `ui-shell` delta modifies a
      requirement that change still owns).
