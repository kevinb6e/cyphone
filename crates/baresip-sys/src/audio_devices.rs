//! macOS audio-device enumeration + default-device routing (5.4).
//!
//! The vendored baresip `audiounit` module ignores device names and always
//! streams the system *default* input/output (see modules/audiounit in the
//! pinned baresip 4.11 tree: `(void)device;` in player.c/recorder.c). So the
//! softphone cannot point baresip at an arbitrary device directly. Instead
//! this module lists devices for the UI and lets the app promote the chosen
//! devices to the OS default input/output; baresip binds that default when
//! a source/player stream is (re)created.
//!
//! One catch the picker must honor: an *open* AudioUnit stream stays bound
//! to the device it was created on — changing the OS default afterwards
//! does not move live call audio. After promoting, the app must restart the
//! call's source/player (`Baresip::reaudio`, via `audio_set_source` /
//! `audio_set_player`) so the fresh streams bind the new default. The same
//! restart is the unplug-mid-call recovery: re-promote (or clear to the OS
//! default) and restart, and audio resumes on a live device.
//!
//! The CoreAudio work runs in C (`audio_dev_coreaudio.c`, built by
//! `build.rs`): on this host the HAL answers device UID/stream properties
//! to clang-compiled clients but reports them as unknown to rustc-compiled
//! ones, so the enumeration must live in the C helper. All `unsafe` is
//! quarantined here in `baresip-sys` (repo rule); the public surface below
//! is safe and converts the flat C records into owned Rust values.
//!
//! Device *names* are the identity the picker persists and matches on.

use std::ffi::{c_char, c_int, c_void};

#[link(name = "CoreAudio", kind = "framework")]
extern "C" {}

#[link(name = "CoreFoundation", kind = "framework")]
extern "C" {
    fn sp_audio_list(devs: *mut SpDev, cap: c_int) -> c_int;
    fn sp_audio_default_name(input: c_int, buf: *mut c_char, cap: usize) -> c_int;
    fn sp_audio_set_default(input: *const c_char, output: *const c_char) -> c_int;
    fn sp_audio_watch(cb: extern "C" fn(*mut c_void), ctx: *mut c_void);
    fn sp_audio_unwatch();
}
/// Flat C record produced by the helper (see `audio_dev_coreaudio.c`).
#[derive(Clone)]
#[repr(C)]
struct SpDev {
    name: [c_char; 256],
    has_input: c_int,
    has_output: c_int,
    is_default_input: c_int,
    is_default_output: c_int,
}

/// One audio device on the system, as the UI picker needs it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AudioDeviceInfo {
    /// Human-readable name; the identity the picker persists and matches on.
    pub name: String,
    /// Device can serve as a microphone source.
    pub has_input: bool,
    /// Device can serve as a speaker/player.
    pub has_output: bool,
    /// Currently the system default input (mic).
    pub is_default_input: bool,
    /// Currently the system default output (speaker).
    pub is_default_output: bool,
}

fn cstr(buf: &[c_char]) -> String {
    let end = buf.iter().position(|&b| b == 0).unwrap_or(buf.len());
    let bytes: Vec<u8> = buf[..end].iter().map(|&b| b as u8).collect();
    String::from_utf8_lossy(&bytes).into_owned()
}
fn from_sp(dev: &SpDev) -> AudioDeviceInfo {
    let name = cstr(&dev.name);
    AudioDeviceInfo {
        name,
        has_input: dev.has_input != 0,
        has_output: dev.has_output != 0,
        is_default_input: dev.is_default_input != 0,
        is_default_output: dev.is_default_output != 0,
    }
}

/// Enumerate every audio device with its name, direction and default flags.
pub fn audio_device_list() -> Result<Vec<AudioDeviceInfo>, String> {
    let mut raw = vec![
        SpDev {
            name: [0; 256],
            has_input: 0,
            has_output: 0,
            is_default_input: 0,
            is_default_output: 0,
        };
        64
    ];
    let count = unsafe { sp_audio_list(raw.as_mut_ptr(), 64) };
    if count < 0 {
        return Err("CoreAudio device enumeration failed".into());
    }
    Ok(raw
        .iter()
        .take(count as usize)
        .map(from_sp)
        .filter(|d| d.has_input || d.has_output)
        .collect())
}

