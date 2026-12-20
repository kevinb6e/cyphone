//! DTOs exchanged over the C ABI as JSON, plus the core->DTO converters.
//!
//! Multi-account shape (multi-account-port design.md): the snapshot is
//! plural (`accounts`/`calls`), every account and call carries the engine id
//! the shells echo back into the id-addressed verbs, and the events name the
//! account (`ua`) or call (`call`) they belong to. There is no legacy
//! singular snapshot field and no single-`enabled_account` settings key.

use super::*;

/// Current full state snapshot, shared with the web UI shape.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SnapshotDto {
    /// Every tracked account with its id, address and registration state.
    pub accounts: Vec<AccountStatusDto>,
    /// Every live call, plus calls that ended since the previous poll (one
    /// snapshot only, so the shells can show the reason / post a missed alert).
    pub calls: Vec<CallDto>,
    /// Unheard voicemail messages, as the server's message-summary last
    /// reported (presence-mwi spec). Zero draws no chip. Engine-global:
    /// baresip's MWI notification is not attributed to an account, so this
    /// is the last count heard on any line.
    pub voicemail_unheard: u32,
}

/// One account in a snapshot: engine id (echoed into the id-addressed
/// verbs), AOR, registration state.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AccountStatusDto {
    /// Engine account handle (decimal string).
    pub id: String,
    /// Account AOR / address (`sip:user@server`).
    pub address: String,
    /// Registration state.
    pub state: AccountDto,
}

/// One consultation leg of an attended transfer, as the UI reads it — the
/// `peer`/`answered` pair the web UI's `UiConsultation` carries.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ConsultationDto {
    /// Peer URI dialed for the consultation.
    pub peer: String,
    /// The consultation target answered — completion is only offered here.
    pub answered: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase", tag = "kind")]
pub enum AccountDto {
    Unregistered,
    Registering,
    Registered,
    Failed { reason: &'static str },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase", tag = "kind")]
pub enum EndDto {
    Local,
    Missed,
    Remote {
        reason: String,
    },
    Failed {
        reason: String,
        class: String,
        code: Option<u16>,
        cause: Option<u8>,
    },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase", tag = "kind")]
pub enum CallStateDto {
    Idle,
    /// `ringing` is the far-end-ringing marker: the server answered the
    /// outgoing INVITE with `180 Ringing` (outgoing-call-ringback change),
    /// which is what the shells key the local ringback tone on.
    Outgoing {
        /// The far end reported ringing.
        ringing: bool,
    },
    Incoming,
    Active,
    Held,
    Ended {
        end: EndDto,
    },
}

/// One call in a snapshot. `id` (decimal string) addresses every
/// call-addressed verb; `account_id` names the owning account. A just-ended
/// row stays for one snapshot and carries `state.kind == "ended"`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CallDto {
    /// Engine call identity (echoed back to call verbs).
    pub id: String,
    /// Engine handle of the account the call belongs to.
    pub account_id: String,
    /// AOR of that account, for display.
    pub account_address: String,
    /// Peer URI (caller for incoming, callee for outgoing).
    pub peer: String,
    /// Call state.
    pub state: CallStateDto,
    /// Whether the microphone is muted.
    pub muted: bool,
    /// Whether the call is on hold (`state` is `held`). Carried as its own
    /// flag because the UI keys the hold chrome off it, not the state tag.
    pub held: bool,
    /// The attended-transfer consultation attached to this call, if any:
    /// which target is being consulted and whether they answered
    /// (`answered` gates the completion button, same rule as the web UI).
    pub consultation: Option<ConsultationDto>,
}

/// One event from `poll_events`, same `kind` tags as the web UI's `UiEvent`.
/// Account-scoped events carry the engine handle (`ua`, decimal string) and
/// call-scoped ones the call token (`call`).
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase", tag = "kind")]
pub enum EventDto {
    Snapshot {
        state: SnapshotDto,
    },
    RegistrationFailed {
        /// The account whose registration failed.
        ua: String,
        reason: &'static str,
    },
    IncomingCall {
        /// Account the call arrived on.
        ua: String,
        /// The call, for `answer`/`reject`.
        call: String,
        peer: String,
    },
    CallEnded {
        /// Account the call belonged to.
        ua: String,
        /// The call that ended.
        call: String,
        peer: String,
        /// Why the call ended, as the machine classified it.
        end: EndDto,
        /// Origin direction: `"outgoing"` or `"incoming"`.
        direction: String,
        /// Whether the call reached Active/Held before it ended.
        connected: bool,
        /// When the call started ringing/dialing: ISO 8601 UTC, Z-suffixed.
        #[serde(rename = "startedAt")]
        started_at: String,
        /// Seconds from `started_at` to the end; `null` only when the wall
        /// clock moved backwards past the start.
        #[serde(rename = "durationSecs")]
        duration_secs: Option<i64>,
    },
    CallLogged,
    Notice {
        text: String,
    },
    /// A watched contact's presence changed (presence-mwi spec).
    PresenceStatus {
        contact_id: i64,
        status: String,
    },
}

/// One history row for Recents.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RecentCallDto {
    pub id: i64,
    pub peer: String,
    pub direction: String,
    pub started_at: String,
    pub duration_secs: Option<i64>,
    pub contact_name: Option<String>,
    /// Owning account's AOR (multi-account attribution). `None` for rows
    /// written before per-line attribution existed.
    pub account_address: Option<String>,
    /// Failure class of a call that never connected ("declined", "busy",
    /// "notFound", "unreachable", "other"). `None` otherwise and for rows
    /// written before the column existed.
    pub failure_class: Option<String>,
    /// SIP status code of the failure, when the close carried one.
    pub failure_code: Option<u16>,
    /// The close text as the engine reported it; shown for class "other".
    pub failure_reason: Option<String>,
}

/// One contact row.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ContactDto {
    pub id: i64,
    pub name: String,
    pub number: String,
    pub favorite: bool,
}

