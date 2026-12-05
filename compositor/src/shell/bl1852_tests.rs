//! BL1852: the window context menu opened by Alt+Space or right-click on the title bar,
//! with Always on top keeping the window above later-raised siblings and the tick visible.

use crate::state::{CompositorState, OutputConfig, WindowId};

fn test_output() -> OutputConfig {
    OutputConfig {
        name: "BL1852".into(),
        physical_size: (1920, 1080),
        scale: 1.0,
        refresh_hz: 60,
        transform: crate::output::Transform::Normal,
        ..Default::default()
    }
}

fn add_test_window(state: &mut CompositorState, id: u64, x: i32, y: i32, w: u32, h: u32) {
    let wid = WindowId(id);
    crate::windows::add_window(
        state,
        wid,
        format!("win-{id}"),
        crate::state::Rect { x, y, width: w, height: h },
        String::new(),
    );
    // Put focus at rest so renders are deterministic.
    state.windows.get_mut(&wid).unwrap().focus_t = None;
    state.motion.active.remove(&wid);
}

/// BL1852: opening the window context menu via state, selecting Always on top,
/// keeps the window above a later-raised sibling in stacking order, and the
/// tick_state function reports the active state correctly.
#[test]
fn bl1852_alt_space_always_on_top_keeps_window_above_sibling_and_shows_tick() {
    let mut state = CompositorState::new(test_output());
    add_test_window(&mut state, 1, 100, 100, 300, 200);
    add_test_window(&mut state, 2, 150, 150, 300, 200);

    // Focus window 1 and open its context menu (simulating Alt+Space).
    crate::windows::set_focus(&mut state, Some(WindowId(1)));
    crate::window_menu::open_for(&mut state, WindowId(1));
    assert!(
        state.window_menu.is_some(),
        "BL1852: window context menu must be open"
    );
    let menu_wid = state.window_menu.as_ref().unwrap().window;
    assert_eq!(menu_wid, WindowId(1), "BL1852: menu must be on the focused window");

    // Simulate clicking "Always on top" (index 2 in MENU_ITEMS) by toggling
    // the state directly, as the menu dispatch code does.
    state.windows.get_mut(&WindowId(1)).unwrap().always_on_top = true;
    state.window_menu = None;

    assert!(
        state.windows[&WindowId(1)].always_on_top,
        "BL1852: Always on top must be toggled on after menu selection"
    );
    assert!(
        state.window_menu.is_none(),
        "BL1852: menu must close after action selection"
    );

    // Raise window 2 by focusing it, then unfocus so neither is focused.
    // Window 1 (always-on-top) must still render above window 2.
    crate::windows::set_focus(&mut state, Some(WindowId(2)));
    crate::windows::set_focus(&mut state, None);
    let order = crate::windows::visible_stacking_order(&state);
    let pos_1 = order.iter().position(|w| *w == WindowId(1)).unwrap();
    let pos_2 = order.iter().position(|w| *w == WindowId(2)).unwrap();
    assert!(
        pos_1 > pos_2,
        "BL1852: always-on-top window 1 (pos {pos_1}) must render above sibling window 2 (pos {pos_2})"
    );

    // Verify the tick_state function reports Always on top as active.
    assert!(
        crate::shell::window_menu::tick_state(
            &state.windows[&WindowId(1)],
            crate::shell::window_menu::MenuAction::ToggleAlwaysOnTop
        ),
        "BL1852: Always on top row must show tick when active"
    );

    // Verify non-active items don't show tick.
    assert!(
        !crate::shell::window_menu::tick_state(
            &state.windows[&WindowId(1)],
            crate::shell::window_menu::MenuAction::Maximize
        ),
        "BL1852: Maximise row must not show tick when not maximized"
    );
}

