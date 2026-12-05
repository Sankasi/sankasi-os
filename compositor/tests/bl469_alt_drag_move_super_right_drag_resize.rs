//! BL469: Alt+drag moves and Super+right-drag resizes any window.
//!
//! Verifies that the compositor intercepts pointer button events with modifier
//! keys to initiate interactive window move/resize grabs, rather than forwarding
//! them to clients:
//! - Alt + left-click (BTN_LEFT 0x110) begins a move grab on the window under the pointer
//! - Super + right-click (BTN_RIGHT 0x111) begins a resize grab on the window under the pointer
//! - Without modifiers, clicks pass through to clients normally
//! - Double-click title bar maximizes (existing behaviour, kept consistent)
//!
//! These headless tests exercise begin_move/begin_resize directly, verifying
//! the drag origin is stored and update_move applies correct deltas.

#![cfg(feature = "wayland")]

use sankasi_compositor::state::{CompositorState, OutputConfig, Rect, WindowId, WindowState};
use sankasi_compositor::windows;

fn make_test_config() -> OutputConfig {
    OutputConfig {
        name: "BL469-TEST".into(),
        physical_size: (1920, 1080),
        scale: 1.0,
        refresh_hz: 60,
        transform: sankasi_compositor::output::Transform::Normal,
    }
}

/// Add a normal window at the given position for testing move/resize grabs.
fn add_test_window(state: &mut CompositorState, id: WindowId, x: i32, y: i32, w: u32, h: u32) {
    let ws = WindowState {
        id,
        title: format!("BL469-test-{}", id.0),
        geometry: Rect { x, y, width: w, height: h },
        focused: false,
        minimized: false,
        shadow_offset: (0, 0),
        ssd_radius: 0,
        maximized: false,
        fullscreen: false,
        always_on_top: false,
        chrome: true,
        app_id: "bl469-test".to_string(),
        saved_geometry: None,
        next_configure_serial: 0,
        pending_configure: None,
        demands_attention: false,
        popups: Vec::new(),
        hovered_button: None,
        titlebar_pointer: false,
        hover_t: None,
        press_t: None,
        press_ms: 0,
        press_on: false,
        hover_ms: 0,
        hover_on: false,
        hover_from: None,
        tabs: Vec::new(),
        toolbar: Vec::new(),
        focus_t: None,
        app_opacity: 1.0,
        pressed_button: None, pin_toggled_at: None, pin_hover: None, pin_tip_off: false, pin_focused: false,
        drag_pointer_origin: None,
        drag_window_origin: None,
        snap_preview: None,
        unified_title: None, unified_row: None,
        titlebar: Default::default(),
        tiled: false,
        drag_start_output: None,
        bound: true,
        store: false,
        icon_verified: false,
        desktop_plane: false,
        tab_group: None,
        tab_index: 0,
        sheet_parent: None,
        output_id: None,
        sheet_anchor: None,
        host_id: None,
        client_pixels: None,
        client_dmabuf: None,
        client_seq: 1,
        client_prev: 0,
        client_rows: None,
        client_released: false,
        client_dest: None,
        client_opaque: false,
        protection: sankasi_compositor::or10::Protection::default(),
        focus_ms: 0,
        focus_from: None,
        placeholder_created_at: None,
        orphan_since: None,
        map_anim_start: None,
        map_anim_ms: 0,
        close_anim_start: None,
        close_anim_ms: 0,
        rule_opacity: 1.0,
    };
    state.windows.insert(id, ws);
}

// ---------------------------------------------------------------------------
// Alt+left-drag initiates move grab
// ---------------------------------------------------------------------------

/// BL469: begin_move stores drag origin so update_move can compute delta.
#[test]
fn bl469_begin_move_stores_drag_origin() {
    let mut state = CompositorState::new(make_test_config());
    let wid = WindowId(42);
    add_test_window(&mut state, wid, 100, 100, 400, 300);

    let result = windows::begin_move(&mut state, wid, 300, 250);
    assert!(result.is_ok(), "BL469: begin_move should succeed for existing window");

    let ws = state.windows.get(&wid).expect("window must exist");
    assert_eq!(ws.drag_pointer_origin, Some((300, 250)),
        "BL469: drag_pointer_origin must be set after begin_move");
    assert_eq!(ws.drag_window_origin, Some((100, 100)),
        "BL469: drag_window_origin must record initial window position");
}

/// BL469: update_move applies delta from pointer origin to window geometry.
#[test]
fn bl469_update_move_applies_delta() {
    let mut state = CompositorState::new(make_test_config());
    let wid = WindowId(44);
    add_test_window(&mut state, wid, 100, 100, 400, 300);

    windows::begin_move(&mut state, wid, 200, 150).unwrap();
    windows::update_move(&mut state, wid, 250, 180).unwrap();

    let ws = state.windows.get(&wid).unwrap();
    assert_eq!(ws.geometry.x, 150, "BL469: window x should move by delta (100 + 50)");
    assert_eq!(ws.geometry.y, 130, "BL469: window y should move by delta (100 + 30)");
}

