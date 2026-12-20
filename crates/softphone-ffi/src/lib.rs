//! `softphone-ffi`: stable C ABI boundary over `softphone-core`.
//!
//! Design (native-apple-clients Decision 1-3): hand-rolled `extern "C"` with
//! an opaque [`PhoneHandle`] behind it. No logic lives here — every call
//! crosses onto a dedicated owner thread over an `mpsc` channel (the
//! `PhoneHost` pattern from `app/src-tauri`), which also runs the 200 ms
//! poll loop and stashes events in order for `poll_events`.
//!
//! Payloads cross as JSON in the same shape as the Tauri web UI
//! (`UiSnapshot`/`UiEvent` field names), so Swift mirrors the web UI. The
//! multi-account shape is plural and id-addressed (multi-account-port
//! design.md): snapshots carry `accounts`/`calls` with engine ids, and the
//! account/call verbs take those ids as decimal strings. Strings are owned:
//! free them with [`softphone_free_string`]. No `unsafe` escapes this
//! crate's C surface; above it is safe Rust.

use std::ffi::{c_char, CStr, CString};
use std::path::{Path, PathBuf};
#[cfg(any(test, feature = "test-support"))]
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::mpsc::{channel, Receiver, RecvTimeoutError, Sender};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use serde::Serialize;
use softphone_core::config::AccountConfig;
use softphone_core::engine::{AudioMode, CallId, EngineOptions, UAId};
use softphone_core::persistence::{self, AccountForm, AccountSettings, PasswordStore};
use softphone_core::phone::Phone;

/// FFI boundary version. Bump major on any breaking change (spec).
pub const FFI_VERSION: u32 = 1;

/// Idle sleep between poll ticks when nothing is happening (same as `PhoneHost`).
const POLL_SLEEP: Duration = Duration::from_millis(200);

/// Max buffered events for a consumer that stops polling. Realistic loads
/// (state changes only, a slow trickle) never come close; beyond the cap the
/// oldest events drop and the consumer recovers via `snapshot()`. Bounds
/// memory for a wedged consumer (spec: never block the core).
const MAX_PENDING_EVENTS: usize = 4096;

/// Live owner threads, so the leak test can assert destroy joins them.
#[cfg(any(test, feature = "test-support"))]
static LIVE_THREADS: AtomicUsize = AtomicUsize::new(0);

/// Number of owner threads currently alive (test support).
#[cfg(any(test, feature = "test-support"))]
#[doc(hidden)]
pub fn live_owner_threads() -> usize {
    LIVE_THREADS.load(Ordering::Relaxed)
}

mod dto;
mod handle;

pub use dto::*;
#[cfg(any(test, feature = "test-support"))]
#[doc(hidden)]
pub use handle::{MemStore, NullEngine};
pub use handle::{PhoneHandle, PhoneHandleOut};
// Crate-internal helpers the extern "C" functions below reach via the root.
pub(crate) use dto::{dto_to_stored, event_of, merged_to_dto, snapshot_dto};
pub(crate) use handle::{
    c_str, envelope_json, handle_ref, panic_message, result_json, set_last_error, with_handle,
    LAST_ERROR,
};

/// Panic guard for every `extern "C"` entry point: a panic is caught,
/// recorded in `softphone_last_error`, and turned into `$fallback` —
/// unwinding out of an `extern "C"` fn aborts the host process, so it must
/// never escape these functions. Safe code only; the crate's `unsafe` stays
/// behind `handle_ref` / `softphone_destroy`.
macro_rules! ffi_guard {
    ($body:expr, $fallback:expr) => {
        match std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| $body)) {
            Ok(v) => v,
            Err(payload) => {
                let msg = panic_message(payload);
                set_last_error(format!("panic: {msg}"));
                $fallback
            }
        }
    };
}

fn id_from_str(s: &str) -> Result<persistence::AccountId, String> {
    persistence::AccountId::parse_str(s).map_err(|e| format!("bad account id {s:?}: {e}"))
}

