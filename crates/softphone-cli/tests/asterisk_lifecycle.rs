//! Headless full-call-lifecycle integration test (M2 task 3.3):
//! two local accounts registered to Asterisk in Docker, one calls the
//! other, both reach active, audio flows, hangup, clean exit.
//!
//! Requires Docker + the `asterisk:latest` image named by `SOFTPHONE_IT_ASTERISK_IMAGE` and a routable host IP
//! (loopback does not work: baresip needs a local address it can source
//! the INVITE from). Run with:
//!
//! ```sh
//! SOFTPHONE_IT_ASTERISK_IMAGE=registry.example.com/asterisk:latest \
//! SOFTPHONE_IT_HOST_IP=$(ipconfig getifaddr en0) \
//! cargo test -p softphone-cli --test asterisk_lifecycle -- --ignored --nocapture
//! ```
//!
//! Without the env vars the test reports a skip.

// Switched off in shipped builds (`softphone-core/src/features.rs`): this
// file is transfer and forwarding, which is built but not enabled. Run it with
// `cargo test --features unproven`.
#![cfg(feature = "unproven")]

use std::fs;
use std::net::UdpSocket;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

const IMAGE_ENV: &str = "SOFTPHONE_IT_ASTERISK_IMAGE";
const HOST_IP_ENV: &str = "SOFTPHONE_IT_HOST_IP";
const SIP_PORT: u16 = 15060;

/// The harness binds one host SIP port and derives the container name from
/// the test binary's pid, so the ignored tests must not run concurrently
/// inside one binary — cargo test runs them on parallel threads. Held from
/// container start until the Drop guard removes it; poisoning still lets
/// the next test take the lock (`into_inner`), because a panicked test
/// cannot clean up its container either.
static ASTERISK_HARNESS: std::sync::Mutex<()> = std::sync::Mutex::new(());

fn env_ok(name: &str) -> Option<String> {
    std::env::var(name).ok().filter(|v| !v.is_empty())
}

/// Wait until a UDP port accepts datagrams.
fn wait_for_udp(host: &str, port: u16, timeout: Duration) -> bool {
    let deadline = Instant::now() + timeout;
    while Instant::now() < deadline {
        if UdpSocket::bind("0.0.0.0:0")
            .and_then(|s| s.send_to(b"ping", format!("{host}:{port}")))
            .is_ok()
        {
            return true;
        }
        std::thread::sleep(Duration::from_millis(500));
    }
    false
}

/// Read a child's stdout until EOF; returns all lines + exit code.
fn read_stdout(mut child: Child, label: &str) -> (String, Option<i32>) {
    use std::io::{BufRead, BufReader};
    let mut out = String::new();
    if let Some(mut stdout) = child.stdout.take() {
        let reader = BufReader::new(&mut stdout);
        for line in reader.lines() {
            match line {
                Ok(l) => {
                    println!("[{label}] {l}");
                    out.push_str(&l);
                    out.push('\n');
                }
                Err(_) => break,
            }
        }
    }
    let status = child.wait().ok().and_then(|s| s.code());
    (out, status)
}

fn base_env(host: &str, wav: &Path) -> Vec<(String, String)> {
    vec![
        ("SOFTPHONE_SIP_SERVER".into(), format!("{host}:{SIP_PORT}")),
        ("SOFTPHONE_SIP_PASSWORD".into(), "testpass".into()),
        ("SOFTPHONE_HEADLESS".into(), "1".into()),
        ("SOFTPHONE_HEADLESS_WAV".into(), wav.display().to_string()),
    ]
}

/// Spawn softphone-cli with a hermetic environment: inherited
/// `SOFTPHONE_*` vars (from the developer's shell or other tests) are
/// cleared so they cannot silently override the test scenario.
fn spawn_phone(envs: &[(String, String)], args: &[String]) -> Child {
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_softphone-cli"));
    cmd.args(args)
        .env_remove("SOFTPHONE_SIP_SERVER")
        .env_remove("SOFTPHONE_SIP_USERNAME")
        .env_remove("SOFTPHONE_SIP_PASSWORD")
        .env_remove("SOFTPHONE_SIP_TRANSPORT")
        .env_remove("SOFTPHONE_SIP_STUN")
        .env_remove("SOFTPHONE_SIP_DISPLAY_NAME")
        .env_remove("SOFTPHONE_SIP_AF")
        .env_remove("SOFTPHONE_HEADLESS")
        .env_remove("SOFTPHONE_HEADLESS_WAV")
        .envs(envs.iter().map(|(k, v)| (k.as_str(), v.as_str())))
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null());
    cmd.spawn().expect("spawn softphone-cli")
}

