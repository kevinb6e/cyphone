//! Every module this build compiled in, as the engine sees it.
//!
//! The build script gives cmake one module list and the engine's config
//! another; when they disagree the module sits in the archive and is silently
//! absent from the running engine — no error anywhere, the feature simply
//! never happens. This test asks baresip to load each compiled-in name:
//! either it loads now, or it was already loaded from the engine's config.
//! Anything else means the static registry never saw it.
//!
//! One engine per process (baresip's module init runs once), so this file
//! holds one test and starts its own binary — same shape as `tests/codecs.rs`.

use std::os::raw::c_int;

use baresip_sys::{ffi, Baresip, StartOptions, EALREADY, MODULES};

/// `ENOENT`: the loader found no static module by that name and fell through
/// to `dlopen`, which fails the same way — the only answer that means "this
/// build does not contain the module". Any other error is the module's own
/// `init` refusing (e.g. `stdio` needs the config to enable it) and still
/// proves the registry knows it.
#[cfg(target_os = "linux")]
const ENOENT: c_int = 2;
#[cfg(target_os = "macos")]
const ENOENT: c_int = 2;

type LoadErrno = c_int;

fn load(name: &str) -> LoadErrno {
    let path = c".";
    let file = std::ffi::CString::new(format!("{name}.so")).expect("module names are literals");
    // SAFETY: `path` outlives the call; the loader only reads both strings.
    unsafe { ffi::module_load(path.as_ptr(), file.as_ptr()) }
}

#[test]
fn every_compiled_module_is_loadable_by_name() {
    // Starting the engine loads the modules its config names. `mwi` is asked
    // for here because the shipped config does not name it (see
    // `src/features.rs` in core); this test is about the module registry, not
    // about what a shipped build loads.
    let _engine = Baresip::start_with_options(StartOptions {
        mwi: true,
        ..Default::default()
    })
    .expect("baresip should start");

    // The one the app's behaviour depends on must already be loaded by the
    // config, not merely compiled in.
    assert_eq!(
        load("mwi"),
        EALREADY,
        "the mwi module must be named in the engine config: it carries the \
         message-summary subscription"
    );

    let mut problems = Vec::new();
    for name in MODULES.split(';').filter(|m| !m.is_empty()) {
        if load(name) == ENOENT {
            problems.push(format!("{name}: not compiled in"));
        }
    }
    assert!(
        problems.is_empty(),
        "compiled-in modules the static registry does not know: {problems:?}"
    );
}
