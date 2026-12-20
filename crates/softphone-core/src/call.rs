//! Call state machine (call-control spec).
//!
//! Pure state machine mirroring [`crate::account`]: one active call, plus
//! optionally one held consultation call during an attended transfer
//! (call-transfer spec). Inputs are UI intents and engine events; outputs
//! are [`CallEffect`]s the host performs against the engine. States follow
//! the task's set: `idle` / `outgoing` / `incoming` / `active` / `held` /
//! `ended` — the consultation is a side record, not a state: while it is
//! up, the primary call reads `held` (held automatically, per the spec).
//!
//! Local ends (hangup, reject, transfer cancel) transition optimistically —
//! the spec closes the view immediately — and later engine confirmations
//! are ignored. Media transitions (`established`) are engine-event driven.

/// Call lifecycle states. The UI renders exactly these.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CallState {
    /// No call in progress.
    Idle,
    /// Outgoing call being established; spec shows "outgoing ringing".
    /// `ringing` is the far-end-ringing marker: the SIP server answered our
    /// INVITE with `180 Ringing` (outgoing-call-ringback change), which is
    /// what the shells key the local ringback tone on — dialing alone is
    /// not ringing. It clears when the call leaves this state, and on early
    /// media (`Progress`), which is the network's own ringback.
    Outgoing {
        /// The far end reported ringing (180 Ringing received).
        ringing: bool,
        /// A 3xx redirected this outgoing call: the target to re-dial once
        /// this leg closes (call-forwarding spec, caller side). It lives
        /// here, on the outgoing state only — an incoming or established
        /// call has no redirect to follow, and leaving this state drops
        /// the target with it.
        redirect: Option<String>,
    },
    /// Incoming call ringing; offer answer/reject.
    Incoming,
    /// Call connected with two-way audio; call timer runs.
    Active,
    /// Active call on hold; remote hears hold treatment.
    Held,
    /// Call over. See [`CallEnd`] for why.
    Ended(CallEnd),
}

/// Which way a call ran, as the ended-event payload carries it: the origin
/// direction, independent of whether it connected (a missed incoming call
/// is `Incoming` with `connected == false` on the event).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CallDirection {
    /// We placed the call.
    Outgoing,
    /// The call arrived ringing.
    Incoming,
}

impl CallDirection {
    /// The string the shells carry (`"outgoing"` / `"incoming"`).
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Outgoing => "outgoing",
            Self::Incoming => "incoming",
        }
    }
}

/// Why a call ended.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CallEnd {
    /// We hung up, or rejected an incoming call.
    Local,
    /// Incoming call never answered before the caller gave up.
    Missed,
    /// Remote ended an established call; baresip's reason text.
    Remote(String),
    /// The call could not be established (busy, rejected, unreachable...).
    Failed(CallFailure),
}

/// The failure class a call ended with, from the SIP response code.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CallFailureClass {
    /// 603, or Q.850 cause 21. The peer did not want the call.
    Declined,
    /// 486, or Q.850 cause 17.
    Busy,
    /// 404 or 410.
    NotFound,
    /// 408, 480, or a 5xx response.
    Unreachable,
    /// A code with no class we name, or a non-SIP reason such as a timeout.
    Other,
}

/// A parsed call failure. `text` keeps baresip's exact words for diagnostics;
/// `class` is what the shells label and sound.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CallFailure {
    pub class: CallFailureClass,
    pub code: Option<u16>,
    pub cause: Option<u8>,
    pub text: String,
}

impl CallFailureClass {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Declined => "declined",
            Self::Busy => "busy",
            Self::NotFound => "notFound",
            Self::Unreachable => "unreachable",
            Self::Other => "other",
        }
    }
}