/// Generate a minimal Asterisk config for two PJSIP endpoints into `dir`.
fn write_asterisk_config(dir: &Path) {
    fs::create_dir_all(dir).unwrap();
    fs::write(
        dir.join("modules.conf"),
        "[modules]\nautoload=yes\nnoload = res_hep.so\nnoload = res_hep_pjsip.so\n\
         noload = res_hep_rtcp.so\nnoload = app_voicemail_imap.so\n\
         noload = app_voicemail_odbc.so\nnoload = chan_dahdi.so\n",
    )
    .unwrap();
    let pjsip = r#"[transport-udp]
type=transport
protocol=udp
bind=0.0.0.0:5060

[1001]
type=endpoint
context=internal
disallow=all
allow=ulaw
allow=alaw
auth=1001
aors=1001

[1001]
type=auth
auth_type=userpass
username=1001
password=testpass

[1001]
type=aor
max_contacts=10

[1002]
type=endpoint
context=internal
disallow=all
allow=ulaw
allow=alaw
auth=1002
aors=1002

[1002]
type=auth
auth_type=userpass
username=1002
password=testpass

[1002]
type=aor
max_contacts=10

[1003]
type=endpoint
context=internal
disallow=all
allow=ulaw
allow=alaw
auth=1003
aors=1003

[1003]
type=auth
auth_type=userpass
username=1003
password=testpass

[1003]
type=aor
max_contacts=10

[1004]
type=endpoint
context=internal
disallow=all
allow=ulaw
allow=alaw
auth=1004
aors=1004

[1004]
type=auth
auth_type=userpass
username=1004
password=testpass

[1004]
type=aor
max_contacts=10
"#;
    fs::write(dir.join("pjsip.conf"), pjsip).unwrap();
    fs::write(
        dir.join("extensions.conf"),
        "[internal]\nexten => _XXXX,1,Dial(PJSIP/${EXTEN},30)\n\
         exten => _XXXX,n,Hangup()\n",
    )
    .unwrap();
    fs::write(
        dir.join("rtp.conf"),
        "[general]\nrtpstart=10000\nrtpend=20000\n",
    )
    .unwrap();
    fs::write(
        dir.join("asterisk.conf"),
        "[directories]\nastetcdir => /etc/asterisk\nastmoddir => /usr/lib/asterisk/modules\n\
         astvarlibdir => /var/lib/asterisk\nastrundir => /var/run/asterisk\nastlogdir => /var/log/asterisk\n",
    )
    .unwrap();
}

/// Bring up the Asterisk container the scenario needs; returns the cleanup
/// guard (dropping it removes container + tmp dir) after the SIP port is up.
fn start_asterisk(image: &str, host: &str, tmp: &Path) -> impl Drop {
    let cfg_dir = tmp.join("etc-asterisk");
    write_asterisk_config(&cfg_dir);
    let container = format!("softphone-it-asterisk-{}", std::process::id());
    let status = Command::new("docker")
        .args([
            "run",
            "-d",
            "--name",
            &container,
            "-v",
            &format!("{}:/etc/asterisk", cfg_dir.display()),
            "-p",
            &format!("{host}:{SIP_PORT}:5060/udp"),
            "-p",
            &format!("{host}:{}:5060/tcp", SIP_PORT + 1),
            image,
        ])
        .status()
        .expect("docker run");
    assert!(status.success(), "docker run failed");
    struct Cleanup(String, PathBuf);
    impl Drop for Cleanup {
        fn drop(&mut self) {
            let _ = Command::new("docker").args(["rm", "-f", &self.0]).status();
            let _ = fs::remove_dir_all(&self.1);
        }
    }
    let cleanup = Cleanup(container, tmp.to_path_buf());
    assert!(
        wait_for_udp(host, SIP_PORT, Duration::from_secs(30)),
        "Asterisk did not open the SIP port"
    );
    std::thread::sleep(Duration::from_secs(2));
    cleanup
}

