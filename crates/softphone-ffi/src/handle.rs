//! The owner-thread handle behind the C ABI and its helpers.

use super::*;

/// Persist a multi-account form under `accounts/<id>.json` and register it.
/// Password resolution matches the legacy rule: a typed password wins, else
/// the stored one for the same username is reused.
pub(crate) fn save_account_form_on_owner(
    phone: &mut Phone,
    dir: &Path,
    store: &dyn PasswordStore,
    id: &str,
    form: StoredAccountDto,
    password: Option<String>,
) -> Result<(), String> {
    let id = id_from_str(id)?;
    let previous = persistence::load_account_at(dir, &id);
    let username = form.username.trim().to_string();
    // StoredAccount carries no has_password flag; the old rule treated a
    // matching stored account as permission to reuse the stored password.
    let password = persistence::resolve_password(
        previous.as_ref().map(|s| s.username.as_str()),
        true,
        password.as_deref(),
        &username,
        store,
    )?;
    let rules_omitted = form.forwarding.is_none();
    let mut stored = dto_to_stored(form);
    stored.username = username;
    // Same reason as `save_account_on_owner`: the DTO cannot express codecs,
    // so the stored preference is carried forward instead of cleared.
    stored.codecs = previous
        .as_ref()
        .map(|s| s.codecs.clone())
        .unwrap_or_default();
    // A form that omits `forwarding` must not wipe the user's rules either;
    // an explicit object (even all-empty) means "these are the rules".
    if rules_omitted {
        if let Some(prev) = previous.as_ref() {
            stored.forwarding = prev.forwarding.clone();
        }
    }
    persistence::save_account_at(dir, &id, &stored, &password, store)?;
    if let Some(prev) = previous.as_ref() {
        // Renaming the username orphans the old credentials entry (it is
        // keyed by username); drop it now that the new one is stored.
        if prev.username != stored.username {
            let _ = store.delete(&prev.username);
        }
        // An edit that changes the AOR must not leave the old line
        // registered: `register_account` replaces only a handle whose AOR
        // matches, so without this the old AOR's UA would stay up next to
        // the new one.
        if prev.username != stored.username || prev.server != stored.server {
            if let Some(ua) = phone.find_ua(&prev.username, &prev.server) {
                let _ = phone.unregister(ua);
            }
        }
    }
    // Register if this account is enabled. `Phone::register_account` is an
    // upsert on the AOR: an unchanged save is a no-op and a same-AOR edit
    // replaces the old handle; an AOR-changing edit unregisters the old
    // line above first, so no second UA is stacked either way.
    let enabled = persistence::load_settings(dir)
        .enabled_accounts
        .contains(&id);
    if enabled {
        let config = stored.into_config(password);
        phone.register_account(config).map_err(|e| e.to_string())?;
    }
    Ok(())
}

/// Delete a multi-account entry by id, dropping file + password. Returns Ok
/// whether or not the account existed (idempotent).
pub(crate) fn delete_account_by_id(
    phone: &mut Phone,
    dir: &Path,
    store: &dyn PasswordStore,
    id: &str,
) -> Result<(), String> {
    let id = id_from_str(id)?;
    let enabled = persistence::load_settings(dir)
        .enabled_accounts
        .contains(&id);
    if enabled {
        // Unregister only this account's live handle (matched on its stored
        // credentials); every other registered line stays up.
        if let Some(stored) = persistence::load_account_at(dir, &id) {
            if let Some(ua) = phone.find_ua(&stored.username, &stored.server) {
                let _ = phone.unregister(ua);
            }
        }
        let mut settings = persistence::load_settings(dir);
        settings.enabled_accounts.retain(|x| *x != id);
        persistence::save_settings(dir, &settings)?;
    }
    persistence::delete_account_at(dir, &id, store)
}

/// Whether another enabled stored row still needs the shared AOR's live UA.
/// The engine has one UA per AOR, so disabling one of two enabled rows with
/// the same AOR must not unregister the line the sibling still needs. The
/// sibling read runs through `list_accounts`, so an unreadable sibling row
/// fails the disable before anything is persisted. Mirrors the Tauri host's
/// `enabled_aor_exists`.
fn enabled_aor_exists(
    dir: &Path,
    excluded: persistence::AccountId,
    username: &str,
    server: &str,
) -> Result<bool, String> {
    let settings = persistence::load_settings(dir);
    for (id, account) in persistence::list_accounts(dir)? {
        if id != excluded
            && settings.enabled_accounts.contains(&id)
            && account.username == username
            && account.server == server
        {
            return Ok(true);
        }
    }
    Ok(false)
}

