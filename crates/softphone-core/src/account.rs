//! SIP account registration lifecycle (sip-account spec).
//!
//! Pure state machine: no engine, no I/O. Inputs are either UI intents or
//! engine events; outputs are effects the host (phone layer) must perform.
//! The spec's four states are always displayed to the user.
//!
//! Retry policy owned here, not by the engine: authentication failures
//! (401/403) never retry; network failures retry with exponential backoff
//! capped at [`RETRY_CAP`]. The machine also owns *when* the next attempt
//! is due ([`AccountRegistration::retry_at`]): time-sensitive inputs carry
//! the host's monotonic clock, and the host ticks, asks the machine, and
//! feeds [`RegInput::Retry`] or [`RegInput::DeferRetry`] back in. The
//! machine itself never fires on its own.

use std::time::{Duration, Instant};

/// Registration states the sip-account spec requires at all times.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AccountState {
    /// Not registered (nothing configured, or deliberately unregistered).
    Unregistered,
    /// A registration attempt is in flight.
    Registering,
    /// Registered; the account can place and receive calls.
    Registered,
    /// Last attempt failed; see [`RegFailure`].
    Failed(RegFailure),
}

/// Why registration failed. Drives the retry policy and the reason shown.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RegFailure {
    /// Server rejected the credentials (401/403 after the auth attempt).
    /// The system does not retry the same credentials.
    Authentication,
    /// Server unreachable (DNS failure, timeout, no route). Retried with
    /// exponential backoff capped at [`RETRY_CAP`].
    Unreachable,
}

impl RegFailure {
    /// User-facing reason text per the sip-account spec.
    pub fn reason(self) -> &'static str {
        match self {
            RegFailure::Authentication => "authentication failed",
            RegFailure::Unreachable => "server unreachable",
        }
    }
}

/// Inputs to the machine: UI/use-case intents and engine events.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RegInput {
    /// Register (or re-register) — app start, save, or manual retry after
    /// an authentication failure with fixed credentials.
    Register,
    /// Unregister — quit or the first half of an edit-account flow.
    Unregister,
    /// The host's retry check at `now`: fire an armed retry only if it is
    /// due by then.
    Retry(Instant),
    /// A retry is due but the line is busy at `now`: defer by
    /// [`RETRY_BASE`], staying failed, so the next due tick re-checks.
    DeferRetry(Instant),
    /// Engine event: a registration attempt started.
    Registering,
    /// Engine event: registration succeeded.
    Registered,
    /// Engine event: registration failed for the given reason at `now`
    /// (the host's clock, used to arm the retry due time).
    Failed { kind: RegFailure, now: Instant },
}

/// Effects the machine asks its host to perform.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RegEffect {
    /// Start registration through the engine (add/replace the account).
    StartRegister,
    /// Unregister through the engine (drop the account).
    Unregister,
}

/// Base backoff for the first retry; doubled per consecutive network failure.
pub const RETRY_BASE: Duration = Duration::from_secs(1);

/// Backoff ceiling: never wait longer than 5 minutes between attempts.
pub const RETRY_CAP: Duration = Duration::from_secs(300);

/// Exponential backoff for the n-th consecutive network failure (1-indexed):
/// 1s, 2s, 4s, ... capped at [`RETRY_CAP`].
pub fn retry_delay(failure: u32) -> Duration {
    let seconds = RETRY_BASE.as_secs() << failure.saturating_sub(1).min(63);
    Duration::from_secs(seconds.min(RETRY_CAP.as_secs()))
}

/// Account registration state machine. Host drives it with [`RegInput`]s and
/// performs the returned [`RegEffect`]s; state stays visible via
/// [`AccountRegistration::state`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AccountRegistration {
    state: AccountState,
    /// Consecutive network failures; drives the backoff. Reset on success,
    /// authentication failure, or a fresh [`RegInput::Register`].
    network_failures: u32,
    /// When the next retry attempt is due. Armed only in
    /// `Failed(RegFailure::Unreachable)`; every transition out of that
    /// state clears it, so it can never fire stale.
    retry_at: Option<Instant>,
    /// Failure kind of the current refusal/outage. Kept across automatic
    /// retry attempts (which pass through Registering) so a retry that
    /// fails the same way is still the same refusal, and cleared on
    /// success, a fresh Register, or Unregister.
    refusal: Option<RegFailure>,
    /// Refusal the host has not been told about yet.
    unannounced_refusal: Option<RegFailure>,
}

