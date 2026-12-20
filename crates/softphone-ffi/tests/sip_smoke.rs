//! Live SIP smoke test: real engine against a SIP server.
//!
//! Verifies the FFI + baresip path end-to-end (the foundation for the
//! linux-native-development change). Uses the real `softphone_create`
//! engine, registers, places an echo call, and checks recents.
//!
//! Credentials come from env vars and nothing is committed as a fallback:
//!   SIP_SERVER, SIP_USER, SIP_PASS, SIP_ECHO_DEST
//! With any of the first three unset the test skips instead of dialing a
//! default server.
//!
//! Run with:
//!   SIP_SERVER=… SIP_USER=… SIP_PASS=… \
//!     cargo test -p softphone-ffi --test sip_smoke -- --ignored --nocapture

use std::ffi::{CStr, CString};
use std::time::{Duration, Instant};

use softphone_ffi::{
    softphone_create, softphone_destroy, softphone_free_string, softphone_hangup,
    softphone_place_call, softphone_recent_calls, softphone_register, softphone_snapshot,
};

/// The environment value, or `None`: a live test has no defaults to fall
/// back on, because a fallback would be a server nobody chose to call.
fn env_value(key: &str) -> Option<String> {
    std::env::var(key).ok().filter(|v| !v.trim().is_empty())
}

fn temp_dir(tag: &str) -> std::path::PathBuf {
    let d = std::env::temp_dir().join(format!("softphone-sip-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    d
}

/// Read an owned FFI string (frees the C memory).
fn read_str(p: *mut std::ffi::c_char) -> String {
    assert!(!p.is_null(), "FFI returned null");
    let s = unsafe { CStr::from_ptr(p) }.to_string_lossy().into_owned();
    softphone_free_string(p);
    s
}

fn wait_for<F>(mut f: F, timeout: Duration)
where
    F: FnMut() -> bool,
{
    let deadline = Instant::now() + timeout;
    while Instant::now() < deadline {
        if f() {
            return;
        }
        std::thread::sleep(Duration::from_millis(25));
    }
    panic!("timed out after {timeout:?}");
}

#[ignore = "needs a live SIP server (SIP_SERVER, SIP_USER, SIP_PASS)"]
#[test]
fn register_and_echo_call() {
    let (Some(server), Some(user), Some(pass)) = (
        env_value("SIP_SERVER"),
        env_value("SIP_USER"),
        env_value("SIP_PASS"),
    ) else {
        eprintln!("SKIP: set SIP_SERVER, SIP_USER and SIP_PASS to run this");
        return;
    };
    let echo = env_value("SIP_ECHO_DEST").unwrap_or_else(|| "600".into());

    let dir = temp_dir("smoke");
    let dir_c = CString::new(dir.to_str().unwrap()).unwrap();
    let handle = softphone_create(dir_c.as_ptr());
    assert!(!handle.is_null(), "softphone_create must succeed");

    // Register.
    let form = serde_json::json!({
        "server": server,
        "username": user,
        "password": pass,
        "displayName": "SmokeTest",
        "transport": "udp",
        "stunServer": null,
    });
    let form_c = CString::new(form.to_string()).unwrap();
    let r = read_str(softphone_register(handle, form_c.as_ptr()));
    assert!(r.contains("\"ok\""), "register must succeed, got {r}");

    // Wait for Registered (plural snapshot; serde tag = lowercase variant
    // name, ids address the verbs).
    let ua = {
        let mut ua = None;
        wait_for(
            || {
                let snap = read_str(softphone_snapshot(handle));
                let v: serde_json::Value = serde_json::from_str(&snap).unwrap_or_default();
                let empty = Vec::new();
                let registered = v["ok"]["accounts"]
                    .as_array()
                    .unwrap_or(&empty)
                    .iter()
                    .find(|a| a["state"]["kind"].as_str() == Some("registered"));
                match registered {
                    Some(a) => {
                        ua = Some(a["id"].as_str().unwrap_or("").to_string());
                        true
                    }
                    None => false,
                }
            },
            Duration::from_secs(10),
        );
        ua.expect("account reached registered")
    };

    // Place echo call from the registered account; the reply carries the
    // new call token, which hang-up addresses.
    let dest = format!("sip:{echo}@{server}");
    let dest_c = CString::new(dest.clone()).unwrap();
    let ua_c = CString::new(ua.clone()).unwrap();
    let r = read_str(softphone_place_call(handle, ua_c.as_ptr(), dest_c.as_ptr()));
    assert!(r.contains("\"ok\""), "place_call must succeed, got {r}");
    let call: String = serde_json::from_str::<serde_json::Value>(&r).unwrap()["ok"]
        .as_str()
        .expect("call token")
        .to_string();

    // Wait for Active on that call id.
    wait_for(
        || {
            let snap = read_str(softphone_snapshot(handle));
            let v: serde_json::Value = serde_json::from_str(&snap).unwrap_or_default();
            v["ok"]["calls"].as_array().is_some_and(|calls| {
                calls.iter().any(|c| {
                    c["id"].as_str() == Some(call.as_str())
                        && c["state"]["kind"].as_str() == Some("active")
                })
            })
        },
        Duration::from_secs(10),
    );

    // Let the echo run briefly.
    std::thread::sleep(Duration::from_secs(2));

    // Hang up the call by id.
    let call_c = CString::new(call.clone()).unwrap();
    let r = read_str(softphone_hangup(handle, call_c.as_ptr()));
    assert!(r.contains("\"ok\""), "hangup must succeed, got {r}");

    // Wait for the call to end (ended, not idle).
    wait_for(
        || {
            let snap = read_str(softphone_snapshot(handle));
            let v: serde_json::Value = serde_json::from_str(&snap).unwrap_or_default();
            v["ok"]["calls"].as_array().is_some_and(|calls| {
                calls.iter().any(|c| {
                    c["id"].as_str() == Some(call.as_str())
                        && c["state"]["kind"].as_str() == Some("ended")
                })
            })
        },
        Duration::from_secs(5),
    );

    // Recents has the call.
    let recent = read_str(softphone_recent_calls(handle, 10));
    eprintln!("RECENTS: {recent}");
    assert!(
        recent.contains("\"ok\""),
        "recents must succeed, got {recent}"
    );
    assert!(
        recent.contains("\"peer\""),
        "recents must contain a peer, got {recent}"
    );

    softphone_destroy(handle);
    // Keep dir for debugging: inspect DB contents.
    eprintln!("CONFIG DIR: {}", dir.display());
    // let _ = std::fs::remove_dir_all(&dir);
}
