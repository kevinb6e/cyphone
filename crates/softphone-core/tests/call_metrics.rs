//! Live call metrics are addressed to one call, not "the current call"
//! (multi-account port): with two lines up, each reading must be the named
//! call's own counters.

use softphone_core::engine::EngineEvent;
use softphone_core::testing;

/// Two calls up on one line: the phone asks the engine about the call it is
/// given, and an id the engine never issued has nothing to measure.
#[test]
fn metrics_are_read_for_the_named_call() {
    let (mut phone, engine, ua) = testing::phone();
    let first = phone.place_call(ua, "sip:a@example.com".into()).unwrap();
    let second = phone.place_call(ua, "sip:b@example.com".into()).unwrap();
    engine.emit(EngineEvent::CallEstablished { id: first });
    engine.emit(EngineEvent::CallEstablished { id: second });
    phone.poll();

    // The fake reports `rx_packets` as the call id, so a mix-up is visible.
    assert_eq!(
        phone.call_metrics(first).map(|m| m.rx_packets),
        Some(first as u32),
        "the first call's reading is its own"
    );
    assert_eq!(
        phone.call_metrics(second).map(|m| m.rx_packets),
        Some(second as u32),
        "the second call's reading is its own"
    );
    assert_eq!(
        phone.call_metrics(99),
        None,
        "an id the engine never issued has nothing to measure"
    );
}

#[test]
fn an_ended_call_has_no_live_metrics() {
    let (mut phone, engine, ua) = testing::phone();
    let call = phone.place_call(ua, "sip:a@example.com".into()).unwrap();
    engine.emit(EngineEvent::CallEstablished { id: call });
    phone.poll();
    assert!(phone.call_metrics(call).is_some());

    engine.emit(EngineEvent::CallClosed {
        id: call,
        reason: "done".into(),
    });
    phone.poll();

    assert_eq!(
        phone.call_metrics(call),
        None,
        "counters disappear with the call's media stream"
    );

    let local = phone.place_call(ua, "sip:b@example.com".into()).unwrap();
    engine.emit(EngineEvent::CallEstablished { id: local });
    phone.poll();
    phone.hangup(local).expect("local hangup");
    assert_eq!(
        phone.call_metrics(local),
        None,
        "a local hangup also retires the fake's live reading"
    );
}

/// A ringing call diverted by a forwarding rule: the real engine emits the
/// close inside `ua_hangupf` on the same thread (baresip-sys `exec_divert`),
/// so the reading must die with the divert, not with a later close event.
#[cfg(feature = "unproven")]
#[test]
fn a_diverted_call_has_no_live_metrics() {
    use softphone_core::config::{AccountConfig, Forwarding, Transport};
    use softphone_core::testing::FakeCommand;

    let config = AccountConfig {
        server: "sip.example.com".into(),
        username: "alice".into(),
        password: "secret".into(),
        display_name: None,
        transport: Transport::Udp,
        stun_server: None,
        codecs: Vec::new(),
        forwarding: Forwarding {
            unconditional_target: "sip:1002@pbx.example.com".into(),
            ..Default::default()
        },
    };
    let (mut phone, engine, ua) = testing::phone_with_config(config);
    // A second, established call stays up so the test also proves the
    // divert retires only its own call's reading, not every reading.
    let other = phone.place_call(ua, "sip:a@example.com".into()).unwrap();
    let _ = phone.poll();
    engine.emit(EngineEvent::CallEstablished { id: other });
    phone.poll();
    engine.emit(EngineEvent::IncomingCall {
        ua,
        id: 2,
        peer: "sip:carol@example.com".into(),
    });
    let _ = phone.poll();

    assert!(
        engine
            .commands()
            .iter()
            .any(|c| matches!(c, FakeCommand::Divert(2, _))),
        "the rule diverted the ringing call: {:?}",
        engine.commands()
    );
    assert_eq!(
        phone.call_metrics(2),
        None,
        "the 302 close fires inside ua_hangupf on the same thread"
    );
    assert!(
        phone.call_metrics(other).is_some(),
        "the other call keeps its own reading"
    );
}

/// Cancelling an attended transfer hangs up the consultation leg by id; the
/// real engine reports that close on the same thread like every by-id hangup
/// (baresip-sys `exec_transfer_cancel`), so the leg's reading goes now and
/// call A keeps its own.
#[cfg(feature = "unproven")]
#[test]
fn a_cancelled_consultation_has_no_live_metrics() {
    let (mut phone, engine, ua) = testing::phone();
    let call = phone.place_call(ua, "sip:a@example.com".into()).unwrap();
    let _ = phone.poll();
    engine.emit(EngineEvent::CallEstablished { id: call });
    phone.poll();
    phone.transfer_consult(call, "1003".into()).unwrap();
    engine.emit(EngineEvent::CallEstablished { id: 2 });
    phone.poll();
    assert!(
        phone.call_metrics(2).is_some(),
        "the consultation leg is live before the cancel"
    );

    phone.transfer_cancel(call).unwrap();

    assert_eq!(
        phone.call_metrics(2),
        None,
        "the cancel hangs up the consultation leg on the same thread"
    );
    assert!(
        phone.call_metrics(call).is_some(),
        "call A keeps its own reading"
    );
}

/// Completing an attended transfer only sends a REFER with Replaces: the
/// real engine closes both legs asynchronously, each on its own close event
/// (baresip-sys `exec_transfer_complete`), so the fake must keep both
/// readings until those events arrive.
#[cfg(feature = "unproven")]
#[test]
fn a_completed_transfer_keeps_both_readings_until_the_close_events() {
    let (mut phone, engine, ua) = testing::phone();
    let call = phone.place_call(ua, "sip:a@example.com".into()).unwrap();
    let _ = phone.poll();
    engine.emit(EngineEvent::CallEstablished { id: call });
    phone.poll();
    phone.transfer_consult(call, "1003".into()).unwrap();
    engine.emit(EngineEvent::CallEstablished { id: 2 });
    phone.poll();

    phone.transfer_complete(call).unwrap();

    assert!(
        phone.call_metrics(call).is_some(),
        "the REFER leg keeps its reading until its close event"
    );
    assert!(
        phone.call_metrics(2).is_some(),
        "the replaced leg keeps its reading until its close event"
    );

    engine.emit(EngineEvent::CallClosed {
        id: 2,
        reason: "Call terminated".into(),
    });
    engine.emit(EngineEvent::CallClosed {
        id: call,
        reason: "Call transfered".into(),
    });
    let _ = phone.poll();
    assert_eq!(phone.call_metrics(call), None);
    assert_eq!(phone.call_metrics(2), None);
}
