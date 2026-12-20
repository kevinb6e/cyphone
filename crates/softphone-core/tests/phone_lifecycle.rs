//! Headless Phone tests driven by the [`FakeEngine`]: full account/call
//! scenarios against the spec, no SIP server and no audio hardware.
//!
//! Multi-account variants (multi-account port): two accounts register
//! independently, one line's failure/unregister leaves the other working,
//! and calls on different lines are controlled independently.

use softphone_core::account::AccountState;
use softphone_core::call::CallState;
use softphone_core::config::{AccountConfig, Transport};
use softphone_core::engine::EngineEvent;
use softphone_core::phone::{Phone, PhoneError};
use softphone_core::{ConfigError, PhoneEvent, RegFailure};

use softphone_core::testing::{self, FakeCommand, FakeEngine};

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

fn new_phone() -> (Phone, FakeEngine) {
    testing::unregistered()
}

#[test]
fn register_reaches_registered_state() {
    let (mut phone, engine) = new_phone();
    let ua = phone
        .register_account(account("sip.example.com", "alice"))
        .unwrap();

    assert_eq!(
        phone.account_state(ua),
        AccountState::Registering,
        "the account starts registering as the engine accepts it"
    );

    engine.emit(EngineEvent::Registered(ua));
    let events = phone.poll();
    assert_eq!(phone.account_state(ua), AccountState::Registered);
    assert!(
        events.iter().any(|e| matches!(e, PhoneEvent::Snapshot(_))),
        "state change should emit a snapshot"
    );
}

#[test]
fn auth_failure_surfaces_reason_and_stays_failed() {
    let (mut phone, engine) = new_phone();
    let ua = phone
        .register_account(account("sip.example.com", "alice"))
        .unwrap();
    engine.emit(EngineEvent::RegisterFailed(ua, RegFailure::Authentication));
    let events = phone.poll();

    assert_eq!(
        phone.account_state(ua),
        AccountState::Failed(RegFailure::Authentication)
    );
    assert!(
        events.iter().any(|e| matches!(
            e,
            PhoneEvent::RegistrationFailed { ua: u, failure } if *u == ua && *failure == RegFailure::Authentication
        )),
        "UI needs the auth-failure reason, for the account it happened to"
    );
    // No retry timer armed for auth failures.
    assert_eq!(engine.commands(), vec![FakeCommand::AddAccount]);
}

#[test]
fn network_failure_arms_retry_and_re_registers() {
    let (mut phone, engine) = new_phone();
    let ua = phone
        .register_account(account("sip.example.com", "alice"))
        .unwrap();
    engine.clear_commands();

    // Server unreachable: the machine must arm a retry, not stay stuck.
    engine.emit(EngineEvent::RegisterFailed(ua, RegFailure::Unreachable));
    phone.poll();
    assert_eq!(
        phone.account_state(ua),
        AccountState::Failed(RegFailure::Unreachable)
    );

    // First retry fires after RETRY_BASE (1s); the phone must re-register
    // the stored account automatically. No new engine event is needed —
    // fire_due_retries re-issues register_account.
    std::thread::sleep(softphone_core::account::RETRY_BASE + std::time::Duration::from_millis(50));
    phone.poll();
    assert_eq!(
        phone.account_state(ua),
        AccountState::Registering,
        "retry must restart registration"
    );
    assert_eq!(
        engine.commands(),
        vec![FakeCommand::RegisterAccount(ua)],
        "retry must re-register the stored account by handle"
    );
}

/// Ticket #41: the failure event is delivered once per refusal, not once per
/// automatic retry. The account machine's outage runs through the retry's
/// Registering state until Registered (or a different failure kind).
#[test]
fn a_retrying_refusal_is_announced_once_per_outage() {
    let (mut phone, engine) = new_phone();
    let ua = phone
        .register_account(account("sip.example.com", "alice"))
        .unwrap();
    let failures = |events: &[PhoneEvent]| {
        events
            .iter()
            .filter(|e| matches!(e, PhoneEvent::RegistrationFailed { .. }))
            .count()
    };

    engine.emit(EngineEvent::RegisterFailed(ua, RegFailure::Unreachable));
    let events = phone.poll();
    assert_eq!(failures(&events), 1, "first failure of an outage announces");

    engine.clear_commands();
    engine.remap_next_register();
    let due = std::time::Instant::now()
        + softphone_core::account::RETRY_BASE
        + std::time::Duration::from_millis(50);
    let events = phone.poll_at(due);
    assert_eq!(failures(&events), 0, "a retry starting is not a refusal");
    let rebuilt = phone.account_ids()[0];
    assert_ne!(rebuilt, ua, "the retry must take the rebuilt-handle path");

    engine.emit(EngineEvent::RegisterFailed(
        rebuilt,
        RegFailure::Unreachable,
    ));
    let events = phone.poll();
    assert_eq!(
        failures(&events),
        0,
        "the same refusal after an automatic retry is not announced again"
    );

    // A different failure kind on the same line is news.
    engine.emit(EngineEvent::RegisterFailed(
        rebuilt,
        RegFailure::Authentication,
    ));
    let events = phone.poll();
    assert_eq!(failures(&events), 1, "a changed refusal kind announces");

    // Success ends the outage; a later refusal is a new one.
    engine.emit(EngineEvent::Registered(rebuilt));
    phone.poll();
    engine.emit(EngineEvent::RegisterFailed(
        rebuilt,
        RegFailure::Unreachable,
    ));
    let events = phone.poll();
    assert_eq!(failures(&events), 1, "a new outage announces again");
}