impl CallFailure {
    /// Parse baresip's close text. It is `<code> <phrase>`, optionally
    /// followed by `,<reason header>` when the response carried `Reason` —
    /// unquoted, exactly as baresip builds it (`"%u %r"`, then `"%s,%r"`
    /// with the Reason header, in call.c's session-close handler):
    /// `603 Decline,Q.850;cause=16`. The quotes matter: a code arriving
    /// wrapped in quotes would not parse as a number and the call would
    /// classify as `other`, so the format above is deliberately shown
    /// without them.
    pub fn parse(text: &str) -> Self {
        let (status, reason_header) = text.split_once(',').unwrap_or((text, ""));
        let code = status
            .split_whitespace()
            .next()
            .and_then(|w| w.parse().ok());
        let cause = reason_header
            .split(';')
            .find_map(|p| p.strip_prefix("cause="))
            .and_then(|v| v.parse().ok());
        let class = match code {
            Some(603) => CallFailureClass::Declined,
            Some(486) => CallFailureClass::Busy,
            Some(404 | 410) => CallFailureClass::NotFound,
            Some(408 | 480 | 500..=599) => CallFailureClass::Unreachable,
            _ => match cause {
                Some(21) => CallFailureClass::Declined,
                Some(17) => CallFailureClass::Busy,
                _ => CallFailureClass::Other,
            },
        };
        Self {
            class,
            code,
            cause,
            text: text.to_string(),
        }
    }
}

impl From<String> for CallFailure {
    fn from(text: String) -> Self {
        Self::parse(&text)
    }
}

impl From<&str> for CallFailure {
    fn from(text: &str) -> Self {
        Self::parse(text)
    }
}

/// The attended-transfer consultation call, while one is up (call-transfer
/// spec): a second, outgoing call placed to talk to the transfer target
/// before handing the first call over. It rides beside the primary call —
/// the primary reads [`CallState::Held`] the whole time — and shows up in
/// the snapshot so the UI can offer the completion (once answered) and the
/// cancel.
///
/// The lifecycle is one named state, never answered-plus-cancelling flags:
/// a consultation is dialing, answered, or being cancelled, and completion
/// is only offered from `Answered`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Consultation {
    /// Dialed, waiting for the target to pick up. `id` is the engine
    /// identity once the engine named the call (its `Placed` event
    /// follows the dial); `None` in the tick between the dial and the
    /// engine naming it.
    Dialing {
        /// Engine identity of the consultation call, once named.
        id: Option<u64>,
        /// Peer URI dialed for the consultation.
        peer: String,
    },
    /// The target answered — completing the transfer is only offered from
    /// here (the spec completes after "the consultation call is
    /// answered"). Answering means the engine had already named the call
    /// (`Placed` lands before `Established`), so the id is known.
    Answered {
        /// Engine identity of the consultation call.
        id: u64,
        /// Peer URI dialed for the consultation.
        peer: String,
    },
    /// The user cancelled: the consultation call is being hung up, so its
    /// close must not be reported as a failure. Engine bookkeeping — the
    /// UI can ignore it. `id` is `None` only when the cancel raced the
    /// engine naming the dial; `Placed` then hangs the call up at once.
    Cancelling {
        /// Engine identity of the consultation call, once named.
        id: Option<u64>,
        /// Peer URI dialed for the consultation.
        peer: String,
    },
}

impl Consultation {
    /// Engine identity of the consultation call, once the engine named it.
    pub fn id(&self) -> Option<u64> {
        match self {
            Consultation::Dialing { id, .. } | Consultation::Cancelling { id, .. } => *id,
            Consultation::Answered { id, .. } => Some(*id),
        }
    }

    /// Peer URI dialed for the consultation.
    pub fn peer(&self) -> &str {
        match self {
            Consultation::Dialing { peer, .. }
            | Consultation::Answered { peer, .. }
            | Consultation::Cancelling { peer, .. } => peer,
        }
    }

    /// Whether the consultation target answered — the only state from
    /// which completing the transfer is offered.
    pub fn answered(&self) -> bool {
        matches!(self, Consultation::Answered { .. })
    }

    /// Whether the user cancelled and the consultation call is being
    /// hung up (its close is expected, never a failure to report).
    pub fn cancelling(&self) -> bool {
        matches!(self, Consultation::Cancelling { .. })
    }
}

