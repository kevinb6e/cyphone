//! Call-transfer spec scenarios driven through the [`FakeEngine`]: blind
//! transfer (accepted and refused), the attended consultation (start,
//! complete, cancel) and the unreachable-target recovery, verified by what
//! the phone tells the engine and by what the user sees. Ids come from the
//! fake's own monotonic counter, exactly as the engine hands them out:
//! call A is `1`, the consultation call `2`, a third caller `3`.

// Switched off in shipped builds (`softphone-core/src/features.rs`): this
// file is call transfer, which is built but not enabled. Run it with
// `cargo test --features unproven`.
#![cfg(feature = "unproven")]

use softphone_core::call::CallState;
use softphone_core::engine::{EngineEvent, UAId};
use softphone_core::phone::Phone;
use softphone_core::testing::{self, FakeCommand, FakeEngine};
use softphone_core::PhoneEvent;

/// A registered, idle phone, returning its account handle.
fn phone() -> (Phone, FakeEngine, UAId) {
    testing::phone()
}

/// The record for call A (engine id 1) in the snapshot, consultation and all.
fn call_a_status(phone: &Phone) -> softphone_core::engine::CallStatus {
    phone
        .snapshot()
        .calls
        .into_iter()
        .find(|c| c.id == 1)
        .expect("call A is tracked")
}

/// Call A up under engine id 1, dialed so the fake's ids line up with the
/// engine's own monotonic ones.
fn active_call() -> (Phone, FakeEngine, UAId) {
    let (mut phone, engine, ua) = phone();
    let call_a = phone
        .place_call(ua, "sip:alice@example.com".into())
        .unwrap();
    assert_eq!(call_a, 1, "the fake mints ids from 1, like the engine");
    let _ = phone.poll();
    engine.emit(EngineEvent::CallEstablished { id: 1 });
    phone.poll();
    assert_eq!(phone.call_state(1), &CallState::Active);
    engine.clear_commands();
    (phone, engine, ua)
}

/// Call A held with a consultation call to `1003` (id 2) up — answered
/// when `answered`, still ringing when not.
fn consulting(answered: bool) -> (Phone, FakeEngine, UAId) {
    let (mut phone, engine, ua) = active_call();
    phone.transfer_consult(1, "1003".into()).unwrap();
    assert_eq!(phone.call_state(1), &CallState::Held);
    if answered {
        engine.emit(EngineEvent::CallEstablished { id: 2 });
        phone.poll();
    }
    engine.clear_commands();
    (phone, engine, ua)
}

#[test]
fn blind_transfer_accepted_ends_the_call_without_error() {
    let (mut phone, engine, _ua) = active_call();
    phone.transfer(1, "1002".into()).unwrap();
    assert_eq!(
        engine.commands(),
        vec![FakeCommand::Transfer(1, "sip:1002@sip.example.com".into())]
    );
    assert_eq!(
        phone.call_state(1),
        &CallState::Active,
        "the call keeps its audio until the peer accepts the REFER"
    );

    engine.emit(EngineEvent::CallClosed {
        id: 1,
        reason: "Call transfered".into(),
    });
    let events = phone.poll();
    assert_eq!(phone.call_state(1), &CallState::Idle);
    assert!(events
        .iter()
        .any(|e| matches!(e, PhoneEvent::CallEnded { call: 1, .. })));
    assert!(
        !events.iter().any(|e| matches!(e, PhoneEvent::Notice(_))),
        "an accepted transfer shows no error"
    );
}

#[test]
fn blind_transfer_refused_shows_the_reason_and_keeps_the_call() {
    let (mut phone, engine, _ua) = active_call();
    phone.transfer(1, "1002".into()).unwrap();
    engine.emit(EngineEvent::TransferFailed {
        id: 1,
        reason: "486 Busy Here".into(),
    });
    let events = phone.poll();
    assert_eq!(
        phone.call_state(1),
        &CallState::Active,
        "the original call stays active with audio unaffected"
    );
    assert!(events
        .iter()
        .any(|e| e == &PhoneEvent::Notice("486 Busy Here".into())));
}

#[test]
fn attended_start_holds_call_a_and_dials_the_target() {
    let (mut phone, engine, _ua) = active_call();
    phone.transfer_consult(1, "1003".into()).unwrap();
    assert_eq!(
        engine.commands(),
        vec![
            FakeCommand::SetHold(1, true),
            FakeCommand::PlaceCall(_ua, "sip:1003@sip.example.com".into())
        ],
        "call A is held automatically while the consultation is placed"
    );
    assert_eq!(phone.call_state(1), &CallState::Held);
    let c = call_a_status(&phone)
        .consultation
        .expect("the consultation is up");
    assert_eq!(c.peer(), "sip:1003@sip.example.com");
    assert!(
        !c.answered(),
        "completion is only offered once the target answers"
    );
}

