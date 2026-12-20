use super::account::{
    delete_account_on_owner, list_accounts_on_owner, save_account_on_owner,
    set_account_enabled_on_owner, transport_from,
};
use super::caller::{caller_display, caller_label, with_caller};
use super::shell::{
    alert_body, raises_window, ring_and_ringback, ring_wanted, ringback_wanted, shell_event, Alert,
    Notifier,
};
use super::*;
use crate::model::{AccountDto, AccountStatusDto, CallStateDto, EndDto, ShellStrings};
use softphone_core::config::{AccountConfig, Transport};
use softphone_core::engine::AudioCodec;
#[cfg(feature = "unproven")]
use softphone_core::engine::EngineEvent;
#[cfg(feature = "unproven")]
use softphone_core::testing::FakeCommand;
use softphone_core::testing::FakeEngine;
use std::collections::HashMap;
use std::sync::Mutex as StdMutex;
use std::time::{Duration, Instant};

/// Dials the phone asked for, in order (the `PlaceCall` commands).
#[cfg(feature = "unproven")]
fn dials(engine: &FakeEngine) -> Vec<String> {
    engine
        .commands()
        .into_iter()
        .filter_map(|c| match c {
            FakeCommand::PlaceCall(_, d) => Some(d),
            _ => None,
        })
        .collect()
}

/// Transfer steps the phone asked the engine for, in order.
#[cfg(feature = "unproven")]
fn transfer_cmds(engine: &FakeEngine) -> Vec<FakeCommand> {
    engine
        .commands()
        .into_iter()
        .filter(|c| {
            matches!(
                c,
                FakeCommand::Transfer(..)
                    | FakeCommand::TransferComplete(..)
                    | FakeCommand::TransferCancel(..)
            )
        })
        .collect()
}

/// In-memory credential store; never touches the OS keychain. Cloneable
/// so a test can keep a handle and assert on it after the move.
#[derive(Clone, Default)]
struct MemStore(std::sync::Arc<StdMutex<HashMap<String, String>>>);

impl PasswordStore for MemStore {
    fn save(&self, username: &str, password: &str) -> Result<(), String> {
        self.0
            .lock()
            .unwrap()
            .insert(username.into(), password.into());
        Ok(())
    }
    fn load(&self, username: &str) -> Result<Option<String>, String> {
        Ok(self.0.lock().unwrap().get(username).cloned())
    }
    fn delete(&self, username: &str) -> Result<(), String> {
        self.0.lock().unwrap().remove(username);
        Ok(())
    }
}

/// A credential store whose reads fail, wrapping a working one for writes.
/// Proves a delete still unregisters the AOR named in the account file when
/// the store itself is broken — the file stays readable when the store does
/// not.
struct BrokenReadStore(MemStore);

impl PasswordStore for BrokenReadStore {
    fn save(&self, username: &str, password: &str) -> Result<(), String> {
        self.0.save(username, password)
    }
    fn load(&self, _username: &str) -> Result<Option<String>, String> {
        Err("simulated credential-store failure".into())
    }
    fn delete(&self, username: &str) -> Result<(), String> {
        self.0.delete(username)
    }
}

fn test_account() -> AccountConfig {
    AccountConfig {
        server: "sip.example.com".into(),
        username: "alice".into(),
        password: "secret".into(),
        display_name: None,
        transport: Transport::Udp,
        stun_server: None,
        codecs: vec!["PCMU/8000/1".into()],
        forwarding: Default::default(),
    }
}

fn test_form() -> AccountForm {
    AccountForm {
        server: "sip.example.com".into(),
        username: "alice".into(),
        display_name: None,
        transport: "udp".into(),
        stun_server: None,
        codecs: Some(vec!["PCMU/8000/1".into()]),
        password: Some("secret".into()),
        forwarding: None,
    }
}

fn seed_account(
    dir: &std::path::Path,
    store: &MemStore,
    config: &AccountConfig,
    enabled: bool,
) -> String {
    let id = softphone_core::AccountId::new_v4();
    let stored = persistence::StoredAccount {
        server: config.server.clone(),
        username: config.username.clone(),
        display_name: config.display_name.clone(),
        transport: config.transport,
        stun_server: config.stun_server.clone(),
        codecs: config.codecs.clone(),
        forwarding: config.forwarding.clone(),
        position: None,
    };
    persistence::save_account_at(dir, &id, &stored, &config.password, store)
        .expect("seed stored account");
    if enabled {
        persistence::set_enabled(dir, &id, true).expect("seed enabled account");
    }
    id.to_string()
}

fn enabled_duplicate(tag: &str) -> (Phone, PathBuf, MemStore, String, String) {
    let mut phone = Phone::new(Box::new(FakeEngine::default()));
    let dir = temp_dir(tag);
    let _ = std::fs::remove_dir_all(&dir);
    let store = MemStore::default();
    let first = save_account_on_owner(&mut phone, &dir, &store, None, test_form())
        .expect("canonical account saves");
    let mut second_config = test_account();
    second_config.display_name = Some("Different duplicate config".into());
    let second = seed_account(&dir, &store, &second_config, true);
    (phone, dir, store, first, second)
}

fn temp_dir(tag: &str) -> PathBuf {
    std::env::temp_dir().join(format!("softphone-host-test-{tag}-{}", std::process::id()))
}

fn spawn_loop(
    phone: Phone,
    dir: PathBuf,
    store: Box<dyn PasswordStore>,
) -> (Sender<Cmd>, Receiver<UiEvent>, JoinHandle<()>) {
    let (tx, rx) = channel();
    let (ready_tx, ready_rx) = channel::<()>();
    let (ui_tx, ui_rx) = channel::<UiEvent>();
    let handle = thread::spawn(move || {
        PhoneHost::owner_loop(phone, rx, ready_tx, dir, store, move |ev| {
            let _ = ui_tx.send(ev);
        });
    });
    ready_rx.recv().expect("owner loop must start");
    (tx, ui_rx, handle)
}

fn wait_for_registering(ui_rx: &Receiver<UiEvent>) {
    let deadline = std::time::Instant::now() + Duration::from_secs(5);
    while std::time::Instant::now() < deadline {
        if let Ok(UiEvent::Snapshot { state }) = ui_rx.try_recv() {
            if state
                .accounts
                .iter()
                .any(|a| matches!(a.state, crate::model::AccountDto::Registering))
            {
                return;
            }
        }
        thread::sleep(Duration::from_millis(20));
    }
    panic!("UI must see the Registering snapshot");
}

/// Wait for a snapshot the predicate accepts (200ms poll ticks mean an
/// event may take a moment to come back round).
fn wait_for_snapshot(
    ui_rx: &Receiver<UiEvent>,
    want: impl Fn(&crate::model::UiSnapshot) -> bool,
) -> crate::model::UiSnapshot {
    let deadline = std::time::Instant::now() + Duration::from_secs(5);
    while std::time::Instant::now() < deadline {
        match ui_rx.try_recv() {
            Ok(UiEvent::Snapshot { state }) if want(&state) => return state,
            Ok(_) => {}
            Err(_) => thread::sleep(Duration::from_millis(20)),
        }
    }
    panic!("no matching snapshot arrived in time");
}

/// The four transfer commands cross the Tauri boundary: each one reaches
/// the phone on the owner thread and drives the engine step the
/// call-transfer spec names — REFER, the consultation dial, the
/// completion, the cancel.
#[cfg(feature = "unproven")]
#[test]
fn transfer_commands_reach_the_engine_through_the_owner_loop() {
    let engine = FakeEngine::default();
    let phone = Phone::new(Box::new(engine.clone()));
    let dir = temp_dir("transfer-cmds");
    let (tx, ui_rx, handle) = spawn_loop(phone, dir, Box::new(MemStore::default()));

    let (rep_tx, rep_rx) = channel();
    tx.send(Cmd::SaveAccount {
        id: None,
        form: test_form(),
        reply: rep_tx,
    })
    .unwrap();
    rep_rx.recv().unwrap().unwrap();
    wait_for_registering(&ui_rx);

    // An active call to transfer: the stub names the dial (id 1) the way
    // the real engine does, then the established event arrives.
    let (rep_tx, rep_rx) = channel();
    tx.send(Cmd::PlaceCall {
        ua: 1,
        dest: "sip:a@example.com".into(),
        reply: rep_tx,
    })
    .unwrap();
    rep_rx.recv().unwrap().unwrap();
    engine.emit(EngineEvent::CallEstablished { id: 1 });
    wait_for_snapshot(&ui_rx, |s| {
        s.calls
            .iter()
            .any(|c| matches!(c.state, CallStateDto::Active))
    });

    // Attended: the consultation is a second dial while A holds.
    let (rep_tx, rep_rx) = channel();
    tx.send(Cmd::TransferConsult {
        call: 1,
        dest: "sip:1002@example.com".into(),
        reply: rep_tx,
    })
    .unwrap();
    rep_rx.recv().unwrap().unwrap();
    assert_eq!(
        dials(&engine),
        ["sip:a@example.com", "sip:1002@example.com"]
    );
    // The engine names the consultation (Placed 2), then it answers —
    // only now is the completion offered.
    engine.emit(EngineEvent::CallEstablished { id: 2 });
    wait_for_snapshot(&ui_rx, |s| {
        s.calls
            .iter()
            .any(|c| c.consultation.as_ref().is_some_and(|x| x.answered))
    });

    let (rep_tx, rep_rx) = channel();
    tx.send(Cmd::TransferComplete {
        call: 1,
        reply: rep_tx,
    })
    .unwrap();
    rep_rx.recv().unwrap().unwrap();
    assert_eq!(
        transfer_cmds(&engine)[0],
        FakeCommand::TransferComplete(1, 2)
    );

    // Completion closes both legs; the window is back to no call.
    engine.emit(EngineEvent::CallClosed {
        id: 1,
        reason: "Call transfered".into(),
    });
    engine.emit(EngineEvent::CallClosed {
        id: 2,
        reason: "Call transfered".into(),
    });
    wait_for_snapshot(&ui_rx, |s| s.calls.is_empty());

    // Cancel path: a fresh call, a fresh consultation, cancelled.
    let (rep_tx, rep_rx) = channel();
    tx.send(Cmd::PlaceCall {
        ua: 1,
        dest: "sip:b@example.com".into(),
        reply: rep_tx,
    })
    .unwrap();
    rep_rx.recv().unwrap().unwrap();
    engine.emit(EngineEvent::CallEstablished { id: 3 });
    wait_for_snapshot(&ui_rx, |s| {
        s.calls
            .iter()
            .any(|c| matches!(c.state, CallStateDto::Active))
    });
    let (rep_tx, rep_rx) = channel();
    tx.send(Cmd::TransferConsult {
        call: 3,
        dest: "sip:1003@example.com".into(),
        reply: rep_tx,
    })
    .unwrap();
    rep_rx.recv().unwrap().unwrap();
    engine.emit(EngineEvent::CallEstablished { id: 4 });
    wait_for_snapshot(&ui_rx, |s| {
        s.calls
            .iter()
            .any(|c| c.consultation.as_ref().is_some_and(|x| x.answered))
    });
    let (rep_tx, rep_rx) = channel();
    tx.send(Cmd::TransferCancel {
        call: 3,
        reply: rep_tx,
    })
    .unwrap();
    rep_rx.recv().unwrap().unwrap();
    assert_eq!(transfer_cmds(&engine)[1], FakeCommand::TransferCancel(4));
    // The consultation record releases only when its leg is gone, the
    // same close the core test consumes after a cancel.
    engine.emit(EngineEvent::CallClosed {
        id: 4,
        reason: "Rejected by user".into(),
    });
    // The first call is active again with the consultation gone.
    wait_for_snapshot(&ui_rx, |s| {
        s.calls
            .iter()
            .any(|c| c.id == "3" && matches!(c.state, CallStateDto::Active))
            && !s.calls.iter().any(|c| c.id == "4")
    });

    // Give the owner loop a poll tick to process the engine's close of the
    // consultation leg: the close rides the event channel, and queued
    // commands are served before the poll, so a blind transfer sent right
    // after the close would race the machine's consultation cleanup.
    std::thread::sleep(POLL_SLEEP + Duration::from_millis(100));
    // Blind last: a machine that just cancelled a consultation is plain
    // Active again (a pending transfer stage would refuse a second one —
    // which is also why this cannot run before the attended half).
    let (rep_tx, rep_rx) = channel();
    tx.send(Cmd::Transfer {
        call: 3,
        dest: "sip:dave@example.com".into(),
        reply: rep_tx,
    })
    .unwrap();
    rep_rx.recv().unwrap().unwrap();
    let t = transfer_cmds(&engine);
    eprintln!("T: {t:?}");
    assert_eq!(
        t.last(),
        Some(&FakeCommand::Transfer(3, "sip:dave@example.com".into()))
    );

    tx.send(Cmd::Shutdown).unwrap();
    handle.join().expect("owner loop must exit after Shutdown");
}

#[test]
fn commands_roundtrip_and_events_flow() {
    let engine = FakeEngine::default();
    let phone = Phone::new(Box::new(engine.clone()));
    let dir = temp_dir("roundtrip");
    let (tx, ui_rx, handle) = spawn_loop(phone, dir, Box::new(MemStore::default()));

    // Initial snapshot: nothing configured (fresh temp dir).
    let (rep_tx, rep_rx) = channel();
    tx.send(Cmd::GetSnapshot { reply: rep_tx }).unwrap();
    let snap = rep_rx.recv().unwrap().unwrap();
    assert!(snap.accounts.is_empty() && snap.calls.is_empty());

    // Save: the stub echoes Registering, poll turns it into a
    // snapshot the UI must receive.
    let (rep_tx, rep_rx) = channel();
    tx.send(Cmd::SaveAccount {
        id: None,
        form: test_form(),
        reply: rep_tx,
    })
    .unwrap();
    rep_rx.recv().unwrap().unwrap();
    wait_for_registering(&ui_rx);

    // Shutdown: owner loop must exit on its own.
    tx.send(Cmd::Shutdown).unwrap();
    handle.join().expect("owner loop must exit after Shutdown");
}