/// Inputs to the machine: UI/use-case intents and engine events. Engine
/// events carry the engine's call id; an event for a different call is
/// ignored rather than allowed to disturb the tracked one.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CallInput {
    /// Place an outgoing call to a SIP address or phone number.
    Dial(String),
    /// Engine event: the call just dialled exists under this id.
    Placed {
        /// Engine-assigned call identity.
        id: u64,
    },
    /// Engine event: the outgoing call's INVITE was answered with
    /// `180 Ringing` — the far end is ringing (outgoing-call-ringback
    /// change). Sets the `Outgoing { ringing }` marker.
    Ringing {
        /// Engine-assigned call identity.
        id: u64,
    },
    /// Engine event: early media started on this call (a 183/180 carrying
    /// SDP). The network's audio is the signal now, so the ringing marker
    /// clears even though the call is still outgoing.
    Progress {
        /// Engine-assigned call identity.
        id: u64,
    },
    /// Engine event: the peer redirected this outgoing call (3xx) to
    /// `target` — the follow-up dial fires once this leg closes. Only an
    /// outgoing call of ours can carry a redirect.
    Redirected {
        /// Engine-assigned call identity.
        id: u64,
        /// Redirect target URI.
        target: String,
    },
    /// Engine event: incoming call from this peer URI.
    Incoming {
        /// Engine-assigned call identity.
        id: u64,
        /// Caller URI.
        peer: String,
    },
    /// User answered the ringing incoming call.
    Answer,
    /// User rejected the ringing incoming call.
    Reject,
    /// User hung up the current call.
    Hangup,
    /// Engine event: call connected (media up).
    Established {
        /// Engine-assigned call identity.
        id: u64,
    },
    /// Engine event: call ended; baresip's reason text.
    Ended {
        /// Engine-assigned call identity.
        id: u64,
        /// baresip's reason text.
        reason: String,
    },
    /// User toggled mute (valid during an active call).
    ToggleMute,
    /// User toggled hold (active <-> held).
    ToggleHold,
    /// User pressed a DTMF key (`0`-`9`, `*`, `#`).
    Dtmf(char),
    /// User confirmed a blind transfer of the active call to this target: a
    /// REFER goes out and the local call leaves the app when the peer
    /// accepts it ([`TransferFailed`](CallInput::TransferFailed) refuses).
    Transfer(String),
    /// User started an attended transfer: place a consultation call to this
    /// address; the active call is held automatically.
    TransferConsult(String),
    /// User completed the attended transfer with the consultation call up:
    /// the first call's peer is connected to the consultation target and
    /// both legs leave the app.
    TransferComplete,
    /// User cancelled the attended transfer: the consultation call ends and
    /// the first call returns to active.
    TransferCancel,
    /// Engine event: the REFER sent for this call was refused or the
    /// transfer failed; the call itself stays live.
    TransferFailed {
        /// Engine-assigned identity of the call whose transfer failed.
        id: u64,
        /// Engine status/reason text.
        reason: String,
    },
}

/// Effects the machine asks its host to perform against the engine.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CallEffect {
    /// Start an outgoing call to the destination.
    Dial(String),
    /// Accept the ringing call (answer).
    Answer,
    /// Decline the ringing call (user rejected).
    Reject,
    /// Reject a second incoming call with `486 Busy Here`; the active call
    /// must be unaffected. `id` is the *ringing* call to reject, which the
    /// host names in its engine call (or forwards somewhere else first).
    BusyReject {
        /// Engine identity of the call to reject.
        id: u64,
    },
    /// Hang up the current call.
    Hangup,
    /// Mute (`true`) or unmute (`false`) the microphone.
    Mute(bool),
    /// Put the call on hold (`true`) or resume it (`false`).
    Hold(bool),
    /// Send this DTMF digit (RFC 4733 telephone-event).
    SendDtmf(char),
    /// Blind-transfer the named call to this target (REFER on its dialog).
    Transfer {
        /// Engine identity of the call being transferred.
        id: u64,
        /// Transfer target URI.
        target: String,
    },
    /// Complete an attended transfer: the REFER with a `Replaces` header
    /// goes out on `id`'s dialog naming `source`'s dialog — `id` is the
    /// call being transferred (its peer receives the REFER), `source` the
    /// consultation call whose dialog gets replaced. Both calls leave the
    /// app afterwards.
    TransferComplete {
        /// Engine identity of the call being transferred.
        id: u64,
        /// Engine identity of the consultation call.
        source: u64,
    },
    /// Hang up one specific live call by id — the consultation call of an
    /// attended transfer (or any call the machine names); every other call
    /// is untouched.
    TransferCancel {
        /// Engine identity of the call to hang up.
        id: u64,
    },
    /// Show this reason to the user (transfer refused, consultation target
    /// unreachable): a failure the machine classified but that is not a
    /// call ending.
    Notice(String),
}

