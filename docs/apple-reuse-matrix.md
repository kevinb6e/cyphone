# Reuse matrix — what each platform reuses verbatim vs needs OS work

Verified by review against `design.md` Decisions 6–9 (task 3.3).

| Area | macOS (Tauri) | macOS (native SwiftUI) | iOS (SwiftUI) | Windows / Linux (Tauri) | Android |
|---|---|---|---|---|---|
| `softphone-core` (state machines, `Phone` facade, history/contacts/persistence) | ✅ verbatim | ✅ verbatim via `softphone-ffi` | ✅ verbatim via `softphone-ffi` (validate `rusqlite` bundled build + `keyring` on iOS first) | ✅ verbatim | ✅ verbatim via future Kotlin bindings (not built) |
| `softphone-ffi` (C ABI, owner thread, JSON DTOs) | n/a (uses Tauri commands) | ✅ built, 9 Rust tests + 9 XCTest | ✅ same crate (needs iOS device/sim targets in CI) | n/a | 🔶 shape is Kotlin-ready, bindings not generated |
| `baresip-sys` engine + SIP stack | ✅ verbatim (audiounit) | ✅ verbatim (same staticlib the Swift package links) | 🔶 go/no-go: cross-compile + audiounit under `AVAudioSession` + background-audio entitlement (tasks 2.1–2.2) | ✅ verbatim (wasapi / alsa+pulse in `build.rs`) | 📝 documented only (NDK + AAudio/OpenSL, no code) |
| Audio devices | ✅ CoreAudio enumeration | ✅ same (`audio_devices` FFI) | 🔶 speaker routing replaces the picker (task 5.2) | ✅ per-OS backends | 📝 documented only |
| Password store | ✅ Keychain via `keyring` | ✅ same (shared config dir) | 🔶 validate `keyring` on iOS or land `security-framework` fallback (task 2.3) | ✅ OS store via `keyring` | 📝 documented only |
| History/contacts data | ✅ `softphone.db` | ✅ same file (parity by construction, task 6.4) | ✅ same schema, app sandbox dir | ✅ same | 📝 documented only |
| UI shell (tabs, call screens, v2 styling) | ✅ TS web UI | 🔶 SwiftUI port (tasks 4.1–4.6) | 🔶 iPhone-adapted SwiftUI (tasks 5.1–5.2) | ✅ TS web UI | — |
| Platform integration | Tauri plugins (deep-link, notification) | 🔶 URL schemes, notifications, Contacts caller-ID, menu bar (task 4.7) | 🔶 CallKit + PushKit + audio-session (tasks 5.3–5.5) | Tauri plugins | — |
| Push gateway (server) | — | — | 📝 client contract only; gateway tracked separately | — | — |

Legend: ✅ done/reuses verbatim · 🔶 work in this change · 📝 documented only, no code.