/// Deleting one stored line must tear down only that line's registration,
/// never a neighbour the owner holds alongside it. (Ported from the legacy
/// delete-command test; this branch's delete is UUID-addressed.)
#[test]
fn deleting_one_account_leaves_other_lines_registered() {
    let dir = temp_dir("delete-keeps-other-lines");
    let _ = std::fs::remove_dir_all(&dir);
    let store = MemStore::default();
    let mut phone = Phone::new(Box::new(FakeEngine::default()));
    let id = save_account_on_owner(&mut phone, &dir, &store, None, test_form())
        .expect("save first account");

    let mut other = test_account();
    other.username = "bob".into();
    other.server = "sip.other.example".into();
    phone
        .register_account(other.clone())
        .expect("register other line");
    let other_ua = phone
        .find_ua(&other.username, &other.server)
        .expect("other line has a handle");

    delete_account_on_owner(&mut phone, &dir, &store, &id).expect("delete first account");

    assert_eq!(phone.find_ua("alice", "sip.example.com"), None);
    assert_eq!(
        phone.find_ua(&other.username, &other.server),
        Some(other_ua),
        "deleting one AOR must not unregister its neighbour"
    );
    let _ = std::fs::remove_dir_all(&dir);
}

/// The same skip-unregister class as the FFI legacy delete, one step
/// narrower (prior review finding): a delete must not read the AOR through
/// the credential store, so a credential-STORE error skips nothing. This
/// branch's delete already names the AOR from the account file; the test
/// pins that property. The neighbouring line stays up.
#[test]
fn deleting_one_account_unregisters_even_when_the_credential_read_fails() {
    let dir = temp_dir("delete-broken-store");
    let _ = std::fs::remove_dir_all(&dir);
    let store = MemStore::default();
    let mut phone = Phone::new(Box::new(FakeEngine::default()));
    let id = save_account_on_owner(&mut phone, &dir, &store, None, test_form())
        .expect("save first account");

    let mut other = test_account();
    other.username = "bob".into();
    other.server = "sip.other.example".into();
    phone
        .register_account(other.clone())
        .expect("register other line");
    let other_ua = phone
        .find_ua(&other.username, &other.server)
        .expect("other line has a handle");

    // Every credential read now fails; the account file still names the AOR.
    let broken = BrokenReadStore(store.clone());
    delete_account_on_owner(&mut phone, &dir, &broken, &id).expect("delete still succeeds");

    assert_eq!(
        phone.find_ua("alice", "sip.example.com"),
        None,
        "a delete that leaves the line registered is the bug"
    );
    assert_eq!(
        phone.find_ua(&other.username, &other.server),
        Some(other_ua),
        "deleting one AOR must not unregister its neighbour"
    );
    let _ = std::fs::remove_dir_all(&dir);
}

/// A form that carries no codec list must leave the stored order alone:
/// the codec card is newer than the form, and a save coming from anywhere
/// that does not know about codecs must not silently reset them.
#[test]
fn a_form_without_codecs_keeps_the_stored_order() {
    let dir = temp_dir("codecs-kept");
    let store = MemStore::default();
    let mut phone = Phone::new(Box::new(FakeEngine::default()));

    let mut form = test_form();
    form.codecs = Some(vec!["PCMA/8000/1".into(), "PCMU/8000/1".into()]);
    let id = save_account_on_owner(&mut phone, &dir, &store, None, form).expect("first save");

    let mut form = test_form();
    form.codecs = None;
    save_account_on_owner(&mut phone, &dir, &store, Some(&id), form).expect("second save");

    let accounts = persistence::list_accounts(&dir).expect("accounts are stored");
    assert_eq!(accounts.len(), 1);
    assert_eq!(
        accounts[0].1.codecs,
        vec!["PCMA/8000/1", "PCMU/8000/1"],
        "an absent list means no opinion, not an empty preference"
    );
}

/// An explicitly empty list is *not* the same as no opinion: it clears the
/// preference so the engine's own order applies again.
#[test]
fn an_empty_codec_list_clears_the_order() {
    let dir = temp_dir("codecs-cleared");
    let store = MemStore::default();
    let mut phone = Phone::new(Box::new(FakeEngine::default()));

    let mut form = test_form();
    form.codecs = Some(vec!["PCMA/8000/1".into()]);
    let id = save_account_on_owner(&mut phone, &dir, &store, None, form).expect("first save");

    let mut form = test_form();
    form.codecs = Some(Vec::new());
    save_account_on_owner(&mut phone, &dir, &store, Some(&id), form).expect("second save");

    let accounts = persistence::list_accounts(&dir).expect("accounts are stored");
    assert_eq!(accounts.len(), 1);
    assert!(
        accounts[0].1.codecs.is_empty(),
        "an empty list clears the preference"
    );
}

/// A malformed codec must be refused at the door, not written and
/// smuggled into the account line later.
#[test]
fn a_malformed_codec_is_refused_on_save() {
    let dir = temp_dir("codecs-bad");
    let store = MemStore::default();
    let mut phone = Phone::new(Box::new(FakeEngine::default()));

    let mut form = test_form();
    form.codecs = Some(vec!["PCMU,PCMA".into()]);
    assert!(
        save_account_on_owner(&mut phone, &dir, &store, None, form).is_err(),
        "a codec carrying the list separator must not be saved"
    );
}

/// The codec list crosses the IPC boundary as the DTO, not as the core
/// type, and the webview reads camelCase keys off it. This is the only
/// place that check can live: the engine has the codecs, the card has the
/// JSON, and the mapping between them is here.
#[test]
fn codecs_reach_the_ui_as_the_engine_reports_them() {
    let engine = FakeEngine::default();
    engine.set_codecs(vec![
        AudioCodec {
            name: "opus".into(),
            srate: 48000,
            ch: 2,
        },
        AudioCodec {
            name: "G722".into(),
            srate: 16000,
            ch: 1,
        },
    ]);
    let phone = Phone::new(Box::new(engine.clone()));
    let dir = temp_dir("codecs-dto");
    let (tx, _ui_rx, handle) = spawn_loop(phone, dir, Box::new(MemStore::default()));
    let host = PhoneHost {
        tx,
        join: Mutex::new(Some(handle)),
        journal: Arc::new(Journal::open(&temp_dir("journal-dto"))),
    };

    let codecs = host.audio_codecs();
    assert_eq!(codecs.len(), 2, "the engine's list must arrive whole");
    assert_eq!(codecs[0].id, "opus/48000/2");
    assert_eq!(codecs[0].name, "opus");
    assert_eq!(codecs[0].srate, 48000);
    assert_eq!(codecs[0].ch, 2);
    assert_eq!(codecs[1].id, "G722/16000/1");
    assert_eq!(codecs[1].ch, 1);
}

/// A dead owner thread must report a failure, not an empty list —
/// otherwise the UI renders "No calls yet" for a broken connection.
#[test]
fn a_failed_read_is_not_an_empty_list() {
    let engine = FakeEngine::default();
    let phone = Phone::new(Box::new(engine.clone()));
    let dir = temp_dir("failed-read");
    let (tx, _ui_rx, handle) = spawn_loop(phone, dir, Box::new(MemStore::default()));

    tx.send(Cmd::Shutdown).unwrap();
    handle.join().expect("owner loop must exit after Shutdown");

    assert!(
        tx.send(Cmd::GetSnapshot { reply: channel().0 }).is_err(),
        "the owner channel must be dead after shutdown"
    );
    let dead = PhoneHost {
        tx,
        join: Mutex::new(None),
        journal: Arc::new(Journal::open(&temp_dir("journal-dead"))),
    };
    assert!(
        dead.recent_calls(10).is_err(),
        "a failed read must be reported, not returned as an empty vector"
    );
    assert!(
        dead.clear_history().is_err(),
        "a clear that never reached the store must not report success"
    );
    assert!(dead.list_contacts().is_err());
}

/// Two account operations sent before the first completes must not
/// interleave their read and write: the credential read-modify-write
/// under one owner keeps every already-stored username.
#[test]
fn overlapping_account_operations_both_survive() {
    let engine = FakeEngine::default();
    let phone = Phone::new(Box::new(engine.clone()));
    let dir = temp_dir("overlap");
    let store = MemStore::default();
    // An unrelated account already in the store: a lost read-modify-write
    // drops it, because `FilePasswordStore::save` rewrites the whole map.
    store.save("carol", "carol-secret").unwrap();
    let kept = store.clone();
    let (tx, _ui_rx, handle) = spawn_loop(phone, dir, Box::new(store));

    let (rep_tx, rep_rx) = channel();
    tx.send(Cmd::SaveAccount {
        id: None,
        form: test_form(),
        reply: rep_tx,
    })
    .unwrap();
    let (rep_tx2, rep_rx2) = channel();
    tx.send(Cmd::SaveAccount {
        id: None,
        form: AccountForm {
            username: "bob".into(),
            password: Some("other".into()),
            ..test_form()
        },
        reply: rep_tx2,
    })
    .unwrap();

    rep_rx.recv().unwrap().unwrap();
    rep_rx2.recv().unwrap().unwrap();

    assert_eq!(
        kept.load("carol").unwrap().as_deref(),
        Some("carol-secret"),
        "the pre-stored username must survive the overlapping saves"
    );
    assert_eq!(kept.load("alice").unwrap().as_deref(), Some("secret"));
    assert_eq!(kept.load("bob").unwrap().as_deref(), Some("other"));

    tx.send(Cmd::Shutdown).unwrap();
    handle.join().expect("owner loop must exit after Shutdown");
}

#[test]
fn commands_are_served_without_waiting_for_the_poll_tick() {
    let engine = FakeEngine::default();
    let phone = Phone::new(Box::new(engine.clone()));
    let dir = temp_dir("no-poll-wait");
    let (tx, _ui_rx, handle) = spawn_loop(phone, dir, Box::new(MemStore::default()));

    let (rep_tx, rep_rx) = channel();
    tx.send(Cmd::GetSnapshot { reply: rep_tx }).unwrap();
    let _ = rep_rx.recv().expect("warm-up snapshot");

    let start = std::time::Instant::now();
    for _ in 0..20 {
        let (rep_tx, rep_rx) = channel();
        tx.send(Cmd::GetSnapshot { reply: rep_tx }).unwrap();
        let _ = rep_rx.recv().expect("snapshot");
    }
    let elapsed = start.elapsed();

    tx.send(Cmd::Shutdown).unwrap();
    handle.join().expect("owner loop must exit after Shutdown");
    assert!(
        elapsed < POLL_SLEEP,
        "20 round-trips took {elapsed:?}: the owner answers only on its \
         {POLL_SLEEP:?} poll tick"
    );
}

fn incoming(peer: &str, caller: &str) -> UiEvent {
    UiEvent::IncomingCall {
        call: "1".into(),
        peer: peer.into(),
        caller: caller.into(),
    }
}

fn snapshot(call: CallStateDto, peer: Option<&str>) -> UiEvent {
    // Plural shape: one registered account, one call row in the given state.
    UiEvent::Snapshot {
        state: UiSnapshot {
            accounts: vec![AccountStatusDto {
                id: "1".into(),
                address: "sip:alice@example.com".into(),
                state: crate::model::AccountDto::Registered,
            }],
            calls: vec![crate::model::CallDto {
                id: "1".into(),
                account_id: "1".into(),
                account_address: "sip:alice@example.com".into(),
                peer: peer.unwrap_or_default().to_string(),
                state: call,
                muted: false,
                held: false,
                consultation: None,
            }],
            voicemail_unheard: 0,
        },
    }
}

/// One ended call as the core now reports it (ticket #41): the facts ride
/// the event, so a test needs no snapshot history behind the event.
fn call_ended(
    call: &str,
    peer: &str,
    caller: &str,
    end: EndDto,
    direction: &str,
    connected: bool,
    duration_secs: Option<i64>,
) -> UiEvent {
    UiEvent::CallEnded {
        ua: "1".into(),
        call: call.into(),
        peer: peer.into(),
        caller: caller.into(),
        end,
        direction: direction.into(),
        connected,
        started_at: "2026-12-19T01:00:00Z".into(),
        duration_secs,
    }
}

/// One live metrics reading for one call.
fn reading_event(call: &str, codec: &str, secure: bool) -> UiEvent {
    UiEvent::CallMetrics {
        call: call.into(),
        metrics: CallMetricsDto::from(&softphone_core::CallMetrics {
            tx_codec: Some(codec.into()),
            secure,
            ..Default::default()
        }),
    }
}

/// The journal's call entries, oldest first as recorded.
fn journal_call_entries(journal: &Journal) -> Vec<journal::Entry> {
    journal
        .entries()
        .into_iter()
        .rev()
        .filter(|e| matches!(e, journal::Entry::Call { .. }))
        .collect()
}

/// The words the window hands over on startup and on every language
/// change. The shell keeps no table of its own — these are the only words
/// it has.
fn fr_strings() -> ShellStrings {
    ShellStrings {
        tray_registered: "enregistré".into(),
        tray_ringing: "appel entrant".into(),
        tray_unregistered: "non enregistré".into(),
        menu_show: "Afficher".into(),
        menu_quit: "Quitter".into(),
        alert_incoming: "Appel entrant".into(),
        alert_missed: "Appel manqué".into(),
        alert_unknown: "Inconnu".into(),
    }
}

/// The same handover, in the other language.
fn en_strings() -> ShellStrings {
    ShellStrings {
        alert_incoming: "Incoming call".into(),
        alert_missed: "Missed call".into(),
        alert_unknown: "Unknown".into(),
        ..fr_strings()
    }
}

