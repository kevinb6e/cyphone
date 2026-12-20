//! Real-engine regression tests for removing one account.
//!
//! Verified ordering (pinned `ua.c`, baresip 4.11.0): `ua_destroy` runs
//! `list_flush(&ua->calls)` before `mem_deref(ua)`, so `ua_destructor`
//! later sees an empty call list and emits no `BEVENT_CALL_CLOSED`. The
//! one close a removal owes its live calls is therefore the synthetic
//! `Account removed` close `exec_remove` sends for every call
//! `Pending::take_ua` hands back. A native-destructor approach cannot
//! deliver that event (attempted and disproved on this stack; see the
//! plan ledger, Task 3) and must not be revived.
//!
//! Both original cases came out of the multi-account port review: removing
//! a line with a live call used to drop its CallId from the pending map
//! before `ua_destroy`, so the close event never reached the app; removing
//! a line while its first registration was still in flight corrupted the
//! allocator when the SIP transaction callback landed after the UA was
//! freed.

use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Mutex;
use std::time::{Duration, Instant};

use baresip_sys::{AccountConfig, AudioMode, Baresip, Event, StartOptions, UAId};

/// baresip keeps process-global state: one engine at a time per test
/// binary, even when tests run on parallel threads.
static START_LOCK: Mutex<()> = Mutex::new(());
/// Unique WAV suffix per engine: `Instant::now().elapsed()` reads as zero
/// on a coarse clock, which made two engines in one process share a file.
static WAV_SEQ: AtomicU64 = AtomicU64::new(0);

fn headless() -> Baresip {
    let seq = WAV_SEQ.fetch_add(1, Ordering::Relaxed);
    let wav =
        std::env::temp_dir().join(format!("baresip-removal-{}-{seq}.wav", std::process::id()));
    Baresip::start_with_options(StartOptions {
        audio: AudioMode::Headless,
        headless_out_wav: Some(wav.to_string_lossy().into_owned()),
        ..Default::default()
    })
    .expect("headless baresip starts")
}

fn account(user: &str) -> AccountConfig {
    AccountConfig {
        // Fails its first REGISTER quickly (the fast-failure path that used
        // to corrupt the allocator when the line was removed mid-attempt).
        server: "sip.example.com".into(),
        username: user.into(),
        password: "secret".into(),
        ..Default::default()
    }
}

/// Collect every event until the window closes, in arrival order.
fn drain_for(phone: &Baresip, window: Duration) -> Vec<Event> {
    let deadline = Instant::now() + window;
    let mut out = Vec::new();
    while Instant::now() < deadline {
        out.extend(phone.poll_events());
        std::thread::sleep(Duration::from_millis(20));
    }
    out
}

