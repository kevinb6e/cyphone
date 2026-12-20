//! Presence and message-waiting through the `FakeEngine` — the three
//! presence-mwi requirements, checked by what the phone asks the engine for
//! and what the shell receives.

// Switched off in shipped builds (`softphone-core/src/features.rs`): this
// file is presence and message-waiting, which is built but not enabled. Run it with
// `cargo test --features unproven`.
#![cfg(feature = "unproven")]

use softphone_core::config::AccountConfig;
use softphone_core::db::Db;
use softphone_core::engine::{EngineEvent, PhoneEvent, PresenceStatus};
use softphone_core::phone::Phone;
use softphone_core::testing::{self, FakeCommand, FakeEngine};

fn config() -> AccountConfig {
    testing::account()
}

/// A phone with a contact book: one SIP contact, one phone-only contact, and
/// the ids to assert against.
fn phone_with_contacts() -> (Phone, FakeEngine, i64, i64, u64) {
    let engine = FakeEngine::default();
    let db = std::sync::Arc::new(Db::memory());
    softphone_core::contacts::create_table(&db.lock().unwrap()).expect("contacts table");
    let mut phone = Phone::new(Box::new(engine.clone())).with_db(db);
    let sip = phone
        .add_contact("Alice", "alice@example.com", false)
        .unwrap()
        .id;
    let plain = phone.add_contact("Bob", "1234", false).unwrap().id;
    let ua = phone.register_account(config()).unwrap();
    engine.clear_commands();
    (phone, engine, sip, plain, ua)
}

fn subscribe_commands(engine: &FakeEngine) -> Vec<String> {
    engine
        .commands()
        .into_iter()
        .filter_map(|c| match c {
            FakeCommand::SubscribePresence(uri) => Some(uri),
            _ => None,
        })
        .collect()
}

/// Registering asks for the SIP contacts only — a phone number has no host
/// to subscribe to — and does it once per URI.
#[test]
fn registering_subscribes_only_sip_contacts() {
    let (mut phone, engine, _sip, _plain, ua) = phone_with_contacts();
    engine.emit(EngineEvent::Registered(ua));
    let _ = phone.poll();

    assert_eq!(
        subscribe_commands(&engine),
        vec!["sip:alice@example.com".to_string()],
        "the SIP contact is watched, the phone-number contact is not"
    );
}

/// A re-registration after a network drop restores the subscriptions.
#[test]
fn re_registration_subscribes_again() {
    let (mut phone, engine, _, _, ua) = phone_with_contacts();
    engine.emit(EngineEvent::Registered(ua));
    let _ = phone.poll();
    engine.clear_commands();
    engine.emit(EngineEvent::RegisterFailed(
        ua,
        softphone_core::account::RegFailure::Unreachable,
    ));
    let _ = phone.poll();
    engine.emit(EngineEvent::Registered(ua));
    let _ = phone.poll();
    assert_eq!(
        subscribe_commands(&engine),
        vec!["sip:alice@example.com".to_string()],
        "coming back up must re-ask for the subscription"
    );
}

/// A presence update reaches the shell mapped to its contact — and an update
/// for a URI nobody subscribed to is dropped, not attributed to anyone.
#[test]
fn presence_updates_map_to_their_contact() {
    let (mut phone, engine, sip, _plain, ua) = phone_with_contacts();
    engine.emit(EngineEvent::Registered(ua));
    let _ = phone.poll();

    engine.emit(EngineEvent::Presence {
        target: "sip:alice@example.com".into(),
        status: PresenceStatus::Busy,
    });
    engine.emit(EngineEvent::Presence {
        target: "sip:stranger@example.com".into(),
        status: PresenceStatus::Away,
    });
    let events = phone.poll();
    let statuses: Vec<(i64, PresenceStatus)> = events
        .iter()
        .filter_map(|e| match e {
            PhoneEvent::PresenceStatus { contact_id, status } => Some((*contact_id, *status)),
            _ => None,
        })
        .collect();
    assert_eq!(statuses, vec![(sip, PresenceStatus::Busy)]);
    assert!(
        !events.iter().any(|e| matches!(e, PhoneEvent::Notice(_))),
        "presence traffic must never raise a notice"
    );
}

/// The count follows the server, both ways, and lands in the snapshot.
#[test]
fn message_waiting_follows_the_server() {
    let (mut phone, engine, _, _, ua) = phone_with_contacts();
    engine.emit(EngineEvent::Registered(ua));
    let _ = phone.poll();
    assert_eq!(phone.snapshot().voicemail_unheard, 0);

    engine.emit(EngineEvent::MwiUpdate { unheard: 3 });
    let events = phone.poll();
    assert_eq!(phone.snapshot().voicemail_unheard, 3);
    assert!(
        events.iter().any(|e| matches!(
            e,
            PhoneEvent::Snapshot(s) if s.voicemail_unheard == 3
        )),
        "the shell learns the count from the snapshot"
    );

    engine.emit(EngineEvent::MwiUpdate { unheard: 0 });
    let _ = phone.poll();
    assert_eq!(phone.snapshot().voicemail_unheard, 0);
}

/// A server that refuses presence subscriptions leaves registration and calls
/// alone and raises no notice: the spec's "no error spam".
#[test]
fn a_server_without_presence_causes_no_notices() {
    let (mut phone, engine, _, _, ua) = phone_with_contacts();
    engine.fail_presence_subscriptions();
    engine.emit(EngineEvent::Registered(ua));
    let events = phone.poll();
    assert!(
        !events.iter().any(|e| matches!(
            e,
            PhoneEvent::Notice(_) | PhoneEvent::RegistrationFailed { .. }
        )),
        "a refused subscription is silent: got {events:?}"
    );
    assert_eq!(
        phone.snapshot().accounts[0].state,
        softphone_core::account::AccountState::Registered,
        "registration is unaffected"
    );
    // Several polls later: still silent.
    for _ in 0..3 {
        let more = phone.poll();
        assert!(!more.iter().any(|e| matches!(e, PhoneEvent::Notice(_))));
    }
}
