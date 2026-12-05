//! A12: the StatusNotifier host against a real (private) session bus and a fake item: the bar's watcher takes the
//! registration, the item's properties arrive (name, icon pixmap, status, menu), Activate / ContextMenu reach the item,
//! its dbusmenu layout is fetched and a menu click arrives, a status change shows, and the item disappears with its owner.
//! Skips cleanly when `dbus-daemon` is not installed.

use sankasi_top_bar_native::sni::{MenuKind, TrayCmd, TrayState};
use std::collections::HashMap;
use std::io::{BufRead, BufReader};
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicI32, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use zbus::zvariant::{Array, Dict, OwnedValue, Signature, StructureBuilder, Value};
use zbus::{interface, Connection, SignalContext};

struct Kill(Child);
impl Drop for Kill {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

#[derive(Default)]
struct Seen {
    activate: AtomicUsize,
    context: AtomicUsize,
    clicked: AtomicI32,
    status: Mutex<String>,
}

struct FakeItem(Arc<Seen>);

#[interface(name = "org.kde.StatusNotifierItem")]
impl FakeItem {
    #[zbus(property)]
    fn id(&self) -> String {
        "fakeslack".into()
    }
    #[zbus(property)]
    fn title(&self) -> String {
        "Slack (fake)".into()
    }
    #[zbus(property)]
    fn icon_name(&self) -> String {
        "slack-tray".into()
    }
    #[zbus(property)]
    fn status(&self) -> String {
        self.0.status.lock().unwrap().clone()
    }
    #[zbus(property)]
    fn item_is_menu(&self) -> bool {
        false
    }
    #[zbus(property)]
    fn menu(&self) -> zbus::zvariant::ObjectPath<'static> {
        zbus::zvariant::ObjectPath::try_from("/MenuBar").unwrap()
    }
    /// a(iiay): two sizes, 2x2 and 4x4, opaque red ARGB
    #[zbus(property)]
    fn icon_pixmap(&self) -> Vec<(i32, i32, Vec<u8>)> {
        let px = |n: usize| (n as i32, n as i32, std::iter::repeat([255u8, 255, 0, 0]).take(n * n).flatten().collect::<Vec<u8>>());
        vec![px(2), px(4)]
    }
    fn activate(&self, _x: i32, _y: i32) {
        self.0.activate.fetch_add(1, Ordering::SeqCst);
    }
    fn context_menu(&self, _x: i32, _y: i32) {
        self.0.context.fetch_add(1, Ordering::SeqCst);
    }
    #[zbus(signal)]
    async fn new_status(ctxt: &SignalContext<'_>, status: &str) -> zbus::Result<()>;
}

struct FakeMenu(Arc<Seen>);

fn node(id: i32, props: Vec<(&str, Value<'static>)>, kids: Vec<Value<'static>>) -> Value<'static> {
    let mut d = Dict::new(Signature::try_from("s").unwrap(), Signature::try_from("v").unwrap());
    for (k, v) in props {
        d.append(Value::from(k.to_string()), Value::Value(Box::new(v))).unwrap();
    }
    let mut a = Array::new(Signature::try_from("v").unwrap());
    for k in kids {
        a.append(Value::Value(Box::new(k))).unwrap();
    }
    Value::Structure(StructureBuilder::new().add_field(id).append_field(Value::Dict(d)).append_field(Value::Array(a)).build())
}

#[interface(name = "com.canonical.dbusmenu")]
impl FakeMenu {
    fn about_to_show(&self, _id: i32) -> bool {
        false
    }
    fn get_layout(&self, _parent: i32, _depth: i32, _props: Vec<String>) -> (u32, (i32, HashMap<String, OwnedValue>, Vec<OwnedValue>)) {
        let kids = vec![
            node(1, vec![("label", Value::from("_Open".to_string()))], vec![]),
            node(2, vec![("type", Value::from("separator".to_string()))], vec![]),
            node(3, vec![("label", Value::from("Quit".to_string())), ("toggle-type", Value::from("checkmark".to_string())), ("toggle-state", Value::from(1i32))], vec![]),
        ];
        (1, (0, HashMap::new(), kids.into_iter().map(|k| OwnedValue::try_from(Value::Value(Box::new(k))).unwrap()).collect()))
    }
    fn event(&self, id: i32, event_id: &str, _data: OwnedValue, _ts: u32) {
        if event_id == "clicked" {
            self.0.clicked.store(id, Ordering::SeqCst);
        }
    }
}

fn wait_for(secs: u64, mut f: impl FnMut() -> bool) -> bool {
    let t = Instant::now();
    while t.elapsed() < Duration::from_secs(secs) {
        if f() {
            return true;
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    false
}

#[test]
fn a_fake_item_shows_activates_and_serves_its_menu() {
    let daemon = Command::new("dbus-daemon").args(["--session", "--nofork", "--print-address=1"]).stdout(Stdio::piped()).stderr(Stdio::null()).spawn();
    let Ok(mut daemon) = daemon else {
        eprintln!("skipped: no dbus-daemon");
        return;
    };
    let addr = {
        let mut line = String::new();
        BufReader::new(daemon.stdout.take().unwrap()).read_line(&mut line).unwrap();
        line.trim().to_string()
    };
    let _kill = Kill(daemon);
    std::env::set_var("DBUS_SESSION_BUS_ADDRESS", &addr);

    let state = TrayState::new();
    sankasi_top_bar_native::sni_host::spawn(state.clone());
    assert!(wait_for(10, || state.online()), "the host came up on the private bus");

    let seen = Arc::new(Seen::default());
    *seen.status.lock().unwrap() = "Active".into();
    let rt = tokio::runtime::Builder::new_multi_thread().worker_threads(2).enable_all().build().unwrap();
    let conn: Connection = rt.block_on(async {
        let c = Connection::session().await.unwrap();
        c.object_server().at("/StatusNotifierItem", FakeItem(seen.clone())).await.unwrap();
        c.object_server().at("/MenuBar", FakeMenu(seen.clone())).await.unwrap();
        c.request_name("org.example.FakeSlack").await.unwrap();
        // register with the watcher the bar serves
        c.call_method(Some("org.kde.StatusNotifierWatcher"), "/StatusNotifierWatcher", Some("org.kde.StatusNotifierWatcher"), "RegisterStatusNotifierItem", &("org.example.FakeSlack",))
            .await
            .expect("the bar serves org.kde.StatusNotifierWatcher");
        c
    });

    assert!(wait_for(10, || state.items().iter().any(|i| i.title == "Slack (fake)")), "the item shows up: {:?}", state.items());
    let it = state.items().into_iter().find(|i| i.title == "Slack (fake)").unwrap();
    assert_eq!((it.id.as_str(), it.icon_name.as_str(), it.status.as_str()), ("fakeslack", "slack-tray", "Active"));
    assert_eq!(it.menu_path, "/MenuBar");
    let (w, h, rgba) = it.pixmap.clone().expect("its pixmap arrived");
    assert_eq!((w, h), (4, 4), "the 4x4 pixmap is the one for a 32 px icon");
    assert_eq!(rgba[..4], [255, 0, 0, 255], "ARGB red became RGBA red");
    let key = it.key();
    assert_eq!(key, "org.example.FakeSlack/StatusNotifierItem");

    // clicks reach the item
    assert!(state.send(TrayCmd::Activate { key: key.clone(), x: 10, y: 10 }));
    assert!(wait_for(5, || seen.activate.load(Ordering::SeqCst) == 1), "Activate arrived");
    assert!(state.send(TrayCmd::ContextMenu { key: key.clone(), x: 10, y: 10 }));
    assert!(wait_for(5, || seen.context.load(Ordering::SeqCst) == 1), "ContextMenu arrived");

    // the dbusmenu
    assert!(state.send(TrayCmd::OpenMenu { key: key.clone() }));
    assert!(wait_for(5, || state.menu().is_some()), "the menu layout arrived");
    let (_, menu) = state.menu().unwrap();
    assert_eq!(menu.entries.len(), 3);
    assert_eq!((menu.entries[0].id, menu.entries[0].label.as_str()), (1, "Open"));
    assert_eq!(menu.entries[1].kind, MenuKind::Separator);
    assert!(menu.entries[2].kind == MenuKind::Check && menu.entries[2].checked);
    assert!(state.send(TrayCmd::MenuClick { key: key.clone(), id: 3 }));
    assert!(wait_for(5, || seen.clicked.load(Ordering::SeqCst) == 3), "the menu click arrived at the item");

    // a status change: Passive hides it from the bar
    *seen.status.lock().unwrap() = "Passive".into();
    rt.block_on(async {
        let ctxt = SignalContext::new(&conn, "/StatusNotifierItem").unwrap();
        FakeItem::new_status(&ctxt, "Passive").await.unwrap();
    });
    assert!(wait_for(8, || state.items().iter().any(|i| i.title == "Slack (fake)" && !i.visible())), "the Passive status arrived");

    // the item goes away with its owner
    drop(conn);
    rt.shutdown_background();
    assert!(wait_for(10, || state.items().iter().all(|i| i.title != "Slack (fake)")), "the item left with its connection: {:?}", state.items());
}

/// The the test machine test app (tools/pc3/sni-test-app.py, Gio only) against the host: it registers, its pixmap and menu arrive, and
/// Activate, the menu click and Quit reach it. Skips when python3-gi or dbus-daemon is missing.
#[test]
fn the_python_test_app_works_with_the_host() {
    let have_gi = Command::new("python3").args(["-c", "import gi; gi.require_version('Gio','2.0')"]).output().map(|o| o.status.success()).unwrap_or(false);
    let daemon = Command::new("dbus-daemon").args(["--session", "--nofork", "--print-address=1"]).stdout(Stdio::piped()).stderr(Stdio::null()).spawn();
    let (true, Ok(mut daemon)) = (have_gi, daemon) else {
        eprintln!("skipped: no python3-gi or dbus-daemon");
        return;
    };
    let addr = {
        let mut line = String::new();
        BufReader::new(daemon.stdout.take().unwrap()).read_line(&mut line).unwrap();
        line.trim().to_string()
    };
    let _kill = Kill(daemon);
    std::env::set_var("DBUS_SESSION_BUS_ADDRESS", &addr);
    let state = TrayState::new();
    sankasi_top_bar_native::sni_host::spawn(state.clone());
    assert!(wait_for(10, || state.online()));
    let log = std::env::temp_dir().join(format!("sni-test-app-{}.log", std::process::id()));
    let _ = std::fs::remove_file(&log);
    let script = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tools/pc3/sni-test-app.py");
    let app = Command::new("python3").arg(&script).arg(&log).arg("Py Test").env("DBUS_SESSION_BUS_ADDRESS", &addr).spawn().expect("python3");
    let _app = Kill(app);
    assert!(wait_for(15, || state.items().iter().any(|i| i.title == "Py Test")), "the python app's item showed up: {:?}", state.items());
    let it = state.items().into_iter().find(|i| i.title == "Py Test").unwrap();
    let (w, h, rgba) = it.pixmap.clone().expect("pixmap");
    assert_eq!((w, h), (22, 22));
    assert_eq!(rgba[..4], [255, 255, 255, 255], "the white frame pixel");
    let mid = ((11 * 22 + 11) * 4) as usize;
    assert_eq!(rgba[mid..mid + 4], [40, 200, 80, 255], "the green fill: ARGB to RGBA");
    let key = it.key();
    let read = || std::fs::read_to_string(&log).unwrap_or_default();
    assert!(state.send(TrayCmd::Activate { key: key.clone(), x: 1, y: 1 }));
    assert!(wait_for(5, || read().contains("activate")), "Activate reached the python app:\n{}", read());
    assert!(state.send(TrayCmd::OpenMenu { key: key.clone() }));
    assert!(wait_for(5, || state.menu().is_some()), "the menu arrived");
    let (_, m) = state.menu().unwrap();
    let labels: Vec<&str> = m.entries.iter().map(|e| e.label.as_str()).collect();
    assert_eq!(labels, ["Say hello", "", "Check me", "Quit SNI test"]);
    assert!(state.send(TrayCmd::MenuClick { key: key.clone(), id: 1 }));
    assert!(wait_for(5, || read().contains("menu-click 1 Say hello")), "the menu click arrived:\n{}", read());
}