#[test]
fn attended_complete_connects_both_legs_and_leaves_no_error() {
    let (mut phone, engine, _ua) = consulting(true);
    phone.transfer_complete(1).unwrap();
    assert_eq!(engine.commands(), vec![FakeCommand::TransferComplete(1, 2)]);

    // Both legs leave the app: the replaced consultation leg and then the
    // REFER leg, whose close carries baresip's final sipfrag.
    engine.emit(EngineEvent::CallClosed {
        id: 2,
        reason: "Call terminated".into(),
    });
    engine.emit(EngineEvent::CallClosed {
        id: 1,
        reason: "Call transfered".into(),
    });
    let events = phone.poll();
    assert_eq!(phone.call_state(1), &CallState::Idle);
    assert!(events
        .iter()
        .any(|e| matches!(e, PhoneEvent::CallEnded { call: 1, .. })));
    assert!(
        !events.iter().any(|e| matches!(e, PhoneEvent::Notice(_))),
        "a completed transfer shows no error"
    );
    assert!(
        phone.call_ids().is_empty(),
        "both legs are gone from the live calls"
    );
    assert!(
        phone
            .snapshot()
            .calls
            .iter()
            .all(|c| matches!(c.state, CallState::Ended(_))),
        "the ended rows show for one snapshot"
    );
    phone.poll();
    assert!(
        phone.snapshot().calls.is_empty(),
        "the ended rows clear next tick"
    );
}

#[test]
fn cancel_returns_call_a_to_active() {
    let (mut phone, engine, _ua) = consulting(false);
    phone.transfer_cancel(1).unwrap();
    assert_eq!(
        engine.commands(),
        vec![
            FakeCommand::TransferCancel(2),
            FakeCommand::SetHold(1, false)
        ]
    );
    assert_eq!(
        phone.call_state(1),
        &CallState::Active,
        "call A is active again with two-way audio"
    );

    engine.emit(EngineEvent::CallClosed {
        id: 2,
        reason: "Rejected by user".into(),
    });
    let events = phone.poll();
    assert_eq!(phone.call_state(1), &CallState::Active);
    assert!(
        !events.iter().any(|e| matches!(e, PhoneEvent::Notice(_))),
        "the user's own cancel is not a failure to report"
    );
    assert!(call_a_status(&phone).consultation.is_none());
}

#[test]
fn unreachable_consultation_shows_the_failure_and_returns_call_a_to_active() {
    let (mut phone, engine, _ua) = consulting(false);
    engine.emit(EngineEvent::CallClosed {
        id: 2,
        reason: "486 Busy Here".into(),
    });
    let events = phone.poll();
    assert_eq!(
        phone.call_state(1),
        &CallState::Active,
        "the spec's recovery: call A is active again"
    );
    assert!(events
        .iter()
        .any(|e| e == &PhoneEvent::Notice("486 Busy Here".into())));
    assert!(
        call_a_status(&phone).consultation.is_none(),
        "the consultation call is released"
    );
}

#[test]
fn complete_refused_returns_call_a_to_active_and_keeps_the_consultation() {
    let (mut phone, engine, _ua) = consulting(true);
    phone.transfer_complete(1).unwrap();
    engine.emit(EngineEvent::TransferFailed {
        id: 1,
        reason: "486 Busy Here".into(),
    });
    let events = phone.poll();
    assert_eq!(phone.call_state(1), &CallState::Active);
    assert!(
        engine.commands().contains(&FakeCommand::SetHold(1, false)),
        "call A is resumed: {:?}",
        engine.commands()
    );
    assert!(events
        .iter()
        .any(|e| e == &PhoneEvent::Notice("486 Busy Here".into())));
    assert!(
        call_a_status(&phone).consultation.is_some(),
        "the consultation survives: the user can retry or cancel"
    );
}

#[test]
fn third_caller_during_consultation_still_gets_busy() {
    let (mut phone, engine, ua) = consulting(true);
    engine.emit(EngineEvent::IncomingCall {
        ua,
        id: 3,
        peer: "sip:carol@example.com".into(),
    });
    let events = phone.poll();
    assert_eq!(engine.commands(), vec![FakeCommand::RejectBusy(3)]);
    assert_eq!(
        phone.call_state(1),
        &CallState::Held,
        "the transfer must not be disturbed"
    );
    assert!(!events
        .iter()
        .any(|e| matches!(e, PhoneEvent::IncomingCall { .. })));
}

#[test]
fn first_call_ending_during_consultation_releases_the_consultation() {
    let (mut phone, engine, _ua) = consulting(true);
    engine.emit(EngineEvent::CallClosed {
        id: 1,
        reason: "Call terminated".into(),
    });
    engine.emit(EngineEvent::CallClosed {
        id: 2,
        reason: "Call terminated".into(),
    });
    let _ = phone.poll();
    assert!(
        engine.commands().contains(&FakeCommand::TransferCancel(2)),
        "call B must not keep ringing on alone: {:?}",
        engine.commands()
    );
    assert!(phone.call_ids().is_empty());
    assert!(phone
        .snapshot()
        .calls
        .iter()
        .all(|c| matches!(c.state, CallState::Ended(_))));
    phone.poll();
    assert!(phone.snapshot().calls.is_empty());
}

#[test]
fn a_refused_transfer_does_not_jam_the_call() {
    // The machine stages the transfer before asking the engine. When the
    // engine refuses, the stage has to be resolved, or every later transfer,
    // cancel and hang-up silently does nothing.
    let (mut phone, engine, _ua) = active_call();
    engine.fail_next_transfer("no dialog");
    assert!(
        phone.transfer(1, "1002".into()).is_err(),
        "the engine refused"
    );

    // The call is still up and the user can hang it up.
    assert_eq!(phone.call_state(1), &CallState::Active);
    phone.hangup(1).unwrap();
    assert!(engine.commands().contains(&FakeCommand::Hangup(1)));
    assert_eq!(phone.call_state(1), &CallState::Idle);
}
