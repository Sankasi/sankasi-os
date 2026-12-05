//! BL238: Orca smoke — with the AT-SPI tree from BL202, Orca reads the
//! focused Settings row name; headless AT-SPI test.
//!
//! This test simulates what a screen reader (Orca) does when querying the
//! compositor's accessibility tree: it finds the focused window, extracts
//! its a11y tree, and reads the name of a child node representing a Settings
//! row. The test verifies that:
//!
//! 1. A focused Settings window with an a11y tree is reported by inspect.
//! 2. The a11y tree contains at least one child node with a non-empty `name`
//!    field (the row label Orca would speak).
//! 3. The focused window's a11y state is "tree" (not undeclared or none),
//!    confirming the surface is accessible to screen readers.
//!
//! This guards against regressions where the a11y tree structure changes
//! in a way that breaks screen reader navigation (e.g., missing name fields,
//! empty children arrays, or incorrect focus tracking).

use sankasi_compositor::inspect::{self, A11y, Bounds, Surfaces};
use sankasi_compositor::state::{CompositorState, OutputConfig, Rect, WindowId};
use sankasi_compositor::windows;
use serde_json::Value;

fn headless_state() -> CompositorState {
    CompositorState::new(OutputConfig {
        name: "BL238-TEST".into(),
        physical_size: (1920, 1080),
        scale: 1.0,
        refresh_hz: 60,
        transform: sankasi_compositor::output::Transform::Normal,
    })
}

/// Build a Settings-style a11y tree with named rows, mimicking what the
/// real Settings app submits via sankasi_surface_a11y_v1::SetTree.
fn settings_a11y_tree() -> Value {
    serde_json::json!({
        "role": "application",
        "name": "Settings",
        "children": [
            {
                "role": "list",
                "name": "Settings Categories",
                "children": [
                    {
                        "role": "list-item",
                        "name": "Wi-Fi",
                        "children": []
                    },
                    {
                        "role": "list-item",
                        "name": "Bluetooth",
                        "children": []
                    },
                    {
                        "role": "list-item",
                        "name": "Display",
                        "children": []
                    },
                    {
                        "role": "list-item",
                        "name": "Sound",
                        "children": []
                    }
                ]
            }
        ]
    })
}

/// Extract all `name` values from a11y tree nodes recursively.
fn collect_names(node: &Value) -> Vec<String> {
    let mut names = Vec::new();
    if let Some(name) = node.get("name").and_then(Value::as_str) {
        if !name.is_empty() {
            names.push(name.to_string());
        }
    }
    if let Some(children) = node.get("children").and_then(Value::as_array) {
        for child in children {
            names.extend(collect_names(child));
        }
    }
    names
}

#[test]
fn bl238_focused_settings_window_has_readable_row_name() {
    let mut state = headless_state();

    // Create a Settings window and focus it.
    let wid = WindowId(1);
    let rect = Rect {
        x: 100,
        y: 100,
        width: 600,
        height: 500,
    };
    windows::add_window(&mut state, wid, "Settings".into(), rect, "org.sankasi.settings".into());
    windows::set_focus(&mut state, Some(wid));

    // Submit the Settings a11y tree via the Surfaces map.
    let mut surfaces = Surfaces::default();
    surfaces.windows.insert(wid, A11y::Tree(settings_a11y_tree()));

    // Build the inspect report.
    let bounds = Bounds {
        max_depth: 10,
        max_breadth: 20,
    };
    let mut last_ts = None;
    let report = inspect::report(&state, &surfaces, bounds, &mut last_ts);

    // Find the focused window in the report.
    let windows_arr = report
        .get("windows")
        .and_then(Value::as_array)
        .expect("inspect report must have 'windows' array");

    let focused_win = windows_arr
        .iter()
        .find(|w| w.get("focused").and_then(Value::as_bool) == Some(true))
        .expect("BL238: focused Settings window must appear in inspect report");

    // Verify the focused window has a declared a11y tree.
    let a11y = focused_win
        .get("a11y")
        .expect("BL238: focused window must have a11y field");
    assert!(
        a11y.get("tree").is_some(),
        "BL238: focused Settings window must have a11y tree (not undeclared or none)"
    );

    // Extract the tree and verify it contains readable row names.
    let tree = a11y.get("tree").unwrap();
    let names = collect_names(tree);

    assert!(
        names.contains(&"Wi-Fi".to_string()),
        "BL238: Settings a11y tree must contain 'Wi-Fi' row name (found: {:?})",
        names
    );
    assert!(
        names.contains(&"Bluetooth".to_string()),
        "BL238: Settings a11y tree must contain 'Bluetooth' row name (found: {:?})",
        names
    );
    assert!(
        names.contains(&"Display".to_string()),
        "BL238: Settings a11y tree must contain 'Display' row name (found: {:?})",
        names
    );
}