#[test]
#[ignore = "requires Docker + local Asterisk image"]
fn full_call_lifecycle_through_asterisk() {
    let image = match env_ok(IMAGE_ENV) {
        Some(i) => i,
        None => {
            eprintln!("SKIP: {IMAGE_ENV} not set (needs Docker Asterisk image)");
            return;
        }
    };
    let host = match env_ok(HOST_IP_ENV) {
        Some(h) => h,
        None => {
            eprintln!("SKIP: {HOST_IP_ENV} not set (needs a routable LAN IP)");
            return;
        }
    };

    let _harness = ASTERISK_HARNESS.lock().unwrap_or_else(|e| e.into_inner());
    let tmp = std::env::temp_dir().join(format!("softphone-it-{}", std::process::id()));
    let cfg_dir = tmp.join("etc-asterisk");
    write_asterisk_config(&cfg_dir);

    let container = format!("softphone-it-asterisk-{}", std::process::id());
    let status = Command::new("docker")
        .args([
            "run",
            "-d",
            "--name",
            &container,
            "-v",
            &format!("{}:/etc/asterisk", cfg_dir.display()),
            "-p",
            &format!("{host}:{SIP_PORT}:5060/udp"),
            "-p",
            &format!("{host}:{}:5060/tcp", SIP_PORT + 1),
            &image,
        ])
        .status()
        .expect("docker run");
    assert!(status.success(), "docker run failed");

    struct Cleanup(String, PathBuf);
    impl Drop for Cleanup {
        fn drop(&mut self) {
            let _ = Command::new("docker").args(["rm", "-f", &self.0]).status();
            let _ = fs::remove_dir_all(&self.1);
        }
    }
    let _cleanup = Cleanup(container.clone(), tmp.clone());

    assert!(
        wait_for_udp(&host, SIP_PORT, Duration::from_secs(30)),
        "Asterisk did not open the SIP port"
    );
    std::thread::sleep(Duration::from_secs(2));

    // Callee: register 1002, auto-answer, hang up when the caller does.
    let mut callee_env = base_env(&host, &tmp.join("callee.wav"));
    callee_env.push(("SOFTPHONE_SIP_USERNAME".into(), "1002".into()));
    // A callee never called must fail on its deadline: without it the child
    // waits forever and the test hangs instead of reporting the failure.
    callee_env.push(("SOFTPHONE_EXPECT_CALL".into(), "60".into()));
    let callee = spawn_phone(&callee_env, &[]);
    std::thread::sleep(Duration::from_secs(6));

    // Caller: register 1001, dial 1002, hang up after ~2s active.
    let mut caller_env = base_env(&host, &tmp.join("caller.wav"));
    caller_env.push(("SOFTPHONE_SIP_USERNAME".into(), "1001".into()));
    let dest = format!("sip:1002@{host}:{SIP_PORT}");
    let caller = spawn_phone(&caller_env, &[dest]);

    let (caller_out, caller_code) = read_stdout(caller, "caller");
    let (callee_out, callee_code) = read_stdout(callee, "callee");

    assert_eq!(caller_code, Some(0), "caller must exit 0\n{caller_out}");
    assert_eq!(callee_code, Some(0), "callee must exit 0\n{callee_out}");
    assert!(
        caller_out.contains("Active") && caller_out.contains("ok"),
        "caller must reach Active and finish\n{caller_out}"
    );
    assert!(
        callee_out.contains("Active") && callee_out.contains("ok"),
        "callee must reach Active and finish\n{callee_out}"
    );
    assert!(
        callee_out.contains("incoming call"),
        "callee must see the incoming call\n{callee_out}"
    );
}

/// Register a phone on `user`, plus any extra env pairs, headless-wav in `tmp`.
fn phone_env(host: &str, tmp: &Path, user: &str, extra: &[(&str, &str)]) -> Vec<(String, String)> {
    let mut envs = base_env(host, &tmp.join(format!("{user}.wav")));
    envs.push(("SOFTPHONE_SIP_USERNAME".into(), user.into()));
    envs.extend(extra.iter().map(|(k, v)| ((*k).into(), (*v).into())));
    envs
}

