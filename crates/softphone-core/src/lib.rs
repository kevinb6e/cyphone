//! `softphone-core`: safe Rust domain layer.
//!
//! - [`account`]: SIP account registration lifecycle (sip-account spec)
//! - [`call`]: call state machine (call-control spec)
//! - [`config`]: user-visible account configuration
//! - [`phone`]: use-case facade the UI talks to
//! - [`persistence`]: account config on disk + password in the OS store
//! - [`db`], [`history`], [`contacts`]: SQLite call history + contact book
//!
//! Layering (design.md Decision 3): the state machines and the [`phone`]
//! facade are pure application code. The engine lives behind an internal
//! seam ([`engine`], hidden from docs) so unit tests can run headless with a
//! fake and production uses [`phone::baresip_engine`]. No `unsafe` in this
//! crate — all of it is quarantined in `baresip-sys`.

pub mod account;
mod baresip;
pub mod call;
pub mod config;
pub mod contacts;
pub mod db;
/// Internal engine seam — hidden because it is not a public plugin API.
#[doc(hidden)]
pub mod engine;
pub mod features;
pub mod history;
pub mod persistence;
pub mod phone;

/// Test doubles shared with integration tests and the Tauri host tests.
#[doc(hidden)]
pub mod testing;

pub use account::{AccountRegistration, AccountState, RegFailure, RegInput};
pub use call::{
    CallDirection, CallEnd, CallFailure, CallFailureClass, CallMachine, CallState, Consultation,
};
pub use config::{AccountConfig, ConfigError, Transport};
pub use contacts::Contact;
pub use db::Db;
pub use engine::{
    AccountStatus, AudioCodec, AudioDevice, AudioMode, CallId, CallMetrics, CallStatus,
    EngineEvent, EngineOptions, NetAf, PhoneEvent, StateSnapshot, UAId,
};
pub use persistence::{
    delete_account, delete_account_at, get_account, list_accounts, load_account, load_account_at,
    load_draft, load_settings, merge_accounts, merged_accounts, migrate_legacy_account,
    reorder_accounts, save_account, save_account_at, save_settings, set_enabled, AccountDraft,
    AccountId, AccountPresence, GlobalSettings, KeychainStore, MergedAccount, PasswordStore,
};
pub use phone::{Phone, PhoneError};