/// Name of the current default input (`input: true`) or output device.
pub fn audio_default_name(input: bool) -> Result<Option<String>, String> {
    let mut buf = [0 as c_char; 256];
    let st = unsafe { sp_audio_default_name(input as c_int, buf.as_mut_ptr(), buf.len()) };
    if st != 0 {
        return Ok(None);
    }
    let name = cstr(&buf);
    Ok((!name.is_empty()).then_some(name))
}

/// Promote the given devices to the OS default input/output. `None` leaves
/// that direction untouched; `Some(name)` must name an existing device that
/// supports the direction (otherwise the call fails and nothing changes).
pub fn audio_set_default(input: Option<&str>, output: Option<&str>) -> Result<(), String> {
    let to_c = |s: Option<&str>| -> Option<std::ffi::CString> {
        s.and_then(|v| std::ffi::CString::new(v).ok())
    };
    let input_c = to_c(input);
    let output_c = to_c(output);
    let st = unsafe {
        sp_audio_set_default(
            input_c
                .as_ref()
                .map(|c| c.as_ptr())
                .unwrap_or(std::ptr::null()),
            output_c
                .as_ref()
                .map(|c| c.as_ptr())
                .unwrap_or(std::ptr::null()),
        )
    };
    if st != 0 {
        return Err("cannot set the audio device (it may have been unplugged)".into());
    }
    Ok(())
}

/// Fires on a CoreAudio thread: must not block, a channel send is plenty.
extern "C" fn tramp(ctx: *mut c_void) {
    let f = unsafe { &*(ctx as *const Box<dyn Fn() + Send + Sync>) };
    f();
}

/// Watches the system default input/output devices: the callback runs
/// whenever either default changes (user switch in System Settings, device
/// unplug/replug). Unregisters on drop — drop before freeing anything the
/// callback touches. Process-single: one watcher at a time.
pub struct DefaultDeviceWatcher {
    _private: (),
}

impl DefaultDeviceWatcher {
    /// Start watching; `cb` runs on a CoreAudio thread on every default
    /// input/output change. `cb` must not block — send on a channel.
    pub fn watch(cb: impl Fn() + Send + Sync + 'static) -> Self {
        let erased: Box<Box<dyn Fn() + Send + Sync>> = Box::new(Box::new(cb));
        // Thin pointer to the inner box, read back as the same type by the
        // trampoline. Deliberately leaked: CoreAudio may still be running
        // the callback when `Drop` unregisters (there is no
        // sync-with-listeners API), so freeing it would be a use-after-free
        // race. Process-single watcher, so the leak is bounded.
        let ptr = Box::into_raw(erased) as *mut c_void;
        unsafe { sp_audio_watch(tramp, ptr) };
        Self { _private: () }
    }
}

impl Drop for DefaultDeviceWatcher {
    fn drop(&mut self) {
        unsafe { sp_audio_unwatch() };
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // Real-hardware tests (repo convention): ignored by default, run
    // explicitly on a Mac with audio devices.
    #[test]
    #[ignore = "requires real CoreAudio devices"]
    fn device_list_is_sane_on_macos() {
        let devices = audio_device_list().expect("device list");
        assert!(!devices.is_empty(), "a Mac always has audio devices");
        for d in &devices {
            assert!(!d.name.is_empty());
            assert!(d.has_input || d.has_output);
        }
        assert!(
            devices.iter().any(|d| d.is_default_input),
            "some device must be the default input"
        );
        assert!(
            devices.iter().any(|d| d.is_default_output),
            "some device must be the default output"
        );
    }

    #[test]
    #[ignore = "requires real CoreAudio devices"]
    fn default_name_roundtrips() {
        assert!(
            audio_default_name(true)
                .expect("default input name")
                .is_some(),
            "there is always a default input"
        );
        assert!(
            audio_default_name(false)
                .expect("default output name")
                .is_some(),
            "there is always a default output"
        );
    }
}