/// The three forwarding modes against a live Asterisk (call-forwarding
/// spec task 4.5). Each scenario proves the same two things: the account
/// with the rule never shows the diverted call in its incoming view, and
/// the call reaches the rule's target — where the target phone answers it
/// and the (following) caller reaches Active.
#[test]
#[ignore = "requires Docker + local Asterisk image"]
fn forwarding_diverts_in_all_three_modes() {
    let (Some(image), Some(host)) = (env_ok(IMAGE_ENV), env_ok(HOST_IP_ENV)) else {
        eprintln!("SKIP: {IMAGE_ENV} / {HOST_IP_ENV} not set (needs Docker Asterisk)");
        return;
    };
    let _harness = ASTERISK_HARNESS.lock().unwrap_or_else(|e| e.into_inner());
    let tmp = std::env::temp_dir().join(format!("softphone-it-fwd-{}", std::process::id()));
    fs::create_dir_all(&tmp).unwrap();
    let _asterisk = start_asterisk(&image, &host, &tmp);

    // A) Unconditional: 1001 forwards everything to 1003. 1002 calls 1001;
    //    the redirect reaches 1003 (which answers) and 1002 ends Active.
    let callee3 = spawn_phone(
        &phone_env(
            &host,
            &tmp,
            "1003",
            &[
                ("SOFTPHONE_HEADLESS_HOLD", "60"),
                ("SOFTPHONE_EXPECT_CALL", "70"),
            ],
        ),
        &[],
    );
    let phone1001 = spawn_phone(
        &phone_env(
            &host,
            &tmp,
            "1001",
            &[
                ("SOFTPHONE_FWD_UNCONDITIONAL", "1003"),
                ("SOFTPHONE_FWD_WAIT", "12"),
                ("SOFTPHONE_HEADLESS_HOLD", "60"),
            ],
        ),
        &[],
    );
    std::thread::sleep(Duration::from_secs(6));
    let caller2 = spawn_phone(
        &phone_env(&host, &tmp, "1002", &[("SOFTPHONE_HEADLESS_HOLD", "60")]),
        &[format!("sip:1001@{host}:{SIP_PORT}")],
    );
    let (c2_out, c2_code) = read_stdout(caller2, "unconditional-caller");
    let (p1_out, p1_code) = read_stdout(phone1001, "unconditional-phone");
    let (c3_out, c3_code) = read_stdout(callee3, "unconditional-target");
    assert_eq!(
        p1_code,
        Some(0),
        "forwarding phone never sees the call\n{p1_out}"
    );
    assert!(
        !p1_out.contains("event: IncomingCall {"),
        "unconditional forward must not show the incoming view\n{p1_out}"
    );
    assert!(
        c3_out.contains("event: IncomingCall {"),
        "target must ring\n{c3_out}"
    );
    assert_eq!(c3_code, Some(0), "target answers\n{c3_out}");
    assert!(
        c2_out.contains("Active") && c2_code == Some(0),
        "caller must follow the forward to Active\n{c2_out}"
    );

    // B) Busy: 1001 holds a live call with 1002 and forwards a second
    //    arrival (from 1004) to 1003 — the second call must not even ring
    //    at 1001; its view stays exactly one call.
    std::thread::sleep(Duration::from_secs(13)); // let scenario A's phones retire
    let callee3b = spawn_phone(
        &phone_env(
            &host,
            &tmp,
            "1003",
            &[
                ("SOFTPHONE_HEADLESS_HOLD", "40"),
                ("SOFTPHONE_EXPECT_CALL", "70"),
            ],
        ),
        &[],
    );
    let phone1001b = spawn_phone(
        &phone_env(
            &host,
            &tmp,
            "1001",
            &[
                ("SOFTPHONE_FWD_BUSY", "1003"),
                ("SOFTPHONE_HEADLESS_HOLD", "40"),
            ],
        ),
        &[],
    );
    let caller2b = spawn_phone(
        &phone_env(&host, &tmp, "1002", &[("SOFTPHONE_HEADLESS_HOLD", "30")]),
        &[format!("sip:1001@{host}:{SIP_PORT}")],
    );
    std::thread::sleep(Duration::from_secs(8));
    let caller4 = spawn_phone(
        &phone_env(&host, &tmp, "1004", &[("SOFTPHONE_HEADLESS_HOLD", "60")]),
        &[format!("sip:1001@{host}:{SIP_PORT}")],
    );
    let (c4_out, c4_code) = read_stdout(caller4, "busy-caller");
    let (c3b_out, c3b_code) = read_stdout(callee3b, "busy-target");
    let (c2b_out, c2b_code) = read_stdout(caller2b, "busy-first-caller");
    let (p1b_out, p1b_code) = read_stdout(phone1001b, "busy-phone");
    assert_eq!(
        p1b_code,
        Some(0),
        "busy phone finishes its held call\n{p1b_out}"
    );
    let rings = p1b_out.matches("event: IncomingCall {").count();
    assert_eq!(
        rings, 1,
        "the busy-diverted second call must not show in the view\n{p1b_out}"
    );
    assert!(
        c3b_out.contains("event: IncomingCall {"),
        "busy forward must reach the target\n{c3b_out}"
    );
    assert_eq!(c3b_code, Some(0), "target answers the forward\n{c3b_out}");
    assert!(
        c4_out.contains("Active") && c4_code == Some(0),
        "second caller follows the busy forward to Active\n{c4_out}"
    );
    assert!(
        c2b_out.contains("Active") && c2b_code == Some(0),
        "the first call is untouched by the busy rule\n{c2b_out}"
    );

    // C) No answer: 1001 lets a call ring past its 4-second limit; the rule
    //    diverts it to 1003, and the caller follows it there. The view DOES
    //    show this ring (it rang legitimately) — exactly one.
    // B's phones are already gone: `read_stdout` above ran each of them to
    // its exit, so no wall-clock sleep is needed to wait them out.
    let callee3c = spawn_phone(
        &phone_env(
            &host,
            &tmp,
            "1003",
            &[
                ("SOFTPHONE_HEADLESS_HOLD", "60"),
                ("SOFTPHONE_EXPECT_CALL", "70"),
            ],
        ),
        &[],
    );
    let phone1001c = spawn_phone(
        &phone_env(
            &host,
            &tmp,
            "1001",
            &[
                ("SOFTPHONE_FWD_NO_ANSWER", "1003"),
                ("SOFTPHONE_FWD_SECONDS", "4"),
                ("SOFTPHONE_FWD_WAIT", "14"),
                ("SOFTPHONE_FWD_EXPECT", "1"),
                ("SOFTPHONE_HEADLESS_HOLD", "60"),
            ],
        ),
        &[],
    );
    std::thread::sleep(Duration::from_secs(6));
    let caller2c = spawn_phone(
        &phone_env(&host, &tmp, "1002", &[("SOFTPHONE_HEADLESS_HOLD", "60")]),
        &[format!("sip:1001@{host}:{SIP_PORT}")],
    );
    let (c2c_out, c2c_code) = read_stdout(caller2c, "noanswer-caller");
    let (p1c_out, p1c_code) = read_stdout(phone1001c, "noanswer-phone");
    let (c3c_out, c3c_code) = read_stdout(callee3c, "noanswer-target");
    assert_eq!(p1c_code, Some(0), "ring-limit wait ends clean\n{p1c_out}");
    assert_eq!(
        p1c_out.matches("event: IncomingCall {").count(),
        1,
        "the ringed call appears once and is then diverted\n{p1c_out}"
    );
    assert!(
        c3c_out.contains("event: IncomingCall {"),
        "no-answer forward must reach the target\n{c3c_out}"
    );
    assert_eq!(c3c_code, Some(0), "target answers the forward\n{c3c_out}");
    assert!(
        c2c_out.contains("Active") && c2c_code == Some(0),
        "caller follows the no-answer forward to Active\n{c2c_out}"
    );
}

