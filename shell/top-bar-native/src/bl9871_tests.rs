//! BL9871: the top bar owns `com.canonical.AppMenu.Registrar` on the session bus, so an app that exports its real menus over
//! `com.canonical.dbusmenu` reaches the bar. Against a private bus (skipped where dbus-daemon is missing): a fake exporter that does
//! what Chrome and Electron do registers its window; the bar fetches the menu, shows it for that app and no other, sends the click
//! back as `Event(clicked)`, follows changes, and forgets the menu when the window or the app goes.

use crate::appmenu_registrar::{dbus_to_model, serve, AppMenuShared, Step, REGISTRAR_NAME, REGISTRAR_PATH};
use crate::sni::{MenuEntry, MenuKind};
use std::collections::HashMap;
use std::process::{Child, Command, Stdio};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use zbus::zvariant::{Array, Dict, OwnedValue, Signature, StructureBuilder, Value};
use zbus::interface;

const MENU_PATH: &str = "/MenuBar";
const WINDOW_ID: u32 = 4242;

struct Kill(Child);
impl Drop for Kill {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

/// A private session bus; the test skips cleanly (like the other D-Bus tests here) where dbus-daemon is missing.
fn private_bus() -> Option<(Kill, String)> {
    let mut d = Command::new("dbus-daemon")
        .args(["--session", "--nofork", "--print-address=1"])
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .ok()?;
    let mut line = String::new();
    let mut r = std::io::BufReader::new(d.stdout.take()?);
    std::io::BufRead::read_line(&mut r, &mut line).ok()?;
    Some((Kill(d), line.trim().to_string()))
}

fn sv(k: &str, v: Value<'static>) -> (Value<'static>, Value<'static>) {
    (Value::from(k.to_string()), Value::Value(Box::new(v)))
}

fn dict(props: Vec<(Value<'static>, Value<'static>)>) -> Value<'static> {
    let sig = || (Signature::try_from("s").unwrap(), Signature::try_from("v").unwrap());
    let mut d = Dict::new(sig().0, sig().1);
    for (k, v) in props {
        d.append(k, v).unwrap();
    }
    Value::Dict(d)
}

fn children(items: Vec<Value<'static>>) -> Value<'static> {
    let mut a = Array::new(Signature::try_from("v").unwrap());
    for i in items {
        a.append(Value::Value(Box::new(i))).unwrap();
    }
    Value::Array(a)
}

/// One `com.canonical.dbusmenu` node: `(i id, a{sv} props, ao children)`.
fn node(id: i32, props: Vec<(Value<'static>, Value<'static>)>, kids: Vec<Value<'static>>) -> Value<'static> {
    let v = Value::Structure(
        StructureBuilder::new()
            .add_field(id)
            .append_field(dict(props))
            .append_field(children(kids))
            .build(),
    );
    v
}

/// A node as the `av` element `com.canonical.dbusmenu` puts in a reply.
fn ov(v: Value<'static>) -> OwnedValue {
    OwnedValue::try_from(v).unwrap()
}

/// A leaf item: a label, enabled, visible.
fn item(id: i32, label: &str) -> Value<'static> {
    node(id, vec![sv("label", Value::from(label.to_string())), sv("enabled", true.into()), sv("visible", true.into())], vec![])
}

fn separator(id: i32) -> Value<'static> {
    node(id, vec![sv("type", "separator".into()), sv("visible", true.into())], vec![])
}

/// The fake exporter, as Chromium and Electron do it on the wire (both watched on a private bus, 15 Dec 2026): File (Open, Save, a
/// separator, Quit), View, whose items come only once it is told it is about to show, and Help (About).
struct FakeMenu {
    clicks: Arc<Mutex<Vec<i32>>>,
    asked: Arc<Mutex<Vec<i32>>>,
    save: Arc<Mutex<&'static str>>,
}

