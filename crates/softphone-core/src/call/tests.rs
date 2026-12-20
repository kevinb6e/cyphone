use super::*;

fn machine() -> CallMachine {
    CallMachine::new()
}

/// Helper: get a machine into the active state with an incoming call.
fn active_incoming() -> CallMachine {
    let mut m = machine();
    m.step(CallInput::Incoming {
        id: 1,
        peer: "sip:alice@example.com".into(),
    });
    m.step(CallInput::Answer);
    assert_eq!(m.state(), &CallState::Active);
    m
}

#[test]
fn starts_idle() {
    let m = machine();
    assert_eq!(m.state(), &CallState::Idle);
    assert_eq!(m.peer(), None);
}

// ---- Outgoing calls (spec: "Call answered", "Call rejected/unreachable")

#[test]
fn dial_goes_outgoing_with_peer() {
    let mut m = machine();
    assert_eq!(
        m.step(CallInput::Dial("sip:bob@example.com".into())),
        vec![CallEffect::Dial("sip:bob@example.com".into())]
    );
    assert_eq!(
        m.state(),
        &CallState::Outgoing {
            ringing: false,
            redirect: None
        }
    );
    assert_eq!(m.peer(), Some("sip:bob@example.com"));
}

#[test]
fn outgoing_call_answered_becomes_active() {
    let mut m = machine();
    m.step(CallInput::Dial("sip:bob@example.com".into()));
    // No `Placed` here: the first event for the dial we started adopts
    // its id, which is how an engine without per-call ids still works.
    assert_eq!(m.step(CallInput::Established { id: 1 }), vec![]);
    assert_eq!(m.state(), &CallState::Active);
}

#[test]
fn outgoing_call_rejected_ends_with_sip_reason() {
    let mut m = machine();
    m.step(CallInput::Dial("sip:bob@example.com".into()));
    m.step(CallInput::Placed { id: 1 });
    assert_eq!(
        m.step(CallInput::Ended {
            id: 1,
            reason: "486 Busy Here".into()
        }),
        vec![]
    );
    assert_eq!(
        m.state(),
        &CallState::Ended(CallEnd::Failed("486 Busy Here".into()))
    );
}

#[test]
fn outgoing_call_unreachable_ends_with_reason() {
    let mut m = machine();
    m.step(CallInput::Dial("sip:bob@nowhere.invalid".into()));
    m.step(CallInput::Placed { id: 1 });
    m.step(CallInput::Ended {
        id: 1,
        reason: "Connection timed out".into(),
    });
    assert_eq!(
        m.state(),
        &CallState::Ended(CallEnd::Failed("Connection timed out".into()))
    );
}

#[test]
fn a_foreign_close_does_not_end_the_call_being_dialled() {
    // The engine closes the INVITE this machine diverted or busy-rejected
    // before it names the user's own dial; that close is not this call
    // ending, or the live dial would show as failed and hang-up a no-op.
    let mut m = machine();
    m.step(CallInput::Dial("sip:bob@example.com".into()));
    assert_eq!(
        m.step(CallInput::Ended {
            id: 7,
            reason: "normal".into()
        }),
        vec![]
    );
    assert_eq!(
        m.state(),
        &CallState::Outgoing {
            ringing: false,
            redirect: None
        }
    );
    m.step(CallInput::Placed { id: 8 });
    assert_eq!(m.id(), Some(8));
}

#[test]
fn hanging_up_during_a_refer_keeps_the_local_end_class() {
    let mut m = active_incoming();
    m.step(CallInput::Transfer("sip:bob@example.com".into()));
    m.step(CallInput::Hangup);
    m.step(CallInput::Ended {
        id: 1,
        reason: "Call terminated".into(),
    });
    assert_eq!(m.state(), &CallState::Ended(CallEnd::Local));
}

// ---- Far-end ringing marker (outgoing-call-ringback change: the 180)