/// One account row for the multi-account list: the core's merged row
/// (ticket #44) — stored settings plus presence. `duplicateOf` names the
/// owning row's UUID when this row is a later enabled duplicate for its
/// AOR; `state`/`ua` mirror the live line only for the owning row.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AccountListItemDto {
    pub id: String,
    pub settings: StoredAccountDto,
    pub enabled: bool,
    pub address: String,
    pub state: AccountDto,
    pub ua: Option<String>,
    pub duplicate_of: Option<String>,
}

/// Mirror of `softphone_core::persistence::StoredAccount` (no password).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StoredAccountDto {
    pub server: String,
    pub username: String,
    pub display_name: Option<String>,
    pub transport: String,
    #[serde(default)]
    pub stun_server: Option<String>,
    #[serde(default)]
    pub position: Option<u32>,
    /// Call-forwarding rules. `None` (field omitted by the caller) means
    /// "leave the stored rules alone" — the same no-op rule as codecs, so a
    /// shell that cannot show the forwarding card cannot wipe the user's
    /// rules by saving an account through this DTO.
    #[serde(default)]
    pub forwarding: Option<softphone_core::config::Forwarding>,
}

/// Global settings from `settings.json`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GlobalSettingsDto {
    /// UUIDs of the enabled accounts. An empty list means all are disabled.
    #[serde(default)]
    pub enabled_accounts: Vec<String>,
    pub stun_server: Option<String>,
}

/// Payload for `softphone_save_account_form`: settings plus optional password
/// (typed in the UI; omitted means "keep the stored one").
#[derive(Debug, Clone, PartialEq, Eq, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StoredAccountFormPayload {
    pub settings: StoredAccountDto,
    pub password: Option<String>,
}

/// One audio device for the picker.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AudioDeviceDto {
    pub name: String,
    pub has_input: bool,
    pub has_output: bool,
    pub is_default_input: bool,
    pub is_default_output: bool,
}