/// desktop-integration: a notification shows the caller name/number. The
/// peer the core carries between calls is neither — it is a SIP URI, and
/// it used to be posted to the desktop verbatim.
#[test]
fn a_notification_names_the_caller_not_the_uri() {
    assert_eq!(caller_label("sip:1001@voip.example.com:5060"), "1001");
    assert_eq!(caller_label("sip:600@pbx.example.com"), "600");
    assert_eq!(caller_label("sips:600@pbx.example.com"), "600");
    assert_eq!(caller_label("600@pbx.example.com"), "600");
    assert_eq!(caller_label("sip:bob@example.com"), "bob");
    // Already a name or a number: handed back, never emptied.
    assert_eq!(caller_label("600"), "600");
    assert_eq!(caller_label("Unknown"), "Unknown");
    // A peer with nothing readable in it must still produce something: an
    // alert with an empty body is worse than one that admits it cannot
    // read the caller.
    assert_eq!(
        alert_body("", Some("sip:@pbx.example.com"), "Inconnu"),
        "Inconnu"
    );
    assert_eq!(alert_body("", None, "Inconnu"), "Inconnu");
    assert_eq!(
        alert_body("René", Some("sip:600@pbx.example.com"), "Inconnu"),
        "René"
    );
}

/// desktop-integration: the alert shows the contact name when the local
/// book has one, and the number when it does not. Resolved on the owner
/// thread, which is the only thread that can read the book without waiting
/// on itself.
#[test]
fn the_caller_is_the_contact_name_when_the_book_has_one() {
    let db = softphone_core::db::Db::memory();
    {
        let conn = db.lock().unwrap();
        softphone_core::contacts::create_table(&conn).unwrap();
    }
    let mut phone = Phone::new(Box::new(FakeEngine::default())).with_db(std::sync::Arc::new(db));
    phone.add_contact("René", "600", false).unwrap();

    assert_eq!(caller_display(&phone, "sip:600@pbx.example.com"), "René");
    assert_eq!(
        caller_display(&phone, "sip:601@pbx.example.com"),
        "601",
        "no entry: the number, never the URI"
    );

    let ui = with_caller(
        &phone,
        to_ui_event(softphone_core::PhoneEvent::IncomingCall {
            ua: 1,
            call: 1,
            peer: "sip:600@pbx.example.com".into(),
        })
        .unwrap(),
    );
    assert!(
        matches!(ui, UiEvent::IncomingCall { ref caller, .. } if caller == "René"),
        "the caller must ride the event out of the owner thread"
    );

    // The ended event carries the same caller, so the missed-call alert
    // names the contact even though the call itself is gone.
    let ended = with_caller(
        &phone,
        to_ui_event(softphone_core::PhoneEvent::CallEnded {
            ua: 1,
            call: 1,
            peer: "sip:600@pbx.example.com".into(),
            end: softphone_core::call::CallEnd::Missed,
            direction: softphone_core::call::CallDirection::Incoming,
            connected: false,
            started_at: "2026-12-19T01:00:00Z".into(),
            duration_secs: Some(0),
        })
        .unwrap(),
    );
    assert!(
        matches!(ended, UiEvent::CallEnded { ref caller, .. } if caller == "René"),
        "the missed call's caller must ride its ended event, got {ended:?}"
    );
}

/// An incoming call raises the window *and* alerts — both, not either. The
/// raise is so the call is answerable; the alert is for the user who is
/// looking somewhere else entirely.
#[test]
fn an_incoming_call_alerts_and_raises_the_window() {
    let ev = incoming("sip:600@pbx.example.com", "600");
    assert!(raises_window(&ev), "a ringing call has to be answerable");
    assert_eq!(
        Notifier::default().alerts(&ev, false, &fr_strings()),
        vec![Alert {
            title: "Appel entrant".into(),
            body: "600".into()
        }]
    );
    assert_eq!(
        Notifier::default().alerts(&ev, true, &fr_strings()),
        Vec::new(),
        "a window the user is already looking at is not interrupted"
    );
    // And in the other language, without the shell knowing anything about
    // languages: it says what the window gave it.
    assert_eq!(
        Notifier::default().alerts(&ev, false, &en_strings()),
        vec![Alert {
            title: "Incoming call".into(),
            body: "600".into()
        }]
    );
}

/// Until the window has handed the shell its words, the shell says nothing
/// rather than something in the wrong language. The gap is the time it
/// takes a webview to load, and a call cannot arrive before the window is
/// up — the window is raised for it.
#[test]
fn a_shell_with_no_words_says_nothing() {
    let ev = incoming("sip:600@pbx.example.com", "600");
    assert_eq!(
        Notifier::default().alerts(&ev, false, &ShellStrings::default()),
        Vec::new(),
        "an alert in the wrong language is worse than a moment of none"
    );
    assert_eq!(
        Notifier::default()
            .alerts(
                &call_ended(
                    "1",
                    "sip:600@pbx.example.com",
                    "600",
                    EndDto::Missed,
                    "incoming",
                    false,
                    Some(0)
                ),
                false,
                &ShellStrings::default()
            )
            .len(),
        0
    );
}

/// The order is the fix. The alert is decided on the focus the user had
/// *before* the window was raised: asked afterwards, the answer is always
/// "focused" and an incoming call notifies never.
#[test]
fn the_focus_is_read_before_the_window_is_raised() {
    let order = std::cell::RefCell::new(Vec::new());
    let mut notifier = Notifier::default();
    shell_event(
        &incoming("sip:600@pbx.example.com", "600"),
        &mut notifier,
        &fr_strings(),
        || {
            order.borrow_mut().push("focus");
            false
        },
        |_| order.borrow_mut().push("alert"),
        || order.borrow_mut().push("raise"),
    );
    assert_eq!(*order.borrow(), ["focus", "alert", "raise"]);
}

/// A missed call alerts from its ended event, naming the caller the event
/// carries. The core emits that event once per call, so the shell keeps
/// no already-alerted set of its own (ticket #41).
#[test]
fn a_missed_call_alerts_from_its_ended_event_and_names_the_caller() {
    let mut notifier = Notifier::default();
    // The call rang first, which is still its own incoming alert.
    assert_eq!(
        notifier
            .alerts(
                &incoming("sip:600@pbx.example.com", "René"),
                false,
                &fr_strings()
            )
            .len(),
        1
    );

    let missed = call_ended(
        "1",
        "sip:600@pbx.example.com",
        "René",
        EndDto::Missed,
        "incoming",
        false,
        Some(0),
    );
    assert_eq!(
        notifier.alerts(&missed, false, &fr_strings()),
        vec![Alert {
            title: "Appel manqué".into(),
            body: "René".into()
        }]
    );

    // A call that ended any other way is not a missed call.
    assert_eq!(
        notifier.alerts(
            &call_ended(
                "1",
                "sip:600@pbx.example.com",
                "René",
                EndDto::Local,
                "incoming",
                true,
                Some(4)
            ),
            false,
            &fr_strings()
        ),
        Vec::new()
    );
    // And a snapshot is nobody's alarm.
    assert_eq!(
        notifier.alerts(&snapshot(CallStateDto::Idle, None), false, &fr_strings()),
        Vec::new()
    );
}

/// The shell's own failures cross to the window with a code, so the window
/// can say them in the user's language. Everything the layers below said
/// crosses without one, as it arrived.
#[test]
fn the_shells_own_failures_carry_a_code() {
    let err = transport_from("sctp").unwrap_err();
    assert_eq!(err.code.as_deref(), Some("error.unknownTransport"));
    assert!(err.detail.as_deref().unwrap().contains("sctp"));

    // A blank password with nothing stored: the failure the setup form
    // produces, and the one that used to reach a French window as the
    // core's English sentence.
    let dir = temp_dir("password-code");
    let store = MemStore::default();
    let mut phone = Phone::new(Box::new(FakeEngine::default()));
    let mut form = test_form();
    form.password = None;
    let err = save_account_on_owner(&mut phone, &dir, &store, None, form).unwrap_err();
    assert_eq!(err.code.as_deref(), Some("error.password"));

    // A dead owner thread is ours too, and has nothing below to quote.
    let (tx, rx) = channel();
    drop(rx);
    let dead = PhoneHost {
        tx,
        join: Mutex::new(None),
        journal: Arc::new(Journal::open(&temp_dir("journal-dead"))),
    };
    let err = dead.get_snapshot().unwrap_err();
    assert_eq!(err.code.as_deref(), Some("error.coreUnreachable"));
    assert_eq!(err.detail, None);

    // And the conversion `?` uses never invents a code for someone else's
    // words.
    let theirs = UiError::from("cannot read credentials: permission denied".to_string());
    assert_eq!(theirs.code, None);
    assert!(theirs.detail.unwrap().contains("permission denied"));
}

/// error-log spec + ticket #41: a refusal is recorded from its failure
/// event, once. The failed state repeats on every snapshot that follows;
/// none of those repetitions records again.
#[test]
fn a_refusal_is_recorded_once_from_its_event_not_per_snapshot() {
    let journal = Journal::open(&temp_dir("refusal-event"));
    let mut book = EventBook::default();

    let failed = UiEvent::RegistrationFailed {
        ua: "1".into(),
        code: "authentication",
    };
    assert!(book.observe(&failed, &journal).is_empty());
    let entries = journal.entries();
    assert_eq!(
        entries.len(),
        1,
        "the event records one entry, got {entries:?}"
    );
    match &entries[0] {
        journal::Entry::Failure { code, detail, .. } => {
            assert_eq!(code.as_deref(), Some("reason.authentication"));
            assert_eq!(*detail, None);
        }
        other => panic!("expected a failure entry, got {other:?}"),
    }

    // The refused state repeating across snapshots records nothing more.
    let refused_snapshot = UiEvent::Snapshot {
        state: UiSnapshot {
            accounts: vec![AccountStatusDto {
                id: "1".into(),
                address: "sip:alice@example.com".into(),
                state: AccountDto::Failed {
                    code: "authentication",
                },
            }],
            calls: vec![],
            voicemail_unheard: 0,
        },
    };
    book.observe(&refused_snapshot, &journal);
    book.observe(&refused_snapshot, &journal);
    assert_eq!(
        journal.entries().len(),
        1,
        "a refused state across snapshots is still one entry"
    );

    // A different refusal event is news.
    book.observe(
        &UiEvent::RegistrationFailed {
            ua: "1".into(),
            code: "unreachable",
        },
        &journal,
    );
    let entries = journal.entries();
    assert_eq!(entries.len(), 2, "got {entries:?}");
    match &entries[0] {
        journal::Entry::Failure { code, .. } => {
            assert_eq!(code.as_deref(), Some("reason.unreachable"))
        }
        other => panic!("expected a failure entry, got {other:?}"),
    }
}

/// error-log spec: a command's failure is in the journal by the time the
/// window is told — recorded in one place on the way out, so a command
/// added later cannot forget to.
#[test]
fn a_failed_command_is_recorded() {
    let journal = Arc::new(Journal::open(&temp_dir("journal-command")));
    let phone = Phone::new(Box::new(FakeEngine::default()));
    let (tx, _ui_rx, handle) = spawn_loop(
        phone,
        temp_dir("journal-command-boot"),
        Box::new(MemStore::default()),
    );
    let host = PhoneHost {
        tx,
        join: Mutex::new(Some(handle)),
        journal: journal.clone(),
    };

    host.shutdown();
    let err = host.get_snapshot().unwrap_err();
    assert_eq!(err.code.as_deref(), Some("error.coreUnreachable"));

    let entries = journal.entries();
    assert_eq!(entries.len(), 1, "the failure is in the journal once");
    match &entries[0] {
        journal::Entry::Failure { code, detail, .. } => {
            assert_eq!(code.as_deref(), Some("error.coreUnreachable"));
            assert!(detail.is_none(), "nothing below it to quote");
        }
        other => panic!("expected a failure, got {other:?}"),
    }

    // And a successful command records nothing.
    let (tx2, _rx2, handle2) = spawn_loop(
        Phone::new(Box::new(FakeEngine::default())),
        temp_dir("journal-command-ok"),
        Box::new(MemStore::default()),
    );
    let ok = PhoneHost {
        tx: tx2,
        join: Mutex::new(Some(handle2)),
        journal: journal.clone(),
    };
    assert!(ok.get_snapshot().is_ok());
    ok.shutdown();
    assert_eq!(
        journal.entries().len(),
        1,
        "a command that worked is not an entry"
    );
}

/// The ring follows the call state, and only an incoming call rings. An
/// outgoing call's ringback is the ringback tone (next test), never the
/// incoming ring — the "ringback is the network's" position this change
/// supersedes.
#[test]
fn the_ring_follows_the_call_state() {
    assert!(ring_wanted(&CallStateDto::Incoming));
    assert!(
        !ring_wanted(&CallStateDto::Outgoing { ringing: false }),
        "a dialing call does not ring"
    );
    assert!(
        !ring_wanted(&CallStateDto::Outgoing { ringing: true }),
        "a ringing outgoing call's ringback is the ringback tone, not the ring"
    );
    assert!(!ring_wanted(&CallStateDto::Active));
    assert!(!ring_wanted(&CallStateDto::Held));
    assert!(!ring_wanted(&CallStateDto::Idle));
    assert!(!ring_wanted(&CallStateDto::Ended {
        end: EndDto::Missed
    }));
}