#[test]
fn retry_with_a_live_call_defers_rebuild_until_the_call_ends() {
    // Rebuilding a UA destroys its calls in the real engine. A due network
    // retry must therefore leave a busy line untouched until its call ends.
    let (mut phone, engine) = new_phone();
    let old = phone
        .register_account(account("sip.example.com", "alice"))
        .unwrap();
    engine.emit(EngineEvent::Registered(old));
    phone.poll();

    let call = phone.place_call(old, "sip:bob@example.com".into()).unwrap();
    engine.emit(EngineEvent::CallEstablished { id: call });
    phone.poll();
    assert_eq!(phone.call_state(call), &CallState::Active);

    engine.emit(EngineEvent::RegisterFailed(old, RegFailure::Unreachable));
    phone.poll();
    engine.clear_commands();
    engine.remap_next_register();
    let due = std::time::Instant::now()
        + softphone_core::account::RETRY_BASE
        + std::time::Duration::from_millis(50);

    let events = phone.poll_at(due);

    assert!(
        engine.commands().is_empty(),
        "a busy line must not reach the engine on retry: {:?}",
        engine.commands()
    );
    assert_eq!(phone.account_ids(), vec![old]);
    assert_eq!(phone.snapshot().calls[0].account_id, old);
    assert_eq!(
        phone.account_state(old),
        AccountState::Failed(RegFailure::Unreachable)
    );
    assert!(
        !events
            .iter()
            .any(|e| matches!(e, PhoneEvent::CallEnded { .. })),
        "a deferred retry must not close the live call"
    );

    // The close is drained after the busy check, so the following due tick
    // is the first one allowed to rebuild the now-idle account.
    engine.emit(EngineEvent::CallClosed {
        id: call,
        reason: "done".into(),
    });
    phone.poll_at(due);
    engine.clear_commands();
    phone.poll_at(due + softphone_core::account::RETRY_BASE + std::time::Duration::from_millis(50));

    assert_eq!(
        engine.commands(),
        vec![FakeCommand::RegisterAccount(old)],
        "the idle line rebuilds exactly once"
    );
    let fresh = phone.account_ids()[0];
    assert_ne!(fresh, old, "the idle retry rebuilds the account");
    assert!(phone.snapshot().calls.is_empty());
}

#[test]
fn edit_while_registering_adds_an_independent_account() {
    let (mut phone, engine) = new_phone();
    let old = phone
        .register_account(account("sip.example.com", "alice"))
        .unwrap();
    engine.clear_commands();
    // Still registering (no Registered event yet) — the edited settings are
    // a *different* account config, which the edit flow registers after
    // unregistering the old line; here the raw Phone just adds a line.
    let edited = account("sip.new.example.com", "bob");
    let new = phone.register_account(edited).unwrap();
    assert_ne!(old, new, "a different config is a different line");
    assert_eq!(
        engine.commands(),
        vec![FakeCommand::AddAccount],
        "registering another config adds an account, touches nothing else"
    );
    assert_eq!(phone.account_state(new), AccountState::Registering);
    // The old line is unaffected.
    assert_eq!(phone.account_state(old), AccountState::Registering);
}

#[test]
fn two_accounts_register_independently() {
    let (mut phone, engine) = new_phone();
    let a = phone
        .register_account(account("sip.example.com", "alice"))
        .unwrap();
    let b = phone
        .register_account(account("sip.example.com", "bob"))
        .unwrap();
    assert_ne!(a, b, "each account gets a distinct engine handle");

    engine.emit(EngineEvent::Registered(a));
    engine.emit(EngineEvent::RegisterFailed(b, RegFailure::Authentication));
    phone.poll();

    assert_eq!(phone.account_state(a), AccountState::Registered);
    assert_eq!(
        phone.account_state(b),
        AccountState::Failed(RegFailure::Authentication)
    );
    assert_eq!(
        engine.commands(),
        vec![FakeCommand::AddAccount, FakeCommand::AddAccount,]
    );
}

#[test]
fn one_line_failing_does_not_stop_the_other() {
    // The multi-account point: baresip accepts both accounts before either
    // registration answers, and an auth failure on one line must not touch
    // the other's registration state or retry machinery.
    let (mut phone, engine) = new_phone();
    let a = phone
        .register_account(account("sip.example.com", "alice"))
        .unwrap();
    let b = phone
        .register_account(account("sip.example.com", "bob"))
        .unwrap();
    engine.emit(EngineEvent::RegisterFailed(b, RegFailure::Unreachable));
    phone.poll();
    engine.clear_commands();

    engine.emit(EngineEvent::Registered(a));
    phone.poll();
    assert_eq!(phone.account_state(a), AccountState::Registered);
    assert_eq!(
        phone.account_state(b),
        AccountState::Failed(RegFailure::Unreachable)
    );
    // Only B's retry timer is armed (after RETRY_BASE); A never re-tries.
    assert!(engine.commands().is_empty());
}

#[test]
fn unregistering_one_account_leaves_other_registered() {
    let (mut phone, engine) = new_phone();
    let a = phone
        .register_account(account("sip.example.com", "alice"))
        .unwrap();
    let b = phone
        .register_account(account("sip.example.com", "bob"))
        .unwrap();
    engine.clear_commands();

    // Disable B; A stays. remove_account handles SIP deregistration +
    // teardown atomically inside baresip — never unregister-then-remove in
    // two steps (the engine wrote into a freed UA that way).
    phone.unregister(b).unwrap();
    assert_eq!(phone.account_state(b), AccountState::Unregistered);
    assert_eq!(
        phone.account_state(a),
        AccountState::Registering,
        "the other line's state must be untouched"
    );
    assert_eq!(engine.commands(), vec![FakeCommand::RemoveAccount(b)]);
}

#[test]
fn disable_a_does_not_affect_b_snapshot() {
    // Regression: disabling one account must not remove the other from the
    // snapshot (regression against the single-enabled invariant).
    let (mut phone, _engine) = new_phone();
    let a = phone
        .register_account(account("sip.example.com", "alice"))
        .unwrap();
    let b = phone
        .register_account(account("sip.example.com", "bob"))
        .unwrap();

    phone.unregister(b).unwrap();

    let snap = phone.snapshot();
    let ids: Vec<_> = snap.accounts.iter().map(|a| a.id).collect();
    assert!(
        ids.contains(&a),
        "account A must remain after B is disabled"
    );
    assert!(!ids.contains(&b), "account B must be gone after unregister");
}

