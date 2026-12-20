#!/usr/bin/env python3
"""Generate Softphone.xcodeproj from the SwiftPM layout (no new deps).

Usage: python3 scripts/gen-xcodeproj.py [--check]

- Reads apple/Package.swift structure implicitly (targets are fixed here).
- Writes Softphone.xcodeproj/project.pbxproj with:
  - PBXFileSystemSynchronizedRootGroup (Xcode 16+) per target source dir
    (Sources/SoftphoneMac + Sources/SoftphoneCore → app, Tests/ → tests),
    attached via fileSystemSynchronizedGroups so new .swift files appear
    automatically, no per-file entries.
  - Native macOS app target "SoftphoneMac" (com.apple.product-type.application).
  - Unit-test target "SoftphoneCoreTests" (xctest bundle).
  - Shell-script phase "Build Rust FFI" running scripts/build-rust.sh, with
    the .a staged under $(SRCROOT)/Sources/SoftphoneFFI/lib (gitignored).
  - xcconfig-driven linking: OTHER_LDFLAGS pulls the staged staticlib plus
    the baresip system deps (mirrors Package.swift unsafeFlags).
- `--check` exits non-zero if the generated file differs (CI drift check).

UUIDs are deterministic (sha1 of a stable key) so regeneration is idempotent.
"""
import hashlib
import plistlib
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
PROJDIR = ROOT / "Softphone.xcodeproj"
PBXPROJ = PROJDIR / "project.pbxproj"


def uid(key: str) -> str:
    return hashlib.sha1(key.encode()).hexdigest()[:24].upper()


# ---------------------------------------------------------------- identifiers
IDS = {k: uid(f"softphone:{k}") for k in [
    "project", "main-group", "sync-mac", "sync-core", "sync-tests", "ffi-headers",
    "products-group", "app-target", "test-target", "app-phase-sources",
    "app-phase-frameworks", "app-phase-resources", "app-phase-rust",
    "app-config-debug", "app-config-release", "test-phase-sources",
    "test-phase-frameworks", "test-phase-resources", "proj-config-debug",
    "proj-config-release", "proj-config-list", "app-config-list",
    "test-config-list", "test-config-debug", "test-config-release",
    "app-product-ref", "test-product-ref",
]}

OTHER_LDFLAGS = [
    "$(inherited)",
    "$(SRCROOT)/Sources/SoftphoneFFI/lib/libsoftphone_ffi.a",
    "-lssl", "-lcrypto", "-lz", "-lresolv",
    "-framework", "AudioToolbox",
    "-framework", "CoreAudio",
    "-framework", "CoreFoundation",
    "-framework", "SystemConfiguration",
]

# Makes the hand-written module.modulemap visible so `import SoftphoneFFI`
# resolves outside SwiftPM (SwiftPM auto-generates the modulemap; a raw
# xcodeproj needs -fmodule-map-file).
MODULEMAP_FLAG = [
    "-Xcc",
    "-fmodule-map-file=$(SRCROOT)/Sources/SoftphoneFFI/include/module.modulemap",
]

# Homebrew OpenSSL lib dirs. The arch-aware defaults come from the single
# resolution chain in crates/baresip-sys/src/openssl_prefix.rs
# (env OPENSSL_ROOT_DIR -> brew --prefix openssl@3 -> these defaults);
# Xcode links for both arches, so both prefixes stay in the search path.
HOMEBREW_PREFIX = {"aarch64": "/opt/homebrew", "x86_64": "/usr/local"}
OPENSSL_LIB_PATHS = ["$(inherited)"] + [
    f"{HOMEBREW_PREFIX[arch]}/opt/openssl@3/lib" for arch in ("x86_64", "aarch64")
]