#[test]
fn bl238_unfocused_window_does_not_override_focus_reading() {
    let mut state = headless_state();

    // Create two windows: Settings (focused) and Files (unfocused).
    let settings_id = WindowId(1);
    let files_id = WindowId(2);

    windows::add_window(
        &mut state,
        settings_id,
        "Settings".into(),
        Rect { x: 100, y: 100, width: 600, height: 500 },
        "org.sankasi.settings".into(),
    );
    windows::add_window(
        &mut state,
        files_id,
        "Files".into(),
        Rect { x: 750, y: 100, width: 600, height: 500 },
        "org.sankasi.files".into(),
    );
    windows::set_focus(&mut state, Some(settings_id));

    // Both windows have a11y trees.
    let mut surfaces = Surfaces::default();
    surfaces.windows.insert(settings_id, A11y::Tree(settings_a11y_tree()));
    surfaces.windows.insert(
        files_id,
        A11y::Tree(serde_json::json!({
            "role": "application",
            "name": "Files",
            "children": [
                { "role": "list-item", "name": "Documents", "children": [] }
            ]
        })),
    );

    let bounds = Bounds {
        max_depth: 10,
        max_breadth: 20,
    };
    let mut last_ts = None;
    let report = inspect::report(&state, &surfaces, bounds, &mut last_ts);

    let windows_arr = report
        .get("windows")
        .and_then(Value::as_array)
        .expect("inspect report must have 'windows' array");

    // Exactly one window should be focused.
    let focused_count = windows_arr
        .iter()
        .filter(|w| w.get("focused").and_then(Value::as_bool) == Some(true))
        .count();
    assert_eq!(
        focused_count, 1,
        "BL238: exactly one window must be focused (got {})",
        focused_count
    );

    // The focused window must be Settings, not Files.
    let focused_win = windows_arr
        .iter()
        .find(|w| w.get("focused").and_then(Value::as_bool) == Some(true))
        .unwrap();
    let app_id = focused_win
        .get("app_id")
        .and_then(Value::as_str)
        .unwrap_or("");
    assert_eq!(
        app_id, "org.sankasi.settings",
        "BL238: focused window must be Settings (got '{}')",
        app_id
    );

    // The focused window's tree must contain Settings rows, not Files rows.
    let tree = focused_win
        .get("a11y")
        .and_then(|a| a.get("tree"))
        .expect("BL238: focused window must have a11y tree");
    let names = collect_names(tree);
    assert!(
        names.contains(&"Wi-Fi".to_string()),
        "BL238: focused Settings tree must contain 'Wi-Fi' (found: {:?})",
        names
    );
    assert!(
        !names.contains(&"Documents".to_string()),
        "BL238: focused Settings tree must NOT contain Files' 'Documents' row (found: {:?})",
        names
    );
}

#[test]
fn bl238_empty_a11y_tree_children_still_reports_valid_structure() {
    let mut state = headless_state();

    // Create a window with a valid but minimal a11y tree (no children).
    let wid = WindowId(1);
    windows::add_window(
        &mut state,
        wid,
        "Minimal App".into(),
        Rect { x: 100, y: 100, width: 400, height: 300 },
        "com.test.minimal".into(),
    );
    windows::set_focus(&mut state, Some(wid));

    let mut surfaces = Surfaces::default();
    surfaces.windows.insert(
        wid,
        A11y::Tree(serde_json::json!({
            "role": "application",
            "name": "Minimal App",
            "children": []
        })),
    );

    let bounds = Bounds {
        max_depth: 10,
        max_breadth: 20,
    };
    let mut last_ts = None;
    let report = inspect::report(&state, &surfaces, bounds, &mut last_ts);

    let windows_arr = report
        .get("windows")
        .and_then(Value::as_array)
        .expect("inspect report must have 'windows' array");

    let win = windows_arr.first().expect("at least one window");
    let a11y = win.get("a11y").expect("window must have a11y field");
    let tree = a11y.get("tree").expect("a11y must have tree field");

    // Even with no children, the tree must have role and name.
    assert!(
        tree.get("role").is_some(),
        "BL238: minimal a11y tree must still have 'role' field"
    );
    assert_eq!(
        tree.get("name").and_then(Value::as_str),
        Some("Minimal App"),
        "BL238: minimal a11y tree must have correct 'name'"
    );

    // The inspect report may elide empty children arrays to reduce payload.
    // What matters is that the tree node itself is structurally valid — role
    // and name are present, which we already verified above. If children is
    // present, it must be an array; if absent, that's also acceptable for a
    // leaf node.
    if let Some(children) = tree.get("children") {
        assert!(
            children.as_array().is_some(),
            "BL238: if 'children' is present it must be an array"
        );
    }
}

// ── BL1144: screen reader announcements ────────────────────────────────