impl AccountRegistration {
    /// Start unregistered.
    pub fn new() -> Self {
        Self {
            state: AccountState::Unregistered,
            network_failures: 0,
            retry_at: None,
            refusal: None,
            unannounced_refusal: None,
        }
    }

    /// Current state — always one of the four spec states.
    pub fn state(&self) -> AccountState {
        self.state
    }

    /// When the next retry attempt is due, if one is armed. The host asks
    /// this on each tick instead of keeping a parallel timer.
    pub fn retry_at(&self) -> Option<Instant> {
        self.retry_at
    }

    /// Take the refusal the host still has to announce, if any: set on the
    /// first failure of an outage or when the failure kind changes, never
    /// on an automatic retry that repeats the same kind.
    pub fn take_unannounced_refusal(&mut self) -> Option<RegFailure> {
        self.unannounced_refusal.take()
    }

    /// Feed one input; returns the effects the host must perform.
    pub fn step(&mut self, input: RegInput) -> Vec<RegEffect> {
        match input {
            RegInput::Register => match self.state {
                AccountState::Registering => vec![],
                AccountState::Registered | AccountState::Unregistered | AccountState::Failed(_) => {
                    self.network_failures = 0;
                    self.retry_at = None;
                    self.refusal = None;
                    self.unannounced_refusal = None;
                    self.state = AccountState::Registering;
                    vec![RegEffect::StartRegister]
                }
            },
            RegInput::Unregister => match self.state {
                AccountState::Unregistered => {
                    self.refusal = None;
                    self.unannounced_refusal = None;
                    vec![]
                }
                AccountState::Registering | AccountState::Registered | AccountState::Failed(_) => {
                    self.network_failures = 0;
                    self.retry_at = None;
                    self.refusal = None;
                    self.unannounced_refusal = None;
                    self.state = AccountState::Unregistered;
                    vec![RegEffect::Unregister]
                }
            },
            RegInput::Retry(now) => match self.state {
                // Only an armed, due network-failure retry fires; anything
                // else (stale, early, or another failure kind) is ignored
                // and the due time stays armed.
                AccountState::Failed(RegFailure::Unreachable)
                    if self.retry_at.is_some_and(|at| now >= at) =>
                {
                    self.retry_at = None;
                    self.state = AccountState::Registering;
                    vec![RegEffect::StartRegister]
                }
                _ => vec![],
            },
            RegInput::DeferRetry(now) => match self.state {
                // Only a due retry defers (the busy-line answer to a fired
                // tick). Early, it is a no-op and the due time stays armed —
                // the same guard `Retry` carries.
                AccountState::Failed(RegFailure::Unreachable)
                    if self.retry_at.is_some_and(|at| now >= at) =>
                {
                    self.retry_at = Some(now + RETRY_BASE);
                    vec![]
                }
                _ => vec![],
            },
            RegInput::Registering => {
                self.retry_at = None;
                self.state = AccountState::Registering;
                vec![]
            }
            RegInput::Registered => {
                self.network_failures = 0;
                self.retry_at = None;
                self.refusal = None;
                self.unannounced_refusal = None;
                self.state = AccountState::Registered;
                vec![]
            }
            RegInput::Failed { kind, now } => {
                if self.refusal != Some(kind) {
                    self.refusal = Some(kind);
                    self.unannounced_refusal = Some(kind);
                }
                match kind {
                    RegFailure::Authentication => {
                        self.network_failures = 0;
                        self.retry_at = None;
                        self.state = AccountState::Failed(RegFailure::Authentication);
                        vec![]
                    }
                    RegFailure::Unreachable => {
                        self.network_failures = self.network_failures.saturating_add(1);
                        let delay = retry_delay(self.network_failures);
                        self.retry_at = Some(now + delay);
                        self.state = AccountState::Failed(RegFailure::Unreachable);
                        vec![]
                    }
                }
            }
        }
    }
}

impl Default for AccountRegistration {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn machine() -> AccountRegistration {
        AccountRegistration::new()
    }

    #[test]
    fn starts_unregistered() {
        assert_eq!(machine().state(), AccountState::Unregistered);
        assert_eq!(machine().retry_at(), None);
    }

