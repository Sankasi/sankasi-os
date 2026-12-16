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
    let shared = AppMenuShared::new();
    let (srv, bus) = (shared.clone(), zbus::Connection::session().await.unwrap());
    tokio::spawn(async move {
        let _ = serve(bus, srv).await;
    });
    assert!(wait_for(|| shared.of_app(&app).is_some(), Duration::from_secs(40)).await, "{app} exported no menu");
    tokio::time::sleep(Duration::from_secs(3)).await;
    let (_, entries) = shared.of_app(&app).unwrap();
    assert_eq!(shared.of_app("sankasi-files"), None);
    for g in dbus_to_model(&entries, None).groups {
        println!("REAL {}:", g.title);
        for i in g.items {
            println!("REAL   {}", if i.separator { "-".into() } else { format!("{}{} [{}] {}", if i.enabled { "" } else { "(off) " }, i.label, i.shortcut.unwrap_or_default(), i.command) });
        }
    }
}