def objects() -> dict:
    o: dict = {}
    add = o.__setitem__

    # Root project object
    add(IDS["project"], {
        "isa": "PBXProject",
        "buildConfigurationList": IDS["proj-config-list"],
        "compatibilityVersion": "Xcode 16.0",
        "developmentRegion": "en",
        "hasScannedForEncodings": 0,
        "knownRegions": ["en"],
        "mainGroup": IDS["main-group"],
        "productRefGroup": IDS["products-group"],
        "projectDirPath": "",
        "targets": [IDS["app-target"], IDS["test-target"]],
    })

    # Top-level group: one synchronized folder per target source dir (Xcode
    # 16+), attached to the target via fileSystemSynchronizedGroups — a
    # sync group NOT referenced there contributes zero files, which is how
    # you get an .app with no executable. Sources/SoftphoneFFI stays
    # unsynced: its headers come via HEADER_SEARCH_PATHS and its staged .a
    # via OTHER_LDFLAGS; syncing it would feed a staticlib to the compiler.
    add(IDS["main-group"], {
        "isa": "PBXGroup",
        "children": [IDS["sync-mac"], IDS["sync-core"], IDS["sync-tests"],
                     IDS["ffi-headers"], IDS["products-group"]],
        "sourceTree": "<group>",
    })
    add(IDS["sync-mac"], {
        "isa": "PBXFileSystemSynchronizedRootGroup",
        "path": "Sources/SoftphoneMac",
        "sourceTree": "<group>",
    })
    add(IDS["sync-core"], {
        "isa": "PBXFileSystemSynchronizedRootGroup",
        "path": "Sources/SoftphoneCore",
        "sourceTree": "<group>",
    })
    add(IDS["sync-tests"], {
        "isa": "PBXFileSystemSynchronizedRootGroup",
        "path": "Tests/SoftphoneCoreTests",
        "sourceTree": "<group>",
    })
    add(IDS["ffi-headers"], {
        "isa": "PBXGroup",
        "children": [],
        "path": "Sources/SoftphoneFFI/include",
        "sourceTree": "<group>",
        "name": "FFI Headers",
    })
    add(IDS["products-group"], {
        "isa": "PBXGroup",
        "children": [IDS["app-product-ref"], IDS["test-product-ref"]],
        "name": "Products",
        "sourceTree": "<group>",
    })
    add(IDS["app-product-ref"], {
        "isa": "PBXFileReference",
        "explicitFileType": "wrapper.application",
        "path": "Softphone.app",
        "sourceTree": "BUILT_PRODUCTS_DIR",
    })
    add(IDS["test-product-ref"], {
        "isa": "PBXFileReference",
        "explicitFileType": "wrapper.cfbundle",
        "path": "SoftphoneCoreTests.xctest",
        "sourceTree": "BUILT_PRODUCTS_DIR",
    })

    # App target
    add(IDS["app-target"], {
        "isa": "PBXNativeTarget",
        "buildConfigurationList": IDS["app-config-list"],
        "buildPhases": [IDS["app-phase-rust"], IDS["app-phase-sources"],
                        IDS["app-phase-frameworks"], IDS["app-phase-resources"]],
        "buildRules": [],
        "dependencies": [],
        "fileSystemSynchronizedGroups": [IDS["sync-mac"], IDS["sync-core"]],
        "name": "SoftphoneMac",
        "productName": "Softphone",
        "productReference": IDS["app-product-ref"],
        "productType": "com.apple.product-type.application",
    })
    add(IDS["app-phase-rust"], {
        "isa": "PBXShellScriptBuildPhase",
        "name": "Build Rust FFI",
        # Cargo is incremental, so run it every build (outputPaths-only
        # skipping would keep a stale staticlib after Rust edits).
        "alwaysOutOfDate": 1,
        "shellPath": "/bin/sh",
        "shellScript": (
            'cd "$SRCROOT"\n'
            'if [ "$CONFIGURATION" = "Release" ]; then\n'
            '  ./scripts/build-rust.sh --release\n'
            'else\n'
            '  ./scripts/build-rust.sh\n'
            'fi\n'
        ),
        "inputPaths": [],
        "outputPaths": ["$(SRCROOT)/Sources/SoftphoneFFI/lib/libsoftphone_ffi.a"],
    })
    add(IDS["app-phase-sources"], {
        "isa": "PBXSourcesBuildPhase",
        "files": [],
    })
    add(IDS["app-phase-frameworks"], {
        "isa": "PBXFrameworksBuildPhase",
        "files": [],
    })
    add(IDS["app-phase-resources"], {
        "isa": "PBXResourcesBuildPhase",
        "files": [],
    })

    # Test target
    add(IDS["test-target"], {
        "isa": "PBXNativeTarget",
        "buildConfigurationList": IDS["test-config-list"],
        "buildPhases": [IDS["test-phase-sources"], IDS["test-phase-frameworks"],
                        IDS["test-phase-resources"]],
        "buildRules": [],
        "dependencies": [],
        "fileSystemSynchronizedGroups": [IDS["sync-tests"]],
        "name": "SoftphoneCoreTests",
        "productName": "SoftphoneCoreTests",
        "productReference": IDS["test-product-ref"],
        "productType": "com.apple.product-type.bundle.unit-test",
    })
    for pid in ["test-phase-sources", "test-phase-frameworks", "test-phase-resources"]:
        kind = {"test-phase-sources": "PBXSourcesBuildPhase",
                "test-phase-frameworks": "PBXFrameworksBuildPhase",
                "test-phase-resources": "PBXResourcesBuildPhase"}[pid]
        add(IDS[pid], {"isa": kind, "files": []})

    # Configurations
    def cfg(name, settings):
        return {"isa": "XCBuildConfiguration", "name": name,
                "buildSettings": settings}

    add(IDS["proj-config-debug"], cfg("Debug", {
        "ALWAYS_SEARCH_USER_PATHS": "NO",
        "CLANG_ENABLE_MODULES": "YES",
        "MACOSX_DEPLOYMENT_TARGET": "15.0",
        # Debug builds the Mac's own arch only (Xcode UI default): the staged
        # Rust staticlib is host-arch; universal Release builds are task 4.8.
        "ONLY_ACTIVE_ARCH": "YES",
        "SDKROOT": "macosx",
        "SWIFT_VERSION": "6.0",
    }))
    add(IDS["proj-config-release"], cfg("Release", {
        "ALWAYS_SEARCH_USER_PATHS": "NO",
        "CLANG_ENABLE_MODULES": "YES",
        "MACOSX_DEPLOYMENT_TARGET": "15.0",
        "SDKROOT": "macosx",
        "SWIFT_VERSION": "6.0",
    }))
    add(IDS["proj-config-list"], {
        "isa": "XCConfigurationList",
        "buildConfigurations": [IDS["proj-config-debug"], IDS["proj-config-release"]],
        "defaultConfigurationIsVisible": 0,
        "defaultConfigurationName": "Release",
    })

    base_app = {
        "ASSETCATALOG_COMPILER_GENERATE_SWIFT_ASSET_SYMBOL_EXTENSIONS": "YES",
        "CLANG_ENABLE_MODULES": "YES",
        "CODE_SIGN_STYLE": "Automatic",
        "CURRENT_PROJECT_VERSION": "1",
        # Empty team = "Sign to Run Locally" (Debug). A real team ID is
        # required before archiving/notarizing a Release build.
        "DEVELOPMENT_TEAM": "",
        "GENERATE_INFOPLIST_FILE": "NO",
        "INFOPLIST_FILE": "$(SRCROOT)/Info.plist",
        "CODE_SIGN_ENTITLEMENTS": "$(SRCROOT)/SoftphoneMac.entitlements",
        "HEADER_SEARCH_PATHS": ["$(SRCROOT)/Sources/SoftphoneFFI/include"],
        "LD_RUNPATH_SEARCH_PATHS": ["$(inherited)", "@executable_path/../Frameworks"],
        "LIBRARY_SEARCH_PATHS": OPENSSL_LIB_PATHS,
        "MARKETING_VERSION": "0.1.0",
        "OTHER_LDFLAGS": OTHER_LDFLAGS,
        "OTHER_SWIFT_FLAGS": ["$(inherited)"] + MODULEMAP_FLAG,
        "PRODUCT_BUNDLE_IDENTIFIER": "io.github.kevinb6e.softphone.mac",
        "PRODUCT_NAME": "Softphone",
        "SWIFT_EMIT_LOC_STRINGS": "YES",
        "SWIFT_VERSION": "6.0",
    }
    add(IDS["app-config-debug"], cfg("Debug", {**base_app,
        # `@testable import Softphone` (app module) needs testability.
        "ENABLE_TESTABILITY": "YES",
    }))
    add(IDS["app-config-release"], cfg("Release", {**base_app,
        # Notarization needs the hardened runtime; Debug ad-hoc signing
        # ("Sign to Run Locally") chokes on it.
        "ENABLE_HARDENED_RUNTIME": "YES",
    }))
    add(IDS["app-config-list"], {
        "isa": "XCConfigurationList",
        "buildConfigurations": [IDS["app-config-debug"], IDS["app-config-release"]],
        "defaultConfigurationIsVisible": 0,
        "defaultConfigurationName": "Release",
    })

    base_test = {
        "BUNDLE_LOADER": "$(TEST_HOST)",
        "CODE_SIGN_STYLE": "Automatic",
        "GENERATE_INFOPLIST_FILE": "YES",
        "HEADER_SEARCH_PATHS": ["$(SRCROOT)/Sources/SoftphoneFFI/include"],
        "LIBRARY_SEARCH_PATHS": OPENSSL_LIB_PATHS,
        "OTHER_LDFLAGS": OTHER_LDFLAGS,
        "OTHER_SWIFT_FLAGS": ["$(inherited)"] + MODULEMAP_FLAG,
        "PRODUCT_BUNDLE_IDENTIFIER": "io.github.kevinb6e.softphone.mac.tests",
        "PRODUCT_NAME": "SoftphoneCoreTests",
        "SWIFT_VERSION": "6.0",
        "TEST_HOST": "$(BUILT_PRODUCTS_DIR)/Softphone.app/Contents/MacOS/Softphone",
    }
    add(IDS["test-config-debug"], cfg("Debug", dict(base_test)))
    add(IDS["test-config-release"], cfg("Release", dict(base_test)))
    add(IDS["test-config-list"], {
        "isa": "XCConfigurationList",
        "buildConfigurations": [IDS["test-config-debug"], IDS["test-config-release"]],
        "defaultConfigurationIsVisible": 0,
        "defaultConfigurationName": "Release",
    })
    return o


