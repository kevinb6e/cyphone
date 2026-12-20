//! Build baresip + libre from pinned release tarballs, statically.
//!
//! Versions are pinned here. Bump both together (they release in lockstep).
//! Artifacts install to `$OUT_DIR/install`; rebuild is skipped when the
//! marker file already exists.

use std::path::{Path, PathBuf};
use std::process::Command;

// The single OpenSSL-prefix chain, shared with the lib's unit tests.
#[path = "src/openssl_prefix.rs"]
mod openssl_prefix;

const RE_VERSION: &str = "4.11.0";
const BARESIP_VERSION: &str = "4.11.0";

// Modules with no third-party deps (no opus/ffmpeg/etc). Audio backend
// differs per OS. Keep this list small on purpose.
fn have_pkg(name: &str) -> bool {
    std::process::Command::new("pkg-config")
        .args(["--exists", name])
        .status()
        .map(|s| s.success())
        .unwrap_or(false)
}

/// Linux audio modules as (baresip name, link lib, pkg-config name).
/// Only modules whose dev headers exist are requested AND linked — cmake
/// silently drops the rest, which used to desync the link line (undefined
/// `snd_*` symbols) and mute the app with a `module alsa.so` warning.
fn linux_audio() -> Vec<(&'static str, &'static str, &'static str)> {
    [("alsa", "asound", "alsa"), ("pulse", "pulse", "libpulse")]
        .into_iter()
        .filter(|(_, _, pc)| have_pkg(pc))
        .collect()
}

fn modules() -> String {
    const BASE: &str = "account;auconv;aufile;ausine;auresamp;\
        contact;debug_cmd;echo;g711;ice;in_band_dtmf;menu;mixausrc;mwi;\
        presence;stun;stdio;syslog;turn;uuid;vumeter;dtls_srtp;srtp";
    let audio = match std::env::var("CARGO_CFG_TARGET_OS").as_deref() {
        Ok("windows") => "wasapi".to_string(),
        Ok("linux") => linux_audio()
            .iter()
            .map(|(m, _, _)| *m)
            .collect::<Vec<_>>()
            .join(";"),
        _ => "audiounit".to_string(), // macOS first; M6 wires up the rest
    };
    let mut parts: Vec<String> = vec![audio];
    // Wideband codecs sit between the audio backend and the base list; the
    // order within a `;` list does not matter to cmake.
    parts.extend(codec_modules().iter().map(|(m, _)| (*m).to_string()));
    parts.push(BASE.to_string());
    parts.join(";")
}

/// Third-party audio codecs as (baresip module, the header that module's build
/// looks for, the library the link line needs). G.711 needs nothing and ships
/// in `BASE`; these do.
///
/// G.729 is deliberately absent: baresip 4.11.0 has no G.729 module at all, so
/// there is nothing to switch on. Adding it means writing a codec plugin
/// against libbcg729, which is a new module rather than a build flag.
const CODEC_MODULES: [(&str, &str, &str); 2] = [
    ("opus", "opus/opus.h", "opus"),
    ("g722", "spandsp/g722.h", "spandsp"),
];

/// The codecs whose libraries are present.
///
/// Decided by looking for the header, which is what baresip's own `find_path`
/// does — a requested module that is not found is dropped by cmake in silence,
/// so the app would ship with no codec and no error. Requesting and linking
/// from the same test is what keeps the link line and the module list in step
/// (the failure mode the Linux audio list below already documents).
fn codec_modules() -> Vec<(&'static str, &'static str)> {
    CODEC_MODULES
        .iter()
        .filter(|(_, header, _)| have_header(header))
        .map(|(module, _, lib)| (*module, *lib))
        .collect()
}

/// Include roots baresip's `find_path` searches, plus Homebrew's prefix —
/// which is where both of these live on macOS and is not one of the defaults.
fn include_roots() -> Vec<PathBuf> {
    let mut roots = vec![
        PathBuf::from("/usr/local/include"),
        PathBuf::from("/usr/include"),
    ];
    if let Some(prefix) = brew_prefix(None) {
        roots.push(prefix.join("include"));
    }
    roots
}

fn have_header(header: &str) -> bool {
    include_roots()
        .iter()
        .any(|root| root.join(header).is_file())
}

/// `brew --prefix [formula]`, if Homebrew is installed.
fn brew_prefix(formula: Option<&str>) -> Option<PathBuf> {
    let mut cmd = Command::new("brew");
    cmd.arg("--prefix");
    if let Some(f) = formula {
        cmd.arg(f);
    }
    let out = cmd.output().ok()?;
    if !out.status.success() {
        return None;
    }
    let s = String::from_utf8(out.stdout).ok()?.trim().to_string();
    if s.is_empty() {
        None
    } else {
        Some(PathBuf::from(s))
    }
}

