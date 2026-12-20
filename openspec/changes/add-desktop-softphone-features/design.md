# Design

## Context

The Tauri shell (`app/`) already has tray, close-to-tray, notifications, and in-call controls; `softphone-core` + `baresip-sys` own all behavior behind Tauri commands. Per `platform-targets`, every shell reaches core behavior through `softphone-ffi`. See proposal.md for motivation and scope.

Relevant existing pieces:

- Tray/close handling: `app/src-tauri/src/lib.rs` (single `TrayAvailable` flag already gates hide-on-close).
- Settings persistence and the settings form: `app/src/settings.ts`, core account config in `crates/softphone-core`.
- Module build list: `crates/baresip-sys/build.rs` (`CODEC_MODULES` pattern) — the same place presence/MWI modules join.
- Existing spec `ui-shell` already defines the voicemail chip; `call-control` defines the 486 busy rule.

## Goals / Non-Goals

**Goals:**

- Five features working end to end in the Tauri shell: launch at login, global hotkeys, minimize-to-tray, transfer + forwarding, presence + MWI.
- All SIP-side behavior in `softphone-core`/`baresip-sys`, exposed through `softphone-ffi`, so the Apple shell can wire it later without reimplementation.
- Every new spec scenario covered by a test.

**Non-Goals:**

- Chat, video, conference, multi-account.
- Configurable hotkey bindings (fixed defaults; revisit on user request).
- Apple shell (`apple/`) UI wiring for these features — core-side only, shell follow-up is a separate change.
- Changing the existing 486 behavior when no busy rule is set.

## Decisions

**Hotkeys via `tauri-plugin-global-shortcut`.** Official Tauri 2 plugin, registers/unregisters cleanly, one dependency. Alternatives considered: raw OS APIs per platform (three implementations), rejected as needless.

**Launch at login via `tauri-plugin-autostart`.** Same reasoning: official plugin, handles login-item registration per OS. Manual Keychain/login-items code rejected.

**Minimize interception watches for the outcome; there is no event to handle.** Tauri 2 (verified against 2.11: `WindowEvent` in `tauri-2.11.5/src/app.rs`, no minimise variant in the runtime layers either) reports no minimise event. A watcher thread polls `is_minimized()` while the window is unfocused and, with the tray present and the setting on, unminimises and hides — reusing the same `TrayAvailable` guard as close. Where the desktop reports no iconified state (Wayland compositors), the answer never comes back yes and minimise keeps the taskbar behaviour.

**Shell setting stored with the existing shell settings (same store as the language setting).** No new persistence layer for one boolean.

**Transfer: engine-side REFER, core state machine widened.** `baresip-sys` wraps the engine's transfer call; `softphone-core` gains a transfer use case (blind: REFER on the active call; attended: hold + consultation call + complete/cancel). The single-call rule moves from a hard invariant to "one active, one held (consultation)" in core, matching the `call-control` delta. `unsafe` stays in `baresip-sys`.

**Forwarding: 4.1 spike result — engine-level divert, not a core answer.** The spike found no native account-parameter forwarding in baresip 4.11 (`;mwi`, `;call_transfer`, `;sip_autoredirect` at `account.c:539-547` are booleans for other features; there is no fwd/divert module — verified against the 4.11.0 source on disk). Chosen mechanism: reject the ringing INVITE with a 302 carrying the target in the Contact header via the existing public `ua_hangupf(ua, call, 302, "Moved Temporarily", "Contact: <%s>\r\n\r\n", target)` (`baresip.h:971` → `ua.c:1507` → `call_hangupf` `call.c:1176` → `sipsess_reject` `accept.c:204`, whose guard accepts any 3xx). The binding for it is already exposed (`ua_.*` allowlist), so no `build.rs` change. The core answers the three modes before the call view is built: unconditional and busy divert at `BEVENT_CALL_INCOMING`, no-answer diverts on an app-side ring timer keyed on the call id (the engine's own `call_local_timeout` rejects with no Contact, so it cannot divert; it stays as a safety net). Teardown of a diverted call is automatic — `ua_hangupf` emits `BEVENT_CALL_CLOSED` and derefs the call, and no audio device is ever opened. Acceptance is one integration test against the Asterisk harness.

**Forwarding, caller side: follow the 3xx in the app, not in baresip.** `call.c`'s `redirect_handler` only emits `BEVENT_CALL_REDIRECT` with `"code,uri"` — nothing re-invites (`account_sip_autoredirect` defaults false and gates nothing we ship). The engine maps it to `Event::CallRedirected { id, target }` without dropping the tracked call (the `CLOSED` that follows owns removal), the adapter forwards it as `EngineEvent::CallRedirected`, and `Phone` stores `(id, target)` for exactly that machine call; on its `CallClosed` the machine is back in `Ended`, so `place_call` re-dials the target — a redirected leg logs as an outgoing call, the follow-up as a new one. `Phone::divert` runs the user's target through `resolve_dial_dest` first, so the Contact header carries a routable `sip:` URI even when Settings says `1003`. A PBX that follows 3xx itself (Asterisk sends `181 Call Is Being Forwarded`, observed in the IT) never reaches this path; it exists for PBXs that pass the 302 through.

**Presence and MWI, split by who owns the dialog.** Message-waiting is baresip's own `mwi` module: it joins the module list in `build.rs` (header/module gating already solved there) and subscribes when the account registers; the engine reads its event and the count travels over the existing snapshot path. Presence is ours: baresip's `presence` module is a publisher's user agent, not a watcher, so `baresip-sys` opens the `sipevent` subscription per contact with a SIP address, parses the PIDF body and reports the status (spike: `spikes/presence-mwi-spike.md`). Subscriptions are tied to the account: they close on unregister, on quit, and when a save re-registers.

**FFI surface grows in all three sync files.** New commands/events go through `crates/softphone-ffi/src/lib.rs` ↔ `apple/Sources/SoftphoneFFI/include/softphone_ffi.h` ↔ `module.modulemap`, per the hard rule in AGENTS.md.

## Risks / Trade-offs

- **Hotkey conflicts.** Another app may hold a default combo; spec already requires a notice and partial operation rather than failure.
- **Attended transfer against real PBXes.** REFER/Replaces interop varies; the Asterisk integration test is the acceptance gate, and the cancel path must always be able to return call A to active.
- **baresip forwarding support unknown** (spike above). Fallback path (core-level divert) is more code; the spike decides before UI work starts.
- **Presence depends on server support.** Spec requires silence (no spam, no call impact) when unsupported; tests cover both the supported Asterisk path and the rejected-subscription path.
- **Scope is large for one change.** Tasks are ordered so shell-side features (autostart, hotkeys, minimize) land first and independently of the SIP-side work.