/// Enable or disable an account. Enabling registers this account without
/// disturbing other enabled lines; disabling unregisters only this one.
pub(crate) fn set_account_enabled_on_owner(
    phone: &mut Phone,
    dir: &Path,
    store: &dyn PasswordStore,
    id: &str,
    enabled: bool,
) -> Result<(), String> {
    let id = id_from_str(id)?;
    if enabled {
        // Register first (without disturbing the other lines), then persist —
        // so settings never claim an account is enabled when registration
        // failed to start. Idempotent: skip re-registration when the account
        // is already live (find_ua matches on username + server).
        let config = persistence::get_account(dir, &id, store)
            .ok_or_else(|| "account not found".to_string())??;
        if phone.find_ua(&config.username, &config.server).is_none() {
            phone.register_account(config).map_err(|e| e.to_string())?;
        }
        persistence::set_enabled(dir, &id, true)?;
    } else {
        // Resolve the stored AOR and sibling rows before persisting, mirroring
        // the Tauri host disable: load_account_at maps read/parse failures to
        // None, and skipping that None would report a successful disable while
        // the old UA stays live and tracked.
        let stored = persistence::load_account_at(dir, &id)
            .ok_or_else(|| format!("account {id} not found or unreadable"))?;
        let shared = enabled_aor_exists(dir, id, &stored.username, &stored.server)?;
        let ua = phone.find_ua(&stored.username, &stored.server);
        persistence::set_enabled(dir, &id, false)?;
        // A retry after a partial earlier attempt sees changed=false with the
        // UA still live, so teardown must not depend on that flag; a shared
        // AOR stays up for the enabled sibling that still needs it. The AOR
        // comes from the account file, not the credential read: a disable
        // that leaves the line registered is the bug, so a failed password
        // read must not skip the unregister.
        if !shared {
            if let Some(ua) = ua {
                phone.unregister(ua).map_err(|e| e.to_string())?;
            }
        }
    }
    Ok(())
}

/// Commands the owner thread serves. Account verbs carry the engine handle
/// (`ua`), call verbs the call id — both `u64`, parsed from their decimal
/// string form at the C ABI boundary.
pub(crate) enum Cmd {
    GetSnapshot {
        reply: Sender<SnapshotDto>,
    },
    PollEvents {
        reply: Sender<Vec<EventDto>>,
    },
    Register {
        config: AccountConfig,
        reply: Sender<Result<(), String>>,
    },
    Unregister {
        ua: UAId,
        reply: Sender<Result<(), String>>,
    },
    /// Place a call from the named account; replies with the new call id.
    PlaceCall {
        ua: UAId,
        dest: String,
        reply: Sender<Result<CallId, String>>,
    },
    Answer {
        call: CallId,
        reply: Sender<Result<(), String>>,
    },
    Reject {
        call: CallId,
        reply: Sender<Result<(), String>>,
    },
    Hangup {
        call: CallId,
        reply: Sender<Result<(), String>>,
    },
    ToggleMute {
        call: CallId,
        reply: Sender<Result<(), String>>,
    },
    ToggleHold {
        call: CallId,
        reply: Sender<Result<(), String>>,
    },
    SendDtmf {
        call: CallId,
        digit: char,
        reply: Sender<Result<(), String>>,
    },
    /// Every live call, with ids and owning accounts (UI call lists).
    ListCalls {
        reply: Sender<Vec<CallDto>>,
    },
    /// Blind transfer of the named call: REFER the peer to `dest`.
    Transfer {
        call: CallId,
        dest: String,
        reply: Sender<Result<(), String>>,
    },
    /// Attended transfer: dial `dest` as a consultation while `call` holds;
    /// complete or cancel when the target has answered.
    TransferConsult {
        call: CallId,
        dest: String,
        reply: Sender<Result<(), String>>,
    },
    TransferComplete {
        call: CallId,
        reply: Sender<Result<(), String>>,
    },
    TransferCancel {
        call: CallId,
        reply: Sender<Result<(), String>>,
    },
    AudioDevices {
        reply: Sender<Vec<AudioDeviceDto>>,
    },
    SetCallAudio {
        input: Option<String>,
        output: Option<String>,
        reply: Sender<Result<(), String>>,
    },
    Recents {
        limit: usize,
        reply: Sender<Vec<RecentCallDto>>,
    },
    ClearHistory {
        reply: Sender<Result<(), String>>,
    },
    ListContacts {
        reply: Sender<Vec<ContactDto>>,
    },
    AddContact {
        name: String,
        number: String,
        favorite: bool,
        reply: Sender<Result<ContactDto, String>>,
    },
    UpdateContact {
        id: i64,
        name: String,
        number: String,
        favorite: bool,
        reply: Sender<Result<(), String>>,
    },
    DeleteContact {
        id: i64,
        reply: Sender<Result<(), String>>,
    },
    ContactName {
        peer: String,
        reply: Sender<Option<String>>,
    },
    AccountSettings {
        reply: Sender<Result<Option<AccountSettings>, String>>,
    },
    SaveAccount {
        form: AccountForm,
        reply: Sender<Result<(), String>>,
    },
    DeleteAccount {
        reply: Sender<Result<(), String>>,
    },
    ListAccounts {
        reply: Sender<Result<Vec<AccountListItemDto>, String>>,
    },
    GetAccount {
        id: String,
        reply: Sender<Result<Option<AccountListItemDto>, String>>,
    },
    SaveAccountForm {
        id: String,
        form: StoredAccountDto,
        password: Option<String>,
        reply: Sender<Result<(), String>>,
    },
    DeleteAccountById {
        id: String,
        reply: Sender<Result<(), String>>,
    },
    SetAccountEnabled {
        id: String,
        enabled: bool,
        reply: Sender<Result<(), String>>,
    },
    GetGlobalSettings {
        reply: Sender<GlobalSettingsDto>,
    },
    SetGlobalSettings {
        settings: GlobalSettingsDto,
        reply: Sender<Result<(), String>>,
    },
    Shutdown,
}

/// Handle for the owner thread + engine. Opaque across the C ABI.
pub struct PhoneHandle {
    tx: Sender<Cmd>,
    join: Mutex<Option<std::thread::JoinHandle<()>>>,
}