    #[test]
    fn register_starts_an_attempt() {
        let mut m = machine();
        assert_eq!(m.step(RegInput::Register), vec![RegEffect::StartRegister]);
        assert_eq!(m.state(), AccountState::Registering);
    }

    #[test]
    fn register_while_registering_is_a_noop() {
        let mut m = machine();
        m.step(RegInput::Register);
        assert_eq!(m.step(RegInput::Register), vec![]);
        assert_eq!(m.state(), AccountState::Registering);
    }

    #[test]
    fn engine_echo_of_registering_keeps_state() {
        let mut m = machine();
        m.step(RegInput::Register);
        assert_eq!(m.step(RegInput::Registering), vec![]);
        assert_eq!(m.state(), AccountState::Registering);
    }

    #[test]
    fn success_reaches_registered_and_resets_backoff() {
        let t0 = Instant::now();
        let mut m = machine();
        // Two network failures first, so the backoff counter is nonzero.
        // Delays: 1s, then 2s.
        m.step(RegInput::Register);
        m.step(RegInput::Failed {
            kind: RegFailure::Unreachable,
            now: t0,
        });
        m.step(RegInput::Retry(t0 + Duration::from_secs(1)));
        m.step(RegInput::Failed {
            kind: RegFailure::Unreachable,
            now: t0 + Duration::from_secs(1),
        });
        m.step(RegInput::Retry(t0 + Duration::from_secs(3)));
        assert_eq!(m.network_failures, 2);

        assert_eq!(m.step(RegInput::Registered), vec![]);
        assert_eq!(m.state(), AccountState::Registered);
        assert_eq!(m.network_failures, 0);
        assert_eq!(m.retry_at(), None);
    }

    #[test]
    fn registered_event_from_any_state_registers() {
        let mut m = machine();
        assert_eq!(m.step(RegInput::Registered), vec![]);
        assert_eq!(m.state(), AccountState::Registered);
    }

    #[test]
    fn auth_failure_fails_without_retry() {
        let t0 = Instant::now();
        let mut m = machine();
        m.step(RegInput::Register);
        let effects = m.step(RegInput::Failed {
            kind: RegFailure::Authentication,
            now: t0,
        });
        assert_eq!(effects, vec![], "auth failure must not arm a retry");
        assert_eq!(m.state(), AccountState::Failed(RegFailure::Authentication));
        assert_eq!(m.retry_at(), None, "auth failure arms no due time");

        // A stale/erroneous retry must not resurrect registration.
        assert_eq!(
            m.step(RegInput::Retry(t0 + Duration::from_secs(3600))),
            vec![]
        );
        assert_eq!(m.state(), AccountState::Failed(RegFailure::Authentication));
    }

    #[test]
    fn auth_failure_reason_text() {
        assert_eq!(RegFailure::Authentication.reason(), "authentication failed");
        assert_eq!(RegFailure::Unreachable.reason(), "server unreachable");
    }

    #[test]
    fn auth_failure_then_manual_register_retries() {
        let mut m = machine();
        m.step(RegInput::Register);
        m.step(RegInput::Failed {
            kind: RegFailure::Authentication,
            now: Instant::now(),
        });
        // User fixes credentials and saves again.
        assert_eq!(m.step(RegInput::Register), vec![RegEffect::StartRegister]);
        assert_eq!(m.state(), AccountState::Registering);
    }

    #[test]
    fn first_network_failure_arms_retry_at_base_delay() {
        let t0 = Instant::now();
        let mut m = machine();
        m.step(RegInput::Register);
        assert_eq!(
            m.step(RegInput::Failed {
                kind: RegFailure::Unreachable,
                now: t0,
            }),
            vec![]
        );
        assert_eq!(m.state(), AccountState::Failed(RegFailure::Unreachable));
        assert_eq!(m.retry_at(), Some(t0 + Duration::from_secs(1)));
    }

    #[test]
    fn retry_timer_restarts_registration() {
        let t0 = Instant::now();
        let mut m = machine();
        m.step(RegInput::Register);
        m.step(RegInput::Failed {
            kind: RegFailure::Unreachable,
            now: t0,
        });
        assert_eq!(
            m.step(RegInput::Retry(t0 + Duration::from_secs(1))),
            vec![RegEffect::StartRegister]
        );
        assert_eq!(m.state(), AccountState::Registering);
        assert_eq!(m.retry_at(), None);
    }