/// Bump when any input to `generate_bindings` changes, so the stamp check
/// below regenerates bindings without rebuilding the C libraries.
const BINDINGS_VERSION: u32 = 7;

fn main() {
    // macOS-only C helper: CoreAudio device enumeration runs in C because
    // the HAL answers device UID/stream properties to clang clients but
    // reports them unknown to rustc-compiled ones (see the .c file header).
    #[cfg(target_os = "macos")]
    {
        println!("cargo:rerun-if-changed=src/audio_dev_coreaudio.c");
        cc::Build::new()
            .file("src/audio_dev_coreaudio.c")
            // The streams fallback property is deprecated; silence the warning.
            .flag_if_supported("-Wno-deprecated-declarations")
            .compile("audio_dev_coreaudio");
    }
    println!("cargo:rerun-if-changed=build.rs");
    let out = PathBuf::from(std::env::var("OUT_DIR").unwrap());
    let install = out.join("install");
    let marker = install.join("lib").join("libbaresip.a");
    let stamp = install.join("build-config.txt");
    // Include the deployment target in the stamp so a target change forces
    // a full C rebuild (avoids linker warnings from a mismatched .a).
    let deployment_target =
        std::env::var("MACOSX_DEPLOYMENT_TARGET").unwrap_or_else(|_| "15.0".to_string());
    let lib_config = format!(
        "re={RE_VERSION} baresip={BARESIP_VERSION} modules={} macos={deployment_target}",
        modules()
    );
    let stamp_content = std::fs::read_to_string(&stamp).unwrap_or_default();

    // Fast path: lib and bindings both current.
    if stamp_content == format!("{lib_config} bindings={BINDINGS_VERSION}")
        && out.join("bindings.rs").exists()
    {
        write_share_path(&out, &install);
        emit_links(&install);
        return;
    }
    // Lib current, only bindings inputs changed: skip the C rebuild.
    if marker.exists() && stamp_content.starts_with(&lib_config) {
        generate_bindings(&install, &out);
        write_share_path(&out, &install);
        std::fs::write(&stamp, format!("{lib_config} bindings={BINDINGS_VERSION}"))
            .expect("could not write build stamp");
        emit_links(&install);
        return;
    }

    let src_dir = out.join("src");
    std::fs::create_dir_all(&src_dir).unwrap();

    let re_src = fetch(&src_dir, "re", RE_VERSION);
    let baresip_src = fetch(&src_dir, "baresip", BARESIP_VERSION);

    // 1. libre (static only, no shared).
    let mut re_cfg = cmake::Config::new(&re_src);
    re_cfg
        .define("LIBRE_BUILD_SHARED", "OFF")
        .define("LIBRE_BUILD_STATIC", "ON")
        .define("CMAKE_BUILD_TYPE", "Release")
        .define("CMAKE_INSTALL_PREFIX", install.to_str().unwrap())
        .define("CMAKE_OSX_DEPLOYMENT_TARGET", &deployment_target)
        .out_dir(out.join("build-re"));
    re_cfg.define("OPENSSL_ROOT_DIR", openssl_root());
    re_cfg.build();

    // 2. baresip (static lib + minimal modules baked in).
    let mut bs_cfg = cmake::Config::new(&baresip_src);
    bs_cfg
        .define("STATIC", "ON")
        .define("MODULES", modules())
        .define("CMAKE_BUILD_TYPE", "Release")
        .define("CMAKE_INSTALL_PREFIX", install.to_str().unwrap())
        .define("CMAKE_PREFIX_PATH", install.to_str().unwrap())
        .define("CMAKE_OSX_DEPLOYMENT_TARGET", &deployment_target)
        .out_dir(out.join("build-baresip"));
    bs_cfg.define("OPENSSL_ROOT_DIR", openssl_root());
    // Homebrew's prefix is not among the paths baresip's FindOPUS and
    // FindSPANDSP search, and both honour a `<NAME>_HINTS` variable.
    if let Some(prefix) = brew_prefix(Some("opus")) {
        bs_cfg.define("OPUS_HINTS", prefix.to_str().unwrap());
    }
    if let Some(prefix) = brew_prefix(Some("spandsp")) {
        bs_cfg.define("SPANDSP_HINTS", prefix.to_str().unwrap());
    }
    bs_cfg.build();
    // `cmake --install` step: the `cmake` crate only builds, so install
    // each project explicitly.
    for dir in ["build-re", "build-baresip"] {
        let status = Command::new("cmake")
            .args(["--install", out.join(dir).join("build").to_str().unwrap()])
            .status()
            .expect("cmake --install failed to run");
        assert!(status.success(), "cmake --install failed in {dir}");
    }

    assert!(marker.exists(), "expected {} after build", marker.display());
    std::fs::write(&stamp, format!("{lib_config} bindings={BINDINGS_VERSION}"))
        .expect("could not write build stamp");
    generate_bindings(&install, &out);
    write_share_path(&out, &install);
    emit_links(&install);

    println!(
        "cargo:warning=baresip {} + libre {} built statically",
        BARESIP_VERSION, RE_VERSION
    );
}

