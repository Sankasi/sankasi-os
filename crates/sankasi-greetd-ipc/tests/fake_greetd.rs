//! sankasi-greetd-ipc against a fake greetd on a real UNIX socket.
//!
//! The fake keeps greetd's state across connections: a session whose authentication failed stays "being configured"
//! until it is cancelled (BL4360), and only one session can be configured at a time.

use sankasi_greetd_ipc::codec::{self, SyncCodec};
use sankasi_greetd_ipc::{AuthMessageType, Client, ErrorType, Request, Response};
use std::io::{Read, Write};
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::PathBuf;
use std::thread::JoinHandle;

const PASSWORD: &str = "correct horse";

struct Fake {
    _dir: tempfile::TempDir,
    path: PathBuf,
    handle: JoinHandle<Vec<Request>>,
}

/// A fake greetd serving `connections` connections; returns every request it received, in order.
fn fake_greetd(connections: usize) -> Fake {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("greetd.sock");
    let listener = UnixListener::bind(&path).unwrap();
    let handle = std::thread::spawn(move || {
        let mut pending = false;
        let mut seen = Vec::new();
        for _ in 0..connections {
            let (mut s, _) = listener.accept().unwrap();
            while let Ok(req) = Request::read_from(&mut s) {
                seen.push(req.clone());
                let reply = match req {
                    Request::CreateSession { .. } if pending => Response::Error {
                        error_type: ErrorType::Error,
                        description: "a session is already being configured".into(),
                    },
                    Request::CreateSession { username } if username == "nobody-here" => Response::Error {
                        error_type: ErrorType::Error,
                        description: "unknown user".into(),
                    },
                    Request::CreateSession { .. } => {
                        pending = true;
                        Response::AuthMessage { auth_message_type: AuthMessageType::Secret, auth_message: "Password: ".into() }
                    }
                    Request::PostAuthMessageResponse { response } if response.as_deref() == Some(PASSWORD) => Response::Success,
                    Request::PostAuthMessageResponse { .. } => Response::Error {
                        error_type: ErrorType::AuthError,
                        description: "pam_authenticate: AUTH_ERR".into(),
                    },
                    Request::CancelSession => {
                        pending = false;
                        Response::Success
                    }
                    Request::StartSession { .. } => {
                        pending = false;
                        Response::Success
                    }
                };
                reply.write_to(&mut s).unwrap();
            }
        }
        seen
    });
    Fake { _dir: dir, path, handle }
}

fn session_cmd() -> (Vec<String>, Vec<String>) {
    (vec!["/usr/bin/sankasi-session".into()], vec!["XDG_SESSION_TYPE=wayland".into()])
}

#[test]
fn a_correct_password_authenticates_and_starts_the_session() {
    let fake = fake_greetd(1);
    let mut c = Client::connect(&fake.path).unwrap();
    assert_eq!(
        c.create_session("robin").unwrap(),
        Response::AuthMessage { auth_message_type: AuthMessageType::Secret, auth_message: "Password: ".into() }
    );
    assert_eq!(c.post_auth_message_response(Some(PASSWORD.into())).unwrap(), Response::Success);
    let (cmd, env) = session_cmd();
    assert_eq!(c.start_session(cmd.clone(), env.clone()).unwrap(), Response::Success);
    drop(c);
    let seen = fake.handle.join().unwrap();
    assert_eq!(
        seen,
        vec![
            Request::CreateSession { username: "robin".into() },
            Request::PostAuthMessageResponse { response: Some(PASSWORD.into()) },
            Request::StartSession { cmd, env },
        ]
    );
}

/// BL4360: a failed password leaves greetd's session open; the greeter cancels it, and the correct password then works.
#[test]
fn bl4360_a_failed_password_then_the_correct_one_logs_in() {
    let fake = fake_greetd(2);

    // first attempt: wrong password
    let mut c = Client::connect(&fake.path).unwrap();
    assert!(matches!(c.create_session("robin").unwrap(), Response::AuthMessage { auth_message_type: AuthMessageType::Secret, .. }));
    match c.post_auth_message_response(Some("wrong".into())).unwrap() {
        Response::Error { error_type: ErrorType::AuthError, description } => assert!(description.contains("AUTH_ERR")),
        other => panic!("expected an auth error, got {other:?}"),
    }
    // without a cancel greetd still holds the failed session ...
    assert!(matches!(c.create_session("robin").unwrap(), Response::Error { error_type: ErrorType::Error, .. }));
    // ... so the greeter cancels it
    assert_eq!(c.cancel_session().unwrap(), Response::Success);
    drop(c);

    // second attempt on a new connection: the correct password
    let mut c = Client::connect(&fake.path).unwrap();
    assert!(matches!(c.create_session("robin").unwrap(), Response::AuthMessage { .. }));
    assert_eq!(c.post_auth_message_response(Some(PASSWORD.into())).unwrap(), Response::Success);
    let (cmd, env) = session_cmd();
    assert_eq!(c.start_session(cmd, env).unwrap(), Response::Success);
    drop(c);

    let seen = fake.handle.join().unwrap();
    let kinds: Vec<&str> = seen
        .iter()
        .map(|r| match r {
            Request::CreateSession { .. } => "create",
            Request::PostAuthMessageResponse { .. } => "post",
            Request::StartSession { .. } => "start",
            Request::CancelSession => "cancel",
        })
        .collect();
    assert_eq!(kinds, ["create", "post", "create", "cancel", "create", "post", "start"]);
}

