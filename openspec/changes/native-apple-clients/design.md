## Context

See proposal.md (Why). Current state: `softphone-core` owns the account/call state machines, the `Phone` facade, history/contacts/persistence, and the audio-device logic — consumed only via Tauri commands by the TypeScript v2 UI. `baresip-sys` builds baresip statically per-OS (audiounit on macOS, wasapi, alsa+pulse). No Swift code, no FFI boundary, no mobile targets exist. Repo constraints that shape everything below: all `unsafe` quarantined in boundary crates; single owner thread drives the core; the maintainer is a Rust beginner, so explicit beats clever.

## Goals / Non-Goals

**Goals:**
- One versioned FFI boundary covering the complete `Phone` surface, consumable from Swift (Kotlin-ready shape).
- A shared Swift package both Apple apps consume; macOS app in the Telephone.app minimal tradition; iOS app as a faithful port of the Tauri v2 tab shell with CallKit + PushKit.
- Documented reuse matrix for Windows/Linux/Android (Tauri keeps serving Windows/Linux).

**Non-Goals:**
- Android app (documented only), video, chat/messaging, contact two-way sync, the APNs push gateway server (client contract only), rewriting any state machine in Swift, dropping or changing the Tauri app.

## Decisions

### 1. FFI via UniFFI, settled by a task-1 spike (over hand-rolled C ABI)

UniFFI generates Swift (later Kotlin) bindings from one IDL file, handles strings/optionals/records/enums safely, and versions the boundary declaratively. Alternative: hand-rolled `extern "C"` — more control, but every string/optional/callback becomes a manual footgun for a Rust-beginner maintainer. The one real unknown is event-stream ergonomics (UniFFI callback interfaces vs polling). The task-1 spike sends one snapshot + one event to a throwaway Swift script both ways; if callbacks are painful, we poll at 200 ms exactly like `PhoneHost` does today. Either way `unsafe` stays quarantined in the new boundary crate, preserving the "no unsafe above FFI" rule.

**Spike outcome (recorded 2026-09-04):** UniFFI rejected for this boundary. (a) The core's event stream is *host-side polling* (`Phone::poll()` drains engine events into `Vec<PhoneEvent>`), not a foreign callback — UniFFI callback interfaces push threading discipline onto Swift and buy nothing over a plain `poll_events()` call every 200 ms (exactly the proven `PhoneHost` rhythm). (b) The `Phone` facade needs `&mut` borrowing across an owner thread; UniFFI objects demand `Send + Sync` shared references, so exposing the facade directly would force `Mutex<Phone>` plus interior-mutability plumbing visible to every consumer — against the repo rule (all `unsafe` belongs in the boundary crate, here meaning: threading hair must stay *inside* it). (c) Locks in the cheapest rung: the owner-thread + `mpsc` channel pattern from `host.rs` maps one-to-one onto a hand-rolled `extern "C"` opaque-handle boundary, with `parking_lot` locks and `serde_json` DTO strings already in the workspace (no new deps).

Decision: **hand-rolled C ABI + opaque handle**, strings as JSON over `char*` (owned strings freed via `softphone_free_string`), snapshots serializable with the same field names as the Tauri `UiSnapshot` DTOs so Swift mirrors the web UI shape. Event stream = `softphone_poll_events()` returning one JSON array of event objects per call, drained on the proven 200 ms poll rhythm (buffer capped at 4096 with drop-oldest so a wedged consumer can't grow memory; the consumer recovers state via `softphone_snapshot()`). UniFFI stays the answer only day we need Kotlin bindings generated from one IDL (recorded here so the question isn't re-spiked).

### 2. FFI surface = the use-case facade, never the state machines

Expose `Phone`-level operations (register, place/answer/hangup, mute/hold/DTMF, snapshots, events, history, contacts, audio devices, settings) — not `CallMachine`/`AccountRegistration` internals. New crate `softphone-ffi` depends on `softphone-core`; the core gains only additive accessors. The Swift side then mirrors the Tauri contract one-to-one (snapshot in, intents out), which is what makes "same behavior, two UIs" testable: FFI-level tests reuse the existing `FakeEngine` scenarios headlessly.

### 3. Owner-thread model replicated behind the FFI

The core's single-owner-thread rule (poll loop driving engine events) is non-negotiable for audio stability. `softphone-ffi` owns a background thread running the same poll loop as `PhoneHost`; every Swift call — intents, queries, and account/persistence I/O alike — is message-passed to it (the `Cmd` channel pattern already proven in `host.rs`), so file and Keychain access is serialized and no foreign thread ever touches core state. Events accumulate in a bounded buffer that `softphone_poll_events()` drains; there are no foreign callbacks into Swift at all (spike outcome, Decision 1). Alternative (let Swift poll from its own thread, or call persistence directly) was rejected: it pushes threading discipline onto every future consumer and races on `account.json`.

### 4. Shared SwiftPM package `SoftphoneCore`, two thin app targets