    #[test]
    fn repeated_network_failures_back_off_exponentially() {
        let mut now = Instant::now();
        let mut m = machine();
        m.step(RegInput::Register);
        for delay in [1u64, 2, 4, 8, 16, 32] {
            m.step(RegInput::Failed {
                kind: RegFailure::Unreachable,
                now,
            });
            let due = now + Duration::from_secs(delay);
            assert_eq!(m.retry_at(), Some(due), "delay {delay}s");
            assert_eq!(m.step(RegInput::Retry(due)), vec![RegEffect::StartRegister]);
            now = due;
        }
        // 7th failure: delays were 1,2,4,8,16,32 -> next is 64s.
        m.step(RegInput::Failed {
            kind: RegFailure::Unreachable,
            now,
        });
        assert_eq!(m.retry_at(), Some(now + Duration::from_secs(64)));
        assert_eq!(m.network_failures, 7);
        assert_eq!(m.state(), AccountState::Failed(RegFailure::Unreachable));

        // The armed retry restarts registration when it fires.
        assert_eq!(
            m.step(RegInput::Retry(now + Duration::from_secs(64))),
            vec![RegEffect::StartRegister]
        );
    }

    #[test]
    fn backoff_is_capped_at_five_minutes() {
        assert_eq!(retry_delay(1), Duration::from_secs(1));
        assert_eq!(retry_delay(2), Duration::from_secs(2));
        assert_eq!(retry_delay(3), Duration::from_secs(4));
        assert_eq!(retry_delay(10), RETRY_CAP);
        assert_eq!(
            retry_delay(10_000),
            RETRY_CAP,
            "must never overflow or exceed cap"
        );
    }

    #[test]
    fn success_resets_future_backoff() {
        let t0 = Instant::now();
        let mut m = machine();
        m.step(RegInput::Register);
        m.step(RegInput::Failed {
            kind: RegFailure::Unreachable,
            now: t0,
        });
        m.step(RegInput::Retry(t0 + Duration::from_secs(1)));
        m.step(RegInput::Failed {
            kind: RegFailure::Unreachable,
            now: t0 + Duration::from_secs(1),
        });
        m.step(RegInput::Retry(t0 + Duration::from_secs(3)));
        m.step(RegInput::Registered);

        let now = t0 + Duration::from_secs(3);
        m.step(RegInput::Register);
        m.step(RegInput::Failed {
            kind: RegFailure::Unreachable,
            now,
        });
        assert_eq!(m.retry_at(), Some(now + Duration::from_secs(1)));
    }

    #[test]
    fn re_register_while_registered_restarts() {
        // Edit-account flow: replace the live registration.
        let mut m = machine();
        m.step(RegInput::Register);
        m.step(RegInput::Registered);
        assert_eq!(m.step(RegInput::Register), vec![RegEffect::StartRegister]);
        assert_eq!(m.state(), AccountState::Registering);
    }

    #[test]
    fn unregister_from_registered_goes_unregistered() {
        let mut m = machine();
        m.step(RegInput::Register);
        m.step(RegInput::Registered);
        assert_eq!(m.step(RegInput::Unregister), vec![RegEffect::Unregister]);
        assert_eq!(m.state(), AccountState::Unregistered);
    }

    #[test]
    fn unregister_from_failed_clears_the_account() {
        let mut m = machine();
        m.step(RegInput::Register);
        m.step(RegInput::Failed {
            kind: RegFailure::Unreachable,
            now: Instant::now(),
        });
        assert_eq!(m.step(RegInput::Unregister), vec![RegEffect::Unregister]);
        assert_eq!(m.state(), AccountState::Unregistered);
        assert_eq!(m.retry_at(), None, "unregister disarms the retry");
    }

    #[test]
    fn unregister_while_unregistered_is_a_noop() {
        let mut m = machine();
        assert_eq!(m.step(RegInput::Unregister), vec![]);
        assert_eq!(m.state(), AccountState::Unregistered);
    }

    #[test]
    fn stale_retry_while_registering_is_ignored() {
        let mut m = machine();
        m.step(RegInput::Register);
        // A retry timer from a previous failure fires after a manual restart.
        assert_eq!(m.step(RegInput::Retry(Instant::now())), vec![]);
        assert_eq!(m.state(), AccountState::Registering);
    }