/// The keys DTMF carries (RFC 4733 events 0-11): digits 0-9, `*`, `#`.
/// One source of truth for the machine and the facade's pre-check.
pub(crate) fn is_dtmf_digit(digit: char) -> bool {
    matches!(digit, '0'..='9' | '*' | '#')
}

/// Single-call state machine. Drive with [`CallInput`]s, perform the
/// returned [`CallEffect`]s.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CallMachine {
    state: CallState,
    /// Engine identity of the call being tracked. `None` while idle or before
    /// the engine names a call it created for us.
    id: Option<u64>,
    /// Peer URI of the current call (caller for incoming, callee for
    /// outgoing). `None` while idle.
    peer: Option<String>,
    /// Mic muted during the current call.
    muted: bool,
    /// The attended-transfer consultation call, while one is up.
    consult: Option<Consultation>,
    /// A transfer whose result the engine has not reported yet.
    transfer: Option<TransferStage>,
}

/// A REFER that is out, waiting for the engine's verdict.
#[derive(Debug, Clone, PartialEq, Eq)]
enum TransferStage {
    /// Blind transfer of the primary call; refused transfers come back as
    /// [`CallInput::TransferFailed`], accepted ones close the call.
    Blind,
    /// Attended completion: the primary call's peer is being connected to
    /// the consultation call's peer. `source` is the consultation call,
    /// whose close (its far end being replaced) must not be mistaken for
    /// the transfer failing.
    Complete { source: u64 },
}

impl CallMachine {
    /// Start idle with no call.
    pub fn new() -> Self {
        Self {
            state: CallState::Idle,
            id: None,
            peer: None,
            muted: false,
            consult: None,
            transfer: None,
        }
    }

    /// Current call state.
    pub fn state(&self) -> &CallState {
        &self.state
    }

    /// Peer URI of the current call, if any.
    pub fn peer(&self) -> Option<&str> {
        self.peer.as_deref()
    }

    /// Engine identity of the current call, if the engine has named it.
    /// This is what `divert`/`reject_busy` address, and what tells a second
    /// INVITE's events apart from this call's.
    #[must_use]
    pub fn id(&self) -> Option<u64> {
        self.id
    }

    /// The redirect target parked on this outgoing call, if the peer
    /// redirected it (3xx) and the leg has not closed yet. Read by the
    /// facade at the close, before stepping the `Ended` input that
    /// consumes the outgoing state.
    pub fn redirect_target(&self) -> Option<&str> {
        match &self.state {
            CallState::Outgoing {
                redirect: Some(target),
                ..
            } => Some(target),
            _ => None,
        }
    }

    /// Whether the microphone is muted (only meaningful while active).
    pub fn muted(&self) -> bool {
        self.muted
    }

    /// The attended-transfer consultation call, while one is up. The UI
    /// renders this beside the primary state (which reads `held`): it
    /// carries the peer to show and whether the target answered — which is
    /// when the completion step is offered.
    pub fn consultation(&self) -> Option<Consultation> {
        self.consult.clone()
    }

