//! BL2143: selecting a session in the greeter and logging in starts that
//! session's command through real greetd (via a fake socket), and the last
//! choice is remembered per user. Extends BL1193 (session chooser UI) with
//! the greetd StartSession path and per-user persistence.
#![allow(dead_code)] // BL4845 warnings sweep: pre-existing unused items, removal is out of scope

use crate::login::{discover_sessions, GreeterUser, LoginState, SessionChoice};
use sankasi_greetd_ipc::codec::SyncCodec;
use sankasi_greetd_ipc::{Request, Response};
use std::os::unix::net::UnixListener;
use std::sync::{Arc, Mutex};
use tempfile::TempDir;

/// A fake greetd that captures the StartSession request so the test can
/// assert the exact command and environment greetd received.
struct CapturingFakeGreetd {
    dir: TempDir,
    sock_path: String,
    /// Captured (cmd, env) from the StartSession request.
    captured: Arc<Mutex<Option<(Vec<String>, Vec<String>)>>>,
}

impl CapturingFakeGreetd {
    fn new() -> Self {
        let dir = TempDir::new().unwrap();
        let sock_path = dir.path().join("greetd.sock");
        let sock_str = sock_path.to_str().unwrap().to_string();
        Self {
            dir,
            sock_path: sock_str,
            captured: Arc::new(Mutex::new(None)),
        }
    }

    fn socket_path(&self) -> &str {
        &self.sock_path
    }

    fn run(&self) {
        let listener = UnixListener::bind(&self.sock_path).unwrap();
        let (mut stream, _) = listener.accept().unwrap();
        let captured = self.captured.clone();

        // Step 1: CreateSession → AuthMessage
        let req = Request::read_from(&mut stream).unwrap();
        assert!(matches!(req, Request::CreateSession { .. }), "expected CreateSession, got {req:?}");
        Response::AuthMessage {
            auth_message_type: sankasi_greetd_ipc::AuthMessageType::Secret,
            auth_message: "Password: ".to_string(),
        }
        .write_to(&mut stream)
        .unwrap();

        // Step 2: PostAuthMessageResponse → Success
        let req2 = Request::read_from(&mut stream).unwrap();
        assert!(matches!(req2, Request::PostAuthMessageResponse { .. }), "expected PostAuthMessageResponse, got {req2:?}");
        Response::Success.write_to(&mut stream).unwrap();

        // Step 3: StartSession → capture cmd+env, reply Success
        let req3 = Request::read_from(&mut stream).unwrap();
        match req3 {
            Request::StartSession { cmd, env } => {
                *captured.lock().unwrap() = Some((cmd, env));
            }
            other => panic!("expected StartSession, got {other:?}"),
        }
        Response::Success.write_to(&mut stream).unwrap();
    }
}

/// Write two fixture `.desktop` files into `dir` and return the session list
/// as `discover_sessions` would produce them.
fn write_fixture_sessions(dir: &std::path::Path) -> Vec<SessionChoice> {
    let alpha = r#"[Desktop Entry]
Name=Alpha Desktop
Exec=/usr/bin/alpha-session --flag
DesktopNames=alpha
Type=Application
"#;
    let beta = r#"[Desktop Entry]
Name=Beta Shell
Exec=/usr/bin/beta-shell -x
DesktopNames=beta;betax
Type=Application
"#;
    std::fs::write(dir.join("alpha.desktop"), alpha).unwrap();
    std::fs::write(dir.join("beta.desktop"), beta).unwrap();
    discover_sessions(&[dir.to_path_buf()])
}