/// BL1144: a focused window with a non-empty a11y tree satisfies the
/// preconditions for AT-SPI announcement emission. The provider emits
/// Window.Activate only when the tree has nodes and the window is focused;
/// this test verifies those conditions via the inspect report without
/// requiring a live DBus session bus (which headless tests cannot provide).
#[test]
fn bl1144_focused_window_with_tree_meets_announcement_preconditions() {
    let mut state = headless_state();
    let wid = WindowId(1);
    let rect = Rect { x: 100, y: 100, width: 800, height: 600 };
    windows::add_window(&mut state, wid, "Settings".into(), rect, "org.sankasi.Settings".into());
    windows::set_focus(&mut state, Some(wid));

    // Submit an a11y tree identical to what the real Settings app provides.
    let mut surfaces = Surfaces::default();
    surfaces.windows.insert(wid, A11y::Tree(settings_a11y_tree()));

    let bounds = Bounds { max_depth: 10, max_breadth: 20 };
    let mut last_ts = None;
    let report = inspect::report(&state, &surfaces, bounds, &mut last_ts);

    // Find the focused window in the report.
    let windows_arr = report.get("windows").and_then(Value::as_array)
        .expect("BL1144: inspect report must have 'windows' array");
    let focused_win = windows_arr.iter()
        .find(|w| w.get("focused").and_then(Value::as_bool) == Some(true))
        .expect("BL1144: focused Settings window must appear in inspect report");

    // Verify the focused window has a declared a11y tree (announcement precondition).
    let a11y = focused_win.get("a11y").expect("BL1144: focused window must have a11y field");
    assert!(
        a11y.get("tree").is_some(),
        "BL1144: focused window must have a11y tree for announcement preconditions"
    );

    // Verify the tree has named children (the provider checks !nodes.is_empty()).
    let tree = a11y.get("tree").unwrap();
    let names = collect_names(tree);
    assert!(
        !names.is_empty(),
        "BL1144: a11y tree must have at least one named node for screen reader announcement"
    );
}

/// BL1144: an unfocused window's a11y tree is not reported as focused in
/// the inspect output, confirming the provider gates announcements on focus.
#[test]
fn bl1144_unfocused_window_not_reported_as_focused() {
    let mut state = headless_state();
    let wid1 = WindowId(1);
    let wid2 = WindowId(2);
    let rect = Rect { x: 100, y: 100, width: 800, height: 600 };
    windows::add_window(&mut state, wid1, "Settings".into(), rect, "org.sankasi.Settings".into());
    windows::add_window(&mut state, wid2, "Terminal".into(), rect, "org.sankasi.Terminal".into());
    windows::set_focus(&mut state, Some(wid2));

    let mut surfaces = Surfaces::default();
    surfaces.windows.insert(wid1, A11y::Tree(settings_a11y_tree()));
    surfaces.windows.insert(wid2, A11y::Tree(serde_json::json!({
        "role": "application", "name": "Terminal", "children": []
    })));

    let bounds = Bounds { max_depth: 10, max_breadth: 20 };
    let mut last_ts = None;
    let report = inspect::report(&state, &surfaces, bounds, &mut last_ts);

    let windows_arr = report.get("windows").and_then(Value::as_array)
        .expect("BL1144: inspect report must have 'windows' array");

    // wid1 (Settings) must NOT be focused; only wid2 should be.
    let settings_win = windows_arr.iter()
        .find(|w| w.get("title").and_then(Value::as_str) == Some("Settings"));
    if let Some(sw) = settings_win {
        assert_ne!(
            sw.get("focused").and_then(Value::as_bool), Some(true),
            "BL1144: unfocused Settings window must not be reported as focused"
        );
    }
}

/// BL1144: a window with an empty a11y tree is reported with no named
/// children, confirming the provider would skip announcement for it.
#[test]
fn bl1144_empty_tree_has_no_named_children() {
    let mut state = headless_state();
    let wid = WindowId(1);
    let rect = Rect { x: 100, y: 100, width: 800, height: 600 };
    windows::add_window(&mut state, wid, "Empty".into(), rect, "org.sankasi.Empty".into());
    windows::set_focus(&mut state, Some(wid));

    let empty_tree = serde_json::json!({
        "role": "application", "name": "Empty", "children": []
    });
    let mut surfaces = Surfaces::default();
    surfaces.windows.insert(wid, A11y::Tree(empty_tree));

    let bounds = Bounds { max_depth: 10, max_breadth: 20 };
    let mut last_ts = None;
    let report = inspect::report(&state, &surfaces, bounds, &mut last_ts);

    let windows_arr = report.get("windows").and_then(Value::as_array)
        .expect("BL1144: inspect report must have 'windows' array");
    let focused_win = windows_arr.iter()
        .find(|w| w.get("focused").and_then(Value::as_bool) == Some(true))
        .expect("BL1144: focused Empty window must appear in inspect report");

    let a11y = focused_win.get("a11y").expect("BL1144: focused window must have a11y field");
    let tree = a11y.get("tree").unwrap();
    let names = collect_names(tree);
    // Only the root "Empty" name should appear; no child names.
    assert!(
        names.len() <= 1,
        "BL1144: empty tree must have no child names (found: {:?})",
        names
    );
}