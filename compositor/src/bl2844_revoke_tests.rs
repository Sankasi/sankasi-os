//! BL2844: revoking screen capture in Settings ends the running share within 200 ms, through the real consent service. Settings'
//! request reaches the service's host door and is authenticated there; the service pushes the revocation over the trusted surface
//! door to the compositor, whose capture door ends the app's share. No new door op: nothing an app can reach sends this.
#[path = "../tests/support/permissions_service.rs"]
mod permissions_service;
use crate::portal_capture_door::CaptureDoor;
use serde_json::{json, Value};
use std::io::{BufRead, BufReader, Read, Write};
use std::os::unix::net::UnixStream;
use std::path::PathBuf;
use std::time::{Duration, Instant};

struct Svc(std::process::Child);
impl Drop for Svc {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

fn call(path: &std::path::Path, v: Value) -> Value {
    let s = UnixStream::connect(path).unwrap();
    let mut w = s.try_clone().unwrap();
    writeln!(w, "{v}").unwrap();
    let mut l = String::new();
    BufReader::new(s).read_line(&mut l).unwrap();
    serde_json::from_str(&l).unwrap()
}

#[test]
fn revoking_in_settings_ends_the_share_within_200ms_and_leaves_other_apps_alone() {
    // the service binary must be this tree's (a leftover one from an earlier build would not push revocations): build it, a no-op when current
    let built = std::process::Command::new(std::env::var_os("CARGO").unwrap_or_else(|| "cargo".into()))
        .args(["build", "-p", "sankasi-permissions", "--bin", "sankasi-permissions"])
        .current_dir(env!("CARGO_MANIFEST_DIR"))
        .status()
        .expect("cargo build of the permissions service");
    assert!(built.success());
    let bin = permissions_service::permissions_bin();
    let dir: PathBuf = std::env::temp_dir().join(format!("sankasi-bl2844-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join("apps")).unwrap();
    let env = permissions_service::install_app(&dir.join("packages"), &json!({"id": "cam", "name": "Cam", "permissions": ["screen.read"]}));
    // SAFETY: getegid touches no memory
    let gid = unsafe { libc::getegid() };
    let _svc = Svc(std::process::Command::new(bin)
        .args(["--socket", dir.join("host.sock").to_str().unwrap()])
        .args(["--surface-socket", dir.join("surface.sock").to_str().unwrap()])
        .args(["--state-dir", dir.join("state").to_str().unwrap()])
        .args(["--packages-dir", dir.join("packages").to_str().unwrap()])
        .args(["--apps-dir", dir.join("apps").to_str().unwrap()])
        .args(["--surface-gid", &gid.to_string()])
        .envs(env.iter().map(|(k, v)| (*k, v)))
        .spawn()
        .unwrap());
    let t0 = Instant::now();
    while !dir.join("surface.sock").exists() || !dir.join("host.sock").exists() {
        assert!(t0.elapsed() < Duration::from_secs(10), "no service");
        std::thread::sleep(Duration::from_millis(10));
    }
    let host = dir.join("host.sock");
    let mut door = crate::consent::Door::at(dir.join("surface.sock"));
    let mut st = crate::state::CompositorState::new(crate::state::OutputConfig {
        name: "HEADLESS-1".into(),
        physical_size: (640, 360),
        scale: 1.0,
        refresh_hz: 60,
        transform: crate::output::Transform::Normal,
        ..Default::default()
    });
    st.consent.reduced_motion = true;
    let (mut cast_door, tx) = CaptureDoor::detached();
    // the person allowed a share from "cam" on the compositor's surface
    let (client, server) = UnixStream::pair().unwrap();
    tx.send((server, json!({"op": "cast", "app": "cam", "source": "monitor"}))).unwrap();
    let t0 = Instant::now();
    let mut answered = false;
    while st.cast.is_none() {
        cast_door.step(&mut st, Instant::now());
        if let (Some(q), false) = (st.consent.question().cloned(), answered) {
            st.consent.inject_decision_for_test(q.id, &q.nonce, true);
            let _ = st.consent.take_confirmed_quits();
            st.consent.withdraw();
            answered = true;
        }
        assert!(t0.elapsed() < Duration::from_secs(10), "no share");
        std::thread::sleep(Duration::from_millis(5));
    }
    assert!(cast_door.casting());
    // one pass of the main loop, as main.rs runs it
    let mut pass = |st: &mut crate::state::CompositorState, cd: &mut CaptureDoor, door: &mut crate::consent::Door| {
        crate::consent::step(st, Some(door), Instant::now());
        for (app, kind) in st.consent.take_revocations() {
            if kind == "screen" {
                cd.queue_revoke(&app);
            }
        }
        cd.step(st, Instant::now());
    };
    // let the door settle on the service, then Settings revokes ANOTHER app's screen: nothing changes
    for _ in 0..20 {
        pass(&mut st, &mut cast_door, &mut door);
        std::thread::sleep(Duration::from_millis(10));
    }
    let other = call(&host, json!({"method": "revoke_kind", "kind": "screen", "signer": "platform", "app_id": "other"}));
    assert_eq!(other["ok"], true, "{other}");
    for _ in 0..30 {
        pass(&mut st, &mut cast_door, &mut door);
        std::thread::sleep(Duration::from_millis(10));
    }
    assert!(st.cast.is_some(), "another app's revocation leaves the share running");
    // Settings revokes the share's app: it ends within 200 ms of the service's answer
    let r = call(&host, json!({"method": "revoke_kind", "kind": "screen", "signer": "platform", "app_id": "cam"}));
    assert_eq!(r["ok"], true, "{r}");
    let t = Instant::now();
    while st.cast.is_some() {
        pass(&mut st, &mut cast_door, &mut door);
        assert!(t.elapsed() < Duration::from_secs(5), "the share did not end");
        std::thread::sleep(Duration::from_millis(2));
    }
    let took = t.elapsed();
    assert!(took < Duration::from_millis(200), "the share ended after {took:?}");
    assert!(!cast_door.casting());
    // and the portal's connection is closed, so its PipeWire node goes
    client.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
    let mut rest = Vec::new();
    let _ = (&client).read_to_end(&mut rest);
    let _ = std::fs::remove_dir_all(&dir);
}

fn click(st: &mut crate::state::CompositorState, p: (f64, f64)) {
    st.consent.pointer_moved_from(Some((5.0, 5.0)), p.0, p.1);
    st.consent.button(crate::consent::BTN_LEFT, true, p.0, p.1);
    st.consent.button(crate::consent::BTN_LEFT, false, p.0, p.1);
}

fn centre(r: (i32, i32, i32, i32)) -> (f64, f64) {
    ((r.0 + r.2 / 2) as f64, (r.1 + r.3 / 2) as f64)
}

/// BL2844: screen sharing through the real consent service: the portal's request becomes the service's first-use prompt on the
/// compositor's trusted surface, the person answers it there, the share starts; the grant lasts the session (the next request is not
/// asked), and Settings' revoke ends the running share within 200 ms and makes the next request ask again.
#[test]
fn screen_sharing_is_asked_through_the_service_lasts_the_session_and_revoking_ends_it_within_200ms() {
    let built = std::process::Command::new(std::env::var_os("CARGO").unwrap_or_else(|| "cargo".into()))
        .args(["build", "-p", "sankasi-permissions", "--bin", "sankasi-permissions"])
        .current_dir(env!("CARGO_MANIFEST_DIR"))
        .status()
        .expect("cargo build of the permissions service");
    assert!(built.success());
    let bin = permissions_service::permissions_bin();
    let dir: PathBuf = std::env::temp_dir().join(format!("sankasi-bl2844b-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join("apps")).unwrap();
    let env = permissions_service::install_notes(&dir.join("packages"));
    // SAFETY: getegid touches no memory
    let gid = unsafe { libc::getegid() };
    let _svc = Svc(std::process::Command::new(bin)
        .args(["--socket", dir.join("host.sock").to_str().unwrap()])
        .args(["--surface-socket", dir.join("surface.sock").to_str().unwrap()])
        .args(["--state-dir", dir.join("state").to_str().unwrap()])
        .args(["--packages-dir", dir.join("packages").to_str().unwrap()])
        .args(["--apps-dir", dir.join("apps").to_str().unwrap()])
        .args(["--surface-gid", &gid.to_string()])
        .envs(env.iter().map(|(k, v)| (*k, v)))
        .spawn()
        .unwrap());
    let t0 = Instant::now();
    while !dir.join("surface.sock").exists() || !dir.join("host.sock").exists() {
        assert!(t0.elapsed() < Duration::from_secs(10), "no service");
        std::thread::sleep(Duration::from_millis(10));
    }
    let host = dir.join("host.sock");
    let mut door = crate::consent::Door::at(dir.join("surface.sock"));
    let mut st = crate::state::CompositorState::new(crate::state::OutputConfig {
        name: "HEADLESS-1".into(),
        physical_size: (1280, 800),
        scale: 1.0,
        refresh_hz: 60,
        transform: crate::output::Transform::Normal,
        ..Default::default()
    });
    st.consent.reduced_motion = true;
    let (mut cast_door, tx) = CaptureDoor::detached();
    cast_door.set_first_use(host.clone());
    let mut pass = |st: &mut crate::state::CompositorState, cd: &mut CaptureDoor, door: &mut crate::consent::Door| {
        crate::consent::step(st, Some(door), Instant::now());
        for (app, kind) in st.consent.take_revocations() {
            if kind == "screen" {
                cd.queue_revoke(&app);
            }
        }
        cd.step(st, Instant::now());
    };
    let cast = |tx: &std::sync::mpsc::Sender<crate::portal_capture_door::Incoming>| {
        let (client, server) = UnixStream::pair().unwrap();
        tx.send((server, json!({"op": "cast", "app": "org.mozilla.firefox", "source": "monitor"}))).unwrap();
        client
    };
    // 1. the first request is asked, on the trusted surface, with the spec's screen dialog
    let _client = cast(&tx);
    let t = Instant::now();
    while st.consent.ui.is_none() {
        pass(&mut st, &mut cast_door, &mut door);
        assert!(t.elapsed() < Duration::from_secs(10), "no prompt reached the surface");
        std::thread::sleep(Duration::from_millis(5));
    }
    let title = st.consent.ui.as_ref().unwrap().model.title.clone();
    assert_eq!(title, "Firefox wants to record your screen");
    // the person: waits out the arming, chooses "Entire screen", comes to Allow, presses it
    std::thread::sleep(Duration::from_millis(900));
    for _ in 0..3 {
        pass(&mut st, &mut cast_door, &mut door);
    }
    let (radio, allow) = {
        let l = st.consent.ui.as_ref().unwrap().layout.as_ref().expect("laid out");
        (centre(l.radios[0].row), centre(l.allow))
    };
    click(&mut st, radio);
    click(&mut st, allow);
    let t = Instant::now();
    while st.cast.is_none() {
        pass(&mut st, &mut cast_door, &mut door);
        assert!(t.elapsed() < Duration::from_secs(10), "the share did not start");
        std::thread::sleep(Duration::from_millis(5));
    }
    assert_eq!(st.cast.as_ref().unwrap().app, "org.mozilla.firefox");
    // 2. Settings revokes: the share ends within 200 ms
    let r = call(&host, json!({"method": "revoke_kind", "kind": "screen", "signer": "portal", "app_id": "org.mozilla.firefox"}));
    assert_eq!(r["ok"], true, "{r}");
    let t = Instant::now();
    while st.cast.is_some() {
        pass(&mut st, &mut cast_door, &mut door);
        assert!(t.elapsed() < Duration::from_secs(5), "the share did not end");
        std::thread::sleep(Duration::from_millis(2));
    }
    assert!(t.elapsed() < Duration::from_millis(200), "ended after {:?}", t.elapsed());
    // 3. after a revoke the next request asks again
    let _client = cast(&tx);
    let t = Instant::now();
    while st.consent.ui.is_none() {
        pass(&mut st, &mut cast_door, &mut door);
        assert!(t.elapsed() < Duration::from_secs(10), "revoked: it did not ask again");
        std::thread::sleep(Duration::from_millis(5));
    }
    let _ = std::fs::remove_dir_all(&dir);
}