def render(objects: dict) -> str:
    lines = [
        "// !$*UTF8*$!",
        "{",
        "\tarchiveVersion = 1;",
        "\tclasses = {",
        "\t};",
        "\tobjectVersion = 77;",
        "\tobjects = {",
    ]

    def plist_value(v, indent: int):
        pad = "\t" * indent
        if isinstance(v, dict):
            out = ["{"]
            for k in sorted(v):
                out.append(f"{pad}\t{k} = {plist_value(v[k], indent + 1)};")
            out.append(f"{pad}}}")
            return "\n".join(out)
        if isinstance(v, list):
            if not v:
                return "()"
            inner = ",\n".join(f"{pad}\t{plist_value(i, indent + 1)}" for i in v)
            return f"(\n{inner}\n{pad})"
        return plist_encode_str(v)

    def plist_encode_str(s) -> str:
        if isinstance(s, int):
            return str(s)
        if s == "":
            return '""'
        safe = set("abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQRSTUVWXYZ0123456789_.$/-")
        if all(c in safe for c in s) and not s[0].isdigit():
            return s
        esc = s.replace("\\", "\\\\").replace('"', '\\"').replace("\n", "\\n")
        return f'"{esc}"'

    for key in sorted(objects):
        isa = objects[key].get("isa", "")
        lines.append(f"\t\t{key} /* {isa} */ = {plist_value(objects[key], 3)};")
    lines += ["\t};", f"\trootObject = {IDS['project']} /* PBXProject */;", "}"]
    return "\n".join(lines) + "\n"