#[test]
fn find_ua_locates_registered_account() {
    // find_ua locates a UA by username+server so the host can target
    // exactly the right handle (enable/disable flows).
    let (mut phone, _engine) = new_phone();
    let id = phone
        .register_account(account("sip.example.com", "alice"))
        .unwrap();

    assert_eq!(
        phone.find_ua("alice", "sip.example.com"),
        Some(id),
        "find_ua must return the correct handle"
    );
    assert_eq!(
        phone.find_ua("bob", "sip.example.com"),
        None,
        "find_ua must return None for unknown username"
    );
}

#[test]
fn re_enabling_after_disable_starts_a_fresh_registration() {
    // Disable then enable the same credentials: a new engine handle and a
    // fresh attempt — the old handle is dead (removed from the engine).
    let (mut phone, engine) = new_phone();
    let first = phone
        .register_account(account("sip.example.com", "alice"))
        .unwrap();
    phone.unregister(first).unwrap();
    engine.clear_commands();

    let second = phone
        .register_account(account("sip.example.com", "alice"))
        .unwrap();
    assert_ne!(first, second, "a re-enabled line gets a fresh handle");
    assert_eq!(phone.account_state(second), AccountState::Registering);
    assert_eq!(
        engine.commands(),
        vec![FakeCommand::AddAccount],
        "enabling re-registers exactly this line"
    );
}

#[test]
fn bare_number_dials_via_registered_server() {
    let (mut phone, engine) = new_phone();
    let ua = phone
        .register_account(account("sip.example.com", "alice"))
        .unwrap();
    engine.emit(EngineEvent::Registered(ua));
    phone.poll();
    engine.clear_commands();

    let call = phone.place_call(ua, "15551234567".into()).unwrap();
    assert_eq!(
        engine.commands(),
        vec![FakeCommand::PlaceCall(
            ua,
            "sip:15551234567@sip.example.com".into()
        )],
        "dialpad numbers must route through the account's server"
    );
    assert_eq!(
        phone.call_state(call),
        &CallState::Outgoing {
            ringing: false,
            redirect: None
        }
    );
}

#[test]
fn uri_tel_and_feature_code_dests_resolve() {
    for (dialed, expected) in [
        ("sip:bob@elsewhere.example", "sip:bob@elsewhere.example"),
        ("alice@elsewhere.example", "alice@elsewhere.example"),
        ("tel:+15551234567", "sip:+15551234567@sip.example.com"),
        ("*97#", "sip:*97%23@sip.example.com"),
        // Visual separators are decoration, not part of the number.
        ("01 23 45 67 89", "sip:0123456789@sip.example.com"),
        ("tel:+33 1 23 45 67 89", "sip:+33123456789@sip.example.com"),
        ("01-23.45 (67) 89", "sip:0123456789@sip.example.com"),
    ] {
        let (mut phone, engine, ua) = {
            let (mut phone, engine) = new_phone();
            let ua = phone
                .register_account(account("sip.example.com", "alice"))
                .unwrap();
            engine.emit(EngineEvent::Registered(ua));
            phone.poll();
            engine.clear_commands();
            (phone, engine, ua)
        };

        phone.place_call(ua, dialed.into()).unwrap();
        assert_eq!(
            engine.commands(),
            vec![FakeCommand::PlaceCall(ua, expected.into())],
            "dest {dialed:?} resolved wrongly"
        );
    }
}

#[test]
fn bare_number_without_account_reaches_engine_unchanged() {
    let (mut phone, engine) = new_phone();
    let call = phone.place_call(7, "15551234567".into()).unwrap();
    assert_eq!(
        engine.commands(),
        vec![FakeCommand::PlaceCall(7, "15551234567".into())],
        "no server to route through — the engine must see the raw dest"
    );
    assert_eq!(
        phone.call_state(call),
        &CallState::Outgoing {
            ringing: false,
            redirect: None
        }
    );
}

#[test]
fn bare_number_with_separators_without_account_is_cleaned() {
    let (mut phone, engine) = new_phone();
    phone.place_call(7, "01 23 45 67 89".into()).unwrap();
    assert_eq!(
        engine.commands(),
        vec![FakeCommand::PlaceCall(7, "0123456789".into())],
        "cleaning must not depend on a registered server"
    );
}

#[test]
fn full_call_lifecycle_outgoing() {
    let (mut phone, engine) = new_phone();
    let ua = phone
        .register_account(account("sip.example.com", "alice"))
        .unwrap();
    engine.emit(EngineEvent::Registered(ua));
    phone.poll();

    let call = phone.place_call(ua, "sip:bob@example.com".into()).unwrap();
    assert_eq!(
        phone.call_state(call),
        &CallState::Outgoing {
            ringing: false,
            redirect: None
        }
    );
    assert_eq!(
        engine.commands(),
        vec![
            FakeCommand::AddAccount,
            FakeCommand::PlaceCall(ua, "sip:bob@example.com".into())
        ]
    );

    // The phone bound the dial to the id the engine returned on the spot;
    // everything after that for this call is this call's.
    engine.emit(EngineEvent::CallEstablished { id: call });
    phone.poll();
    assert_eq!(phone.call_state(call), &CallState::Active);

    phone.toggle_mute(call).unwrap();
    assert!(phone.muted(call));
    phone.toggle_hold(call).unwrap();
    assert_eq!(phone.call_state(call), &CallState::Held);
    phone.toggle_hold(call).unwrap();
    assert_eq!(phone.call_state(call), &CallState::Active);
    phone.send_dtmf(call, '5').unwrap();

    phone.hangup(call).unwrap();
    assert_eq!(
        phone.call_state(call),
        &CallState::Idle,
        "a locally-ended call is removed from the tracked calls"
    );
    assert_eq!(
        engine.commands(),
        vec![
            FakeCommand::AddAccount,
            FakeCommand::PlaceCall(ua, "sip:bob@example.com".into()),
            FakeCommand::SetMute(call, true),
            FakeCommand::SetHold(call, true),
            FakeCommand::SetHold(call, false),
            FakeCommand::SendDtmf(call, '5'),
            FakeCommand::Hangup(call),
        ]
    );
}

