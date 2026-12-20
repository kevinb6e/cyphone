//! The four unproven surfaces, checked from the off side: transfer,
//! forwarding, presence and message-waiting must not reach the engine at all
//! while `features::UNPROVEN` is false.
//!
//! The companion file for the on side is built from the same specs
//! (`call_transfer.rs`, `call_forwarding.rs`, `presence_mwi.rs`), and is gated
//! on the `unproven` feature. This one is gated the other way, so exactly one
//! of the two runs in any build.

#![cfg(not(feature = "unproven"))]

use softphone_core::config::{AccountConfig, Forwarding};
use softphone_core::db::Db;
use softphone_core::engine::EngineEvent;
use softphone_core::phone::Phone;
use softphone_core::testing::{FakeCommand, FakeEngine};

fn config() -> AccountConfig {
    softphone_core::testing::account()
}

fn phone() -> (Phone, FakeEngine, u64) {
    let engine = FakeEngine::default();
    let mut phone = Phone::new(Box::new(engine.clone()));
    let ua = phone.register_account(config()).unwrap();
    engine.clear_commands();
    (phone, engine, ua)
}

/// No REFER, and the user is told rather than left pressing a dead button.
#[test]
fn transfer_is_refused() {
    let (mut phone, engine, ua) = phone();
    let call = phone.place_call(ua, "1001".into()).unwrap();
    engine.emit(EngineEvent::CallEstablished { id: call });
    let _ = phone.poll();
    engine.clear_commands();

    let err = phone.transfer(call, "1002".into()).expect_err("refused");
    assert!(err.to_string().contains("not enabled"), "got {err}");
    assert!(
        !engine
            .commands()
            .iter()
            .any(|c| matches!(c, FakeCommand::Transfer(..))),
        "nothing may reach the engine: {:?}",
        engine.commands()
    );
}

/// A rule saved on the account never reaches the engine, and the call still
/// rings in the app — the same as with forwarding off.
#[test]
fn a_forwarding_rule_never_diverts() {
    let engine = FakeEngine::default();
    let mut with_rule = config();
    with_rule.forwarding = Forwarding {
        unconditional_target: "1003".into(),
        ..Default::default()
    };
    let mut phone = Phone::new(Box::new(engine.clone()));
    let ua = phone.register_account(with_rule).unwrap();
    engine.clear_commands();

    engine.emit(EngineEvent::IncomingCall {
        ua,
        id: 1,
        peer: "sip:bob@example.com".into(),
    });
    let _ = phone.poll();

    assert!(
        !engine
            .commands()
            .iter()
            .any(|c| matches!(c, FakeCommand::Divert(..) | FakeCommand::RejectBusy(_))),
        "the call must reach the app, not be diverted: {:?}",
        engine.commands()
    );
    assert_eq!(
        phone.snapshot().calls[0].state,
        softphone_core::CallState::Incoming,
        "the incoming call is the app's"
    );
    assert_eq!(
        phone.snapshot().accounts[0].config.forwarding,
        Forwarding::default(),
        "an unusable rule is not stored either"
    );
}

/// No presence SUBSCRIBE for any contact, SIP address or not.
#[test]
fn no_presence_subscription_is_made() {
    let engine = FakeEngine::default();
    let db = std::sync::Arc::new(Db::memory());
    softphone_core::contacts::create_table(&db.lock().unwrap()).expect("contacts table");
    let mut phone = Phone::new(Box::new(engine.clone())).with_db(db);
    phone
        .add_contact("Alice", "alice@example.com", false)
        .unwrap();
    let ua = phone.register_account(config()).unwrap();
    engine.clear_commands();

    engine.emit(EngineEvent::Registered(ua));
    let _ = phone.poll();

    assert!(
        !engine
            .commands()
            .iter()
            .any(|c| matches!(c, FakeCommand::SubscribePresence(_))),
        "nothing is watched: {:?}",
        engine.commands()
    );
}

/// The server's count is not adopted, so no chip can appear.
#[test]
fn message_waiting_is_ignored() {
    let (mut phone, engine, _ua) = phone();

    engine.emit(EngineEvent::MwiUpdate { unheard: 3 });
    let _ = phone.poll();
    assert_eq!(
        phone.snapshot().voicemail_unheard,
        0,
        "the count belongs to a feature that is switched off"
    );
}