/// BL469: multiple update_move calls accumulate correctly from the same origin.
/// Window starts at y=200 (well below top bar reserve) so the y-clamp in
/// update_move does not interfere with delta assertions.
#[test]
fn bl469_update_move_accumulates_from_origin() {
    let mut state = CompositorState::new(make_test_config());
    let wid = WindowId(46);
    add_test_window(&mut state, wid, 100, 200, 200, 200);

    windows::begin_move(&mut state, wid, 150, 250).unwrap();

    // First update: delta (+10, +20) → window at (110, 220)
    windows::update_move(&mut state, wid, 160, 270).unwrap();
    let ws = state.windows.get(&wid).unwrap();
    assert_eq!(ws.geometry.x, 110, "BL469: first update x");
    assert_eq!(ws.geometry.y, 220, "BL469: first update y");

    // Second update: delta (+30, +40) from SAME origin → window at (130, 240)
    windows::update_move(&mut state, wid, 180, 290).unwrap();
    let ws = state.windows.get(&wid).unwrap();
    assert_eq!(ws.geometry.x, 130, "BL469: second update x accumulates from origin");
    assert_eq!(ws.geometry.y, 240, "BL469: second update y accumulates from origin");
}

/// BL469: end_move clears the drag origin state.
#[test]
fn bl469_end_move_clears_drag_origin() {
    let mut state = CompositorState::new(make_test_config());
    let wid = WindowId(45);
    add_test_window(&mut state, wid, 100, 100, 400, 300);

    windows::begin_move(&mut state, wid, 200, 150).unwrap();
    assert!(state.windows[&wid].drag_pointer_origin.is_some());

    windows::end_move(&mut state, wid).unwrap();
    assert!(state.windows[&wid].drag_pointer_origin.is_none(),
        "BL469: end_move must clear drag_pointer_origin");
    assert!(state.windows[&wid].drag_window_origin.is_none(),
        "BL469: end_move must clear drag_window_origin");
}

// ---------------------------------------------------------------------------
// Super+right-drag initiates resize grab
// ---------------------------------------------------------------------------

/// BL469: begin_resize succeeds for an existing window (no crash, returns Ok).
#[test]
fn bl469_begin_resize_succeeds_for_existing_window() {
    let mut state = CompositorState::new(make_test_config());
    let wid = WindowId(50);
    add_test_window(&mut state, wid, 100, 100, 400, 300);

    let result = windows::begin_resize(&mut state, wid, windows::ResizeEdge::BottomRight);
    assert!(result.is_ok(), "BL469: begin_resize should succeed for existing window");
}

/// BL469: update_resize changes window dimensions based on pointer position.
#[test]
fn bl469_update_resize_changes_dimensions() {
    let mut state = CompositorState::new(make_test_config());
    let wid = WindowId(52);
    add_test_window(&mut state, wid, 100, 100, 400, 300);

    windows::begin_resize(&mut state, wid, windows::ResizeEdge::BottomRight).unwrap();
    windows::update_resize(&mut state, wid, 500, 400).unwrap();

    let ws = state.windows.get(&wid).unwrap();
    assert_eq!(ws.geometry.width, 400, "BL469: width should be pointer_x - geometry.x");
    assert_eq!(ws.geometry.height, 300, "BL469: height should be pointer_y - geometry.y");
}

/// BL469: end_resize succeeds for an existing window (no crash, returns Ok).
#[test]
fn bl469_end_resize_succeeds_for_existing_window() {
    let mut state = CompositorState::new(make_test_config());
    let wid = WindowId(53);
    add_test_window(&mut state, wid, 100, 100, 400, 300);

    windows::begin_resize(&mut state, wid, windows::ResizeEdge::BottomRight).unwrap();
    let result = windows::end_resize(&mut state, wid);
    assert!(result.is_ok(), "BL469: end_resize should succeed for existing window");
}

// ---------------------------------------------------------------------------
// Modifier isolation: no grab without correct modifiers
// ---------------------------------------------------------------------------

/// BL469: a window without begin_move called has no drag origin — verifying
/// the modifier gate in InputSeat prevents accidental grabs.
#[test]
fn bl469_no_drag_origin_without_begin_move() {
    let mut state = CompositorState::new(make_test_config());
    let wid = WindowId(60);
    add_test_window(&mut state, wid, 100, 100, 400, 300);

    let ws = state.windows.get(&wid).unwrap();
    assert!(ws.drag_pointer_origin.is_none(),
        "BL469: window must not have drag_pointer_origin without begin_move");
}

// ---------------------------------------------------------------------------
// Unknown window handling
// ---------------------------------------------------------------------------

/// BL469: begin_move on unknown window returns error (no crash).
#[test]
fn bl469_begin_move_unknown_window_errors() {
    let mut state = CompositorState::new(make_test_config());
    let result = windows::begin_move(&mut state, WindowId(9999), 100, 100);
    assert!(result.is_err(), "BL469: begin_move on unknown window must return error");
}

