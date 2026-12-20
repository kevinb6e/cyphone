//! Message-waiting end to end against a minimal SIP UAS.
//!
//! The engine's own `mwi` module subscribes to `message-summary` when the
//! account registers; the UAS answers that SUBSCRIBE and sends a NOTIFY
//! reporting one unheard message. The phone must report the server's number
//! — the whole presence-mwi message-waiting path over real SIP.
//!
//! The server is this test's own UAS rather than the Asterisk harness: the
//! PBX rejects an outside subscriber's `message-summary` SUBSCRIBE with 404
//! (its resource lookup wants an AOR of its own naming), and it then falls
//! back to unsolicited NOTIFYs that no sane client can match to a dialog.
//! A UAS is the protocol peer the engine actually talks to, it answers
//! deterministically, and it needs no Docker.

// Switched off in shipped builds (`softphone-core/src/features.rs`): this
// file is message-waiting, which is built but not enabled. Run it with
// `cargo test --features unproven`.
#![cfg(feature = "unproven")]

use std::io::{BufRead, BufReader};
use std::net::UdpSocket;
use std::process::{Child, Command, Stdio};
use std::sync::mpsc::channel;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

/// Header lookup, case-insensitive, on a raw SIP message.
fn header(msg: &str, name: &str) -> Option<String> {
    msg.lines()
        .filter_map(|l| l.split_once(':'))
        .find(|(h, _)| h.trim().eq_ignore_ascii_case(name))
        .map(|(_, v)| v.trim().to_string())
}

fn request_line(msg: &str) -> &str {
    msg.lines()
        .next()
        .and_then(|l| l.split_whitespace().next())
        .unwrap_or_default()
}

/// A 200 OK to `request`, copying the transaction headers back. `to_tag` is
/// appended to To so the subscriber can match the dialog.
fn reply(request: &str, to_tag: &str, contact: Option<&str>) -> String {
    let get = |name: &str| header(request, name).unwrap_or_default();
    let to = get("To");
    let to = if to.contains("tag=") {
        to
    } else {
        format!("{to};tag={to_tag}")
    };
    let mut out = format!(
        "SIP/2.0 200 OK\r\nVia: {}\r\nFrom: {}\r\nTo: {to}\r\n\
         Call-ID: {}\r\nCSeq: {}\r\n",
        get("Via"),
        get("From"),
        get("Call-ID"),
        get("CSeq"),
    );
    if let Some(c) = contact {
        out.push_str(&format!("Contact: {c};expires=600\r\n"));
    }
    out.push_str("Content-Length: 0\r\n\r\n");
    out
}

/// A Contact header value reduced to the URI a request line can carry: no
/// angle brackets, no parameters.
fn bare_uri(contact: &str) -> String {
    let inner = contact
        .trim()
        .strip_prefix('<')
        .and_then(|c| c.split_once('>').map(|(uri, _)| uri))
        .map(str::to_string)
        .unwrap_or_else(|| contact.trim().to_string());
    inner.split(';').next().unwrap_or_default().to_string()
}

/// The server's NOTIFY inside the dialog the SUBSCRIBE opened, carrying one
/// unheard message. `via` is this server's own address, as it appears in the
/// Via header.
fn notify(subscribe: &str, to_tag: &str, cseq: u32, via: &str) -> String {
    let get = |name: &str| header(subscribe, name).unwrap_or_default();
    let from = get("To");
    let from = if from.contains("tag=") {
        from
    } else {
        format!("{from};tag={to_tag}")
    };
    let body = "Messages-Waiting: yes\r\nMessage-Account: sip:1001@127.0.0.1\r\n\
                Voice-Message: 1/1 (0/0)\r\n";
    format!(
        "NOTIFY {uri} SIP/2.0\r\nVia: SIP/2.0/UDP {via};rport;branch=z9hG4bKmwi{cseq}\r\n\
         Max-Forwards: 70\r\nFrom: {from}\r\nTo: {}\r\nCall-ID: {}\r\n\
         CSeq: {cseq} NOTIFY\r\nSubscription-State: active;expires=600\r\n\
         Event: message-summary\r\nContent-Type: application/simple-message-summary\r\n\
         Content-Length: {len}\r\n\r\n{body}",
        get("From"),
        get("Call-ID"),
        uri = bare_uri(&get("Contact")),
        len = body.len(),
    )
}