    /// Feed one input; returns the effects the host must perform.
    pub fn step(&mut self, input: CallInput) -> Vec<CallEffect> {
        match input {
            CallInput::Dial(dest) => self.on_dial(dest),
            CallInput::Placed { id } => self.on_placed(id),
            CallInput::Ringing { id } => self.on_ringing(id),
            CallInput::Progress { id } => self.on_progress(id),
            CallInput::Redirected { id, target } => self.on_redirected(id, target),
            CallInput::Incoming { id, peer } => self.on_incoming(id, peer),
            CallInput::Answer => self.on_answer(),
            CallInput::Reject => self.on_reject(),
            CallInput::Hangup => self.on_hangup(),
            CallInput::Established { id } => self.on_established(id),
            CallInput::Ended { id, reason } => self.on_ended(id, reason),
            CallInput::ToggleMute => self.on_toggle_mute(),
            CallInput::ToggleHold => self.on_toggle_hold(),
            CallInput::Dtmf(digit) => self.on_dtmf(digit),
            CallInput::Transfer(target) => self.on_transfer(target),
            CallInput::TransferConsult(dest) => self.on_transfer_consult(dest),
            CallInput::TransferComplete => self.on_transfer_complete(),
            CallInput::TransferCancel => self.on_transfer_cancel(),
            CallInput::TransferFailed { id, reason } => self.on_transfer_failed(id, reason),
        }
    }

    fn on_dial(&mut self, dest: String) -> Vec<CallEffect> {
        // One call at a time: dialing is only valid while idle or after a
        // call has ended (redial).
        match &self.state {
            CallState::Idle | CallState::Ended(_) => {
                // Unnamed until the engine reports the call it created.
                self.id = None;
                self.peer = Some(dest.clone());
                self.muted = false;
                // A transfer stage can survive a failed transfer (see
                // `Phone::apply_call_effects`); it belongs to the call that
                // ended, never to this new one.
                self.transfer = None;
                self.consult = None;
                self.state = CallState::Outgoing {
                    ringing: false,
                    redirect: None,
                };
                vec![CallEffect::Dial(dest)]
            }
            _ => vec![],
        }
    }

    fn on_placed(&mut self, id: u64) -> Vec<CallEffect> {
        // The engine naming a call we dialled. First event for it, so this
        // cannot race the call's own progress. A consultation dial binds
        // here too — and a cancel that raced the naming hangs the call up
        // right away, or it would ring on after call A is back.
        if let Some(c) = self.consult.as_mut() {
            match c {
                Consultation::Dialing { id: cid, .. } if cid.is_none() => {
                    *cid = Some(id);
                    return vec![];
                }
                Consultation::Cancelling { id: cid, .. } if cid.is_none() => {
                    *cid = Some(id);
                    return vec![CallEffect::TransferCancel { id }];
                }
                // Already named (or answered, which implies named): this
                // placement belongs to no call we track.
                _ => return vec![],
            }
        }
        if self.id.is_none() && matches!(self.state, CallState::Outgoing { .. }) {
            self.id = Some(id);
        }
        vec![]
    }

    /// The server answered our outgoing INVITE with 180 Ringing: mark the
    /// call as ringing at the far end. A foreign call's ringing (a second
    /// INVITE) must not mark ours.
    fn on_ringing(&mut self, id: u64) -> Vec<CallEffect> {
        if !self.owns(id) {
            return vec![];
        }
        if let CallState::Outgoing { ringing, .. } = &mut self.state {
            *ringing = true;
        }
        vec![]
    }

    /// Early media (183/180 with SDP) started: the network's audio is the
    /// ringback now, so the marker clears while the call is still outgoing.
    fn on_progress(&mut self, id: u64) -> Vec<CallEffect> {
        if !self.owns(id) {
            return vec![];
        }
        if let CallState::Outgoing { ringing, .. } = &mut self.state {
            *ringing = false;
        }
        vec![]
    }