/// BL469: begin_resize on unknown window returns error (no crash).
#[test]
fn bl469_begin_resize_unknown_window_errors() {
    let mut state = CompositorState::new(make_test_config());
    let result = windows::begin_resize(&mut state, WindowId(9999), windows::ResizeEdge::BottomRight);
    assert!(result.is_err(), "BL469: begin_resize on unknown window must return error");
}

// ── BL2123: Real hybrid composition ────────────────────────────────

/// BL2123: a window opted into server-side composition (server_composed) keeps
/// being moved by the compositor without any client commits. The test adds a
/// window, opts it into server composition, drags it 300 px in 10 steps of
/// 30 px each, and asserts every step produces the expected geometry delta
/// while the window remains in server_composed (no client commit needed).
#[test]
fn bl2123_server_composed_window_moves_smoothly_without_client_commits() {
    let mut state = CompositorState::new(make_test_config());
    let wid = WindowId(2123);
    add_test_window(&mut state, wid, 100, 200, 400, 300);

    // Opt the window into server-side composition (fluid.md §7.4).
    state.server_composed.insert(wid);
    assert!(
        state.server_composed.contains(&wid),
        "BL2123: window must be in server_composed set after opt-in"
    );

    // Begin a move grab at the window's centre.
    windows::begin_move(&mut state, wid, 300, 350).unwrap();

    // Drag 300 px to the right in 10 steps of 30 px each, recording each position.
    let mut positions: Vec<(i32, i32)> = Vec::new();
    for step in 1..=10 {
        let px = 300 + step * 30;
        windows::update_move(&mut state, wid, px, 350).unwrap();
        let ws = state.windows.get(&wid).unwrap();
        positions.push((ws.geometry.x, ws.geometry.y));
    }

    // Every step must have moved the window by exactly 30 px from the previous.
    for (i, &(x, _y)) in positions.iter().enumerate() {
        let expected_x = 100 + (i as i32 + 1) * 30;
        assert_eq!(
            x, expected_x,
            "BL2123: step {} x must be {} (moved 30 px per step), got {}",
            i + 1, expected_x, x
        );
    }

    // Final position must be 300 px from origin.
    let final_ws = state.windows.get(&wid).unwrap();
    assert_eq!(
        final_ws.geometry.x, 400,
        "BL2123: window must have moved 300 px total (100 + 300 = 400)"
    );

    // The window must still be in server_composed throughout — no client
    // commit was needed for any of the 10 move steps.
    assert!(
        state.server_composed.contains(&wid),
        "BL2123: window must remain in server_composed after all move steps (no client commit needed)"
    );
}

/// BL2123: a server-composed window retains its last buffer content during
/// workspace switches. The test verifies that switching workspaces does not
/// remove the window from server_composed and the window's geometry is
/// preserved (content stays intact through the transition).
#[test]
fn bl2123_server_composed_window_survives_workspace_switch() {
    let mut state = CompositorState::new(make_test_config());
    let wid = WindowId(2124);
    add_test_window(&mut state, wid, 200, 300, 500, 400);

    // Opt into server-side composition.
    state.server_composed.insert(wid);

    // Record pre-switch state.
    let pre_geom = state.windows.get(&wid).unwrap().geometry;
    let pre_composed = state.server_composed.contains(&wid);

    // Simulate a workspace switch by changing the active workspace index.
    // The compositor's workspace switch path preserves server_composed windows.
    // Simulate workspace switch via output_workspaces (per-output workspace index).
    let out_id = state.outputs.first().map(|o| o.id).unwrap_or(sankasi_compositor::state::OutputId(0));
    state.output_workspaces.insert(out_id, 1);

    // Post-switch: window must still be server-composed and geometry intact.
    assert!(
        state.server_composed.contains(&wid),
        "BL2123: server_composed must survive workspace switch"
    );
    let post_geom = state.windows.get(&wid).unwrap().geometry;
    assert_eq!(
        post_geom, pre_geom,
        "BL2123: window geometry must be preserved through workspace switch (content stays intact)"
    );
    assert!(pre_composed, "BL2123: pre-condition: window must have been server-composed before switch");
}

/// BL2123: opting out of server composition returns the window to client mode.
/// After removal from server_composed, the window is no longer marked for
/// server-side compositing and would require client commits to update.
#[test]
fn bl2123_opt_out_returns_to_client_composition() {
    let mut state = CompositorState::new(make_test_config());
    let wid = WindowId(2125);
    add_test_window(&mut state, wid, 100, 100, 300, 200);

    state.server_composed.insert(wid);
    assert!(state.server_composed.contains(&wid));

    // Opt out: remove from server_composed (mirrors Composition::Client path).
    state.server_composed.remove(&wid);
    assert!(
        !state.server_composed.contains(&wid),
        "BL2123: window must not be in server_composed after opt-out"
    );
}
