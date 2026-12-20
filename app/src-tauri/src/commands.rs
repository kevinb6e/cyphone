//! Tauri commands: the typed IPC surface the webview calls.
//!
//! Everything is forwarded to the phone owner thread in [`crate::host`],
//! including account persistence (file + credential store) — so two account
//! operations can never interleave their read and their write.

use tauri::State;

use crate::host::{AccountForm, PhoneHost};
use crate::journal::{self, Journal};
use crate::model::{AccountListItemDto, CallDto, UiError, UiSnapshot};

/// The failures recorded so far, newest first.
#[tauri::command]
pub fn get_journal(journal: State<'_, std::sync::Arc<Journal>>) -> Vec<journal::Entry> {
    journal.entries()
}

/// Forget them: the list on screen and the file on disk, so they do not come
/// back on the next start.
#[tauri::command]
pub fn clear_journal(journal: State<'_, std::sync::Arc<Journal>>) {
    journal.clear();
}

/// Current full state snapshot (used on load, before events arrive).
#[tauri::command]
pub fn get_snapshot(host: State<'_, PhoneHost>) -> Result<UiSnapshot, UiError> {
    host.get_snapshot()
}

/// Every stored account, including disabled lines and registration state.
/// Passwords never cross this boundary; only their presence is reported.
#[tauri::command]
pub fn list_accounts(host: State<'_, PhoneHost>) -> Result<Vec<AccountListItemDto>, UiError> {
    host.list_accounts()
}

/// Save an account under a stable UUID. `None` creates an enabled account;
/// an existing id keeps its enabled state. Runs on the phone owner thread.
#[tauri::command]
pub fn save_account(
    host: State<'_, PhoneHost>,
    id: Option<String>,
    form: AccountForm,
) -> Result<String, UiError> {
    host.save_account(id, form)
}

/// Forget one account by UUID: unregister, drop the file and stored password.
#[tauri::command]
pub fn delete_account_cmd(host: State<'_, PhoneHost>, id: String) -> Result<(), UiError> {
    host.delete_account(id)
}

/// Enable or disable one account by UUID without disturbing other lines.
#[tauri::command]
pub fn set_account_enabled(
    host: State<'_, PhoneHost>,
    id: String,
    enabled: bool,
) -> Result<(), UiError> {
    host.set_account_enabled(id, enabled)
}

/// Place an outgoing call from the named account (`ua` = the account's
/// engine handle from the snapshot); answers with the new call id
/// (multi-account port: every verb is id-addressed).
#[tauri::command]
pub fn place_call(host: State<'_, PhoneHost>, ua: u64, dest: String) -> Result<String, UiError> {
    host.place_call(ua, dest.trim().to_string())
}

/// Every live call, with ids and owning accounts (UI call lists).
#[tauri::command]
pub fn list_calls(host: State<'_, PhoneHost>) -> Result<Vec<CallDto>, UiError> {
    host.list_calls()
}

#[tauri::command]
pub fn answer(host: State<'_, PhoneHost>, call: u64) -> Result<(), UiError> {
    host.answer(call)
}

#[tauri::command]
pub fn reject(host: State<'_, PhoneHost>, call: u64) -> Result<(), UiError> {
    host.reject(call)
}

#[tauri::command]
pub fn hangup(host: State<'_, PhoneHost>, call: u64) -> Result<(), UiError> {
    host.hangup(call)
}

#[tauri::command]
pub fn toggle_mute(host: State<'_, PhoneHost>, call: u64) -> Result<(), UiError> {
    host.toggle_mute(call)
}

#[tauri::command]
pub fn toggle_hold(host: State<'_, PhoneHost>, call: u64) -> Result<(), UiError> {
    host.toggle_hold(call)
}

/// Blind transfer of the named call to `dest` (call-transfer spec).
#[tauri::command]
pub fn transfer(host: State<'_, PhoneHost>, call: u64, dest: String) -> Result<(), UiError> {
    host.transfer(call, dest.trim().to_string())
}

/// Start the attended-transfer consultation on the named call: dial `dest`
/// while `call` holds.
#[tauri::command]
pub fn transfer_consult(
    host: State<'_, PhoneHost>,
    call: u64,
    dest: String,
) -> Result<(), UiError> {
    host.transfer_consult(call, dest.trim().to_string())
}

/// Complete the attended transfer of the named call: connect the two far
/// ends and release both legs locally.
#[tauri::command]
pub fn transfer_complete(host: State<'_, PhoneHost>, call: u64) -> Result<(), UiError> {
    host.transfer_complete(call)
}

/// Cancel the consultation on the named call: hang it up and return `call`
/// to active.
#[tauri::command]
pub fn transfer_cancel(host: State<'_, PhoneHost>, call: u64) -> Result<(), UiError> {
    host.transfer_cancel(call)
}

#[tauri::command]
pub fn send_dtmf(host: State<'_, PhoneHost>, call: u64, digit: char) -> Result<(), UiError> {
    host.send_dtmf(call, digit)
}

/// Available audio devices for the picker (5.4). Names are the identity.
#[tauri::command]
pub fn audio_devices(host: State<'_, PhoneHost>) -> Vec<crate::model::AudioDeviceDto> {
    host.audio_devices()
}

/// The audio codecs this build registered, in the engine's own order, for the
/// codec card (codec-preference spec). Never a list compiled into the shell:
/// a build without Opus must not offer it.
#[tauri::command]
pub fn audio_codecs(host: State<'_, PhoneHost>) -> Vec<crate::model::CodecDto> {
    host.audio_codecs()
}

/// Route call audio to the named devices; `None` restores the OS default
/// for that direction (5.4 fallback path).
#[tauri::command]
pub fn set_call_audio(
    host: State<'_, PhoneHost>,
    input: Option<String>,
    output: Option<String>,
) -> Result<(), UiError> {
    host.set_call_audio(input, output)
}

/// Recent calls, newest first (v2 Recents tab). A failed read is reported,
/// never rendered as "No calls yet".
#[tauri::command]
pub fn get_recents(
    host: State<'_, PhoneHost>,
    limit: Option<usize>,
) -> Result<Vec<crate::model::RecentCallDto>, UiError> {
    host.recent_calls(limit.unwrap_or(100))
}

#[tauri::command]
pub fn clear_history(host: State<'_, PhoneHost>) -> Result<(), UiError> {
    host.clear_history()
}

/// All contacts (v2 Contacts tab).
#[tauri::command]
pub fn get_contacts(host: State<'_, PhoneHost>) -> Result<Vec<crate::model::ContactDto>, UiError> {
    host.list_contacts()
}

/// Add a contact.
#[tauri::command]
pub fn add_contact(
    host: State<'_, PhoneHost>,
    name: String,
    number: String,
    favorite: Option<bool>,
) -> Result<crate::model::ContactDto, UiError> {
    host.add_contact(&name, &number, favorite.unwrap_or(false))
}

#[tauri::command]
pub fn update_contact(
    host: State<'_, PhoneHost>,
    id: i64,
    name: String,
    number: String,
    favorite: bool,
) -> Result<(), UiError> {
    host.update_contact(id, &name, &number, favorite)
}

#[tauri::command]
pub fn delete_contact(host: State<'_, PhoneHost>, id: i64) -> Result<(), UiError> {
    host.delete_contact(id)
}