    /// A 3xx redirected our outgoing call: park the target on the
    /// outgoing state until the leg closes, when the facade re-dials it.
    /// A foreign call's redirect — or one naming a call that is not
    /// outgoing — must not be followed.
    fn on_redirected(&mut self, id: u64, target: String) -> Vec<CallEffect> {
        if !self.owns(id) {
            return vec![];
        }
        if let CallState::Outgoing { redirect, .. } = &mut self.state {
            *redirect = Some(target);
        }
        vec![]
    }

    /// Whether an engine event concerns the call this machine tracks.
    ///
    /// An outgoing call has no id until the engine reports it (`Placed`), and
    /// an engine that hands out no ids at all — a test stub — never reports
    /// one, so the first event seen for the call we dialled adopts it: while
    /// dialling, a second incoming call is handled by its own `Incoming`
    /// input, not by this path.
    fn owns(&mut self, id: u64) -> bool {
        if let Some(mine) = self.id {
            return mine == id;
        }
        if matches!(self.state, CallState::Outgoing { .. }) {
            self.id = Some(id);
            return true;
        }
        false
    }

    fn on_incoming(&mut self, id: u64, peer: String) -> Vec<CallEffect> {
        match &self.state {
            // Free: ring.
            CallState::Idle | CallState::Ended(_) => {
                self.id = Some(id);
                self.peer = Some(peer);
                self.muted = false;
                self.state = CallState::Incoming;
                vec![]
            }
            // Already in a call: single-active-call rule — this call is not
            // ours, so it is named in the effect and the host either forwards
            // it on busy or rejects it with 486 (the current call, and its
            // peer, stay untouched).
            _ => vec![CallEffect::BusyReject { id }],
        }
    }

    fn on_answer(&mut self) -> Vec<CallEffect> {
        match &self.state {
            CallState::Incoming => {
                self.state = CallState::Active;
                vec![CallEffect::Answer]
            }
            _ => vec![],
        }
    }

    fn on_reject(&mut self) -> Vec<CallEffect> {
        match &self.state {
            CallState::Incoming => {
                self.state = CallState::Ended(CallEnd::Local);
                vec![CallEffect::Reject]
            }
            _ => vec![],
        }
    }

    fn on_hangup(&mut self) -> Vec<CallEffect> {
        // While a consultation is up the hang-up button targets it — it is
        // the newest call, the same one the engine's plain hangup picks —
        // so hanging up ends the consultation and returns call A to active,
        // exactly like cancel.
        if self.consult.is_some() && matches!(self.state, CallState::Held) {
            return self.on_transfer_cancel();
        }
        match &self.state {
            CallState::Outgoing { .. } | CallState::Active | CallState::Held => {
                self.state = CallState::Ended(CallEnd::Local);
                vec![CallEffect::Hangup]
            }
            _ => vec![],
        }
    }

    fn on_established(&mut self, id: u64) -> Vec<CallEffect> {
        // The consultation target answered: call A stays held, only the
        // bookkeeping changes — completing the transfer becomes offered.
        if let Some(c) = self.consult.as_mut() {
            if Some(id) == c.id() {
                // Dialing becomes Answered; a cancelling consultation (or
                // one already answered) keeps its state — a late
                // Established must not resurrect a cancelled call.
                if let Consultation::Dialing { peer, .. } = c {
                    *c = Consultation::Answered {
                        id,
                        peer: std::mem::take(peer),
                    };
                }
                return vec![];
            }
        }
        if !self.owns(id) {
            return vec![];
        }
        match &self.state {
            CallState::Outgoing { .. } | CallState::Incoming => {
                self.state = CallState::Active;
                vec![]
            }
            // Established confirmations for a call we already consider
            // active (answer was optimistic) are no-ops.
            CallState::Active => vec![],
            _ => vec![],
        }
    }

