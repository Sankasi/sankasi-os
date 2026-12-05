//! BL2140: Do Not Disturb through the real notification interface. The sankasi-notifications daemon runs on a private session bus;
//! notifications are sent with the real `org.freedesktop.Notifications.Notify` call (as `notify-send` does) and the bar's own socket
//! is asked what is on screen and what is stored. With Do Not Disturb on a notification is stored and appears in the centre list but
//! no toast shows; with it off a toast shows and runs out after the default timing; and the Do Not Disturb setting survives a restart
//! of the daemon (the shell).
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

fn notify(addr: &str, summary: &str) -> u32 {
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
            &("bl2140-app", 0u32, "mail", summary, "body", Vec::<String>::new(), HashMap::<String, zbus::zvariant::Value<'_>>::new(), -1i32),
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

#[test]
fn bl2140_do_not_disturb_stores_without_a_toast_and_off_it_toasts_with_the_default_timing_and_survives_a_restart() {
    let (addr, _bus) = spawn_private_bus();
    let root = tempfile::tempdir().unwrap();
    let dir = root.path();
    let daemon = spawn_daemon(&addr, dir);
    assert!(!dnd(dir), "Do Not Disturb starts off");

    // on: the notification is taken and kept, and no toast shows
    assert_eq!(bar(dir, serde_json::json!({"SetDnd": true})), serde_json::json!("Ok"));
    assert!(dnd(dir));
    let quiet = notify(&addr, "sent with DND on");
    std::thread::sleep(Duration::from_millis(400));
    assert!(toasts(dir).is_empty(), "no toast under Do Not Disturb: {:?}", toasts(dir));
    assert!(summaries(dir).contains(&"sent with DND on".to_string()), "but it is in the centre list: {:?}", summaries(dir));

    // off: a toast shows, for the default five seconds, and then runs out; both are in the centre list
    assert_eq!(bar(dir, serde_json::json!({"SetDnd": false})), serde_json::json!("Ok"));
    assert!(!dnd(dir));
    let loud = notify(&addr, "sent with DND off");
    let shown_at = Instant::now();
    // BL3120: what Do Not Disturb held back is delivered when it ends, so the earlier one shows too (newest first)
    assert_eq!(toasts(dir), vec![loud, quiet], "the new toast and the one held back");
    std::thread::sleep(Duration::from_millis(3000));
    assert_eq!(toasts(dir), vec![loud, quiet], "both still showing 3 s in");
    while shown_at.elapsed() < Duration::from_millis(6500) {
        std::thread::sleep(Duration::from_millis(100));
    }
    assert!(toasts(dir).is_empty(), "the toast has run out by 6.5 s: {:?}", toasts(dir));
    let list = summaries(dir);
    assert!(list.contains(&"sent with DND on".to_string()) && list.contains(&"sent with DND off".to_string()), "both are in the centre list: {list:?}");

    // the setting survives a restart of the daemon
    assert_eq!(bar(dir, serde_json::json!({"SetDnd": true})), serde_json::json!("Ok"));
    drop(daemon);
    let _ = std::fs::remove_file(dir.join("bar.sock"));
    let _again = spawn_daemon(&addr, dir);
    assert!(dnd(dir), "Do Not Disturb is still on after the restart");
    let id = notify(&addr, "after the restart");
    std::thread::sleep(Duration::from_millis(400));
    assert!(toasts(dir).is_empty(), "and still silences toasts: {:?}", toasts(dir));
    assert!(summaries(dir).contains(&"after the restart".to_string()), "{id}");
}
