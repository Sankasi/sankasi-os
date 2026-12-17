//! BL3437: a screen-relative extent. The compositor writes where each window is (the window registry); the provider adds that origin to the
//! extents asked in SCREEN coordinates, and takes it off a point asked in SCREEN coordinates. Headless: the demo provider serves its Files-like
//! tree, the registry says the Files window is at (300, 200), and a python3-gi Atspi client reads the same control both ways.
use sankasi_a11y::origins::{self, WindowOrigin};
use sankasi_a11y::testing::{run_script, Outcome};

const QUERY: &str = r#"
import sys, time
import gi
gi.require_version("Atspi", "2.0")
from gi.repository import Atspi
desktop = Atspi.get_desktop(0)
app = None
for _ in range(150):
    for i in range(desktop.get_child_count()):
        a = desktop.get_child_at_index(i)
        if a is not None and a.get_name() == "sankasi-files": app = a
    if app: break
    time.sleep(0.2)
if app is None: print("FAIL no app"); sys.exit(1)
win = app.get_child_at_index(0)
node = None
for i in range(win.get_child_count()):
    c = win.get_child_at_index(i)
    if c.get_name() == "New folder": node = c
if node is None: print("FAIL no New folder"); sys.exit(1)
comp = node.get_component_iface()
w = comp.get_extents(Atspi.CoordType.WINDOW); s = comp.get_extents(Atspi.CoordType.SCREEN)
if (w.x, w.y, w.width, w.height) != (100, 8, 80, 28): print("FAIL window extents %r" % ((w.x, w.y, w.width, w.height),)); sys.exit(1)
if (s.x, s.y, s.width, s.height) != (400, 208, 80, 28): print("FAIL screen extents %r" % ((s.x, s.y, s.width, s.height),)); sys.exit(1)
p = comp.get_position(Atspi.CoordType.SCREEN)
if (p.x, p.y) != (400, 208): print("FAIL screen position %r" % ((p.x, p.y),)); sys.exit(1)
hit = win.get_component_iface().get_accessible_at_point(410, 215, Atspi.CoordType.SCREEN)
if hit is None or hit.get_name() != "New folder": print("FAIL screen point hit %r" % (hit and hit.get_name())); sys.exit(1)
if comp.contains(410, 215, Atspi.CoordType.WINDOW): print("FAIL (410,215) is not inside it in window coordinates"); sys.exit(1)
print("OK screen=(400, 208) window=(100, 8)")
"#;

#[test]
fn bl3437_screen_extents_are_the_window_extents_plus_the_origin_the_compositor_registered() {
    let dir = std::env::temp_dir().join(format!("sankasi-origins-{}", std::process::id()));
    let reg = dir.join("windows.json");
    assert!(origins::write(&reg, &[
        WindowOrigin { app_id: "sankasi-terminal".into(), title: "Terminal".into(), x: 5, y: 6, w: 100, h: 100, focused: false, titlebar: None, snap_preview: None },
        WindowOrigin { app_id: "sankasi-files".into(), title: "Files".into(), x: 300, y: 200, w: 800, h: 600, focused: true, titlebar: None, snap_preview: None },
    ]));
    let demo = std::path::PathBuf::from(env!("CARGO_BIN_EXE_a11y-demo-provider"));
    let r = reg.to_string_lossy().to_string();
    let out = run_script("sankasi-files", &demo, &["--seconds", "30"], QUERY, &[], &[("SANKASI_WINDOW_REGISTRY", r.as_str())]);
    let _ = std::fs::remove_dir_all(&dir);
    match out {
        Outcome::Skipped(why) => eprintln!("SKIP: {why}"),
        Outcome::Passed(text) => eprintln!("{text}"),
        Outcome::Failed(text) => panic!("AT-SPI session failed:\n{text}"),
    }
}

