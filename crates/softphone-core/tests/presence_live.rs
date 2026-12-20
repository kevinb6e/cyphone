//! Presence subscription over real SIP, against a minimal UAS.
//!
//! The unit tests script the engine seam; this one runs the real engine so
//! the sipevent subscription, its callbacks and the PIDF parse are exercised
//! where they actually run. The UAS answers the REGISTER and the presence
//! SUBSCRIBE and publishes "busy" in PIDF.

// Switched off in shipped builds (`softphone-core/src/features.rs`): this
// file is presence subscription, which is built but not enabled. Run it with
// `cargo test --features unproven`.
#![cfg(feature = "unproven")]

use std::net::UdpSocket;
use std::sync::mpsc::channel;
use std::time::{Duration, Instant};

use softphone_core::config::{AccountConfig, Transport};
use softphone_core::db::Db;
use softphone_core::engine::{PhoneEvent, PresenceStatus};
use softphone_core::phone::Phone;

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

fn bare_uri(contact: &str) -> String {
    contact
        .trim()
        .strip_prefix('<')
        .and_then(|c| c.split_once('>').map(|(uri, _)| uri))
        .unwrap_or_else(|| contact.trim())
        .to_string()
}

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

/// The PIDF a presence publisher sends: open for basic, busy in RPID.
fn notify(subscribe: &str, to_tag: &str, via: &str) -> String {
    let get = |name: &str| header(subscribe, name).unwrap_or_default();
    let from = get("To");
    let from = if from.contains("tag=") {
        from
    } else {
        format!("{from};tag={to_tag}")
    };
    let body = "<?xml version=\"1.0\"?><presence xmlns=\"urn:ietf:params:xml:ns:pidf\" \
                xmlns:rpid=\"urn:ietf:params:xml:ns:pidf:rpid\"><tuple id=\"t1\">\
                <status><basic>open</basic><rpid:busy/></status></tuple></presence>";
    format!(
        "NOTIFY {} SIP/2.0\r\nVia: SIP/2.0/UDP {via};rport;branch=z9hG4bKpres1\r\n\
         Max-Forwards: 70\r\nFrom: {from}\r\nTo: {}\r\nCall-ID: {}\r\n\
         CSeq: 1 NOTIFY\r\nSubscription-State: active;expires=600\r\n\
         Event: presence\r\nContent-Type: application/pidf+xml\r\n\
         Content-Length: {}\r\n\r\n{body}",
        bare_uri(&get("Contact")),
        get("From"),
        get("Call-ID"),
        body.len(),
    )
}

fn serve(
    socket: UdpSocket,
    subscribed: std::sync::mpsc::Sender<()>,
    unsubscribed: std::sync::mpsc::Sender<()>,
) {
    let via = socket.local_addr().expect("bound address").to_string();
    let mut buf = [0u8; 8192];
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
                // Expires: 0 is the teardown refresh the engine sends when
                // it quits (presence-mwi: subscriptions do not outlive it).
                if header(&msg, "Expires").as_deref() == Some("0") {
                    let _ = socket.send_to(reply(&msg, "srvsub", None).as_bytes(), peer);
                    let _ = unsubscribed.send(());
                    continue;
                }
                let contact = format!("<sip:alice@{via}>");
                let _ = socket.send_to(reply(&msg, "srvsub", Some(&contact)).as_bytes(), peer);
                let _ = socket.send_to(notify(&msg, "srvsub", &via).as_bytes(), peer);
                let _ = subscribed.send(());
            }
            _ => {}
        }
    }
}

fn config(port: u16) -> AccountConfig {
    AccountConfig {
        server: format!("127.0.0.1:{port}"),
        username: "1001".into(),
        password: "testpass".into(),
        display_name: None,
        transport: Transport::Udp,
        stun_server: None,
        codecs: Vec::new(),
        forwarding: Default::default(),
    }
}

#[test]
fn a_watched_contact_reports_its_presence() {
    let socket = UdpSocket::bind("127.0.0.1:0").expect("bind SIP port");
    let port = socket.local_addr().expect("bound address").port();
    let (subscribed_tx, subscribed_rx) = channel();
    let (unsubscribed_tx, unsubscribed_rx) = channel();
    std::thread::spawn(move || serve(socket, subscribed_tx, unsubscribed_tx));

    let db = std::sync::Arc::new(Db::memory());
    softphone_core::contacts::create_table(&db.lock().unwrap()).expect("contacts table");
    let wav = std::env::temp_dir().join(format!("softphone-presence-{}.wav", std::process::id()));
    let mut phone = Phone::new(softphone_core::phone::baresip_engine()).with_db(db);
    phone
        .start(softphone_core::phone::headless_options(
            wav.display().to_string(),
        ))
        .expect("engine starts");
    // The contact's URI carries the UAS port: sipevent sends to the URI's
    // own address, so a bare host would go to 5060 and never arrive.
    let contact = phone
        .add_contact("Alice", &format!("alice@127.0.0.1:{port}"), false)
        .expect("contact saved");
    phone
        .register_account(config(port))
        .expect("account accepted");

    subscribed_rx
        .recv_timeout(Duration::from_secs(20))
        .expect("the engine must subscribe to the contact's presence");

    let deadline = Instant::now() + Duration::from_secs(20);
    let mut seen: Option<(i64, PresenceStatus)> = None;
    while Instant::now() < deadline && seen.is_none() {
        for ev in phone.poll() {
            if let PhoneEvent::PresenceStatus { contact_id, status } = ev {
                seen = Some((contact_id, status));
            }
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    assert_eq!(
        seen,
        Some((contact.id, PresenceStatus::Busy)),
        "the PIDF body's RPID busy must reach the contact"
    );
    // Quitting tears the subscription down instead of leaving the server to
    // wait out its expiry.
    phone.stop();
    unsubscribed_rx
        .recv_timeout(Duration::from_secs(10))
        .expect("quitting must unSUBSCRIBE");
}
