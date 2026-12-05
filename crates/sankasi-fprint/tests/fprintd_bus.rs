//! The real client against a fake fprintd (tests/fake_fprintd.py, dbus-python) on a private bus: the reader, the enrolled fingers,
//! enrolling and verifying through fprintd's own signals, and deleting. dbus-daemon and the dbusmock virtualenv of the build hosts
//! (see apps/settings/src/dbusmock_harness.rs) provide the python; the service is a stand-in for fprintd, not fprintd itself.
use sankasi_fprint::*;
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

struct Bus {
    dir: std::path::PathBuf,
    kids: Vec<Child>,
}

fn venv_python() -> std::path::PathBuf {
    std::path::PathBuf::from(std::env::var("SANKASI_TEST_DBUSMOCK_VENV").unwrap_or_else(|_| "/data/sk-dbusmock-venv".into())).join("bin/python")
}

impl Bus {
    fn start() -> Bus {
        static N: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
        let dir = std::env::temp_dir().join(format!("skfp-{}-{}", std::process::id(), N.fetch_add(1, std::sync::atomic::Ordering::SeqCst)));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let sock = dir.join("bus");
        let daemon = Command::new("dbus-daemon").args(["--session", "--nofork", &format!("--address=unix:path={}", sock.display())]).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).spawn().expect("dbus-daemon");
        let t0 = Instant::now();
        while !sock.exists() && t0.elapsed() < Duration::from_secs(5) {
            std::thread::sleep(Duration::from_millis(20));
        }
        let py = venv_python();
        assert!(py.exists(), "the dbusmock venv is missing at {}", py.display());
        let svc = Command::new(&py).arg(std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fake_fprintd.py")).arg(format!("unix:path={}", sock.display())).arg(&dir).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::inherit()).spawn().expect("python");
        Bus { dir, kids: vec![daemon, svc] }
    }
    fn client(&self) -> Fprintd {
        Fprintd::on_bus(&format!("unix:path={}", self.dir.join("bus").display()))
    }
    fn wait_for_service(&self) {
        let c = self.client();
        let t0 = Instant::now();
        while t0.elapsed() < Duration::from_secs(10) {
            if matches!(c.reader(), Reader::Connected(_)) {
                return;
            }
            std::thread::sleep(Duration::from_millis(50));
        }
        panic!("the fake fprintd did not come up");
    }
}

impl Drop for Bus {
    fn drop(&mut self) {
        for k in &mut self.kids {
            let _ = k.kill();
            let _ = k.wait();
        }
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

fn events<E>(s: &Session<E>, n: usize) -> Vec<E> {
    let mut v = Vec::new();
    while v.len() < n {
        match s.events.recv_timeout(Duration::from_secs(5)) {
            Ok(e) => v.push(e),
            Err(_) => break,
        }
    }
    v
}

#[test]
fn the_reader_is_connected_with_its_name_and_not_connected_when_fprintd_has_no_device() {
    let b = Bus::start();
    b.wait_for_service();
    assert_eq!(b.client().reader(), Reader::Connected("Fake fingerprint sensor".into()));
    std::fs::write(b.dir.join("nodevice"), "").unwrap();
    assert_eq!(b.client().reader(), Reader::NotConnected);
}

#[test]
fn no_service_at_all_is_not_connected() {
    let dir = std::env::temp_dir().join(format!("skfp-none-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let c = Fprintd::on_bus(&format!("unix:path={}", dir.join("nothing").display()));
    assert_eq!(c.reader(), Reader::NotConnected);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn enrolled_fingers_enrol_and_delete_through_the_real_client() {
    let b = Bus::start();
    b.wait_for_service();
    let c = b.client();
    assert!(c.enrolled("ana").unwrap().is_empty(), "NoEnrolledPrints is an empty list");
    let s = c.enroll("ana", "right-index-finger").expect("enrolment starts");
    let ev = events(&s, 3);
    assert_eq!(ev, [EnrollEvent::StagePassed, EnrollEvent::StagePassed, EnrollEvent::Completed]);
    assert_eq!(c.enrolled("ana").unwrap(), ["right-index-finger"]);
    c.delete_all("ana").unwrap();
    assert!(c.enrolled("ana").unwrap().is_empty());
}

#[test]
fn a_retry_and_then_a_failure_are_reported_with_fprintds_reason() {
    let b = Bus::start();
    b.wait_for_service();
    std::fs::write(b.dir.join("enroll-script"), "enroll-retry-scan,enroll-data-full\n").unwrap();
    let s = b.client().enroll("ana", "left-thumb").unwrap();
    assert_eq!(events(&s, 2), [EnrollEvent::Retry("retry scan".into()), EnrollEvent::Failed("data full".into())]);
    assert!(b.client().enrolled("ana").unwrap().is_empty(), "nothing was stored");
}

#[test]
fn verifying_reports_match_and_no_match() {
    let b = Bus::start();
    b.wait_for_service();
    let c = b.client();
    std::fs::write(b.dir.join("enrolled.json"), "[\"right-index-finger\"]").unwrap();
    let s = c.verify("ana").unwrap();
    assert_eq!(events(&s, 1), [VerifyEvent::Match]);
    std::fs::write(b.dir.join("verify-script"), "verify-no-match\n").unwrap();
    let s2 = c.verify("ana").unwrap();
    assert_eq!(events(&s2, 1), [VerifyEvent::NoMatch]);
}