#[test]
fn the_registry_round_trips_and_finds_a_window_by_title_then_app() {
    let dir = std::env::temp_dir().join(format!("sankasi-origins-rt-{}", std::process::id()));
    let reg = dir.join("windows.json");
    let w = vec![
        WindowOrigin { app_id: "a".into(), title: "One".into(), x: -10, y: 20, w: 300, h: 200, focused: false, titlebar: None, snap_preview: None },
        WindowOrigin { app_id: "b".into(), title: "Two".into(), x: 1920, y: 28, w: 640, h: 480, focused: true, titlebar: None, snap_preview: None },
    ];
    assert!(origins::write(&reg, &w));
    assert_eq!(origins::read(&reg), w);
    assert_eq!(origins::find(&w, "b", "Two").map(|o| (o.x, o.y)), Some((1920, 28)));
    assert_eq!(origins::find(&w, "zzz", "One").map(|o| (o.x, o.y)), Some((-10, 20)), "by title when the app id differs (Settings)");
    assert_eq!(origins::find(&w, "a", "other").map(|o| (o.x, o.y)), Some((-10, 20)), "by app id when the title changed");
    assert!(origins::find(&w, "x", "y").is_none());
    assert!(origins::read(&dir.join("missing.json")).is_empty());
    let _ = std::fs::remove_dir_all(&dir);
}

/// BL5321: the registry names each window's title bar, so a reader presses the bar instead of a strip above
/// the window: for a window that draws its own row inside its area that strip is the wallpaper, which is what
/// left the snap-preview capture with a floating window and no destination (loops #27 to #51).
#[test]
fn bl5321_the_registry_carries_the_title_bar_of_a_window_and_round_trips_it() {
    let dir = std::env::temp_dir().join(format!("sankasi-origins-tb-{}", std::process::id()));
    let reg = dir.join("windows.json");
    let unified = WindowOrigin {
        app_id: "org.sankasi.files".into(),
        title: "Home".into(),
        x: 560,
        y: 200,
        w: 800,
        h: 600,
        focused: true,
        titlebar: Some(origins::TitleBar { x: 560, y: 200, w: 800, h: 28, unified: true }),
        snap_preview: Some("Left".into()),
    };
    let decorated = WindowOrigin {
        app_id: "xterm".into(),
        title: "Shell".into(),
        x: 100,
        y: 300,
        w: 400,
        h: 300,
        focused: false,
        titlebar: Some(origins::TitleBar { x: 100, y: 272, w: 400, h: 28, unified: false }),
        snap_preview: None,
    };
    let chromeless = WindowOrigin {
        app_id: "sankasi-wallpaper".into(),
        title: "".into(),
        x: 0,
        y: 0,
        w: 1920,
        h: 1080,
        focused: false,
        titlebar: None,
        snap_preview: None,
    };
    assert!(origins::write(&reg, &[unified.clone(), decorated.clone(), chromeless.clone()]));
    let text = std::fs::read_to_string(&reg).unwrap();
    assert!(text.contains("\"titlebar\":{\"x\":560,\"y\":200,\"w\":800,\"h\":28,\"unified\":true}"), "{text}");
    assert!(text.contains("\"unified\":false"), "{text}");
    assert!(text.contains("\"snap_preview\":\"Left\""), "{text}");
    assert_eq!(text.matches("titlebar").count(), 2, "a chromeless window has no title bar to name: {text}");
    assert_eq!(origins::read(&reg), vec![unified, decorated, chromeless]);
    let _ = std::fs::remove_dir_all(&dir);
}

/// The grab a reader takes from a registered title bar: its centre, which is inside the window for a unified
/// row (the row is the top of the window's area) and above it for a decorated one.
#[test]
fn bl5321_the_title_bar_centre_is_the_point_a_drag_must_press() {
    let tb = origins::TitleBar { x: 560, y: 200, w: 800, h: 28, unified: true };
    let (cx, cy) = (tb.x + tb.w as i32 / 2, tb.y + tb.h as i32 / 2);
    assert_eq!((cx, cy), (960, 214));
    // the old guess: 14 px above the window's top — outside a unified row's rect, over the wallpaper
    assert!(200 - 14 < tb.y, "the old guess is above the reported bar");
}