/// Wait until every named account's first REGISTER attempt has settled
/// (success or failure). While a reg transaction holds a reference to the
/// UA, `ua_destroy` only drops a ref and teardown waits for the
/// transaction — not the path under test.
fn wait_registers_settled(phone: &Baresip, uas: &[UAId]) {
    let deadline = Instant::now() + Duration::from_secs(10);
    let mut settled = std::collections::HashSet::new();
    while Instant::now() < deadline && settled.len() < uas.len() {
        for ev in phone.poll_events() {
            match ev {
                Event::RegisterFailed(id, _) | Event::Registered(id) if uas.contains(&id) => {
                    settled.insert(id);
                }
                _ => {}
            }
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    assert_eq!(
        settled.len(),
        uas.len(),
        "registration never settled for every account"
    );
}

/// The closes one call saw, in arrival order.
fn closes_for(events: &[Event], call: u64) -> Vec<&Event> {
    events
        .iter()
        .filter(|ev| matches!(ev, Event::CallClosed { id, .. } if *id == call))
        .collect()
}
/// Removing a line whose call is still up must report that call closed
/// exactly once, with the synthetic `Account removed` reason: the Phone
/// maps the CallId to its record and would otherwise keep a live call on
/// a line that no longer exists, and a duplicate close would tear the
/// record down twice.
#[test]
fn removing_an_account_closes_its_live_call() {
    let _guard = START_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let phone = headless();
    let ua = phone.add_account(account("alice")).expect("add");
    wait_registers_settled(&phone, &[ua]);
    let call = phone
        .place_call(ua, "sip:nobody@192.0.2.1".into())
        .expect("place call");
    std::thread::sleep(Duration::from_millis(100));
    // Drain the placement events so the window below holds only what the
    // removal owes.
    let _ = phone.poll_events();

    phone.remove_account(ua).expect("remove account");

    let events = drain_for(&phone, Duration::from_secs(2));
    let closes = closes_for(&events, call);
    assert_eq!(
        closes.len(),
        1,
        "exactly one close for the removed call, got {events:?}"
    );
    match closes[0] {
        Event::CallClosed { reason, .. } => assert_eq!(
            reason, "Account removed",
            "the close is the synthetic removal close; ua_destroy flushes the call list before the destructor, so no native close exists"
        ),
        other => panic!("expected CallClosed, got {other:?}"),
    }

    // Let any in-flight registration callback land before teardown; freeing
    // the UA under a pending transaction is the allocator corruption case.
    std::thread::sleep(Duration::from_millis(500));
    phone.shutdown();
}

/// Removing one account must not disturb another line: the neighbour's
/// call stays up, no close is reported for it, and its UA still places
/// calls afterwards.
#[test]
fn removing_one_account_leaves_the_other_line_and_its_call_up() {
    let _guard = START_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let phone = headless();
    let ua_a = phone.add_account(account("alice")).expect("add A");
    let ua_b = phone.add_account(account("bob")).expect("add B");
    wait_registers_settled(&phone, &[ua_a, ua_b]);
    let call_a = phone
        .place_call(ua_a, "sip:nobody@192.0.2.1".into())
        .expect("call on A");
    let call_b = phone
        .place_call(ua_b, "sip:nobody@192.0.2.1".into())
        .expect("call on B");
    std::thread::sleep(Duration::from_millis(100));
    let _ = phone.poll_events();

    phone.remove_account(ua_a).expect("remove A");

    let events = drain_for(&phone, Duration::from_secs(2));
    let closes_a = closes_for(&events, call_a);
    assert_eq!(
        closes_a.len(),
        1,
        "A's call closes exactly once, got {events:?}"
    );
    assert!(
        matches!(closes_a[0], Event::CallClosed { reason, .. } if reason == "Account removed"),
        "A's close is the synthetic removal close, got {events:?}"
    );
    assert!(
        closes_for(&events, call_b).is_empty(),
        "B's call must not close when A is removed, got {events:?}"
    );

    // B's line is still alive, not just quiet: it still places calls.
    let call_b2 = phone
        .place_call(ua_b, "sip:nobody@192.0.2.1".into())
        .expect("B still places calls after A is removed");
    let _ = phone.poll_events();

    // Cleanup: removing B closes each of its live calls exactly once.
    phone.remove_account(ua_b).expect("remove B");
    let events = drain_for(&phone, Duration::from_secs(2));
    for call in [call_b, call_b2] {
        let closes = closes_for(&events, call);
        assert_eq!(
            closes.len(),
            1,
            "B's call {call} closes exactly once on its own removal, got {events:?}"
        );
        assert!(
            matches!(closes[0], Event::CallClosed { reason, .. } if reason == "Account removed"),
            "B's close is the synthetic removal close, got {events:?}"
        );
    }

    std::thread::sleep(Duration::from_millis(500));
    phone.shutdown();
}

/// Removing a line while its first REGISTER is still in flight must not
/// leave a SIP callback writing into freed memory. The crash surfaces at
/// process exit as `tcache_thread_shutdown(): unaligned tcache chunk
/// detected`, so the test simply performs a fresh add/remove and tears the
/// engine down.
#[test]
fn removing_an_account_while_registering_is_allocator_safe() {
    let _guard = START_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let phone = headless();
    let ua = phone.add_account(account("bob")).expect("add");
    // The transaction is in flight but its client is installed by now; this
    // is the state an immediate disable click reaches.
    std::thread::sleep(Duration::from_millis(300));
    phone.remove_account(ua).expect("remove account");
    std::thread::sleep(Duration::from_secs(3));
    // Exercise the allocator after the race window; corruption aborts here or
    // at teardown.
    for _ in 0..1000 {
        std::hint::black_box(vec![0u8; 64]);
    }
    phone.shutdown();
}

/// A local hangup immediately followed by the removal must not confuse the
/// close accounting. Verified behavior at this boundary: an app-commanded
/// hangup suppresses its own `CallClosed` echo (the core steps its call
/// machine itself — `Phone::end_call_locally` documents that local ends
/// never get one), and the close bevent fires synchronously inside
/// `ua_hangup`, so the call is already forgotten when the removal runs and
/// `take_ua` has nothing left to synthesize. The invariant is therefore
/// zero `CallClosed` events for the call across hangup + remove — not one,
/// not two — and a teardown that stays allocator-safe.
#[test]
fn local_hangup_then_immediate_remove_emits_no_close_echo() {
    let _guard = START_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let phone = headless();
    let ua = phone.add_account(account("carol")).expect("add");
    wait_registers_settled(&phone, &[ua]);
    let call = phone
        .place_call(ua, "sip:nobody@192.0.2.1".into())
        .expect("place call");
    std::thread::sleep(Duration::from_millis(100));
    let _ = phone.poll_events();

    phone.hangup(call).expect("local hangup");
    phone.remove_account(ua).expect("immediate remove");

    let events = drain_for(&phone, Duration::from_secs(2));
    assert!(
        closes_for(&events, call).is_empty(),
        "an app-commanded hangup suppresses its close echo and the removal finds no tracked call left, got {events:?}"
    );

    // Teardown right after the race window must stay allocator-safe.
    std::thread::sleep(Duration::from_millis(500));
    for _ in 0..1000 {
        std::hint::black_box(vec![0u8; 64]);
    }
    phone.shutdown();
}