#[test]
fn ringing_marks_the_outgoing_call_until_it_leaves_that_state() {
    let mut m = machine();
    m.step(CallInput::Dial("sip:bob@example.com".into()));
    m.step(CallInput::Placed { id: 1 });
    // Dialing alone is not ringing: no 180 yet, no marker.
    assert_eq!(
        m.state(),
        &CallState::Outgoing {
            ringing: false,
            redirect: None
        }
    );
    assert_eq!(m.step(CallInput::Ringing { id: 1 }), vec![]);
    assert_eq!(
        m.state(),
        &CallState::Outgoing {
            ringing: true,
            redirect: None
        }
    );
    // Answered: the marker goes away with the `outgoing` state.
    assert_eq!(m.step(CallInput::Established { id: 1 }), vec![]);
    assert_eq!(m.state(), &CallState::Active);
}

#[test]
fn progress_clears_the_ringing_marker() {
    // A 183 with SDP means the network's own audio is the signal, so the
    // local ringback must stop even though the call is still outgoing.
    let mut m = machine();
    m.step(CallInput::Dial("sip:bob@example.com".into()));
    m.step(CallInput::Placed { id: 1 });
    m.step(CallInput::Ringing { id: 1 });
    assert_eq!(
        m.state(),
        &CallState::Outgoing {
            ringing: true,
            redirect: None
        }
    );
    assert_eq!(m.step(CallInput::Progress { id: 1 }), vec![]);
    assert_eq!(
        m.state(),
        &CallState::Outgoing {
            ringing: false,
            redirect: None
        }
    );
}

#[test]
fn ringing_for_a_foreign_call_is_ignored() {
    let mut m = machine();
    m.step(CallInput::Dial("sip:bob@example.com".into()));
    m.step(CallInput::Placed { id: 1 });
    assert_eq!(m.step(CallInput::Ringing { id: 9 }), vec![]);
    assert_eq!(
        m.state(),
        &CallState::Outgoing {
            ringing: false,
            redirect: None
        }
    );
}

#[test]
fn close_while_ringing_ends_failed() {
    let mut m = machine();
    m.step(CallInput::Dial("sip:bob@example.com".into()));
    m.step(CallInput::Placed { id: 1 });
    m.step(CallInput::Ringing { id: 1 });
    assert_eq!(
        m.step(CallInput::Ended {
            id: 1,
            reason: "603 Decline".into()
        }),
        vec![]
    );
    assert_eq!(
        m.state(),
        &CallState::Ended(CallEnd::Failed("603 Decline".into()))
    );
}

#[test]
fn hangup_while_ringing_ends_locally() {
    let mut m = machine();
    m.step(CallInput::Dial("sip:bob@example.com".into()));
    m.step(CallInput::Placed { id: 1 });
    m.step(CallInput::Ringing { id: 1 });
    assert_eq!(m.step(CallInput::Hangup), vec![CallEffect::Hangup]);
    assert_eq!(m.state(), &CallState::Ended(CallEnd::Local));
}

// ---- Incoming calls (spec: answer / reject / missed)

#[test]
fn incoming_rings_with_peer() {
    let mut m = machine();
    assert_eq!(
        m.step(CallInput::Incoming {
            id: 1,
            peer: "sip:alice@example.com".into(),
        }),
        vec![],
        "ringing itself needs no engine effect"
    );
    assert_eq!(m.state(), &CallState::Incoming);
    assert_eq!(m.peer(), Some("sip:alice@example.com"));
}

#[test]
fn incoming_answered_becomes_active() {
    let mut m = machine();
    m.step(CallInput::Incoming {
        id: 1,
        peer: "sip:alice@example.com".into(),
    });
    assert_eq!(m.step(CallInput::Answer), vec![CallEffect::Answer]);
    assert_eq!(m.state(), &CallState::Active);
    assert_eq!(m.peer(), Some("sip:alice@example.com"));
}

