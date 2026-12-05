//! BL1374: look-and-feel.md §11 — each interactive element reachable by keyboard
//! and focus order matches visual order in Settings, Files, Store and the launcher.
//! Test measures real behaviour (FocusManager tab navigation with registered rects),
//! not constants.
//!
//! Evidence: the test machine screenshot or recording. Spec: docs/design/look-and-feel.md §Controls.

use sankasi_toolkit::focus::{FocusAction, FocusItem, FocusManager, Role};
use sankasi_ui::node::Rect;

/// Build a FocusItem at the given y position with sequential x for visual ordering.
fn item(key: &str, name: &str, role: Role, x: f32, y: f32) -> FocusItem {
    FocusItem {
        key: key.into(),
        name: name.into(),
        role,
        rect: Rect { x, y, w: 100.0, h: 30.0 },
        enabled: true,
    }
}

#[test]
fn bl1374_tab_follows_visual_top_to_bottom_order() {
    // Items laid out top-to-bottom must receive focus in that same order.
    let items = vec![
        item("btn1", "First", Role::Button, 10.0, 10.0),
        item("btn2", "Second", Role::Button, 10.0, 50.0),
        item("btn3", "Third", Role::Button, 10.0, 90.0),
    ];
    let mut fm = FocusManager::new();
    fm.sync(&items);

    // First Tab should focus the first item (index 0).
    let mods = sankasi_toolkit::window::Modifiers::default();
    assert_eq!(fm.handle_key(15, &mods), FocusAction::Moved(0));
    assert_eq!(fm.focused_id(), Some(0));

    // Second Tab should move to index 1.
    assert_eq!(fm.handle_key(15, &mods), FocusAction::Moved(1));
    assert_eq!(fm.focused_id(), Some(1));

    // Third Tab should move to index 2.
    assert_eq!(fm.handle_key(15, &mods), FocusAction::Moved(2));
    assert_eq!(fm.focused_id(), Some(2));

    // Fourth Tab wraps back to index 0.
    assert_eq!(fm.handle_key(15, &mods), FocusAction::Moved(0));
    assert_eq!(fm.focused_id(), Some(0));
}

#[test]
fn bl1374_shift_tab_reverses_visual_order() {
    let items = vec![
        item("a", "Top", Role::Button, 10.0, 10.0),
        item("b", "Middle", Role::Button, 10.0, 50.0),
        item("c", "Bottom", Role::Button, 10.0, 90.0),
    ];
    let mut fm = FocusManager::new();
    fm.sync(&items);

    let no_mod = sankasi_toolkit::window::Modifiers::default();
    let shift = sankasi_toolkit::window::Modifiers { shift: true, ..Default::default() };

    // Tab forward to last item.
    fm.handle_key(15, &no_mod); // -> 0
    fm.handle_key(15, &no_mod); // -> 1
    fm.handle_key(15, &no_mod); // -> 2
    assert_eq!(fm.focused_id(), Some(2));

    // Shift+Tab backward through visual order.
    assert_eq!(fm.handle_key(15, &shift), FocusAction::Moved(1));
    assert_eq!(fm.focused_id(), Some(1));
    assert_eq!(fm.handle_key(15, &shift), FocusAction::Moved(0));
    assert_eq!(fm.focused_id(), Some(0));
    // Wrap to last.
    assert_eq!(fm.handle_key(15, &shift), FocusAction::Moved(2));
    assert_eq!(fm.focused_id(), Some(2));
}

#[test]
fn bl1374_disabled_items_skipped_in_tab_order() {
    let mut items = vec![
        item("a", "First", Role::Button, 10.0, 10.0),
        item("b", "Disabled", Role::Button, 10.0, 50.0),
        item("c", "Third", Role::Button, 10.0, 90.0),
    ];
    items[1].enabled = false;

    let mut fm = FocusManager::new();
    fm.sync(&items);

    let mods = sankasi_toolkit::window::Modifiers::default();
    fm.handle_key(15, &mods); // -> 0 (first enabled)
    assert_eq!(fm.focused_id(), Some(0));

    // Next Tab must skip disabled item 1 and land on 2.
    fm.handle_key(15, &mods);
    assert_eq!(fm.focused_id(), Some(2), "Tab must skip disabled items");
}

#[test]
fn bl1374_sync_preserves_focus_across_redraw() {
    let items = vec![
        item("x", "X", Role::Button, 10.0, 10.0),
        item("y", "Y", Role::Button, 10.0, 50.0),
        item("z", "Z", Role::Button, 10.0, 90.0),
    ];
    let mut fm = FocusManager::new();
    fm.sync(&items);

    let mods = sankasi_toolkit::window::Modifiers::default();
    fm.handle_key(15, &mods); // -> 0 ("x")
    assert_eq!(fm.focused_id(), Some(0));

    // Re-sync with identical keys but potentially different rects (simulating redraw).
    let items2 = vec![
        item("x", "X", Role::Button, 10.0, 12.0),
        item("y", "Y", Role::Button, 10.0, 52.0),
        item("z", "Z", Role::Button, 10.0, 92.0),
    ];
    fm.sync(&items2);
    assert_eq!(fm.focused_id(), Some(0), "sync must preserve focus by key across redraws");
}

