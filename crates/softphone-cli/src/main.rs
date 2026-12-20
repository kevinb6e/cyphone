//! Headless reference consumer of `softphone-core` (replaces the M1 spike
//! that talked to baresip directly).
//!
//! Credentials come from the environment so secrets never land in shell
//! history or the config file:
//!
//! ```sh
//! SOFTPHONE_SIP_SERVER=sip.example.com \
//! SOFTPHONE_SIP_USERNAME=alice \
//! SOFTPHONE_SIP_PASSWORD=secret \
//! cargo run -p softphone-cli                # register, wait for incoming calls
//! cargo run -p softphone-cli -- sip:bob@example.com   # register, then call
//! ```
//!
//! Optional: `SOFTPHONE_SIP_TRANSPORT` (udp/tcp/tls),
//! `SOFTPHONE_SIP_STUN` (hostname), `SOFTPHONE_SIP_DISPLAY_NAME`,
//! `SOFTPHONE_SIP_AF` (ipv4/ipv6/auto).
//!
//! Incoming calls are auto-answered (v1 behavior). Exit codes:
//!
//! - 0: registered, and established when a destination was dialed
//! - 1: registration failed or the dial never established
//! - 2: usage error
//!
//! Deterministic mode for integration tests / CI (no audio hardware):
//! set `SOFTPHONE_HEADLESS=1`, optionally `SOFTPHONE_HEADLESS_WAV`
//! (where received audio is written) and `SOFTPHONE_HEADLESS_HOLD` (seconds
//! an active call is held before the auto-hangup). Any keypress hangs up /
//! quits.

use softphone_core::phone::{baresip_engine, headless_options, Phone};
use softphone_core::{
    AccountState, AudioMode, CallState, EngineOptions, NetAf, PhoneEvent, Transport,
};
use std::io::Read;
use std::time::{Duration, Instant};

fn env(name: &str) -> Option<String> {
    std::env::var(name).ok().filter(|v| !v.is_empty())
}

fn usage() -> ! {
    eprintln!(
        "usage: SOFTPHONE_SIP_SERVER=<host> SOFTPHONE_SIP_USERNAME=<user> \
         SOFTPHONE_SIP_PASSWORD=<pass> softphone-cli [sip:uri-to-dial]"
    );
    std::process::exit(2);
}

fn transport_from_env() -> Transport {
    match env("SOFTPHONE_SIP_TRANSPORT").as_deref() {
        None | Some("udp") => Transport::Udp,
        Some("tcp") => Transport::Tcp,
        Some("tls") => Transport::Tls,
        Some(other) => {
            eprintln!("unknown transport {other:?}, want udp/tcp/tls");
            std::process::exit(2);
        }
    }
}

fn af_from_env() -> NetAf {
    match env("SOFTPHONE_SIP_AF").as_deref() {
        None | Some("auto") => NetAf::Auto,
        Some("ipv4") => NetAf::Ipv4,
        Some("ipv6") => NetAf::Ipv6,
        Some(other) => {
            eprintln!("unknown address family {other:?}, want ipv4/ipv6/auto");
            std::process::exit(2);
        }
    }
}

/// Forwarding rules from the environment, so an integration test can drive
/// the divert paths the shells expose as a Settings card (call-forwarding
/// spec). Absent means off, matching an empty field in the UI.
fn forwarding_from_env() -> softphone_core::config::Forwarding {
    let rings = env("SOFTPHONE_FWD_SECONDS")
        .and_then(|s| s.parse().ok())
        .unwrap_or(20);
    softphone_core::config::Forwarding {
        unconditional_target: env("SOFTPHONE_FWD_UNCONDITIONAL").unwrap_or_default(),
        busy_target: env("SOFTPHONE_FWD_BUSY").unwrap_or_default(),
        no_answer_target: env("SOFTPHONE_FWD_NO_ANSWER").unwrap_or_default(),
        rings,
    }
}