/// Source dir handed to us by the build system, for builds with no network.
///
/// Flatpak's builder unpacks every tarball named in the manifest before the
/// build starts, and distro builders vendor the same way, so the pinned
/// sources are already on disk and `curl` could only fail. The directory is
/// named `<project>-<version>` by the manifest's `dest`, and the name is
/// checked so a stale seed cannot pass for the pinned version.
fn seeded(project: &str, version: &str) -> Option<PathBuf> {
    let var = if project == "re" {
        "LIBRE_SRC_DIR"
    } else {
        "BARESIP_SRC_DIR"
    };
    println!("cargo:rerun-if-env-changed={var}");
    let dir = PathBuf::from(std::env::var(var).ok()?);
    let name = dir
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    assert!(
        name.ends_with(&format!("-{version}")),
        "{var}={} does not name {project} {version} (expected a directory ending in -{version})",
        dir.display()
    );
    assert!(
        dir.join("CMakeLists.txt").exists(),
        "{var}={} is not a source checkout",
        dir.display()
    );
    Some(dir)
}

/// Download + extract `project` tarball into `src_dir`, return source dir.
fn fetch(src_dir: &Path, project: &str, version: &str) -> PathBuf {
    if let Some(dir) = seeded(project, version) {
        return dir;
    }
    let dir = src_dir.join(format!("{project}-{version}"));
    if dir.join("CMakeLists.txt").exists() {
        return dir;
    }
    let url = format!("https://github.com/baresip/{project}/archive/refs/tags/v{version}.tar.gz");
    let tgz = src_dir.join(format!("{project}-{version}.tar.gz"));
    if !tgz.exists() {
        let status = Command::new("curl")
            .args(["-fSL", "-o", tgz.to_str().unwrap(), &url])
            .status()
            .expect("curl failed to run (is curl installed?)");
        assert!(status.success(), "download failed: {url}");
    }
    let status = Command::new("tar")
        .args([
            "-xzf",
            tgz.to_str().unwrap(),
            "-C",
            src_dir.to_str().unwrap(),
        ])
        .status()
        .expect("tar failed to run");
    assert!(status.success(), "extract failed: {}", tgz.display());
    assert!(dir.join("CMakeLists.txt").exists(), "bad tarball layout");
    dir
}

/// OpenSSL prefix from the one shared chain (env -> brew -> arch-aware
/// default); see `src/openssl_prefix.rs`.
fn openssl_root() -> String {
    openssl_prefix::openssl_root_dir()
}

/// Generate Rust bindings for baresip's public header.
///
/// `baresip.h` uses `bool`/`uint32_t` bare and expects libre's `re.h` to be
/// included first (as baresip's own sources do), so bindgen parses a small
/// wrapper header instead of `baresip.h` directly.
fn generate_bindings(install: &Path, out: &Path) {
    let header = install.join("include").join("baresip.h");
    assert!(header.exists(), "missing {}", header.display());
    let wrapper = out.join("wrapper.h");
    std::fs::write(
        &wrapper,
        "#include <stdbool.h>\n
        #include <stdint.h>\n
        #include <re/re.h>\n
        #include <baresip.h>\n",
    )
    .expect("could not write wrapper header");
    let mut builder = bindgen::Builder::default()
        .header(wrapper.to_str().unwrap())
        // C comments convert to doc-tests that don't compile; -sys docs
        // belong on the hand-written safe wrapper instead.
        .generate_comments(false)
        .parse_callbacks(Box::new(bindgen::CargoCallbacks::new()))
        .allowlist_function("baresip_.*")
        .allowlist_function("bevent_.*")
        .allowlist_function("uag_.*")
        .allowlist_function("ua_.*")
        .allowlist_function("call_.*")
        .allowlist_function("account_.*")
        .allowlist_function("conf_.*")
        .allowlist_function("audio_.*")
        // Live call quality: `stream_metric_get_*`, `stream_jbuf_stats`,
        // `stream_is_secure`, and `stream_rtcp_stats`.
        .allowlist_function("stream_.*")
        .allowlist_function("libre_.*")
        .allowlist_function("mem_.*")
        .allowlist_function("mqueue_.*")
        .allowlist_function("re_.*")
        // Presence subscriptions (presence-mwi spec): the subscriber half of
        // re_sipevent only — `sipevent_.*` would also bind the notifier and
        // publisher entry points, which this crate never calls.
        .allowlist_function("sipevent_subscribe")
        // Every in-dialog NOTIFY has to be answered 200 OK; sipevent leaves
        // that reply to the notify handler.
        .allowlist_function("sip_treply")
        .allowlist_function("module_.*")
        .allowlist_type(".*")
        .clang_arg(format!("-I{}", install.join("include").display()));
    builder = builder.clang_arg(format!("-I{}/include", openssl_root()));
    let bindings = builder.generate().expect("bindgen failed");
    bindings
        .write_to_file(out.join("bindings.rs"))
        .expect("could not write bindings");
}

