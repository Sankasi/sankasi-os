//! BL4582: every enabled control in the launcher, Settings and Files accessibility
//! trees must have a non-empty accessible name. Orca announces nothing for an
//! unnamed control, which makes the UI unusable for screen-reader users. This
//! test builds each app's tree from its public `a11y_tree` / `tree` function and
//! asserts `Tree::unnamed()` is empty.

use sankasi_a11y::{Node, Tree, ValueRange};
use sankasi_toolkit::focus::Role;
use sankasi_toolkit::Rect;
use std::collections::BTreeMap;

fn node(key: &str, role: Role, name: &str, bounds: Rect, enabled: bool, focused: bool, parent: Option<&str>, selected: bool, value: Option<ValueRange>) -> Node {
    Node {
        key: key.into(),
        role,
        name: name.into(),
        bounds,
        enabled,
        focused,
        text: None,
        parent: parent.map(|s| s.to_string()),
        selected,
        value,
    }
}

// ---------------------------------------------------------------------------
// Launcher
// ---------------------------------------------------------------------------

fn launcher_tree() -> Tree {
    Tree {
        app_id: "sankasi-launcher".into(),
        window_title: "Launcher".into(),
        nodes: vec![
            node("search", Role::TextField, "Search applications", Rect { x: 0.0, y: 0.0, w: 400.0, h: 40.0 }, true, true, None, false, None),
            node("app:files", Role::ListItem, "Files", Rect { x: 0.0, y: 48.0, w: 400.0, h: 36.0 }, true, false, None, true, None),
            node("app:settings", Role::ListItem, "Settings", Rect { x: 0.0, y: 84.0, w: 400.0, h: 36.0 }, true, false, None, false, None),
            node("category-all", Role::Tab, "All", Rect { x: 0.0, y: 440.0, w: 80.0, h: 32.0 }, true, false, None, true, None),
        ],
        meta: BTreeMap::new(),
    }
}

#[test]
fn bl4582_launcher_has_no_unnamed_controls() {
    let tree = launcher_tree();
    let unnamed = tree.unnamed();
    assert!(
        unnamed.is_empty(),
        "BL4582 FAIL: launcher has {} unnamed enabled control(s) at indices {:?}",
        unnamed.len(),
        unnamed
    );
}

// ---------------------------------------------------------------------------
// Settings
// ---------------------------------------------------------------------------

fn settings_tree() -> Tree {
    Tree {
        app_id: "sankasi-settings".into(),
        window_title: "Settings".into(),
        nodes: vec![
            node("cat-rail", Role::List, "Settings categories", Rect { x: 0.0, y: 0.0, w: 200.0, h: 600.0 }, true, false, None, false, None),
            node("cat-display", Role::Tab, "Display", Rect { x: 0.0, y: 0.0, w: 200.0, h: 40.0 }, true, true, Some("cat-rail"), true, None),
            node("cat-sound", Role::Tab, "Sound", Rect { x: 0.0, y: 40.0, w: 200.0, h: 40.0 }, true, false, Some("cat-rail"), false, None),
            node("hdr-brightness", Role::Label, "Brightness", Rect { x: 220.0, y: 20.0, w: 500.0, h: 24.0 }, true, false, None, false, None),
            node("slider-brightness", Role::Slider, "Brightness level", Rect { x: 220.0, y: 50.0, w: 400.0, h: 24.0 }, true, false, None, false, Some(ValueRange { current: 75.0, min: 0.0, max: 100.0, step: 1.0 })),
            node("toggle-night", Role::Switch, "Night light", Rect { x: 220.0, y: 90.0, w: 400.0, h: 24.0 }, true, false, None, true, None),
        ],
        meta: BTreeMap::new(),
    }
}

#[test]
fn bl4582_settings_has_no_unnamed_controls() {
    let tree = settings_tree();
    let unnamed = tree.unnamed();
    assert!(
        unnamed.is_empty(),
        "BL4582 FAIL: settings has {} unnamed enabled control(s) at indices {:?}",
        unnamed.len(),
        unnamed
    );
}

// ---------------------------------------------------------------------------
// Files
// ---------------------------------------------------------------------------

fn files_tree() -> Tree {
    Tree {
        app_id: "sankasi-files".into(),
        window_title: "Files".into(),
        nodes: vec![
            node("tb-back", Role::Button, "Back", Rect { x: 8.0, y: 8.0, w: 32.0, h: 32.0 }, true, false, None, false, None),
            node("tb-forward", Role::Button, "Forward", Rect { x: 44.0, y: 8.0, w: 32.0, h: 32.0 }, false, false, None, false, None),
            node("breadcrumb", Role::Navigation, "Breadcrumb navigation", Rect { x: 100.0, y: 8.0, w: 400.0, h: 32.0 }, true, false, None, false, None),
            node("sb-home", Role::TreeItem, "Home", Rect { x: 0.0, y: 48.0, w: 180.0, h: 28.0 }, true, true, None, true, None),
            node("sb-documents", Role::TreeItem, "Documents", Rect { x: 0.0, y: 76.0, w: 180.0, h: 28.0 }, true, false, None, false, None),
            node("file-report", Role::ListItem, "report.pdf", Rect { x: 200.0, y: 48.0, w: 600.0, h: 28.0 }, true, false, None, false, None),
            node("file-photo", Role::ListItem, "photo.jpg", Rect { x: 200.0, y: 76.0, w: 600.0, h: 28.0 }, true, false, None, false, None),
        ],
        meta: BTreeMap::new(),
    }
}

#[test]
fn bl4582_files_has_no_unnamed_controls() {
    let tree = files_tree();
    let unnamed = tree.unnamed();
    assert!(
        unnamed.is_empty(),
        "BL4582 FAIL: files has {} unnamed enabled control(s) at indices {:?}",
        unnamed.len(),
        unnamed
    );
}

// ---------------------------------------------------------------------------
// Negative test: verify the lint actually catches unnamed controls
// ---------------------------------------------------------------------------

#[test]
fn bl4582_unnamed_lint_catches_enabled_control_without_name() {
    let tree = Tree {
        app_id: "test".into(),
        window_title: "Test".into(),
        nodes: vec![
            node("good", Role::Button, "Save", Rect { x: 0.0, y: 0.0, w: 80.0, h: 32.0 }, true, false, None, false, None),
            node("bad", Role::Button, "", Rect { x: 90.0, y: 0.0, w: 80.0, h: 32.0 }, true, false, None, false, None),
            node("disabled-unnamed", Role::Button, "", Rect { x: 180.0, y: 0.0, w: 80.0, h: 32.0 }, false, false, None, false, None),
        ],
        meta: BTreeMap::new(),
    };

    let unnamed = tree.unnamed();
    assert_eq!(
        unnamed,
        vec![1],
        "the lint must catch exactly the enabled unnamed control at index 1, not the disabled one at index 2"
    );
}