/// In-memory credential store for headless tests (never touches the OS
/// keychain). Same shape as the `host.rs` test double.
#[cfg(any(test, feature = "test-support"))]
#[doc(hidden)]
#[derive(Debug, Clone, Default)]
pub struct MemStore(Arc<Mutex<std::collections::HashMap<String, String>>>);

#[cfg(any(test, feature = "test-support"))]
impl PasswordStore for MemStore {
    fn save(&self, username: &str, password: &str) -> Result<(), String> {
        self.0
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .insert(username.into(), password.into());
        Ok(())
    }
    fn load(&self, username: &str) -> Result<Option<String>, String> {
        Ok(self
            .0
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .get(username)
            .cloned())
    }
    fn delete(&self, username: &str) -> Result<(), String> {
        self.0
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .remove(username);
        Ok(())
    }
}

impl PhoneHandle {
    /// Spawn with the real baresip engine against `dir` (+ OS keychain).
    /// Starts the engine, opens the DB next to `account.json`.
    pub fn spawn(dir: PathBuf) -> Result<Self, String> {
        let mut phone = Phone::new(softphone_core::phone::baresip_engine());
        phone
            .start(EngineOptions {
                af: softphone_core::engine::NetAf::Auto,
                audio: AudioMode::Native,
                ..Default::default()
            })
            .map_err(|e| format!("cannot start audio engine: {e}"))?;
        let store: Box<dyn PasswordStore> = Box::new(persistence::FilePasswordStore::new(&dir));
        // Restore from the OS keychain into the file store when the file
        // lacks the username (legacy upgrade / Keychain-backup backfill).
        // Read failure is logged and skipped — never fails spawn.
        // This must run before migration so `account.json` (the username
        // source) is still present.
        if let Some(user) = persistence::restore_password_from_keychain(
            &dir,
            &persistence::KeychainStore::default(),
        ) {
            eprintln!("[ffi] restored password for {user} from keychain into file store");
        }
        // One-time migration from the legacy single-account layout. The
        // password is already in the file store (keyed by username), so this
        // only moves the config and marks the account enabled.
        if let Some(id) = persistence::migrate_legacy_account(&dir) {
            eprintln!("[ffi] migrated legacy account.json to accounts/{id}.json");
        }
        Self::spawn_over(phone, dir, store)
    }

    /// Spawn over an injected engine + store (headless tests only).
    #[cfg(any(test, feature = "test-support"))]
    #[doc(hidden)]
    pub fn spawn_test(phone: Phone, dir: PathBuf, store: MemStore) -> Result<Self, String> {
        Self::spawn_over(phone, dir, Box::new(store))
    }

    pub(crate) fn spawn_over(
        mut phone: Phone,
        dir: PathBuf,
        store: Box<dyn PasswordStore>,
    ) -> Result<Self, String> {
        match softphone_core::db::Db::open(&dir) {
            Ok(db) => {
                if let Ok(conn) = db.lock() {
                    let _ = softphone_core::history::create_table(&conn);
                    let _ = softphone_core::contacts::create_table(&conn);
                }
                phone = phone.with_db(Arc::new(db));
            }
            Err(e) => eprintln!("[ffi] cannot open db: {e}"),
        }
        // Auto-register every enabled account (same rule as `host.rs`): the
        // core merge elects the first enabled row per AOR, and only that
        // owner registers. Errors surface per account (logged) and never
        // abort the others: a broken line must not take the healthy ones
        // down with it.
        let enabled = persistence::load_settings(&dir).enabled_accounts;
        let merged = persistence::merged_accounts(&dir, &[]).unwrap_or_default();
        for id in enabled {
            if let Some(row) = merged.iter().find(|row| row.id == id) {
                if matches!(row.presence, persistence::AccountPresence::DuplicateOf(_)) {
                    eprintln!(
                        "[ffi] enabled account {id} duplicates sip:{}@{}; the first enabled row keeps the UA",
                        row.stored.username, row.stored.server
                    );
                    continue;
                }
            }
            match persistence::get_account(&dir, &id, store.as_ref()) {
                Some(Ok(config)) => {
                    let _ = phone.register_account(config);
                }
                Some(Err(e)) => {
                    // Same surfacing as host.rs' UiEvent::Notice, minus the UI.
                    eprintln!("[ffi] cannot load enabled account {id}: {e}");
                }
                None => eprintln!("[ffi] enabled account {id} not found on disk"),
            }
        }
        let (tx, rx) = channel();
        let (ready_tx, ready_rx) = channel::<()>();
        let pending: Arc<Mutex<Vec<EventDto>>> = Arc::new(Mutex::new(Vec::new()));
        let pending2 = pending.clone();
        #[cfg(any(test, feature = "test-support"))]
        LIVE_THREADS.fetch_add(1, Ordering::Relaxed);
        let join = std::thread::spawn(move || {
            let _ = ready_tx.send(());
            Self::drain(phone, rx, pending2, dir, store);
            #[cfg(any(test, feature = "test-support"))]
            LIVE_THREADS.fetch_sub(1, Ordering::Relaxed);
        });
        ready_rx
            .recv()
            .map_err(|_| "phone thread died during startup".to_string())?;
        Ok(Self {
            tx,
            join: Mutex::new(Some(join)),
        })
    }

