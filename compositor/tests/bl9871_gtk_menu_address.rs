//! BL9871 item 4: a real GTK 3 app on the compositor, with the GTK menu module the session sets, tells it where its menu bar is on the
//! bus; `window-menus.json` carries the address to the top bar, and the bus answers there with the app's own menus.
//! Skipped without dbus-daemon, GTK 3 for Python or the module (appmenu-gtk3-module).
#![cfg(feature = "wayland")]

use sankasi_compositor::state::{CompositorState, OutputConfig};
use sankasi_compositor::wayland_socket::WaylandSocket;
use std::io::BufRead;
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

struct Kill(Child);
impl Drop for Kill {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

fn compositor(name: &str) -> (WaylandSocket, CompositorState) {
    std::env::set_var("SANKASI_WAYLAND_SOCKET", name);
    std::env::set_var("SANKASI_NO_XWAYLAND", "1");
    let out = OutputConfig { name: "HEADLESS-1".into(), physical_size: (1280, 800), scale: 1.0, refresh_hz: 60, transform: sankasi_compositor::output::Transform::Normal };
    (WaylandSocket::bind_with_output(&out).unwrap(), CompositorState::new(out))
}

/// By hand: the compositor alone on `$XDG_RUNTIME_DIR/wayland-bl9871` for BL9871_SECS, for an app started from outside.
#[test]
#[ignore = "by hand"]
fn bl9871_serve_for_an_app() {
    let secs: u64 = std::env::var("BL9871_SECS").unwrap().parse().unwrap();
    // (the bus is the app's: this process starts first, so it waits for the address)
    if let Ok(file) = std::env::var("BL9871_BUS_FILE") {
        std::thread::spawn(move || loop {
            if let Some(a) = std::fs::read_to_string(&file).ok().filter(|a| !a.trim().is_empty()) {
                std::env::set_var("DBUS_SESSION_BUS_ADDRESS", a.trim());
                return assert!(sankasi_compositor::appmenu_env::hold_registrar_name());
            }
            std::thread::sleep(Duration::from_millis(50));
        });
    }
    let (mut sock, mut state) = compositor("wayland-bl9871");
    let t0 = Instant::now();
    while t0.elapsed() < Duration::from_secs(secs) {
        sock.poll_clients(&mut state).unwrap();
        sock.send_frame_callbacks(Some(sankasi_compositor::backend::Presented::now(0)), &[]);
        sock.apply_toplevel_requests(&mut state);
        std::thread::sleep(Duration::from_millis(5));
    }
}

const APP: &str = r#"
import gi
gi.require_version("Gtk", "3.0")
from gi.repository import Gtk, GLib
GLib.set_prgname("org.example.Menus")
import sys
def build(app=None):
 global w
 w = Gtk.ApplicationWindow(application=app) if app else Gtk.Window(title="t")
 bar = Gtk.MenuBar()
 for title, items in (("_File", ["_Open", "_Save"]), ("_Edit", ["_Copy"])):
     top, m = Gtk.MenuItem.new_with_mnemonic(title), Gtk.Menu()
     for i in items:
         e = Gtk.MenuItem.new_with_mnemonic(i)
         e.connect("activate", lambda _e, i=i: print("ACTIVATED", i, flush=True))
         m.append(e)
     top.set_submenu(m)
     bar.append(top)
 w.add(bar)
 w.show_all()
if sys.argv[1] == "plain":
    build()
    Gtk.main()
else:
    app = Gtk.Application(application_id="org.example.Menus")
    app.connect("activate", build)
    app.run([])
"#;

static ENV: std::sync::Mutex<()> = std::sync::Mutex::new(());

#[test]
fn bl9871_a_gtk_application_window_says_where_its_menu_bar_is() {
    a_gtk_app("application");
}

/// The module loses the address of a plain window's menu: the window is marked, and the menu is at the module's own path.
#[test]
fn bl9871_a_plain_gtk_window_is_marked_and_its_menu_is_at_the_modules_path() {
    a_gtk_app("plain");
}

fn a_gtk_app(kind: &str) {
    let _g = ENV.lock().unwrap_or_else(|e| e.into_inner());
    let (_, shipped) = sankasi_compositor::appmenu_env::gtk_modules_for_session(None);
    let gtk = Command::new("python3").args(["-c", "import gi; gi.require_version('Gtk', '3.0'); from gi.repository import Gtk"]).stderr(Stdio::null()).status();
    if shipped.is_none() || !gtk.is_ok_and(|s| s.success()) {
        eprintln!("skipped: no GTK 3 for Python or no appmenu-gtk3-module");
        return;
    }
    let Ok(mut bus) = Command::new("dbus-daemon").args(["--session", "--nofork", "--print-address=1"]).stdout(Stdio::piped()).stderr(Stdio::null()).spawn() else {
        eprintln!("skipped: no dbus-daemon");
        return;
    };
    let mut addr = String::new();
    std::io::BufReader::new(bus.stdout.take().unwrap()).read_line(&mut addr).unwrap();
    let _bus = Kill(bus);
    let addr = addr.trim().to_string();

    let tmp = tempfile::tempdir().unwrap();
    std::env::set_var("XDG_RUNTIME_DIR", tmp.path());
    let name = "wayland-bl9871";
    let (mut sock, mut state) = compositor(name);

    let gdbus = |args: &[&str]| {
        let o = Command::new("gdbus").args(args).env("DBUS_SESSION_BUS_ADDRESS", &addr).output().unwrap();
        String::from_utf8_lossy(&o.stdout).into_owned() + &String::from_utf8_lossy(&o.stderr)
    };
    // as in the session: the compositor holds the registrar's name. Without it the module ends an application window's app at its start.
    std::env::set_var("DBUS_SESSION_BUS_ADDRESS", &addr);
    assert!(sankasi_compositor::appmenu_env::hold_registrar_name());
    let app = Command::new("python3")
        .args(["-c", APP, kind])
        .env("DBUS_SESSION_BUS_ADDRESS", &addr)
        .env("WAYLAND_DISPLAY", name)
        .env("GDK_BACKEND", "wayland")
        .env("GTK_MODULES", sankasi_compositor::appmenu_env::gtk_modules_for_session(None).0)
        .env("GSETTINGS_BACKEND", "memory")
        .env("HOME", tmp.path())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let pid = app.id();
    let _app = Kill(app);

    let file = tmp.path().join("sankasi/window-menus.json");
    let t0 = Instant::now();
    let mut last = serde_json::Value::Null;
    let window = loop {
        assert!(t0.elapsed() < Duration::from_secs(20), "no menu address within 20 s: {last}");
        sock.poll_clients(&mut state).unwrap();
        sock.send_frame_callbacks(Some(sankasi_compositor::backend::Presented::now(0)), &[]);
        sock.apply_toplevel_requests(&mut state);
        if let Ok(t) = std::fs::read_to_string(&file) {
            last = serde_json::from_str(&t).unwrap();
            if let Some(w) = last["windows"].as_array().unwrap().iter().find(|w| if kind == "plain" { w["gtk_unnamed"] == true } else { w.get("gtk").is_some() }) {
                break w.clone();
            }
        }
        std::thread::sleep(Duration::from_millis(5));
    };
    eprintln!("{window}");
    assert_eq!(window["pid"].as_u64(), Some(pid as u64));
    if kind == "plain" {
        let names = gdbus(&["call", "--session", "--dest", "org.freedesktop.DBus", "--object-path", "/org/freedesktop/DBus", "--method", "org.freedesktop.DBus.ListNames"]);
        let found = names.split('\'').filter(|n| n.starts_with(':')).any(|n| {
            gdbus(&["call", "--session", "--timeout", "2", "--dest", n, "--object-path", "/org/appmenu/gtk/window/menus/menubar/0", "--method", "org.gtk.Menus.Start", "[uint32 0, 1, 2]"]).contains("_File")
        });
        assert!(found, "the module's menu on one of {names}");
        return;
    }
    let s = |k: &str| window["gtk"][k].as_str().unwrap().to_string();
    let menus = gdbus(&["call", "--session", "--timeout", "5", "--dest", &s("bus"), "--object-path", &s("menubar"), "--method", "org.gtk.Menus.Start", "[uint32 0, 1, 2, 3]"]);
    eprintln!("{menus}");
    for l in ["_File", "_Edit", "_Open", "_Copy"] {
        assert!(menus.contains(l), "{l} in {menus}");
    }
    let actions = gdbus(&["call", "--session", "--timeout", "5", "--dest", &s("bus"), "--object-path", &s("menubar"), "--method", "org.gtk.Actions.DescribeAll"]);
    eprintln!("{actions}");
}