fn emit_links(install: &Path) {
    let lib = install.join("lib");
    println!("cargo:rustc-link-search=native={}", lib.display());
    println!("cargo:rustc-link-lib=static=baresip");
    println!("cargo:rustc-link-lib=static=re");
    println!("cargo:rustc-link-search=native={}/lib", openssl_root());
    println!("cargo:rustc-link-lib=ssl");
    println!("cargo:rustc-link-lib=crypto");
    // libre's crc32 calls into zlib; its resolver uses libresolv on unix.
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        println!("cargo:rustc-link-lib=z");
        println!("cargo:rustc-link-lib=resolv");
    }
    // Linux audio backends compiled in above need their system libs.
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("linux") {
        for (_, link, _) in linux_audio() {
            println!("cargo:rustc-link-lib={link}");
        }
    }
    // Codec modules compiled in above link their third-party libraries. A
    // static archive records no transitive dependencies, so they are named
    // here — the same reason the Linux audio backends are.
    for (_, lib) in codec_modules() {
        println!("cargo:rustc-link-lib={lib}");
    }
    // ...and the same modules, by name, for the config that *loads* them.
    // baresip only loads the modules its config names, so a codec that is
    // built but not named here sits in the archive and never registers — with
    // no error anywhere. Emitting the list from the one computation that
    // decided to build them is what keeps the two in step.
    //
    // `rustc-env` puts it where this crate's `CODEC_MODULES` const reads it.
    let codecs = codec_modules()
        .iter()
        .map(|(module, _)| *module)
        .collect::<Vec<_>>()
        .join(";");
    println!("cargo:rustc-env=BARESIP_CODEC_MODULES={codecs}");
    // The base module list, for the test that every compiled-in module is
    // loadable by name (a module in the archive but unknown to the static
    // registry is silently absent from the engine).
    println!("cargo:rustc-env=BARESIP_MODULES={}", modules());
    println!("cargo:root={}", install.display());
    // Dependents read `env!("DEP_BARESIP_SHARE")` to install/serve the
    // ringtone (menu module plays `audio_path`-relative files).
    println!("cargo:share={}", install.join("share").display());

    // macOS system frameworks for audiounit/CoreAudio + networking.
    // NOTE: `cfg!` sees the build-script host, so read the target instead.
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("macos") {
        for fw in [
            "AudioToolbox",
            "CoreAudio",
            "CoreFoundation",
            "SystemConfiguration",
        ] {
            println!("cargo:rustc-link-lib=framework={fw}");
        }
    }
}

/// Record the share dir so the lib can bake `audio_path` without DEP_* env
/// vars (those only reach dependent crates' build scripts). Written under
/// OUT_DIR and read via include! at compile time.
fn write_share_path(out: &Path, install: &Path) {
    let share = install.join("share").join("baresip");
    assert!(
        share.join("ring.wav").exists(),
        "expected {share:?}/ring.wav"
    );
    // The doc comment matters: the crate sets `#![warn(missing_docs)]` and
    // this file is `include!`d, so a bare const fails the lint.
    std::fs::write(
        out.join("share_path.rs"),
        format!(
            "/// Baresip's share dir, installed by this build (ring.wav et al).\n\
             pub const SHARE_DIR: &str = {:?};\n",
            share.display()
        ),
    )
    .expect("could not write share_path.rs");
}
