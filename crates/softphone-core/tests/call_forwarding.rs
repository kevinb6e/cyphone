//! Call forwarding driven through the `FakeEngine`: the three rules the
//! call-forwarding spec defines, verified by what the phone tells the engine
//! to do and by what the user never sees. Ids come from the fake's own
//! counter, exactly as the engine hands them out.

// Switched off in shipped builds (`softphone-core/src/features.rs`): this
// file is call forwarding, which is built but not enabled. Run it with
// `cargo test --features unproven`.
#![cfg(feature = "unproven")]

use std::time::{Duration, Instant};

use softphone_core::call::CallState;
use softphone_core::config::{AccountConfig, Forwarding, Transport};
use softphone_core::engine::{CallId, EngineEvent, PhoneEvent, UAId};
use softphone_core::phone::Phone;
use softphone_core::testing::{self, FakeCommand, FakeEngine};

fn account_with(forwarding: Forwarding) -> AccountConfig {
    AccountConfig {
        server: "sip.example.com".into(),
        username: "alice".into(),
        password: "secret".into(),
        display_name: None,
        transport: Transport::Udp,
        stun_server: None,
        codecs: Vec::new(),
        forwarding,
    }
}

/// A registered, idle phone with these forwarding rules on file.
fn phone(forwarding: Forwarding) -> (Phone, FakeEngine, UAId) {
    testing::phone_with_config(account_with(forwarding))
}

/// The caller's half of the spec: a forward the callee performed must not
/// look like a failed dial — the close carries a target, and the phone
/// re-invites it.
#[test]
fn the_caller_follows_a_forward_with_a_redial() {
    let (mut phone, engine, ua) = phone(Forwarding::default());
    let call = phone.place_call(ua, "1001".into()).unwrap();
    engine.emit(EngineEvent::CallRedirected {
        id: call,
        target: "sip:1002@sip.example.com".into(),
    });
    engine.emit(EngineEvent::CallClosed {
        id: call,
        reason: "Moved Temporarily".into(),
    });
    let _ = phone.poll();
    assert!(
        engine.commands().contains(&FakeCommand::PlaceCall(
            ua,
            "sip:1002@sip.example.com".into()
        )),
        "forwarded dial must be re-invited: {:?}",
        engine.commands()
    );
}

/// A redirect is a caller-side answer to our own outgoing INVITE: a 3xx
/// naming a call that rang *us* has no follow-up to dial, so closing that
/// call must not redial anything.
#[test]
fn a_redirect_on_an_incoming_call_is_not_followed() {
    let (mut phone, engine, ua) = phone(Forwarding::default());
    engine.emit(ringing(ua, 1, "sip:carol@example.com"));
    phone.poll();
    engine.clear_commands();

    engine.emit(EngineEvent::CallRedirected {
        id: 1,
        target: "sip:someone-else@example.com".into(),
    });
    engine.emit(ended(1));
    let _ = phone.poll();
    assert!(
        !engine.commands().iter().any(|c| matches!(
            c,
            FakeCommand::PlaceCall(_, t) if t == "sip:someone-else@example.com"
        )),
        "an incoming call has no redirect to follow: {:?}",
        engine.commands()
    );
}

/// A call ringing on the line (`ua`).
fn ringing(ua: UAId, id: CallId, peer: &str) -> EngineEvent {
    EngineEvent::IncomingCall {
        ua,
        id,
        peer: peer.into(),
    }
}

/// The engine reporting that call as ended.
fn ended(id: CallId) -> EngineEvent {
    EngineEvent::CallClosed {
        id,
        reason: "diverted".into(),
    }
}

/// An answered call, active under `id`.
fn active_call(ua: UAId, id: CallId, peer: &str) -> (Phone, FakeEngine) {
    let (mut phone, engine, _) = phone(Forwarding::default());
    engine.emit(ringing(ua, id, peer));
    phone.poll();
    phone.answer(id).unwrap();
    phone.poll();
    assert_eq!(phone.call_state(id), &CallState::Active);
    engine.clear_commands();
    (phone, engine)
}