/// Serve SIP until the test drops the socket: answer REGISTER and SUBSCRIBE,
/// then push the message-waiting NOTIFY once the subscription exists.
fn serve(socket: UdpSocket, subscribed: std::sync::mpsc::Sender<()>) {
    let via = socket.local_addr().expect("bound address").to_string();
    let mut buf = [0u8; 8192];
    let mut notifies = 0u32;
    loop {
        let Ok((n, peer)) = socket.recv_from(&mut buf) else {
            return;
        };
        let msg = String::from_utf8_lossy(&buf[..n]).to_string();
        match request_line(&msg) {
            "REGISTER" => {
                let contact = header(&msg, "Contact");
                let _ = socket.send_to(reply(&msg, "srvreg", contact.as_deref()).as_bytes(), peer);
            }
            "SUBSCRIBE" => {
                // Expires: 0 is the engine quitting: acknowledge it and send
                // nothing more, or the NOTIFY after the unsubscription would
                // look like a fresh subscribe to this test.
                if header(&msg, "Expires").as_deref() == Some("0") {
                    let _ = socket.send_to(reply(&msg, "srvsub", None).as_bytes(), peer);
                    continue;
                }
                // A 200 to a SUBSCRIBE must carry a Contact: re builds the
                // dialog from it and drops the subscription without one.
                let contact = format!("<sip:1001@{via}>");
                let _ = socket.send_to(reply(&msg, "srvsub", Some(&contact)).as_bytes(), peer);
                notifies += 1;
                let n = notify(&msg, "srvsub", notifies, &via);
                let _ = socket.send_to(n.as_bytes(), peer);
                let _ = subscribed.send(());
            }
            _ => {}
        }
    }
}

/// Collect the child's stdout in the background, so a hung phone cannot hang
/// the test and the lines are still there to assert on.
fn collect_stdout(child: &mut Child) -> Arc<Mutex<String>> {
    let seen = Arc::new(Mutex::new(String::new()));
    let sink = Arc::clone(&seen);
    let stdout = child.stdout.take().expect("stdout piped");
    std::thread::spawn(move || {
        let mut reader = BufReader::new(stdout);
        let mut line = String::new();
        loop {
            line.clear();
            match reader.read_line(&mut line) {
                Ok(0) | Err(_) => break,
                Ok(_) => sink.lock().expect("stdout buffer").push_str(&line),
            }
        }
    });
    seen
}

/// Wait for the child to exit; `None` when the deadline passed first.
fn wait_exit(child: &mut Child, deadline: Duration) -> Option<std::process::ExitStatus> {
    let until = Instant::now() + deadline;
    while Instant::now() < until {
        match child.try_wait().expect("wait") {
            Some(status) => return Some(status),
            None => std::thread::sleep(Duration::from_millis(100)),
        }
    }
    let _ = child.kill();
    None
}

#[test]
fn message_summary_moves_the_voicemail_count() {
    let socket = UdpSocket::bind("127.0.0.1:0").expect("bind SIP port");
    let port = socket.local_addr().expect("bound address").port();
    let (subscribed_tx, subscribed_rx) = channel();
    std::thread::spawn(move || serve(socket, subscribed_tx));

    let wav = std::env::temp_dir().join(format!("softphone-mwi-{}.wav", std::process::id()));
    let mut child = Command::new(env!("CARGO_BIN_EXE_softphone-cli"))
        // The developer's environment must not change the scenario: a
        // transport the UAS does not serve, a headless hold, forwarding
        // rules or an expected call would all rewrite what this test proves.
        .env_remove("SOFTPHONE_SIP_STUN")
        .env_remove("SOFTPHONE_SIP_TRANSPORT")
        .env_remove("SOFTPHONE_HEADLESS_HOLD")
        .env_remove("SOFTPHONE_EXPECT_CALL")
        .env_remove("SOFTPHONE_FWD_UNCONDITIONAL")
        .env_remove("SOFTPHONE_FWD_BUSY")
        .env_remove("SOFTPHONE_FWD_NO_ANSWER")
        .env_remove("SOFTPHONE_FWD_SECONDS")
        .env("SOFTPHONE_SIP_SERVER", format!("127.0.0.1:{port}"))
        .env("SOFTPHONE_SIP_USERNAME", "1001")
        .env("SOFTPHONE_SIP_PASSWORD", "testpass")
        .env("SOFTPHONE_HEADLESS", "1")
        .env("SOFTPHONE_HEADLESS_WAV", wav.display().to_string())
        .env("SOFTPHONE_WAIT_VOICEMAIL", "1")
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .expect("spawn softphone-cli");
    let seen = collect_stdout(&mut child);

    // The subscription must happen, then the phone exits on its own with
    // "ok" once the count reaches the server's number.
    subscribed_rx
        .recv_timeout(Duration::from_secs(20))
        .expect("the engine must subscribe to message-summary");
    let status = wait_exit(&mut child, Duration::from_secs(20));
    std::thread::sleep(Duration::from_millis(100));
    let out = seen.lock().expect("stdout buffer").clone();

    assert_eq!(
        status.and_then(|s| s.code()),
        Some(0),
        "the phone must see the count move and exit cleanly\n{out}"
    );
    assert!(
        out.contains("voicemail count is 1"),
        "the server's count never reached the phone\n{out}"
    );
}
