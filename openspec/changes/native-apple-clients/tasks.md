# Tasks — Native Apple Clients

## 1. FFI spike + boundary crate

- [x] 1.1 Spike: UniFFI vs hand-rolled C ABI for the event stream (snapshot query + event callback into a throwaway Swift script, both ways); pick the winner on ergonomics + safety, record the outcome in design.md Decision 1; verify one snapshot and one event cross the boundary
- [x] 1.2 Create `softphone-ffi` crate (workspace member, version constant exposed) with library init/shutdown and the owner-thread + command-channel scaffolding mirroring `host.rs`; verify `cargo test -p softphone-ffi` passes an init/shutdown round-trip
- [x] 1.3 FFI account management: get settings, save (password to the core's secure store), delete, register, unregister, with typed errors; verify each against the fake engine, including auth-failure and retry-after-network-failure states
- [x] 1.4 FFI call intents: place (URI/number/`tel:`/feature-code resolution unchanged), answer, reject, hangup, mute, hold, DTMF; verify the fake-engine scenarios, including DTMF-while-inactive typed error and busy-reject of a second call
- [x] 1.5 FFI snapshots + event stream: snapshot query plus ordered event delivery (callback or 200 ms poll per 1.1) on a serialized thread; verify a dial → establish → hold → resume → hangup run surfaces every transition in order and ends with a call-logged event
- [x] 1.6 FFI history + contacts: recent calls, contacts list/search/add/update/delete, caller-ID lookup; verify CRUD plus direction/duration/UTC-timestamp invariants against an in-memory DB
- [x] 1.7 FFI audio devices: list inputs/outputs, select preference, unplug-fallback notice; verify against the fake engine
- [x] 1.8 FFI memory audit: create/destroy pairing for every exported handle, no leaks under a repeated register/call/shutdown loop; verify with a leak-checking test harness (or Instruments in the spike app)

## 2. iOS baresip validation (go/no-go before iOS UI work)

- [ ] 2.1 Cross-compile `softphone-core` + `baresip-sys` for iOS device and simulator; verify `cargo build --target aarch64-apple-ios` and `--target aarch64-apple-ios-sim` both link
- [ ] 2.2 Validate the audiounit path plus background-audio entitlement with a headless register + echo test on a physical device; verify two-way audio, or document the blocker and stop iOS work here
- [ ] 2.3 Validate the core's password store on iOS (Keychain read/write via the existing trait); verify save/read round-trip on device, or land the `security-framework` fallback implementation

## 3. Shared Swift package

- [x] 3.1 SwiftPM package `SoftphoneCore`: generated bindings wired in, `PhoneViewModel` exposing `@Published` snapshot state + intent methods + event subscription; verify with XCTest driving register → call → hangup through the FFI with no UI
- [x] 3.2 Shared formatting/mapping helpers (peer pretty-printing, duration/timer, recents day-grouping) ported from the TS v2 UI; verify with XCTest unit tests matching the TS behavior
- [x] 3.3 Reuse-matrix doc: per-platform table (macOS/iOS/Windows/Linux/Android) of what reuses verbatim vs needs OS work; verify by review against design.md Decisions 6–9

## 4. macOS SwiftUI app (Telephone-style minimal)

- [x] 4.1 Compact main window: dial field (SIP URI / number / `tel:`, Enter-to-call), Call/Hang-up button enablement + hint text by registration state, recents list below (day-grouped, direction icons, duration, tap-to-redial, live refresh on call-logged); verify dial → call-controller opens against a real SIP server
- [x] 4.2 Call-controller window: auto-open on ring/dial, close on end; incoming answer/decline with Return/Escape equivalents; active timer, mute, hold/resume, DTMF keypad, hangup; main window stays usable mid-call; verify the full control set on a real call
- [x] 4.3 Preferences window (`Cmd+,`): Accounts pane (server/username/password/display name/transport/STUN, save→register, delete, profile/registration status) + Audio pane (input/output pickers, unplug-fallback banner incl. mid-call); verify save→register→registered and device switching mid-call
- [x] 4.4 Caller-ID without contacts UI: remove the in-app contacts tab; resolve from the local book, then system Contacts behind permission gating with fallback to raw addresses; verify caller-ID on an incoming call + in recents, and graceful denied-permission behavior
- [x] 4.5 Platform integration: `sip:`/`tel:` URL schemes (including cold-start prefill of the dial field), native notifications (incoming when unfocused, missed-call), menu-bar presence (registration state, show/quit); verify each against the native-macos-ui spec scenarios
- [x] 4.6 Packaging: signing, notarization, entitlements, dmg/zip distribution; verify a notarized build launches clean on a fresh Mac

## 5. iOS SwiftUI app (faithful Tauri v2 port)

- [ ] 5.1 App shell + tabs at Tauri parity (Keypad/Recents/Contacts/Settings, audio simplified to speaker routing) + dark modal call screens (mute/hold/DTMF/speaker); verify the foreground call flow on a physical device
- [ ] 5.2 Recents, Contacts, and Settings tabs at parity (transport/STUN collapsible); verify recents populate and contacts caller-ID works on device
- [ ] 5.3 CallKit integration: system call UI, lock screen, system Recents, state reporting (ended/failed reasons); verify answer/decline from the system UI and an outgoing call appearing in system Recents
- [ ] 5.4 Audio-session + interruption handling: VoIP session config coordinated with CallKit, GSM/Siri interruption → hold/resume, route changes (Bluetooth/headset/speaker) mid-call; verify with an interrupting GSM call and a Bluetooth hand-off
- [ ] 5.5 PushKit client: VoIP token registration + upload, push payload → CallKit presentation, register-then-answer within the CallKit timeout, foreground-only degradation without a gateway; verify with a test push against the gateway stub
- [ ] 5.6 Packaging: entitlements (PushKit, background modes), TestFlight distribution; verify an installable build on a second device

## 6. Verification

- [ ] 6.1 `cargo test --workspace` + `cargo clippy --workspace --all-targets -- -D warnings` + `cargo fmt --check` all clean, plus the iOS cross-compile targets in CI; verify CI is green
- [ ] 6.2 macOS end-to-end pass against a real SIP server: register, place/receive, hold/mute/DTMF, recents populated with correct directions, caller-ID, device fallback, `sip:` link prefill, notifications; verify manually against the native-macos-ui spec scenarios
- [ ] 6.3 iOS end-to-end pass on device: foreground call, CallKit lock-screen answer, GSM interruption, system Recents entry, test push via gateway stub; verify manually against the native-ios-ui spec scenarios
- [ ] 6.4 Parity check: same account used alternately from the Tauri app and the native macOS app shows identical recents, contacts, and settings; verify by inspection