/// Take the last `softphone_create` failure reason on this thread (owned;
/// free with `softphone_free_string`). Null when there was none.
#[no_mangle]
pub extern "C" fn softphone_last_error() -> *mut c_char {
    ffi_guard!(
        {
            LAST_ERROR.with(|e| match e.borrow_mut().take() {
                Some(s) => s.into_raw(),
                None => std::ptr::null_mut(),
            })
        },
        result_json::<()>(Err("internal error: panic".into()))
    )
}

/// Free a string returned by this library. Stays a safe `extern "C"` fn on
/// purpose (C `free` semantics: null is a no-op, callable from Swift with
/// no `unsafe` block on the Rust side).
#[allow(clippy::not_unsafe_ptr_arg_deref)]
#[no_mangle]
pub extern "C" fn softphone_free_string(s: *mut c_char) {
    ffi_guard!(
        {
            if s.is_null() {
                return;
            }
            unsafe {
                drop(CString::from_raw(s));
            }
        },
        ()
    )
}

/// FFI boundary version (spec: versioned boundary).
#[no_mangle]
pub extern "C" fn softphone_version() -> u32 {
    ffi_guard!({ FFI_VERSION }, 0)
}

/// Create a phone against `config_dir` (UTF-8 path). Null on failure (engine
/// start or thread spawn); read the reason with `softphone_last_error`.
#[no_mangle]
pub extern "C" fn softphone_create(config_dir: *const c_char) -> *mut PhoneHandleOut {
    ffi_guard!(
        {
            let r = c_str(config_dir).and_then(|dir| PhoneHandle::spawn(PathBuf::from(dir)));
            match r {
                Ok(h) => Box::into_raw(Box::new(h)) as *mut PhoneHandleOut,
                Err(e) => {
                    set_last_error(e.clone());
                    eprintln!("[ffi] softphone_create: {e}");
                    std::ptr::null_mut()
                }
            }
        },
        std::ptr::null_mut()
    )
}

/// Destroy a phone: unregister every live line, stop the engine, join the
/// owner thread. Null is a no-op (so Swift `deinit` stays total).
#[no_mangle]
pub extern "C" fn softphone_destroy(handle: *mut PhoneHandleOut) {
    ffi_guard!(
        {
            if handle.is_null() {
                return;
            }
            let h: Box<PhoneHandle> = unsafe { Box::from_raw(handle as *mut PhoneHandle) };
            h.shutdown();
        },
        ()
    )
}

#[no_mangle]
pub extern "C" fn softphone_snapshot(handle: *const PhoneHandleOut) -> *mut c_char {
    ffi_guard!(
        { with_handle(handle, |h| envelope_json(h.snapshot())) },
        result_json::<()>(Err("internal error: panic".into()))
    )
}

#[no_mangle]
pub extern "C" fn softphone_poll_events(handle: *const PhoneHandleOut) -> *mut c_char {
    ffi_guard!(
        { with_handle(handle, |h| envelope_json(h.poll_events())) },
        result_json::<()>(Err("internal error: panic".into()))
    )
}

/// Deregister the named account (by engine handle). The other live lines
/// are untouched (multi-account spec).
#[no_mangle]
pub extern "C" fn softphone_unregister(
    handle: *const PhoneHandleOut,
    ua: *const c_char,
) -> *mut c_char {
    ffi_guard!(
        {
            let Some(h) = handle_ref(handle) else {
                return result_json::<()>(Err("null handle".into()));
            };
            let r = c_str(ua).and_then(|ua| h.unregister(&ua));
            result_json(r)
        },
        result_json::<()>(Err("internal error: panic".into()))
    )
}

/// Answer the named ringing call (`call` = decimal call id from the
/// snapshot/events).
#[no_mangle]
pub extern "C" fn softphone_answer(
    handle: *const PhoneHandleOut,
    call: *const c_char,
) -> *mut c_char {
    ffi_guard!(
        {
            let Some(h) = handle_ref(handle) else {
                return result_json::<()>(Err("null handle".into()));
            };
            let r = c_str(call).and_then(|c| h.answer(&c));
            result_json(r)
        },
        result_json::<()>(Err("internal error: panic".into()))
    )
}