/// The ringback sounds only for an outgoing call whose far-end-ringing
/// marker is set (the server's 180 Ringing) — not for a dialing call, not
/// for incoming/active/held. And the two tones never co-occur.
#[test]
fn the_ringback_follows_the_ringing_marker() {
    assert!(ringback_wanted(&CallStateDto::Outgoing { ringing: true }));
    assert!(
        !ringback_wanted(&CallStateDto::Outgoing { ringing: false }),
        "dialing alone is not ringing: the tone starts on the 180, not the dial"
    );
    assert!(!ringback_wanted(&CallStateDto::Incoming));
    assert!(!ringback_wanted(&CallStateDto::Active));
    assert!(!ringback_wanted(&CallStateDto::Held));
    assert!(!ringback_wanted(&CallStateDto::Idle));
    assert!(!ringback_wanted(&CallStateDto::Ended {
        end: EndDto::Local
    }));
    for call in [
        CallStateDto::Idle,
        CallStateDto::Outgoing { ringing: false },
        CallStateDto::Outgoing { ringing: true },
        CallStateDto::Incoming,
        CallStateDto::Active,
        CallStateDto::Held,
        CallStateDto::Ended {
            end: EndDto::Missed,
        },
    ] {
        assert!(
            !(ring_wanted(&call) && ringback_wanted(&call)),
            "the ring and the ringback must never sound at once: {call:?}"
        );
    }
}

#[test]
fn persisted_account_registers_on_start() {
    let engine = FakeEngine::default();
    let phone = Phone::new(Box::new(engine.clone()));
    let dir = temp_dir("autostart");
    let store = MemStore::default();
    // Seed the config dir + credential store exactly like a saved and
    // enabled multi-account entry (accounts/<id>.json + the enabled set).
    let cfg = test_account();
    let stored = persistence::StoredAccount {
        server: cfg.server.clone(),
        username: cfg.username.clone(),
        display_name: None,
        transport: Transport::Udp,
        stun_server: None,
        codecs: cfg.codecs.clone(),
        forwarding: Default::default(),
        position: None,
    };
    let id = softphone_core::AccountId::new_v4();
    persistence::save_account_at(&dir, &id, &stored, &cfg.password, &store).expect("seed account");
    persistence::set_enabled(&dir, &id, true).expect("seed enable");

    let (tx, ui_rx, handle) = spawn_loop(phone, dir, Box::new(store));
    wait_for_registering(&ui_rx);

    let (rep_tx, rep_rx) = channel();
    tx.send(Cmd::GetSnapshot { reply: rep_tx }).unwrap();
    let snap = rep_rx.recv().unwrap().unwrap();
    // The plural shape: every enabled account in the snapshot, none of the
    // legacy singular fields.
    assert!(
        !snap.accounts.is_empty(),
        "an enabled account must register on start"
    );
    tx.send(Cmd::Shutdown).unwrap();
    handle.join().expect("owner loop must exit after Shutdown");
}

#[test]
fn startup_keeps_the_first_enabled_aor_and_marks_later_duplicates() {
    let engine = FakeEngine::default();
    let phone = Phone::new(Box::new(engine.clone()));
    let dir = temp_dir("autostart-duplicate");
    let _ = std::fs::remove_dir_all(&dir);
    let store = MemStore::default();
    let first = seed_account(&dir, &store, &test_account(), true);
    let mut second_config = test_account();
    second_config.display_name = Some("Conflicting second config".into());
    let second = seed_account(&dir, &store, &second_config, true);

    let (tx, ui_rx, handle) = spawn_loop(phone, dir.clone(), Box::new(store));
    let adds = engine
        .commands()
        .iter()
        .filter(|command| matches!(command, softphone_core::testing::FakeCommand::AddAccount))
        .count();
    let mut duplicate_notice = false;
    while let Ok(event) = ui_rx.try_recv() {
        if let UiEvent::Notice {
            code: Some(code), ..
        } = event
        {
            duplicate_notice |= code == "error.accountDuplicate";
        }
    }
    let (rep_tx, rep_rx) = channel();
    tx.send(Cmd::ListAccounts { reply: rep_tx }).unwrap();
    let rows = rep_rx.recv().unwrap().expect("account rows");
    tx.send(Cmd::Shutdown).unwrap();
    handle.join().expect("owner loop exits");

    assert_eq!(adds, 1, "the later duplicate never reaches the engine");
    assert!(duplicate_notice, "the conflict is visible at startup");
    let first_row = rows.iter().find(|row| row.id == first).expect("first row");
    let second_row = rows
        .iter()
        .find(|row| row.id == second)
        .expect("second row");
    assert!(first_row.ua.is_some(), "the first enabled row owns the UA");
    assert_eq!(second_row.ua, None);
    assert!(matches!(
        second_row.state,
        AccountDto::Failed { code: "duplicate" }
    ));
    let _ = std::fs::remove_dir_all(&dir);
}

/// The shell's missed-call alert reads an `ended` call from the snapshot.
/// The core must hand it exactly one snapshot with that row after a close —
/// and the following tick must remove it, so a concurrent live call keeps the
/// call screen. This is the owner-loop end of that contract (the Notifier
/// itself is unit-tested separately).
#[test]
fn a_missed_call_reaches_the_snapshot_for_one_tick() {
    use softphone_core::engine::EngineEvent;

    let engine = FakeEngine::default();
    let phone = Phone::new(Box::new(engine.clone()));
    let dir = temp_dir("missed-snapshot");
    let (tx, ui_rx, handle) = spawn_loop(phone, dir, Box::new(MemStore::default()));

    let (rep_tx, rep_rx) = channel();
    tx.send(Cmd::SaveAccount {
        id: None,
        form: test_form(),
        reply: rep_tx,
    })
    .unwrap();
    rep_rx.recv().unwrap().unwrap();

    let ua = wait_for_snapshot(&ui_rx, |s| !s.accounts.is_empty())
        .accounts
        .first()
        .expect("account in snapshot")
        .id
        .parse::<u64>()
        .expect("decimal handle");

    engine.emit(EngineEvent::IncomingCall {
        ua,
        id: 7,
        peer: "sip:600@pbx.example.com".into(),
    });
    wait_for_snapshot(&ui_rx, |s| {
        s.calls
            .iter()
            .any(|c| c.id == "7" && matches!(c.state, CallStateDto::Incoming))
    });

    engine.emit(EngineEvent::CallClosed {
        id: 7,
        reason: "Call terminated".into(),
    });
    wait_for_snapshot(&ui_rx, |s| {
        s.calls.iter().any(|c| {
            c.id == "7"
                && matches!(
                    c.state,
                    CallStateDto::Ended {
                        end: EndDto::Missed
                    }
                )
        })
    });
    wait_for_snapshot(&ui_rx, |s| !s.calls.iter().any(|c| c.id == "7"));

    tx.send(Cmd::Shutdown).unwrap();
    handle.join().expect("owner loop exits");
}

/// Two INVITEs on different accounts can ring in the same owner-loop tick.
/// The Tauri command boundary must answer each call by its own id, without
/// collapsing them into whichever caller arrived last.
#[test]
fn simultaneous_incoming_calls_keep_independent_tauri_controls() {
    use softphone_core::engine::EngineEvent;

    let engine = FakeEngine::default();
    let phone = Phone::new(Box::new(engine.clone()));
    let dir = temp_dir("simultaneous-incoming");
    let _ = std::fs::remove_dir_all(&dir);
    let (tx, ui_rx, handle) = spawn_loop(phone, dir.clone(), Box::new(MemStore::default()));
    let read_snapshot = || {
        let (rep_tx, rep_rx) = channel();
        tx.send(Cmd::GetSnapshot { reply: rep_tx }).unwrap();
        rep_rx.recv().unwrap().expect("snapshot")
    };

    let (rep_tx, rep_rx) = channel();
    tx.send(Cmd::SaveAccount {
        id: None,
        form: test_form(),
        reply: rep_tx,
    })
    .unwrap();
    rep_rx.recv().unwrap().expect("first account saves");
    let mut second_form = test_form();
    second_form.username = "bob".into();
    second_form.server = "sip2.example.com".into();
    let (rep_tx, rep_rx) = channel();
    tx.send(Cmd::SaveAccount {
        id: None,
        form: second_form,
        reply: rep_tx,
    })
    .unwrap();
    rep_rx.recv().unwrap().expect("second account saves");

    let accounts = read_snapshot().accounts;
    let ua_a = accounts
        .iter()
        .find(|a| a.address == "sip:alice@sip.example.com")
        .expect("Alice is tracked")
        .id
        .parse::<u64>()
        .unwrap();
    let ua_b = accounts
        .iter()
        .find(|a| a.address == "sip:bob@sip2.example.com")
        .expect("Bob is tracked")
        .id
        .parse::<u64>()
        .unwrap();
    engine.emit(EngineEvent::IncomingCall {
        ua: ua_a,
        id: 31,
        peer: "sip:carol@example.com".into(),
    });
    engine.emit(EngineEvent::IncomingCall {
        ua: ua_b,
        id: 32,
        peer: "sip:dave@example.com".into(),
    });

    let state = wait_for_snapshot(&ui_rx, |s| s.calls.len() == 2);
    let first = state.calls.iter().find(|c| c.id == "31").expect("call 31");
    let second = state.calls.iter().find(|c| c.id == "32").expect("call 32");
    assert_eq!(first.account_id, ua_a.to_string());
    assert_eq!(second.account_id, ua_b.to_string());
    assert_eq!(first.state, CallStateDto::Incoming);
    assert_eq!(second.state, CallStateDto::Incoming);

    let (rep_tx, rep_rx) = channel();
    tx.send(Cmd::Answer {
        call: 32,
        reply: rep_tx,
    })
    .unwrap();
    rep_rx.recv().unwrap().expect("answer B");
    let state = read_snapshot();
    assert_eq!(
        state.calls.iter().find(|c| c.id == "31").unwrap().state,
        CallStateDto::Incoming,
        "answering B leaves A ringing"
    );
    assert_eq!(
        state.calls.iter().find(|c| c.id == "32").unwrap().state,
        CallStateDto::Active
    );

    let (rep_tx, rep_rx) = channel();
    tx.send(Cmd::Answer {
        call: 31,
        reply: rep_tx,
    })
    .unwrap();
    rep_rx.recv().unwrap().expect("answer A");
    let state = read_snapshot();
    assert!(state.calls.iter().all(|c| c.state == CallStateDto::Active));

    tx.send(Cmd::Shutdown).unwrap();
    handle.join().expect("owner loop exits");
    let _ = std::fs::remove_dir_all(&dir);
}

/// Two lines missed together each alert from their own ended event, named
/// by their own caller — there is no stored caller to mix them up.
#[test]
fn two_missed_calls_alert_with_their_own_callers() {
    let strings = en_strings();
    let mut notifier = Notifier::default();
    let first = call_ended(
        "1",
        "sip:600@pbx.example.com",
        "René",
        EndDto::Missed,
        "incoming",
        false,
        Some(0),
    );
    let second = call_ended(
        "2",
        "sip:601@pbx.example.com",
        "Alice",
        EndDto::Missed,
        "incoming",
        false,
        Some(0),
    );
    assert_eq!(
        notifier.alerts(&first, false, &strings),
        vec![Alert {
            title: "Missed call".into(),
            body: "René".into()
        }]
    );
    assert_eq!(
        notifier.alerts(&second, false, &strings),
        vec![Alert {
            title: "Missed call".into(),
            body: "Alice".into()
        }]
    );
}

