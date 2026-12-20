## Why

The same screen is being written three times. `app/` (Tauri 2 + TypeScript) has
the full shell — four tabs, call screens, deep links, notifications. `apple/`
mirrors it in SwiftUI, and `linux/` mirrors it in GTK4: the Keypad, Recents and
Contacts pages, the dialpad, caller-ID and the DTMF tones exist in both
`app/src/*.ts` and `linux/src/*.rs`, in two languages, with two sets of bugs.
The GTK port already needed its own fixes for a redial off-by-one and a tray
deadlock the Tauri shell never had.

`openspec/config.yaml` settled this once — "Tauri 2 (desktop UI) … macOS first,
then Windows/Linux"; the native shells arrived after. This change reopens that
decision deliberately, because the cost is now visible.

## What Changes

- **Two shells, not three.** `app/` (Tauri) ships Windows and Linux; `apple/`
  (SwiftUI) ships macOS and iOS. Decided, not deferred: on Apple platforms
  CallKit, PushKit and the audio session are the product, and a native app that
  owns them is a stronger guarantee than a plugin that borrows them.
- **Retire the GTK shell.** `linux/` goes, and Linux ships the Tauri build. The
  DTMF generator written for it moves into the Tauri shell rather than being
  rewritten in TypeScript — it is already tested against the DTMF table.
- **Responsive layout.** Today's fixed 340×520 window is one column of a design
  that has to stretch to a phone, a tablet and a resizable desktop window.
  Breakpoints and the phone-shaped arrangement are the substance of this change
  (see `mockup.html`, published for review).
- **Android, later and separately.** Tauri's mobile target makes Android a
  candidate, but it is a spike before it is a commitment: no Android UI work
  until `tauri android init` produces a build that runs.
- **The Rust core does not change.** `softphone-core` and `softphone-ffi` are
  already UI-agnostic; they are the single source of logic behind both shells.

**Why not React Native.** It adds a third UI codebase and a third bridge to the
same core. It does not buy the capability that decides mobile: background
calling on iOS needs PushKit and CallKit under any framework, which is why the
Apple shell stays native in the first place.

## Non-goals

- No video, no chat, no SMS — unchanged from v1.
- No rewrite of `softphone-core`, `softphone-ffi` or `baresip-sys`.
- `apple/` is not retired, and its plan is unchanged: `native-apple-clients`
  still owns macOS and iOS.
- No push gateway: an iOS background call needs an APNs VoIP push, which needs
  a server. Tracked separately, not built here.

## Risks

- Two shells still means two UIs. The core stays the only home for logic, and
  `softphone-ffi` is the contract both consume — but a feature must be wired
  twice, and that is the cost this change accepts rather than removes.
- A webview is heavier than the GTK window on Linux (~100 MB of webkit runtime
  against a few MB) and follows the desktop look less closely.
- Deleting `linux/` removes the only shell that has been verified on this
  machine's desktop. The Tauri build has to run here before anything is
  deleted, which is task 4.1 and the gate on the rest.

## Validation

Two pages, both drawn in the tokens already in `app/src/styles.css`.

`mockup.html` is the decision record: the case for one shell, the five
questions it settled, and the evidence for each. Those decisions were taken on
2026-10-10 and are restated at the top of `tasks.md`.

`design.html` is the design that follows from them — every screen at three
widths, each frame marked built, changed or new, plus the interaction rules a
static picture cannot show and the five questions still open for validation.