#[test]
fn incoming_call_answered_then_remote_hangs_up() {
    let (mut phone, engine) = new_phone();
    let ua = phone
        .register_account(account("sip.example.com", "alice"))
        .unwrap();
    engine.emit(EngineEvent::Registered(ua));
    phone.poll();

    engine.emit(EngineEvent::IncomingCall {
        ua,
        id: 9,
        peer: "sip:carol@example.com".into(),
    });
    let events = phone.poll();
    let call = 9;
    assert_eq!(phone.call_state(call), &CallState::Incoming);
    assert_eq!(phone.peer(call), Some("sip:carol@example.com"));
    assert!(
        events.iter().any(|e| matches!(
            e,
            PhoneEvent::IncomingCall { ua: u, call: c, peer }
                if *u == ua && *c == 9 && peer == "sip:carol@example.com"
        )),
        "UI must be alerted of the ringing call, with its account",
    );

    phone.answer(call).unwrap();
    assert_eq!(phone.call_state(call), &CallState::Active);
    assert_eq!(engine.commands().last(), Some(&FakeCommand::Answer(9)));

    engine.emit(EngineEvent::CallEstablished { id: 9 });
    phone.poll();
    assert_eq!(phone.call_state(call), &CallState::Active);

    engine.emit(EngineEvent::CallClosed {
        id: 9,
        reason: "Call terminated".into(),
    });
    let events = phone.poll();
    assert_eq!(phone.call_state(call), &CallState::Idle);
    assert!(!phone.call_ids().contains(&9), "a closed call is forgotten");
    assert!(
        events.iter().any(|e| matches!(
            e,
            PhoneEvent::CallEnded { ua: _, call: c, peer, .. } if *c == 9 && peer == "sip:carol@example.com"
        )),
        "UI must be told the call ended"
    );
}

#[test]
fn second_incoming_while_active_is_busy_rejected() {
    let (mut phone, engine) = new_phone();
    let ua = phone
        .register_account(account("sip.example.com", "alice"))
        .unwrap();
    engine.emit(EngineEvent::Registered(ua));
    phone.poll();

    engine.emit(EngineEvent::IncomingCall {
        ua,
        id: 9,
        peer: "sip:carol@example.com".into(),
    });
    phone.poll();
    phone.answer(9).unwrap();
    engine.clear_commands();

    // Second caller rings while the line is active, with no busy rule set.
    engine.emit(EngineEvent::IncomingCall {
        ua,
        id: 10,
        peer: "sip:dave@example.com".into(),
    });
    phone.poll();
    // The engine no longer replies on its own (call_max_calls is 4): the
    // phone sends the 486, and only for the second call.
    assert_eq!(engine.commands(), vec![FakeCommand::RejectBusy(10)]);
    assert_eq!(phone.call_state(9), &CallState::Active);
    assert_eq!(phone.peer(9), Some("sip:carol@example.com"));

    // The rejected call's own close must not end the active call either.
    engine.emit(EngineEvent::CallClosed {
        id: 10,
        reason: "declined".into(),
    });
    phone.poll();
    assert_eq!(phone.call_state(9), &CallState::Active);
}

#[test]
fn two_calls_on_two_lines_are_independent() {
    let (mut phone, engine) = new_phone();
    let a = phone
        .register_account(account("sip.example.com", "alice"))
        .unwrap();
    let b = phone
        .register_account(account("sip.example.com", "bob"))
        .unwrap();
    engine.emit(EngineEvent::Registered(a));
    engine.emit(EngineEvent::Registered(b));
    phone.poll();

    // Outgoing call on line A; incoming call on line B.
    let call_a = phone.place_call(a, "sip:carol@example.com".into()).unwrap();
    engine.emit(EngineEvent::IncomingCall {
        ua: b,
        id: 9,
        peer: "sip:dave@example.com".into(),
    });
    phone.poll();
    let call_b = 9;
    assert_eq!(
        phone.call_state(call_a),
        &CallState::Outgoing {
            ringing: false,
            redirect: None
        }
    );
    assert_eq!(phone.call_state(call_b), &CallState::Incoming);

    // Control each independently.
    engine.emit(EngineEvent::CallEstablished { id: call_a });
    phone.poll();
    phone.toggle_mute(call_a).unwrap();
    assert!(phone.muted(call_a));
    assert!(!phone.muted(call_b), "mute on A must not affect B");

    // Answer B and hang up A; both independent.
    phone.answer(call_b).unwrap();
    assert_eq!(phone.call_state(call_b), &CallState::Active);
    phone.hangup(call_a).unwrap();
    assert_eq!(
        phone.call_state(call_a),
        &CallState::Idle,
        "locally-ended call is removed from the collection"
    );
    assert_eq!(
        phone.call_state(call_b),
        &CallState::Active,
        "ending A must not affect B"
    );
}

#[test]
fn simultaneous_incoming_calls_on_two_accounts_stay_independent() {
    let (mut phone, engine) = new_phone();
    let a = phone
        .register_account(account("sip.example.com", "alice"))
        .unwrap();
    let b = phone
        .register_account(account("sip.example.com", "bob"))
        .unwrap();
    engine.emit(EngineEvent::Registered(a));
    engine.emit(EngineEvent::Registered(b));
    phone.poll();
    engine.clear_commands();

    // Both INVITEs arrive before one poll tick: neither line is active yet.
    engine.emit(EngineEvent::IncomingCall {
        ua: a,
        id: 9,
        peer: "sip:carol@example.com".into(),
    });
    engine.emit(EngineEvent::IncomingCall {
        ua: b,
        id: 10,
        peer: "sip:dave@example.com".into(),
    });
    let events = phone.poll();

    assert_eq!(phone.call_state(9), &CallState::Incoming);
    assert_eq!(phone.call_state(10), &CallState::Incoming);
    assert_eq!(phone.peer(9), Some("sip:carol@example.com"));
    assert_eq!(phone.peer(10), Some("sip:dave@example.com"));
    for (ua, call) in [(a, 9), (b, 10)] {
        assert!(
            events.iter().any(|e| matches!(
                e,
                PhoneEvent::IncomingCall { ua: event_ua, call: event_call, .. }
                    if *event_ua == ua && *event_call == call
            )),
            "call {call} must keep its owning account {ua}"
        );
    }

    phone.answer(10).unwrap();
    assert_eq!(phone.call_state(10), &CallState::Active);
    assert_eq!(
        phone.call_state(9),
        &CallState::Incoming,
        "answering B must not answer or busy-reject A"
    );
    phone.answer(9).unwrap();
    assert_eq!(phone.call_state(9), &CallState::Active);
    assert_eq!(phone.call_state(10), &CallState::Active);
    assert!(
        !engine
            .commands()
            .iter()
            .any(|command| matches!(command, FakeCommand::RejectBusy(_))),
        "different accounts must not busy-reject each other"
    );
}