fn main() {
    let dest = std::env::args().nth(1);
    let (Some(server), Some(username), Some(password)) = (
        env("SOFTPHONE_SIP_SERVER"),
        env("SOFTPHONE_SIP_USERNAME"),
        env("SOFTPHONE_SIP_PASSWORD"),
    ) else {
        usage();
    };

    let config = softphone_core::AccountConfig {
        server,
        username,
        password,
        display_name: env("SOFTPHONE_SIP_DISPLAY_NAME"),
        transport: transport_from_env(),
        stun_server: env("SOFTPHONE_SIP_STUN"),
        // The reference CLI takes no codec preference; codecs are a desktop
        // shell feature (codec-preference spec).
        codecs: Vec::new(),
        forwarding: forwarding_from_env(),
    };

    let af = af_from_env();
    let options = if env("SOFTPHONE_HEADLESS").is_some() {
        let wav = env("SOFTPHONE_HEADLESS_WAV").unwrap_or_else(|| {
            std::env::temp_dir()
                .join(format!("softphone-cli-{}.wav", std::process::id()))
                .to_string_lossy()
                .into_owned()
        });
        EngineOptions {
            af,
            ..headless_options(wav)
        }
    } else {
        EngineOptions {
            af,
            audio: AudioMode::Native,
            ..Default::default()
        }
    };

    let mut phone = Phone::new(baresip_engine());
    if let Err(e) = phone.start(options) {
        eprintln!("engine failed to start: {e}");
        std::process::exit(1);
    }
    // The one account this reference client registers; every account verb
    // is id-addressed (multi-account port) and this is its handle.
    let ua = match phone.register_account(config) {
        Ok(ua) => ua,
        Err(e) => {
            eprintln!("account rejected: {e}");
            std::process::exit(1);
        }
    };

    // Any keypress on stdin means "hang up / quit". Headless runs (tests /
    // CI) have closed stdin, which reads as an immediate EOF and would quit
    // instantly, so the watcher only runs in interactive mode.
    let (key_tx, key_rx) = std::sync::mpsc::channel();
    if env("SOFTPHONE_HEADLESS").is_none() {
        std::thread::spawn(move || {
            let mut b = [0u8; 1];
            if std::io::stdin().read(&mut b).is_ok() {
                let _ = key_tx.send(());
            }
        });
    }

    let headless = env("SOFTPHONE_HEADLESS").is_some();
    let headless_hold = Duration::from_secs(
        env("SOFTPHONE_HEADLESS_HOLD")
            .and_then(|s| s.parse::<u64>().ok())
            .unwrap_or(2),
    );
    // Forwarding scenarios (asterisk integration tests): a phone whose rules
    // should divert calls away must never see the incoming-call view. In
    // wait mode the phone registers, waits the given seconds, answering
    // NOTHING (its rules decide), and succeeds only if exactly
    // `SOFTPHONE_FWD_EXPECT` calls (default 0) ever reached the view —
    // more means the rule did not divert, fewer means it never fired.
    let fwd_wait = env("SOFTPHONE_FWD_WAIT")
        .and_then(|s| s.parse::<u64>().ok())
        .map(|secs| Instant::now() + Duration::from_secs(secs));
    // Message-waiting scenario: wait for the server's message-summary to
    // report this unheard count, then exit — the count moving is the whole
    // assertion, so a timeout is a failure.
    let voicemail_wait = env("SOFTPHONE_WAIT_VOICEMAIL")
        .and_then(|s| s.parse::<u32>().ok())
        .map(|want| (want, Instant::now() + Duration::from_secs(90)));
    let mut voicemail_done = false;
    let fwd_expect = env("SOFTPHONE_FWD_EXPECT")
        .and_then(|s| s.parse::<u32>().ok())
        .unwrap_or(0);
    let mut incoming_seen: u32 = 0;
    let mut scenario_failed = false;
    // A callee with no destination that never receives its expected call
    // must fail instead of waiting forever: the IT would otherwise hang on
    // a forward that never arrived instead of reporting it.
    let expect_call_at = env("SOFTPHONE_EXPECT_CALL")
        .and_then(|s| s.parse::<u64>().ok())
        .filter(|_| dest.is_none() && fwd_wait.is_none())
        .map(|secs| Instant::now() + Duration::from_secs(secs));
    // Transfer scenarios (asterisk integration tests): once the dialed call
    // is active, run one transfer step — blind REFER, or a consultation
    // whose follow-up (complete/cancel) runs when the target answers.
    // `SOFTPHONE_XFER_WINDOW` then bounds the wait before the final verdict.
    let xfer_target = env("SOFTPHONE_XFER_TARGET");
    let xfer_mode = env("SOFTPHONE_XFER_MODE").unwrap_or_default();
    let xfer_after = env("SOFTPHONE_XFER_AFTER").unwrap_or_default();
    let xfer_window_at = env("SOFTPHONE_XFER_WINDOW")
        .and_then(|s| s.parse::<u64>().ok())
        .map(|secs| Instant::now() + Duration::from_secs(secs));
    let mut xfer_sent = false;
    let mut xfer_after_done = false;
    let reg_deadline = Instant::now() + Duration::from_secs(30);
    let dial_deadline = Duration::from_secs(45);
    let mut dialed_at: Option<Instant> = None;
    let mut registered = false;
    let mut established = false;
    let mut dialed = false;
    let mut call_id: Option<softphone_core::CallId> = None;
    let mut answered_any = false;
    let mut active_at: Option<Instant> = None;
    let mut finished = false;

    while !finished {
        for ev in phone.poll() {
            println!("event: {ev:?}");
            match ev {
                // Presence and voicemail are shell surfaces; the headless
                // client prints the event line and otherwise ignores them.
                PhoneEvent::PresenceStatus { .. } => {}
                PhoneEvent::Snapshot(s) => {
                    // One account: registered when any tracked account is.
                    if s.accounts
                        .iter()
                        .any(|a| a.state == AccountState::Registered)
                        && !registered
                    {
                        registered = true;
                        match &dest {
                            Some(d) => {
                                dialed = true;
                                dialed_at = Some(Instant::now());
                                match phone.place_call(ua, d.clone()) {
                                    Ok(id) => {
                                        call_id = Some(id);
                                        println!("dialing {d} — press any key to hang up")
                                    }
                                    Err(e) => {
                                        eprintln!("dial failed: {e}");
                                        finished = true;
                                    }
                                }
                            }
                            None => println!("registered — waiting for incoming calls"),
                        }
                    }
                    if let Some((want, deadline)) = voicemail_wait {
                        if s.voicemail_unheard == want && !voicemail_done {
                            voicemail_done = true;
                            println!("ok: voicemail count is {want}");
                            finished = true;
                        } else if Instant::now() >= deadline {
                            eprintln!(
                                "voicemail count never reached {want} (last {})",
                                s.voicemail_unheard
                            );
                            finished = true;
                        }
                    }
                    if s.calls.iter().any(|c| c.state == CallState::Active) {
                        established = true;
                        active_at.get_or_insert(Instant::now());
                        // The scenario's transfer step runs exactly once, at
                        // the moment the dialed call comes up.
                        if let (false, Some(target), Some(call)) =
                            (xfer_sent, xfer_target.as_deref(), call_id)
                        {
                            xfer_sent = true;
                            let step = if xfer_mode == "blind" {
                                phone.transfer(call, target.to_string())
                            } else {
                                phone.transfer_consult(call, target.to_string())
                            };
                            if let Err(e) = step {
                                eprintln!("transfer step failed: {e}");
                                scenario_failed = true;
                                finished = true;
                            }
                        }
                    }
                    // The consultation follow-up runs once, when the target
                    // answers. A cancel re-arms the resume check: the call
                    // must come back Active, so `established` goes false and
                    // only a fresh Active snapshot can put it right — a
                    // cancel that leaves the call held fails the window.
                    if let Some(c) = s.calls.iter().find_map(|c| c.consultation.as_ref()) {
                        if c.answered() && xfer_sent && !xfer_after_done && xfer_mode == "consult" {
                            xfer_after_done = true;
                            let step = match (xfer_after.as_str(), call_id) {
                                ("complete", Some(call)) => phone.transfer_complete(call),
                                ("cancel", Some(call)) => phone.transfer_cancel(call),
                                _ => Ok(()),
                            };
                            if let Err(e) = step {
                                eprintln!("transfer follow-up failed: {e}");
                                scenario_failed = true;
                                finished = true;
                            }
                            if xfer_after == "cancel" {
                                established = false;
                            }
                        }
                    }
                    if s.accounts
                        .iter()
                        .any(|a| matches!(a.state, AccountState::Failed(_)))
                    {
                        finished = true;
                    }
                }
                PhoneEvent::RegistrationFailed { failure, .. } => {
                    eprintln!("registration failed: {}", failure.reason());
                    finished = true;
                }
                PhoneEvent::IncomingCall { peer, call, .. } => {
                    if fwd_wait.is_some() {
                        incoming_seen += 1;
                        if incoming_seen > fwd_expect {
                            println!("forwarding failed: call from {peer} rang despite the rules");
                            finished = true;
                            scenario_failed = true;
                        }
                        // An expected ring is left unanswered on purpose:
                        // the phone's own rules must end it.
                    } else {
                        println!("incoming call from {peer} — answering");
                        if phone.answer(call).is_err() {
                            eprintln!("answer failed");
                        } else {
                            answered_any = true;
                        }
                    }
                }
                PhoneEvent::CallEnded { peer, .. } => {
                    println!("call with {peer} ended");
                    // A dial ended: if it had established, the scenario is
                    // over. An UNANSWERED end can be the phone following a
                    // forward (redirect closes, redial follows within the
                    // same poll) — staying alive lets the redial reach
                    // Active; `dial_deadline` still ends a call-by-call
                    // rejection. An answered incoming ending completes a
                    // callee run.
                    if (dialed || answered_any) && (established || !dialed) {
                        finished = true;
                    }
                }
                PhoneEvent::Notice(text) => {
                    println!("notice: {text}");
                    // In a transfer scenario a Notice after the step is the
                    // peer's refusal of the REFER — the call stays up, which
                    // is correct behavior and a failed test (call-transfer
                    // spec's refusal branch).
                    if xfer_sent && xfer_window_at.is_some() {
                        scenario_failed = true;
                    }
                }
                PhoneEvent::CallLogged => {}
            }
        }
        if !registered && Instant::now() >= reg_deadline {
            eprintln!("did not reach registered within 30s");
            finished = true;
        } else if dialed && !established && dialed_at.is_some_and(|t| t.elapsed() >= dial_deadline)
        {
            eprintln!("call did not establish within 45s");
            if let Some(call) = call_id {
                let _ = phone.hangup(call);
            }
            finished = true;
        } else if key_rx.try_recv().is_ok() {
            println!("hanging up");
            if let Some(call) = call_id {
                let _ = phone.hangup(call);
            }
            let _ = phone.poll();
            finished = true;
        } else if headless && active_at.is_some_and(|at| at.elapsed() >= headless_hold) {
            // Headless scenario: hang up after the call has been active for
            // the hold time so the run terminates deterministically.
            println!("hanging up after successful call");
            if let Some(call) = call_id {
                let _ = phone.hangup(call);
            }
            let _ = phone.poll();
            finished = true;
        } else if let Some(until) = fwd_wait {
            if Instant::now() >= until {
                if incoming_seen != fwd_expect {
                    println!("forwarding failed: expected {fwd_expect} rings, saw {incoming_seen}");
                    scenario_failed = true;
                }
                finished = true;
            } else {
                std::thread::sleep(Duration::from_millis(200));
            }
        } else if let Some(until) = xfer_window_at {
            // Blind/complete end the call on success — reaching the window
            // means the transfer never took. Cancel ends on time instead:
            // its verdict is the resume check in `ok`, but only if the cancel
            // actually ran — a consult that never answered must not pass on
            // the strength of the call having been up.
            if Instant::now() >= until {
                if xfer_after != "cancel" || !xfer_after_done {
                    scenario_failed = true;
                }
                finished = true;
            } else {
                std::thread::sleep(Duration::from_millis(200));
            }
        } else if let Some(until) = expect_call_at {
            if Instant::now() >= until && !answered_any {
                eprintln!("no call arrived within the expected window");
                scenario_failed = true;
                finished = true;
            } else {
                std::thread::sleep(Duration::from_millis(200));
            }
        } else if let Some((want, deadline)) = voicemail_wait {
            // Snapshots only arrive on change, so the wait's deadline has to
            // be checked on the tick too — otherwise a server that never
            // notifies leaves the scenario running until the harness kills it.
            if !voicemail_done && Instant::now() >= deadline {
                eprintln!("voicemail count never reached {want}");
                finished = true;
            } else {
                std::thread::sleep(Duration::from_millis(200));
            }
        } else {
            std::thread::sleep(Duration::from_millis(200));
        }
    }

    // Leave the registrar cleanly: an abandoned binding lives for its full
    // expiry, and the next scenario's call would then fork through the dead
    // contact (Asterisk's per-contact transaction timeout) before reaching
    // a live one — or time out first and report Decline.
    let _ = phone.unregister(ua);
    std::thread::sleep(Duration::from_millis(300)); // unREGISTER is fire-and-forget
    phone.stop();

    let ok = !scenario_failed
        && if voicemail_wait.is_some() {
            registered && voicemail_done
        } else if dialed {
            established
        } else {
            registered
        };
    if ok {
        println!("ok");
    } else {
        std::process::exit(1);
    }
}