fn account_dto(state: softphone_core::AccountState) -> AccountDto {
    use softphone_core::AccountState;
    match state {
        AccountState::Unregistered => AccountDto::Unregistered,
        AccountState::Registering => AccountDto::Registering,
        AccountState::Registered => AccountDto::Registered,
        AccountState::Failed(kind) => AccountDto::Failed {
            reason: kind.reason(),
        },
    }
}

fn end_dto(end: &softphone_core::CallEnd) -> EndDto {
    use softphone_core::CallEnd;
    match end {
        CallEnd::Local => EndDto::Local,
        CallEnd::Missed => EndDto::Missed,
        CallEnd::Remote(reason) => EndDto::Remote {
            reason: reason.clone(),
        },
        CallEnd::Failed(failure) => EndDto::Failed {
            reason: failure.text.clone(),
            class: failure.class.as_str().to_string(),
            code: failure.code,
            cause: failure.cause,
        },
    }
}

fn call_state_dto(state: &softphone_core::CallState) -> CallStateDto {
    use softphone_core::CallState;
    match state {
        CallState::Idle => CallStateDto::Idle,
        CallState::Outgoing { ringing, .. } => CallStateDto::Outgoing { ringing: *ringing },
        CallState::Incoming => CallStateDto::Incoming,
        CallState::Active => CallStateDto::Active,
        CallState::Held => CallStateDto::Held,
        CallState::Ended(end) => CallStateDto::Ended { end: end_dto(end) },
    }
}

pub(crate) fn call_dto(c: &softphone_core::engine::CallStatus) -> CallDto {
    CallDto {
        id: c.id.to_string(),
        account_id: c.account_id.to_string(),
        account_address: c.account_address.clone(),
        peer: c.peer.clone(),
        held: matches!(c.state, softphone_core::CallState::Held),
        state: call_state_dto(&c.state),
        muted: c.muted,
        consultation: c.consultation.as_ref().map(|x| ConsultationDto {
            peer: x.peer().to_string(),
            answered: x.answered(),
        }),
    }
}

pub(crate) fn snapshot_dto(s: &softphone_core::engine::StateSnapshot) -> SnapshotDto {
    // Sorted numerically below (ids are decimal strings; lexicographic
    // would order "10" before "9") so the DTO ordering is stable per poll.
    let mut accounts: Vec<AccountStatusDto> = s
        .accounts
        .iter()
        .map(|a| AccountStatusDto {
            id: a.id.to_string(),
            address: a.address.clone(),
            state: account_dto(a.state),
        })
        .collect();
    accounts.sort_by_key(|a| a.id.parse::<u64>().unwrap_or(u64::MAX));
    let mut calls: Vec<CallDto> = s.calls.iter().map(call_dto).collect();
    calls.sort_by_key(|c| c.id.parse::<u64>().unwrap_or(u64::MAX));
    SnapshotDto {
        accounts,
        calls,
        voicemail_unheard: s.voicemail_unheard,
    }
}

pub(crate) fn event_of(ev: softphone_core::PhoneEvent) -> EventDto {
    use softphone_core::PhoneEvent;
    match ev {
        PhoneEvent::Snapshot(s) => EventDto::Snapshot {
            state: snapshot_dto(&s),
        },
        PhoneEvent::RegistrationFailed { ua, failure } => EventDto::RegistrationFailed {
            ua: ua.to_string(),
            reason: failure.reason(),
        },
        PhoneEvent::IncomingCall { ua, call, peer } => EventDto::IncomingCall {
            ua: ua.to_string(),
            call: call.to_string(),
            peer,
        },
        PhoneEvent::CallEnded {
            ua,
            call,
            peer,
            end,
            direction,
            connected,
            started_at,
            duration_secs,
        } => EventDto::CallEnded {
            ua: ua.to_string(),
            call: call.to_string(),
            peer,
            end: end_dto(&end),
            direction: direction.as_str().to_string(),
            connected,
            started_at,
            duration_secs,
        },
        PhoneEvent::CallLogged => EventDto::CallLogged,
        PhoneEvent::Notice(text) => EventDto::Notice { text },
        PhoneEvent::PresenceStatus { contact_id, status } => EventDto::PresenceStatus {
            contact_id,
            status: status.as_str().to_string(),
        },
    }
}

