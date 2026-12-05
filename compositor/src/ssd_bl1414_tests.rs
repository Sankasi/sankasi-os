/// BL1414: Window title bar height must be exactly 28 px.
/// Headless tests verify the TITLEBAR_HEIGHT constant and that the SSD
/// titlebar rect produced for a window has exactly 28 px height.
use super::*;

/// Helper: create a compositor state with one test window, matching the
/// pattern used by existing SSD tests.
fn bl1414_test_window() -> (crate::state::CompositorState, crate::state::WindowId) {
    let mut state = crate::state::CompositorState::new(crate::state::OutputConfig {
        name: "BL1414-HEADLESS".into(),
        physical_size: (1920, 1080),
        scale: 1.0,
        refresh_hz: 60,
        transform: crate::output::Transform::Normal,
        ..Default::default()
    });
    let id = crate::state::WindowId(1);
    crate::windows::add_window(
        &mut state,
        id,
        "BL1414 Test".into(),
        crate::state::Rect { x: 100, y: 100, width: 800, height: 600 },
        String::new(),
    );
    // Disable focus animation so colours are settled for measurement.
    state.windows.get_mut(&id).unwrap().focus_t = None;
    state.windows.get_mut(&id).unwrap().focus_from = None;
    (state, id)
}

/// BL1414: TITLEBAR_HEIGHT constant is exactly 28 px per spec §Window.
#[test]
fn bl1414_titlebar_height_constant_is_28() {
    assert_eq!(TITLEBAR_HEIGHT, 28,
        "BL1414: TITLEBAR_HEIGHT must be exactly 28 px, got {}", TITLEBAR_HEIGHT);
}

/// BL1414: server-side titlebar rect for a non-fullscreen window has
/// height == TITLEBAR_HEIGHT (28 px).
#[test]
fn bl1414_server_titlebar_rect_height_is_28() {
    let (state, id) = bl1414_test_window();
    let ws = &state.windows[&id];
    let tb = titlebar_rect(ws);
    assert_eq!(tb.height, TITLEBAR_HEIGHT,
        "BL1414: server titlebar rect height must be {} px, got {}",
        TITLEBAR_HEIGHT, tb.height);
}

/// BL1414: fullscreen windows have zero-height titlebar (no decoration).
#[test]
fn bl1414_fullscreen_window_has_zero_titlebar_height() {
    let (mut state, id) = bl1414_test_window();
    state.windows.get_mut(&id).unwrap().fullscreen = true;
    let ws = &state.windows[&id];
    let tb = titlebar_rect(ws);
    assert_eq!(tb.height, 0,
        "BL1414: fullscreen window must have 0 px titlebar, got {}", tb.height);
}

/// BL1414: button rects are positioned within the 28 px titlebar band.
#[test]
fn bl1414_traffic_light_buttons_fit_within_28px_titlebar() {
    let (state, id) = bl1414_test_window();
    let ws = &state.windows[&id];
    let buttons = button_rects(ws);
    let tb = titlebar_rect(ws);
    for (i, r) in buttons.iter().enumerate() {
        assert!(r.y >= tb.y && r.y + r.height as i32 <= tb.y + tb.height as i32,
            "BL1414: button {} y-range [{},{}] must fit within titlebar [{},{}]",
            i, r.y, r.y + r.height as i32, tb.y, tb.y + tb.height as i32);
    }
}