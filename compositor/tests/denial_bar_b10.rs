//! B10: a refusal reaches the person on the compositor's own bar. The real consent service (when
//! `SANKASI_PERMISSIONS_BIN` names it) and the real door: only when the bar is up does the service record that the person
//! was told; a locked screen holds it back; a screenshot's picture never has it. Fails if the door, the bar or the `told`
//! is taken out.
#[path = "support/permissions_service.rs"]
mod permissions_service;
use sankasi_compositor::capture::Bar;
use sankasi_compositor::consent::{self, Door};
use sankasi_compositor::state::{CompositorState, OutputConfig, SessionLockState};
use serde_json::{json, Value};
use std::io::{BufRead, BufReader, Write};
use std::path::PathBuf;
use std::time::{Duration, Instant};

/// The service goes when the test does, also when an assertion fails.
struct Svc(std::process::Child);
impl Drop for Svc {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

fn call(path: &std::path::Path, v: Value) -> Value {
    let s = std::os::unix::net::UnixStream::connect(path).unwrap();
    let mut w = s.try_clone().unwrap();
    writeln!(w, "{v}").unwrap();
    let mut l = String::new();
    BufReader::new(s).read_line(&mut l).unwrap();
    serde_json::from_str(&l).unwrap()
}

fn step_until(
    st: &mut CompositorState,
    door: &mut Door,
    why: &str,
    f: impl Fn(&CompositorState) -> bool,
) {
    let t0 = Instant::now();
    while !f(st) {
        assert!(t0.elapsed() < Duration::from_secs(15), "{why}");
        consent::step(st, Some(door), Instant::now());
        std::thread::sleep(Duration::from_millis(10));
    }
}

fn wait_for(why: &str, f: impl Fn() -> bool, st: &mut CompositorState, door: &mut Door) {
    let t0 = Instant::now();
    while !f() {
        assert!(t0.elapsed() < Duration::from_secs(15), "{why}");
        consent::step(st, Some(door), Instant::now());
        std::thread::sleep(Duration::from_millis(10));
    }
}

#[test]
fn the_person_is_told_on_the_compositors_bar_and_the_service_records_it() {
    let bin = permissions_service::permissions_bin();
    let dir: PathBuf = std::env::temp_dir().join(format!("sankasi-b10-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    // S3: the service knows Notes by its install, signed by the platform key it is told to trust
    std::fs::create_dir_all(dir.join("apps")).unwrap();
    let signer_env = permissions_service::install_notes(&dir.join("packages"));
    // SAFETY: getegid touches no memory
    let gid = unsafe { libc::getegid() };
    let _svc = Svc(std::process::Command::new(bin)
        .args(["--socket", dir.join("host.sock").to_str().unwrap()])
        .args([
            "--surface-socket",
            dir.join("surface.sock").to_str().unwrap(),
        ])
        .args(["--state-dir", dir.join("state").to_str().unwrap()])
        .args(["--packages-dir", dir.join("packages").to_str().unwrap()])
        .args(["--apps-dir", dir.join("apps").to_str().unwrap()])
        .args(["--surface-gid", &gid.to_string()])
        .envs(signer_env.iter().map(|(k, v)| (*k, v)))
        .spawn()
        .unwrap());
    let t0 = Instant::now();
    while !dir.join("surface.sock").exists() || !dir.join("host.sock").exists() {
        assert!(t0.elapsed() < Duration::from_secs(10), "no service");
        std::thread::sleep(Duration::from_millis(10));
    }
    let host = dir.join("host.sock");
    let mut door = Door::at(dir.join("surface.sock"));
    let mut st = CompositorState::new(OutputConfig {
        name: "HEADLESS-1".into(),
        physical_size: (1280, 800),
        scale: 1.0,
        refresh_hz: 60,
        transform: sankasi_compositor::output::Transform::Normal,
    });

    // the screen is locked: the refusal waits, and is not recorded as told
    st.session_lock_state = SessionLockState::Locked;
    call(
        &host,
        json!({"method": "check", "signer": "platform", "app_id": "notes", "what": "camera.read", "session": "s"}),
    );
    let told = |host: &std::path::Path| {
        call(host, json!({"method": "denials"}))["denials"][0]["told"] == json!(true)
    };
    step_until(&mut st, &mut door, "the refusal reaches the surface", |s| {
        s.consent.notices_waiting() == 1
    });
    for _ in 0..30 {
        consent::step(&mut st, Some(&mut door), Instant::now());
        std::thread::sleep(Duration::from_millis(10));
    }
    assert!(st.capture.bar.is_none(), "nothing on a locked screen");
    assert!(!told(&host), "and nobody was told");

    // unlocked: the bar, in the service's words
    st.session_lock_state = SessionLockState::Unlocked;
    step_until(&mut st, &mut door, "the bar goes up", |s| {
        s.capture.bar.is_some()
    });
    match &st.capture.bar {
        Some(Bar::Note { text, until }) => {
            assert!(
                text.starts_with("Notes was stopped: use your camera"),
                "{text}"
            );
            assert!(until.is_some(), "it goes away by itself");
        }
        b => panic!("{b:?}"),
    }
    wait_for(
        "the service records it was told",
        || told(&host),
        &mut st,
        &mut door,
    );

    // on the frame's own text, not in what apps can read
    assert!(sankasi_compositor::shell::capture_bar_text(&st).is_some());

    // told once: the service does not offer it again, also to a surface that reconnects
    st.capture.bar = None;
    for _ in 0..80 {
        consent::step(&mut st, Some(&mut door), Instant::now());
        std::thread::sleep(Duration::from_millis(10));
    }
    assert!(st.capture.bar.is_none(), "told once");

    // the same refusal over and over (owner PC, 7 Nov: 20 times): the bar comes back at 5, 10 and 20 only, not each time
    let mut shown = vec![];
    for n in 2..=20 {
        call(
            &host,
            json!({"method": "check", "signer": "platform", "app_id": "notes", "what": "camera.read", "session": "s"}),
        );
        for _ in 0..15 {
            consent::step(&mut st, Some(&mut door), Instant::now());
            std::thread::sleep(Duration::from_millis(5));
        }
        if let Some(Bar::Note { text, .. }) = st.capture.bar.take() {
            shown.push((n, text));
        }
    }
    let at: Vec<u32> = shown.iter().map(|s| s.0).collect();
    assert_eq!(at, vec![5, 10, 20], "{shown:?}");
    assert!(shown[2].1.contains("20 times"), "{shown:?}");

    let _ = std::fs::remove_dir_all(&dir);
}