#[test]
fn unconditional_diverts_before_the_view_appears() {
    let (mut phone, engine, ua) = phone(Forwarding {
        unconditional_target: "sip:1002@pbx.example.com".into(),
        ..Default::default()
    });

    engine.emit(ringing(ua, 1, "sip:carol@example.com"));
    let events = phone.poll();

    assert_eq!(
        engine.commands(),
        vec![FakeCommand::Divert(1, "sip:1002@pbx.example.com".into())],
        "the ringing call, and only it, is forwarded"
    );
    assert!(
        !events
            .iter()
            .any(|e| matches!(e, PhoneEvent::IncomingCall { .. })),
        "the UI must not be shown a call that was already forwarded"
    );

    // baresip's own close for the diverted call must not end a view that
    // was never shown, nor disturb history as if something had rung here.
    engine.emit(ended(1));
    let events = phone.poll();
    assert!(
        !events
            .iter()
            .any(|e| matches!(e, PhoneEvent::CallEnded { .. })),
        "no view, so nothing to close"
    );
}

#[test]
fn busy_diverts_the_second_call_and_leaves_the_active_one_up() {
    let (mut phone, engine, ua) = phone(Forwarding {
        busy_target: "sip:voicemail@example.com".into(),
        ..Default::default()
    });
    engine.emit(ringing(ua, 1, "sip:carol@example.com"));
    phone.poll();
    phone.answer(1).unwrap();
    engine.clear_commands();

    engine.emit(ringing(ua, 2, "sip:dave@example.com"));
    let events = phone.poll();

    assert_eq!(
        engine.commands(),
        vec![FakeCommand::Divert(2, "sip:voicemail@example.com".into())],
        "a busy call is forwarded by id, not 486'd"
    );
    assert_eq!(phone.call_state(1), &CallState::Active);
    assert_eq!(phone.peer(1), Some("sip:carol@example.com"));
    assert!(
        !events
            .iter()
            .any(|e| matches!(e, PhoneEvent::IncomingCall { .. })),
        "the forwarded second caller must not appear"
    );
}

#[test]
fn second_call_without_a_rule_is_busy_rejected_by_id() {
    let (mut phone, engine) = active_call(1, 1, "sip:carol@example.com");
    engine.emit(ringing(1, 2, "sip:dave@example.com"));
    phone.poll();

    assert_eq!(
        engine.commands(),
        vec![FakeCommand::RejectBusy(2)],
        "the 486 is ours to send now, and it names the second call"
    );
    assert_eq!(phone.call_state(1), &CallState::Active);
    assert_eq!(phone.peer(1), Some("sip:carol@example.com"));

    // The rejected call's close is not our active call's close.
    engine.emit(ended(2));
    phone.poll();
    assert_eq!(phone.call_state(1), &CallState::Active);
}

#[test]
fn a_call_on_another_line_does_not_make_this_one_busy() {
    // Lines are independent: a call up on line B does NOT busy-reject (or
    // forward) an incoming call on line A, whose rules see "nothing up".
    let (mut phone, engine, ua) = phone(Forwarding::default());
    let other = phone
        .register_account(softphone_core::testing::second_account())
        .unwrap();
    engine.emit(EngineEvent::Registered(other));
    phone.poll();

    engine.emit(ringing(other, 1, "sip:erin@example.com"));
    phone.poll();
    phone.answer(1).unwrap();
    engine.clear_commands();

    engine.emit(ringing(ua, 2, "sip:carol@example.com"));
    let events = phone.poll();
    assert_eq!(phone.call_state(2), &CallState::Incoming);
    assert!(
        events
            .iter()
            .any(|e| matches!(e, PhoneEvent::IncomingCall { call: 2, .. })),
        "line A rings for its own call even while line B is busy"
    );
    assert!(
        !engine.commands().contains(&FakeCommand::RejectBusy(2)),
        "another line's call must not make this one busy"
    );
}

#[test]
fn an_empty_target_is_no_rule() {
    // Off is the same field as the target: nothing to forward to means the
    // call rings (and a second one is rejected) exactly as before.
    let (mut phone, engine, ua) = phone(Forwarding {
        unconditional_target: String::new(),
        busy_target: String::new(),
        no_answer_target: String::new(),
        rings: 1,
    });
    engine.emit(ringing(ua, 1, "sip:carol@example.com"));
    phone.poll();
    assert_eq!(phone.call_state(1), &CallState::Incoming);

    phone.poll_at(Instant::now() + Duration::from_secs(60));
    assert!(
        engine.commands().is_empty(),
        "an empty no-answer target must not divert"
    );
}