#[interface(name = "com.canonical.dbusmenu")]
impl FakeMenu {
    async fn get_layout(&self, _parent: i32, _depth: i32, _props: Vec<String>) -> (u32, (i32, HashMap<String, OwnedValue>, Vec<OwnedValue>)) {
        let sub = |l: &str| vec![sv("label", Value::from(l.to_string())), sv("children-display", "submenu".into())];
        let file = node(1, sub("_File"), vec![item(2, "Open"), item(3, *self.save.lock().unwrap()), separator(30), item(4, "Quit")]);
        let asked = self.asked.lock().unwrap().clone();
        let split = node(22, sub("Split View"), if asked.contains(&22) { vec![item(23, "Left")] } else { vec![] });
        let sidebar = node(21, vec![sv("label", "Sidebar".into()), sv("toggle-type", "checkmark".into()), sv("toggle-state", 1i32.into()), sv("shortcut", chord(&["Control", "Shift", "b"]))], vec![]);
        let view = node(20, sub("View"), if asked.contains(&20) { vec![separator(31), sidebar, split] } else { vec![] });
        let help = node(10, sub("Help"), vec![item(11, "About Claude")]);
        (1u32, (0, HashMap::new(), vec![ov(file), ov(view), ov(help)]))
    }

    async fn about_to_show(&self, id: i32) -> bool {
        self.asked.lock().unwrap().push(id);
        false
    }

    async fn event(&self, id: i32, event_id: &str, _data: Value<'_>, _timestamp: u32) {
        if event_id == "clicked" {
            self.clicks.lock().unwrap().push(id);
        }
    }
}

/// A dbusmenu `shortcut`: one press.
fn chord(keys: &[&str]) -> Value<'static> {
    Value::from(vec![keys.iter().map(|k| k.to_string()).collect::<Vec<String>>()])
}

