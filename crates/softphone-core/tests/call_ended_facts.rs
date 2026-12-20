//! Boundary tests for the facts a `CallEnded` event carries (ticket #40,
//! expand step): end reason, direction, connected flag, start and duration,
//! per call — including two simultaneous calls on two lines. The shells'
//! old snapshot reconstruction stays in place beside this payload until
//! the follow-up ticket consumes it.

use softphone_core::call::{CallDirection, CallEnd, CallFailureClass};
use softphone_core::config::{AccountConfig, Transport};
use softphone_core::engine::EngineEvent;
use softphone_core::phone::Phone;
use softphone_core::PhoneEvent;

use softphone_core::testing::FakeEngine;

fn account(server: &str, username: &str) -> AccountConfig {
    AccountConfig {
        server: server.into(),
        username: username.into(),
        password: "secret".into(),
        display_name: None,
        transport: Transport::Udp,
        stun_server: None,
        codecs: Vec::new(),
        forwarding: Default::default(),
    }
}

/// One registered line, ready for calls.
fn registered(username: &str) -> (Phone, FakeEngine, u64) {
    let (mut phone, engine) = softphone_core::testing::unregistered();
    let ua = phone
        .register_account(account("sip.example.com", username))
        .unwrap();
    engine.emit(EngineEvent::Registered(ua));
    phone.poll();
    (phone, engine, ua)
}

fn ended(events: &[PhoneEvent], call: u64) -> (CallEnd, CallDirection, bool, String, Option<i64>) {
    events
        .iter()
        .find_map(|e| match e {
            PhoneEvent::CallEnded {
                call: c,
                end,
                direction,
                connected,
                started_at,
                duration_secs,
                ..
            } if *c == call => Some((
                end.clone(),
                *direction,
                *connected,
                started_at.clone(),
                *duration_secs,
            )),
            _ => None,
        })
        .unwrap_or_else(|| panic!("call {call} must end with a facts-carrying event: {events:?}"))
}

fn assert_started_iso_z(started_at: &str) {
    assert_eq!(
        started_at.len(),
        20,
        "ISO-8601 seconds, Z-suffixed: {started_at}"
    );
    assert!(started_at.ends_with('Z'), "UTC Z suffix: {started_at}");
    assert!(
        started_at.contains('T'),
        "date/time separator: {started_at}"
    );
}

#[test]
fn connected_outgoing_remote_hangup_carries_its_facts() {
    let (mut phone, engine, ua) = registered("alice");
    let call = phone.place_call(ua, "sip:bob@example.com".into()).unwrap();
    engine.emit(EngineEvent::CallEstablished { id: call });
    phone.poll();
    std::thread::sleep(std::time::Duration::from_millis(1100));

    engine.emit(EngineEvent::CallClosed {
        id: call,
        reason: "Call terminated".into(),
    });
    let events = phone.poll();

    let (end, direction, connected, started_at, duration_secs) = ended(&events, call);
    assert_eq!(end, CallEnd::Remote("Call terminated".into()));
    assert_eq!(direction, CallDirection::Outgoing);
    assert!(connected, "an established call connected");
    assert_started_iso_z(&started_at);
    assert!(
        duration_secs.is_some_and(|d| d >= 1),
        "duration measured from the core-recorded start, got {duration_secs:?}"
    );
}

#[test]
fn failed_outgoing_carries_its_failure_and_connected_false() {
    let (mut phone, engine, ua) = registered("alice");
    let call = phone.place_call(ua, "sip:bob@example.com".into()).unwrap();
    phone.poll();

    engine.emit(EngineEvent::CallClosed {
        id: call,
        reason: "603 Decline".into(),
    });
    let events = phone.poll();

    let (end, direction, connected, started_at, duration_secs) = ended(&events, call);
    assert_eq!(
        end,
        CallEnd::Failed(softphone_core::call::CallFailure {
            class: CallFailureClass::Declined,
            code: Some(603),
            cause: None,
            text: "603 Decline".into(),
        })
    );
    assert_eq!(direction, CallDirection::Outgoing);
    assert!(!connected, "a refused call never connected");
    assert_started_iso_z(&started_at);
    assert_eq!(
        duration_secs,
        Some(0),
        "closed at once: zero elapsed seconds"
    );
}

#[test]
fn missed_incoming_carries_missed_end_and_connected_false() {
    let (mut phone, engine, ua) = registered("alice");
    engine.emit(EngineEvent::IncomingCall {
        ua,
        id: 9,
        peer: "sip:carol@example.com".into(),
    });
    phone.poll();

    engine.emit(EngineEvent::CallClosed {
        id: 9,
        reason: "Call terminated".into(),
    });
    let events = phone.poll();

    let (end, direction, connected, started_at, _) = ended(&events, 9);
    assert_eq!(end, CallEnd::Missed);
    assert_eq!(direction, CallDirection::Incoming);
    assert!(!connected);
    assert_started_iso_z(&started_at);
}

#[test]
fn answered_incoming_local_hangup_carries_connected_true() {
    let (mut phone, engine, ua) = registered("alice");
    engine.emit(EngineEvent::IncomingCall {
        ua,
        id: 9,
        peer: "sip:carol@example.com".into(),
    });
    phone.poll();
    phone.answer(9).unwrap();
    phone.poll();

    phone.hangup(9).unwrap();
    let events = phone.poll();

    let (end, direction, connected, started_at, _) = ended(&events, 9);
    assert_eq!(end, CallEnd::Local);
    assert_eq!(direction, CallDirection::Incoming);
    assert!(connected, "answered before the local hangup");
    assert_started_iso_z(&started_at);
}

#[test]
fn simultaneous_calls_on_two_lines_keep_their_own_facts() {
    let (mut phone, engine) = softphone_core::testing::unregistered();
    let a = phone
        .register_account(account("sip.example.com", "alice"))
        .unwrap();
    let b = phone
        .register_account(account("sip.example.com", "bob"))
        .unwrap();
    engine.emit(EngineEvent::Registered(a));
    engine.emit(EngineEvent::Registered(b));
    phone.poll();

    // Outgoing on line A, incoming on line B, both ended in one tick.
    let call_a = phone.place_call(a, "sip:carol@example.com".into()).unwrap();
    engine.emit(EngineEvent::CallEstablished { id: call_a });
    engine.emit(EngineEvent::IncomingCall {
        ua: b,
        id: 9,
        peer: "sip:dave@example.com".into(),
    });
    phone.poll();

    engine.emit(EngineEvent::CallClosed {
        id: call_a,
        reason: "Call terminated".into(),
    });
    engine.emit(EngineEvent::CallClosed {
        id: 9,
        reason: "Call terminated".into(),
    });
    let events = phone.poll();

    let (end_a, dir_a, conn_a, _, _) = ended(&events, call_a);
    assert_eq!(end_a, CallEnd::Remote("Call terminated".into()));
    assert_eq!(dir_a, CallDirection::Outgoing);
    assert!(conn_a);

    let (end_b, dir_b, conn_b, _, _) = ended(&events, 9);
    assert_eq!(end_b, CallEnd::Missed);
    assert_eq!(dir_b, CallDirection::Incoming);
    assert!(!conn_b);
}