/// BL2143: logging in with the second session selected sends that session's
/// command and desktop-names environment to greetd via StartSession.
#[test]
fn bl2143_login_with_second_session_sends_its_command_and_env_to_greetd() {
    let sessions_dir = TempDir::new().unwrap();
    let sessions = write_fixture_sessions(sessions_dir.path());
    assert!(sessions.len() >= 2, "need at least two fixture sessions");

    let fake = CapturingFakeGreetd::new();
    let sock = fake.socket_path().to_string();
    let captured = fake.captured.clone();

    let handle = std::thread::spawn(move || {
        fake.run();
    });
    std::thread::sleep(std::time::Duration::from_millis(50));

    // Select the second session (index 1).
    let mut state = LoginState {
        users: vec![GreeterUser {
            name: "bl2143user".into(),
            uid: 1000,
            avatar_path: None,
        }],
        selected_user: 0,
        password: "pass".into(),
        error: None,
        caps_lock: false,
        greetd_sock: sock,
        sessions: sessions.clone(),
        selected_session: 1,
        remembered_file: None, // no persistence in this half of the test
        ..Default::default()
    };

    state.attempt();
    assert!(state.error.is_none(), "login must succeed: {:?}", state.error);
    handle.join().unwrap();

    let (cmd, env) = captured.lock().unwrap().clone().expect("StartSession must have been captured");
    let chosen = &sessions[1];
    assert_eq!(cmd, chosen.cmd, "BL2143: greetd must receive the chosen session's command");
    // The non-Sankasi session path sets XDG_SESSION_TYPE and XDG_SESSION_DESKTOP/XDG_CURRENT_DESKTOP.
    assert!(
        env.iter().any(|e| e == "XDG_SESSION_TYPE=wayland"),
        "BL2143: env must include XDG_SESSION_TYPE=wayland, got {env:?}"
    );
    if let Some(first_desktop) = chosen.desktop_names.first() {
        assert!(
            env.iter().any(|e| e == &format!("XDG_SESSION_DESKTOP={first_desktop}")),
            "BL2143: env must include XDG_SESSION_DESKTOP={first_desktop}, got {env:?}"
        );
        assert!(
            env.iter().any(|e| e.starts_with("XDG_CURRENT_DESKTOP=")),
            "BL2143: env must include XDG_CURRENT_DESKTOP, got {env:?}"
        );
    }
}

/// BL2143: after a successful login the chosen session is remembered per
/// user; restarting the greeter preselects it for that user only.
#[test]
fn bl2143_last_session_is_remembered_per_user_across_greeter_restarts() {
    let sessions_dir = TempDir::new().unwrap();
    let sessions = write_fixture_sessions(sessions_dir.path());
    assert!(sessions.len() >= 2, "need at least two fixture sessions");

    let state_dir = TempDir::new().unwrap();
    let remembered_path = state_dir.path().join("greeter-state.json");

    // First "boot": log in as alice with the second session selected.
    {
        let fake = CapturingFakeGreetd::new();
        let sock = fake.socket_path().to_string();
        let handle = std::thread::spawn(move || fake.run());
        std::thread::sleep(std::time::Duration::from_millis(50));

        let mut state = LoginState {
            users: vec![
                GreeterUser { name: "alice".into(), uid: 1000, avatar_path: None },
                GreeterUser { name: "bob".into(), uid: 1001, avatar_path: None },
            ],
            selected_user: 0, // alice
            password: "pass".into(),
            error: None,
            caps_lock: false,
            greetd_sock: sock,
            sessions: sessions.clone(),
            selected_session: 1, // second session
            remembered_file: Some(remembered_path.clone()),
            ..Default::default()
        };
        state.attempt();
        assert!(state.error.is_none(), "alice login must succeed: {:?}", state.error);
        handle.join().unwrap();
    }

    // Second "boot": create a fresh LoginState with the same remembered file.
    // Alice must have the second session preselected; bob must have the first.
    let mut state2 = LoginState {
        users: vec![
            GreeterUser { name: "alice".into(), uid: 1000, avatar_path: None },
            GreeterUser { name: "bob".into(), uid: 1001, avatar_path: None },
        ],
        selected_user: 0,
        password: String::new(),
        error: None,
        caps_lock: false,
        greetd_sock: "/dev/null".into(),
        sessions: sessions.clone(),
        selected_session: 0,
        remembered_file: Some(remembered_path.clone()),
        ..Default::default()
    };
    state2.restore_remembered();
    assert_eq!(
        state2.session_name(),
        sessions[1].name,
        "BL2143: alice must have her last session ({}) preselected, got {}",
        sessions[1].name,
        state2.session_name(),
    );

    // Switch to bob: he has no remembered session, so the first (default) is used.
    state2.next_user();
    assert_eq!(
        state2.selected_username(),
        "bob",
        "must be on bob now"
    );
    assert_eq!(
        state2.session_name(),
        sessions[0].name,
        "BL2143: bob must have the default session ({}), not alice's choice; got {}",
        sessions[0].name,
        state2.session_name(),
    );
}