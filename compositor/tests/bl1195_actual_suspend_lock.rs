//! BL1195: actual compositor process + private logind bus. Never suspends a host.
#![cfg(feature = "session-dbus")]
use std::{
    fs,
    io::{BufRead, BufReader, Read},
    os::unix::net::UnixStream,
    path::{Path, PathBuf},
    process::{Child, Command, Stdio},
    sync::{Arc, Mutex},
    time::Duration,
};
const MANAGER: &str = "/org/freedesktop/login1";
const SESSION: &str = "/org/freedesktop/login1/session/bl1195";
struct Process(Child);
impl Drop for Process {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}
struct Delay {
    what: String,
    mode: String,
    peer: UnixStream,
}
#[derive(Clone, Default)]
struct Observed {
    delays: Arc<Mutex<Vec<Delay>>>,
    hints: Arc<Mutex<Vec<bool>>>,
}
struct Manager(Observed);
#[zbus::interface(name = "org.freedesktop.login1.Manager")]
impl Manager {
    fn get_session(&self, _id: &str) -> zbus::zvariant::OwnedObjectPath {
        SESSION.try_into().unwrap()
    }
    fn inhibit(
        &self,
        what: &str,
        _who: &str,
        _why: &str,
        mode: &str,
    ) -> zbus::fdo::Result<zbus::zvariant::OwnedFd> {
        let (fd, peer) = UnixStream::pair().unwrap();
        peer.set_nonblocking(true).unwrap();
        self.0.delays.lock().unwrap().push(Delay {
            what: what.into(),
            mode: mode.into(),
            peer,
        });
        let fd: std::os::fd::OwnedFd = fd.into();
        Ok(fd.into())
    }
}
struct Session(Observed);
#[zbus::interface(name = "org.freedesktop.login1.Session")]
impl Session {
    fn set_locked_hint(&self, locked: bool) {
        self.0.hints.lock().unwrap().push(locked);
    }
    fn set_type(&self, _kind: &str) {}
    fn set_class(&self, _class: &str) {}
    fn set_desktop(&self, _desktop: &str) {}
}
fn closed(peer: &mut UnixStream) -> bool {
    match peer.read(&mut [0]) {
        Ok(0) => true,
        Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => false,
        result => panic!("unexpected inhibitor data: {result:?}"),
    }
}
struct Rig {
    // Stop the compositor before its mock bus and private directories disappear.
    compositor: Process,
    server: zbus::Connection,
    observed: Observed,
    log: PathBuf,
    _bus: Process,
    _root: tempfile::TempDir,
}
impl Rig {
    async fn start(lock: Option<bool>) -> Self {
        let root = tempfile::tempdir().unwrap();
        for name in [
            "home/.config/sankasi",
            "config/sankasi",
            "config/autostart",
            "run",
            "tmp",
            "state",
            "data",
        ] {
            fs::create_dir_all(root.path().join(name)).unwrap();
        }
        for name in [
            "home/.config/sankasi/welcome-done",
            "config/sankasi/welcome-done",
        ] {
            fs::write(root.path().join(name), "done").unwrap();
        }
        // Keep all autostarts private, including implementations that scan /etc directly.
        if let Ok(entries) = fs::read_dir("/etc/xdg/autostart") {
            for entry in entries.flatten() {
                if entry.path().extension().is_some_and(|e| e == "desktop") {
                    fs::write(root.path().join("config/autostart").join(entry.file_name()),"[Desktop Entry]\nType=Application\nName=BL1195 private fixture\nExec=/bin/true\nHidden=true\n").unwrap();
                }
            }
        }
        let mut config = serde_json::json!({"dim_timeout_secs":0,"dpms_timeout_secs":0,"idle_lock_timeout_secs":0,"suspend_timeout_secs":0,"reduce_motion":true});
        if let Some(lock) = lock {
            config["lock_on_suspend"] = lock.into();
        }
        for name in [
            "home/.config/sankasi/desktop.json",
            "config/sankasi/desktop.json",
        ] {
            fs::write(root.path().join(name), serde_json::to_vec(&config).unwrap()).unwrap();
        }
        let mut bus = Command::new("dbus-daemon")
            .args(["--session", "--nofork", "--print-address=1"])
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .expect("private D-Bus test dependency");
        let mut address = String::new();
        BufReader::new(bus.stdout.take().unwrap())
            .read_line(&mut address)
            .unwrap();
        let bus = Process(bus);
        let observed = Observed::default();
        let server = zbus::connection::Builder::address(address.trim())
            .unwrap()
            .name("org.freedesktop.login1")
            .unwrap()
            .serve_at(MANAGER, Manager(observed.clone()))
            .unwrap()
            .serve_at(SESSION, Session(observed.clone()))
            .unwrap()
            .build()
            .await
            .unwrap();
        let log = root.path().join("compositor.log");
        let child = Command::new(env!("CARGO_BIN_EXE_sankasi-compositor"))
            .env("HOME", root.path().join("home"))
            .env("XDG_CONFIG_HOME", root.path().join("config"))
            .env("XDG_CONFIG_DIRS", root.path().join("config"))
            .env("XDG_STATE_HOME", root.path().join("state"))
            .env("XDG_DATA_HOME", root.path().join("data"))
            .env("XDG_RUNTIME_DIR", root.path().join("run"))
            .env("TMPDIR", root.path().join("tmp"))
            .env("XDG_SESSION_ID", "bl1195")
            .env("SANKASI_TEST_OUTPUT", "640x480")
            .env("SANKASI_HEADLESS", "1")
            .env("SANKASI_HEADLESS_COMPOSE", "1")
            .env("SANKASI_NO_LIBSEAT", "1")
            .env("SANKASI_NO_XWAYLAND", "1")
            .env("SANKASI_GPU", "0")
            .env("DBUS_SYSTEM_BUS_ADDRESS", address.trim())
            .env(
                "DBUS_SESSION_BUS_ADDRESS",
                format!("unix:path={}/no-session-bus", root.path().display()),
            )
            .env("RUST_LOG", "info")
            .env("NO_COLOR", "1")
            .stdout(Stdio::null())
            .stderr(fs::File::create(&log).unwrap())
            .spawn()
            .unwrap();
        let mut rig = Self {
            compositor: Process(child),
            server,
            observed,
            log,
            _bus: bus,
            _root: root,
        };
        rig.until(
            |r| !r.observed.delays.lock().unwrap().is_empty(),
            "the actual session worker must acquire a sleep delay inhibitor",
        )
        .await;
        {
            let guards = rig.observed.delays.lock().unwrap();
            assert_eq!((&*guards[0].what, &*guards[0].mode), ("sleep", "delay"));
        }
        rig.until(
            |r| {
                r.text()
                    .contains("BL218: subscribed to logind Unlock signal")
            },
            "session signal subscriptions ready",
        )
        .await;
        // Startup explicitly clears a prior compositor's LockedHint. Establish
        // that observed unlocked baseline before emitting any sleep signal.
        rig.until(
            |r| r.hints() == [false],
            "actual compositor starts unlocked",
        )
        .await;
        rig
    }
    fn text(&self) -> String {
        fs::read_to_string(&self.log).unwrap_or_default()
    }
    async fn until(&mut self, mut condition: impl FnMut(&Self) -> bool, reason: &str) {
        let until = tokio::time::Instant::now() + Duration::from_secs(20);
        while !condition(self) {
            assert!(
                self.compositor.0.try_wait().unwrap().is_none(),
                "compositor exited: {}",
                self.text()
            );
            assert!(
                tokio::time::Instant::now() < until,
                "{reason}: {}",
                self.text()
            );
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    }
    async fn sleep(&self, preparing: bool) {
        self.server
            .emit_signal(
                None::<&str>,
                MANAGER,
                "org.freedesktop.login1.Manager",
                "PrepareForSleep",
                &(preparing,),
            )
            .await
            .unwrap();
    }
    async fn session_signal(&self, signal: &str) {
        self.server
            .emit_signal(
                None::<&str>,
                SESSION,
                "org.freedesktop.login1.Session",
                signal,
                &(),
            )
            .await
            .unwrap();
    }
    fn hints(&self) -> Vec<bool> {
        self.observed.hints.lock().unwrap().clone()
    }
    fn delay_closed(&self, index: usize) -> bool {
        closed(&mut self.observed.delays.lock().unwrap()[index].peer)
    }
    fn save(&self, name: &str) {
        let evidence = Path::new(env!("CARGO_TARGET_TMPDIR")).join("bl1195-actual-logind");
        fs::create_dir_all(&evidence).unwrap();
        fs::copy(&self.log, evidence.join(format!("{name}.log"))).unwrap();
        let delays: Vec<_> = self.observed.delays.lock().unwrap().iter_mut().map(|delay|
            serde_json::json!({"what":delay.what,"mode":delay.mode,"released":closed(&mut delay.peer)})).collect();
        fs::write(evidence.join(format!("{name}.json")), serde_json::to_vec_pretty(&serde_json::json!({
            "locked_hints":self.hints(), "delays":delays, "headless":true, "private_system_bus":true
        })).unwrap()).unwrap();
    }
}
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn bl1195_prepare_for_sleep_locks_the_actual_compositor_and_resume_stays_locked() {
    // Omit lock_on_suspend to prove the default, with idle locking disabled.
    let mut r = Rig::start(None).await;
    r.save("startup-default");
    assert!(
        r.hints() == [false],
        "no lock before the sleep signal: {:?}",
        r.hints()
    );
    assert!(!r.delay_closed(0));
    r.sleep(true).await;
    r.until(
        |r| r.hints() == [false, true],
        "PrepareForSleep must publish LockedHint(true)",
    )
    .await;
    r.until(
        |r| r.delay_closed(0),
        "release the delay only after protected headless presentation",
    )
    .await;
    assert!(r.text().contains("MO40: sleep fade complete"));
    // A logind unlock cannot defeat the suspend lock while the cycle is protecting.
    r.session_signal("Unlock").await;
    r.until(
        |r| {
            r.text()
                .contains("BL437: ignoring logind Unlock while protecting suspend")
        },
        "suspend protection rejects an unlock",
    )
    .await;
    assert_eq!(r.hints(), [false, true]);
    r.sleep(false).await;
    r.until(
        |r| {
            r.observed.delays.lock().unwrap().len() == 2
                && r.text().contains("MO40: wake restore complete")
        },
        "resume is applied and the delay is rearmed",
    )
    .await;
    assert_eq!(r.hints(), [false, true], "resume must keep the lock");
    assert!(!r.delay_closed(1));
    // A later explicit unlock still works; then a second suspend locks again.
    r.session_signal("Unlock").await;
    r.until(
        |r| r.hints() == [false, true, false],
        "explicit unlock after resume",
    )
    .await;
    r.sleep(true).await;
    r.until(
        |r| r.hints() == [false, true, false, true] && r.delay_closed(1),
        "next suspend must relock and acknowledge its own frame",
    )
    .await;
    r.sleep(false).await;
    r.until(
        |r| {
            r.observed.delays.lock().unwrap().len() == 3
                && r.text().matches("MO40: wake restore complete").count() >= 2
        },
        "next cycle resumes and rearms",
    )
    .await;
    assert_eq!(r.hints(), [false, true, false, true]);
    assert!(!r.delay_closed(2), "the next delay is held while awake");
    r.save("default-enabled-two-cycles");
}
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn bl1195_explicit_suspend_lock_opt_out_does_not_lock_or_unlock_an_existing_lock() {
    let mut r = Rig::start(Some(false)).await;
    r.sleep(true).await;
    r.until(
        |r| r.delay_closed(0),
        "opt-out still acknowledges a presented sleep frame",
    )
    .await;
    r.save("opt-out-first-sleep");
    assert!(
        r.hints() == [false],
        "explicit opt-out must not lock: {:?}",
        r.hints()
    );
    r.sleep(false).await;
    r.until(
        |r| {
            r.observed.delays.lock().unwrap().len() == 2
                && r.text().contains("MO40: wake restore complete")
        },
        "opt-out resume",
    )
    .await;
    assert!(r.hints() == [false]);
    r.session_signal("Lock").await;
    r.until(|r| r.hints() == [false, true], "pre-existing lock")
        .await;
    r.sleep(true).await;
    r.until(|r| r.delay_closed(1), "already-locked opt-out sleep")
        .await;
    assert_eq!(
        r.hints(),
        [false, true],
        "opt-out is not permission to unlock an existing lock"
    );
    r.sleep(false).await;
    r.until(
        |r| {
            r.observed.delays.lock().unwrap().len() == 3
                && r.text().matches("MO40: wake restore complete").count() >= 2
        },
        "already-locked cycle resume",
    )
    .await;
    assert_eq!(r.hints(), [false, true]);
    assert!(!r.delay_closed(2), "opt-out also rearms the next delay");
    r.save("explicit-opt-out-and-existing-lock");
}