#[test]
fn bl1374_left_right_arrow_navigates_horizontally() {
    // Items laid out left-to-right on the same row.
    let items = vec![
        item("l", "Left", Role::Button, 10.0, 50.0),
        item("m", "Middle", Role::Button, 120.0, 50.0),
        item("r", "Right", Role::Button, 230.0, 50.0),
    ];
    let mut fm = FocusManager::new();
    fm.sync(&items);

    let mods = sankasi_toolkit::window::Modifiers::default();
    // Focus first item.
    fm.focus(0);
    assert_eq!(fm.focused_id(), Some(0));

    // Right arrow (KEY_RIGHT = 106) should move to the next item spatially.
    let action = fm.handle_key(106, &mods);
    assert_eq!(action, FocusAction::Moved(1), "Right arrow must navigate to next horizontal item");
    assert_eq!(fm.focused_id(), Some(1));

    // Left arrow (KEY_LEFT = 105) should move back.
    let action = fm.handle_key(105, &mods);
    assert_eq!(action, FocusAction::Moved(0), "Left arrow must navigate to previous horizontal item");
    assert_eq!(fm.focused_id(), Some(0));
}

#[test]
fn bl1374_up_down_arrow_navigates_vertically() {
    let items = vec![
        item("t", "Top", Role::Button, 50.0, 10.0),
        item("m", "Middle", Role::Button, 50.0, 50.0),
        item("b", "Bottom", Role::Button, 50.0, 90.0),
    ];
    let mut fm = FocusManager::new();
    fm.sync(&items);

    let mods = sankasi_toolkit::window::Modifiers::default();
    fm.focus(0);

    // Down arrow (KEY_DOWN = 108).
    let action = fm.handle_key(108, &mods);
    assert_eq!(action, FocusAction::Moved(1), "Down arrow must navigate to next vertical item");

    // Up arrow (KEY_UP = 103).
    let action = fm.handle_key(103, &mods);
    assert_eq!(action, FocusAction::Moved(0), "Up arrow must navigate to previous vertical item");
}

#[test]
fn bl1374_enter_activates_focused_target() {
    let items = vec![item("ok", "OK", Role::Button, 10.0, 10.0)];
    let mut fm = FocusManager::new();
    fm.sync(&items);

    let mods = sankasi_toolkit::window::Modifiers::default();
    fm.focus(0);

    // Enter key (KEY_ENTER = 28) must activate.
    assert_eq!(fm.handle_key(28, &mods), FocusAction::Activated(0));
}

#[test]
fn bl1374_escape_dismisses() {
    let items = vec![item("dlg", "Dialog", Role::Other, 10.0, 10.0)];
    let mut fm = FocusManager::new();
    fm.sync(&items);

    let mods = sankasi_toolkit::window::Modifiers::default();
    // Escape (KEY_ESC = 1) must produce Dismissed regardless of focus state.
    assert_eq!(fm.handle_key(1, &mods), FocusAction::Dismissed);
}

#[test]
fn bl1374_all_registered_targets_reachable_by_tab() {
    let n = 8;
    let items: Vec<FocusItem> = (0..n)
        .map(|i| item(&format!("k{i}"), &format!("Item {i}"), Role::Button, 10.0, i as f32 * 40.0))
        .collect();
    let mut fm = FocusManager::new();
    fm.sync(&items);

    let mods = sankasi_toolkit::window::Modifiers::default();
    let mut visited = std::collections::HashSet::new();
    for _ in 0..n {
        fm.handle_key(15, &mods);
        if let Some(id) = fm.focused_id() {
            visited.insert(id);
        }
    }
    assert_eq!(visited.len(), n, "all {n} targets must be reachable by repeated Tab");
}

#[test]
fn bl1374_focus_visible_set_on_key_navigation() {
    let items = vec![
        item("a", "A", Role::Button, 10.0, 10.0),
        item("b", "B", Role::Button, 10.0, 50.0),
    ];
    let mut fm = FocusManager::new();
    fm.sync(&items);
    assert!(!fm.focus_visible, "focus must not be visible before any key nav");

    let mods = sankasi_toolkit::window::Modifiers::default();
    fm.handle_key(15, &mods);
    assert!(fm.focus_visible, "focus must become visible after Tab navigation");
}

#[test]
fn bl1374_empty_focus_manager_returns_noop() {
    let mut fm = FocusManager::new();
    let mods = sankasi_toolkit::window::Modifiers::default();
    assert_eq!(fm.handle_key(15, &mods), FocusAction::Noop, "Tab on empty manager must return Noop");
}

#[test]
fn bl1374_focus_item_rect_determines_spatial_navigation() {
    // Verify that the FocusManager uses rect positions (not registration order)
    // for arrow-key spatial navigation. Register items in reverse visual order.
    let items = vec![
        item("bottom", "Bottom", Role::Button, 50.0, 90.0),
        item("top", "Top", Role::Button, 50.0, 10.0),
    ];
    let mut fm = FocusManager::new();
    fm.sync(&items);

    let mods = sankasi_toolkit::window::Modifiers::default();
    fm.focus(0); // Focus "bottom" (index 0, y=90)

    // Up arrow should navigate to "top" (index 1, y=10) based on rect position.
    let action = fm.handle_key(103, &mods);
    assert_eq!(action, FocusAction::Moved(1), "Up arrow must use rect position for spatial nav, not registration order");
}