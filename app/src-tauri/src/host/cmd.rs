//! The command vocabulary the command layer sends to the phone owner thread.

use std::sync::mpsc::Sender;

use crate::model::{
    AccountListItemDto, AudioDeviceDto, CodecDto, ContactDto, RecentCallDto, UiError, UiSnapshot,
};

use super::AccountForm;

/// Commands the command layer sends to the phone owner thread.
pub enum Cmd {
    GetSnapshot {
        reply: Sender<Result<UiSnapshot, UiError>>,
    },
    /// Place an outgoing call from the named account; answers with the new
    /// call id (multi-account port: the account is chosen, not implicit).
    PlaceCall {
        ua: u64,
        dest: String,
        reply: Sender<Result<String, UiError>>,
    },
    Answer {
        call: u64,
        reply: Sender<Result<(), UiError>>,
    },
    Reject {
        call: u64,
        reply: Sender<Result<(), UiError>>,
    },
    Hangup {
        call: u64,
        reply: Sender<Result<(), UiError>>,
    },
    ToggleMute {
        call: u64,
        reply: Sender<Result<(), UiError>>,
    },
    ToggleHold {
        call: u64,
        reply: Sender<Result<(), UiError>>,
    },
    SendDtmf {
        call: u64,
        digit: char,
        reply: Sender<Result<(), UiError>>,
    },
    /// Blind transfer of the named call: REFER the peer to `dest`.
    Transfer {
        call: u64,
        dest: String,
        reply: Sender<Result<(), UiError>>,
    },
    /// Attended transfer: dial `dest` as a consultation while `call`
    /// holds; complete or cancel when the target has answered.
    TransferConsult {
        call: u64,
        dest: String,
        reply: Sender<Result<(), UiError>>,
    },
    TransferComplete {
        call: u64,
        reply: Sender<Result<(), UiError>>,
    },
    TransferCancel {
        call: u64,
        reply: Sender<Result<(), UiError>>,
    },
    /// Every live call, with ids and owning accounts (UI call lists).
    ListCalls {
        reply: Sender<Result<Vec<crate::model::CallDto>, UiError>>,
    },
    AudioDevices {
        reply: Sender<Result<Vec<AudioDeviceDto>, UiError>>,
    },
    AudioCodecs {
        reply: Sender<Result<Vec<CodecDto>, UiError>>,
    },
    SetCallAudio {
        input: Option<String>,
        output: Option<String>,
        reply: Sender<Result<(), UiError>>,
    },
    Recents {
        limit: usize,
        reply: Sender<Result<Vec<RecentCallDto>, UiError>>,
    },
    ClearHistory {
        reply: Sender<Result<(), UiError>>,
    },
    ListContacts {
        reply: Sender<Result<Vec<ContactDto>, UiError>>,
    },
    AddContact {
        name: String,
        number: String,
        favorite: bool,
        reply: Sender<Result<ContactDto, UiError>>,
    },
    UpdateContact {
        id: i64,
        name: String,
        number: String,
        favorite: bool,
        reply: Sender<Result<(), UiError>>,
    },
    DeleteContact {
        id: i64,
        reply: Sender<Result<(), UiError>>,
    },
    /// Every stored account, including disabled lines and registration state.
    ListAccounts {
        reply: Sender<Result<Vec<AccountListItemDto>, UiError>>,
    },
    /// Persist + register an account under a stable UUID. `None` creates one.
    /// The form travels to the owner thread so credential I/O is serialized
    /// with every other account op (shell-transport spec).
    SaveAccount {
        id: Option<String>,
        form: AccountForm,
        reply: Sender<Result<String, UiError>>,
    },
    /// Forget one account: unregister, drop its file and stored password.
    DeleteAccount {
        id: String,
        reply: Sender<Result<(), UiError>>,
    },
    /// Enable or disable one stored account by UUID.
    SetAccountEnabled {
        id: String,
        enabled: bool,
        reply: Sender<Result<(), UiError>>,
    },
    Shutdown,
}