/// Outgoing-call ringback (outgoing-call-ringback change): Asterisk's
/// `Dial()` answers the caller's INVITE with `180 Ringing` (no SDP —
/// `progressinband` is off in the harness config), so the caller must report
/// the far-end-ringing marker (`Outgoing { ringing: true, .. }`) after dialing
/// and before the callee's answer takes the call Active.
#[test]
#[ignore = "requires Docker + local Asterisk image"]
fn outgoing_call_reports_180_ringing_before_answer() {
    let (Some(image), Some(host)) = (env_ok(IMAGE_ENV), env_ok(HOST_IP_ENV)) else {
        eprintln!("SKIP: {IMAGE_ENV} / {HOST_IP_ENV} not set (needs Docker Asterisk)");
        return;
    };
    let _harness = ASTERISK_HARNESS.lock().unwrap_or_else(|e| e.into_inner());
    let tmp = std::env::temp_dir().join(format!("softphone-it-ring-{}", std::process::id()));
    fs::create_dir_all(&tmp).unwrap();
    let _asterisk = start_asterisk(&image, &host, &tmp);

    // Callee: registered, auto-answers when the call arrives.
    let callee = spawn_phone(
        &phone_env(&host, &tmp, "1002", &[("SOFTPHONE_EXPECT_CALL", "60")]),
        &[],
    );
    std::thread::sleep(Duration::from_secs(6));

    let dest = format!("sip:1002@{host}:{SIP_PORT}");
    let caller = spawn_phone(
        &phone_env(&host, &tmp, "1001", &[("SOFTPHONE_HEADLESS_HOLD", "3")]),
        &[dest],
    );
    let (caller_out, caller_code) = read_stdout(caller, "caller");
    let (callee_out, callee_code) = read_stdout(callee, "callee");

    assert_eq!(caller_code, Some(0), "caller must exit 0\n{caller_out}");
    assert_eq!(callee_code, Some(0), "callee must exit 0\n{callee_out}");
    // Dialing alone is silent: the first outgoing snapshot carries no marker.
    assert!(
        caller_out.contains("Outgoing { ringing: false, redirect: None }"),
        "the dial itself must not mark ringing\n{caller_out}"
    );
    let ring = caller_out
        .find("Outgoing { ringing: true, redirect: None }")
        .unwrap_or_else(|| panic!("the 180 must mark the call ringing\n{caller_out}"));
    let active = caller_out
        .find("Active")
        .unwrap_or_else(|| panic!("the call must reach Active\n{caller_out}"));
    assert!(
        ring < active,
        "the 180 marker must arrive before the answer (Active)\n{caller_out}"
    );
}