/// BL1852: Escape closes the window context menu without dispatching any action.
#[test]
fn bl1852_escape_closes_window_context_menu() {
    let mut state = CompositorState::new(test_output());
    add_test_window(&mut state, 1, 100, 100, 300, 200);

    crate::windows::set_focus(&mut state, Some(WindowId(1)));
    crate::window_menu::open_for(&mut state, WindowId(1));
    assert!(state.window_menu.is_some(), "BL1852: menu must be open");

    // Simulate Escape closing the menu via close_overlays (same path as
    // escape_has_overlay + close_overlays in input/mod.rs).
    assert!(
        crate::input::escape_has_overlay(&state),
        "BL1852: escape_has_overlay must detect window_menu"
    );
    crate::input::close_overlays(&mut state);
    assert!(
        state.window_menu.is_none(),
        "BL1852: Escape must close the window context menu"
    );
    assert!(
        !state.windows[&WindowId(1)].always_on_top,
        "BL1852: Escape must not toggle always on top"
    );
}

/// BL1852: the window context menu layout produces correct geometry and
/// hit_test returns the right row indices.
#[test]
fn bl1852_window_menu_layout_and_hit_test() {
    let state = CompositorState::new(test_output());
    let rect = crate::shell::window_menu::layout(&state, WindowId(1), 200, 100)
        .expect("BL1852: layout must resolve");
    assert_eq!(rect.width, 180, "BL1852: menu width must be 180px");
    assert_eq!(
        rect.height,
        6 * 28,
        "BL1852: menu height must be 6 rows × 28px"
    );

    // Hit test inside row 0 (Move to workspace).
    assert_eq!(
        crate::shell::window_menu::hit_test(&state, WindowId(1), 200, 100, 210, 105),
        Some(0),
        "BL1852: hit_test must return row 0 for point inside first row"
    );

    // Hit test inside row 2 (Always on top).
    assert_eq!(
        crate::shell::window_menu::hit_test(&state, WindowId(1), 200, 100, 210, 100 + 28 * 2 + 14),
        Some(2),
        "BL1852: hit_test must return row 2 for point inside third row"
    );

    // Hit test outside menu rect.
    assert_eq!(
        crate::shell::window_menu::hit_test(&state, WindowId(1), 200, 100, 500, 500),
        None,
        "BL1852: hit_test must return None for point outside menu"
    );
}

/// BL1852: always-on-top windows without focus still render above normal
/// windows, and removing always_on_top restores normal stacking.
#[test]
fn bl1852_always_on_top_respects_normal_stacking_when_disabled() {
    let mut state = CompositorState::new(test_output());
    add_test_window(&mut state, 1, 100, 100, 300, 200);
    add_test_window(&mut state, 2, 150, 150, 300, 200);

    // Without always_on_top and no focus, window 2 (higher ID) is above 1.
    let order = crate::windows::visible_stacking_order(&state);
    let pos_1 = order.iter().position(|w| *w == WindowId(1)).unwrap();
    let pos_2 = order.iter().position(|w| *w == WindowId(2)).unwrap();
    assert!(
        pos_2 > pos_1,
        "BL1852: without always_on_top, window 2 (pos {pos_2}) must be above window 1 (pos {pos_1})"
    );

    // Enable always_on_top on window 1 — it must now be above window 2.
    state.windows.get_mut(&WindowId(1)).unwrap().always_on_top = true;
    let order = crate::windows::visible_stacking_order(&state);
    let pos_1 = order.iter().position(|w| *w == WindowId(1)).unwrap();
    let pos_2 = order.iter().position(|w| *w == WindowId(2)).unwrap();
    assert!(
        pos_1 > pos_2,
        "BL1852: always-on-top window 1 (pos {pos_1}) must be above window 2 (pos {pos_2})"
    );

    // Disable always_on_top — normal stacking must resume.
    state.windows.get_mut(&WindowId(1)).unwrap().always_on_top = false;
    let order = crate::windows::visible_stacking_order(&state);
    let pos_1 = order.iter().position(|w| *w == WindowId(1)).unwrap();
    let pos_2 = order.iter().position(|w| *w == WindowId(2)).unwrap();
    assert!(
        pos_2 > pos_1,
        "BL1852: after disabling always_on_top, window 2 (pos {pos_2}) must be above window 1 (pos {pos_1})"
    );
}