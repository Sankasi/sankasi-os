//! Private-bus logind mock: real D-Bus signals and SCM_RIGHTS inhibitor FDs.
//! Never connects to the system bus or requests an actual suspend.
use super::*;
use crate::{
    backend,
    session::suspend::SuspendResume,
    state::{CompositorState, OutputConfig, SessionLockState, SleepWakeState},
};
use std::{
    io::{BufRead, BufReader, Read},
    os::unix::net::UnixStream,
    process::{Child, Command, Stdio},
    sync::{Arc, Mutex},
};

struct Bus(Child);
impl Drop for Bus {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}
struct MockLogin {
    locks: Arc<Mutex<Vec<(String, String, UnixStream)>>>,
}
#[zbus::interface(name = "org.freedesktop.login1.Manager")]
impl MockLogin {
    fn inhibit(
        &self,
        what: &str,
        _who: &str,
        _why: &str,
        mode: &str,
    ) -> zbus::fdo::Result<zbus::zvariant::OwnedFd> {
        let (fd, peer) = UnixStream::pair().unwrap();
        peer.set_nonblocking(true).unwrap();
        self.locks
            .lock()
            .unwrap()
            .push((what.into(), mode.into(), peer));
        let fd: std::os::fd::OwnedFd = fd.into();
        Ok(fd.into())
    }
}
async fn until(mut condition: impl FnMut() -> bool) {
    let deadline = tokio::time::Instant::now() + sankasi_test_timing::scaled(Duration::from_secs(5));
    while !condition() {
        assert!(
            tokio::time::Instant::now() < deadline,
            "mock logind handshake timed out"
        );
        tokio::time::sleep(sankasi_test_timing::scaled(Duration::from_millis(5))).await;
    }
}
fn closed(peer: &mut UnixStream) -> bool {
    match peer.read(&mut [0]) {
        Ok(0) => true,
        Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => false,
        result => panic!("unexpected inhibitor data: {result:?}"),
    }
}

