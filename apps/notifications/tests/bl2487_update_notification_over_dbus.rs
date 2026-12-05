//! BL2487: the update notifications reach the real notification daemon. They are posted with the standard D-Bus `Notify` call
//! (`sankasi_updates::notify`, the update checker's and Settings' one entry): this test starts the real `sankasi-notifications` daemon on a
//! private session bus, posts through that entry and reads the daemon's notification list and toasts through its bar socket. (The earlier
//! poster wrote JSON to the bar socket, which only understands the bar's requests: nothing ever appeared.)
use sankasi_updates::notify;
use std::io::{Read, Write};
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

static BUS: std::sync::Mutex<()> = std::sync::Mutex::new(());

struct Rig {
    _bus: Child,
    daemon: Child,
    dir: std::path::PathBuf,
    _guard: std::sync::MutexGuard<'static, ()>,
}
impl Drop for Rig {
    fn drop(&mut self) {
        let _ = self.daemon.kill();
        let _ = self.daemon.wait();
        std::env::remove_var("DBUS_SESSION_BUS_ADDRESS");
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

impl Rig {
    fn start(name: &str) -> Rig {
        let guard = BUS.lock().unwrap_or_else(|e| e.into_inner());
        let mut bus = Command::new("dbus-daemon").args(["--session", "--print-address", "--fork"]).stdout(Stdio::piped()).stderr(Stdio::null()).spawn().expect("dbus-daemon");
        let mut buf = Vec::new();
        bus.stdout.as_mut().unwrap().read_to_end(&mut buf).unwrap();
        let address = String::from_utf8_lossy(&buf).trim().to_string();
        let dir = std::env::temp_dir().join(format!("bl2487-{name}-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let daemon = Command::new(env!("CARGO_BIN_EXE_sankasi-notifications"))
            .env("DBUS_SESSION_BUS_ADDRESS", &address)
            .env("HOME", &dir)
            .env("XDG_CONFIG_HOME", dir.join(".config"))
            .env("XDG_RUNTIME_DIR", &dir)
            .env("SANKASI_NOTIFICATIONS_SOCKET", dir.join("bar.sock"))
            .env("WAYLAND_DISPLAY", "no-such-display")
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .expect("sankasi-notifications");
        std::env::set_var("DBUS_SESSION_BUS_ADDRESS", &address);
        let rig = Rig { _bus: bus, daemon, dir, _guard: guard };
        // the daemon is up when the service name answers
        let end = Instant::now() + Duration::from_secs(10);
        loop {
            let up = Command::new("dbus-send")
                .args(["--session", "--print-reply", "--dest=org.freedesktop.Notifications", "/org/freedesktop/Notifications", "org.freedesktop.Notifications.GetServerInformation"])
                .env("DBUS_SESSION_BUS_ADDRESS", &address)
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .status()
                .is_ok_and(|s| s.success());
            if up && rig.dir.join("bar.sock").exists() {
                return rig;
            }
            assert!(Instant::now() < end, "the daemon did not come up");
            std::thread::sleep(Duration::from_millis(50));
        }
    }
    fn request(&self, req: &str) -> serde_json::Value {
        let mut s = std::os::unix::net::UnixStream::connect(self.dir.join("bar.sock")).expect("bar socket");
        s.set_read_timeout(Some(Duration::from_secs(2))).unwrap();
        s.write_all(req.as_bytes()).unwrap();
        let mut buf = Vec::new();
        let _ = s.read_to_end(&mut buf);
        serde_json::from_slice(&buf).unwrap_or(serde_json::Value::Null)
    }
    fn notifications(&self) -> Vec<serde_json::Value> {
        self.request("\"GetNotifications\"")["Notifications"].as_array().cloned().unwrap_or_default()
    }
}

#[test]
fn bl2487_the_update_notification_reaches_the_real_daemon_with_its_count_body_and_view_updates_action() {
    let rig = Rig::start("updates");
    let id = notify::notify(&notify::Note {
        app: "Sankasi Update Checker",
        icon: "system-software-update",
        summary: "5 updates available",
        body: "120.0 MB to download",
        actions: &[("open-store-updates", "View Updates")],
        expire_ms: -1,
        update_count: Some(5),
    })
    .expect("the daemon takes the notification");
    assert!(id > 0);
    let all = rig.notifications();
    let n = all.iter().find(|n| n["id"].as_u64() == Some(id as u64)).unwrap_or_else(|| panic!("the daemon lists it: {all:?}"));
    assert_eq!(n["app_name"], "Sankasi Update Checker");
    assert_eq!(n["summary"], "5 updates available");
    assert_eq!(n["body"], "120.0 MB to download");
    assert_eq!(n["actions"], serde_json::json!(["open-store-updates", "View Updates"]));
    assert_eq!(n["icon"], "system-software-update");
}

#[test]
fn bl2488_the_updates_applied_toast_has_its_five_second_timeout_and_the_one_that_did_not_finish_stays() {
    let rig = Rig::start("applied");
    notify::post_with_timeout("Sankasi Updates", "system-software-update", "Updates applied", "3 updated", &[("open-store-updates", "What changed")], 5000).unwrap();
    notify::post("Sankasi Updates", "system-software-update", "Update did not finish", "The system was left unchanged.", &[("open-store-updates", "What changed")]).unwrap();
    let all = rig.notifications();
    let applied = all.iter().find(|n| n["summary"] == "Updates applied").expect("the toast");
    let stays = all.iter().find(|n| n["summary"] == "Update did not finish").expect("the failure note");
    assert_eq!(applied["expire_timeout"], 5000, "a brief toast");
    assert_eq!(stays["expire_timeout"], -1, "stays until it is dealt with");
    assert_eq!(applied["actions"], serde_json::json!(["open-store-updates", "What changed"]));
}
