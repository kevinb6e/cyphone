# Architecture

## Layers

```text
apple/Sources/SoftphoneMac    SwiftUI views + PhoneViewModel      (macOS shell)
apple/Sources/SoftphoneCore   Thin Swift wrapper: Phone, DTOs     (over C ABI)
        │  module.modulemap + libsoftphone_ffi.a
crates/softphone-ffi          C ABI: owner thread, JSON snapshots,
                              softphone_last_error, NullEngine (tests)
crates/softphone-core         Engine trait, event loop, SQLite
                              history/contacts, state machines
crates/baresip-sys            Builds + binds baresip (all unsafe here)
        │
baresip / libre (C)           SIP, RTP, codecs, audio drivers
```

Rules that keep this maintainable:

- **All `unsafe` lives in `baresip-sys`** (~3.8k lines; review the ~80
  `unsafe` blocks, mostly in `runtime.rs`, not the file count).
- Shells never touch baresip directly. The Swift app calls 41 C functions
  and polls JSON snapshots.
- The Tauri app (`app/`) links `softphone-core` directly as a Rust crate —
  no FFI layer.
- `softphone-ffi` has a `NullEngine` test mode (`softphone_create_null`),
  so UI tests run without a SIP server or audio hardware.

## FFI contract (three files, kept in sync by hand)

| File | Role |
|---|---|
| `crates/softphone-ffi/src/lib.rs` | exported `extern "C"` functions |
| `apple/Sources/SoftphoneFFI/include/softphone_ffi.h` | matching C declarations |
| `apple/Sources/SoftphoneFFI/include/module.modulemap` | exposes them to Swift |

Changing one without the others breaks the build — change all three, then
run `apple/scripts/build-rust.sh` and `swift build`.

If Android work starts, evaluate migrating this boundary to
[UniFFI](https://mozilla.github.io/uniffi-rs/) to generate Kotlin + Swift
bindings from one definition instead of maintaining the header by hand.

## Portability

| Platform | Core + FFI | Shell | Extra work |
|---|---|---|---|
| macOS | ✅ | SwiftUI app (here) | — |
| Linux | ✅ | Tauri app (`app/`) | — |
| Windows | ❌ does not compile yet — `crates/baresip-sys/build.rs` assumes a Unix toolchain | Tauri app (`app/`) | Port the baresip C build (MSVC), the audio-device stubs, and packaging |
| iOS | Rust builds for `aarch64-apple-ios*`; baresip has audiounit driver | reuse most SwiftUI views; MenuBarExtra/Settings scene are macOS-only | **CallKit + PushKit required** (iOS kills background sockets) |
| Android | Rust builds via NDK; baresip has AAudio/OpenSL ES | new Kotlin/Compose UI | JNI glue (or UniFFI), foreground service |

One Rust + baresip stack everywhere; per platform you write only the thin
shell plus the platform-mandated telephony integration.