    #[test]
    fn edit_flow_survives_authentication_reset() {
        // After two network failures, an auth failure resets the counter; a
        // fresh register must start from base backoff again.
        let t0 = Instant::now();
        let mut m = machine();
        m.step(RegInput::Register);
        m.step(RegInput::Failed {
            kind: RegFailure::Unreachable,
            now: t0,
        });
        m.step(RegInput::Retry(t0 + Duration::from_secs(1)));
        m.step(RegInput::Failed {
            kind: RegFailure::Unreachable,
            now: t0 + Duration::from_secs(1),
        });
        m.step(RegInput::Retry(t0 + Duration::from_secs(3)));
        m.step(RegInput::Failed {
            kind: RegFailure::Authentication,
            now: t0 + Duration::from_secs(3),
        });
        assert_eq!(m.network_failures, 0);
        assert_eq!(m.retry_at(), None);

        let now = t0 + Duration::from_secs(3);
        m.step(RegInput::Register);
        m.step(RegInput::Failed {
            kind: RegFailure::Unreachable,
            now,
        });
        assert_eq!(m.retry_at(), Some(now + Duration::from_secs(1)));
    }

    #[test]
    fn retry_before_due_is_ignored_and_stays_armed() {
        let t0 = Instant::now();
        let mut m = machine();
        m.step(RegInput::Register);
        m.step(RegInput::Failed {
            kind: RegFailure::Unreachable,
            now: t0,
        });
        assert_eq!(m.retry_at(), Some(t0 + Duration::from_secs(1)));

        // The host ticks early: no attempt, and the due time is untouched.
        assert_eq!(m.step(RegInput::Retry(t0)), vec![]);
        assert_eq!(m.state(), AccountState::Failed(RegFailure::Unreachable));
        assert_eq!(m.retry_at(), Some(t0 + Duration::from_secs(1)));

        assert_eq!(
            m.step(RegInput::Retry(t0 + Duration::from_secs(1))),
            vec![RegEffect::StartRegister]
        );
        assert_eq!(m.retry_at(), None, "firing consumes the armed retry");
    }

    #[test]
    fn busy_line_defers_retry_by_one_base_check() {
        // A due retry on a busy line must not rebuild the account (the real
        // engine destroys its calls with the old UA): the machine rearms
        // its due time one base check out and stays failed.
        let t0 = Instant::now();
        let mut m = machine();
        m.step(RegInput::Register);
        m.step(RegInput::Failed {
            kind: RegFailure::Unreachable,
            now: t0,
        });
        let due = t0 + Duration::from_secs(1);

        assert_eq!(m.step(RegInput::DeferRetry(due)), vec![]);
        assert_eq!(m.state(), AccountState::Failed(RegFailure::Unreachable));
        assert_eq!(m.retry_at(), Some(due + RETRY_BASE));

        // The original due time no longer fires; the deferred one does.
        assert_eq!(m.step(RegInput::Retry(due)), vec![]);
        assert_eq!(
            m.step(RegInput::Retry(due + RETRY_BASE)),
            vec![RegEffect::StartRegister]
        );
    }

    #[test]
    fn defer_before_due_is_a_noop_and_due_defer_rearms_by_base() {
        // Ticket #42 review: DeferRetry is the busy-line answer to a *due*
        // retry. Fed early it must not move the due time (that would let a
        // stray early tick postpone — or, with a later clock, keep pushing —
        // the armed attempt); fed at/after due it rearms by RETRY_BASE.
        let t0 = Instant::now();
        let mut m = machine();
        m.step(RegInput::Register);
        m.step(RegInput::Failed {
            kind: RegFailure::Unreachable,
            now: t0,
        });
        let due = t0 + Duration::from_secs(1);
        assert_eq!(m.retry_at(), Some(due));

        assert_eq!(
            m.step(RegInput::DeferRetry(t0 + Duration::from_millis(500))),
            vec![]
        );
        assert_eq!(m.state(), AccountState::Failed(RegFailure::Unreachable));
        assert_eq!(
            m.retry_at(),
            Some(due),
            "early defer leaves due time unchanged"
        );

        assert_eq!(m.step(RegInput::DeferRetry(due)), vec![]);
        assert_eq!(m.retry_at(), Some(due + RETRY_BASE));
    }
}