#[tokio::test(flavor = "current_thread")]
async fn bl437_mock_logind_delays_until_protected_frame_and_rearms_on_resume_and_cancel() {
    let mut child = Command::new("dbus-daemon")
        .args(["--session", "--nofork", "--print-address=1"])
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .expect("private test bus");
    let mut address = String::new();
    BufReader::new(child.stdout.take().unwrap())
        .read_line(&mut address)
        .unwrap();
    let _bus = Bus(child);
    let locks = Arc::new(Mutex::new(Vec::new()));
    let server = zbus::connection::Builder::address(address.trim())
        .unwrap()
        .name("org.freedesktop.login1")
        .unwrap()
        .serve_at(
            "/org/freedesktop/login1",
            MockLogin {
                locks: locks.clone(),
            },
        )
        .unwrap()
        .build()
        .await
        .unwrap();
    let client = zbus::connection::Builder::address(address.trim())
        .unwrap()
        .build()
        .await
        .unwrap();
    let (tx, commands) = async_mpsc::channel(32);
    let (events, rx) = std::sync::mpsc::channel();
    let manager = SessionManager {
        tx,
        rx,
        last_input: Arc::new(std::sync::atomic::AtomicU64::new(0)),
        observed_sleep_epoch: std::sync::atomic::AtomicU64::new(0),
    };
    let worker = tokio::spawn(session_connected_loop(client, commands, events));
    until(|| !locks.lock().unwrap().is_empty()).await;
    {
        let mut guards = locks.lock().unwrap();
        assert_eq!((&*guards[0].0, &*guards[0].1), ("sleep", "delay"));
        assert!(
            !closed(&mut guards[0].2),
            "the FD must remain held while awake"
        );
    }
    let mut state = CompositorState::new(OutputConfig {
        physical_size: (320, 240),
        ..Default::default()
    });
    let mut backend = backend::init_headless(&mut state).unwrap();
    let mut sleep = SuspendResume::default();
    let desktop = crate::shell::capture_screenshot(&state).unwrap();
    for cycle in 0..2 {
        server
            .emit_signal(
                None::<&str>,
                "/org/freedesktop/login1",
                "org.freedesktop.login1.Manager",
                "PrepareForSleep",
                &(true,),
            )
            .await
            .unwrap();
        let mut received = false;
        until(|| {
            received |= manager
                .events()
                .iter()
                .any(|e| matches!(e, SessionEvent::PrepareForSleep(true)));
            received
        })
        .await;
        sleep.prepare(&mut state, &mut backend);
        assert_eq!(state.session_lock_state, SessionLockState::Locked);
        assert_ne!(
            crate::shell::capture_screenshot(&state).unwrap(),
            desktop,
            "the protected renderer must replace desktop pixels"
        );
        state.sleep_wake_state = SleepWakeState::FadingOut { start_ms: 1 };
        sleep.presented(&state, || panic!("must not release before fade completes"));
        assert!(!closed(&mut locks.lock().unwrap()[cycle].2));
        if cycle == 0 {
            state.sleep_wake_state = SleepWakeState::Suspended;
            backend.present_frame(&mut state).unwrap();
            sleep.presented(&state, || {
                assert_eq!(state.session_lock_state, SessionLockState::Locked);
                manager.sleep_ready()
            });
            until(|| closed(&mut locks.lock().unwrap()[cycle].2)).await;
        } // Second cycle is cancelled before releasing its inhibitor.
        server
            .emit_signal(
                None::<&str>,
                "/org/freedesktop/login1",
                "org.freedesktop.login1.Manager",
                "PrepareForSleep",
                &(false,),
            )
            .await
            .unwrap();
        let mut received = false;
        until(|| {
            received |= manager
                .events()
                .iter()
                .any(|e| matches!(e, SessionEvent::PrepareForSleep(false)));
            received
        })
        .await;
        sleep.resume(&mut state, &mut backend);
        assert_eq!(
            state.session_lock_state,
            SessionLockState::Locked,
            "resume never unlocks"
        );
        assert!(backend.is_dirty());
        assert!(state.wayland_dirty);
        assert!(
            !closed(&mut locks.lock().unwrap()[cycle + 1].2),
            "delay must be rearmed before resume notification"
        );
        // A late presentation acknowledgement from a cancelled cycle must not
        // release the newly armed inhibitor while awake.
        manager.sleep_ready();
        tokio::time::sleep(sankasi_test_timing::scaled(Duration::from_millis(20))).await;
        assert!(!closed(&mut locks.lock().unwrap()[cycle + 1].2));
    }
    // Deliver an acknowledgement which was queued during the first cycle
    // only after a new PrepareForSleep(true). It must not release this cycle.
    server
        .emit_signal(
            None::<&str>,
            "/org/freedesktop/login1",
            "org.freedesktop.login1.Manager",
            "PrepareForSleep",
            &(true,),
        )
        .await
        .unwrap();
    let mut received = false;
    until(|| {
        received |= manager
            .events()
            .iter()
            .any(|e| matches!(e, SessionEvent::PrepareForSleep(true)));
        received
    })
    .await;
    sleep.prepare(&mut state, &mut backend);
    manager.tx.try_send(SessionCommand::SleepReady(1)).unwrap();
    // An ordinary inhibitor request is a FIFO command fence: its reply proves
    // the stale acknowledgement was processed, without relying on a sleep.
    let (reply, response) = std::sync::mpsc::channel();
    manager
        .tx
        .try_send(SessionCommand::AcquireInhibit(
            "idle".into(),
            "test".into(),
            "command fence".into(),
            reply,
        ))
        .unwrap();
    let mut ordinary = None;
    until(|| {
        ordinary = response.try_recv().ok();
        ordinary.is_some()
    })
    .await;
    {
        let guards = locks.lock().unwrap();
        assert_eq!((&*guards[3].0, &*guards[3].1), ("idle", "block"));
    }
    drop(ordinary.unwrap().unwrap());
    assert!(
        !closed(&mut locks.lock().unwrap()[2].2),
        "an earlier cycle's acknowledgement must not release the new delay FD"
    );
    state.sleep_wake_state = SleepWakeState::Suspended;
    backend.present_frame(&mut state).unwrap();
    sleep.presented(&state, || manager.sleep_ready());
    until(|| closed(&mut locks.lock().unwrap()[2].2)).await;
    manager.shutdown();
    tokio::time::timeout(sankasi_test_timing::scaled(Duration::from_secs(5)), worker)
        .await
        .unwrap()
        .unwrap();
    until(|| closed(&mut locks.lock().unwrap().last_mut().unwrap().2)).await;
}

