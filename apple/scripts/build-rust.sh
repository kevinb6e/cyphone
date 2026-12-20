#!/bin/sh
# Build the Rust FFI staticlib and stage it where SwiftPM links it.
# Usage: apple/scripts/build-rust.sh [--release]
set -eu
ROOT="$(cd "$(dirname "$0")/../.." && pwd)"
MODE="debug"
EXTRA=""
if [ "${1:-}" = "--release" ]; then MODE="release"; EXTRA="--release"; fi
# Match the SwiftPM / Xcode deployment target so linker warnings are silent.
export MACOSX_DEPLOYMENT_TARGET="${MACOSX_DEPLOYMENT_TARGET:-15.0}"
# Resolve the openssl prefix once so Package.swift can add the -L flag.
# Same chain as crates/baresip-sys/src/openssl_prefix.rs (the single source):
# brew, else the arch-aware Homebrew default. This script stays the only
# writer of apple/.openssl-prefix.
case "$(uname -m)" in
  arm64) OPENSSL_DEFAULT=/opt/homebrew/opt/openssl@3 ;;
  *)     OPENSSL_DEFAULT=/usr/local/opt/openssl@3 ;;
esac
OPENSSL_ROOT="$(brew --prefix openssl@3 2>/dev/null || echo "$OPENSSL_DEFAULT")"
export OPENSSL_ROOT_DIR="$OPENSSL_ROOT"
cargo build -p softphone-ffi $EXTRA
# Write the resolved path for `swift build` (Package.swift reads this file).
echo "$OPENSSL_ROOT" > "$ROOT/apple/.openssl-prefix"
mkdir -p "$ROOT/apple/Sources/SoftphoneFFI/lib"
cp "$ROOT/target/$MODE/libsoftphone_ffi.a" "$ROOT/apple/Sources/SoftphoneFFI/lib/"
echo "staged libsoftphone_ffi.a ($MODE)"