#[no_mangle]
pub extern "C" fn softphone_reject(
    handle: *const PhoneHandleOut,
    call: *const c_char,
) -> *mut c_char {
    ffi_guard!(
        {
            let Some(h) = handle_ref(handle) else {
                return result_json::<()>(Err("null handle".into()));
            };
            let r = c_str(call).and_then(|c| h.reject(&c));
            result_json(r)
        },
        result_json::<()>(Err("internal error: panic".into()))
    )
}

/// Hang up the named call.
#[no_mangle]
pub extern "C" fn softphone_hangup(
    handle: *const PhoneHandleOut,
    call: *const c_char,
) -> *mut c_char {
    ffi_guard!(
        {
            let Some(h) = handle_ref(handle) else {
                return result_json::<()>(Err("null handle".into()));
            };
            let r = c_str(call).and_then(|c| h.hangup(&c));
            result_json(r)
        },
        result_json::<()>(Err("internal error: panic".into()))
    )
}

#[no_mangle]
pub extern "C" fn softphone_toggle_mute(
    handle: *const PhoneHandleOut,
    call: *const c_char,
) -> *mut c_char {
    ffi_guard!(
        {
            let Some(h) = handle_ref(handle) else {
                return result_json::<()>(Err("null handle".into()));
            };
            let r = c_str(call).and_then(|c| h.toggle_mute(&c));
            result_json(r)
        },
        result_json::<()>(Err("internal error: panic".into()))
    )
}

#[no_mangle]
pub extern "C" fn softphone_toggle_hold(
    handle: *const PhoneHandleOut,
    call: *const c_char,
) -> *mut c_char {
    ffi_guard!(
        {
            let Some(h) = handle_ref(handle) else {
                return result_json::<()>(Err("null handle".into()));
            };
            let r = c_str(call).and_then(|c| h.toggle_hold(&c));
            result_json(r)
        },
        result_json::<()>(Err("internal error: panic".into()))
    )
}

#[no_mangle]
pub extern "C" fn softphone_account_settings(handle: *const PhoneHandleOut) -> *mut c_char {
    ffi_guard!(
        { with_handle(handle, |h| envelope_json(h.account_settings())) },
        result_json::<()>(Err("internal error: panic".into()))
    )
}

#[no_mangle]
pub extern "C" fn softphone_delete_account(handle: *const PhoneHandleOut) -> *mut c_char {
    ffi_guard!(
        { with_handle(handle, |h| envelope_json(h.delete_account())) },
        result_json::<()>(Err("internal error: panic".into()))
    )
}

#[no_mangle]
pub extern "C" fn softphone_list_contacts(handle: *const PhoneHandleOut) -> *mut c_char {
    ffi_guard!(
        { with_handle(handle, |h| envelope_json(h.list_contacts())) },
        result_json::<()>(Err("internal error: panic".into()))
    )
}

#[no_mangle]
pub extern "C" fn softphone_audio_devices(handle: *const PhoneHandleOut) -> *mut c_char {
    ffi_guard!(
        { with_handle(handle, |h| envelope_json(h.audio_devices())) },
        result_json::<()>(Err("internal error: panic".into()))
    )
}

#[no_mangle]
pub extern "C" fn softphone_register(
    handle: *const PhoneHandleOut,
    form_json: *const c_char,
) -> *mut c_char {
    ffi_guard!(
        {
            let Some(h) = handle_ref(handle) else {
                return result_json::<()>(Err("null handle".into()));
            };
            let r: Result<(), String> = c_str(form_json)
                .and_then(|s| {
                    serde_json::from_str::<AccountForm>(&s)
                        .map_err(|e| format!("bad account JSON: {e}"))
                })
                .and_then(|f| {
                    let password = f
                        .password
                        .map(|p| p.trim().to_string())
                        .filter(|p| !p.is_empty())
                        .ok_or_else(|| "a password is required".to_string())?;
                    Ok(AccountConfig {
                        server: f.server.trim().to_string(),
                        username: f.username.trim().to_string(),
                        password,
                        display_name: persistence::trim_opt(f.display_name),
                        transport: persistence::transport_from(&f.transport)?,
                        stun_server: persistence::trim_opt(f.stun_server),
                        // Register-only: nothing is persisted, and the shell cannot
                        // express a codec preference, so the engine's own order is
                        // used. The forwarding rules, in contrast, DO travel with
                        // the registration: a shell that sends them must have them
                        // matched live for this session.
                        codecs: Vec::new(),
                        forwarding: f.forwarding.clone().unwrap_or_default(),
                    })
                })
                .and_then(|config| h.register(config));
            result_json(r)
        },
        result_json::<()>(Err("internal error: panic".into()))
    )
}