pub(crate) fn stored_to_dto(s: &persistence::StoredAccount) -> StoredAccountDto {
    StoredAccountDto {
        server: s.server.clone(),
        username: s.username.clone(),
        display_name: s.display_name.clone(),
        transport: persistence::transport_name(s.transport).to_string(),
        stun_server: s.stun_server.clone(),
        position: s.position,
        forwarding: Some(s.forwarding.clone()),
    }
}

/// Map one core merged row onto the wire shape. The election itself lives
/// in `softphone_core::persistence::merge_accounts`; this only spells it.
pub(crate) fn merged_to_dto(row: &persistence::MergedAccount) -> AccountListItemDto {
    let (state, ua, duplicate_of) = match &row.presence {
        persistence::AccountPresence::Disabled => (AccountDto::Unregistered, None, None),
        persistence::AccountPresence::DuplicateOf(owner) => (
            AccountDto::Failed {
                reason: "duplicate",
            },
            None,
            Some(owner.to_string()),
        ),
        persistence::AccountPresence::Tracked { handle, state } => {
            (account_dto(*state), handle.map(|ua| ua.to_string()), None)
        }
    };
    AccountListItemDto {
        id: row.id.to_string(),
        settings: stored_to_dto(&row.stored),
        enabled: row.enabled(),
        address: row.address(),
        state,
        ua,
        duplicate_of,
    }
}

pub(crate) fn dto_to_stored(d: StoredAccountDto) -> persistence::StoredAccount {
    persistence::StoredAccount {
        server: d.server,
        username: d.username,
        display_name: d.display_name,
        transport: match d.transport.as_str() {
            "tcp" => softphone_core::config::Transport::Tcp,
            "tls" => softphone_core::config::Transport::Tls,
            _ => softphone_core::config::Transport::Udp,
        },
        stun_server: d.stun_server,
        // The shell's DTO carries no codec preference: the C ABI is unchanged
        // (design.md). Callers that have the stored account restore it, so an
        // edit from a shell that cannot show codecs does not silently reset
        // them.
        codecs: Vec::new(),
        position: d.position,
        // `None` here means the caller omitted the rules; the save path
        // carries the stored ones forward instead of clearing them.
        forwarding: d.forwarding.unwrap_or_default(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use softphone_core::config::Transport;

    fn fixture(transport: Transport) -> persistence::StoredAccount {
        persistence::StoredAccount {
            server: "sip.example.com".into(),
            username: "alice".into(),
            display_name: Some("Alice".into()),
            transport,
            stun_server: Some("stun.example.com".into()),
            codecs: Vec::new(),
            position: Some(2),
            forwarding: softphone_core::config::Forwarding {
                unconditional_target: "sip:100@example.com".into(),
                busy_target: "sip:101@example.com".into(),
                no_answer_target: "sip:102@example.com".into(),
                rings: 7,
            },
        }
    }

    #[test]
    fn dto_roundtrip_preserves_fields_for_every_transport() {
        for transport in [Transport::Udp, Transport::Tcp, Transport::Tls] {
            let original = fixture(transport);
            let back = dto_to_stored(stored_to_dto(&original));
            assert_eq!(back, original, "transport {transport:?}");
        }
    }

    #[test]
    fn dto_conversion_never_carries_codecs() {
        let mut original = fixture(Transport::Udp);
        original.codecs = vec!["opus/48000/2".into(), "pcmu/8000/1".into()];
        let back = dto_to_stored(stored_to_dto(&original));
        assert!(back.codecs.is_empty());
    }
}