#[test]
fn concurrent_calls_on_two_accounts_reach_active_together() {
    // Two lines can be in calls at the same time — per-line busy rules do
    // not leak across accounts.
    let (mut phone, engine) = new_phone();
    let a = phone
        .register_account(account("sip.example.com", "alice"))
        .unwrap();
    let b = phone
        .register_account(account("sip.example.com", "bob"))
        .unwrap();
    engine.emit(EngineEvent::Registered(a));
    engine.emit(EngineEvent::Registered(b));
    phone.poll();
    engine.clear_commands();

    let call_a = phone.place_call(a, "sip:carol@example.com".into()).unwrap();
    let call_b = phone.place_call(b, "sip:dave@example.com".into()).unwrap();
    engine.emit(EngineEvent::CallEstablished { id: call_a });
    engine.emit(EngineEvent::CallEstablished { id: call_b });
    phone.poll();

    assert_eq!(phone.call_state(call_a), &CallState::Active);
    assert_eq!(phone.call_state(call_b), &CallState::Active);
    // Only one AddAccount per line, one PlaceCall per line.
    assert_eq!(
        engine.commands(),
        vec![
            FakeCommand::PlaceCall(a, "sip:carol@example.com".into()),
            FakeCommand::PlaceCall(b, "sip:dave@example.com".into()),
        ]
    );
}

#[test]
fn incoming_call_to_disabled_account_is_not_tracked() {
    // An INVITE can arrive while its account is being removed; the engine
    // drops it, and a misattributed event must not create a phantom call.
    let (mut phone, engine) = new_phone();
    phone
        .register_account(account("sip.example.com", "alice"))
        .unwrap();
    phone.unregister(1).unwrap();

    engine.emit(EngineEvent::IncomingCall {
        ua: 1,
        id: 9,
        peer: "sip:carol@example.com".into(),
    });
    phone.poll();
    assert!(
        phone.call_ids().is_empty(),
        "an event for an untracked account must not create a call"
    );
}

#[test]
fn outgoing_180_marks_the_snapshot_until_answered_or_closed() {
    let (mut phone, engine) = new_phone();
    let ua = phone
        .register_account(account("sip.example.com", "alice"))
        .unwrap();
    engine.emit(EngineEvent::Registered(ua));
    phone.poll();

    let call = phone.place_call(ua, "sip:bob@example.com".into()).unwrap();
    // Dialing alone is silent: no 180 has arrived, no marker.
    assert_eq!(
        phone.call_state(call),
        &CallState::Outgoing {
            ringing: false,
            redirect: None
        }
    );

    // The server's 180 Ringing: the far end is ringing, and the snapshot
    // carries the marker (this is what the shells key the ringback on).
    engine.emit(EngineEvent::CallRinging { id: call });
    phone.poll();
    assert_eq!(
        phone.call_state(call),
        &CallState::Outgoing {
            ringing: true,
            redirect: None
        }
    );
    assert_eq!(
        phone.snapshot().calls[0].state,
        CallState::Outgoing {
            ringing: true,
            redirect: None
        }
    );

    // Early media (183 with SDP) is the network's own signal: marker clears
    // while the call is still outgoing.
    engine.emit(EngineEvent::CallProgress { id: call });
    phone.poll();
    assert_eq!(
        phone.call_state(call),
        &CallState::Outgoing {
            ringing: false,
            redirect: None
        }
    );

    engine.emit(EngineEvent::CallRinging { id: call });
    phone.poll();
    assert_eq!(
        phone.call_state(call),
        &CallState::Outgoing {
            ringing: true,
            redirect: None
        }
    );

    // Answered: the marker is gone with the state.
    engine.emit(EngineEvent::CallEstablished { id: call });
    phone.poll();
    assert_eq!(phone.call_state(call), &CallState::Active);
}

#[test]
fn outgoing_closed_while_ringing_ends_failed() {
    let (mut phone, engine) = new_phone();
    let ua = phone
        .register_account(account("sip.example.com", "alice"))
        .unwrap();
    engine.emit(EngineEvent::Registered(ua));
    phone.poll();

    let call = phone.place_call(ua, "sip:bob@example.com".into()).unwrap();
    engine.emit(EngineEvent::CallRinging { id: call });
    phone.poll();
    assert_eq!(
        phone.call_state(call),
        &CallState::Outgoing {
            ringing: true,
            redirect: None
        }
    );

    engine.emit(EngineEvent::CallClosed {
        id: call,
        reason: "603 Decline".into(),
    });
    phone.poll();
    assert_eq!(phone.call_state(call), &CallState::Idle);
    assert!(
        !phone.call_ids().contains(&call),
        "a closed call is dropped from the live map"
    );
    // The ended row is shown once (reason + missed alert), then removed.
    let snap = phone.snapshot();
    assert_eq!(snap.calls.len(), 1);
    assert_eq!(
        snap.calls[0].state,
        CallState::Ended(softphone_core::call::CallEnd::Failed("603 Decline".into()))
    );
    phone.poll();
    assert!(phone.snapshot().calls.is_empty());
}

