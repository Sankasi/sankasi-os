//! BL3296 to BL3299 end to end: redaction in the payload, consent, TLS 1.3 to a real local server, the offline queue and its schedule.

use sankasi_crash_report::metadata::SystemSource;
use sankasi_crash_report::queue::Queue;
use sankasi_crash_report::redact::Context;
use sankasi_crash_report::upload::{Network, TlsTransport, Transport, UploadError};
use sankasi_crash_report::*;
use std::cell::{Cell, RefCell};
use std::io::{Read, Write};
use std::sync::Arc;

struct Sys;
impl SystemSource for Sys {
    fn os_release(&self) -> String { "NAME=\"Sankasi OS\"\nVERSION_ID=\"1.2\"\n".into() }
    fn kernel(&self) -> String { "Linux 6.12.1".into() }
    fn lspci(&self) -> String { "00:02.0 \"VGA compatible controller\" \"Intel\" \"UHD\"\n".into() }
    fn theme(&self) -> Option<String> { Some("obsidian".into()) }
    fn hostname(&self) -> Option<String> { Some("laptop-7".into()) }
}

fn ctx() -> Context {
    Context { home: Some("/home/testuser".into()), username: Some("testuser".into()), hostname: Some("laptop-7".into()) }
}

fn report() -> Report {
    Report {
        app_name: "Notes".into(),
        app_version: "2.4.1".into(),
        text: "Signal: SIGSEGV\nHOME=/home/testuser PASSWORD=secret\n#0 save (/home/testuser/notes/a.txt)\n".into(),
        comment: Some("I was saving as testuser".into()),
    }
}

struct Net(Cell<bool>);
impl Network for Net {
    fn online(&self) -> bool { self.0.get() }
}

#[derive(Default)]
struct Fake {
    posts: RefCell<Vec<String>>,
    fail: Cell<bool>,
}
impl Transport for Fake {
    fn post(&self, _url: &str, body: &[u8]) -> Result<(), UploadError> {
        if self.fail.get() {
            return Err(UploadError::Transient("down".into()));
        }
        self.posts.borrow_mut().push(String::from_utf8_lossy(body).into_owned());
        Ok(())
    }
}

#[test]
fn the_payload_has_the_redacted_text_and_the_metadata_and_never_the_secret_or_the_names() {
    let body = payload(&report(), &ctx(), &Sys);
    for bad in ["secret", "/home/testuser", "testuser", "laptop-7"] {
        assert!(!body.contains(bad), "{bad} in {body}");
    }
    let v: serde_json::Value = serde_json::from_str(&body).unwrap();
    assert_eq!(v["metadata"]["app_name"], "Notes");
    assert_eq!(v["metadata"]["kernel"], "Linux 6.12.1");
    assert!(v["report"].as_str().unwrap().contains("PASSWORD=[REDACTED]"));
    assert!(v["redactions"].as_u64().unwrap() >= 2);
}

#[test]
fn without_this_reports_consent_nothing_is_sent_or_stored_and_with_it_the_report_goes() {
    let d = tempfile::tempdir().unwrap();
    let q = Queue::new(d.path());
    let (t, n) = (Fake::default(), Net(Cell::new(true)));
    assert_eq!(submit(&report(), false, &ctx(), &Sys, &t, &n, &q, Some("https://x/y"), 100), Err(SubmitError::NoConsent));
    assert!(t.posts.borrow().is_empty() && q.count() == 0, "no consent: no upload, nothing queued");
    // consent is per report: the next one without it is refused again (nothing was remembered)
    assert_eq!(submit(&report(), true, &ctx(), &Sys, &t, &n, &q, Some("https://x/y"), 101), Ok(Outcome::Sent));
    assert_eq!(t.posts.borrow().len(), 1);
    assert_eq!(submit(&report(), false, &ctx(), &Sys, &t, &n, &q, Some("https://x/y"), 102), Err(SubmitError::NoConsent));
}

#[test]
fn offline_crashes_are_queued_and_leave_on_the_schedule_when_the_network_returns() {
    let d = tempfile::tempdir().unwrap();
    let q = Queue::new(d.path());
    let (t, n) = (Fake::default(), Net(Cell::new(false)));
    let url = Some("https://x/y");
    for i in 0..3 {
        assert!(matches!(submit(&report(), true, &ctx(), &Sys, &t, &n, &q, url, 1000 + i), Ok(Outcome::Queued(_))));
    }
    assert_eq!(q.count(), 3);
    // offline: a pass tries nothing and counts no failure
    assert_eq!(process_queue(&q, &t, &n, url, 1100), Run { waiting: 3, ..Default::default() });
    assert!(q.entries().iter().all(|e| e.failures == 0));
    // back online, but the server is still down: all fail once, the retry is 1 minute away
    n.0.set(true);
    t.fail.set(true);
    assert_eq!(process_queue(&q, &t, &n, url, 1200), Run { failed: 3, ..Default::default() });
    assert!(process_queue(&q, &t, &n, url, 1259).sent == 0 && q.due(1259).is_empty());
    // the server is back: within a minute of the retry time every report is sent and the queue empties
    t.fail.set(false);
    let r = process_queue(&q, &t, &n, url, 1260);
    assert_eq!((r.sent, q.count()), (3, 0));
    assert_eq!(t.posts.borrow().len(), 3);
}