#[test]
fn account_commands_use_stable_ids_and_multi_account_storage() {
    let engine = FakeEngine::default();
    let phone = Phone::new(Box::new(engine));
    let dir = temp_dir("account-crud");
    let _ = std::fs::remove_dir_all(&dir);
    let (tx, _ui_rx, handle) = spawn_loop(phone, dir.clone(), Box::new(MemStore::default()));

    let (rep_tx, rep_rx) = channel();
    tx.send(Cmd::SaveAccount {
        id: None,
        form: test_form(),
        reply: rep_tx,
    })
    .unwrap();
    let first = rep_rx.recv().unwrap().expect("first account saves");

    let mut second_form = test_form();
    second_form.username = "bob".into();
    second_form.server = "sip2.example.com".into();
    let (rep_tx, rep_rx) = channel();
    tx.send(Cmd::SaveAccount {
        id: None,
        form: second_form,
        reply: rep_tx,
    })
    .unwrap();
    let second = rep_rx.recv().unwrap().expect("second account saves");
    assert_ne!(first, second);
    assert!(!dir.join("account.json").exists(), "no legacy write");

    let (rep_tx, rep_rx) = channel();
    tx.send(Cmd::ListAccounts { reply: rep_tx }).unwrap();
    let accounts = rep_rx.recv().unwrap().expect("accounts list");
    assert_eq!(accounts.len(), 2);
    assert!(accounts.iter().all(|a| a.enabled));
    assert!(accounts.iter().all(|a| a.ua.is_some()));

    let (rep_tx, rep_rx) = channel();
    tx.send(Cmd::SetAccountEnabled {
        id: first.clone(),
        enabled: false,
        reply: rep_tx,
    })
    .unwrap();
    rep_rx.recv().unwrap().expect("first account disables");

    let (rep_tx, rep_rx) = channel();
    tx.send(Cmd::ListAccounts { reply: rep_tx }).unwrap();
    let accounts = rep_rx.recv().unwrap().expect("accounts after disable");
    let first_row = accounts.iter().find(|a| a.id == first).expect("first row");
    let second_row = accounts
        .iter()
        .find(|a| a.id == second)
        .expect("second row");
    assert!(!first_row.enabled);
    assert_eq!(first_row.state, AccountDto::Unregistered);
    assert_eq!(first_row.ua, None);
    assert!(second_row.enabled);
    assert!(second_row.ua.is_some(), "the other line stays registered");

    let (rep_tx, rep_rx) = channel();
    tx.send(Cmd::DeleteAccount {
        id: first,
        reply: rep_tx,
    })
    .unwrap();
    rep_rx.recv().unwrap().expect("first account deletes");

    let (rep_tx, rep_rx) = channel();
    tx.send(Cmd::ListAccounts { reply: rep_tx }).unwrap();
    let accounts = rep_rx.recv().unwrap().expect("accounts after delete");
    assert_eq!(accounts.len(), 1);
    assert_eq!(accounts[0].id, second);

    tx.send(Cmd::Shutdown).unwrap();
    handle.join().expect("owner loop exits");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn save_refuses_a_duplicate_aor_without_touching_the_live_account() {
    let engine = FakeEngine::default();
    let mut phone = Phone::new(Box::new(engine.clone()));
    let dir = temp_dir("save-duplicate-aor");
    let _ = std::fs::remove_dir_all(&dir);
    let store = MemStore::default();
    save_account_on_owner(&mut phone, &dir, &store, None, test_form())
        .expect("first account saves");
    engine.fail_next_add();
    let mut duplicate = test_form();
    duplicate.display_name = Some("Conflicting duplicate".into());
    duplicate.password = Some("new-secret".into());

    let err = save_account_on_owner(&mut phone, &dir, &store, None, duplicate)
        .expect_err("duplicate AOR is refused before registration");

    assert_eq!(err.code.as_deref(), Some("error.accountDuplicate"));
    assert_eq!(phone.account_ids().len(), 1, "the first UA stays live");
    assert_eq!(
        store.load("alice").expect("first password"),
        Some("secret".into())
    );
    assert_eq!(
        persistence::list_accounts(&dir)
            .expect("account list")
            .len(),
        1
    );
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn enabling_a_duplicate_aor_is_refused() {
    let mut phone = Phone::new(Box::new(FakeEngine::default()));
    let dir = temp_dir("enable-duplicate-aor");
    let _ = std::fs::remove_dir_all(&dir);
    let store = MemStore::default();
    let first = save_account_on_owner(&mut phone, &dir, &store, None, test_form())
        .expect("first account saves");
    let second = seed_account(&dir, &store, &test_account(), false);

    let err = set_account_enabled_on_owner(&mut phone, &dir, &store, &second, true)
        .expect_err("second owner of one AOR is refused");

    assert_eq!(err.code.as_deref(), Some("error.accountDuplicate"));
    let second_id = second.parse().expect("second stable id");
    let first_id = first.parse().expect("first stable id");
    let enabled = persistence::load_settings(&dir).enabled_accounts;
    assert!(enabled.contains(&first_id));
    assert!(!enabled.contains(&second_id));
    assert_eq!(phone.account_ids().len(), 1);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_failed_create_rolls_back_and_retry_registers() {
    let engine = FakeEngine::default();
    let mut phone = Phone::new(Box::new(engine.clone()));
    let dir = temp_dir("failed-create-retry");
    let _ = std::fs::remove_dir_all(&dir);
    let store = MemStore::default();
    engine.fail_next_add();

    save_account_on_owner(&mut phone, &dir, &store, None, test_form())
        .expect_err("first registration fails");

    assert!(persistence::list_accounts(&dir)
        .expect("rolled-back list")
        .is_empty());
    assert_eq!(store.load("alice").expect("rolled-back password"), None);

    let id = save_account_on_owner(&mut phone, &dir, &store, None, test_form())
        .expect("retry creates and registers");
    let account_id = id.parse().expect("stable id");
    assert!(persistence::load_settings(&dir)
        .enabled_accounts
        .contains(&account_id));
    assert_eq!(phone.account_ids().len(), 1);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn save_rejects_a_cross_server_username_credential_clobber() {
    let mut phone = Phone::new(Box::new(FakeEngine::default()));
    let dir = temp_dir("save-credential-conflict");
    let _ = std::fs::remove_dir_all(&dir);
    let store = MemStore::default();
    let first = save_account_on_owner(&mut phone, &dir, &store, None, test_form())
        .expect("first server saves");
    let mut other_server = test_form();
    other_server.server = "sip2.example.com".into();
    other_server.password = Some("second-password".into());

    let err = save_account_on_owner(&mut phone, &dir, &store, None, other_server)
        .expect_err("cross-server credential clobber is refused");

    assert_eq!(err.code.as_deref(), Some("error.accountCredentialConflict"));
    assert_eq!(
        store.load("alice").expect("first password"),
        Some("secret".into())
    );
    let first_id = first.parse().expect("first stable id");
    assert!(
        softphone_core::persistence::get_account(&dir, &first_id, &store)
            .expect("first account remains")
            .is_ok()
    );
    assert_eq!(
        persistence::list_accounts(&dir)
            .expect("account list")
            .len(),
        1
    );
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn disabling_unregisters_even_when_the_password_is_missing() {
    let mut phone = Phone::new(Box::new(FakeEngine::default()));
    let dir = temp_dir("disable-missing-password");
    let _ = std::fs::remove_dir_all(&dir);
    let store = MemStore::default();
    let id =
        save_account_on_owner(&mut phone, &dir, &store, None, test_form()).expect("account saves");
    store.delete("alice").expect("password removed");
    assert_eq!(phone.account_ids().len(), 1);

    set_account_enabled_on_owner(&mut phone, &dir, &store, &id, false)
        .expect("disable needs only the stored AOR");

    assert!(phone.account_ids().is_empty());
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn disable_with_an_unreadable_account_file_preserves_enabled_state_and_retries() {
    let mut phone = Phone::new(Box::new(FakeEngine::default()));
    let dir = temp_dir("disable-unreadable-account");
    let _ = std::fs::remove_dir_all(&dir);
    let store = MemStore::default();
    let id =
        save_account_on_owner(&mut phone, &dir, &store, None, test_form()).expect("account saves");
    let account_file = dir.join("accounts").join(format!("{id}.json"));
    let valid = std::fs::read_to_string(&account_file).expect("stored account");
    std::fs::write(&account_file, "{not json").expect("corrupt account file");

    let err = set_account_enabled_on_owner(&mut phone, &dir, &store, &id, false)
        .expect_err("an unreadable AOR must not be silently skipped");

    assert_eq!(err.code.as_deref(), Some("error.accountUnreadable"));
    let account_id = id.parse().expect("stable account id");
    assert!(
        persistence::load_settings(&dir)
            .enabled_accounts
            .contains(&account_id),
        "the failed disable must not persist first"
    );
    assert_eq!(phone.account_ids().len(), 1, "enabled and live still agree");

    std::fs::write(&account_file, valid).expect("repair account file");
    set_account_enabled_on_owner(&mut phone, &dir, &store, &id, false)
        .expect("retry after the file is readable");
    assert!(!persistence::load_settings(&dir)
        .enabled_accounts
        .contains(&account_id));
    assert!(
        phone.account_ids().is_empty(),
        "the retry unregisters the UA"
    );
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn disable_with_a_corrupt_sibling_does_not_persist_before_the_aor_check() {
    let mut phone = Phone::new(Box::new(FakeEngine::default()));
    let dir = temp_dir("disable-corrupt-sibling");
    let _ = std::fs::remove_dir_all(&dir);
    let store = MemStore::default();
    let first = save_account_on_owner(&mut phone, &dir, &store, None, test_form())
        .expect("first account saves");
    let mut second_form = test_form();
    second_form.username = "bob".into();
    second_form.server = "sip2.example.com".into();
    let second = save_account_on_owner(&mut phone, &dir, &store, None, second_form)
        .expect("second account saves");
    let sibling_file = dir.join("accounts").join(format!("{second}.json"));
    let valid = std::fs::read_to_string(&sibling_file).expect("sibling account");
    std::fs::write(&sibling_file, "{not json").expect("corrupt sibling file");

    set_account_enabled_on_owner(&mut phone, &dir, &store, &first, false)
        .expect_err("the sibling read failure is reported");

    let first_id = first.parse().expect("first stable id");
    assert!(
        persistence::load_settings(&dir)
            .enabled_accounts
            .contains(&first_id),
        "the AOR check must run before the settings write"
    );
    assert_eq!(phone.account_ids().len(), 2);

    std::fs::write(&sibling_file, valid).expect("repair sibling file");
    set_account_enabled_on_owner(&mut phone, &dir, &store, &first, false)
        .expect("retry after the sibling is readable");
    assert!(phone.find_ua("alice", "sip.example.com").is_none());
    assert!(phone.find_ua("bob", "sip2.example.com").is_some());
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_middle_duplicate_can_be_disabled_before_the_last_one() {
    let (mut phone, dir, store, owner, middle) = enabled_duplicate("middle-duplicate");
    let last = seed_account(&dir, &store, &test_account(), true);

    set_account_enabled_on_owner(&mut phone, &dir, &store, &middle, false)
        .expect("only the canonical owner needs the handoff guard");

    let settings = persistence::load_settings(&dir);
    let owner_id = owner.parse().expect("owner id");
    let middle_id = middle.parse().expect("middle id");
    let last_id = last.parse().expect("last id");
    assert!(settings.enabled_accounts.contains(&owner_id));
    assert!(!settings.enabled_accounts.contains(&middle_id));
    assert!(settings.enabled_accounts.contains(&last_id));
    assert_eq!(phone.account_ids().len(), 1, "the owner's UA is untouched");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn disabling_the_canonical_duplicate_is_refused_before_handoff() {
    let (mut phone, dir, store, owner, _) = enabled_duplicate("disable-canonical-duplicate");

    let err = set_account_enabled_on_owner(&mut phone, &dir, &store, &owner, false)
        .expect_err("canonical handoff is refused");

    assert_eq!(err.code.as_deref(), Some("error.accountDuplicate"));
    let owner_id = owner.parse().expect("owner id");
    assert!(persistence::load_settings(&dir)
        .enabled_accounts
        .contains(&owner_id));
    assert_eq!(phone.account_ids().len(), 1);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn deleting_the_canonical_duplicate_is_refused_before_handoff() {
    let (mut phone, dir, store, owner, _) = enabled_duplicate("delete-canonical-duplicate");

    let err = delete_account_on_owner(&mut phone, &dir, &store, &owner)
        .expect_err("canonical deletion is refused");

    assert_eq!(err.code.as_deref(), Some("error.accountDuplicate"));
    assert_eq!(
        persistence::list_accounts(&dir)
            .expect("both rows remain")
            .len(),
        2
    );
    assert_eq!(phone.account_ids().len(), 1);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn moving_the_canonical_duplicate_is_refused_before_handoff() {
    let (mut phone, dir, store, owner, _) = enabled_duplicate("move-canonical-duplicate");
    let mut moved = test_form();
    moved.username = "bob".into();

    let err = save_account_on_owner(&mut phone, &dir, &store, Some(&owner), moved)
        .expect_err("canonical move is refused");

    assert_eq!(err.code.as_deref(), Some("error.accountDuplicate"));
    let owner_id = owner.parse().expect("owner id");
    assert_eq!(
        persistence::load_account_at(&dir, &owner_id)
            .expect("owner remains")
            .username,
        "alice"
    );
    assert_eq!(phone.account_ids().len(), 1);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn renaming_one_duplicate_keeps_the_shared_password() {
    let mut phone = Phone::new(Box::new(FakeEngine::default()));
    let dir = temp_dir("rename-shared-password");
    let _ = std::fs::remove_dir_all(&dir);
    let store = MemStore::default();
    let first = save_account_on_owner(&mut phone, &dir, &store, None, test_form())
        .expect("first account saves");
    let second = seed_account(&dir, &store, &test_account(), true);
    let mut renamed = test_form();
    renamed.username = "bob".into();

    save_account_on_owner(&mut phone, &dir, &store, Some(&second), renamed)
        .expect("later duplicate renames to a unique AOR");

    let first_id = first.parse().expect("stable account id");
    assert!(
        softphone_core::persistence::get_account(&dir, &first_id, &store)
            .expect("duplicate still exists")
            .is_ok(),
        "the remaining duplicate keeps its password"
    );
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_disabled_duplicate_does_not_borrow_the_enabled_aor_handle() {
    let (mut phone, dir, store, owner, duplicate) = enabled_duplicate("disabled-duplicate");
    set_account_enabled_on_owner(&mut phone, &dir, &store, &duplicate, false)
        .expect("later duplicate disables without disturbing the owner");

    let rows = list_accounts_on_owner(&phone, &dir, &store).expect("account rows");
    let disabled_row = rows
        .iter()
        .find(|row| row.id == duplicate)
        .expect("disabled row");
    let enabled_row = rows.iter().find(|row| row.id == owner).expect("owner row");
    assert!(!disabled_row.enabled);
    assert_eq!(disabled_row.state, AccountDto::Unregistered);
    assert_eq!(disabled_row.ua, None);
    assert!(enabled_row.enabled);
    assert!(
        enabled_row.ua.is_some(),
        "the enabled AOR keeps its live UA"
    );

    delete_account_on_owner(&mut phone, &dir, &store, &duplicate)
        .expect("disabled duplicate deletes");
    assert_eq!(phone.account_ids().len(), 1, "the enabled AOR stays live");
    delete_account_on_owner(&mut phone, &dir, &store, &owner)
        .expect("last enabled duplicate deletes");
    assert!(phone.account_ids().is_empty(), "the last enabled AOR stops");
    let _ = std::fs::remove_dir_all(&dir);
}

/// With two calls up, the metrics event must measure the call the panel is
/// for. The shell's `currentCall()` is the newest live call, so the newest
/// Active call in id order is measured.
#[test]
fn metrics_measure_the_newest_active_call() {
    let engine = FakeEngine::default();
    let phone = Phone::new(Box::new(engine.clone()));
    let dir = temp_dir("metrics-by-id");
    let (tx, ui_rx, handle) = spawn_loop(phone, dir, Box::new(MemStore::default()));

    let (rep_tx, rep_rx) = channel();
    tx.send(Cmd::SaveAccount {
        id: None,
        form: test_form(),
        reply: rep_tx,
    })
    .unwrap();
    rep_rx.recv().unwrap().unwrap();
    wait_for_registering(&ui_rx);

    // Two calls up: the first stays Active, the second is dialled after it.
    for dest in ["sip:a@example.com", "sip:b@example.com"] {
        let (rep_tx, rep_rx) = channel();
        tx.send(Cmd::PlaceCall {
            ua: 1,
            dest: dest.into(),
            reply: rep_tx,
        })
        .unwrap();
        rep_rx.recv().unwrap().unwrap();
    }
    engine.emit(softphone_core::engine::EngineEvent::CallEstablished { id: 1 });
    engine.emit(softphone_core::engine::EngineEvent::CallEstablished { id: 2 });

    // Both calls Active, then about a second of poll ticks (200 ms each)
    // until a reading arrives.
    let deadline = std::time::Instant::now() + Duration::from_secs(5);
    let mut both_up = false;
    let mut seen = None;
    while std::time::Instant::now() < deadline && seen.is_none() {
        match ui_rx.try_recv() {
            Ok(UiEvent::Snapshot { state }) => {
                both_up = state
                    .calls
                    .iter()
                    .filter(|c| matches!(c.state, CallStateDto::Active))
                    .count()
                    == 2;
            }
            Ok(ev @ UiEvent::CallMetrics { .. }) => {
                seen = Some(serde_json::to_value(&ev).expect("metrics event serializes"));
            }
            Ok(_) => {}
            Err(_) => thread::sleep(Duration::from_millis(20)),
        }
    }
    assert!(both_up, "both calls must be up before a reading counts");
    let event = seen.expect("a live reading must arrive while a call is up");
    assert_eq!(
        event["call"], "2",
        "the event names the call its metrics belong to"
    );
    assert_eq!(
        event["metrics"]["rxPackets"], 2,
        "the reading belongs to call 2, the newest Active call on the panel"
    );

    tx.send(Cmd::Shutdown).unwrap();
    handle.join().expect("owner loop must exit after Shutdown");
}

/// Ticket #41: two simultaneous calls end from their own events, each
/// journal entry taking only its own call's last reading.
#[test]
fn simultaneous_ended_events_take_only_their_own_readings() {
    let journal = Journal::open(&temp_dir("ended-readings"));
    let mut book = EventBook::default();
    book.observe(&reading_event("1", "PCMU/8000/1", false), &journal);
    book.observe(&reading_event("2", "opus/48000/2", true), &journal);
    book.observe(
        &call_ended(
            "1",
            "sip:peer-1@example.com",
            "",
            EndDto::Local,
            "outgoing",
            true,
            Some(5),
        ),
        &journal,
    );
    book.observe(
        &call_ended(
            "2",
            "sip:peer-2@example.com",
            "",
            EndDto::Local,
            "outgoing",
            true,
            Some(9),
        ),
        &journal,
    );

    let entries = journal_call_entries(&journal);
    assert_eq!(
        entries.len(),
        2,
        "one entry per ended call, got {entries:?}"
    );
    for entry in &entries {
        match entry {
            journal::Entry::Call {
                peer,
                seconds,
                codec,
                secure,
                ..
            } => match peer.as_str() {
                "peer-1" => {
                    assert_eq!(*seconds, Some(5));
                    assert_eq!(codec.as_deref(), Some("PCMU/8000/1"));
                    assert!(!secure);
                }
                "peer-2" => {
                    assert_eq!(*seconds, Some(9));
                    assert_eq!(codec.as_deref(), Some("opus/48000/2"));
                    assert!(secure);
                }
                other => panic!("unexpected peer {other}"),
            },
            other => panic!("expected a call entry, got {other:?}"),
        }
    }
    assert!(book.readings.is_empty(), "both readings retired");
}

#[test]
fn snapshot_without_a_call_prunes_its_reading() {
    let dto = |id: &str| crate::model::CallDto {
        id: id.into(),
        account_id: "1".into(),
        account_address: "sip:alice@example.com".into(),
        peer: format!("sip:peer-{id}@example.com"),
        state: CallStateDto::Active,
        muted: false,
        held: false,
        consultation: None,
    };
    let reading = || {
        CallMetricsDto::from(&softphone_core::CallMetrics {
            tx_codec: Some("PCMU/8000/1".into()),
            ..Default::default()
        })
    };
    let mut readings = HashMap::from([("1".to_string(), reading()), ("2".to_string(), reading())]);

    // Call 1 has no row in this snapshot at all, so its reading must not
    // outlive it. (A call that ended keeps its row for one snapshot, but
    // its ended event already took the reading before that snapshot.)
    prune_readings(&mut readings, &[dto("2")]);

    assert!(!readings.contains_key("1"), "gone call's reading pruned");
    assert!(readings.contains_key("2"), "live call keeps its reading");
}

/// Spawn the owner loop with the same per-event wiring `PhoneHost::spawn`
/// runs in production — the shared `wire_event` composition (shell reactions
/// through `shell_event`, then the `EventBook` journal bookkeeping) — but
/// with headless probes: alerts collect into a shared Vec, the window is
/// never focused or raised, and the journal is a real one in a temp dir.
/// `readings_log` receives the reading ids the book holds after each
/// snapshot, so a test can watch a reading being retired end-to-end.
/// `tones_log` receives the (ring, ringback) pair each snapshot calls for,
/// captured instead of the Tauri-coupled `set_ring`/`set_ringback`.
#[allow(clippy::type_complexity)]
fn spawn_wired(
    phone: Phone,
    dir: PathBuf,
    store: Box<dyn PasswordStore>,
    journal: Arc<Journal>,
    strings: ShellStrings,
) -> (
    Sender<Cmd>,
    Receiver<UiEvent>,
    Receiver<Vec<String>>,
    Receiver<Vec<String>>,
    Receiver<(bool, bool)>,
    Arc<StdMutex<Vec<Alert>>>,
    JoinHandle<()>,
) {
    let (tx, rx) = channel();
    let (ready_tx, ready_rx) = channel::<()>();
    let (ui_tx, ui_rx) = channel::<UiEvent>();
    let (log_tx, log_rx) = channel::<Vec<String>>();
    // The failure classes the ended events hand to the tone player,
    // captured here instead of the Tauri-coupled `play_failure` so a
    // boundary test can assert them.
    let (class_tx, class_rx) = channel::<Vec<String>>();
    // The (ring, ringback) pair each snapshot calls for, captured here
    // instead of the Tauri-coupled `set_ring`/`set_ringback` so a boundary
    // test can assert it.
    let (tone_tx, tone_rx) = channel::<(bool, bool)>();
    let alerts = Arc::new(StdMutex::new(Vec::new()));
    let alerts2 = alerts.clone();
    let handle = thread::spawn(move || {
        let mut notifier = Notifier::default();
        let mut book = EventBook::default();
        PhoneHost::owner_loop(phone, rx, ready_tx, dir, store, move |ev| {
            let classes = wire_event(
                &ev,
                &mut notifier,
                &strings,
                &mut book,
                &journal,
                || false,
                |alert| alerts2.lock().unwrap().push(alert),
                || {},
            );
            if !classes.is_empty() {
                let _ = class_tx.send(classes);
            }
            if let UiEvent::Snapshot { state } = &ev {
                // The ring/ringback decision the production spawn closure
                // makes from this snapshot (host/mod.rs), captured here
                // instead of the Tauri-coupled set_ring/set_ringback.
                let _ = tone_tx.send(ring_and_ringback(&state.calls));
                let mut ids: Vec<String> = book.readings.keys().cloned().collect();
                ids.sort();
                let _ = log_tx.send(ids);
            }
            let _ = ui_tx.send(ev);
        });
    });
    ready_rx.recv().expect("owner loop must start");
    (tx, ui_rx, log_rx, class_rx, tone_rx, alerts, handle)
}

/// Drain every pending readings sample from the log channel, oldest first.
fn drain_log(log_rx: &Receiver<Vec<String>>) -> Vec<Vec<String>> {
    let mut out = Vec::new();
    while let Ok(sample) = log_rx.try_recv() {
        out.push(sample);
    }
    out
}

/// Save the legacy account through the loop, then place and establish one
/// outgoing call. Returns the account handle and the call id.
fn save_and_establish_call(
    tx: &Sender<Cmd>,
    ui_rx: &Receiver<UiEvent>,
    engine: &FakeEngine,
    dest: &str,
) -> (u64, u64) {
    let (rep_tx, rep_rx) = channel();
    tx.send(Cmd::SaveAccount {
        id: None,
        form: test_form(),
        reply: rep_tx,
    })
    .unwrap();
    rep_rx.recv().unwrap().unwrap();
    let ua = wait_for_snapshot(ui_rx, |s| !s.accounts.is_empty())
        .accounts
        .first()
        .expect("account in snapshot")
        .id
        .parse::<u64>()
        .expect("decimal handle");
    let (rep_tx, rep_rx) = channel();
    tx.send(Cmd::PlaceCall {
        ua,
        dest: dest.into(),
        reply: rep_tx,
    })
    .unwrap();
    let call = rep_rx
        .recv()
        .unwrap()
        .unwrap()
        .parse::<u64>()
        .expect("decimal call id");
    let call_id = call.to_string();
    // Wait for the ringing row before establishing, so place and
    // establish land as separate snapshots, as a real call's ringing
    // outlasts a poll tick.
    wait_for_snapshot(ui_rx, |s| {
        s.calls
            .iter()
            .any(|c| c.id == call_id && matches!(c.state, CallStateDto::Outgoing { .. }))
    });
    engine.emit(softphone_core::engine::EngineEvent::CallEstablished { id: call });
    wait_for_snapshot(ui_rx, |s| {
        s.calls
            .iter()
            .any(|c| c.id == call_id && matches!(c.state, CallStateDto::Active))
    });
    (ua, call)
}

/// A missed call alert crosses the whole owner loop: the engine's close
/// becomes an Ended row in one snapshot and the shell posts exactly one
/// alert naming that call's own caller. This is the wiring
/// `PhoneHost::spawn` runs, driven headlessly — the boundary the Notifier
/// unit tests cannot give.
#[test]
fn a_missed_call_alerts_once_through_the_owner_loop() {
    let engine = FakeEngine::default();
    let phone = Phone::new(Box::new(engine.clone()));
    let journal = Arc::new(Journal::open(&temp_dir("missed-alert-journal")));
    let (tx, ui_rx, _log, _classes, _tones, alerts, handle) = spawn_wired(
        phone,
        temp_dir("missed-alert-loop"),
        Box::new(MemStore::default()),
        journal,
        fr_strings(),
    );

    let (rep_tx, rep_rx) = channel();
    tx.send(Cmd::SaveAccount {
        id: None,
        form: test_form(),
        reply: rep_tx,
    })
    .unwrap();
    rep_rx.recv().unwrap().unwrap();
    let ua = wait_for_snapshot(&ui_rx, |s| !s.accounts.is_empty())
        .accounts
        .first()
        .expect("account in snapshot")
        .id
        .parse::<u64>()
        .expect("decimal handle");

    // The call rings, then the caller gives up before anyone answers.
    engine.emit(softphone_core::engine::EngineEvent::IncomingCall {
        ua,
        id: 7,
        peer: "sip:600@pbx.example.com".into(),
    });
    wait_for_snapshot(&ui_rx, |s| {
        s.calls
            .iter()
            .any(|c| c.id == "7" && matches!(c.state, CallStateDto::Incoming))
    });
    engine.emit(softphone_core::engine::EngineEvent::CallClosed {
        id: 7,
        reason: "Call terminated".into(),
    });
    wait_for_snapshot(&ui_rx, |s| {
        s.calls.iter().any(|c| {
            c.id == "7"
                && matches!(
                    c.state,
                    CallStateDto::Ended {
                        end: EndDto::Missed
                    }
                )
        })
    });

    // The alert was posted while that snapshot was handled, before the
    // event reached this receiver.
    {
        let posted = alerts.lock().unwrap();
        let missed: Vec<&Alert> = posted
            .iter()
            .filter(|a| a.title == "Appel manqué")
            .collect();
        assert_eq!(
            missed.len(),
            1,
            "exactly one missed-call alert, got {posted:?}"
        );
        assert_eq!(
            missed[0].body, "600",
            "the alert names the caller that rang, not a neighbour"
        );
    }

    // The row clears on the next snapshot; no second alert follows. No
    // settling sleep is needed: an alert is posted synchronously while the
    // owner loop handles a snapshot, before that event reaches this
    // receiver, so once the row-gone snapshot has been received every
    // earlier snapshot was fully handled — and no later snapshot carries a
    // row for this call, so no second alert can still be in flight.
    wait_for_snapshot(&ui_rx, |s| !s.calls.iter().any(|c| c.id == "7"));
    assert_eq!(
        alerts
            .lock()
            .unwrap()
            .iter()
            .filter(|a| a.title == "Appel manqué")
            .count(),
        1,
        "the same missed call must not alert twice"
    );

    tx.send(Cmd::Shutdown).unwrap();
    handle.join().expect("owner loop exits");
}

/// The ended banner's host half: a call that connected and then closed
/// carries its end reason in an `ended` row for exactly one snapshot, so
/// the window can show "Call ended (reason)" before the row clears.
#[test]
fn a_connected_call_carries_its_end_reason_for_one_snapshot() {
    let engine = FakeEngine::default();
    let phone = Phone::new(Box::new(engine.clone()));
    let journal = Arc::new(Journal::open(&temp_dir("ended-reason-journal")));
    let (tx, ui_rx, _log, _classes, _tones, _alerts, handle) = spawn_wired(
        phone,
        temp_dir("ended-reason-loop"),
        Box::new(MemStore::default()),
        journal,
        en_strings(),
    );

    let (_ua, call) = save_and_establish_call(&tx, &ui_rx, &engine, "sip:bob@example.com");
    let call_id = call.to_string();

    engine.emit(softphone_core::engine::EngineEvent::CallClosed {
        id: call,
        reason: "Call terminated".into(),
    });
    let ended = wait_for_snapshot(&ui_rx, |s| {
        s.calls
            .iter()
            .any(|c| c.id == call_id && matches!(c.state, CallStateDto::Ended { .. }))
    });
    let row = ended
        .calls
        .iter()
        .find(|c| c.id == call_id)
        .expect("the ended row is in this snapshot");
    assert!(
        matches!(
            &row.state,
            CallStateDto::Ended {
                end: EndDto::Remote { reason }
            } if reason == "Call terminated"
        ),
        "the end reason rides the row the banner reads, got {:?}",
        row.state
    );

    // Exactly one snapshot carries the row; the next one has cleared it.
    wait_for_snapshot(&ui_rx, |s| !s.calls.iter().any(|c| c.id == call_id));

    tx.send(Cmd::Shutdown).unwrap();
    handle.join().expect("owner loop exits");
}

/// Owner-loop boundary (plan Task 5 step 5): a metrics reading retires
/// end-to-end — present in the book while the call is live, consumed
/// into the journal entry when the ended event arrives, and gone from
/// the map afterwards. Unit tests of `prune_readings` cannot show this
/// wiring.
#[test]
fn a_finished_calls_reading_retires_into_its_journal_entry() {
    let engine = FakeEngine::default();
    // A recognisable reading: the journal entry must carry THESE flags.
    engine.set_metrics(softphone_core::CallMetrics {
        tx_codec: Some("opus/48000/2".into()),
        secure: true,
        ..Default::default()
    });
    let phone = Phone::new(Box::new(engine.clone()));
    let journal = Arc::new(Journal::open(&temp_dir("reading-retirement-journal")));
    let (tx, ui_rx, log_rx, _classes, _tones, _alerts, handle) = spawn_wired(
        phone,
        temp_dir("reading-retirement-loop"),
        Box::new(MemStore::default()),
        journal.clone(),
        en_strings(),
    );

    let (_ua, call) = save_and_establish_call(&tx, &ui_rx, &engine, "sip:bob@example.com");
    let call_id = call.to_string();

    // The loop's own metrics tick delivers a reading for the call.
    let deadline = Instant::now() + Duration::from_secs(5);
    let mut saw_reading = false;
    while Instant::now() < deadline && !saw_reading {
        match ui_rx.try_recv() {
            Ok(UiEvent::CallMetrics { call, metrics }) => {
                assert_eq!(call, call_id, "the reading names its own call");
                assert_eq!(metrics.tx_codec.as_deref(), Some("opus/48000/2"));
                assert!(metrics.secure);
                saw_reading = true;
            }
            Ok(_) => {}
            Err(_) => std::thread::sleep(Duration::from_millis(20)),
        }
    }
    assert!(
        saw_reading,
        "a live reading must arrive while the call is up"
    );

    // A state change after the reading (hold) samples the book while the
    // call is live: the reading is in the map.
    let (rep_tx, rep_rx) = channel();
    tx.send(Cmd::ToggleHold {
        call,
        reply: rep_tx,
    })
    .unwrap();
    rep_rx.recv().unwrap().unwrap();
    wait_for_snapshot(&ui_rx, |s| {
        s.calls
            .iter()
            .any(|c| c.id == call_id && matches!(c.state, CallStateDto::Held))
    });
    let live_samples = drain_log(&log_rx);
    assert!(
        live_samples
            .last()
            .is_some_and(|ids| ids.contains(&call_id)),
        "the reading is in the book while the call is live, got {live_samples:?}"
    );

    // The call ends: the ended event arrives and the wiring consumes the
    // reading into the journal entry in the same handler.
    engine.emit(softphone_core::engine::EngineEvent::CallClosed {
        id: call,
        reason: "Call terminated".into(),
    });
    wait_for_snapshot(&ui_rx, |s| {
        s.calls
            .iter()
            .any(|c| c.id == call_id && matches!(c.state, CallStateDto::Ended { .. }))
    });

    let entries = journal.entries();
    let call_entries: Vec<&journal::Entry> = entries
        .iter()
        .filter(|e| matches!(e, journal::Entry::Call { .. }))
        .collect();
    assert_eq!(
        call_entries.len(),
        1,
        "exactly one call entry, got {entries:?}"
    );
    match call_entries[0] {
        journal::Entry::Call {
            peer,
            direction,
            codec,
            secure,
            ..
        } => {
            assert_eq!(peer, "bob", "the entry names the ended call's own peer");
            assert_eq!(direction, "outgoing");
            assert_eq!(
                codec.as_deref(),
                Some("opus/48000/2"),
                "the entry carries the consumed reading's codec"
            );
            assert!(
                secure,
                "the entry carries the consumed reading's secure flag"
            );
        }
        other => panic!("expected a call entry, got {other:?}"),
    }

    // Afterwards the reading is gone from the book: the samples for the
    // ended-row snapshot and the row-gone snapshot no longer list the call.
    wait_for_snapshot(&ui_rx, |s| !s.calls.iter().any(|c| c.id == call_id));
    let after = drain_log(&log_rx);
    assert!(
        after.iter().all(|ids| !ids.contains(&call_id)),
        "the reading is retired from the map afterwards, got {after:?}"
    );
    assert_eq!(
        journal
            .entries()
            .iter()
            .filter(|e| matches!(e, journal::Entry::Call { .. }))
            .count(),
        1,
        "the row clearing must not record a second entry"
    );

    tx.send(Cmd::Shutdown).unwrap();
    handle.join().expect("owner loop exits");
}

/// Owner-loop boundary for the error-log spec scenario "A call that never
/// connected is not [recorded]": a call given up on before anyone answered
/// gets NO journal call entry — nothing was negotiated and nothing was
/// measured, and the history already lists it — while a call that did
/// connect still gets one entry with its own peer and codec. The missed-call
/// alert is not a journal entry and must be unchanged.
#[test]
fn a_never_connected_call_gets_no_journal_entry_through_the_owner_loop() {
    let engine = FakeEngine::default();
    // A recognisable reading: the connected call's entry must carry THESE
    // flags, not a neighbour's.
    engine.set_metrics(softphone_core::CallMetrics {
        tx_codec: Some("opus/48000/2".into()),
        secure: true,
        ..Default::default()
    });
    let phone = Phone::new(Box::new(engine.clone()));
    let journal = Arc::new(Journal::open(&temp_dir("never-connected-journal")));
    let (tx, ui_rx, _log, _classes, _tones, alerts, handle) = spawn_wired(
        phone,
        temp_dir("never-connected-loop"),
        Box::new(MemStore::default()),
        journal.clone(),
        en_strings(),
    );

    // Part 1: a call that connects and ends still gets exactly one entry
    // with its own peer and codec.
    let (ua, call) = save_and_establish_call(&tx, &ui_rx, &engine, "sip:bob@example.com");
    let call_id = call.to_string();
    let deadline = Instant::now() + Duration::from_secs(5);
    let mut saw_reading = false;
    while Instant::now() < deadline && !saw_reading {
        match ui_rx.try_recv() {
            Ok(UiEvent::CallMetrics { call, .. }) if call == call_id => saw_reading = true,
            Ok(_) => {}
            Err(_) => std::thread::sleep(Duration::from_millis(20)),
        }
    }
    assert!(
        saw_reading,
        "a live reading must arrive while the call is up"
    );
    engine.emit(softphone_core::engine::EngineEvent::CallClosed {
        id: call,
        reason: "Call terminated".into(),
    });
    wait_for_snapshot(&ui_rx, |s| {
        s.calls
            .iter()
            .any(|c| c.id == call_id && matches!(c.state, CallStateDto::Ended { .. }))
    });
    wait_for_snapshot(&ui_rx, |s| !s.calls.iter().any(|c| c.id == call_id));

    let entries = journal.entries();
    let call_entries: Vec<&journal::Entry> = entries
        .iter()
        .filter(|e| matches!(e, journal::Entry::Call { .. }))
        .collect();
    assert_eq!(
        call_entries.len(),
        1,
        "the connected call gets exactly one entry, got {entries:?}"
    );
    match call_entries[0] {
        journal::Entry::Call {
            peer,
            direction,
            codec,
            secure,
            ..
        } => {
            assert_eq!(peer, "bob", "the entry names its own peer");
            assert_eq!(direction, "outgoing");
            assert_eq!(codec.as_deref(), Some("opus/48000/2"));
            assert!(secure);
        }
        other => panic!("expected a call entry, got {other:?}"),
    }

    // Part 2: the spec's never-connected scenario — an incoming call that
    // rings and is given up on before anyone answers.
    engine.emit(softphone_core::engine::EngineEvent::IncomingCall {
        ua,
        id: 7,
        peer: "sip:600@pbx.example.com".into(),
    });
    wait_for_snapshot(&ui_rx, |s| {
        s.calls
            .iter()
            .any(|c| c.id == "7" && matches!(c.state, CallStateDto::Incoming))
    });
    engine.emit(softphone_core::engine::EngineEvent::CallClosed {
        id: 7,
        reason: "Call terminated".into(),
    });
    wait_for_snapshot(&ui_rx, |s| {
        s.calls.iter().any(|c| {
            c.id == "7"
                && matches!(
                    c.state,
                    CallStateDto::Ended {
                        end: EndDto::Missed
                    }
                )
        })
    });
    wait_for_snapshot(&ui_rx, |s| !s.calls.iter().any(|c| c.id == "7"));

    // The missed-call alert still fires exactly once: alerts are not
    // journal entries and this behavior is unchanged.
    assert_eq!(
        alerts
            .lock()
            .unwrap()
            .iter()
            .filter(|a| a.title == "Missed call")
            .count(),
        1,
        "the missed-call alert is unchanged"
    );

    // But the journal holds no call entry for the never-connected call.
    let entries = journal.entries();
    let call_entries: Vec<&journal::Entry> = entries
        .iter()
        .filter(|e| matches!(e, journal::Entry::Call { .. }))
        .collect();
    assert_eq!(
        call_entries.len(),
        1,
        "a call that never connected SHALL NOT be recorded (error-log spec), got {entries:?}"
    );

    tx.send(Cmd::Shutdown).unwrap();
    handle.join().expect("owner loop exits");
}

/// Owner-loop boundary for the error-log spec scenario "A call that
/// connected and is over SHALL be recorded once", in its hardest form: the
/// call connects and the remote hangs up inside ONE poll tick, so no Active
/// row is ever snapshotted. The ended event's connected fact still carries
/// the connection, so the entry is recorded.
#[test]
fn a_call_connected_and_closed_within_one_poll_tick_still_gets_its_journal_entry() {
    let engine = FakeEngine::default();
    let phone = Phone::new(Box::new(engine.clone()));
    let journal = Arc::new(Journal::open(&temp_dir("poll-tick-journal")));
    let (tx, ui_rx, _log, _classes, _tones, _alerts, handle) = spawn_wired(
        phone,
        temp_dir("poll-tick-loop"),
        Box::new(MemStore::default()),
        journal.clone(),
        en_strings(),
    );

    let (rep_tx, rep_rx) = channel();
    tx.send(Cmd::SaveAccount {
        id: None,
        form: test_form(),
        reply: rep_tx,
    })
    .unwrap();
    rep_rx.recv().unwrap().unwrap();
    let ua = wait_for_snapshot(&ui_rx, |s| !s.accounts.is_empty()).accounts[0]
        .id
        .parse::<u64>()
        .expect("decimal handle");
    let (rep_tx, rep_rx) = channel();
    tx.send(Cmd::PlaceCall {
        ua,
        dest: "sip:bob@example.com".into(),
        reply: rep_tx,
    })
    .unwrap();
    let call = rep_rx
        .recv()
        .unwrap()
        .unwrap()
        .parse::<u64>()
        .expect("decimal call id");
    let call_id = call.to_string();
    // The Outgoing row is observed first.
    wait_for_snapshot(&ui_rx, |s| {
        s.calls
            .iter()
            .any(|c| c.id == call_id && matches!(c.state, CallStateDto::Outgoing { .. }))
    });

    // Establish and close back-to-back: both events land in one poll batch,
    // so no Active row is ever snapshotted.
    engine.emit(softphone_core::engine::EngineEvent::CallEstablished { id: call });
    engine.emit(softphone_core::engine::EngineEvent::CallClosed {
        id: call,
        reason: "Call terminated".into(),
    });
    wait_for_snapshot(&ui_rx, |s| {
        s.calls.iter().any(|c| {
            c.id == call_id
                && matches!(
                    c.state,
                    CallStateDto::Ended {
                        end: EndDto::Remote { .. }
                    }
                )
        })
    });
    wait_for_snapshot(&ui_rx, |s| !s.calls.iter().any(|c| c.id == call_id));

    let entries = journal.entries();
    let call_entries: Vec<&journal::Entry> = entries
        .iter()
        .filter(|e| matches!(e, journal::Entry::Call { .. }))
        .collect();
    assert_eq!(
        call_entries.len(),
        1,
        "the ended event's connected fact carries the entry, got {entries:?}"
    );
    match call_entries[0] {
        journal::Entry::Call { peer, .. } => assert_eq!(peer, "bob"),
        other => panic!("unexpected entry: {other:?}"),
    }

    tx.send(Cmd::Shutdown).unwrap();
    handle.join().expect("owner loop exits");
}

fn failed_end(class: &str) -> EndDto {
    EndDto::Failed {
        reason: "603 Decline,Q.850;cause=16".into(),
        class: class.into(),
        code: Some(603),
        cause: Some(16),
    }
}

/// Ticket #41: a failed outgoing call that never connected owes its
/// failure class to the tone player and no journal entry (error-log
/// spec). The book saw no snapshot before this event: the facts ride
/// the event itself.
#[test]
fn a_failed_call_ended_event_owes_its_class_and_no_entry() {
    let journal = Journal::open(&temp_dir("ended-failed"));
    let mut book = EventBook::default();
    let classes = book.observe(
        &call_ended(
            "1",
            "sip:bob@example.com",
            "",
            failed_end("declined"),
            "outgoing",
            false,
            Some(3),
        ),
        &journal,
    );
    assert_eq!(classes, vec!["declined".to_string()]);
    assert!(
        journal_call_entries(&journal).is_empty(),
        "a never-connected call gets no entry, got {:?}",
        journal.entries()
    );
}

/// Connected and failed: both the class and the entry, the entry carrying
/// the event's own peer, direction and core-recorded duration (7, not a
/// duration the book measured from a first sighting) plus the final
/// reading taken while the call was up.
#[test]
fn a_connected_call_ended_event_owes_class_entry_and_core_duration() {
    let journal = Journal::open(&temp_dir("ended-connected-failed"));
    let mut book = EventBook::default();
    assert!(book
        .observe(&reading_event("1", "opus/48000/2", true), &journal)
        .is_empty());
    let classes = book.observe(
        &call_ended(
            "1",
            "sip:bob@example.com",
            "",
            failed_end("busy"),
            "outgoing",
            true,
            Some(7),
        ),
        &journal,
    );
    assert_eq!(classes, vec!["busy".to_string()]);
    let entries = journal_call_entries(&journal);
    assert_eq!(entries.len(), 1, "got {entries:?}");
    match &entries[0] {
        journal::Entry::Call {
            peer,
            direction,
            seconds,
            codec,
            secure,
            ..
        } => {
            assert_eq!(peer, "bob");
            assert_eq!(direction, "outgoing");
            assert_eq!(*seconds, Some(7), "the core-recorded duration");
            assert_eq!(codec.as_deref(), Some("opus/48000/2"));
            assert!(secure);
        }
        other => panic!("expected a call entry, got {other:?}"),
    }
}

/// A remote hangup whose connected fact arrives on the event — no Active
/// row was ever snapshotted (the call connected and closed inside one
/// poll tick) — still earns its entry, and owes no failure class.
#[test]
fn a_remote_call_ended_event_records_from_facts_alone() {
    let journal = Journal::open(&temp_dir("ended-remote"));
    let mut book = EventBook::default();
    let classes = book.observe(
        &call_ended(
            "1",
            "sip:bob@example.com",
            "",
            EndDto::Remote {
                reason: "Call terminated".into(),
            },
            "outgoing",
            true,
            Some(2),
        ),
        &journal,
    );
    assert!(classes.is_empty());
    let entries = journal_call_entries(&journal);
    assert_eq!(entries.len(), 1, "got {entries:?}");
    match &entries[0] {
        journal::Entry::Call { peer, seconds, .. } => {
            assert_eq!(peer, "bob");
            assert_eq!(*seconds, Some(2));
        }
        other => panic!("expected a call entry, got {other:?}"),
    }
}

/// An answered incoming call hung up locally: connected, direction
/// incoming, no failure class, one journal entry with no reading (none
/// was measured in this book).
#[test]
fn an_answered_incoming_call_ended_event_records_its_direction() {
    let journal = Journal::open(&temp_dir("ended-answered-incoming"));
    let mut book = EventBook::default();
    let classes = book.observe(
        &call_ended(
            "9",
            "sip:600@pbx.example.com",
            "",
            EndDto::Local,
            "incoming",
            true,
            Some(11),
        ),
        &journal,
    );
    assert!(classes.is_empty());
    let entries = journal_call_entries(&journal);
    assert_eq!(entries.len(), 1, "got {entries:?}");
    match &entries[0] {
        journal::Entry::Call {
            peer,
            direction,
            seconds,
            codec,
            secure,
            ..
        } => {
            assert_eq!(peer, "600");
            assert_eq!(direction, "incoming");
            assert_eq!(*seconds, Some(11));
            assert_eq!(*codec, None);
            assert!(!secure);
        }
        other => panic!("expected a call entry, got {other:?}"),
    }
}

/// Missed ends carry no failure class; a missed call never connected, so
/// it earns no journal entry either (its alert is the shell's, not the
/// book's).
#[test]
fn a_missed_call_ended_event_owes_no_class_and_no_entry() {
    let journal = Journal::open(&temp_dir("ended-missed"));
    let mut book = EventBook::default();
    let classes = book.observe(
        &call_ended(
            "9",
            "sip:600@pbx.example.com",
            "",
            EndDto::Missed,
            "incoming",
            false,
            Some(0),
        ),
        &journal,
    );
    assert!(classes.is_empty());
    assert!(
        journal_call_entries(&journal).is_empty(),
        "got {:?}",
        journal.entries()
    );
}

/// Owner-loop boundary for the ended-call facts (plan Task 6 step 3):
/// the typed failure classes survive the whole wiring — the engine's close
/// text is classified by the core, rides the ended event, and the book
/// hands the class to the tone player (captured on the classes channel
/// instead of the Tauri-coupled `play_failure`). A 603 with its Q.850
/// cause is "declined", a 486 is "busy"; neither call connected, so the
/// journal holds no call entry (error-log spec).
#[test]
fn a_failed_calls_typed_class_survives_the_owner_loop() {
    let engine = FakeEngine::default();
    let phone = Phone::new(Box::new(engine.clone()));
    let journal = Arc::new(Journal::open(&temp_dir("sweep-classes-journal")));
    let (tx, ui_rx, _log, classes_rx, _tones, _alerts, handle) = spawn_wired(
        phone,
        temp_dir("sweep-classes-loop"),
        Box::new(MemStore::default()),
        journal.clone(),
        en_strings(),
    );

    let (rep_tx, rep_rx) = channel();
    tx.send(Cmd::SaveAccount {
        id: None,
        form: test_form(),
        reply: rep_tx,
    })
    .unwrap();
    rep_rx.recv().unwrap().unwrap();
    let ua = wait_for_snapshot(&ui_rx, |s| !s.accounts.is_empty())
        .accounts
        .first()
        .expect("account in snapshot")
        .id
        .parse::<u64>()
        .expect("decimal handle");

    // Two calls, each refused with its own close text.
    for (dest, reason, want_class) in [
        (
            "sip:bob@example.com",
            "603 Decline,Q.850;cause=16",
            "declined",
        ),
        ("sip:carol@example.com", "486 Busy Here", "busy"),
    ] {
        let (rep_tx, rep_rx) = channel();
        tx.send(Cmd::PlaceCall {
            ua,
            dest: dest.into(),
            reply: rep_tx,
        })
        .unwrap();
        let call = rep_rx
            .recv()
            .unwrap()
            .unwrap()
            .parse::<u64>()
            .expect("decimal call id");
        let call_id = call.to_string();
        // Wait for the Outgoing row first, so place and close land as
        // separate snapshots.
        wait_for_snapshot(&ui_rx, |s| {
            s.calls
                .iter()
                .any(|c| c.id == call_id && matches!(c.state, CallStateDto::Outgoing { .. }))
        });
        engine.emit(softphone_core::engine::EngineEvent::CallClosed {
            id: call,
            reason: reason.into(),
        });
        let ended = wait_for_snapshot(&ui_rx, |s| {
            s.calls
                .iter()
                .any(|c| c.id == call_id && matches!(c.state, CallStateDto::Ended { .. }))
        });
        let row = ended
            .calls
            .iter()
            .find(|c| c.id == call_id)
            .expect("the ended row is in this snapshot");
        assert!(
            matches!(
                &row.state,
                CallStateDto::Ended {
                    end: EndDto::Failed { class, .. }
                } if class == want_class
            ),
            "the core's typed class rides the row, got {:?}",
            row.state
        );
        // The row clears on the next snapshot before the next call.
        wait_for_snapshot(&ui_rx, |s| !s.calls.iter().any(|c| c.id == call_id));
    }

    // The book handed each ended event's own class to the tone player, in order.
    let deadline = Instant::now() + Duration::from_secs(5);
    let mut classes: Vec<String> = Vec::new();
    while Instant::now() < deadline && classes.len() < 2 {
        match classes_rx.try_recv() {
            Ok(batch) => classes.extend(batch),
            Err(_) => thread::sleep(Duration::from_millis(20)),
        }
    }
    assert_eq!(
        classes,
        vec!["declined".to_string(), "busy".to_string()],
        "each ended row sounds its own class"
    );

    // Neither call connected: no journal call entry (error-log spec).
    let entries = journal.entries();
    assert!(
        entries
            .iter()
            .all(|e| !matches!(e, journal::Entry::Call { .. })),
        "never-connected calls get no entry, got {entries:?}"
    );

    tx.send(Cmd::Shutdown).unwrap();
    handle.join().expect("owner loop exits");
}

/// Drain every pending (ring, ringback) pair from the tones log, oldest
/// first; the last one is the pair the newest snapshot called for.
fn drain_tones(tones_rx: &Receiver<(bool, bool)>) -> Vec<(bool, bool)> {
    let mut out = Vec::new();
    while let Ok(pair) = tones_rx.try_recv() {
        out.push(pair);
    }
    out
}

/// Owner-loop boundary for the ring/ringback mutual exclusion (call-control
/// spec: the two SHALL NOT sound at the same time). With an outgoing call
/// ringing back on one line and an incoming call on another, only the
/// incoming ring sounds; the ringback alone (no incoming call) and the ring
/// alone still sound. The (ring, ringback) pair rides the tones channel
/// instead of the Tauri-coupled `set_ring`/`set_ringback`.
#[test]
fn an_incoming_ring_suppresses_the_ringback_through_the_owner_loop() {
    let engine = FakeEngine::default();
    let phone = Phone::new(Box::new(engine.clone()));
    let dir = temp_dir("tones-loop");
    let store = MemStore::default();
    // Two lines, seeded exactly like saved and enabled multi-account
    // entries (accounts/<id>.json + the enabled set): the owner loop
    // registers every enabled account on start. The outgoing call rings
    // back on one line, the incoming call arrives on the other — a second
    // INVITE on the SAME line would be busy-rejected by the core, each
    // line rings independently.
    for (username, server) in [("alice", "sip.example.com"), ("bob", "sip.other.example")] {
        let cfg = AccountConfig {
            username: username.into(),
            server: server.into(),
            ..test_account()
        };
        let stored = persistence::StoredAccount {
            server: cfg.server.clone(),
            username: cfg.username.clone(),
            display_name: None,
            transport: Transport::Udp,
            stun_server: None,
            codecs: cfg.codecs.clone(),
            forwarding: Default::default(),
            position: None,
        };
        let id = softphone_core::AccountId::new_v4();
        persistence::save_account_at(&dir, &id, &stored, &cfg.password, &store)
            .expect("seed account");
        persistence::set_enabled(&dir, &id, true).expect("seed enable");
    }
    let journal = Arc::new(Journal::open(&temp_dir("tones-journal")));
    let (tx, ui_rx, _log, _classes, tones_rx, _alerts, handle) =
        spawn_wired(phone, dir, Box::new(store), journal.clone(), en_strings());

    let snapshot = wait_for_snapshot(&ui_rx, |s| s.accounts.len() == 2);
    let ua_of = |address: &str| {
        snapshot
            .accounts
            .iter()
            .find(|a| a.address == address)
            .unwrap_or_else(|| panic!("account {address} in snapshot"))
            .id
            .parse::<u64>()
            .expect("decimal handle")
    };
    let ua_a = ua_of("sip:alice@sip.example.com");
    let ua_b = ua_of("sip:bob@sip.other.example");

    // The outgoing call on line A, ringing at the far end: the ringback
    // alone sounds.
    let (rep_tx, rep_rx) = channel();
    tx.send(Cmd::PlaceCall {
        ua: ua_a,
        dest: "sip:carol@example.com".into(),
        reply: rep_tx,
    })
    .unwrap();
    let call = rep_rx
        .recv()
        .unwrap()
        .unwrap()
        .parse::<u64>()
        .expect("decimal call id");
    let call_id = call.to_string();
    engine.emit(softphone_core::engine::EngineEvent::CallRinging { id: call });
    wait_for_snapshot(&ui_rx, |s| {
        s.calls
            .iter()
            .any(|c| c.id == call_id && matches!(c.state, CallStateDto::Outgoing { ringing: true }))
    });
    assert_eq!(
        drain_tones(&tones_rx).last(),
        Some(&(false, true)),
        "the ringback alone still sounds"
    );

    // An incoming call arrives on line B: only the ring sounds.
    engine.emit(softphone_core::engine::EngineEvent::IncomingCall {
        ua: ua_b,
        id: 7,
        peer: "sip:600@pbx.example.com".into(),
    });
    wait_for_snapshot(&ui_rx, |s| {
        s.calls
            .iter()
            .any(|c| c.id == "7" && matches!(c.state, CallStateDto::Incoming))
            && s.calls.iter().any(|c| {
                c.id == call_id && matches!(c.state, CallStateDto::Outgoing { ringing: true })
            })
    });
    assert_eq!(
        drain_tones(&tones_rx).last(),
        Some(&(true, false)),
        "the incoming ring suppresses the ringback"
    );

    // The outgoing call is hung up: the ring alone still sounds.
    let (rep_tx, rep_rx) = channel();
    tx.send(Cmd::Hangup {
        call,
        reply: rep_tx,
    })
    .unwrap();
    rep_rx.recv().unwrap().unwrap();
    wait_for_snapshot(&ui_rx, |s| {
        !s.calls.iter().any(|c| c.id == call_id)
            && s.calls
                .iter()
                .any(|c| c.id == "7" && matches!(c.state, CallStateDto::Incoming))
    });
    assert_eq!(
        drain_tones(&tones_rx).last(),
        Some(&(true, false)),
        "the ring alone still sounds"
    );

    tx.send(Cmd::Shutdown).unwrap();
    handle.join().expect("owner loop exits");
}
