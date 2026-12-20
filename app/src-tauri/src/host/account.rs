//! Account operations that touch credentials. They run on the phone owner
//! thread, so the credential read-modify-write is serialized with every other
//! account op (shell-transport spec), not raced on the command thread.

use std::path::Path;

use softphone_core::persistence::{self, AccountId, AccountPresence, PasswordStore, StoredAccount};
use softphone_core::phone::Phone;

use crate::model::{AccountDto, AccountListItemDto, UiError};

use super::AccountForm;

/// The shell's transport mapping, in the same words production uses for
/// [`persistence::SaveError::Transport`] in [`save_account_on_owner`] below
/// — kept for the test that pins this shell's code against a raw transport
/// string; the parse itself is the core's one copy.
#[cfg(test)]
pub(crate) fn transport_from(s: &str) -> Result<softphone_core::config::Transport, UiError> {
    persistence::transport_from(s).map_err(|e| UiError::new("error.unknownTransport", e))
}

fn account_id(raw: &str) -> Result<AccountId, UiError> {
    raw.parse().map_err(|e| {
        UiError::new(
            "error.accountUnreadable",
            format!("invalid account id `{raw}`: {e}"),
        )
    })
}

fn phone_error(e: impl ToString) -> UiError {
    UiError::passthrough(e.to_string())
}

/// Whether another enabled stored row still needs the shared AOR's live UA.
/// The engine has one UA per AOR, so duplicate rows must not unregister it
/// out from under the line that remains enabled. Asked over the core's
/// merged rows: enabled-ness (`Tracked`/`DuplicateOf` presence) and the
/// owner election are the merge's, decided in exactly one place — this
/// only asks whether any row other than `excluded` is enabled for the AOR.
/// (Call sites ask at differing moments — before/after the enabled-set or
/// stored-row change — so the AOR match stays on the merged stored row
/// rather than on a presence link to `excluded`, which those moments move.)
fn enabled_aor_exists(
    dir: &Path,
    excluded: AccountId,
    username: &str,
    server: &str,
) -> Result<bool, UiError> {
    let rows = persistence::merged_accounts(dir, &[]).map_err(UiError::from)?;
    Ok(rows.iter().any(|row| {
        row.id != excluded
            && row.enabled()
            && row.stored.username == username
            && row.stored.server == server
    }))
}

/// Refuse an operation that would hand the owning row's live UA to a later
/// enabled duplicate. The core merge elects the owner (first enabled row
/// for the AOR); consolidating the later rows first is always safe, so only
/// a tracked owner with a `DuplicateOf` sibling is refused.
fn ensure_no_later_enabled_duplicate(
    dir: &Path,
    id: AccountId,
    account: &StoredAccount,
) -> Result<(), UiError> {
    let rows = persistence::merged_accounts(dir, &[]).map_err(UiError::from)?;
    let is_owner = rows
        .iter()
        .any(|row| row.id == id && matches!(row.presence, AccountPresence::Tracked { .. }));
    if is_owner
        && rows
            .iter()
            .any(|row| row.id != id && row.presence == AccountPresence::DuplicateOf(id))
    {
        return Err(UiError::new(
            "error.accountDuplicate",
            format!(
                "account {id} owns sip:{}@{}; disable or remove the later duplicate first",
                account.username, account.server
            ),
        ));
    }
    Ok(())
}

/// Whether any stored row still needs the credential keyed by `username`.
fn username_in_use(dir: &Path, username: &str) -> Result<bool, UiError> {
    Ok(persistence::list_accounts(dir)
        .map_err(UiError::from)?
        .iter()
        .any(|(_, account)| account.username == username))
}

/// Roll back a create whose registration or enabled-set write failed. The
/// retry must still see `previous == None`; otherwise it would mistake the
/// partial row for a deliberately disabled account and report success without
/// registering it.
fn rollback_new_account(
    phone: &mut Phone,
    dir: &Path,
    store: &dyn PasswordStore,
    id: AccountId,
    account: &StoredAccount,
) {
    let shared = enabled_aor_exists(dir, id, &account.username, &account.server).unwrap_or(true);
    if !shared {
        if let Some(ua) = phone.find_ua(&account.username, &account.server) {
            let _ = phone.unregister(ua);
        }
    }
    if let Err(e) = persistence::delete_account_at(dir, &id, store) {
        eprintln!("[account] cannot roll back new account {id}: {e}");
    }
}