One Apple Xcode workspace with: the generated bindings + a hand-written `PhoneViewModel` (`@Published` snapshot state, intent methods, event subscription) as a Swift package, a `native-macos` app target, and a `native-ios` app target. The two apps deliberately diverge in navigation (Telephone-minimal windows on macOS vs Tauri-faithful tabs on iOS) but share view-models, DTO mapping, and formatting helpers. Alternative (two independent Xcode projects) duplicates the package wiring for zero gain.

### 4a. macOS goes Telephone-minimal, iOS ports the Tauri tabs

The two Apple UIs serve different idioms, so they share the package but not the layout:

- **macOS** follows Telephone.app: one compact main window (dial field + Call/Hang-up + recents with tap-to-redial), a separate small call-controller window (auto-opened on ring/dial, closed on end), and a standard Preferences window (`Cmd+,`) for accounts + audio devices. No in-app contacts tab — caller-ID resolves from the local SQLite book first, then system Contacts behind permission gating. Rationale: macOS users expect tiny utility windows and menu-bar presence, not a phone-shaped tab shell on a desktop.
- **iOS** ports the Tauri v2 tab shell 1:1 (Keypad/Recents/Contacts/Settings, Settings audio simplified to speaker routing, transport/STUN kept collapsible), dark call screens as a full-screen modal + speaker toggle, same flat Discord tokens. Rationale: the v2 contract is already frozen and phone-shaped; parity makes "same behavior, two UIs" testable and lets Tauri stay the desktop reference while iOS mirrors it.

### 5. macOS first, iOS second — same package, escalating risk

macOS validates the FFI boundary and Swift package with desktop-grade debugging and no entitlements maze. iOS starts only after the baresip iOS go/no-go (task 2) and the macOS app are green. iOS-specific work is confined to: CallKit provider glue, PushKit registration, `AVAudioSession` management, and entitlements — the view-models and core are untouched. Per Decision 4a the iOS views are a fresh Tauri-faithful tab port, not a reuse of the macOS windows.

### 6. iOS voice via PushKit + CallKit, not a persistent socket

iOS suspends background sockets; the production path is server-side push → APNs VoIP → PushKit → CallKit → (re)register + answer. The push gateway is a separate server component, out of scope here — this change ships the client contract (token registration/upload, push payload → CallKit presentation, register-then-answer within CallKit's timeout). Without a gateway the app degrades cleanly to foreground-only incoming calls.

### 7. Local contact book stays the source of truth; system Contacts enrich

The core's SQLite contact book (already shared with the Tauri app) remains authoritative for CRUD, favorites, and recents denormalization. Apple Contacts.framework is a read-only caller-ID enrichment layer behind the system permission: on lookup miss in the local book, the UI layer may query system Contacts. No sync, no write-back — anything else is a project of its own.

### 8. Persistence and secrets stay in the core

Account JSON, history, and contacts reuse `softphone-core`'s persistence unchanged, so macOS Tauri and macOS native share data by construction (spec: persistence parity). Passwords stay in the platform Keychain via the core's existing store abstraction; on iOS the same abstraction maps to the iOS Keychain (validate in the task-2 spike — the `keyring` crate's iOS support is the one unproven link; fallback is a thin `security-framework` implementation of the existing `PasswordStore` trait).

### 9. baresip per-OS: reuse audiounit, validate iOS early

macOS/iOS share the audiounit audio path. iOS additionally needs the right background modes, `AVAudioSession` coordination with CallKit (the system owns activation), and a device + simulator cross-compile in `build.rs`. This is the highest technical risk, so it is a go/no-go gate (task 2) before any iOS UI work. Android is documented-only in the reuse matrix (NDK + AAudio/OpenSL, no code).

## Risks / Trade-offs

- [UniFFI event-stream ergonomics turn out poor] → task-1 spike decides callback vs 200 ms polling; polling is proven (that's what `PhoneHost` does) so the fallback is safe.
- [baresip on iOS: threading, audiounit under `AVAudioSession`, static-link size] → go/no-go spike before iOS UI work; a documented blocker stops iOS at the gate instead of after months of UI work.
- [`keyring` crate iOS support unproven] → fallback: implement the existing `PasswordStore` trait over `security-framework` (~100 lines, no core changes).
- [PushKit needs Apple Developer account + gateway server that doesn't exist yet] → client ships with a documented contract and a gateway stub for testing; app degrades to foreground-only without it.
- [Two UIs to maintain (Tauri + SwiftUI)] → Tauri remains the Windows/Linux path; SwiftUI is Apple-only. Identical core + FFI-level tests keep behavior from drifting.
- [Notarization/entitlements/App Review friction (especially PushKit entitlement and CallKit requirements)] → packaging tasks are explicit; iOS distribution can start with TestFlight while App Store review is pending.

## Migration Plan

Purely additive: new crate, new `apple/` workspace, new CI jobs. The Tauri app and core behavior are untouched. Rollback = delete the new dirs; core gains are additive accessors only. No data migration: the native macOS app reads the same config dir the Tauri app already uses.

## Open Questions

None blocking. The task-1 spike settles UniFFI-vs-C-ABI (a decision between two documented implementations of the same boundary, not a scope change), and the task-2 spike settles iOS feasibility (a go/no-go gate, already reflected in task ordering).