#[test]
fn incoming_answered_established_confirmation_is_noop() {
    let mut m = active_incoming();
    assert_eq!(m.step(CallInput::Established { id: 1 }), vec![]);
    assert_eq!(m.state(), &CallState::Active);
}

#[test]
fn incoming_rejected_ends_locally() {
    let mut m = machine();
    m.step(CallInput::Incoming {
        id: 1,
        peer: "sip:alice@example.com".into(),
    });
    assert_eq!(m.step(CallInput::Reject), vec![CallEffect::Reject]);
    assert_eq!(m.state(), &CallState::Ended(CallEnd::Local));
}

#[test]
fn reject_engine_confirmation_is_ignored() {
    // After a local reject the engine's CALL_CLOSED arrives; it must
    // not rewrite the "local" end into a missed call.
    let mut m = machine();
    m.step(CallInput::Incoming {
        id: 1,
        peer: "sip:alice@example.com".into(),
    });
    m.step(CallInput::Reject);
    assert_eq!(
        m.step(CallInput::Ended {
            id: 1,
            reason: "Call terminated".into()
        }),
        vec![]
    );
    assert_eq!(m.state(), &CallState::Ended(CallEnd::Local));
}

#[test]
fn unanswered_incoming_is_missed() {
    let mut m = machine();
    m.step(CallInput::Incoming {
        id: 1,
        peer: "sip:alice@example.com".into(),
    });
    assert_eq!(
        m.step(CallInput::Ended {
            id: 1,
            reason: "Call terminated".into()
        }),
        vec![]
    );
    assert_eq!(m.state(), &CallState::Ended(CallEnd::Missed));
}

// ---- In-call controls (spec: mute / hold / DTMF)

#[test]
fn mute_toggles_only_while_active() {
    let mut m = active_incoming();
    assert_eq!(m.step(CallInput::ToggleMute), vec![CallEffect::Mute(true)]);
    assert!(m.muted());
    assert_eq!(m.step(CallInput::ToggleMute), vec![CallEffect::Mute(false)]);
    assert!(!m.muted());
}

#[test]
fn mute_ignored_outside_active_call() {
    let mut m = machine();
    assert_eq!(m.step(CallInput::ToggleMute), vec![]);
    assert!(!m.muted());
    m.step(CallInput::Incoming {
        id: 1,
        peer: "sip:alice@example.com".into(),
    });
    assert_eq!(m.step(CallInput::ToggleMute), vec![], "ringing: no mute");
}

#[test]
fn hold_and_resume_round_trip() {
    let mut m = active_incoming();
    assert_eq!(m.step(CallInput::ToggleHold), vec![CallEffect::Hold(true)]);
    assert_eq!(m.state(), &CallState::Held);
    assert_eq!(m.step(CallInput::ToggleHold), vec![CallEffect::Hold(false)]);
    assert_eq!(m.state(), &CallState::Active);
}

#[test]
fn hold_ignored_without_active_call() {
    let mut m = machine();
    m.step(CallInput::Incoming {
        id: 1,
        peer: "sip:alice@example.com".into(),
    });
    assert_eq!(m.step(CallInput::ToggleHold), vec![]);
    assert_eq!(m.state(), &CallState::Incoming);
}

#[test]
fn dtmf_sent_while_active_only() {
    let mut m = active_incoming();
    assert_eq!(
        m.step(CallInput::Dtmf('5')),
        vec![CallEffect::SendDtmf('5')]
    );
    assert_eq!(
        m.step(CallInput::Dtmf('*')),
        vec![CallEffect::SendDtmf('*')]
    );
    assert_eq!(
        m.step(CallInput::Dtmf('#')),
        vec![CallEffect::SendDtmf('#')]
    );
}

#[test]
fn dtmf_ignored_when_held_or_invalid() {
    let mut m = active_incoming();
    m.step(CallInput::ToggleHold);
    assert_eq!(m.step(CallInput::Dtmf('5')), vec![], "held: no DTMF");

    let mut m = active_incoming();
    assert_eq!(m.step(CallInput::Dtmf('a')), vec![], "invalid digit");
    assert_eq!(m.step(CallInput::Dtmf('\n')), vec![]);
}