    /// Drive commands + polls until `Shutdown`. Polled events accumulate in
    /// `pending` in order; `PollEvents` drains them. `dir`/`store` live here
    /// so account file + keychain I/O is serialized on the owner thread, not
    /// racy foreign threads.
    pub(crate) fn drain(
        mut phone: Phone,
        rx: Receiver<Cmd>,
        pending: Arc<Mutex<Vec<EventDto>>>,
        dir: PathBuf,
        store: Box<dyn PasswordStore>,
    ) {
        loop {
            let mut shutting_down = false;
            // Wait for the first command up to one poll tick, then take
            // whatever else is queued. Sleeping the whole `POLL_SLEEP`
            // *before* looking at the queue is what made every `ask()`
            // round-trip cost up to 200 ms; a UI calling
            // `snapshot()`/`poll_events()` from its main loop starved on
            // that and never drew a frame (window created, never mapped on
            // Wayland — the app looked like it had not started).
            let first = match rx.recv_timeout(POLL_SLEEP) {
                Ok(cmd) => Some(cmd),
                Err(RecvTimeoutError::Timeout) => None,
                Err(RecvTimeoutError::Disconnected) => {
                    // Handle dropped without `Shutdown`: keep the old tick
                    // instead of spinning on a dead channel.
                    std::thread::sleep(POLL_SLEEP);
                    None
                }
            };
            for cmd in first.into_iter().chain(rx.try_iter()) {
                match cmd {
                    Cmd::GetSnapshot { reply } => {
                        let _ = reply.send(snapshot_dto(&phone.snapshot()));
                    }
                    Cmd::PollEvents { reply } => {
                        let _ = reply.send(std::mem::take(
                            &mut *pending.lock().unwrap_or_else(|e| e.into_inner()),
                        ));
                    }
                    Cmd::Register { config, reply } => {
                        let r = phone
                            .register_account(config)
                            .map(|_| ())
                            .map_err(|e| e.to_string());
                        let _ = reply.send(r);
                    }
                    Cmd::Unregister { ua, reply } => {
                        let r = phone.unregister(ua).map_err(|e| e.to_string());
                        let _ = reply.send(r);
                    }
                    Cmd::PlaceCall { ua, dest, reply } => {
                        let r = phone.place_call(ua, dest).map_err(|e| e.to_string());
                        let _ = reply.send(r);
                    }
                    Cmd::Answer { call, reply } => {
                        let r = phone.answer(call).map_err(|e| e.to_string());
                        let _ = reply.send(r);
                    }
                    Cmd::Reject { call, reply } => {
                        let r = phone.reject(call).map_err(|e| e.to_string());
                        let _ = reply.send(r);
                    }
                    Cmd::Hangup { call, reply } => {
                        let r = phone.hangup(call).map_err(|e| e.to_string());
                        let _ = reply.send(r);
                    }
                    Cmd::ToggleMute { call, reply } => {
                        let r = phone.toggle_mute(call).map_err(|e| e.to_string());
                        let _ = reply.send(r);
                    }
                    Cmd::ToggleHold { call, reply } => {
                        let r = phone.toggle_hold(call).map_err(|e| e.to_string());
                        let _ = reply.send(r);
                    }
                    Cmd::SendDtmf { call, digit, reply } => {
                        let r = phone.send_dtmf(call, digit).map_err(|e| e.to_string());
                        let _ = reply.send(r);
                    }
                    Cmd::ListCalls { reply } => {
                        let _ = reply.send(phone.snapshot().calls.iter().map(call_dto).collect());
                    }
                    Cmd::Transfer { call, dest, reply } => {
                        let r = phone.transfer(call, dest).map_err(|e| e.to_string());
                        let _ = reply.send(r);
                    }
                    Cmd::TransferConsult { call, dest, reply } => {
                        let r = phone
                            .transfer_consult(call, dest)
                            .map_err(|e| e.to_string());
                        let _ = reply.send(r);
                    }
                    Cmd::TransferComplete { call, reply } => {
                        let r = phone.transfer_complete(call).map_err(|e| e.to_string());
                        let _ = reply.send(r);
                    }
                    Cmd::TransferCancel { call, reply } => {
                        let r = phone.transfer_cancel(call).map_err(|e| e.to_string());
                        let _ = reply.send(r);
                    }
                    Cmd::AudioDevices { reply } => {
                        let devs = phone
                            .audio_devices()
                            .iter()
                            .map(|d| AudioDeviceDto {
                                name: d.name.clone(),
                                has_input: d.has_input,
                                has_output: d.has_output,
                                is_default_input: d.is_default_input,
                                is_default_output: d.is_default_output,
                            })
                            .collect();
                        let _ = reply.send(devs);
                    }
                    Cmd::SetCallAudio {
                        input,
                        output,
                        reply,
                    } => {
                        let r = phone
                            .set_call_audio(input.as_deref(), output.as_deref())
                            .map_err(|e| e.to_string());
                        let _ = reply.send(r);
                    }
                    Cmd::Recents { limit, reply } => {
                        let rows = phone
                            .recent_calls(limit)
                            .iter()
                            .map(|r| RecentCallDto {
                                id: r.id,
                                peer: r.peer.clone(),
                                direction: match r.direction {
                                    softphone_core::history::Direction::Outgoing => {
                                        "outgoing".into()
                                    }
                                    softphone_core::history::Direction::Incoming => {
                                        "incoming".into()
                                    }
                                    softphone_core::history::Direction::Missed => "missed".into(),
                                },
                                started_at: r.started_at.clone(),
                                duration_secs: r.duration_secs,
                                contact_name: r.contact_name.clone(),
                                account_address: r.account_address.clone(),
                                failure_class: r.failure_class.clone(),
                                failure_code: r.failure_code,
                                failure_reason: r.failure_reason.clone(),
                            })
                            .collect();
                        let _ = reply.send(rows);
                    }
                    Cmd::ClearHistory { reply } => {
                        let _ = reply.send(phone.clear_history());
                    }
                    Cmd::ListContacts { reply } => {
                        let rows = phone
                            .list_contacts()
                            .iter()
                            .map(|c| ContactDto {
                                id: c.id,
                                name: c.name.clone(),
                                number: c.number.clone(),
                                favorite: c.favorite,
                            })
                            .collect();
                        let _ = reply.send(rows);
                    }
                    Cmd::AddContact {
                        name,
                        number,
                        favorite,
                        reply,
                    } => {
                        let r = phone
                            .add_contact(&name, &number, favorite)
                            .map(|c| ContactDto {
                                id: c.id,
                                name: c.name,
                                number: c.number,
                                favorite: c.favorite,
                            });
                        let _ = reply.send(r);
                    }
                    Cmd::UpdateContact {
                        id,
                        name,
                        number,
                        favorite,
                        reply,
                    } => {
                        let r = phone.update_contact(id, &name, &number, favorite);
                        let _ = reply.send(r);
                    }
                    Cmd::DeleteContact { id, reply } => {
                        let r = phone.delete_contact(id);
                        let _ = reply.send(r);
                    }
                    Cmd::ContactName { peer, reply } => {
                        let _ = reply.send(phone.contact_name(&peer));
                    }
                    Cmd::AccountSettings { reply } => {
                        let r = persistence::load_draft(&dir, store.as_ref())
                            .transpose()
                            .map(|o| o.map(|d| AccountSettings::from(&d)));
                        let _ = reply.send(r);
                    }
                    Cmd::SaveAccount { form, reply } => {
                        let r = persistence::save_account_on_owner(
                            &mut phone,
                            &dir,
                            store.as_ref(),
                            form,
                        )
                        .map_err(|e| e.to_string());
                        let _ = reply.send(r);
                    }
                    Cmd::DeleteAccount { reply } => {
                        // Legacy single-account path: tear down only that
                        // line's handle; accounts/<id>.json lines stay live.
                        // The AOR comes from the account file, not the
                        // credential read: a delete that leaves the line
                        // registered is the bug, so a failed password read
                        // must not skip the unregister.
                        if let Some(stored) = persistence::load_account_file(&dir) {
                            if let Some(ua) = phone.find_ua(&stored.username, &stored.server) {
                                let _ = phone.unregister(ua);
                            }
                        }
                        let r = persistence::delete_account(&dir, store.as_ref());
                        let _ = reply.send(r);
                    }
                    Cmd::ListAccounts { reply } => {
                        let snapshot = phone.snapshot();
                        let r = persistence::merged_accounts(&dir, &snapshot.accounts)
                            .map(|rows| rows.iter().map(merged_to_dto).collect());
                        let _ = reply.send(r);
                    }
                    Cmd::GetAccount { id, reply } => {
                        let r = id_from_str(&id).and_then(|id| {
                            let snapshot = phone.snapshot();
                            persistence::merged_accounts(&dir, &snapshot.accounts)
                                .map(|rows| rows.iter().find(|row| row.id == id).map(merged_to_dto))
                        });
                        let _ = reply.send(r);
                    }
                    Cmd::SaveAccountForm {
                        id,
                        form,
                        password,
                        reply,
                    } => {
                        let r = save_account_form_on_owner(
                            &mut phone,
                            &dir,
                            store.as_ref(),
                            &id,
                            form,
                            password,
                        );
                        let _ = reply.send(r);
                    }
                    Cmd::DeleteAccountById { id, reply } => {
                        let r = delete_account_by_id(&mut phone, &dir, store.as_ref(), &id);
                        let _ = reply.send(r);
                    }
                    Cmd::SetAccountEnabled { id, enabled, reply } => {
                        let r = set_account_enabled_on_owner(
                            &mut phone,
                            &dir,
                            store.as_ref(),
                            &id,
                            enabled,
                        );
                        let _ = reply.send(r);
                    }
                    Cmd::GetGlobalSettings { reply } => {
                        let s = persistence::load_settings(&dir);
                        let _ = reply.send(GlobalSettingsDto {
                            enabled_accounts: s
                                .enabled_accounts
                                .iter()
                                .map(|i| i.to_string())
                                .collect(),
                            stun_server: s.stun_server,
                        });
                    }
                    Cmd::SetGlobalSettings { settings, reply } => {
                        let r = settings
                            .enabled_accounts
                            .iter()
                            .map(|id| {
                                persistence::AccountId::parse_str(id)
                                    .map_err(|e| format!("bad enabled_accounts id {id:?}: {e}"))
                            })
                            .collect::<Result<Vec<_>, String>>()
                            .and_then(|enabled_accounts| {
                                let s = persistence::GlobalSettings {
                                    enabled_accounts,
                                    stun_server: settings.stun_server,
                                };
                                persistence::save_settings(&dir, &s)
                            });
                        let _ = reply.send(r);
                    }
                    Cmd::Shutdown => {
                        shutting_down = true;
                        break;
                    }
                }
            }
            if shutting_down {
                break;
            }
            let evs: Vec<EventDto> = phone.poll().into_iter().map(event_of).collect();
            if !evs.is_empty() {
                let mut p = pending.lock().unwrap_or_else(|e| e.into_inner());
                p.extend(evs);
                // Slow/wedged consumer: drop oldest beyond the cap; the
                // consumer recovers current state via `snapshot()`.
                let overflow = p.len().saturating_sub(MAX_PENDING_EVENTS);
                p.drain(..overflow);
            }
            // The cadence comes from the `recv_timeout` wait above: the
            // engine is polled every `POLL_SLEEP` while idle, and right
            // after any command burst.
        }
        for ua in phone.account_ids() {
            let _ = phone.unregister(ua);
        }
        let _ = phone.poll();
        phone.stop();
    }