async fn wait_for<F: Fn() -> bool>(pred: F, timeout: Duration) -> bool {
    let deadline = Instant::now() + timeout;
    while Instant::now() < deadline {
        if pred() {
            return true;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    pred()
}

/// Call `RegisterWindow(window, path)` as the apps do until the bar's registrar is up (it starts on its own thread and runtime); false
/// when it never answers within 10 s.
async fn register(conn: &zbus::Connection, window: u32) -> bool {
    let path = zbus::zvariant::ObjectPath::try_from(MENU_PATH).unwrap();
    let deadline = Instant::now() + Duration::from_secs(10);
    loop {
        if conn.call_method(Some(REGISTRAR_NAME), REGISTRAR_PATH, Some(REGISTRAR_NAME), "RegisterWindow", &(window, path.clone())).await.is_ok() {
            return true;
        }
        if Instant::now() > deadline {
            return false;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
}

const WAIT: Duration = Duration::from_secs(10);

fn rows(m: &sankasi_appmenu::Model, title: &str) -> Vec<(String, String)> {
    let g = m.groups.iter().find(|g| g.title == title).unwrap_or_else(|| panic!("no {title} in {m:?}"));
    g.items.iter().map(|i| if i.separator { ("-".into(), String::new()) } else { (i.label.clone(), i.command.clone()) }).collect()
}

fn r(l: &str, c: &str) -> (String, String) {
    (l.into(), c.into())
}

#[tokio::test]
async fn bl9871_the_bar_owns_the_registrar_and_serves_a_real_app_menu() {
    let Some((_bus, addr)) = private_bus() else {
        eprintln!("skipped: no dbus-daemon");
        return;
    };
    let shared = AppMenuShared::new();
    let bar = zbus::connection::Builder::address(addr.as_str()).unwrap().build().await.expect("connection to the private bus");
    let srv = shared.clone();
    tokio::spawn(async move {
        let _ = serve(bar, srv).await;
    });

    let (clicks, asked, save) = (Arc::new(Mutex::new(Vec::new())), Arc::new(Mutex::new(Vec::new())), Arc::new(Mutex::new("Save")));
    let app = zbus::connection::Builder::address(addr.as_str()).unwrap().build().await.unwrap();
    app.object_server().at(MENU_PATH, FakeMenu { clicks: clicks.clone(), asked: asked.clone(), save: save.clone() }).await.unwrap();
    let app_name = app.unique_name().unwrap().to_string();

    // the app registers its window: the service is the caller, there is no argument for it
    assert!(register(&app, WINDOW_ID).await, "BL9871: RegisterWindow(u, o) reaches the bar's registrar");
    let registrar = |method: &'static str| {
        let app = app.clone();
        async move { app.call_method(Some(REGISTRAR_NAME), REGISTRAR_PATH, Some(REGISTRAR_NAME), method, &(WINDOW_ID,)).await }
    };
    let reply = registrar("GetMenuForWindow").await.expect("BL9871: GetMenuForWindow");
    let (got_bus, got_path): (String, zbus::zvariant::OwnedObjectPath) = reply.body().deserialize().unwrap();
    assert_eq!((got_bus.as_str(), got_path.as_str()), (app_name.as_str(), MENU_PATH), "BL9871: GetMenuForWindow returns the exporter");
    let menus = app.call_method(Some(REGISTRAR_NAME), REGISTRAR_PATH, Some(REGISTRAR_NAME), "GetMenus", &()).await.unwrap();
    let menus: Vec<(u32, String, zbus::zvariant::OwnedObjectPath)> = menus.body().deserialize().unwrap();
    assert_eq!(menus.iter().map(|m| (m.0, m.1.as_str())).collect::<Vec<_>>(), [(WINDOW_ID, app_name.as_str())]);
    assert!(registrar("IsMenuRegistered").await.unwrap().body().deserialize::<bool>().unwrap());

    // no X server here: the app is known by its executable, which is this test's
    let me = std::env::current_exe().unwrap().file_name().unwrap().to_string_lossy().into_owned();
    assert!(wait_for(|| shared.of_app(&me).is_some(), WAIT).await, "BL9871: the layout is fetched and belongs to the app that exported it");
    let (window, entries) = shared.of_app(&me).unwrap();
    shared.set_app_for_tests(window, "com.anthropic.Claude");
    assert!(shared.of_app("com.anthropic.Claude").is_some());
    for other in ["sankasi-files", "slack", ""] {
        assert_eq!(shared.of_app(other), None, "BL9871: the only menu on the desktop is not {other:?}'s");
    }

    // what the bar shows: the mnemonics gone, the lazy menus filled, no line at an end, the checkmark and the shortcut
    let m = dbus_to_model(&entries, None);
    assert_eq!(m.groups.iter().map(|g| g.title.as_str()).collect::<Vec<_>>(), ["File", "View", "Help"]);
    assert_eq!(rows(&m, "File"), [r("Open", "dbusmenu:2"), r("Save", "dbusmenu:3"), r("-", ""), r("Quit", "dbusmenu:4")]);
    assert_eq!(rows(&m, "View"), [r("Sidebar", "dbusmenu:21:check"), r("Split View", "dbusmenu-into:20:22")]);
    assert_eq!(m.groups[1].items[0].shortcut.as_deref(), Some("Ctrl+Shift+B"));
    assert!(m.groups[1].items[1].enabled, "a submenu with items opens");
    let into = dbus_to_model(&entries, Some((20, &[Step::Into(22)])));
    assert_eq!(rows(&into, "View"), [r("Back", "dbusmenu-back"), r("-", ""), r("Left", "dbusmenu:23")]);
    assert_eq!(rows(&into, "File"), rows(&m, "File"), "the other menus stay on their first page");

    // a click reaches the app
    assert!(shared.click(window, 2), "BL9871: a click on a registered window is accepted");
    assert!(wait_for(|| clicks.lock().unwrap().contains(&2), WAIT).await, "BL9871: the exporter receives Event(clicked, 2)");

    // the app changes its menu and says so
    let version = shared.version();
    *save.lock().unwrap() = "Save All";
    app.emit_signal(None::<&str>, MENU_PATH, "com.canonical.dbusmenu", "LayoutUpdated", &(2u32, 0i32)).await.unwrap();
    assert!(wait_for(|| shared.of_app("com.anthropic.Claude").is_some_and(|(_, e)| e[0].children[1].label == "Save All"), WAIT).await, "BL9871: the bar follows the app's menu");
    assert!(shared.version() > version, "and an open menu is drawn again");
    assert_eq!(asked.lock().unwrap().iter().filter(|i| **i == 20).count(), 1, "a filled submenu is not asked for again");

    // another window of the app that did not register stays without; unregistering clears the menu and a late click is refused
    registrar("UnregisterWindow").await.unwrap();
    assert!(wait_for(|| shared.menu_for(window).is_none(), WAIT).await, "BL9871: unregister clears the window");
    assert!(!shared.click(window, 2), "BL9871: a click on an unregistered window is refused");

    // an app that ends without a word takes its menu with it
    assert!(register(&app, 1).await);
    assert!(wait_for(|| shared.of_app(&me).is_some(), WAIT).await);
    app.close().await.unwrap();
    assert!(wait_for(|| shared.of_app(&me).is_none(), WAIT).await, "BL9871: the menu of an app that has gone is gone");
}

fn leaf(id: i32, label: &str) -> MenuEntry {
    MenuEntry { id, label: label.into(), enabled: true, kind: MenuKind::Normal, checked: false, icon_name: String::new(), shortcut: String::new(), submenu: false, children: vec![] }
}

/// The conversion alone: a top-level item without a submenu, disabled items, an empty menu, a menu longer than the screen.
#[test]
fn bl9871_the_model_of_an_exported_menu() {
    let m = dbus_to_model(&[MenuEntry { enabled: false, ..leaf(7, "New Window") }, MenuEntry { submenu: true, ..leaf(8, "Empty") }], None);
    assert_eq!(m.groups.iter().map(|g| g.title.as_str()).collect::<Vec<_>>(), ["New Window"], "a menu with nothing in it is left out");
    assert_eq!(m.groups[0].items[0].command, "dbusmenu:7");
    assert!(!m.groups[0].items[0].enabled);
    assert_eq!(dbus_to_model(&[], None).groups.len(), 0);

    let long = MenuEntry { children: (100..140).map(|i| leaf(i, &format!("Bookmark {i} with a title longer than any menu is wide"))).collect(), ..leaf(9, "Bookmarks") };
    let page = |steps: &[Step]| dbus_to_model(std::slice::from_ref(&long), Some((9, steps))).groups[0].items.clone();
    let first = page(&[]);
    assert_eq!(first.len(), 16 + 2, "a page, a line, More");
    assert_eq!(first.last().unwrap().command, "dbusmenu-from:9:16");
    assert!(first[0].label.ends_with('\u{2026}') && first[0].label.chars().count() < 40, "{:?}", first[0].label);
    let last = page(&[Step::From(16), Step::From(32)]);
    assert_eq!((last[0].command.as_str(), last.last().unwrap().command.as_str()), ("dbusmenu-back", "dbusmenu:139"));
    assert_eq!(page(&[Step::Into(5555)]), first, "a submenu that has gone");

    // every page fits the surface the menu opened with
    let model = dbus_to_model(std::slice::from_ref(&long), None);
    let size = |m: &sankasi_appmenu::Model| { let l = crate::app_menu::layout(Some(m), true); (l.width, l.height) };
    let opened = size(&model);
    for steps in [&[Step::From(16)][..], &[Step::From(16), Step::From(32)]] {
        let m = dbus_to_model(std::slice::from_ref(&long), Some((9, steps)));
        assert_eq!(size(&m), opened);
        let l = crate::app_menu::layout(Some(&m), true);
        assert!(l.subs[0].0 + l.subs[0].1 <= crate::app_menu::SUB_BOTTOM);
    }
    assert!(opened.1 <= 720.0 - 32.0, "on a 720 px screen: {}", opened.1);
}

/// The menus of a real app, on the bus and X server of the environment: BL9871_REAL is its app id. Prints what the bar would show.
#[tokio::test]
#[ignore = "needs a real app on a private bus and X server"]
async fn bl9871_the_menus_of_a_real_app() {
    let app = std::env::var("BL9871_REAL").unwrap();
    let shared = AppMenuShared::of_session();
    let (srv, bus) = (shared.clone(), zbus::Connection::session().await.unwrap());
    tokio::spawn(async move {
        let _ = serve(bus, srv).await;
    });
    assert!(wait_for(|| shared.of_app(&app).is_some(), Duration::from_secs(40)).await, "{app} exported no menu");
    tokio::time::sleep(Duration::from_secs(3)).await;
    let (_, entries) = shared.of_app(&app).unwrap();
    assert_eq!(shared.of_app("sankasi-files"), None);
    // BL9871_CLICK: the first item of the first menu
    if std::env::var_os("BL9871_CLICK").is_some() {
        let (w, e) = shared.of_app(&app).unwrap();
        assert!(shared.click(w, e[0].children[0].id));
        tokio::time::sleep(Duration::from_secs(1)).await;
    }
    for g in dbus_to_model(&entries, None).groups {
        println!("REAL {}:", g.title);
        for i in g.items {
            println!("REAL   {}", if i.separator { "-".into() } else { format!("{}{} [{}] {}", if i.enabled { "" } else { "(off) " }, i.label, i.shortcut.unwrap_or_default(), i.command) });
        }
    }
}

/// A GTK app's exports by GLib itself (no display): `plain`: as appmenu-gtk-module, with nothing named to the compositor.
const GIO_APP: &str = r#"
import sys
from gi.repository import Gio, GLib
plain = sys.argv[1] == "plain"
bus = Gio.bus_get_sync(Gio.BusType.SESSION)
p, w = ("unity", "unity") if plain else ("app", "win")
app, win = Gio.SimpleActionGroup(), Gio.SimpleActionGroup()
def add(g, a):
    a.connect("activate", lambda a, t: (print("ACTIVATED", a.get_name(), t and t.unpack(), flush=True), a.get_state() is not None and a.set_state(t or GLib.Variant("b", not a.get_state().unpack()))))
    g.add_action(a)
add(win, Gio.SimpleAction.new("open", None))
add(win, Gio.SimpleAction.new_stateful("wrap", None, GLib.Variant("b", False)))
add(win if plain else app, Gio.SimpleAction.new_stateful("size", GLib.VariantType("s"), GLib.Variant("s", "big")))
bar, file, view, sizes = Gio.Menu(), Gio.Menu(), Gio.Menu(), Gio.Menu()
o = Gio.MenuItem.new("_Open", w + ".open"); o.set_attribute_value("accel", GLib.Variant("s", "<Primary>o")); file.append_item(o)
view.append("_Wrap", w + ".wrap")
sizes.append("Small", p + ".size::small"); sizes.append("Big", p + ".size::big")
view.append_section(None, sizes)
bar.append_submenu("_File", file); bar.append_submenu("_View", view)
m = "/org/appmenu/gtk/window/menus/menubar/0" if plain else "/org/example/menus/menubar"
bus.export_menu_model(m, bar)
bus.export_action_group(m if plain else "/org/example/window/1", win)
bus.export_action_group("/org/example", app)
print("NAME", bus.get_unique_name(), flush=True)
def more():
    bar.append_submenu("_Late", file); return False
Gio.bus_own_name_on_connection(bus, "org.example.Ready", 0, None, None)
sig = bus.signal_subscribe(None, "org.example", "More", None, None, 0, lambda *a: more())
GLib.MainLoop().run()
"#;

#[tokio::test]
async fn bl9871_a_gtk_apps_menus_show_and_do_what_they_say() {
    for kind in ["application", "plain"] {
        gtk_app(kind).await;
    }
}

async fn gtk_app(kind: &str) {
    let Some((_bus, addr)) = private_bus() else { return eprintln!("skipped: no dbus-daemon") };
    let app = Command::new("python3").args(["-c", GIO_APP, kind]).env("DBUS_SESSION_BUS_ADDRESS", &addr).stdout(Stdio::piped()).spawn();
    let Ok(mut app) = app else { return eprintln!("skipped: no python3") };
    let (pid, out) = (app.id(), app.stdout.take().unwrap());
    let _app = Kill(app);
    let mut out = std::io::BufRead::lines(std::io::BufReader::new(out));
    let Some(Ok(name)) = out.next() else { return eprintln!("skipped: no GLib for Python") };
    let name = name.strip_prefix("NAME ").unwrap().to_string();
    let said = Arc::new(Mutex::new(Vec::<String>::new()));
    let s = said.clone();
    std::thread::spawn(move || out.map_while(Result::ok).for_each(|l| s.lock().unwrap().push(l)));

    let dir = tempfile::tempdir().unwrap();
    let window = |extra: serde_json::Value| {
        let mut w = serde_json::json!({"id": 7, "app_id": "org.example", "pid": pid, "focused": true});
        w.as_object_mut().unwrap().extend(extra.as_object().unwrap().clone());
        let tmp = dir.path().join("window-menus.tmp");
        std::fs::write(&tmp, serde_json::json!({"windows": [w]}).to_string()).unwrap();
        std::fs::rename(&tmp, dir.path().join("window-menus.json")).unwrap();
    };
    let shared = AppMenuShared::with_dir(Some(dir.path().into()));
    let bar = zbus::connection::Builder::address(addr.as_str()).unwrap().build().await.unwrap();
    let srv = shared.clone();
    tokio::spawn(async move { let _ = serve(bar, srv).await; });
    tokio::time::sleep(Duration::from_millis(300)).await;
    assert_eq!(shared.of_app("org.example"), None);
    // the compositor writes the file while the bar runs
    window(if kind == "plain" { serde_json::json!({"gtk_unnamed": true}) } else {
        serde_json::json!({"gtk": {"bus": name, "menubar": "/org/example/menus/menubar", "app": "/org/example", "window": "/org/example/window/1"}})
    });
    assert!(wait_for(|| shared.of_app("org.example").is_some(), WAIT).await, "{kind}: the menu is read");
    assert_eq!(shared.of_app("org.other"), None);
    let read = || { let (k, e) = shared.of_app("org.example").unwrap(); (k, e.clone(), dbus_to_model(&e, None)) };
    let (key, e, m) = read();
    assert_eq!(m.groups.iter().map(|g| g.title.as_str()).collect::<Vec<_>>(), ["File", "View"], "{kind}");
    assert_eq!(m.groups[0].items[0].shortcut.as_deref(), Some("Ctrl+O"));
    let view: Vec<_> = e[1].children.iter().map(|r| (r.label.as_str(), r.enabled, r.checked)).collect();
    assert_eq!(view, [("Wrap", true, false), ("", false, false), ("Small", true, false), ("Big", true, true)], "{kind}");

    let did = |what: &str| { let w = format!("ACTIVATED {what}"); let said = said.clone(); move || said.lock().unwrap().contains(&w) };
    assert!(shared.click(key, e[0].children[0].id));
    assert!(wait_for(did("open None"), WAIT).await, "{kind}: {:?}", said.lock().unwrap());
    assert!(shared.click(key, e[1].children[2].id));
    assert!(wait_for(did("size small"), WAIT).await, "{kind}: {:?}", said.lock().unwrap());
    // the app's new state shows
    assert!(wait_for(|| read().1[1].children[2].checked, WAIT).await, "{kind}: Small is on now");
    assert!(!read().1[1].children[3].checked);
    let other = zbus::connection::Builder::address(addr.as_str()).unwrap().build().await.unwrap();
    other.emit_signal(None::<&str>, "/x", "org.example", "More", &()).await.unwrap();
    assert!(wait_for(|| read().2.groups.len() == 3, WAIT).await, "{kind}: the app added a menu");

    // the window closed
    let tmp = dir.path().join("w.tmp");
    std::fs::write(&tmp, r#"{"windows": []}"#).unwrap();
    std::fs::rename(&tmp, dir.path().join("window-menus.json")).unwrap();
    assert!(wait_for(|| shared.of_app("org.example").is_none(), WAIT).await, "{kind}: its menu is gone");
}

/// Qt on Wayland: the registrar's window number says nothing and the executable may be python3; its process says which window it has. A bar
/// that starts again still has the menu, and the name is taken from the compositor, which holds it in between.
#[tokio::test]
async fn bl9871_a_registration_goes_by_its_process_and_outlives_the_bar() {
    let Some((_bus, addr)) = private_bus() else { return eprintln!("skipped: no dbus-daemon") };
    let connect = || async { zbus::connection::Builder::address(addr.as_str()).unwrap().build().await.unwrap() };
    let compositor = connect().await;
    compositor.request_name_with_flags(REGISTRAR_NAME, zbus::fdo::RequestNameFlags::AllowReplacement.into()).await.unwrap();
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("window-menus.json"), serde_json::json!({"windows": [{"id": 3, "app_id": "org.qt.App", "pid": std::process::id(), "focused": true}]}).to_string()).unwrap();
    let app = connect().await;
    let (clicks, asked, label) = (Arc::new(Mutex::new(Vec::new())), Arc::new(Mutex::new(Vec::new())), Arc::new(Mutex::new("Save")));
    app.object_server().at(MENU_PATH, FakeMenu { clicks: clicks.clone(), asked, save: label }).await.unwrap();
    for round in 0..2 {
        let shared = AppMenuShared::with_dir(Some(dir.path().into()));
        let (bar, srv) = (connect().await, shared.clone());
        let me = bar.unique_name().unwrap().to_string();
        let conn = bar.clone();
        let task = tokio::spawn(async move { let _ = serve(bar, srv).await; });
        let dbus = zbus::fdo::DBusProxy::new(&app).await.unwrap();
        let owner = || async { dbus.get_name_owner(REGISTRAR_NAME.try_into().unwrap()).await.unwrap().to_string() };
        for _ in 0..100 {
            if owner().await == me { break }
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
        assert_eq!(owner().await, me, "the bar has the name");
        if round == 0 {
            assert!(register(&app, 1).await);
        }
        assert!(wait_for(|| shared.of_app("org.qt.App").is_some(), WAIT).await, "round {round}");
        let (key, _) = shared.of_app("org.qt.App").unwrap();
        clicks.lock().unwrap().clear();
        assert!(shared.click(key, 2));
        assert!(wait_for(|| clicks.lock().unwrap().contains(&2), WAIT).await, "round {round}");
        // the bar ends: the compositor has the name at once
        task.abort();
        let _ = conn.close().await;
        tokio::time::sleep(Duration::from_millis(200)).await;
        assert_eq!(owner().await, compositor.unique_name().unwrap().to_string());
    }
}

/// Found in the full suite: an X server that takes the connection and never answers held up the task that serves every menu, for good.
#[tokio::test]
async fn bl9871_an_x_server_that_never_answers_does_not_hold_up_the_menus() {
    let dir = tempfile::tempdir().unwrap();
    let at = dir.path().join("X7");
    let _silent = std::os::unix::net::UnixListener::bind(&at).unwrap();
    let t0 = Instant::now();
    let name = at.to_str().unwrap().to_string();
    let beats = async {
        let mut n = 0;
        loop {
            tokio::time::sleep(Duration::from_millis(20)).await;
            n += 1;
            if n == 25 { break n }
        }
    };
    let (answer, n) = tokio::join!(
        crate::appmenu_registrar::x11(move || {
        // (a plain read, as x11rb's: given a path it goes to the real display 0)
        let mut s = std::os::unix::net::UnixStream::connect(name).unwrap();
        std::io::Read::read(&mut s, &mut [0u8; 8]).is_ok()
    }), async { (beats.await, t0.elapsed()) });
    assert_eq!(answer, None, "it gives up");
    assert!(t0.elapsed() >= Duration::from_millis(900), "the server was there and silent, not refused: {:?}", t0.elapsed());
    assert!(t0.elapsed() < Duration::from_secs(5), "{:?}", t0.elapsed());
    assert!(n.1 < Duration::from_millis(900), "the rest of the task ran meanwhile: {:?}", n.1);
}