// ---- Single active call (spec: second caller gets busy)

#[test]
fn second_incoming_while_active_gets_486_and_keeps_call() {
    let mut m = active_incoming();
    assert_eq!(
        m.step(CallInput::Incoming {
            id: 2,
            peer: "sip:carol@example.com".into()
        }),
        vec![CallEffect::BusyReject { id: 2 }]
    );
    assert_eq!(
        m.state(),
        &CallState::Active,
        "the active call must be unaffected"
    );
    assert_eq!(
        m.peer(),
        Some("sip:alice@example.com"),
        "peer must stay the first caller"
    );
}

#[test]
fn second_incoming_while_outgoing_gets_486() {
    let mut m = machine();
    m.step(CallInput::Dial("sip:bob@example.com".into()));
    assert_eq!(
        m.step(CallInput::Incoming {
            id: 2,
            peer: "sip:carol@example.com".into()
        }),
        vec![CallEffect::BusyReject { id: 2 }]
    );
    assert_eq!(
        m.state(),
        &CallState::Outgoing {
            ringing: false,
            redirect: None
        }
    );
}

#[test]
fn dial_while_active_is_rejected() {
    let mut m = active_incoming();
    assert_eq!(
        m.step(CallInput::Dial("sip:bob@example.com".into())),
        vec![]
    );
    assert_eq!(m.state(), &CallState::Active);
}

// ---- Hangup and redial

#[test]
fn hangup_active_ends_locally() {
    let mut m = active_incoming();
    assert_eq!(m.step(CallInput::Hangup), vec![CallEffect::Hangup]);
    assert_eq!(m.state(), &CallState::Ended(CallEnd::Local));
}

#[test]
fn hangup_outgoing_cancels() {
    let mut m = machine();
    m.step(CallInput::Dial("sip:bob@example.com".into()));
    assert_eq!(m.step(CallInput::Hangup), vec![CallEffect::Hangup]);
    assert_eq!(m.state(), &CallState::Ended(CallEnd::Local));
}

#[test]
fn remote_hangup_on_active_call() {
    let mut m = active_incoming();
    assert_eq!(
        m.step(CallInput::Ended {
            id: 1,
            reason: "Call terminated".into()
        }),
        vec![]
    );
    assert_eq!(
        m.state(),
        &CallState::Ended(CallEnd::Remote("Call terminated".into()))
    );
}

#[test]
fn hangup_when_idle_is_noop() {
    let mut m = machine();
    assert_eq!(m.step(CallInput::Hangup), vec![]);
    assert_eq!(m.state(), &CallState::Idle);
}

#[test]
fn redial_after_call_ends() {
    let mut m = active_incoming();
    m.step(CallInput::Hangup);
    assert_eq!(
        m.step(CallInput::Dial("sip:bob@example.com".into())),
        vec![CallEffect::Dial("sip:bob@example.com".into())]
    );
    assert_eq!(
        m.state(),
        &CallState::Outgoing {
            ringing: false,
            redirect: None
        }
    );
}

#[test]
fn answer_without_incoming_is_noop() {
    let mut m = machine();
    assert_eq!(m.step(CallInput::Answer), vec![]);
    assert_eq!(m.state(), &CallState::Idle);
}

#[test]
fn reject_without_incoming_is_noop() {
    let mut m = active_incoming();
    m.step(CallInput::ToggleHold);
    assert_eq!(m.step(CallInput::Reject), vec![], "held: not ringing");
    assert_eq!(m.state(), &CallState::Held);
}

// ---- Per-call identity (forwarding needs to name calls apart)