#[no_mangle]
pub extern "C" fn softphone_save_account(
    handle: *const PhoneHandleOut,
    form_json: *const c_char,
) -> *mut c_char {
    ffi_guard!(
        {
            let Some(h) = handle_ref(handle) else {
                return result_json::<()>(Err("null handle".into()));
            };
            let r: Result<(), String> = c_str(form_json)
                .and_then(|s| {
                    serde_json::from_str::<AccountForm>(&s)
                        .map_err(|e| format!("bad account JSON: {e}"))
                })
                .and_then(|f| h.save_account(f));
            result_json(r)
        },
        result_json::<()>(Err("internal error: panic".into()))
    )
}

#[no_mangle]
pub extern "C" fn softphone_list_accounts(handle: *const PhoneHandleOut) -> *mut c_char {
    ffi_guard!(
        { with_handle(handle, |h| envelope_json(h.list_accounts())) },
        result_json::<()>(Err("internal error: panic".into()))
    )
}

#[no_mangle]
pub extern "C" fn softphone_get_account(
    handle: *const PhoneHandleOut,
    id: *const c_char,
) -> *mut c_char {
    ffi_guard!(
        {
            let Some(h) = handle_ref(handle) else {
                return result_json::<()>(Err("null handle".into()));
            };
            let r = c_str(id).and_then(|id| h.get_account(&id));
            result_json(r)
        },
        result_json::<()>(Err("internal error: panic".into()))
    )
}

#[no_mangle]
pub extern "C" fn softphone_save_account_form(
    handle: *const PhoneHandleOut,
    id: *const c_char,
    form_json: *const c_char,
) -> *mut c_char {
    ffi_guard!(
        {
            let Some(h) = handle_ref(handle) else {
                return result_json::<()>(Err("null handle".into()));
            };
            let r: Result<(), String> = match (c_str(id), c_str(form_json)) {
                (Ok(id), Ok(s)) => match serde_json::from_str::<StoredAccountFormPayload>(&s) {
                    Ok(payload) => h.save_account_form(&id, payload.settings, payload.password),
                    Err(e) => Err(format!("bad account JSON: {e}")),
                },
                (Err(e), _) => Err(e),
                (_, Err(e)) => Err(e),
            };
            result_json(r)
        },
        result_json::<()>(Err("internal error: panic".into()))
    )
}

#[no_mangle]
pub extern "C" fn softphone_delete_account_by_id(
    handle: *const PhoneHandleOut,
    id: *const c_char,
) -> *mut c_char {
    ffi_guard!(
        {
            let Some(h) = handle_ref(handle) else {
                return result_json::<()>(Err("null handle".into()));
            };
            let r = c_str(id).and_then(|id| h.delete_account_by_id(&id));
            result_json(r)
        },
        result_json::<()>(Err("internal error: panic".into()))
    )
}

/// Enable or disable the named account. Plural semantics: any number of
/// accounts may be enabled at once; the others stay live.
#[no_mangle]
pub extern "C" fn softphone_set_account_enabled(
    handle: *const PhoneHandleOut,
    id: *const c_char,
    enabled: bool,
) -> *mut c_char {
    ffi_guard!(
        {
            let Some(h) = handle_ref(handle) else {
                return result_json::<()>(Err("null handle".into()));
            };
            let r = c_str(id).and_then(|id| h.set_account_enabled(&id, enabled));
            result_json(r)
        },
        result_json::<()>(Err("internal error: panic".into()))
    )
}

#[no_mangle]
pub extern "C" fn softphone_get_global_settings(handle: *const PhoneHandleOut) -> *mut c_char {
    ffi_guard!(
        { with_handle(handle, |h| envelope_json(h.get_global_settings())) },
        result_json::<()>(Err("internal error: panic".into()))
    )
}