def main() -> int:
    content = render(objects())
    if "--check" in sys.argv:
        try:
            existing = PBXPROJ.read_text()
        except FileNotFoundError:
            print("project.pbxproj missing; run gen-xcodeproj.py")
            return 1
        if existing != content:
            print("project.pbxproj differs; regenerate with gen-xcodeproj.py")
            return 1
        print("project.pbxproj in sync")
        return 0
    PROJDIR.mkdir(exist_ok=True)
    PBXPROJ.write_text(content)
    (PROJDIR / "project.xcworkspace").mkdir(exist_ok=True)
    (PROJDIR / "project.xcworkspace" / "contents.xcworkspacedata").write_text(
        '<?xml version="1.0" encoding="UTF-8"?>\n'
        '<Workspace version="1.0">\n'
        '   <FileRef location="self:"></FileRef>\n'
        "</Workspace>\n"
    )
    # xcshareddata schemes: build, test, run.
    scheme_dir = PROJDIR / "xcshareddata" / "xcschemes"
    scheme_dir.mkdir(parents=True, exist_ok=True)
    (scheme_dir / "SoftphoneMac.xcscheme").write_text(scheme_xml(
        "SoftphoneMac", IDS["app-target"], testable=IDS["test-target"]))
    print(f"wrote {PBXPROJ}")
    return 0