/// Every stored account, including disabled lines, with its current engine
/// state. The core merge (`persistence::merged_accounts`) elects the first
/// enabled row in enabled-set order as each AOR's owner; later duplicates
/// report `failed/duplicate` and never borrow that handle. The persisted
/// UUID remains the identity used by every mutation.
pub(crate) fn list_accounts_on_owner(
    phone: &Phone,
    dir: &Path,
    store: &dyn PasswordStore,
) -> Result<Vec<AccountListItemDto>, UiError> {
    let snapshot = phone.snapshot();
    let merged = persistence::merged_accounts(dir, &snapshot.accounts).map_err(UiError::from)?;
    let mut rows = Vec::with_capacity(merged.len());
    for row in merged {
        let account = &row.stored;
        // Disabled rows and later enabled duplicates never borrow the live UA
        // of the row that owns this AOR — the merge already withheld it.
        let (state, ua) = match &row.presence {
            AccountPresence::Disabled => (AccountDto::Unregistered, None),
            AccountPresence::DuplicateOf(_) => (AccountDto::Failed { code: "duplicate" }, None),
            AccountPresence::Tracked { handle, state } => {
                (AccountDto::from(*state), handle.map(|ua| ua.to_string()))
            }
        };
        let has_password = store
            .load(&account.username)
            .map_err(UiError::from)?
            .is_some();
        rows.push(AccountListItemDto {
            id: row.id.to_string(),
            server: account.server.clone(),
            username: account.username.clone(),
            display_name: account.display_name.clone(),
            transport: persistence::transport_name(account.transport).to_string(),
            stun_server: account.stun_server.clone(),
            codecs: account.codecs.clone(),
            has_password,
            forwarding: account.forwarding.clone(),
            position: account.position,
            enabled: row.enabled(),
            address: row.address(),
            state,
            ua,
        });
    }
    Ok(rows)
}

/// Persist + register an account under its stable UUID. `None` creates a new
/// enabled account; an existing id keeps its enabled state and display order.
/// No path writes the legacy single-account `account.json` anymore.
pub(crate) fn save_account_on_owner(
    phone: &mut Phone,
    dir: &Path,
    store: &dyn PasswordStore,
    id: Option<&str>,
    form: AccountForm,
) -> Result<String, UiError> {
    let id = match id {
        Some(raw) => account_id(raw)?,
        None => AccountId::new_v4(),
    };
    let previous = persistence::load_account_at(dir, &id);
    let creating = previous.is_none();
    let enabled = previous.as_ref().map_or(true, |_| {
        persistence::load_settings(dir)
            .enabled_accounts
            .contains(&id)
    });
    let AccountForm {
        server,
        username,
        display_name,
        transport,
        stun_server,
        codecs,
        password,
        forwarding,
    } = form;
    let username = username.trim().to_string();
    let password = persistence::resolve_password(
        previous.as_ref().map(|p| p.username.as_str()),
        previous.is_some(),
        password.as_deref(),
        &username,
        store,
    )
    .map_err(|e| UiError::new("error.password", e))?;
    let stored = StoredAccount {
        server: server.trim().to_string(),
        username,
        display_name: persistence::trim_opt(display_name),
        transport: persistence::transport_from(&transport)
            .map_err(|e| UiError::new("error.unknownTransport", e))?,
        stun_server: persistence::trim_opt(stun_server),
        codecs: codecs.unwrap_or_else(|| {
            previous
                .as_ref()
                .map(|p| p.codecs.clone())
                .unwrap_or_default()
        }),
        position: previous.as_ref().and_then(|p| p.position),
        forwarding: forwarding.unwrap_or_else(|| {
            previous
                .as_ref()
                .map(|p| p.forwarding.clone())
                .unwrap_or_default()
        }),
    };
    if enabled {
        if let Some(previous) = previous.as_ref() {
            if previous.username != stored.username || previous.server != stored.server {
                ensure_no_later_enabled_duplicate(dir, id, previous)?;
            }
        }
    }
    if let Some(conflict) =
        persistence::aor_conflict(dir, Some(&id), &stored).map_err(UiError::from)?
    {
        return Err(UiError::new("error.accountDuplicate", conflict));
    }
    if let Some(conflict) =
        persistence::credential_conflict(dir, Some(&id), &stored).map_err(UiError::from)?
    {
        return Err(UiError::new("error.accountCredentialConflict", conflict));
    }
    let config = stored.clone().into_config(password);
    config
        .validate()
        .map_err(|e| UiError::new("error.accountRefused", e.to_string()))?;
    if let Err(e) = persistence::save_account_at(dir, &id, &stored, &config.password, store) {
        if creating {
            rollback_new_account(phone, dir, store, id, &stored);
        }
        return Err(UiError::from(e));
    }
    if let Some(previous) = previous.as_ref() {
        if previous.username != stored.username && !username_in_use(dir, &previous.username)? {
            let _ = store.delete(&previous.username);
        }
    }

    if enabled {
        // Changing the AOR means the old upsert key is gone too; remove that
        // old UA explicitly before registering the new address.
        if let Some(previous) = previous.as_ref() {
            if previous.username != stored.username || previous.server != stored.server {
                let shared = enabled_aor_exists(dir, id, &previous.username, &previous.server)?;
                if !shared {
                    if let Some(ua) = phone.find_ua(&previous.username, &previous.server) {
                        phone.unregister(ua).map_err(phone_error)?;
                    }
                }
            }
        }
        if let Err(e) = phone.register_account(config) {
            if creating {
                rollback_new_account(phone, dir, store, id, &stored);
            }
            return Err(phone_error(e));
        }
        if let Err(e) = persistence::set_enabled(dir, &id, true) {
            if creating {
                rollback_new_account(phone, dir, store, id, &stored);
            }
            return Err(UiError::from(e));
        }
    }
    Ok(id.to_string())
}