#[test]
fn dial_adopts_the_id_the_engine_reports() {
    let mut m = machine();
    m.step(CallInput::Dial("sip:bob@example.com".into()));
    assert_eq!(m.id(), None, "the call is unnamed until the engine says");
    assert_eq!(m.step(CallInput::Placed { id: 7 }), vec![]);
    assert_eq!(m.id(), Some(7));
    // The engine's own progress now belongs to this machine's call.
    assert_eq!(m.step(CallInput::Established { id: 7 }), vec![]);
    assert_eq!(m.state(), &CallState::Active);
}

#[test]
fn established_for_another_call_is_ignored() {
    // A second INVITE the app diverted/rejected must never take over the
    // call that is up: its events carry a different id.
    let mut m = active_incoming();
    assert_eq!(m.step(CallInput::Established { id: 99 }), vec![]);
    assert_eq!(m.state(), &CallState::Active, "still our call");
    assert_eq!(m.id(), Some(1));
    assert_eq!(
        m.step(CallInput::Ended {
            id: 99,
            reason: "gone".into()
        }),
        vec![]
    );
    assert_eq!(
        m.state(),
        &CallState::Active,
        "another call ending must not end this one"
    );
}

#[test]
fn incoming_rings_under_its_own_id() {
    let mut m = machine();
    m.step(CallInput::Incoming {
        id: 4,
        peer: "sip:alice@example.com".into(),
    });
    assert_eq!(m.id(), Some(4), "the ringing call is nameable");
}

// ---- Transfers (call-transfer spec: blind, attended, cancel, recovery)

/// Helper: call A (`id` 1) active, with a consultation call B (`id` 2)
/// placed and — when `answered` — picked up by the target.
fn with_consultation(answered: bool) -> CallMachine {
    let mut m = active_incoming();
    m.step(CallInput::TransferConsult("sip:bob@example.com".into()));
    m.step(CallInput::Placed { id: 2 });
    if answered {
        m.step(CallInput::Established { id: 2 });
    }
    assert_eq!(m.state(), &CallState::Held, "call A is held automatically");
    m
}

#[test]
fn blind_transfer_sends_refer_and_ends_locally_on_accept() {
    let mut m = active_incoming();
    assert_eq!(
        m.step(CallInput::Transfer("sip:bob@example.com".into())),
        vec![CallEffect::Transfer {
            id: 1,
            target: "sip:bob@example.com".into()
        }]
    );
    // The call stays active and audible until the peer answers the
    // REFER; the accepted transfer closes it locally, not as a remote
    // hangup ("Call transfered" is baresip's final sipfrag text).
    assert_eq!(m.state(), &CallState::Active);
    assert_eq!(
        m.step(CallInput::Ended {
            id: 1,
            reason: "Call transfered".into()
        }),
        vec![]
    );
    assert_eq!(m.state(), &CallState::Ended(CallEnd::Local));
}

#[test]
fn blind_transfer_refused_keeps_the_call_active() {
    let mut m = active_incoming();
    m.step(CallInput::Transfer("sip:bob@example.com".into()));
    assert_eq!(
        m.step(CallInput::TransferFailed {
            id: 1,
            reason: "486 Busy Here".into()
        }),
        vec![CallEffect::Notice("486 Busy Here".into())]
    );
    assert_eq!(m.state(), &CallState::Active, "call stays active");
}

#[test]
fn blind_transfer_needs_an_active_unconsulted_call() {
    // Held by hand: no blind transfer (spec: during an active call).
    let mut m = active_incoming();
    m.step(CallInput::ToggleHold);
    assert_eq!(m.step(CallInput::Transfer("sip:x@y".into())), vec![]);
    // During a consultation the transfer must be completed or cancelled.
    let mut m = with_consultation(true);
    assert_eq!(m.step(CallInput::Transfer("sip:x@y".into())), vec![]);
}