#[test]
fn a_failed_upload_is_queued_with_its_backoff_and_no_server_set_up_keeps_reports_waiting() {
    let d = tempfile::tempdir().unwrap();
    let q = Queue::new(d.path());
    let (t, n) = (Fake::default(), Net(Cell::new(true)));
    t.fail.set(true);
    assert!(matches!(submit(&report(), true, &ctx(), &Sys, &t, &n, &q, Some("https://x/y"), 10), Ok(Outcome::Queued(_))));
    assert_eq!(process_queue(&q, &t, &n, None, 99999), Run { waiting: 1, ..Default::default() }, "no endpoint: it waits");
    assert_eq!(q.count(), 1);
}

// ---- TLS 1.3 against a real local server ----

struct TestServer {
    port: u16,
    root: rustls::pki_types::CertificateDer<'static>,
    rx: std::sync::mpsc::Receiver<(String, String)>,
}

fn serve(tls12_only: bool) -> TestServer {
    let versions: &[&rustls::SupportedProtocolVersion] = if tls12_only { &[&rustls::version::TLS12] } else { &[&rustls::version::TLS13] };
    let mut params = rcgen::CertificateParams::new(vec!["localhost".to_string()]).unwrap();
    params.subject_alt_names.push(rcgen::SanType::IpAddress("127.0.0.1".parse().unwrap()));
    let key = rcgen::KeyPair::generate().unwrap();
    let cert = params.self_signed(&key).unwrap();
    let der = cert.der().clone();
    #[allow(deprecated)] // BL4845 warnings sweep
    let provider = Arc::new(rustls::crypto::ring::default_provider());
    let cfg = rustls::ServerConfig::builder_with_provider(provider)
        .with_protocol_versions(versions)
        .unwrap()
        .with_no_client_auth()
        .with_single_cert(vec![der.clone()], rustls::pki_types::PrivateKeyDer::try_from(key.serialize_der()).unwrap())
        .unwrap();
    let cfg = Arc::new(cfg);
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        for stream in listener.incoming().flatten() {
            let mut conn = rustls::ServerConnection::new(cfg.clone()).unwrap();
            let mut s = stream;
            let mut tls = rustls::Stream::new(&mut conn, &mut s);
            let mut buf = vec![0u8; 65536];
            let mut got = Vec::new();
            loop {
                match tls.read(&mut buf) {
                    Ok(0) | Err(_) => break,
                    Ok(n) => {
                        got.extend_from_slice(&buf[..n]);
                        let text = String::from_utf8_lossy(&got).into_owned();
                        if let Some(h) = text.find("\r\n\r\n") {
                            let len: usize = text[..h].lines().find_map(|l| l.to_ascii_lowercase().strip_prefix("content-length:").map(|v| v.trim().parse().unwrap_or(0))).unwrap_or(0);
                            if got.len() >= h + 4 + len {
                                break;
                            }
                        }
                    }
                }
            }
            let version = format!("{:?}", tls.conn.protocol_version());
            let _ = tls.write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 0\r\nConnection: close\r\n\r\n");
            let _ = tls.flush();
            let text = String::from_utf8_lossy(&got).into_owned();
            let body = text.split("\r\n\r\n").nth(1).unwrap_or("").to_string();
            let _ = tx.send((version, body));
        }
    });
    TestServer { port, root: der, rx }
}

#[test]
fn the_real_transport_connects_with_tls_1_3_and_the_server_receives_the_payload() {
    let srv = serve(false);
    let transport = TlsTransport::new(vec![srv.root.clone()]);
    let d = tempfile::tempdir().unwrap();
    let q = Queue::new(d.path());
    let url = format!("https://127.0.0.1:{}/v1/report", srv.port);
    let out = submit(&report(), true, &ctx(), &Sys, &transport, &Net(Cell::new(true)), &q, Some(&url), 5);
    assert_eq!(out, Ok(Outcome::Sent), "queue: {:?}", q.entries());
    let (version, body) = srv.rx.recv_timeout(std::time::Duration::from_secs(5)).unwrap();
    assert_eq!(version, "Some(TLSv1_3)", "TLS 1.3");
    assert_eq!(body, payload(&report(), &ctx(), &Sys), "the server got the payload");
    assert!(!body.contains("secret"));
}

#[test]
fn a_server_that_only_speaks_tls_1_2_is_refused_and_plain_http_is_never_used() {
    let srv = serve(true);
    let transport = TlsTransport::new(vec![srv.root.clone()]);
    let r = transport.post(&format!("https://127.0.0.1:{}/x", srv.port), b"{}");
    assert!(matches!(r, Err(UploadError::Transient(_))), "{r:?}");
    assert_eq!(transport.post("http://127.0.0.1:1/x", b"{}"), Err(UploadError::NotHttps));
}