    fn on_ended(&mut self, id: u64, reason: String) -> Vec<CallEffect> {
        // An attended completion in flight: the consultation leg closing is
        // its far end being replaced — expected, and not the end of the
        // transfer. The primary leg's close owns the ending.
        if let Some(TransferStage::Complete { source }) = self.transfer {
            if id == source {
                return vec![];
            }
        }
        // The consultation call ending — user-cancelled (already resumed
        // call A; nothing to report), answered target hanging up (resume A
        // quietly), or the target never connecting (spec: show the failure,
        // release the consultation, call A is active again).
        if let Some(c) = &self.consult {
            if Some(id) == c.id() {
                debug_assert!(self.consult.is_some(), "consult was just matched");
                let Some(c) = self.consult.take() else {
                    return vec![];
                };
                return if c.cancelling() {
                    vec![]
                } else {
                    // Call A returns to active; a target that never
                    // connected also has its failure to show.
                    self.state = CallState::Active;
                    let mut effects = vec![CallEffect::Hold(false)];
                    if !c.answered() {
                        effects.push(CallEffect::Notice(reason));
                    }
                    effects
                };
            }
        }
        // A REFER of ours is out for the primary call: its close is the
        // transfer succeeding — baresip closes with "Call transfered"
        // (final sipfrag in sipsub_notify_handler, call.c) — which leaves
        // the app locally, unless the peer simply hung up mid-REFER, whose
        // reason is kept.
        if self.transfer.is_some() && Some(id) == self.id {
            self.transfer = None;
            self.consult = None;
            // Hanging up while the REFER is out already ended the call
            // locally; the close that follows is that same hang-up, not the
            // peer's, so the classification stays.
            if !matches!(self.state, CallState::Ended(_)) {
                let end = if reason == "Call transfered" {
                    CallEnd::Local
                } else {
                    CallEnd::Remote(reason)
                };
                self.state = CallState::Ended(end);
            }
            return vec![];
        }
        // A close for some other call (a second INVITE the engine was told
        // to divert or busy-reject, a call already forgotten) is not this
        // call ending. An unnamed outgoing call never adopts a close: the
        // engine names a call before it can close it, and the closes that
        // arrive while dialling are the diverted/rejected ones' own.
        if self.id.is_none() && matches!(self.state, CallState::Outgoing { .. }) {
            return vec![];
        }
        if !self.owns(id) {
            return vec![];
        }
        // Call A ending mid-consultation makes the transfer moot: release
        // the consultation call too, or it would ring on alone.
        let mut effects = vec![];
        if let Some(c) = self.consult.take() {
            if let (Some(b), false) = (c.id(), c.cancelling()) {
                effects.push(CallEffect::TransferCancel { id: b });
            }
        }
        // Classify by where the call was when the engine reported the end.
        // A call the user already ended locally is left alone — the engine
        // confirmation is stale.
        let end = match &self.state {
            CallState::Outgoing { .. } => Some(CallEnd::Failed(reason.into())),
            CallState::Incoming => Some(CallEnd::Missed),
            CallState::Active | CallState::Held => Some(CallEnd::Remote(reason)),
            CallState::Idle | CallState::Ended(_) => None,
        };
        match end {
            Some(end) => {
                self.state = CallState::Ended(end);
                effects
            }
            None => vec![],
        }
    }

    fn on_toggle_mute(&mut self) -> Vec<CallEffect> {
        match self.state {
            CallState::Active => {
                self.muted = !self.muted;
                vec![CallEffect::Mute(self.muted)]
            }
            _ => vec![],
        }
    }

    fn on_toggle_hold(&mut self) -> Vec<CallEffect> {
        // During an attended transfer the hold is the transfer's own (the
        // spec holds call A automatically); the user releasing it would
        // leave two calls talking at once.
        if self.consult.is_some() {
            return vec![];
        }
        match self.state {
            CallState::Active => {
                self.state = CallState::Held;
                vec![CallEffect::Hold(true)]
            }
            CallState::Held => {
                self.state = CallState::Active;
                vec![CallEffect::Hold(false)]
            }
            _ => vec![],
        }
    }

    fn on_dtmf(&mut self, digit: char) -> Vec<CallEffect> {
        if is_dtmf_digit(digit) && self.state == CallState::Active {
            vec![CallEffect::SendDtmf(digit)]
        } else {
            vec![]
        }
    }