#[test]
fn consult_start_holds_the_first_call_and_dials_the_target() {
    let mut m = active_incoming();
    assert_eq!(
        m.step(CallInput::TransferConsult("1002".into())),
        vec![CallEffect::Hold(true), CallEffect::Dial("1002".into())]
    );
    assert_eq!(m.state(), &CallState::Held);
    let c = m.consultation().expect("the consultation is up");
    assert_eq!(c.peer(), "1002");
    assert!(!c.answered(), "nothing to complete yet");
    // The engine names the dial; the target answering offers completion.
    assert_eq!(m.step(CallInput::Placed { id: 2 }), vec![]);
    assert_eq!(m.consultation().unwrap().id(), Some(2));
    assert_eq!(m.step(CallInput::Established { id: 2 }), vec![]);
    assert!(m.consultation().unwrap().answered());
    assert_eq!(m.state(), &CallState::Held, "call A stays held");
}

#[test]
fn completion_needs_the_target_answered() {
    let mut m = with_consultation(false);
    assert_eq!(m.step(CallInput::TransferComplete), vec![]);
    assert_eq!(m.state(), &CallState::Held);
}

#[test]
fn complete_connects_both_legs_and_ends_the_call() {
    let mut m = with_consultation(true);
    assert_eq!(
        m.step(CallInput::TransferComplete),
        vec![CallEffect::TransferComplete { id: 1, source: 2 }]
    );
    // Either leg may close first: the consultation leg is its far end
    // being replaced (expected), the REFER leg's close ends the call.
    assert_eq!(
        m.step(CallInput::Ended {
            id: 2,
            reason: "Call terminated".into()
        }),
        vec![]
    );
    assert_eq!(
        m.state(),
        &CallState::Held,
        "still waiting for the REFER leg"
    );
    assert_eq!(
        m.step(CallInput::Ended {
            id: 1,
            reason: "Call transfered".into()
        }),
        vec![]
    );
    assert_eq!(m.state(), &CallState::Ended(CallEnd::Local));
    assert!(m.consultation().is_none(), "both legs left the app");
}

#[test]
fn complete_refused_returns_the_first_call_to_active() {
    let mut m = with_consultation(true);
    m.step(CallInput::TransferComplete);
    assert_eq!(
        m.step(CallInput::TransferFailed {
            id: 1,
            reason: "486 Busy Here".into()
        }),
        vec![
            CallEffect::Hold(false),
            CallEffect::Notice("486 Busy Here".into())
        ]
    );
    assert_eq!(m.state(), &CallState::Active, "call A is active again");
    assert!(
        m.consultation().is_some(),
        "the consultation survives: the user can retry or cancel"
    );
}

#[test]
fn cancel_hangs_the_consultation_and_resumes_the_first_call() {
    let mut m = with_consultation(false);
    assert_eq!(
        m.step(CallInput::TransferCancel),
        vec![
            CallEffect::TransferCancel { id: 2 },
            CallEffect::Hold(false)
        ]
    );
    assert_eq!(m.state(), &CallState::Active);
    // The engine confirming the cancelled call's close is swallowed:
    // the user asked for it, so it is not a failure to report.
    assert_eq!(
        m.step(CallInput::Ended {
            id: 2,
            reason: "Rejected by user".into()
        }),
        vec![]
    );
    assert_eq!(m.state(), &CallState::Active);
    assert!(m.consultation().is_none());
}

#[test]
fn cancel_before_the_engine_names_the_dial_still_hangs_it_up() {
    let mut m = active_incoming();
    m.step(CallInput::TransferConsult("sip:bob@example.com".into()));
    // No `Placed` yet — the cancel cannot name the call, so it holds
    // the hang-up for the moment the engine does.
    assert_eq!(
        m.step(CallInput::TransferCancel),
        vec![CallEffect::Hold(false)]
    );
    assert_eq!(m.state(), &CallState::Active);
    assert_eq!(
        m.step(CallInput::Placed { id: 2 }),
        vec![CallEffect::TransferCancel { id: 2 }],
        "the abandoned dial must not keep ringing"
    );
    assert_eq!(
        m.step(CallInput::Ended {
            id: 2,
            reason: "Rejected by user".into()
        }),
        vec![]
    );
    assert!(m.consultation().is_none());
}