#[test]
fn locally_ended_row_survives_one_poll_then_clears() {
    let (mut phone, engine) = new_phone();
    let ua = phone
        .register_account(account("sip.example.com", "alice"))
        .unwrap();
    engine.emit(EngineEvent::Registered(ua));
    phone.poll();

    let call = phone.place_call(ua, "sip:bob@example.com".into()).unwrap();
    engine.emit(EngineEvent::CallEstablished { id: call });
    phone.poll();
    assert_eq!(phone.call_state(call), &CallState::Active);

    // Ended between polls by a local hangup: a shell reading the snapshot
    // before the next poll still sees the ended row.
    phone.hangup(call).unwrap();
    let snap = phone.snapshot();
    assert_eq!(snap.calls.len(), 1);
    assert!(matches!(snap.calls[0].state, CallState::Ended(_)));

    // The first poll after the local end carries the row (and reports the
    // end); the row is still in the snapshot that poll emitted.
    let events = phone.poll();
    assert!(events
        .iter()
        .any(|e| matches!(e, PhoneEvent::CallEnded { call: c, .. } if *c == call)));
    assert_eq!(phone.snapshot().calls.len(), 1);

    // The next poll retires it.
    phone.poll();
    assert!(phone.snapshot().calls.is_empty());
}

#[test]
fn outgoing_call_rejected_surfaces_sip_reason() {
    let (mut phone, engine) = new_phone();
    let ua = phone
        .register_account(account("sip.example.com", "alice"))
        .unwrap();
    engine.emit(EngineEvent::Registered(ua));
    phone.poll();

    let call = phone.place_call(ua, "sip:bob@example.com".into()).unwrap();
    // The close arrives before the phone has polled, but it carries the id
    // the engine gave the dial.
    engine.emit(EngineEvent::CallClosed {
        id: call,
        reason: "486 Busy Here".into(),
    });
    let events = phone.poll();
    assert!(events
        .iter()
        .any(|e| matches!(e, PhoneEvent::CallEnded { .. })));
    assert_eq!(phone.call_state(call), &CallState::Idle);
}

#[test]
fn rejects_invalid_account_before_touching_engine() {
    let (mut phone, engine) = new_phone();
    let mut bad = account("sip.example.com", "alice");
    bad.password = "a;b".into();
    assert_eq!(
        phone.register_account(bad),
        Err(PhoneError::Config(ConfigError::Invalid))
    );
    assert!(engine.commands().is_empty());
    assert!(phone.account_ids().is_empty());
}

#[test]
fn engine_register_failure_surfaces_as_unreachable() {
    let (mut phone, engine) = new_phone();
    engine.fail_next_register();
    // Registration accepted but the retry path below fails synchronously:
    // arm the failure for the *retry*, exercised via the retry timer here.
    engine.clear_commands();
    let ua = phone
        .register_account(account("sip.example.com", "alice"))
        .unwrap();
    engine.emit(EngineEvent::RegisterFailed(ua, RegFailure::Unreachable));
    phone.poll();
    // The retry fires after the base delay and hits the armed failure.
    std::thread::sleep(softphone_core::account::RETRY_BASE + std::time::Duration::from_millis(50));
    phone.poll();
    assert_eq!(
        phone.account_state(ua),
        AccountState::Failed(RegFailure::Unreachable),
        "a retry that cannot start must surface as a failure"
    );
}

#[test]
fn ended_calls_log_correct_direction_and_utc_timestamp() {
    use softphone_core::db::Db;
    use softphone_core::history::{self, Direction};

    let db = std::sync::Arc::new(Db::memory());
    history::create_table(&db.lock().unwrap()).unwrap();
    let (mut phone, engine) = new_phone();
    phone = phone.with_db(db.clone());
    let ua = phone
        .register_account(account("sip.example.com", "alice"))
        .unwrap();
    engine.emit(EngineEvent::Registered(ua));
    phone.poll();

    // 1. Answered incoming call, remote hangs up → incoming.
    engine.emit(EngineEvent::IncomingCall {
        ua,
        id: 1,
        peer: "sip:carol@example.com".into(),
    });
    phone.poll();
    phone.answer(1).unwrap();
    engine.emit(EngineEvent::CallClosed {
        id: 1,
        reason: "bye".into(),
    });
    phone.poll();

    // 2. Declined incoming call → missed.
    engine.emit(EngineEvent::IncomingCall {
        ua,
        id: 2,
        peer: "sip:dave@example.com".into(),
    });
    phone.poll();
    phone.reject(2).unwrap();
    engine.emit(EngineEvent::CallClosed {
        id: 2,
        reason: "cancel".into(),
    });
    phone.poll();

    // 3. Caller cancels before we answer → missed.
    engine.emit(EngineEvent::IncomingCall {
        ua,
        id: 3,
        peer: "sip:erin@example.com".into(),
    });
    phone.poll();
    engine.emit(EngineEvent::CallClosed {
        id: 3,
        reason: "cancel".into(),
    });
    phone.poll();

    // 4. Outgoing call we hang up → outgoing.
    let call4 = phone.place_call(ua, "sip:bob@example.com".into()).unwrap();
    engine.emit(EngineEvent::CallClosed {
        id: call4,
        reason: "bye".into(),
    });
    phone.poll();

    let recents = history::recent_calls(&db.lock().unwrap(), 10).unwrap();
    let direction_of = |p: &str| {
        recents
            .iter()
            .find(|r| r.peer.contains(p))
            .unwrap_or_else(|| panic!("no history row for {p}"))
            .direction
    };
    assert_eq!(direction_of("carol"), Direction::Incoming);
    assert_eq!(direction_of("dave"), Direction::Missed);
    assert_eq!(direction_of("erin"), Direction::Missed);
    assert_eq!(direction_of("bob"), Direction::Outgoing);
    assert_eq!(recents.len(), 4, "exactly one row per call");
    assert!(
        recents.iter().all(|r| r.started_at.ends_with('Z')),
        "timestamps must be Z-suffixed so JS parses them as UTC"
    );
    assert_eq!(
        recents
            .iter()
            .find(|r| r.peer.contains("erin"))
            .unwrap()
            .duration_secs,
        None,
        "missed calls carry no duration"
    );
    // Every row names the line that owned the call.
    assert!(
        recents
            .iter()
            .all(|r| r.account_address.as_deref() == Some("sip:alice@sip.example.com")),
        "history rows must carry the owning account's AOR"
    );
}

