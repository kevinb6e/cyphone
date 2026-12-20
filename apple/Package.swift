// swift-tools-version: 6.0

import Foundation
import PackageDescription

// Resolve the OpenSSL lib directory, same chain as
// crates/baresip-sys/src/openssl_prefix.rs (the single source): the
// .openssl-prefix file written by build-rust.sh, then the OPENSSL_ROOT_DIR
// env var, then the arch-aware Homebrew default.
let opensslLib: String = {
    let prefixFile = URL(fileURLWithPath: #file)
        .deletingLastPathComponent()
        .appendingPathComponent(".openssl-prefix")
    if let s = try? String(contentsOf: prefixFile, encoding: .utf8).trimmingCharacters(in: .whitespacesAndNewlines),
       !s.isEmpty { return "\(s)/lib" }
    if let env = ProcessInfo.processInfo.environment["OPENSSL_ROOT_DIR"], !env.isEmpty {
        return "\(env)/lib"
    }
    #if arch(arm64)
    return "/opt/homebrew/opt/openssl@3/lib"   // Apple Silicon Homebrew default
    #else
    return "/usr/local/opt/openssl@3/lib"       // Intel Homebrew default
    #endif
}()

let package = Package(
    name: "Softphone",
    platforms: [.macOS(.v15)],
    products: [
        .library(name: "SoftphoneCore", targets: ["SoftphoneCore"]),
        .executable(name: "SoftphoneMac", targets: ["SoftphoneMac"]),
    ],
    targets: [
        .target(
            name: "SoftphoneFFI",
            path: "Sources/SoftphoneFFI",
            publicHeadersPath: "include",
            linkerSettings: [
                // Links the Rust staticlib staged by `scripts/build-rust.sh`
                // into Sources/SoftphoneFFI/lib, plus the system libs the
                // baresip static link needs (mirrors baresip-sys/build.rs
                // emit_links). unsafeFlags keep the -L local: the .a path
                // is build output, not a system lib.
                .unsafeFlags([
                    "-L", "Sources/SoftphoneFFI/lib", "-lsoftphone_ffi",
                    "-L", opensslLib, "-lssl", "-lcrypto", "-lz", "-lresolv",
                    "-framework", "AudioToolbox", "-framework", "CoreAudio",
                    "-framework", "CoreFoundation", "-framework", "SystemConfiguration",
                ]),
            ]
        ),
        .target(
            name: "SoftphoneCore",
            dependencies: ["SoftphoneFFI"],
            path: "Sources/SoftphoneCore",
            swiftSettings: [.swiftLanguageMode(.v6)]
        ),
        .executableTarget(
            name: "SoftphoneMac",
            dependencies: ["SoftphoneCore"],
            path: "Sources/SoftphoneMac",
            swiftSettings: [.swiftLanguageMode(.v6)]
        ),
        .testTarget(
            name: "SoftphoneCoreTests",
            dependencies: ["SoftphoneCore", "SoftphoneMac"],
            path: "Tests/SoftphoneCoreTests",
            swiftSettings: [.swiftLanguageMode(.v6)]
        ),
    ]
)