    /// Blind transfer: a REFER on the active call's dialog naming the
    /// target (call-transfer spec). The call stays active and audible the
    /// whole time — the engine closes it only when the peer accepts, and a
    /// refusal comes back as [`CallInput::TransferFailed`].
    fn on_transfer(&mut self, target: String) -> Vec<CallEffect> {
        // One transfer at a time, and only for a call that is up: a
        // consultation has to be completed or cancelled first.
        if self.consult.is_some() || self.transfer.is_some() {
            return vec![];
        }
        match (&self.state, self.id) {
            (CallState::Active, Some(id)) => {
                self.transfer = Some(TransferStage::Blind);
                vec![CallEffect::Transfer { id, target }]
            }
            _ => vec![],
        }
    }

    /// Attended transfer, first half: place a consultation call to the
    /// target with call A held automatically (call-transfer spec).
    fn on_transfer_consult(&mut self, dest: String) -> Vec<CallEffect> {
        if self.consult.is_some() || self.transfer.is_some() {
            return vec![];
        }
        match &self.state {
            CallState::Active => {
                self.state = CallState::Held;
                self.consult = Some(Consultation::Dialing {
                    // Unnamed until the engine reports the call it created
                    // (`Placed`), like the primary dial.
                    id: None,
                    peer: dest.clone(),
                });
                vec![CallEffect::Hold(true), CallEffect::Dial(dest)]
            }
            _ => vec![],
        }
    }

    /// Attended transfer, second half: connect call A's peer to the
    /// consultation target (call-transfer spec "Completing the attended
    /// transfer"). Only offered once the target answered — before that
    /// there is nothing to hand over.
    fn on_transfer_complete(&mut self) -> Vec<CallEffect> {
        match (&self.state, &self.consult, self.transfer.is_some(), self.id) {
            // `Answered` carries the engine-named id by construction
            // (`Placed` lands before `Established`).
            (CallState::Held, Some(Consultation::Answered { id: b, .. }), false, Some(a)) => {
                let b = *b;
                self.transfer = Some(TransferStage::Complete { source: b });
                vec![CallEffect::TransferComplete { id: a, source: b }]
            }
            _ => vec![],
        }
    }

    /// Attended transfer, abort: hang the consultation call up by id and
    /// return call A to active (call-transfer spec "Cancel returns the
    /// first call"). The consultation's later close is swallowed — the user
    /// asked for it, so it is not a failure to report.
    fn on_transfer_cancel(&mut self) -> Vec<CallEffect> {
        // Nothing to cancel while a REFER is already out (its verdict
        // resolves the transfer), or twice.
        if self.transfer.is_some() {
            return vec![];
        }
        match self.consult.as_mut() {
            Some(c) => {
                if c.cancelling() {
                    return vec![];
                }
                let id = c.id();
                let peer = c.peer().to_string();
                *c = Consultation::Cancelling { id, peer };
                let mut effects = match id {
                    Some(id) => vec![CallEffect::TransferCancel { id }],
                    // The engine has not named the consultation yet (no
                    // poll between the dial and this cancel): the call is
                    // hung up the moment `Placed` binds it, or it would
                    // ring on after call A is back.
                    None => vec![],
                };
                effects.push(CallEffect::Hold(false));
                self.state = CallState::Active;
                effects
            }
            None => vec![],
        }
    }

    /// The engine refusing our REFER (or the transfer failing): the call
    /// stays live, so a blind transfer keeps its audio and a failed
    /// completion can be retried or cancelled — call A returns to active
    /// either way, with the reason shown.
    fn on_transfer_failed(&mut self, id: u64, reason: String) -> Vec<CallEffect> {
        // A stale failure for some other call is not ours to report.
        if Some(id) != self.id {
            return vec![];
        }
        match self.transfer.take() {
            Some(TransferStage::Blind) => vec![CallEffect::Notice(reason)],
            Some(TransferStage::Complete { .. }) => {
                self.state = CallState::Active;
                vec![CallEffect::Hold(false), CallEffect::Notice(reason)]
            }
            None => vec![],
        }
    }
}

impl Default for CallMachine {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests;