def scheme_xml(name: str, target_id: str, testable: str) -> str:
    return f"""<?xml version="1.0" encoding="UTF-8"?>
<Scheme LastUpgradeVersion="2600" version="1.7">
   <BuildAction parallelizeBuildables="YES" buildImplicitDependencies="YES" runPostActionsOnFailure="NO">
      <BuildActionEntries>
         <BuildActionEntry buildForTesting="YES" buildForRunning="YES" buildForProfiling="YES" buildForArchiving="YES" buildForAnalyzing="YES">
            <BuildableReference BuildableIdentifier="primary" BlueprintIdentifier="{target_id}" BuildableName="Softphone.app" BlueprintName="{name}" ReferencedContainer="container:Softphone.xcodeproj"/>
         </BuildActionEntry>
         <BuildActionEntry buildForTesting="YES" buildForRunning="NO" buildForProfiling="NO" buildForArchiving="NO" buildForAnalyzing="NO">
            <BuildableReference BuildableIdentifier="primary" BlueprintIdentifier="{testable}" BuildableName="SoftphoneCoreTests.xctest" BlueprintName="SoftphoneCoreTests" ReferencedContainer="container:Softphone.xcodeproj"/>
         </BuildActionEntry>
      </BuildActionEntries>
   </BuildAction>
   <TestAction buildConfiguration="Debug" selectedDebuggerIdentifier="Xcode.DebuggerFoundation.Debugger.LLDB" selectedLauncherIdentifier="Xcode.DebuggerFoundation.Launcher.LLDB" shouldUseLaunchSchemeArgsEnv="YES">
      <MacroExpansion>
         <BuildableReference BuildableIdentifier="primary" BlueprintIdentifier="{target_id}" BuildableName="Softphone.app" BlueprintName="{name}" ReferencedContainer="container:Softphone.xcodeproj"/>
      </MacroExpansion>
      <Testables>
         <TestableReference skipped="NO" parallelizable="NO">
            <BuildableReference BuildableIdentifier="primary" BlueprintIdentifier="{testable}" BuildableName="SoftphoneCoreTests.xctest" BlueprintName="SoftphoneCoreTests" ReferencedContainer="container:Softphone.xcodeproj"/>
         </TestableReference>
      </Testables>
   </TestAction>
   <LaunchAction buildConfiguration="Debug" selectedDebuggerIdentifier="Xcode.DebuggerFoundation.Debugger.LLDB" selectedLauncherIdentifier="Xcode.DebuggerFoundation.Launcher.LLDB" launchStyle="0" useCustomWorkingDirectory="NO" ignoresPersistentStateOnLaunch="NO" debugDocumentVersioning="YES" debugServiceExtension="internal" allowLocationSimulation="YES">
      <BuildableProductRunnable runnableDebuggingMode="0">
         <BuildableReference BuildableIdentifier="primary" BlueprintIdentifier="{target_id}" BuildableName="Softphone.app" BlueprintName="{name}" ReferencedContainer="container:Softphone.xcodeproj"/>
      </BuildableProductRunnable>
   </LaunchAction>
</Scheme>
"""


if __name__ == "__main__":
    raise SystemExit(main())