#[test]
fn an_unknown_user_is_refused_and_nothing_is_left_pending() {
    let fake = fake_greetd(1);
    let mut c = Client::connect(&fake.path).unwrap();
    assert!(matches!(c.create_session("nobody-here").unwrap(), Response::Error { error_type: ErrorType::Error, .. }));
    assert!(matches!(c.create_session("robin").unwrap(), Response::AuthMessage { .. }));
    assert_eq!(c.cancel_session().unwrap(), Response::Success);
    drop(c);
    fake.handle.join().unwrap();
}

#[test]
fn the_client_finds_greetd_through_greetd_sock() {
    let fake = fake_greetd(1);
    std::env::set_var("GREETD_SOCK", &fake.path);
    let mut c = Client::from_env().unwrap();
    assert!(matches!(c.create_session("robin").unwrap(), Response::AuthMessage { .. }));
    assert_eq!(c.cancel_session().unwrap(), Response::Success);
    drop(c);
    fake.handle.join().unwrap();
}

/// The exact bytes on the wire: native-endian u32 length, then compact JSON tagged by "type".
#[test]
fn every_request_has_greetds_wire_format() {
    let cases: Vec<(Request, &str)> = vec![
        (Request::CreateSession { username: "robin".into() }, r#"{"type":"create_session","username":"robin"}"#),
        (Request::PostAuthMessageResponse { response: Some("pw".into()) }, r#"{"type":"post_auth_message_response","response":"pw"}"#),
        (Request::PostAuthMessageResponse { response: None }, r#"{"type":"post_auth_message_response","response":null}"#),
        (
            Request::StartSession { cmd: vec!["sh".into()], env: vec!["A=b".into()] },
            r#"{"type":"start_session","cmd":["sh"],"env":["A=b"]}"#,
        ),
        (Request::CancelSession, r#"{"type":"cancel_session"}"#),
    ];
    for (req, json) in cases {
        let mut buf = Vec::new();
        req.write_to(&mut buf).unwrap();
        assert_eq!(&buf[..4], &(json.len() as u32).to_ne_bytes(), "{json}");
        assert_eq!(std::str::from_utf8(&buf[4..]).unwrap(), json);
        assert_eq!(Request::read_from(&mut &buf[..]).unwrap(), req);
    }
}

#[test]
fn greetds_replies_decode() {
    let frame = |json: &str| {
        let mut v = (json.len() as u32).to_ne_bytes().to_vec();
        v.extend_from_slice(json.as_bytes());
        v
    };
    assert_eq!(Response::read_from(&mut &frame(r#"{"type":"success"}"#)[..]).unwrap(), Response::Success);
    assert_eq!(
        Response::read_from(&mut &frame(r#"{"type":"error","error_type":"auth_error","description":"no"}"#)[..]).unwrap(),
        Response::Error { error_type: ErrorType::AuthError, description: "no".into() }
    );
    for (wire, kind) in [
        ("visible", AuthMessageType::Visible),
        ("secret", AuthMessageType::Secret),
        ("info", AuthMessageType::Info),
        ("error", AuthMessageType::Error),
    ] {
        let json = format!(r#"{{"type":"auth_message","auth_message_type":"{wire}","auth_message":"m"}}"#);
        assert_eq!(
            Response::read_from(&mut &frame(&json)[..]).unwrap(),
            Response::AuthMessage { auth_message_type: kind, auth_message: "m".into() }
        );
    }
    // start_session without env (older greetd) still decodes
    assert_eq!(
        Request::read_from(&mut &frame(r#"{"type":"start_session","cmd":["sh"]}"#)[..]).unwrap(),
        Request::StartSession { cmd: vec!["sh".into()], env: vec![] }
    );
}

#[test]
fn a_closed_socket_is_eof_and_garbage_is_a_serialization_error() {
    let (mut a, b) = UnixStream::pair().unwrap();
    drop(b);
    let e = Response::read_from(&mut a).unwrap_err();
    assert!(matches!(e, codec::Error::Eof), "{e:?}");
    assert_eq!(e.to_string(), "EOF");

    // half a frame, then close
    let (mut a, mut b) = UnixStream::pair().unwrap();
    b.write_all(&10u32.to_ne_bytes()).unwrap();
    b.write_all(b"{\"ty").unwrap();
    drop(b);
    assert!(matches!(Response::read_from(&mut a), Err(codec::Error::Eof)));

    let json = b"{\"type\":\"nonsense\"}";
    let mut v = (json.len() as u32).to_ne_bytes().to_vec();
    v.extend_from_slice(json);
    let e = Response::read_from(&mut &v[..]).unwrap_err();
    assert!(e.to_string().starts_with("serialization error"), "{e}");
}

#[test]
fn an_oversized_length_is_refused_without_allocating_it() {
    let mut v = u32::MAX.to_ne_bytes().to_vec();
    v.extend_from_slice(b"{}");
    assert!(matches!(Response::read_from(&mut &v[..]), Err(codec::Error::TooLarge(n)) if n == u32::MAX));
    let mut rest = Vec::new();
    (&v[4..]).read_to_end(&mut rest).unwrap();
    assert_eq!(rest, b"{}");
}
