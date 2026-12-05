//! OR8 step 6 (docs/design/pane-split.md): the inspector's report carries Pane's accessibility tree, built from the compositor's own
//! window state and Pane's model: workspaces with their windows, the active one selected, the focused window and a minimised one
//! marked, the focus strip, the tiled windows with their zone.
use sankasi_compositor::inspect::{report, Bounds, Surfaces};
use sankasi_compositor::state::{CompositorState, OutputConfig, Rect, WindowId};
use sankasi_compositor::windows::{self, TileZone};
use serde_json::Value;

fn state() -> CompositorState {
    CompositorState::new(OutputConfig {
        name: "HEADLESS-1".into(),
        physical_size: (1920, 1080),
        scale: 1.0,
        refresh_hz: 60,
        transform: sankasi_compositor::output::Transform::Normal,
    })
}

fn add(s: &mut CompositorState, id: u64, app: &str) {
    windows::add_window(
        s,
        WindowId(id),
        app.into(),
        Rect {
            x: 10 * id as i32,
            y: 40,
            width: 640,
            height: 480,
        },
        app.into(),
    );
}

fn tree(s: &CompositorState, depth: u32, breadth: u32) -> Value {
    let r = report(
        s,
        &Surfaces::default(),
        Bounds {
            max_depth: depth,
            max_breadth: breadth,
        },
        &mut None,
    );
    r["window_management"].clone()
}

fn child<'a>(v: &'a Value, role: &str, name: &str) -> &'a Value {
    v["children"]
        .as_array()
        .unwrap()
        .iter()
        .find(|c| c["role"] == role && c["name"] == name)
        .unwrap_or_else(|| panic!("no {role} {name} in {v}"))
}

#[test]
fn the_report_has_pane_s_tree_of_the_real_windows() {
    let mut s = state();
    windows::add_workspace(&mut s);
    add(&mut s, 1, "org.sankasi.files");
    add(&mut s, 2, "org.sankasi.mail");
    add(&mut s, 3, "org.sankasi.notes");
    windows::set_window_workspace(&mut s, WindowId(1), Some(1));
    windows::snap_to_tile(&mut s, WindowId(2), TileZone::LeftHalf).unwrap();
    for id in [1, 3, 2] {
        windows::set_focus(&mut s, Some(WindowId(id)));
    }
    s.windows.get_mut(&WindowId(3)).unwrap().minimized = true;
    let t = tree(&s, 8, 32);
    assert_eq!(t["name"], "Window management");
    let ws = child(&t, "list", "Workspaces")["children"]
        .as_array()
        .unwrap()
        .clone();
    assert_eq!(ws[0]["states"], serde_json::json!(["selected"]));
    let mail = child(&ws[0], "window", "org.sankasi.mail");
    assert_eq!(mail["states"], serde_json::json!(["focused"]));
    assert_eq!(
        mail["bounds"]["w"],
        windows::usable_area(&s).2 / 2,
        "the tiled window's own geometry"
    );
    assert_eq!(
        child(&ws[0], "window", "org.sankasi.notes")["states"],
        serde_json::json!(["minimized"])
    );
    assert_eq!(
        child(&ws[1], "window", "org.sankasi.files")["name"],
        "org.sankasi.files"
    );
    let tiled = child(&t, "group", "Tiled windows");
    assert_eq!(tiled["children"][0]["name"], "org.sankasi.mail, left half");
    let strip: Vec<&str> = child(&t, "list", "Recent windows")["children"]
        .as_array()
        .unwrap()
        .iter()
        .map(|c| c["name"].as_str().unwrap())
        .collect();
    assert_eq!(
        strip,
        ["org.sankasi.mail", "org.sankasi.notes", "org.sankasi.files"]
    );
}

#[test]
fn an_empty_desktop_still_reports_its_workspace() {
    let s = state();
    let t = tree(&s, 8, 32);
    let ws = child(&t, "list", "Workspaces")["children"]
        .as_array()
        .unwrap()
        .clone();
    // four workspaces by default (BL132)
    assert_eq!(ws.len(), 4);
    assert_eq!(ws[0]["name"], "Workspace 1");
}

#[test]
fn the_tree_obeys_the_reports_bounds_and_says_so() {
    let mut s = state();
    for id in 1..=6 {
        add(&mut s, id, "org.sankasi.app");
    }
    // one focused window gives the tree a second section (the focus strip), so a breadth of 1 cuts one off
    windows::set_focus(&mut s, Some(WindowId(1)));
    let r = report(
        &s,
        &Surfaces::default(),
        Bounds {
            max_depth: 1,
            max_breadth: 1,
        },
        &mut None,
    );
    let t = &r["window_management"];
    assert_eq!(
        t["children"].as_array().unwrap().len(),
        1,
        "one child kept at breadth 1"
    );
    assert!(
        t["children"][0].get("children").is_none(),
        "nothing below depth 1"
    );
    assert_eq!(r["bounds"]["cut_depth"], true);
    assert_eq!(r["bounds"]["cut_breadth"], true);
}

#[test]
fn tabs_splits_and_the_open_tile_picker_are_in_the_tree() {
    let mut s = state();
    for (id, app) in [
        (1, "org.sankasi.files"),
        (2, "org.sankasi.mail"),
        (3, "org.sankasi.notes"),
    ] {
        add(&mut s, id, app);
    }
    windows::tab_windows(&mut s, WindowId(1), WindowId(2));
    let t = tree(&s, 6, 20);
    let tabs = child(&t, "group", "Tab groups");
    assert_eq!(tabs["children"][0]["children"].as_array().unwrap().len(), 2);
    assert!(
        t["children"]
            .as_array()
            .unwrap()
            .iter()
            .all(|c| c["name"] != "Tile zones"),
        "no picker, no zones"
    );
    s.windows.get_mut(&WindowId(3)).unwrap().chrome = true;
    s.windows.get_mut(&WindowId(3)).unwrap().geometry.width = 800;
    s.tile_picker = Some(WindowId(3));
    let t = tree(&s, 6, 20);
    let zones = child(&t, "group", "Tile zones");
    let names: Vec<&str> = zones["children"]
        .as_array()
        .unwrap()
        .iter()
        .map(|z| z["name"].as_str().unwrap())
        .collect();
    assert!(
        names.contains(&"Tile left third") && names.contains(&"Tile right half"),
        "{names:?}"
    );
}

#[test]
fn the_title_bar_toolbars_are_in_the_tree_with_the_disabled_ones_marked() {
    use sankasi_pane::toolbar::Action;
    let mut s = state();
    add(&mut s, 1, "org.sankasi.mail");
    s.windows.get_mut(&WindowId(1)).unwrap().toolbar = vec![
        Action::sanitised(1, "Compose", "", 0).unwrap(),
        Action::sanitised(2, "", "trash", 1).unwrap(),
    ];
    let t = tree(&s, 6, 20);
    let bars = child(&t, "group", "Title bar toolbars");
    let bar = &bars["children"][0];
    assert_eq!(bar["role"], "toolbar");
    assert_eq!(bar["children"][0]["name"], "Compose");
    assert_eq!(bar["children"][1]["name"], "trash");
    assert_eq!(
        bar["children"][1]["states"],
        serde_json::json!(["disabled"])
    );
}