    pub(crate) fn roundtrip<T>(
        &self,
        make: impl FnOnce(Sender<Result<T, String>>) -> Cmd,
    ) -> Result<T, String> {
        let (tx, rx) = channel();
        self.tx
            .send(make(tx))
            .map_err(|_| "phone is shut down".to_string())?;
        rx.recv().map_err(|_| "phone thread died".to_string())?
    }

    pub(crate) fn ask<T>(&self, make: impl FnOnce(Sender<T>) -> Cmd) -> Result<T, String> {
        let (tx, rx) = channel();
        self.tx
            .send(make(tx))
            .map_err(|_| "phone is shut down".to_string())?;
        rx.recv().map_err(|_| "phone thread died".to_string())
    }

    // Safe-Rust surface consumed by the C ABI below + tests. Ids are the
    // engine's own `u64` handles here; the C ABI takes them as decimal
    // strings and parses at the boundary.

    pub fn snapshot(&self) -> Result<SnapshotDto, String> {
        self.ask(|reply| Cmd::GetSnapshot { reply })
    }

    pub fn poll_events(&self) -> Result<Vec<EventDto>, String> {
        self.ask(|reply| Cmd::PollEvents { reply })
    }

    pub fn register(&self, config: AccountConfig) -> Result<(), String> {
        self.roundtrip(|reply| Cmd::Register { config, reply })
    }