#[test]
fn unreachable_consultation_returns_the_first_call_to_active() {
    let mut m = with_consultation(false);
    assert_eq!(
        m.step(CallInput::Ended {
            id: 2,
            reason: "486 Busy Here".into()
        }),
        vec![
            CallEffect::Hold(false),
            CallEffect::Notice("486 Busy Here".into())
        ],
        "the spec wants the failure shown and call A active again"
    );
    assert_eq!(m.state(), &CallState::Active);
    assert!(m.consultation().is_none(), "the consultation is released");
}

#[test]
fn answered_consultation_hanging_up_resumes_quietly() {
    let mut m = with_consultation(true);
    assert_eq!(
        m.step(CallInput::Ended {
            id: 2,
            reason: "Call terminated".into()
        }),
        vec![CallEffect::Hold(false)]
    );
    assert_eq!(m.state(), &CallState::Active);
}

#[test]
fn third_caller_during_consultation_gets_486() {
    let mut m = with_consultation(true);
    assert_eq!(
        m.step(CallInput::Incoming {
            id: 3,
            peer: "sip:carol@example.com".into()
        }),
        vec![CallEffect::BusyReject { id: 3 }],
        "the two-call budget is full; the transfer must not be disturbed"
    );
    assert_eq!(m.state(), &CallState::Held);
    assert!(m.consultation().is_some());
}

#[test]
fn first_call_ending_during_consultation_releases_it() {
    let mut m = with_consultation(true);
    assert_eq!(
        m.step(CallInput::Ended {
            id: 1,
            reason: "Call terminated".into()
        }),
        vec![CallEffect::TransferCancel { id: 2 }],
        "the transfer is moot; call B must not ring on alone"
    );
    assert_eq!(
        m.state(),
        &CallState::Ended(CallEnd::Remote("Call terminated".into()))
    );
    assert_eq!(
        m.step(CallInput::Ended {
            id: 2,
            reason: "Call terminated".into()
        }),
        vec![],
        "the released consultation's close is not a second end"
    );
}

#[test]
fn hangup_during_consultation_cancels_it_instead_of_ending_the_call() {
    let mut m = with_consultation(false);
    assert_eq!(
        m.step(CallInput::Hangup),
        vec![
            CallEffect::TransferCancel { id: 2 },
            CallEffect::Hold(false)
        ]
    );
    assert_eq!(m.state(), &CallState::Active, "call A survives the button");
}

#[test]
fn hold_during_consultation_is_the_transfers_not_the_users() {
    let mut m = with_consultation(false);
    assert_eq!(m.step(CallInput::ToggleHold), vec![]);
    assert_eq!(m.state(), &CallState::Held);
}
#[test]
fn transfer_complete_with_an_unnamed_consult_is_ignored_not_a_panic() {
    // A consultation the engine has not named yet (no Placed between the
    // dial and the complete button): the machine must ignore the request,
    // not panic on the owner thread. An answered-but-unnamed consultation
    // is unrepresentable — `Answered` carries its engine id.
    let mut m = active_incoming();
    m.step(CallInput::TransferConsult("sip:bob@example.com".into()));
    assert!(matches!(
        m.consultation(),
        Some(Consultation::Dialing { id: None, .. })
    ));
    assert_eq!(m.on_transfer_complete(), vec![]);
    assert!(m.transfer.is_none());
}

#[test]
fn ending_the_consultation_by_id_releases_it() {
    let mut m = with_consultation(false);
    let id = m.consult.as_ref().unwrap().id().unwrap();
    let effects = m.on_ended(id, "Busy Here".into());
    assert!(m.consult.is_none(), "the consultation is released");
    assert!(effects.contains(&CallEffect::Hold(false)));
    assert_eq!(m.state(), &CallState::Active, "call A is active again");
}

