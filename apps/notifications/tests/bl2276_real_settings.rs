//! BL2276: what Settings writes for Notifications reaches the real notification daemon. The sankasi-notifications daemon runs on a
//! private session bus and desktop.json is the file Settings writes: a Do Not Disturb schedule around the current time silences toasts
//! (kept in the centre list), the same schedule outside it lets them show, an app switched off posts no toast, and all of it survives a
//! restart of the daemon.
use std::collections::HashMap;
use std::io::{Read, Write};
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

struct Bus(Child);
impl Drop for Bus {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}
struct Daemon(Child);
impl Drop for Daemon {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

fn spawn_private_bus() -> (String, Bus) {
    let mut child = Command::new("dbus-daemon").args(["--session", "--print-address", "--nofork"]).stdout(Stdio::piped()).stderr(Stdio::null()).spawn().expect("dbus-daemon");
    let mut line = String::new();
    let mut out = std::io::BufReader::new(child.stdout.take().unwrap());
    std::io::BufRead::read_line(&mut out, &mut line).unwrap();
    let addr = line.trim().to_string();
    assert!(!addr.is_empty(), "dbus-daemon printed no address");
    std::mem::forget(out);
    (addr, Bus(child))
}

fn spawn_daemon(addr: &str, dir: &std::path::Path) -> Daemon {
    let child = Command::new(env!("CARGO_BIN_EXE_sankasi-notifications"))
        .env("DBUS_SESSION_BUS_ADDRESS", addr)
        .env("HOME", dir)
        .env("XDG_RUNTIME_DIR", dir)
        .env("XDG_CONFIG_HOME", dir.join(".config"))
        .env("SANKASI_NOTIFICATIONS_SOCKET", dir.join("bar.sock"))
        .env("WAYLAND_DISPLAY", "no-such-display")
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .expect("sankasi-notifications");
    Daemon(child)
}

/// One request on the bar's socket: its JSON answer.
fn bar(dir: &std::path::Path, request: serde_json::Value) -> serde_json::Value {
    let deadline = Instant::now() + Duration::from_secs(5);
    loop {
        if let Ok(mut s) = std::os::unix::net::UnixStream::connect(dir.join("bar.sock")) {
            s.write_all(request.to_string().as_bytes()).unwrap();
            let mut out = Vec::new();
            s.read_to_end(&mut out).unwrap();
            return serde_json::from_slice(&out).unwrap_or_else(|e| panic!("answer {:?}: {e}", String::from_utf8_lossy(&out)));
        }
        assert!(Instant::now() < deadline, "the bar socket never came up");
        std::thread::sleep(Duration::from_millis(50));
    }
}

fn notify_as(addr: &str, app: &str, summary: &str) -> u32 {
    let rt = tokio::runtime::Runtime::new().unwrap();
    rt.block_on(async {
        let conn = zbus::connection::Builder::address(addr.parse::<zbus::Address>().unwrap()).unwrap().build().await.unwrap();
        let deadline = Instant::now() + Duration::from_secs(8);
        loop {
            let probe = conn.call_method(Some("org.freedesktop.Notifications"), "/org/freedesktop/Notifications", Some("org.freedesktop.Notifications"), "GetServerInformation", &()).await;
            if probe.is_ok() {
                break;
            }
            assert!(Instant::now() < deadline, "the notification service never appeared on the bus");
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
        conn.call_method(
            Some("org.freedesktop.Notifications"),
            "/org/freedesktop/Notifications",
            Some("org.freedesktop.Notifications"),
            "Notify",
            &(app, 0u32, "mail", summary, "body", Vec::<String>::new(), HashMap::<String, zbus::zvariant::Value<'_>>::new(), -1i32),
        )
        .await
        .unwrap()
        .body()
        .deserialize()
        .unwrap()
    })
}

fn toasts(dir: &std::path::Path) -> Vec<u32> {
    let r = bar(dir, serde_json::json!("GetToasts"));
    r["Toasts"].as_array().unwrap_or_else(|| panic!("no Toasts in {r}")).iter().map(|t| t[0].as_u64().unwrap() as u32).collect()
}

fn summaries(dir: &std::path::Path) -> Vec<String> {
    let r = bar(dir, serde_json::json!("GetNotifications"));
    r["Notifications"].as_array().unwrap_or_else(|| panic!("no Notifications in {r}")).iter().filter_map(|n| n["summary"].as_str().map(str::to_string)).collect()
}

fn dnd(dir: &std::path::Path) -> bool {
    bar(dir, serde_json::json!("GetDnd"))["DndState"].as_bool().expect("a DndState answer")
}


fn write_settings(dir: &std::path::Path, muted_app: &str, from_min: i64, to_min: i64) {
    let hhmm = |m: i64| { let m = m.rem_euclid(1440); format!("{:02}:{:02}", m / 60, m % 60) };
    let json = serde_json::json!({
        "notification_apps": { muted_app: false },
        "dnd_schedule": { "enabled": true, "from": hhmm(from_min), "to": hhmm(to_min), "days": [true, true, true, true, true, true, true] }
    });
    let path = dir.join(".config/sankasi/desktop.json");
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, json.to_string()).unwrap();
}

fn now_minutes() -> i64 {
    let t = unsafe { libc::time(std::ptr::null_mut()) };
    let mut tm: libc::tm = unsafe { std::mem::zeroed() };
    unsafe { libc::localtime_r(&t, &mut tm) };
    (tm.tm_hour * 60 + tm.tm_min) as i64
}

#[test]
fn bl2276_a_scheduled_window_silences_toasts_an_app_switched_off_posts_none_and_it_survives_a_restart() {
    let (addr, _bus) = spawn_private_bus();
    let root = tempfile::tempdir().unwrap();
    let dir = root.path();
    let now = now_minutes();
    // the schedule's window surrounds now (two hours either side), then lies later in the day
    write_settings(dir, "bl2276-muted", now - 120, now + 120);
    let daemon = spawn_daemon(&addr, dir);

    // inside the window: stored, no toast
    notify_as(&addr, "bl2276-open", "inside the window");
    std::thread::sleep(Duration::from_millis(400));
    assert!(toasts(dir).is_empty(), "no toast inside the scheduled window: {:?}", toasts(dir));
    assert!(summaries(dir).contains(&"inside the window".to_string()), "it is in the centre list");
    assert!(dnd(dir), "the schedule makes Do Not Disturb effective");

    // outside the window: a toast for an app that is on, none for the app that was switched off
    write_settings(dir, "bl2276-muted", now + 240, now + 360);
    let shown = notify_as(&addr, "bl2276-open", "outside the window");
    assert_eq!(toasts(dir), vec![shown], "delivered outside the window");
    let silent = notify_as(&addr, "bl2276-muted", "from the switched off app");
    std::thread::sleep(Duration::from_millis(300));
    assert!(!toasts(dir).contains(&silent), "the switched off app posts no toast: {:?}", toasts(dir));

    // a restart of the daemon: the same files, the same behaviour
    drop(daemon);
    let _ = std::fs::remove_file(dir.join("bar.sock"));
    let _again = spawn_daemon(&addr, dir);
    let after = notify_as(&addr, "bl2276-open", "after the restart");
    assert!(toasts(dir).contains(&after), "outside the window after the restart: {:?}", toasts(dir));
    let still = notify_as(&addr, "bl2276-muted", "muted after the restart");
    std::thread::sleep(Duration::from_millis(300));
    assert!(!toasts(dir).contains(&still), "the switched off app is still silent after the restart");
    // and back inside the window after the restart: silent again
    write_settings(dir, "bl2276-muted", now - 120, now + 120);
    let quiet = notify_as(&addr, "bl2276-open", "inside again");
    std::thread::sleep(Duration::from_millis(300));
    assert!(!toasts(dir).contains(&quiet), "inside the window again: {:?}", toasts(dir));
}
