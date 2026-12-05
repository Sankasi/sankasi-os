//! The backend on a private session bus (a real dbus-daemon), called the way the xdg-desktop-portal frontend calls it.
//! Skipped where there is no dbus-daemon.
use futures_util::StreamExt;
use sankasi_portal::{serve, Config, BACKEND_NAME, OBJECT_PATH};
use std::collections::HashMap;
use std::io::{BufRead, BufReader, Write};
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::time::Duration;
use zbus::zvariant::{ObjectPath, OwnedValue, Value};

struct Bus {
    child: Child,
    address: String,
    _dir: tempfile::TempDir,
}

impl Drop for Bus {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

fn start_bus() -> Option<Bus> {
    if !Path::new("/usr/bin/dbus-daemon").exists() {
        eprintln!("no dbus-daemon: skipping");
        return None;
    }
    let dir = tempfile::tempdir().unwrap();
    let conf = dir.path().join("bus.conf");
    std::fs::write(
        &conf,
        format!(
            "<!DOCTYPE busconfig PUBLIC \"-//freedesktop//DTD D-Bus Bus Configuration 1.0//EN\" \"http://www.freedesktop.org/standards/dbus/1.0/busconfig.dtd\">\n<busconfig><type>session</type><listen>unix:path={}/bus</listen><auth>EXTERNAL</auth><policy context=\"default\"><allow send_destination=\"*\" eavesdrop=\"true\"/><allow eavesdrop=\"true\"/><allow own=\"*\"/></policy></busconfig>",
            dir.path().display()
        ),
    )
    .unwrap();
    let mut child = Command::new("/usr/bin/dbus-daemon")
        .args(["--nofork", "--print-address=1", "--config-file"])
        .arg(&conf)
        .stdout(Stdio::piped())
        .spawn()
        .ok()?;
    let mut line = String::new();
    BufReader::new(child.stdout.take().unwrap()).read_line(&mut line).ok()?;
    Some(Bus { child, address: line.trim().to_string(), _dir: dir })
}

async fn connect(addr: &str) -> zbus::Connection {
    zbus::connection::Builder::address(addr).unwrap().build().await.unwrap()
}

fn script(dir: &Path, name: &str, body: &str) -> PathBuf {
    let p = dir.join(name);
    let mut f = std::fs::File::create(&p).unwrap();
    writeln!(f, "#!/bin/sh\n{body}").unwrap();
    std::fs::set_permissions(&p, std::fs::Permissions::from_mode(0o755)).unwrap();
    p
}

fn cfg(dir: &Path) -> Config {
    Config { picker: None, door: None, app_chooser: None, desktop_json: dir.join("desktop.json"), poll: Duration::from_millis(50), ..Default::default() }
}

/// A stand-in for the compositor's capture door: answers `ask` from the file `consent` ("yes"/"no") and `screenshot` with
/// the PNG it writes, or "denied" when the file says no. Records every request line.
fn fake_door(dir: &Path, log: std::sync::Arc<std::sync::Mutex<Vec<String>>>) -> PathBuf {
    use tokio::io::{AsyncBufReadExt, AsyncWriteExt};
    let path = dir.join("door.sock");
    let listener = tokio::net::UnixListener::bind(&path).unwrap();
    let dir = dir.to_path_buf();
    tokio::spawn(async move {
        loop {
            let Ok((conn, _)) = listener.accept().await else { break };
            let (r, mut w) = conn.into_split();
            let mut line = String::new();
            let _ = tokio::io::BufReader::new(r).read_line(&mut line).await;
            log.lock().unwrap().push(line.trim().to_string());
            let v: serde_json::Value = serde_json::from_str(line.trim()).unwrap_or_default();
            let yes = std::fs::read_to_string(dir.join("consent")).map(|c| c.trim() == "yes").unwrap_or(false);
            let answer = match v["op"].as_str() {
                Some("portal-ask") => serde_json::json!({ "ok": yes }),
                Some("portal-shot") if yes => {
                    let png = dir.join("Screenshot-test.png");
                    std::fs::write(&png, b"\x89PNG-----").unwrap();
                    serde_json::json!({ "ok": true, "path": png.display().to_string() })
                }
                _ => serde_json::json!({ "ok": false, "reason": "denied" }),
            };
            let _ = w.write_all(format!("{answer}\n").as_bytes()).await;
        }
    });
    path
}

type Results = HashMap<String, OwnedValue>;

#[tokio::test(flavor = "multi_thread")]
async fn settings_follow_desktop_json_live() {
    let Some(bus) = start_bus() else { return };
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("desktop.json"), r##"{"theme_mode":"dark","accent_colour":"#3569BD","increased_contrast":false}"##).unwrap();
    let server = connect(&bus.address).await;
    serve(&server, cfg(dir.path())).await.unwrap();
    let client = connect(&bus.address).await;

    let reply = client
        .call_method(Some(BACKEND_NAME), OBJECT_PATH, Some("org.freedesktop.impl.portal.Settings"), "ReadAll", &(vec!["org.freedesktop.appearance"],))
        .await
        .unwrap();
    let all: HashMap<String, HashMap<String, OwnedValue>> = reply.body().deserialize().unwrap();
    let a = &all["org.freedesktop.appearance"];
    assert_eq!(u32::try_from(a["color-scheme"].try_clone().unwrap()).unwrap(), 1, "dark");
    assert_eq!(u32::try_from(a["contrast"].try_clone().unwrap()).unwrap(), 0);
    let (r, g, b): (f64, f64, f64) = a["accent-color"].try_clone().unwrap().try_into().unwrap();
    assert!((r - 0x35 as f64 / 255.0).abs() < 1e-9 && (g - 0x69 as f64 / 255.0).abs() < 1e-9 && (b - 0xBD as f64 / 255.0).abs() < 1e-9);
    // an unknown namespace is empty, an unknown key an error
    let none = client
        .call_method(Some(BACKEND_NAME), OBJECT_PATH, Some("org.freedesktop.impl.portal.Settings"), "ReadAll", &(vec!["org.gnome.*"],))
        .await
        .unwrap();
    assert!(none.body().deserialize::<HashMap<String, HashMap<String, OwnedValue>>>().unwrap().is_empty());
    assert!(client
        .call_method(Some(BACKEND_NAME), OBJECT_PATH, Some("org.freedesktop.impl.portal.Settings"), "Read", &("org.freedesktop.appearance", "nope"))
        .await
        .is_err());

    // the person switches to light and a stronger contrast in Settings: the signals follow within moments
    let proxy = zbus::Proxy::new(&client, BACKEND_NAME, OBJECT_PATH, "org.freedesktop.impl.portal.Settings").await.unwrap();
    let mut changes = proxy.receive_signal("SettingChanged").await.unwrap();
    std::thread::sleep(Duration::from_millis(30));
    std::fs::write(dir.path().join("desktop.json"), r##"{"theme_mode":"light","accent_colour":"#3569BD","increased_contrast":true}"##).unwrap();
    let mut seen: HashMap<String, u32> = HashMap::new();
    let deadline = tokio::time::Instant::now() + Duration::from_secs(5);
    while seen.len() < 2 && tokio::time::Instant::now() < deadline {
        if let Ok(Some(m)) = tokio::time::timeout(Duration::from_millis(500), changes.next()).await {
            let (ns, key, v): (String, String, OwnedValue) = m.body().deserialize().unwrap();
            assert_eq!(ns, "org.freedesktop.appearance");
            if let Ok(n) = u32::try_from(v) {
                seen.insert(key, n);
            }
        }
    }
    assert_eq!(seen.get("color-scheme"), Some(&2), "{seen:?}");
    assert_eq!(seen.get("contrast"), Some(&1), "{seen:?}");
    assert!(!seen.contains_key("accent-color"), "an unchanged value is not announced");
}

fn open_options(multiple: bool) -> HashMap<String, Value<'static>> {
    let mut o = HashMap::new();
    o.insert("multiple".to_string(), Value::from(multiple));
    o
}

#[tokio::test(flavor = "multi_thread")]
async fn the_file_dialog_answers_and_closing_the_request_kills_it() {
    let Some(bus) = start_bus() else { return };
    let dir = tempfile::tempdir().unwrap();
    // one dialog whose behaviour the test sets in a file: it picks two files, cancels, or waits for ever
    let hangs = dir.path().join("hang-pid");
    let mode = dir.path().join("mode");
    std::fs::write(&mode, "pick").unwrap();
    let dialog = script(
        dir.path(),
        "dialog.sh",
        &format!(
            r#"out=""; while [ $# -gt 0 ]; do [ "$1" = "--result" ] && out="$2"; shift; done
case "$(cat {mode})" in
pick) echo '{{"uris":["file:///tmp/a.txt","file:///tmp/b.txt"],"current_filter":0}}' > "$out" ;;
cancel) exit 1 ;;
wait) echo $$ > {hangs}; exec sleep 600 ;;
esac"#,
            mode = mode.display(),
            hangs = hangs.display()
        ),
    );

    let server = connect(&bus.address).await;
    let mut c = cfg(dir.path());
    c.picker = Some(dialog);
    serve(&server, c).await.unwrap();
    let client = connect(&bus.address).await;
    let call = |client: zbus::Connection, handle: &'static str| async move {
        let r = client
            .call_method(
                Some(BACKEND_NAME),
                OBJECT_PATH,
                Some("org.freedesktop.impl.portal.FileChooser"),
                "OpenFile",
                &(ObjectPath::try_from(handle).unwrap(), "org.mozilla.firefox", "x11:42", "Upload a file", open_options(true)),
            )
            .await
            .unwrap();
        r.body().deserialize::<(u32, Results)>().unwrap()
    };
    let (resp, res) = call(client.clone(), "/org/freedesktop/portal/desktop/request/_1_9/t1").await;
    assert_eq!(resp, 0);
    let uris: Vec<String> = res["uris"].try_clone().unwrap().try_into().unwrap();
    assert_eq!(uris, vec!["file:///tmp/a.txt", "file:///tmp/b.txt"]);

    // Cancel in the dialog: response 1
    std::fs::write(&mode, "cancel").unwrap();
    let (resp, res) = call(client.clone(), "/org/freedesktop/portal/desktop/request/_1_9/t2").await;
    assert_eq!((resp, res.len()), (1, 0), "Cancel is response 1 with no results");

    // the app closes the request while the dialog is up: response 2 and the dialog process is gone
    std::fs::write(&mode, "wait").unwrap();
    let c2c = client.clone();
    let pending = tokio::spawn(call(c2c, "/org/freedesktop/portal/desktop/request/_1_9/t3"));
    for _ in 0..100 {
        if hangs.exists() {
            break;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    assert!(hangs.exists(), "the dialog was started");
    let pid: i32 = std::fs::read_to_string(&hangs).unwrap().trim().parse().unwrap();
    client
        .call_method(Some(BACKEND_NAME), "/org/freedesktop/portal/desktop/request/_1_9/t3", Some("org.freedesktop.impl.portal.Request"), "Close", &())
        .await
        .unwrap();
    let (resp, _) = tokio::time::timeout(Duration::from_secs(5), pending).await.unwrap().unwrap();
    assert_eq!(resp, 2);
    let mut gone = false;
    for _ in 0..40 {
        if !Path::new(&format!("/proc/{pid}")).exists() {
            gone = true;
            break;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    assert!(gone, "closing the request killed the dialog");
}

#[tokio::test(flavor = "multi_thread")]
async fn screenshot_goes_through_the_compositors_door_and_notifications_reach_the_daemon() {
    let Some(bus) = start_bus() else { return };
    let dir = tempfile::tempdir().unwrap();
    let door_log = std::sync::Arc::new(std::sync::Mutex::new(vec![]));
    let door = fake_door(dir.path(), door_log.clone());
    std::fs::write(dir.path().join("consent"), "no").unwrap();

    // a stand-in for the notification daemon
    struct Daemon(std::sync::Arc<std::sync::Mutex<Vec<(String, u32, String, String, String, Vec<String>)>>>);
    #[zbus::interface(name = "org.freedesktop.Notifications")]
    impl Daemon {
        #[allow(clippy::too_many_arguments)]
        async fn notify(&self, app: String, replaces: u32, icon: String, summary: String, body: String, actions: Vec<String>, _hints: HashMap<String, Value<'_>>, _t: i32) -> u32 {
            self.0.lock().unwrap().push((app, replaces, icon, summary, body, actions));
            77
        }
        async fn close_notification(&self, _id: u32) {}
    }
    let log = std::sync::Arc::new(std::sync::Mutex::new(vec![]));
    let daemon = connect(&bus.address).await;
    daemon.object_server().at("/org/freedesktop/Notifications", Daemon(log.clone())).await.unwrap();
    daemon.request_name("org.freedesktop.Notifications").await.unwrap();

    let server = connect(&bus.address).await;
    let mut c = cfg(dir.path());
    c.door = Some(door);
    serve(&server, c).await.unwrap();
    let client = connect(&bus.address).await;

    // Access asks the consent dialog; a no is response 1
    let access = |client: zbus::Connection| async move {
        client
            .call_method(
                Some(BACKEND_NAME),
                OBJECT_PATH,
                Some("org.freedesktop.impl.portal.Access"),
                "AccessDialog",
                &(ObjectPath::try_from("/org/freedesktop/portal/desktop/request/_1_9/a1").unwrap(), "org.example.App", "x11:1", "Take a screenshot?", "", "body", HashMap::<String, Value<'_>>::new()),
            )
            .await
            .unwrap()
            .body()
            .deserialize::<(u32, Results)>()
            .unwrap()
            .0
    };
    // No frontend owner: even a forged app_id never reaches the consent door.
    assert_eq!(access(client.clone()).await, 1);
    assert!(door_log.lock().unwrap().is_empty());
    client.request_name("org.freedesktop.portal.Desktop").await.unwrap();
    let outsider = connect(&bus.address).await;
    assert_eq!(access(outsider.clone()).await, 1);
    assert!(door_log.lock().unwrap().is_empty());
    assert_eq!(access(client.clone()).await, 1, "the person said no: denied");
    {
        let l = door_log.lock().unwrap();
        assert!(l[0].contains("\"op\":\"portal-ask\"") && l[0].contains("org.example.App") && l[0].contains("Take a screenshot?"), "the door was asked: {l:?}");
    }
    let shoot = |client: zbus::Connection| async move {
        client
            .call_method(
                Some(BACKEND_NAME),
                OBJECT_PATH,
                Some("org.freedesktop.impl.portal.Screenshot"),
                "Screenshot",
                &(ObjectPath::try_from("/org/freedesktop/portal/desktop/request/_1_9/s0").unwrap(), "org.example.App", "x11:1", HashMap::<String, Value<'_>>::new()),
            )
            .await
            .unwrap()
            .body()
            .deserialize::<(u32, Results)>()
            .unwrap()
    };
    let before = door_log.lock().unwrap().len();
    assert_eq!(shoot(outsider.clone()).await.0, 1);
    assert_eq!(door_log.lock().unwrap().len(), before, "direct impl callers cannot impersonate an app");
    assert_eq!(shoot(client.clone()).await.0, 1, "a no at the door is Cancelled, not a broken request");
    std::fs::write(dir.path().join("consent"), "yes").unwrap();

    // Screenshot: the compositor's file, as a file:// uri
    let (resp, res) = shoot(client.clone()).await;
    assert_eq!(resp, 0);
    let uri: String = res["uri"].try_clone().unwrap().try_into().unwrap();
    assert_eq!(uri, format!("file://{}/Screenshot-test.png", dir.path().display()));
    assert!(door_log.lock().unwrap().iter().any(|l| l.contains("\"op\":\"portal-shot\"")));

    // The trusted role follows the current unique bus owner, not a cached sender.
    client.release_name("org.freedesktop.portal.Desktop").await.unwrap();
    let before = door_log.lock().unwrap().len();
    assert_eq!(shoot(client.clone()).await.0, 1);
    assert_eq!(door_log.lock().unwrap().len(), before);
    outsider.request_name("org.freedesktop.portal.Desktop").await.unwrap();
    assert_eq!(shoot(outsider.clone()).await.0, 0);
    outsider.release_name("org.freedesktop.portal.Desktop").await.unwrap();
    client.request_name("org.freedesktop.portal.Desktop").await.unwrap();
    // Notification: forwarded to the daemon, a repeat replaces
    let mut n: HashMap<String, Value<'_>> = HashMap::new();
    n.insert("title".into(), Value::from("Download done"));
    n.insert("body".into(), Value::from("report.pdf"));
    for _ in 0..2 {
        client
            .call_method(Some(BACKEND_NAME), OBJECT_PATH, Some("org.freedesktop.impl.portal.Notification"), "AddNotification", &("org.example.App", "dl-1", &n))
            .await
            .unwrap();
    }
    {
        let l = log.lock().unwrap();
        assert_eq!(l.len(), 2);
        assert_eq!((l[0].0.as_str(), l[0].1, l[0].3.as_str(), l[0].4.as_str()), ("org.example.App", 0, "Download done", "report.pdf"));
        assert_eq!(l[1].1, 77, "the second one replaces the first");
    }

    // a yes allows
    assert_eq!(access(client.clone()).await, 0);
}

#[tokio::test(flavor = "multi_thread")]
async fn the_app_chooser_takes_the_first_offered_app() {
    let Some(bus) = start_bus() else { return };
    let dir = tempfile::tempdir().unwrap();
    let server = connect(&bus.address).await;
    serve(&server, cfg(dir.path())).await.unwrap();
    let client = connect(&bus.address).await;
    let r = client
        .call_method(
            Some(BACKEND_NAME),
            OBJECT_PATH,
            Some("org.freedesktop.impl.portal.AppChooser"),
            "ChooseApplication",
            &(ObjectPath::try_from("/org/freedesktop/portal/desktop/request/_1_9/c1").unwrap(), "org.example.App", "x11:1", vec!["firefox.desktop", "sankasi-files.desktop"], HashMap::<String, Value<'_>>::new()),
        )
        .await
        .unwrap();
    let (resp, res) = r.body().deserialize::<(u32, Results)>().unwrap();
    assert_eq!(resp, 0);
    assert_eq!(String::try_from(res["choice"].try_clone().unwrap()).unwrap(), "firefox.desktop");
}

/// The security boundary runs on a real bus and Unix socket even without a
/// PipeWire daemon: no frames or nodes may be requested before consent.
#[cfg(feature = "pipewire")]
#[tokio::test(flavor = "multi_thread")]
async fn bl473_cast_binds_sessions_to_apps_and_cancels_pending_capture() {
    use tokio::io::{AsyncBufReadExt, AsyncReadExt};
    let bus = start_bus().expect("dbus-daemon required for capture security regression");
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("cast.sock");
    let listener = tokio::net::UnixListener::bind(&path).unwrap();
    let server = connect(&bus.address).await;
    let mut config = cfg(dir.path());
    config.door = Some(path);
    serve(&server, config).await.unwrap();
    let frontend = connect(&bus.address).await;
    frontend.request_name("org.freedesktop.portal.Desktop").await.unwrap();
    let outsider = connect(&bus.address).await;
    let session = ObjectPath::try_from("/org/freedesktop/portal/desktop/session/bl473").unwrap();
    let request = |n: &str| ObjectPath::try_from(format!("/org/freedesktop/portal/desktop/request/bl473/{n}")).unwrap();
    async fn cast<B: serde::ser::Serialize + zbus::zvariant::DynamicType>(conn: &zbus::Connection, method: &str, body: &B) -> (u32, Results) {
        conn.call_method(Some(BACKEND_NAME), OBJECT_PATH, Some("org.freedesktop.impl.portal.ScreenCast"), method, body).await.unwrap().body().deserialize().unwrap()
    }
    let empty = || HashMap::<String, Value<'static>>::new();
    let create = (request("create"), session.clone(), "org.example.A", empty());
    assert_eq!(cast(&outsider, "CreateSession", &create).await.0, 1);
    assert_eq!(cast(&frontend, "CreateSession", &create).await.0, 0);
    let duplicate = (request("duplicate"), session.clone(), "org.example.B", empty());
    assert_eq!(cast(&frontend, "CreateSession", &duplicate).await.0, 2, "cannot overwrite another app's session");
    assert_eq!(cast(&frontend, "SelectSources", &(request("select"), session.clone(), "org.example.B", empty())).await.0, 2);
    let forged = (request("forged"), session.clone(), "org.example.B", "", empty());
    assert_eq!(cast(&frontend, "Start", &forged).await.0, 2);
    let valid = (request("start"), session.clone(), "org.example.A", "", empty());
    assert_eq!(cast(&outsider, "Start", &valid).await.0, 1);
    assert!(tokio::time::timeout(Duration::from_millis(50), listener.accept()).await.is_err(), "denied callers never contact the compositor");

    let (fe, pending_session) = (frontend.clone(), session.clone());
    let pending = tokio::spawn(async move {
        cast(&fe, "Start", &(ObjectPath::try_from("/org/freedesktop/portal/desktop/request/bl473/start").unwrap(), pending_session, "org.example.A", "", HashMap::<String, Value<'_>>::new())).await
    });
    let (socket, _) = tokio::time::timeout(Duration::from_secs(5), listener.accept()).await.unwrap().unwrap();
    let mut socket = tokio::io::BufReader::new(socket);
    let mut line = String::new();
    socket.read_line(&mut line).await.unwrap();
    let req: serde_json::Value = serde_json::from_str(&line).unwrap();
    assert_eq!(req["app"], "org.example.A");
    assert_eq!(req["op"], "cast");
    assert!(!pending.is_finished(), "unanswered consent cannot return streams");
    assert_eq!(cast(&frontend, "Start", &(request("second"), session.clone(), "org.example.A", "", empty())).await.0, 2, "only one pending consent per session");
    // An ordinary bus client cannot close another app's backend session.
    outsider.call_method(Some(BACKEND_NAME), session.as_str(), Some("org.freedesktop.impl.portal.Session"), "Close", &()).await.unwrap();
    let mut byte = [0];
    assert!(tokio::time::timeout(Duration::from_millis(50), socket.read(&mut byte)).await.is_err());
    frontend.call_method(Some(BACKEND_NAME), request("start").as_str(), Some("org.freedesktop.impl.portal.Request"), "Close", &()).await.unwrap();
    assert_ne!(tokio::time::timeout(Duration::from_secs(5), pending).await.unwrap().unwrap().0, 0);
    assert_eq!(tokio::time::timeout(Duration::from_secs(5), socket.read(&mut byte)).await.unwrap().unwrap(), 0, "cancel shuts down the blocking consent socket");
    assert!(tokio::time::timeout(Duration::from_millis(50), listener.accept()).await.is_err());

    // Session.Close must also interrupt a pending consent read.
    let (fe, pending_session) = (frontend.clone(), session.clone());
    let pending = tokio::spawn(async move {
        cast(&fe, "Start", &(ObjectPath::try_from("/org/freedesktop/portal/desktop/request/bl473/close").unwrap(), pending_session, "org.example.A", "", HashMap::<String, Value<'_>>::new())).await
    });
    let (socket, _) = tokio::time::timeout(Duration::from_secs(5), listener.accept()).await.unwrap().unwrap();
    let mut socket = tokio::io::BufReader::new(socket);
    let mut line = String::new();
    socket.read_line(&mut line).await.unwrap();
    frontend.call_method(Some(BACKEND_NAME), session.as_str(), Some("org.freedesktop.impl.portal.Session"), "Close", &()).await.unwrap();
    assert_eq!(tokio::time::timeout(Duration::from_secs(5), socket.read(&mut byte)).await.unwrap().unwrap(), 0);
    assert_ne!(tokio::time::timeout(Duration::from_secs(5), pending).await.unwrap().unwrap().0, 0);
}