    pub fn unregister(&self, ua: &str) -> Result<(), String> {
        let ua = parse_ua(ua)?;
        self.roundtrip(|reply| Cmd::Unregister { ua, reply })
    }

    pub fn place_call(&self, ua: &str, dest: &str) -> Result<CallId, String> {
        let ua = parse_ua(ua)?;
        self.roundtrip(|reply| Cmd::PlaceCall {
            ua,
            dest: dest.into(),
            reply,
        })
    }

    pub fn answer(&self, call: &str) -> Result<(), String> {
        let call = parse_call(call)?;
        self.roundtrip(|reply| Cmd::Answer { call, reply })
    }

    pub fn reject(&self, call: &str) -> Result<(), String> {
        let call = parse_call(call)?;
        self.roundtrip(|reply| Cmd::Reject { call, reply })
    }

    pub fn hangup(&self, call: &str) -> Result<(), String> {
        let call = parse_call(call)?;
        self.roundtrip(|reply| Cmd::Hangup { call, reply })
    }

    pub fn toggle_mute(&self, call: &str) -> Result<(), String> {
        let call = parse_call(call)?;
        self.roundtrip(|reply| Cmd::ToggleMute { call, reply })
    }

    pub fn toggle_hold(&self, call: &str) -> Result<(), String> {
        let call = parse_call(call)?;
        self.roundtrip(|reply| Cmd::ToggleHold { call, reply })
    }

    pub fn send_dtmf(&self, call: &str, digit: char) -> Result<(), String> {
        let call = parse_call(call)?;
        self.roundtrip(|reply| Cmd::SendDtmf { call, digit, reply })
    }

    pub fn list_calls(&self) -> Result<Vec<CallDto>, String> {
        self.ask(|reply| Cmd::ListCalls { reply })
    }

    pub fn transfer(&self, call: &str, dest: &str) -> Result<(), String> {
        let call = parse_call(call)?;
        self.roundtrip(|reply| Cmd::Transfer {
            call,
            dest: dest.into(),
            reply,
        })
    }

    pub fn transfer_consult(&self, call: &str, dest: &str) -> Result<(), String> {
        let call = parse_call(call)?;
        self.roundtrip(|reply| Cmd::TransferConsult {
            call,
            dest: dest.into(),
            reply,
        })
    }

    pub fn transfer_complete(&self, call: &str) -> Result<(), String> {
        let call = parse_call(call)?;
        self.roundtrip(|reply| Cmd::TransferComplete { call, reply })
    }

    pub fn transfer_cancel(&self, call: &str) -> Result<(), String> {
        let call = parse_call(call)?;
        self.roundtrip(|reply| Cmd::TransferCancel { call, reply })
    }

    pub fn account_settings(&self) -> Result<Option<AccountSettings>, String> {
        self.roundtrip(|reply| Cmd::AccountSettings { reply })
    }

    pub fn save_account(&self, form: AccountForm) -> Result<(), String> {
        self.roundtrip(|reply| Cmd::SaveAccount { form, reply })
    }

    pub fn delete_account(&self) -> Result<(), String> {
        self.roundtrip(|reply| Cmd::DeleteAccount { reply })
    }

    pub fn list_accounts(&self) -> Result<Vec<AccountListItemDto>, String> {
        self.roundtrip(|reply| Cmd::ListAccounts { reply })
    }

    pub fn get_account(&self, id: &str) -> Result<Option<AccountListItemDto>, String> {
        self.roundtrip(|reply| Cmd::GetAccount {
            id: id.into(),
            reply,
        })
    }