/// The three transfer flavors against a live Asterisk (call-transfer spec
/// task 5.5). A dials B each time; C is the transfer target. Success is
/// written by the exit codes: A's `ok` means the REFER was accepted and its
/// call ended (blind/complete), or the call came back Active after the
/// cancel; the target's `ok` means the transfer actually reached someone.
#[test]
#[ignore = "requires Docker + local Asterisk image"]
fn transfer_works_through_asterisk() {
    let (Some(image), Some(host)) = (env_ok(IMAGE_ENV), env_ok(HOST_IP_ENV)) else {
        eprintln!("SKIP: {IMAGE_ENV} / {HOST_IP_ENV} not set (needs Docker Asterisk)");
        return;
    };
    let _harness = ASTERISK_HARNESS.lock().unwrap_or_else(|e| e.into_inner());
    let tmp = std::env::temp_dir().join(format!("softphone-it-xfer-{}", std::process::id()));
    fs::create_dir_all(&tmp).unwrap();
    let _asterisk = start_asterisk(&image, &host, &tmp);
    let dest = format!("sip:1002@{host}:{SIP_PORT}");
    let target = format!("sip:1003@{host}:{SIP_PORT}");
    // The answering side of every scenario: C is the transfer target, B the
    // transferee. Their holds outlive A's scenario so a leg that stays up
    // (the far ends connected to each other) still exits on its own.
    let target_phone = |hold: &str| {
        spawn_phone(
            &phone_env(
                &host,
                &tmp,
                "1003",
                &[
                    ("SOFTPHONE_HEADLESS_HOLD", hold),
                    ("SOFTPHONE_EXPECT_CALL", "90"),
                ],
            ),
            &[],
        )
    };
    let transferee = spawn_phone(
        &phone_env(
            &host,
            &tmp,
            "1002",
            &[
                ("SOFTPHONE_HEADLESS_HOLD", "45"),
                ("SOFTPHONE_EXPECT_CALL", "90"),
            ],
        ),
        &[],
    );
    let c_blind = target_phone("30");
    std::thread::sleep(Duration::from_secs(6));
    let a_blind = spawn_phone(
        &phone_env(
            &host,
            &tmp,
            "1001",
            &[
                ("SOFTPHONE_HEADLESS_HOLD", "60"),
                ("SOFTPHONE_XFER_TARGET", &target),
                ("SOFTPHONE_XFER_MODE", "blind"),
                ("SOFTPHONE_XFER_WINDOW", "25"),
            ],
        ),
        std::slice::from_ref(&dest),
    );
    let (a_out, a_code) = read_stdout(a_blind, "blind-caller");
    let (b_out, b_code) = read_stdout(transferee, "blind-transferee");
    let (c_out, c_code) = read_stdout(c_blind, "blind-target");
    assert_eq!(
        a_code,
        Some(0),
        "blind transfer ends the caller's leg\n{a_out}"
    );
    assert!(
        a_out.contains("ok") && !a_out.contains("notice:"),
        "accepted REFER ends the call with no refusal notice\n{a_out}"
    );
    assert!(
        c_out.contains("event: IncomingCall {"),
        "the blind target must be reached\n{c_out}"
    );
    assert_eq!(c_code, Some(0), "blind target answers\n{c_out}");
    assert!(
        b_out.contains("Active") && b_code == Some(0),
        "the transferee's call was up\n{b_out}"
    );

    // Attended + complete: consult C, both answer, complete — both legs
    // leave the app.
    let c_att = target_phone("30");
    let b_att = spawn_phone(
        &phone_env(
            &host,
            &tmp,
            "1002",
            &[
                ("SOFTPHONE_HEADLESS_HOLD", "45"),
                ("SOFTPHONE_EXPECT_CALL", "90"),
            ],
        ),
        &[],
    );
    std::thread::sleep(Duration::from_secs(6));
    let a_att = spawn_phone(
        &phone_env(
            &host,
            &tmp,
            "1001",
            &[
                ("SOFTPHONE_HEADLESS_HOLD", "60"),
                ("SOFTPHONE_XFER_TARGET", &target),
                ("SOFTPHONE_XFER_MODE", "consult"),
                ("SOFTPHONE_XFER_AFTER", "complete"),
                ("SOFTPHONE_XFER_WINDOW", "35"),
            ],
        ),
        std::slice::from_ref(&dest),
    );
    let (a2_out, a2_code) = read_stdout(a_att, "complete-caller");
    let (b2_out, b2_code) = read_stdout(b_att, "complete-transferee");
    let (c2_out, c2_code) = read_stdout(c_att, "complete-target");
    assert_eq!(
        a2_code,
        Some(0),
        "consult + complete ends the caller's leg\n{a2_out}"
    );
    assert!(
        a2_out.contains("answered: true"),
        "the consultation must reach the answered state\n{a2_out}"
    );
    assert!(
        c2_out.contains("event: IncomingCall {"),
        "the consultation target must be reached\n{c2_out}"
    );
    assert_eq!(c2_code, Some(0), "consultation target answers\n{c2_out}");
    assert!(
        b2_out.contains("Active") && b2_code == Some(0),
        "the transferee's call was up\n{b2_out}"
    );

    // Consult + cancel: C answers, the user cancels — call A must come back
    // Active (the window verdict reads `established` after the re-arm).
    let c_cancel = target_phone("30");
    let b_cancel = spawn_phone(
        &phone_env(
            &host,
            &tmp,
            "1002",
            &[
                ("SOFTPHONE_HEADLESS_HOLD", "45"),
                ("SOFTPHONE_EXPECT_CALL", "90"),
            ],
        ),
        &[],
    );
    std::thread::sleep(Duration::from_secs(6));
    let a_cancel = spawn_phone(
        &phone_env(
            &host,
            &tmp,
            "1001",
            &[
                ("SOFTPHONE_HEADLESS_HOLD", "60"),
                ("SOFTPHONE_XFER_TARGET", &target),
                ("SOFTPHONE_XFER_MODE", "consult"),
                ("SOFTPHONE_XFER_AFTER", "cancel"),
                ("SOFTPHONE_XFER_WINDOW", "20"),
            ],
        ),
        &[dest],
    );
    let (a3_out, a3_code) = read_stdout(a_cancel, "cancel-caller");
    let (b3_out, b3_code) = read_stdout(b_cancel, "cancel-transferee");
    let (c3_out, c3_code) = read_stdout(c_cancel, "cancel-target");
    assert_eq!(
        a3_code,
        Some(0),
        "a cancelled consultation returns call A to active\n{a3_out}"
    );
    assert!(
        a3_out.contains("answered: true"),
        "the consultation must reach the answered state\n{a3_out}"
    );
    assert!(
        c3_out.contains("event: IncomingCall {"),
        "the cancelled consultation was reached\n{c3_out}"
    );
    assert_eq!(
        c3_code,
        Some(0),
        "consultation target exits cleanly\n{c3_out}"
    );
    assert!(
        b3_out.contains("Active") && b3_code == Some(0),
        "the first call stayed up through the cancel\n{b3_out}"
    );
}

