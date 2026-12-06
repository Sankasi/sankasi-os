use sankasi_pane::protocol::*;
use sankasi_pane::*;
use serde_json::{json, Value};

fn r(x: i32, y: i32, w: u32, h: u32) -> Rect {
    Rect {
        x,
        y,
        width: w,
        height: h,
    }
}

fn live(id: WindowId, app: &str, minimized: bool) -> LiveWindow {
    LiveWindow {
        id,
        app_id: app.into(),
        geometry: r(10 * id as i32, 40, 640, 480),
        minimized,
    }
}

/// Two workspaces: files (1) on workspace 1, mail (2) tiled left and notes (3) unassigned, both on the active workspace 0; 3 minimised.
fn scene() -> (PaneModel, Vec<LiveWindow>) {
    let mut m = PaneModel::new();
    let _ = m.add_workspace();
    for (id, app) in [
        (1, "org.sankasi.files"),
        (2, "org.sankasi.mail"),
        (3, "org.sankasi.notes"),
    ] {
        m.window_opened(id, app);
    }
    m.set_window_workspace(1, Some(1));
    m.set_window_workspace(2, Some(0));
    m.set_tile(2, TileZone::LeftHalf, None);
    for id in [1, 3, 2] {
        m.note_focus(id);
    }
    let windows = vec![
        live(1, "org.sankasi.files", false),
        live(2, "org.sankasi.mail", false),
        live(3, "org.sankasi.notes", true),
    ];
    (m, windows)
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
fn the_root_names_what_pane_owns() {
    let (m, w) = scene();
    let t = semantic_tree(&m, &w, Some(2));
    assert_eq!(t["role"], "group");
    assert_eq!(t["name"], "Window management");
    let names: Vec<&str> = t["children"]
        .as_array()
        .unwrap()
        .iter()
        .map(|c| c["name"].as_str().unwrap())
        .collect();
    assert_eq!(names, ["Workspaces", "Recent windows", "Tiled windows"]);
}

#[test]
fn each_workspace_lists_its_windows_and_the_active_one_is_selected() {
    let (m, w) = scene();
    let t = semantic_tree(&m, &w, Some(2));
    let list = child(&t, "list", "Workspaces");
    let items = list["children"].as_array().unwrap();
    assert_eq!(items.len(), 2);
    assert_eq!(items[0]["name"], "Workspace 1");
    assert_eq!(items[0]["states"], json!(["selected"]));
    assert_eq!(items[1]["name"], "Workspace 2");
    assert!(items[1].get("states").is_none());
    let on0: Vec<&str> = items[0]["children"]
        .as_array()
        .unwrap()
        .iter()
        .map(|c| c["name"].as_str().unwrap())
        .collect();
    assert_eq!(
        on0,
        ["org.sankasi.mail", "org.sankasi.notes"],
        "an unassigned window is on the active workspace, in id order"
    );
    let on1: Vec<&str> = items[1]["children"]
        .as_array()
        .unwrap()
        .iter()
        .map(|c| c["name"].as_str().unwrap())
        .collect();
    assert_eq!(on1, ["org.sankasi.files"]);
}

#[test]
fn windows_carry_their_bounds_and_their_focus_and_minimised_states() {
    let (m, w) = scene();
    let t = semantic_tree(&m, &w, Some(2));
    let items = child(&t, "list", "Workspaces")["children"]
        .as_array()
        .unwrap()
        .clone();
    let mail = child(&items[0], "window", "org.sankasi.mail");
    assert_eq!(mail["states"], json!(["focused"]));
    assert_eq!(
        mail["bounds"],
        json!({"x": 20, "y": 40, "w": 640, "h": 480})
    );
    let notes = child(&items[0], "window", "org.sankasi.notes");
    assert_eq!(notes["states"], json!(["minimized"]));
    let files = child(&items[1], "window", "org.sankasi.files");
    assert!(files.get("states").is_none());
}

#[test]
fn the_focus_strip_is_the_recent_windows_newest_first_and_leaves_out_windows_that_are_gone() {
    let (m, mut w) = scene();
    let t = semantic_tree(&m, &w, Some(2));
    let strip = child(&t, "list", "Recent windows")["children"]
        .as_array()
        .unwrap()
        .iter()
        .map(|c| c["name"].as_str().unwrap().to_string())
        .collect::<Vec<_>>();
    assert_eq!(
        strip,
        ["org.sankasi.mail", "org.sankasi.notes", "org.sankasi.files"]
    );
    w.retain(|x| x.id != 3);
    let t = semantic_tree(&m, &w, Some(2));
    let strip = child(&t, "list", "Recent windows")["children"]
        .as_array()
        .unwrap()
        .len();
    assert_eq!(strip, 2);
}

#[test]
fn the_tiled_layout_names_each_tiled_window_with_its_zone() {
    let (m, w) = scene();
    let t = semantic_tree(&m, &w, None);
    let tiled = child(&t, "group", "Tiled windows");
    let kids = tiled["children"].as_array().unwrap();
    assert_eq!(kids.len(), 1);
    assert_eq!(kids[0]["role"], "window");
    assert_eq!(kids[0]["name"], "org.sankasi.mail, left half");
    assert!(
        kids[0].get("states").is_none(),
        "nothing has the focus here"
    );
}

#[test]
fn an_empty_desktop_still_has_a_workspace_and_no_other_section() {
    let m = PaneModel::new();
    let t = semantic_tree(&m, &[], None);
    let kids = t["children"].as_array().unwrap();
    assert_eq!(kids.len(), 1);
    assert_eq!(kids[0]["name"], "Workspaces");
    let ws = kids[0]["children"].as_array().unwrap();
    assert_eq!(ws.len(), 1);
    assert_eq!(ws[0]["states"], json!(["selected"]));
    assert!(ws[0].get("children").is_none());
}

#[test]
fn every_node_has_the_fields_of_the_accessibility_protocol_and_no_window_title_is_invented() {
    let (m, w) = scene();
    let t = semantic_tree(&m, &w, Some(1));
    fn walk(n: &Value, count: &mut usize) {
        *count += 1;
        let o = n.as_object().unwrap();
        for k in o.keys() {
            assert!(
                ["role", "name", "states", "bounds", "children"].contains(&k.as_str()),
                "unexpected field {k}"
            );
        }
        assert!(n["role"].is_string() && n["name"].is_string());
        if let Some(kids) = n.get("children") {
            for c in kids.as_array().unwrap() {
                walk(c, count);
            }
        }
    }
    let mut count = 0;
    walk(&t, &mut count);
    assert!(count > 10);
    assert!(!t.to_string().contains("title"));
}

#[test]
fn the_service_keeps_the_tree_in_a_file_and_rewrites_it_only_when_it_changes() {
    use std::io::Cursor;
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("pane").join("a11y.json");
    let mut s = Service::new(PaneModel::new(), Mode::Shadow, None).with_a11y(path.clone());
    let enc = |evs: &[Event]| {
        let mut out = String::new();
        for e in evs {
            out.push_str(&encode_line(e));
            out.push('\n');
        }
        out.into_bytes()
    };
    serve(
        &mut s,
        Cursor::new(enc(&[
            Event::Hello {
                protocol: PROTOCOL_VERSION,
            },
            Event::Windows {
                windows: vec![
                    live(1, "org.sankasi.files", false),
                    live(2, "org.sankasi.mail", false),
                ],
            },
            Event::FocusChanged { id: Some(1) },
            Event::FocusChanged { id: Some(2) },
        ])),
        Vec::new(),
    )
    .unwrap();
    let v: Value = serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
    let ws = child(&v, "list", "Workspaces")["children"]
        .as_array()
        .unwrap()
        .clone();
    let mail = child(&ws[0], "window", "org.sankasi.mail");
    assert_eq!(
        mail["states"],
        json!(["focused"]),
        "the focus the compositor reported is in the tree"
    );
    use std::os::unix::fs::PermissionsExt;
    assert_eq!(
        std::fs::metadata(&path).unwrap().permissions().mode() & 0o777,
        0o600
    );
    // a window closing changes the tree
    serve(
        &mut s,
        Cursor::new(enc(&[
            Event::Hello {
                protocol: PROTOCOL_VERSION,
            },
            Event::WindowClosed { id: 1 },
        ])),
        Vec::new(),
    )
    .unwrap();
    let v: Value = serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
    let ws = child(&v, "list", "Workspaces")["children"]
        .as_array()
        .unwrap()
        .clone();
    assert_eq!(ws[0]["children"].as_array().unwrap().len(), 1);
    // nothing changed: the file is not rewritten
    let before = std::fs::metadata(&path).unwrap().modified().unwrap();
    std::thread::sleep(std::time::Duration::from_millis(20));
    serve(
        &mut s,
        Cursor::new(enc(&[
            Event::Hello {
                protocol: PROTOCOL_VERSION,
            },
            Event::Tick { frame: 9 },
        ])),
        Vec::new(),
    )
    .unwrap();
    assert_eq!(
        std::fs::metadata(&path).unwrap().modified().unwrap(),
        before
    );
}

#[test]
fn tabs_and_split_views_are_in_the_tree() {
    let mut m = PaneModel::new();
    for (id, app) in [
        (1, "org.sankasi.sheets"),
        (2, "org.sankasi.docs"),
        (3, "org.sankasi.mail"),
        (4, "org.sankasi.files"),
    ] {
        m.window_opened(id, app);
    }
    m.tab_together(1, 2);
    m.split_view(3, 4);
    let live: Vec<LiveWindow> = (1..=4)
        .map(|id| LiveWindow {
            id,
            app_id: format!("w{id}"),
            geometry: r(0, 0, 100, 100),
            minimized: false,
        })
        .collect();
    let t = semantic_tree(&m, &live, Some(1));
    let text = t.to_string();
    let groups = t["children"].as_array().unwrap();
    let tabs = groups
        .iter()
        .find(|c| c["name"] == "Tab groups")
        .expect("tab groups");
    let list = &tabs["children"][0]["children"];
    assert_eq!(list.as_array().unwrap().len(), 2);
    assert_eq!(
        list.as_array()
            .unwrap()
            .iter()
            .filter(|x| x["states"] == serde_json::json!(["selected"]))
            .count(),
        1
    );
    assert!(text.contains("w3 beside w4, 50 per cent"), "{text}");
}
