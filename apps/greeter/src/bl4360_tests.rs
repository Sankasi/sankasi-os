//! BL4360 (owner's the test laptop, 4 Dec): the greeter rejected the correct password (journal: pam_unix(sankasi-login:auth)
//! authentication failure, then AUTH_ERR) while the same password worked over ssh. The first-boot auto-login had tried
//! an empty password, and greetd keeps a session whose authentication failed until it is cancelled, so the person's
//! correct password was then refused. Driven here against a greetd model that keeps that state across connections,
//! as greetd does.
use crate::login::{GreeterUser, LoginState};
use sankasi_greetd_ipc::codec::SyncCodec;
use sankasi_greetd_ipc::{AuthMessageType, ErrorType, Request, Response};
use std::os::unix::net::UnixListener;

const PASSWORD: &str = "correct horse";

/// One greetd: a session being configured stays until it is cancelled or started. Returns, per connection, the
/// password it was given and whether a session was started.
fn greetd(listener: UnixListener, connections: usize) -> Vec<(Option<String>, bool)> {
    let mut pending = false;
    let mut out = Vec::new();
    for _ in 0..connections {
        let (mut s, _) = listener.accept().unwrap();
        let mut given = None;
        let mut started = false;
        while let Ok(req) = Request::read_from(&mut s) {
            match req {
                Request::CreateSession { .. } if pending => Response::Error {
                    error_type: ErrorType::Error,
                    description: "a session is already being configured".into(),
                }
                .write_to(&mut s)
                .unwrap(),
                Request::CreateSession { .. } => {
                    pending = true;
                    Response::AuthMessage { auth_message_type: AuthMessageType::Secret, auth_message: "Password: ".into() }
                        .write_to(&mut s)
                        .unwrap()
                }
                Request::PostAuthMessageResponse { response } => {
                    given = response.clone();
                    if response.as_deref() == Some(PASSWORD) {
                        Response::Success.write_to(&mut s).unwrap()
                    } else {
                        // pending stays: greetd keeps the failed session
                        Response::Error { error_type: ErrorType::AuthError, description: "pam_authenticate: AUTH_ERR".into() }
                            .write_to(&mut s)
                            .unwrap()
                    }
                }
                Request::CancelSession => {
                    pending = false;
                    Response::Success.write_to(&mut s).unwrap()
                }
                Request::StartSession { .. } => {
                    pending = false;
                    started = true;
                    Response::Success.write_to(&mut s).unwrap()
                }
            }
        }
        out.push((given, started));
    }
    out
}

fn login(sock: &std::path::Path, dir: &std::path::Path) -> LoginState {
    let mut login = LoginState::new();
    login.users = vec![GreeterUser { name: "robin".into(), uid: 1000, avatar_path: None }];
    login.greetd_sock = sock.to_string_lossy().into_owned();
    login.remembered_file = Some(dir.join("remembered"));
    login
}

#[test]
fn bl4360_the_correct_password_logs_in_after_a_failed_attempt() {
    let dir = std::env::temp_dir().join(format!("sk-bl4360-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let sock = dir.join("greetd.sock");
    let _ = std::fs::remove_file(&sock);
    let listener = UnixListener::bind(&sock).unwrap();
    let server = std::thread::spawn(move || greetd(listener, 2));
    let mut login = login(&sock, &dir);
    // what the test laptop's first boot did: a login with an empty password
    login.password.clear();
    login.attempt();
    assert!(login.error.is_some(), "the empty password is refused");
    assert!(login.password.is_empty());
    // the person types the right one (a single failure is no lockout; cleared so the model's timing does not matter)
    login.lockout_until = None;
    login.client_cooldown_until = None;
    login.password = PASSWORD.into();
    login.attempt();
    let seen = server.join().unwrap();
    assert_eq!(seen[1].0.as_deref(), Some(PASSWORD), "greetd got the typed password: {seen:?}");
    assert!(seen[1].1, "the correct password starts the session: {seen:?}");
    assert!(login.error.is_none(), "no error after the correct password: {:?}", login.error);
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn bl4360_the_greeter_never_attempts_a_login_by_itself() {
    let mut login = LoginState::new();
    login.users = vec![GreeterUser { name: "robin".into(), uid: 1000, avatar_path: None }];
    let ui = super::GreeterUi::new(&login);
    assert!(ui.auto_login_countdown_for_test().is_none(), "no first-boot auto-login with an empty password");
    assert!(login.error.is_none());
}