    pub fn save_account_form(
        &self,
        id: &str,
        form: StoredAccountDto,
        password: Option<String>,
    ) -> Result<(), String> {
        self.roundtrip(|reply| Cmd::SaveAccountForm {
            id: id.into(),
            form,
            password,
            reply,
        })
    }

    pub fn delete_account_by_id(&self, id: &str) -> Result<(), String> {
        self.roundtrip(|reply| Cmd::DeleteAccountById {
            id: id.into(),
            reply,
        })
    }

    pub fn set_account_enabled(&self, id: &str, enabled: bool) -> Result<(), String> {
        self.roundtrip(|reply| Cmd::SetAccountEnabled {
            id: id.into(),
            enabled,
            reply,
        })
    }

    pub fn get_global_settings(&self) -> Result<GlobalSettingsDto, String> {
        self.ask(|reply| Cmd::GetGlobalSettings { reply })
    }

    pub fn set_global_settings(&self, settings: GlobalSettingsDto) -> Result<(), String> {
        self.roundtrip(|reply| Cmd::SetGlobalSettings { settings, reply })
    }

    pub fn recent_calls(&self, limit: usize) -> Result<Vec<RecentCallDto>, String> {
        self.ask(|reply| Cmd::Recents { limit, reply })
    }

    pub fn clear_history(&self) -> Result<(), String> {
        self.roundtrip(|reply| Cmd::ClearHistory { reply })
    }

    pub fn list_contacts(&self) -> Result<Vec<ContactDto>, String> {
        self.ask(|reply| Cmd::ListContacts { reply })
    }

    pub fn add_contact(
        &self,
        name: &str,
        number: &str,
        favorite: bool,
    ) -> Result<ContactDto, String> {
        self.roundtrip(|reply| Cmd::AddContact {
            name: name.into(),
            number: number.into(),
            favorite,
            reply,
        })
    }

    pub fn update_contact(
        &self,
        id: i64,
        name: &str,
        number: &str,
        favorite: bool,
    ) -> Result<(), String> {
        self.roundtrip(|reply| Cmd::UpdateContact {
            id,
            name: name.into(),
            number: number.into(),
            favorite,
            reply,
        })
    }

    pub fn delete_contact(&self, id: i64) -> Result<(), String> {
        self.roundtrip(|reply| Cmd::DeleteContact { id, reply })
    }

    pub fn contact_name(&self, peer: &str) -> Result<Option<String>, String> {
        self.ask(|reply| Cmd::ContactName {
            peer: peer.into(),
            reply,
        })
    }

    pub fn audio_devices(&self) -> Result<Vec<AudioDeviceDto>, String> {
        self.ask(|reply| Cmd::AudioDevices { reply })
    }

    pub fn set_call_audio(&self, input: Option<&str>, output: Option<&str>) -> Result<(), String> {
        self.roundtrip(|reply| Cmd::SetCallAudio {
            input: input.map(str::to_string),
            output: output.map(str::to_string),
            reply,
        })
    }

    /// Ask the owner thread to unregister and stop, then join it.
    pub fn shutdown(&self) {
        let _ = self.tx.send(Cmd::Shutdown);
        if let Some(join) = self.join.lock().unwrap_or_else(|e| e.into_inner()).take() {
            let _ = join.join();
        }
    }
}

// C ABI: opaque handle + JSON strings. `softphone_create` returns an owned
// handle (destroy with `softphone_destroy`); every returned `*mut c_char`
// is owned by the caller (free with `softphone_free_string`). Null in or
// null out = error; the JSON envelope is `{ok: …}` or `{error: …}`.

/// Opaque phone handle (never dereferenced from Swift).
pub struct PhoneHandleOut {
    _private: [u8; 0],
}

/// Owned raw C string from a Rust string; null only if the bytes contain an
/// interior NUL (impossible for serde_json output, which escapes control
/// characters — null therefore means "serialization failed").
pub(crate) fn c_string(s: String) -> *mut c_char {
    match CString::new(s) {
        Ok(s) => s.into_raw(),
        Err(_) => std::ptr::null_mut(),
    }
}

/// Serialize `Result<T, String>` into the `{ok}/{error}` JSON envelope.
pub(crate) fn envelope_json<T: Serialize>(r: Result<T, String>) -> String {
    #[derive(Serialize)]
    #[serde(rename_all = "camelCase")]
    struct Ok<T> {
        ok: T,
    }
    #[derive(Serialize)]
    #[serde(rename_all = "camelCase")]
    struct Err {
        error: String,
    }
    match r {
        Ok(v) => serde_json::to_string(&Ok { ok: v }).unwrap_or_else(|_| "null".into()),
        Err(error) => serde_json::to_string(&Err { error }).unwrap_or_else(|_| "null".into()),
    }
}

pub(crate) fn result_json<T: Serialize>(r: Result<T, String>) -> *mut c_char {
    c_string(envelope_json(r))
}

// Last `softphone_create` failure reason on this thread, for Swift to
// surface ("no audio device" vs "bad config dir") since create returns
// only a nullable handle.
thread_local! {
    pub(crate) static LAST_ERROR: std::cell::RefCell<Option<CString>> = const { std::cell::RefCell::new(None) };
}

pub(crate) fn set_last_error(msg: String) {
    LAST_ERROR.with(|e| *e.borrow_mut() = CString::new(msg).ok());
}

/// Best-effort message out of a caught panic payload.
pub(crate) fn panic_message(payload: Box<dyn std::any::Any + Send>) -> String {
    if let Some(s) = payload.downcast_ref::<&str>() {
        (*s).to_string()
    } else if let Some(s) = payload.downcast_ref::<String>() {
        s.clone()
    } else {
        "unknown panic".to_string()
    }
}