#[no_mangle]
pub extern "C" fn softphone_set_global_settings(
    handle: *const PhoneHandleOut,
    settings_json: *const c_char,
) -> *mut c_char {
    ffi_guard!(
        {
            let Some(h) = handle_ref(handle) else {
                return result_json::<()>(Err("null handle".into()));
            };
            let r: Result<(), String> = c_str(settings_json)
                .and_then(|s| {
                    serde_json::from_str::<GlobalSettingsDto>(&s)
                        .map_err(|e| format!("bad settings JSON: {e}"))
                })
                .and_then(|s| h.set_global_settings(s));
            result_json(r)
        },
        result_json::<()>(Err("internal error: panic".into()))
    )
}

/// Place an outgoing call from the named account (`ua` = decimal engine
/// handle from the snapshot). Replies with `{ok: "<call id>"}` — the call
/// token that addresses every later verb for it.
#[no_mangle]
pub extern "C" fn softphone_place_call(
    handle: *const PhoneHandleOut,
    ua: *const c_char,
    dest: *const c_char,
) -> *mut c_char {
    ffi_guard!(
        {
            let Some(h) = handle_ref(handle) else {
                return result_json::<()>(Err("null handle".into()));
            };
            let r: Result<String, String> =
                c_str(ua).and_then(|ua| Ok(h.place_call(&ua, c_str(dest)?.trim())?.to_string()));
            result_json(r)
        },
        result_json::<()>(Err("internal error: panic".into()))
    )
}

/// Every live call, with ids and owning accounts (UI call lists).
#[no_mangle]
pub extern "C" fn softphone_list_calls(handle: *const PhoneHandleOut) -> *mut c_char {
    ffi_guard!(
        { with_handle(handle, |h| envelope_json(h.list_calls())) },
        result_json::<()>(Err("internal error: panic".into()))
    )
}

/// Send one DTMF digit on the named call (RFC 4733 telephone-event).
#[no_mangle]
pub extern "C" fn softphone_send_dtmf(
    handle: *const PhoneHandleOut,
    call: *const c_char,
    digit: *const c_char,
) -> *mut c_char {
    ffi_guard!(
        {
            let Some(h) = handle_ref(handle) else {
                return result_json::<()>(Err("null handle".into()));
            };
            result_json(c_str(digit).and_then(|d| {
                let mut chars = d.chars();
                match (chars.next(), chars.next()) {
                    (Some(ch), None) => c_str(call).and_then(|c| h.send_dtmf(&c, ch)),
                    _ => Err("want exactly one DTMF digit".to_string()),
                }
            }))
        },
        result_json::<()>(Err("internal error: panic".into()))
    )
}

/// Blind transfer: REFER the named call's peer to `dest` (a plain SIP
/// address, same form as `softphone_place_call`'s). The transferred call
/// leaves the app when the peer accepts; a refusal arrives as a Notice
/// event and the call keeps its audio (call-transfer spec).
#[no_mangle]
pub extern "C" fn softphone_transfer(
    handle: *const PhoneHandleOut,
    call: *const c_char,
    dest: *const c_char,
) -> *mut c_char {
    ffi_guard!(
        {
            let Some(h) = handle_ref(handle) else {
                return result_json::<()>(Err("null handle".into()));
            };
            result_json(
                c_str(dest).and_then(|d| c_str(call).and_then(|c| h.transfer(&c, d.trim()))),
            )
        },
        result_json::<()>(Err("internal error: panic".into()))
    )
}

/// Attended transfer, first half: dial `dest` as a consultation call while
/// the named call is held automatically. Snapshots carry
/// `consultation: {peer, answered}` on that call until the transfer
/// completes or is cancelled.
#[no_mangle]
pub extern "C" fn softphone_transfer_consult(
    handle: *const PhoneHandleOut,
    call: *const c_char,
    dest: *const c_char,
) -> *mut c_char {
    ffi_guard!(
        {
            let Some(h) = handle_ref(handle) else {
                return result_json::<()>(Err("null handle".into()));
            };
            result_json(
                c_str(dest)
                    .and_then(|d| c_str(call).and_then(|c| h.transfer_consult(&c, d.trim()))),
            )
        },
        result_json::<()>(Err("internal error: panic".into()))
    )
}