/// Wait for `done` with a deadline, driving the phone's poll each step.
fn run_within_deadline(
    phone: &mut softphone_core::phone::Phone,
    done: &dyn Fn(&mut softphone_core::phone::Phone) -> bool,
) {
    let deadline = Instant::now() + Duration::from_secs(45);
    loop {
        for _ in phone.poll() {}
        if done(phone) {
            return;
        }
        assert!(Instant::now() < deadline, "condition not met in time");
        std::thread::sleep(Duration::from_millis(200));
    }
}

/// Two accounts on one `Phone` (the real baresip engine) behind one
/// Asterisk: both register; line 1's call stays active while line 2 runs a
/// concurrent call; history rows carry each line's own AOR
/// (multi-account-port task 5.2, ported from the parked branch).
#[test]
#[ignore = "requires Docker + local Asterisk image"]
fn two_lines_concurrent_calls_and_history() {
    use softphone_core::phone::{baresip_engine, headless_options, Phone};
    use softphone_core::{AccountConfig, AccountState, CallState, Transport};
    use std::sync::Arc;

    let image = match env_ok(IMAGE_ENV) {
        Some(i) => i,
        None => {
            eprintln!("SKIP: {IMAGE_ENV} not set (needs Docker Asterisk image)");
            return;
        }
    };
    let host = match env_ok(HOST_IP_ENV) {
        Some(h) => h,
        None => {
            eprintln!("SKIP: {HOST_IP_ENV} not set (needs a routable LAN IP)");
            return;
        }
    };

    let _harness = ASTERISK_HARNESS.lock().unwrap_or_else(|e| e.into_inner());
    let tmp = std::env::temp_dir().join(format!("softphone-it-two-lines-{}", std::process::id()));
    let cfg_dir = tmp.join("etc-asterisk");
    write_asterisk_config(&cfg_dir);
    let container = format!("softphone-it-asterisk-two-lines-{}", std::process::id());
    let status = Command::new("docker")
        .args([
            "run",
            "-d",
            "--name",
            &container,
            "-v",
            &format!("{}:/etc/asterisk", cfg_dir.display()),
            "-p",
            &format!("{host}:{SIP_PORT}:5060/udp"),
            "-p",
            &format!("{host}:{}:5060/tcp", SIP_PORT + 1),
            &image,
        ])
        .status()
        .expect("docker run");
    assert!(status.success(), "docker run failed");
    struct Cleanup(String, PathBuf);
    impl Drop for Cleanup {
        fn drop(&mut self) {
            let _ = Command::new("docker").args(["rm", "-f", &self.0]).status();
            let _ = fs::remove_dir_all(&self.1);
        }
    }
    let _cleanup = Cleanup(container, tmp.clone());
    assert!(
        wait_for_udp(&host, SIP_PORT, Duration::from_secs(30)),
        "Asterisk did not open the SIP port"
    );
    std::thread::sleep(Duration::from_secs(2));

    // The far ends: one standalone CLI phone per line, each auto-answering
    // its incoming call and exiting 0 once it is hung up from our side. One
    // per line because a CLI phone holds a single call: a second INVITE to
    // the same endpoint is busy-rejected by its own core.
    let spawn_endpoint = |user: &str| {
        let mut env = base_env(&host, &tmp.join(format!("endpoint{user}.wav")));
        env.push(("SOFTPHONE_SIP_USERNAME".into(), user.into()));
        spawn_phone(&env, &[])
    };
    let endpoint3 = spawn_endpoint("1003");
    let endpoint4 = spawn_endpoint("1004");
    std::thread::sleep(Duration::from_secs(6));

    let mut phone = Phone::new(baresip_engine());
    let db = softphone_core::db::Db::open(&tmp).expect("history db");
    {
        let conn = db.lock().expect("db lock");
        softphone_core::history::create_table(&conn).expect("history table");
        softphone_core::contacts::create_table(&conn).expect("contacts table");
    }
    phone = phone.with_db(Arc::new(db));
    phone
        .start(headless_options(
            tmp.join("two-lines.wav").display().to_string(),
        ))
        .expect("engine start");

    let cfg_for = |user: &str| AccountConfig {
        server: format!("{host}:{SIP_PORT}"),
        username: user.into(),
        password: "testpass".into(),
        display_name: None,
        transport: Transport::Udp,
        stun_server: None,
        codecs: Vec::new(),
        forwarding: Default::default(),
    };
    let ua1 = phone.register_account(cfg_for("1001")).expect("1001");
    let ua2 = phone.register_account(cfg_for("1002")).expect("1002");

    run_within_deadline(&mut phone, &|p: &mut Phone| {
        p.account_state(ua1) == AccountState::Registered
            && p.account_state(ua2) == AccountState::Registered
    });

    // Line 1 dials 1003; the endpoint answers.
    let call1 = phone
        .place_call(ua1, format!("sip:1003@{host}:{SIP_PORT}"))
        .expect("place call on line 1");
    run_within_deadline(&mut phone, &|p: &mut Phone| {
        *p.call_state(call1) == CallState::Active
    });

    // While line 1 is active, line 2 dials the other endpoint: two live
    // calls, one per account.
    let call2 = phone
        .place_call(ua2, format!("sip:1004@{host}:{SIP_PORT}"))
        .expect("place call on line 2");
    run_within_deadline(&mut phone, &|p: &mut Phone| {
        *p.call_state(call2) == CallState::Active
    });
    assert_ne!(call1, call2, "two distinct calls");
    assert_eq!(
        *phone.call_state(call1),
        CallState::Active,
        "line 1 still active while line 2 went active"
    );

    // Hang both up; the poll then persists one history row per line.
    phone.hangup(call1).expect("hangup line 1");
    phone.hangup(call2).expect("hangup line 2");
    run_within_deadline(&mut phone, &|p: &mut Phone| p.call_ids().is_empty());
    phone.stop();
    std::thread::sleep(Duration::from_secs(1));

    let recents = phone.recent_calls(10);
    let rows_for = |user: &str| {
        recents
            .iter()
            .filter(|r| {
                r.account_address
                    .as_deref()
                    .unwrap_or("")
                    .contains(&format!("{user}@"))
            })
            .count()
    };
    assert!(
        rows_for("1001") >= 1,
        "line 1 history row tagged with 1001 AOR: {recents:?}"
    );
    assert!(
        rows_for("1002") >= 1,
        "line 2 history row tagged with 1002 AOR: {recents:?}"
    );

    let (out3, code3) = read_stdout(endpoint3, "endpoint3");
    let (out4, code4) = read_stdout(endpoint4, "endpoint4");
    assert_eq!(code3, Some(0), "endpoint3 must exit 0\n{out3}");
    assert_eq!(code4, Some(0), "endpoint4 must exit 0\n{out4}");
    assert!(
        out3.contains("incoming call"),
        "far end of line 1 must see the incoming call"
    );
    assert!(
        out4.contains("incoming call"),
        "far end of line 2 must see the incoming call"
    );
}