// ---- BL2710: which logind session's Unlock signal the lock screen listens to ----------------------------------------------------------

struct MockManager;
#[zbus::interface(name = "org.freedesktop.login1.Manager")]
impl MockManager {
    fn get_session(&self, id: &str) -> zbus::fdo::Result<zbus::zvariant::OwnedObjectPath> {
        if id == "7" {
            Ok(zbus::zvariant::OwnedObjectPath::try_from("/org/freedesktop/login1/session/_37").unwrap())
        } else {
            Err(zbus::fdo::Error::Failed("no such session".into()))
        }
    }
    #[zbus(name = "GetSessionByPID")]
    fn get_session_by_pid(&self, pid: u32) -> zbus::fdo::Result<zbus::zvariant::OwnedObjectPath> {
        if pid == 4242 {
            Ok(zbus::zvariant::OwnedObjectPath::try_from("/org/freedesktop/login1/session/_42").unwrap())
        } else {
            Err(zbus::fdo::Error::Failed("no session for this process".into()))
        }
    }
}

#[tokio::test(flavor = "current_thread")]
async fn bl2710_the_session_path_comes_from_the_id_then_from_the_process_and_loginctl_unlock_reaches_it() {
    use futures_util::StreamExt;
    let mut child = Command::new("dbus-daemon").args(["--session", "--nofork", "--print-address=1"]).stdout(Stdio::piped()).stderr(Stdio::null()).spawn().expect("private test bus");
    let mut address = String::new();
    BufReader::new(child.stdout.take().unwrap()).read_line(&mut address).unwrap();
    let _bus = Bus(child);
    let server = zbus::connection::Builder::address(address.trim()).unwrap().name("org.freedesktop.login1").unwrap().serve_at("/org/freedesktop/login1", MockManager).unwrap().build().await.unwrap();
    let client = zbus::connection::Builder::address(address.trim()).unwrap().build().await.unwrap();
    // the id is known: GetSession
    assert_eq!(resolve_session_path(&client, "7", 1).await.as_deref(), Some("/org/freedesktop/login1/session/_37"));
    // no id (a compositor started without XDG_SESSION_ID): the process's own session, which used to mean no subscription at all
    assert_eq!(resolve_session_path(&client, "", 4242).await.as_deref(), Some("/org/freedesktop/login1/session/_42"));
    // an id logind does not know: the process's session before the conventional path
    assert_eq!(resolve_session_path(&client, "99", 4242).await.as_deref(), Some("/org/freedesktop/login1/session/_42"));
    // neither: the conventional path of the id; with no id and no session, none
    assert_eq!(resolve_session_path(&client, "99", 1).await.as_deref(), Some("/org/freedesktop/login1/session/_99"));
    assert_eq!(resolve_session_path(&client, "", 1).await, None);
    // and a signal logind emits on the resolved session object (loginctl unlock-session / unlock-sessions) arrives at a proxy built on that path
    let path = resolve_session_path(&client, "", 4242).await.unwrap();
    let proxy = Login1SessionProxy::builder(&client).destination("org.freedesktop.login1").unwrap().path(path.as_str()).unwrap().build().await.unwrap();
    let mut unlocks = proxy.receive_unlock().await.unwrap();
    server.emit_signal(None::<&str>, path.as_str(), "org.freedesktop.login1.Session", "Unlock", &()).await.unwrap();
    let got = tokio::time::timeout(sankasi_test_timing::scaled(Duration::from_secs(5)), unlocks.next()).await;
    assert!(matches!(got, Ok(Some(_))), "the Unlock signal reached the subscription");
}