#[test]
fn failed_outgoing_call_logs_its_failure_class() {
    use softphone_core::db::Db;
    use softphone_core::history;

    let db = std::sync::Arc::new(Db::memory());
    history::create_table(&db.lock().unwrap()).unwrap();
    let (mut phone, engine) = new_phone();
    phone = phone.with_db(db.clone());
    let ua = phone
        .register_account(account("sip.example.com", "alice"))
        .unwrap();
    engine.emit(EngineEvent::Registered(ua));
    phone.poll();

    let call = phone.place_call(ua, "sip:bob@example.com".into()).unwrap();
    engine.emit(EngineEvent::CallClosed {
        id: call,
        reason: "603 Decline".into(),
    });
    phone.poll();

    let recents = history::recent_calls(&db.lock().unwrap(), 10).unwrap();
    assert_eq!(recents.len(), 1, "one row for the failed call");
    assert_eq!(recents[0].failure_class.as_deref(), Some("declined"));
    assert_eq!(recents[0].failure_code, Some(603));
    assert_eq!(
        recents[0].failure_reason.as_deref(),
        Some("603 Decline"),
        "the close text survives for the \"other\" fallback"
    );
}

#[test]
fn two_lines_log_their_own_aor() {
    use softphone_core::db::Db;
    use softphone_core::history::{self, Direction};

    let db = std::sync::Arc::new(Db::memory());
    history::create_table(&db.lock().unwrap()).unwrap();
    let (mut phone, engine) = new_phone();
    phone = phone.with_db(db.clone());
    let a = phone
        .register_account(account("sip.example.com", "alice"))
        .unwrap();
    let b = phone
        .register_account(account("sip.example.com", "bob"))
        .unwrap();
    engine.emit(EngineEvent::Registered(a));
    engine.emit(EngineEvent::Registered(b));
    phone.poll();

    let call_a = phone.place_call(a, "sip:carol@example.com".into()).unwrap();
    let call_b = phone.place_call(b, "sip:dave@example.com".into()).unwrap();
    engine.emit(EngineEvent::CallClosed {
        id: call_b,
        reason: "bye".into(),
    });
    phone.poll();
    engine.emit(EngineEvent::CallClosed {
        id: call_a,
        reason: "bye".into(),
    });
    phone.poll();

    let recents = history::recent_calls(&db.lock().unwrap(), 10).unwrap();
    assert_eq!(recents.len(), 2);
    assert_eq!(
        recents
            .iter()
            .find(|r| r.peer.contains("carol"))
            .unwrap()
            .account_address
            .as_deref(),
        Some("sip:alice@sip.example.com"),
        "each row is attributed to the line that placed it"
    );
    assert_eq!(
        recents
            .iter()
            .find(|r| r.peer.contains("dave"))
            .unwrap()
            .account_address
            .as_deref(),
        Some("sip:bob@sip.example.com")
    );
    assert!(recents.iter().all(|r| r.direction == Direction::Outgoing));
}

#[test]
fn local_hangup_without_engine_echo_still_logs() {
    // baresip-sys suppresses the engine's CallClosed echo for a locally
    // initiated hangup; history logging must not depend on that echo.
    use softphone_core::db::Db;
    use softphone_core::history;

    let db = std::sync::Arc::new(Db::memory());
    history::create_table(&db.lock().unwrap()).unwrap();
    let (mut phone, engine) = new_phone();
    phone = phone.with_db(db.clone());
    let ua = phone
        .register_account(account("sip.example.com", "alice"))
        .unwrap();
    engine.emit(EngineEvent::Registered(ua));
    phone.poll();

    let call = phone.place_call(ua, "sip:bob@example.com".into()).unwrap();
    engine.emit(EngineEvent::CallEstablished { id: call });
    phone.poll();
    phone.hangup(call).unwrap();
    phone.poll();

    let recents = history::recent_calls(&db.lock().unwrap(), 10).unwrap();
    assert_eq!(recents.len(), 1, "local hangup must log one row");
    assert_eq!(recents[0].direction, history::Direction::Outgoing);
    assert_eq!(
        recents[0].account_address.as_deref(),
        Some("sip:alice@sip.example.com")
    );
}

/// The local hangup of an answered incoming call is a connected call. The
/// history row must say `incoming` (with its real duration), not `missed`,
/// or the event's `connected: true` and the history row disagree.
#[test]
fn answered_incoming_local_hangup_logs_incoming_not_missed() {
    use softphone_core::db::Db;
    use softphone_core::history;

    let db = std::sync::Arc::new(Db::memory());
    history::create_table(&db.lock().unwrap()).unwrap();
    let (mut phone, engine) = new_phone();
    phone = phone.with_db(db.clone());
    let ua = phone
        .register_account(account("sip.example.com", "alice"))
        .unwrap();
    engine.emit(EngineEvent::Registered(ua));
    phone.poll();

    engine.emit(EngineEvent::IncomingCall {
        ua,
        id: 9,
        peer: "sip:carol@example.com".into(),
    });
    phone.poll();
    phone.answer(9).unwrap();
    phone.poll();
    phone.hangup(9).unwrap();
    phone.poll();

    let recents = history::recent_calls(&db.lock().unwrap(), 10).unwrap();
    assert_eq!(recents.len(), 1, "local hangup must log one row");
    assert_eq!(
        recents[0].direction,
        history::Direction::Incoming,
        "an answered incoming call is not missed"
    );
    assert!(
        recents[0].duration_secs.is_some(),
        "an answered call keeps its duration; a missed one drops it"
    );
}