#[test]
fn consultation_is_dialing_then_answered_then_cancelling() {
    // Dialing: placed, not yet answered — nothing to complete.
    let m = with_consultation(false);
    assert!(matches!(
        m.consultation(),
        Some(Consultation::Dialing { id: Some(2), .. })
    ));
    assert!(!m.consultation().unwrap().answered());

    // Answered: the target picked up; completion is offered from here.
    let mut m = with_consultation(true);
    assert!(matches!(
        m.consultation(),
        Some(Consultation::Answered { id: 2, .. })
    ));
    assert!(m.consultation().unwrap().answered());

    // Cancelling an answered consultation is its own state, not
    // answered-plus-a-flag: a late Established cannot resurrect it, and
    // completion is no longer offered.
    m.step(CallInput::TransferCancel);
    assert!(matches!(
        m.consultation(),
        Some(Consultation::Cancelling { id: Some(2), .. })
    ));
    assert!(!m.consultation().unwrap().answered());
    m.step(CallInput::Established { id: 2 });
    assert!(matches!(
        m.consultation(),
        Some(Consultation::Cancelling { .. })
    ));
    assert_eq!(m.step(CallInput::TransferComplete), vec![]);
}

#[test]
fn redirect_target_lives_on_the_outgoing_state_until_the_close() {
    let mut m = machine();
    m.step(CallInput::Dial("sip:bob@example.com".into()));
    m.step(CallInput::Placed { id: 1 });
    assert_eq!(m.redirect_target(), None);
    assert_eq!(
        m.step(CallInput::Redirected {
            id: 1,
            target: "sip:carol@example.com".into(),
        }),
        vec![]
    );
    assert_eq!(
        m.state(),
        &CallState::Outgoing {
            ringing: false,
            redirect: Some("sip:carol@example.com".into()),
        }
    );
    assert_eq!(m.redirect_target(), Some("sip:carol@example.com"));
    // Pre-close only: the close consumes the outgoing state, target and
    // all — the facade reads the target before stepping the close.
    m.step(CallInput::Ended {
        id: 1,
        reason: "Moved Temporarily".into(),
    });
    assert_eq!(m.redirect_target(), None);
}

#[test]
fn redirect_only_lands_on_an_outgoing_call_of_ours() {
    // Incoming: a 3xx naming a call that rang us is not ours to follow.
    let mut m = machine();
    m.step(CallInput::Incoming {
        id: 1,
        peer: "sip:alice@example.com".into(),
    });
    assert_eq!(
        m.step(CallInput::Redirected {
            id: 1,
            target: "sip:carol@example.com".into(),
        }),
        vec![]
    );
    assert_eq!(m.redirect_target(), None);
    // Active: the outgoing leg is over, its redirect with it.
    m.step(CallInput::Answer);
    assert_eq!(m.state(), &CallState::Active);
    assert_eq!(m.redirect_target(), None);
    // Foreign: another call's redirect must not hijack ours.
    let mut m = machine();
    m.step(CallInput::Dial("sip:bob@example.com".into()));
    m.step(CallInput::Placed { id: 1 });
    m.step(CallInput::Redirected {
        id: 9,
        target: "sip:carol@example.com".into(),
    });
    assert_eq!(m.redirect_target(), None);
}

#[test]
fn cancelling_a_dialing_consultation_before_it_is_named_stays_cancelling() {
    let mut m = active_incoming();
    m.step(CallInput::TransferConsult("sip:bob@example.com".into()));
    m.step(CallInput::TransferCancel);
    // Still unnamed: the eventual Placed must hang it up, not revive it
    // as an ordinary dialing consultation.
    assert_eq!(
        m.step(CallInput::Placed { id: 2 }),
        vec![CallEffect::TransferCancel { id: 2 }]
    );
    assert!(matches!(
        m.consultation(),
        Some(Consultation::Cancelling { id: Some(2), .. })
    ));
}