#[test]
fn no_answer_diverts_once_after_the_ring_time() {
    let (mut phone, engine, ua) = phone(Forwarding {
        no_answer_target: "sip:voicemail@example.com".into(),
        rings: 1,
        ..Default::default()
    });
    engine.emit(ringing(ua, 1, "sip:carol@example.com"));
    phone.poll();
    assert_eq!(phone.call_state(1), &CallState::Incoming);
    engine.clear_commands();

    // Not yet due: the ring is still the user's to answer.
    phone.poll_at(Instant::now());
    assert!(engine.commands().is_empty(), "must not divert early");

    // Due: diverted, and the view stays up until the engine closes it.
    phone.poll_at(Instant::now() + Duration::from_secs(2));
    assert_eq!(
        engine.commands(),
        vec![FakeCommand::Divert(1, "sip:voicemail@example.com".into())],
        "the deadline diverts the ringing call"
    );
    engine.clear_commands();

    // One-shot: the deadline passing again must not re-divert the same call.
    phone.poll_at(Instant::now() + Duration::from_secs(30));
    assert!(
        engine.commands().is_empty(),
        "a diverted call must be diverted once"
    );
}

#[test]
fn a_no_answer_divert_is_logged_as_missed() {
    use softphone_core::db::Db;
    use softphone_core::history::{self, Direction};

    let db = std::sync::Arc::new(Db::memory());
    history::create_table(&db.lock().unwrap()).unwrap();
    let (mut phone, engine, ua) = phone(Forwarding {
        no_answer_target: "sip:voicemail@example.com".into(),
        rings: 1,
        ..Default::default()
    });
    phone = phone.with_db(db.clone());

    engine.emit(ringing(ua, 1, "sip:carol@example.com"));
    phone.poll();
    phone.poll_at(Instant::now() + Duration::from_secs(2));
    engine.emit(ended(1));
    phone.poll();

    let recents = history::recent_calls(&db.lock().unwrap(), 10).unwrap();
    assert_eq!(
        recents.len(),
        1,
        "the forwarded ring is still a missed call"
    );
    assert_eq!(recents[0].direction, Direction::Missed);
    assert!(recents[0].peer.contains("carol"));
}

#[test]
fn answering_in_time_cancels_the_no_answer_divert() {
    let (mut phone, engine, ua) = phone(Forwarding {
        no_answer_target: "sip:voicemail@example.com".into(),
        rings: 1,
        ..Default::default()
    });
    engine.emit(ringing(ua, 1, "sip:carol@example.com"));
    phone.poll();
    phone.answer(1).unwrap();
    engine.clear_commands();

    phone.poll_at(Instant::now() + Duration::from_secs(60));
    assert!(
        engine.commands().is_empty(),
        "an answered call is no longer anyone to forward"
    );
    assert_eq!(phone.call_state(1), &CallState::Active);
}

#[test]
fn a_refused_divert_falls_back_to_rejecting_the_call() {
    let (mut phone, engine, ua) = phone(Forwarding {
        unconditional_target: "sip:1002@pbx.example.com".into(),
        ..Default::default()
    });
    engine.fail_next_divert();
    engine.emit(ringing(ua, 1, "sip:carol@example.com"));
    phone.poll();

    assert_eq!(
        engine.commands(),
        vec![
            FakeCommand::Divert(1, "sip:1002@pbx.example.com".into()),
            FakeCommand::RejectBusy(1),
        ],
        "a call the engine would not forward must not go on ringing"
    );
}

#[test]
fn rules_are_read_when_the_call_arrives_not_when_the_account_was_saved() {
    // A rule set while a call is already up applies to the next arrival:
    // the phone reads them off the account on file, never caches a decision.
    // Editing a line is unregister + register (a changed config is a new
    // registration); the call that arrives after the edit rings on the new
    // handle and obeys its fresh rules.
    let (mut phone, engine) = {
        let (mut phone, engine, ua) = phone(Forwarding::default());
        let mut saved = phone.snapshot().accounts[0].config.clone();
        saved.forwarding.unconditional_target = "sip:1002@pbx.example.com".into();
        phone.unregister(ua).unwrap();
        let new_ua = phone.register_account(saved).unwrap();
        engine.emit(EngineEvent::Registered(new_ua));
        // A leftover active call on the (removed) old line does not make the
        // new registration busy: its account is a different handle.
        (phone, engine)
    };
    engine.clear_commands();

    engine.emit(ringing(2, 9, "sip:dave@example.com"));
    phone.poll();
    assert_eq!(
        engine.commands(),
        vec![FakeCommand::Divert(9, "sip:1002@pbx.example.com".into())],
        "the fresh rule must govern the call that arrives after it"
    );
}