#[test]
fn events_for_unknown_calls_and_accounts_do_not_disturb_the_rest() {
    // Closes and ring events for ids the phone never tracked (diverted
    // calls, removed accounts) are dropped, not guessed at.
    let (mut phone, engine) = new_phone();
    let ua = phone
        .register_account(account("sip.example.com", "alice"))
        .unwrap();
    engine.emit(EngineEvent::Registered(ua));
    phone.poll();

    engine.emit(EngineEvent::CallClosed {
        id: 42,
        reason: "stray".into(),
    });
    engine.emit(EngineEvent::IncomingCall {
        ua: 99,
        id: 42,
        peer: "sip:ghost@example.com".into(),
    });
    engine.emit(EngineEvent::RegisterFailed(99, RegFailure::Unreachable));
    let events = phone.poll();
    assert!(
        !events.iter().any(|e| matches!(
            e,
            PhoneEvent::CallEnded { .. } | PhoneEvent::IncomingCall { .. }
        )),
        "events for unknown ids/accounts must not surface: {events:?}"
    );
    assert!(phone.call_ids().is_empty());
    assert_eq!(phone.account_state(ua), AccountState::Registered);
}

/// Register, dial, and reach Active — the state DTMF is only valid in.
fn established_phone() -> (Phone, FakeEngine, softphone_core::engine::CallId) {
    let (mut phone, engine, ua) = testing::phone();
    let call = phone.place_call(ua, "sip:bob@example.com".into()).unwrap();
    engine.emit(EngineEvent::CallEstablished { id: call });
    phone.poll();
    assert_eq!(phone.call_state(call), &CallState::Active);
    (phone, engine, call)
}

#[test]
fn dtmf_while_not_active_is_an_error_not_silence() {
    let (mut phone, engine, ua) = testing::phone();
    let call = phone.place_call(ua, "sip:bob@example.com".into()).unwrap();
    assert_eq!(
        phone.call_state(call),
        &CallState::Outgoing {
            ringing: false,
            redirect: None
        }
    );

    // A key pressed on a ringing-out call must not vanish: the UI gets an
    // error it can show, and the engine never sees the digit.
    let err = phone.send_dtmf(call, '5').unwrap_err();
    assert!(matches!(err, PhoneError::NotActive), "got: {err:?}");
    assert!(
        !engine
            .commands()
            .iter()
            .any(|c| matches!(c, FakeCommand::SendDtmf(_, _))),
        "no digit may reach the engine"
    );
}

#[test]
fn dtmf_with_invalid_digit_is_an_error() {
    let (mut phone, _engine, call) = established_phone();

    let err = phone.send_dtmf(call, 'a').unwrap_err();
    assert!(matches!(err, PhoneError::InvalidDigit('a')), "got: {err:?}");
}

#[test]
fn dtmf_while_active_reaches_the_engine() {
    let (mut phone, engine, call) = established_phone();

    phone.send_dtmf(call, '5').unwrap();
    assert!(
        engine
            .commands()
            .iter()
            .any(|c| matches!(c, FakeCommand::SendDtmf(c, '5') if *c == call)),
        "an active call must forward the digit"
    );
}

/// A closed call is still reported once, as `ended`, so the shells can show
/// the end reason and post a missed-call notification, then it leaves the
/// snapshot. The live maps drop it immediately: `call_ids` never contains a
/// closed call (multi-account port). Keeping only the snapshot row is what
/// lets several calls end independently without a "current call" record.
#[test]
fn a_closed_call_is_visible_in_one_snapshot_as_ended() {
    use softphone_core::call::CallEnd;
    let (mut phone, engine) = new_phone();
    let ua = phone
        .register_account(account("sip.example.com", "alice"))
        .unwrap();
    engine.emit(EngineEvent::Registered(ua));
    phone.poll();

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
    let snapshot = events
        .iter()
        .find_map(|e| match e {
            PhoneEvent::Snapshot(s) => Some(s),
            _ => None,
        })
        .expect("the close must produce a snapshot");
    let ended = snapshot
        .calls
        .iter()
        .find(|c| c.id == 9)
        .expect("the ended call must be in the snapshot once");
    assert_eq!(ended.state, CallState::Ended(CallEnd::Missed));
    assert!(phone.call_ids().is_empty(), "an ended call is not live");

    let next = phone.poll();
    let snapshot = next
        .iter()
        .find_map(|e| match e {
            PhoneEvent::Snapshot(s) => Some(s),
            _ => None,
        })
        .expect("the ended row leaving must produce a snapshot");
    assert!(
        !snapshot.calls.iter().any(|c| c.id == 9),
        "the ended row is gone on the next tick"
    );
}

/// Saving an account again must not add a second UA for the same AOR: the
/// Tauri Settings form, codec save and forwarding save all resubmit the
/// account. Identical config is a no-op; a changed config replaces the old
/// handle. The engine's own start is what registration needs, so a save is
/// not a "retry" (that path arms its own backoff).
#[test]
fn re_saving_an_account_keeps_one_registration() {
    let (mut phone, engine) = new_phone();
    let config = account("sip.example.com", "alice");
    let first = phone.register_account(config.clone()).unwrap();
    engine.emit(EngineEvent::Registered(first));
    phone.poll();
    engine.clear_commands();

    let again = phone.register_account(config.clone()).unwrap();
    assert_eq!(again, first, "the same AOR and config reuses its handle");
    assert_eq!(
        engine.commands(),
        Vec::new(),
        "an unchanged save must not touch the engine"
    );

    // A changed display name is a real account edit: the old UA goes, the new
    // one takes its place under a fresh handle.
    let mut edited = config;
    edited.display_name = Some("Alice".into());
    let replaced = phone.register_account(edited).unwrap();
    assert_ne!(replaced, first, "an edit gets a fresh engine handle");
    assert_eq!(
        engine.commands(),
        vec![FakeCommand::RemoveAccount(first), FakeCommand::AddAccount],
        "the old handle is removed before the new one is added"
    );
    assert_eq!(phone.account_ids(), vec![replaced]);
}