/// Unregister and delete one stored account by UUID, leaving every other
/// line and its enabled state untouched.
pub(crate) fn delete_account_on_owner(
    phone: &mut Phone,
    dir: &Path,
    store: &dyn PasswordStore,
    id: &str,
) -> Result<(), UiError> {
    let id = account_id(id)?;
    let previous = persistence::load_account_at(dir, &id);
    let mut settings = persistence::load_settings(dir);
    if settings.enabled_accounts.contains(&id) {
        if let Some(account) = previous.as_ref() {
            ensure_no_later_enabled_duplicate(dir, id, account)?;
        }
    }
    let enabled_len = settings.enabled_accounts.len();
    settings
        .enabled_accounts
        .retain(|candidate| *candidate != id);
    if settings.enabled_accounts.len() != enabled_len {
        persistence::save_settings(dir, &settings).map_err(UiError::from)?;
    }
    if let Some(account) = previous.as_ref() {
        let shared = enabled_aor_exists(dir, id, &account.username, &account.server)?;
        if !shared {
            if let Some(ua) = phone.find_ua(&account.username, &account.server) {
                phone.unregister(ua).map_err(phone_error)?;
            }
        }
    }
    persistence::delete_account_at(dir, &id, store).map_err(UiError::from)?;
    if let Some(account) = previous {
        if !username_in_use(dir, &account.username)? {
            // The OS keyring is external state, not the injected store. Unit
            // tests must never delete a real user's credential named alice.
            #[cfg(not(test))]
            let _ = softphone_core::persistence::KeychainStore::default().delete(&account.username);
        }
    }
    Ok(())
}

/// Enable or disable one account without disturbing any other line.
pub(crate) fn set_account_enabled_on_owner(
    phone: &mut Phone,
    dir: &Path,
    store: &dyn PasswordStore,
    id: &str,
    enabled: bool,
) -> Result<(), UiError> {
    let id = account_id(id)?;
    let was_enabled = persistence::load_settings(dir)
        .enabled_accounts
        .contains(&id);
    if enabled {
        let stored = persistence::load_account_at(dir, &id)
            .ok_or_else(|| UiError::new("error.accountUnreadable", "account not found"))?;
        if let Some(conflict) =
            persistence::aor_conflict(dir, Some(&id), &stored).map_err(UiError::from)?
        {
            return Err(UiError::new("error.accountDuplicate", conflict));
        }
        let config = persistence::get_account(dir, &id, store)
            .ok_or_else(|| UiError::new("error.accountUnreadable", "account not found"))?
            .map_err(UiError::from)?;
        if phone.find_ua(&config.username, &config.server).is_none() {
            phone.register_account(config).map_err(phone_error)?;
        }
        if let Err(e) = persistence::set_enabled(dir, &id, true) {
            if !was_enabled {
                if let Some(account) = persistence::load_account_at(dir, &id) {
                    let shared = enabled_aor_exists(dir, id, &account.username, &account.server)
                        .unwrap_or(true);
                    if !shared {
                        if let Some(ua) = phone.find_ua(&account.username, &account.server) {
                            let _ = phone.unregister(ua);
                        }
                    }
                }
            }
            return Err(UiError::from(e));
        }
    } else {
        // Resolve the AOR and sibling state before persisting. load_account_at
        // maps read/parse failures to None; skipping that None would report a
        // successful disable while the old UA stays live and tracked.
        let account = persistence::load_account_at(dir, &id).ok_or_else(|| {
            UiError::new("error.accountUnreadable", "account not found or unreadable")
        })?;
        if was_enabled {
            ensure_no_later_enabled_duplicate(dir, id, &account)?;
        }
        let shared = enabled_aor_exists(dir, id, &account.username, &account.server)?;
        let ua = phone.find_ua(&account.username, &account.server);
        persistence::set_enabled(dir, &id, false).map_err(UiError::from)?;
        // A retry after a partial earlier attempt can see changed=false with
        // the UA still live, so teardown must not depend on that flag.
        if !shared {
            if let Some(ua) = ua {
                phone.unregister(ua).map_err(phone_error)?;
            }
        }
    }
    Ok(())
}