/// Deref a handle the C side passes. Null is rejected before the cast, so no
/// reference is ever built from a null pointer, and this stays the crate's
/// only pointer-to-reference conversion.
pub(crate) fn handle_ref<'a>(handle: *const PhoneHandleOut) -> Option<&'a PhoneHandle> {
    if handle.is_null() {
        return None;
    }
    Some(unsafe { &*(handle as *const PhoneHandle) })
}

pub(crate) fn with_handle(
    handle: *const PhoneHandleOut,
    f: impl FnOnce(&PhoneHandle) -> String,
) -> *mut c_char {
    let Some(h) = handle_ref(handle) else {
        return result_json::<()>(Err("null handle".into()));
    };
    c_string(f(h))
}

pub(crate) fn c_str(ptr: *const c_char) -> Result<String, String> {
    if ptr.is_null() {
        return Err("null argument".into());
    }
    unsafe { CStr::from_ptr(ptr) }
        .to_str()
        .map(str::to_string)
        .map_err(|_| "argument is not valid UTF-8".to_string())
}

/// Parse an engine account handle from its decimal-string form.
pub(crate) fn parse_ua(s: &str) -> Result<UAId, String> {
    s.parse::<UAId>()
        .map_err(|e| format!("bad account id {s:?}: {e}"))
}

/// Parse a call token from its decimal-string form.
pub(crate) fn parse_call(s: &str) -> Result<CallId, String> {
    s.parse::<CallId>()
        .map_err(|e| format!("bad call id {s:?}: {e}"))
}

/// Audio-free engine for exercising the C ABI without hardware (headless
/// CI, Swift binding smoke checks). `add_account` scripts a `Registering`
/// event so the snapshot stream moves; everything else is a no-op. NOT for
/// production.
#[cfg(any(test, feature = "test-support"))]
#[doc(hidden)]
#[derive(Debug, Default)]
pub struct NullEngine {
    events: Mutex<Vec<softphone_core::engine::EngineEvent>>,
    next_ua: std::cell::Cell<UAId>,
}

#[cfg(any(test, feature = "test-support"))]
impl softphone_core::engine::Engine for NullEngine {
    fn start(&mut self, _o: EngineOptions) -> Result<(), softphone_core::engine::EngineError> {
        Ok(())
    }
    fn stop(&mut self) {}
    fn add_account(&self, _c: &AccountConfig) -> Result<UAId, softphone_core::engine::EngineError> {
        // Dense ids from 1, like the real engine and the core fake.
        let id = self.next_ua.get() + 1;
        self.next_ua.set(id);
        self.events
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .push(softphone_core::engine::EngineEvent::Registering(id));
        Ok(id)
    }
    fn remove_account(&self, _id: UAId) -> Result<(), softphone_core::engine::EngineError> {
        Ok(())
    }
    fn register_account(
        &self,
        id: UAId,
        _c: &AccountConfig,
    ) -> Result<softphone_core::engine::RegisterOutcome, softphone_core::engine::EngineError> {
        self.events
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .push(softphone_core::engine::EngineEvent::Registering(id));
        Ok(softphone_core::engine::RegisterOutcome::AlreadyRegistering)
    }
    fn place_call(
        &self,
        _id: UAId,
        _d: &str,
    ) -> Result<CallId, softphone_core::engine::EngineError> {
        Ok(0)
    }
    fn answer(&self, _call: CallId) -> Result<(), softphone_core::engine::EngineError> {
        Ok(())
    }
    fn hangup(&self, _call: CallId) -> Result<(), softphone_core::engine::EngineError> {
        Ok(())
    }
    fn set_mute(&self, _call: CallId, _m: bool) -> Result<(), softphone_core::engine::EngineError> {
        Ok(())
    }
    fn set_hold(&self, _call: CallId, _h: bool) -> Result<(), softphone_core::engine::EngineError> {
        Ok(())
    }
    fn send_dtmf(
        &self,
        _call: CallId,
        _d: char,
    ) -> Result<(), softphone_core::engine::EngineError> {
        Ok(())
    }
    fn audio_devices(&self) -> Vec<softphone_core::engine::AudioDevice> {
        Vec::new()
    }
    fn set_call_audio(
        &self,
        _i: Option<&str>,
        _o: Option<&str>,
    ) -> Result<(), softphone_core::engine::EngineError> {
        Ok(())
    }
    fn poll_events(&self) -> Vec<softphone_core::engine::EngineEvent> {
        std::mem::take(&mut *self.events.lock().unwrap_or_else(|e| e.into_inner()))
    }
    fn divert(
        &self,
        _call: CallId,
        _target: &str,
    ) -> Result<(), softphone_core::engine::EngineError> {
        Ok(())
    }
    fn reject_busy(&self, _call: CallId) -> Result<(), softphone_core::engine::EngineError> {
        Ok(())
    }
    fn transfer(
        &self,
        _call: CallId,
        _target: &str,
    ) -> Result<(), softphone_core::engine::EngineError> {
        Ok(())
    }
    fn transfer_complete(
        &self,
        _call: CallId,
        _source: CallId,
    ) -> Result<(), softphone_core::engine::EngineError> {
        Ok(())
    }
    fn transfer_cancel(&self, _call: CallId) -> Result<(), softphone_core::engine::EngineError> {
        Ok(())
    }
}