/// Attended transfer, second half: connect the named call's peer to the
/// consultation target; both legs leave the app. Offered only once the
/// snapshot's `consultation.answered` is true — anything else is a no-op,
/// so a double-confirm cannot start a second transfer.
#[no_mangle]
pub extern "C" fn softphone_transfer_complete(
    handle: *const PhoneHandleOut,
    call: *const c_char,
) -> *mut c_char {
    ffi_guard!(
        {
            let Some(h) = handle_ref(handle) else {
                return result_json::<()>(Err("null handle".into()));
            };
            let r = c_str(call).and_then(|c| h.transfer_complete(&c));
            result_json(r)
        },
        result_json::<()>(Err("internal error: panic".into()))
    )
}

/// Attended transfer abort: end the consultation call and return the named
/// call to active with two-way audio.
#[no_mangle]
pub extern "C" fn softphone_transfer_cancel(
    handle: *const PhoneHandleOut,
    call: *const c_char,
) -> *mut c_char {
    ffi_guard!(
        {
            let Some(h) = handle_ref(handle) else {
                return result_json::<()>(Err("null handle".into()));
            };
            let r = c_str(call).and_then(|c| h.transfer_cancel(&c));
            result_json(r)
        },
        result_json::<()>(Err("internal error: panic".into()))
    )
}

#[no_mangle]
pub extern "C" fn softphone_recent_calls(
    handle: *const PhoneHandleOut,
    limit: usize,
) -> *mut c_char {
    ffi_guard!(
        {
            let Some(h) = handle_ref(handle) else {
                return result_json::<Vec<RecentCallDto>>(Err("null handle".into()));
            };
            result_json(h.recent_calls(limit))
        },
        result_json::<()>(Err("internal error: panic".into()))
    )
}

#[no_mangle]
pub extern "C" fn softphone_clear_history(handle: *const PhoneHandleOut) -> *mut c_char {
    ffi_guard!(
        { with_handle(handle, |h| envelope_json(h.clear_history())) },
        result_json::<()>(Err("internal error: panic".into()))
    )
}

#[no_mangle]
pub extern "C" fn softphone_contact_name(
    handle: *const PhoneHandleOut,
    peer: *const c_char,
) -> *mut c_char {
    ffi_guard!(
        {
            let Some(h) = handle_ref(handle) else {
                return result_json::<Option<String>>(Err("null handle".into()));
            };
            result_json(c_str(peer).and_then(|p| h.contact_name(&p)))
        },
        result_json::<()>(Err("internal error: panic".into()))
    )
}

#[no_mangle]
pub extern "C" fn softphone_add_contact(
    handle: *const PhoneHandleOut,
    name: *const c_char,
    number: *const c_char,
    favorite: bool,
) -> *mut c_char {
    ffi_guard!(
        {
            let Some(h) = handle_ref(handle) else {
                return result_json::<ContactDto>(Err("null handle".into()));
            };
            result_json(
                c_str(name)
                    .and_then(|n| c_str(number).and_then(|m| h.add_contact(&n, &m, favorite))),
            )
        },
        result_json::<()>(Err("internal error: panic".into()))
    )
}

#[no_mangle]
pub extern "C" fn softphone_update_contact(
    handle: *const PhoneHandleOut,
    id: i64,
    name: *const c_char,
    number: *const c_char,
    favorite: bool,
) -> *mut c_char {
    ffi_guard!(
        {
            let Some(h) = handle_ref(handle) else {
                return result_json::<()>(Err("null handle".into()));
            };
            result_json(
                c_str(name).and_then(|n| {
                    c_str(number).and_then(|m| h.update_contact(id, &n, &m, favorite))
                }),
            )
        },
        result_json::<()>(Err("internal error: panic".into()))
    )
}

#[no_mangle]
pub extern "C" fn softphone_delete_contact(handle: *const PhoneHandleOut, id: i64) -> *mut c_char {
    ffi_guard!(
        {
            let Some(h) = handle_ref(handle) else {
                return result_json::<()>(Err("null handle".into()));
            };
            result_json(h.delete_contact(id))
        },
        result_json::<()>(Err("internal error: panic".into()))
    )
}

