# Xcode project

`Softphone.xcodeproj` is **generated, not hand-edited**. Regenerate after
structural changes (new targets, build phases, schemes):

```sh
cd apple
python3 scripts/gen-xcodeproj.py        # regenerate
python3 scripts/gen-xcodeproj.py --check # CI drift check
```

Then build or open in Xcode:

```sh
export DEVELOPER_DIR=/Applications/Xcode.app/Contents/Developer
xcodebuild -project Softphone.xcodeproj -scheme SoftphoneMac build
open Softphone.xcodeproj
```

Notes:

- Sources sync via `PBXFileSystemSynchronizedRootGroup` (Xcode 16+): new
  `.swift` files under `Sources/` and `Tests/` appear automatically.
- The `Build Rust FFI` phase runs `scripts/build-rust.sh` (debug or
  `--release` matching the Xcode configuration) and links the staged
  staticlib plus the baresip system deps (mirrors `Package.swift`).
- SwiftPM (`swift build`, `swift test`) keeps working untouched — the
  `.xcodeproj` and `Package.swift` share the same sources.
- The xcodeproj also runs the test bundle
  (`xcodebuild -scheme SoftphoneMac test`); the hosted
  `SoftphoneCoreTests` target mirrors the SwiftPM tests.