#[no_mangle]
pub extern "C" fn softphone_set_call_audio(
    handle: *const PhoneHandleOut,
    input: *const c_char,
    output: *const c_char,
) -> *mut c_char {
    ffi_guard!(
        {
            let Some(h) = handle_ref(handle) else {
                return result_json::<()>(Err("null handle".into()));
            };
            // Null or empty name = OS default for that direction.
            let opt = |p: *const c_char| {
                if p.is_null() {
                    Ok(None)
                } else {
                    c_str(p).map(|s| {
                        let s = s.trim().to_string();
                        if s.is_empty() {
                            None
                        } else {
                            Some(s)
                        }
                    })
                }
            };
            result_json(opt(input).and_then(|i| {
                opt(output).and_then(|o| h.set_call_audio(i.as_deref(), o.as_deref()))
            }))
        },
        result_json::<()>(Err("internal error: panic".into()))
    )
}

/// Create a phone over the null engine (no audio, no keychain) so the C ABI
/// can be exercised on headless machines. NOT for production.
#[cfg(any(test, feature = "test-support"))]
#[doc(hidden)]
#[no_mangle]
pub extern "C" fn softphone_create_null(config_dir: *const c_char) -> *mut PhoneHandleOut {
    ffi_guard!(
        {
            let r = c_str(config_dir).map(PathBuf::from).and_then(|dir| {
                PhoneHandle::spawn_test(
                    Phone::new(Box::new(NullEngine::default())),
                    dir,
                    MemStore::default(),
                )
            });
            match r {
                Ok(h) => Box::into_raw(Box::new(h)) as *mut PhoneHandleOut,
                Err(e) => {
                    set_last_error(e);
                    std::ptr::null_mut()
                }
            }
        },
        std::ptr::null_mut()
    )
}

/// Test-only entry point that panics on purpose, to prove the panic guard
/// keeps it from unwinding across the C ABI.
#[cfg(any(test, feature = "test-support"))]
#[doc(hidden)]
#[no_mangle]
pub extern "C" fn softphone_test_panic() -> *mut c_char {
    ffi_guard!(
        { panic!("boom") },
        result_json::<()>(Err("internal error: panic".into()))
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_panicking_extern_is_caught_and_reported_via_last_error() {
        let r = softphone_test_panic();
        assert!(!r.is_null());
        let envelope = c_str(r).unwrap();
        softphone_free_string(r);
        assert!(
            envelope.contains("error"),
            "panic becomes an error envelope: {envelope}"
        );
        let e = softphone_last_error();
        assert!(!e.is_null());
        let msg = c_str(e).unwrap();
        softphone_free_string(e);
        assert!(
            msg.contains("boom"),
            "last_error carries the panic message: {msg}"
        );
    }

    use std::time::Instant;

    #[test]
    fn version_is_exposed() {
        assert_eq!(FFI_VERSION, 1);
        assert_eq!(softphone_version(), 1);
    }

    /// UIs call `snapshot()`/`poll_events()` from their main loop, so a
    /// round-trip must not wait for the owner's poll tick. Serving commands
    /// only after `POLL_SLEEP` (what the owner used to do) cost up to 200 ms
    /// per call and starved the GTK shell: it never drew a frame, so on
    /// Wayland the window was created but never mapped, and the app looked
    /// like it had not started at all.
    #[test]
    fn commands_are_served_without_waiting_for_the_poll_tick() {
        let dir = std::env::temp_dir().join(format!("softphone-ffi-prompt-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let handle = PhoneHandle::spawn_test(
            Phone::new(Box::new(NullEngine::default())),
            dir.clone(),
            MemStore::default(),
        )
        .expect("spawn_test");

        handle.snapshot().expect("warm-up snapshot"); // settle into the loop

        let start = Instant::now();
        for _ in 0..20 {
            handle.snapshot().expect("snapshot");
            handle.poll_events().expect("poll_events");
        }
        let elapsed = start.elapsed();

        handle.shutdown();
        let _ = std::fs::remove_dir_all(&dir);
        assert!(
            elapsed < POLL_SLEEP,
            "40 round-trips took {elapsed:?}: the owner answers only on its \
             {POLL_SLEEP:?} poll tick, which starves a UI main loop"
        );
    }
}
