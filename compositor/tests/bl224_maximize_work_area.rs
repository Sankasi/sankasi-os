//! BL224: Maximized windows must use maximized_rect (output minus top bar,
//! side reserves AND titlebar for chrome windows), not the full logical_size
//! or bare work_area. Before this fix, request_maximize sent a configure with
//! work_area dimensions (no titlebar subtraction), causing Firefox to commit
//! a buffer 28px taller than the compositor's drawn area, leaving a visible
//! desktop strip at the bottom.
//!
//! Headless test: create a compositor state, call request_maximize on a
//! synthetic chrome window, and assert the pending configure geometry equals
//! maximized_rect(state, true) — specifically that y >= TOP_BAR_HEIGHT +
//! TITLEBAR_HEIGHT and height == output_height - TOP_BAR_HEIGHT - TITLEBAR_HEIGHT.

#![cfg(feature = "wayland")]

use sankasi_compositor::state::{CompositorState, OutputConfig, Rect, WindowId};
use sankasi_compositor::windows;

/// Top bar height from compositor/src/windows/mod.rs TOP_BAR_HEIGHT.
const TOP_BAR_HEIGHT: u32 = 32;
/// SSD titlebar height from compositor/src/ssd.rs TITLEBAR_HEIGHT.
const TITLEBAR_HEIGHT: u32 = 28;

fn make_state(w: u32, h: u32) -> CompositorState {
    let out = OutputConfig {
        name: "bl224-test".into(),
        physical_size: (w, h),
        scale: 1.0,
        refresh_hz: 60,
        transform: sankasi_compositor::output::Transform::Normal,
    };
    CompositorState::new(out)
}

/// BL224: request_maximize sends a configure whose y starts at or below the
/// top bar reserve, not at y=0.
#[test]
fn bl224_maximize_y_starts_below_top_bar() {
    let mut state = make_state(1920, 1080);
    let id = WindowId(1);
    windows::add_window(
        &mut state,
        id,
        "Test Window".into(),
        Rect { x: 100, y: 100, width: 800, height: 600 },
        "com.test.bl224".into(),
    );

    let _serial = sankasi_compositor::xdg_shell::request_maximize(&mut state, id)
        .expect("request_maximize should succeed");

    let ws = state.windows.get(&id).unwrap();
    let pending = ws.pending_configure.as_ref().expect("pending configure must exist");
    let mr = windows::maximized_rect(&state, true);

    assert!(
        pending.geometry.y >= (TOP_BAR_HEIGHT + TITLEBAR_HEIGHT) as i32,
        "BL224: maximized window y={} must be >= TOP_BAR_HEIGHT+TITLEBAR_HEIGHT={}",
        pending.geometry.y,
        TOP_BAR_HEIGHT + TITLEBAR_HEIGHT
    );
    assert_eq!(
        pending.geometry.y, mr.y,
        "BL224: maximized window y must equal maximized_rect.y"
    );
}

/// BL224: request_maximize sends a configure whose height does not exceed the
/// work area height (output minus top bar reserve).
#[test]
fn bl224_maximize_height_fits_work_area() {
    let mut state = make_state(1920, 1080);
    let id = WindowId(2);
    windows::add_window(
        &mut state,
        id,
        "Test Window".into(),
        Rect { x: 50, y: 50, width: 640, height: 480 },
        "com.test.bl224".into(),
    );

    let _serial = sankasi_compositor::xdg_shell::request_maximize(&mut state, id)
        .expect("request_maximize should succeed");

    let ws = state.windows.get(&id).unwrap();
    let pending = ws.pending_configure.as_ref().expect("pending configure must exist");
    let mr = windows::maximized_rect(&state, true);

    assert_eq!(
        pending.geometry.height, mr.height,
        "BL224: maximized window height={} must equal maximized_rect.height={}",
        pending.geometry.height, mr.height
    );
    assert!(
        pending.geometry.height < 1080,
        "BL224: maximized height {} must be less than full output height 1080",
        pending.geometry.height
    );
}

/// BL224: maximized window width equals work_area width (respects side reserves).
#[test]
fn bl224_maximize_width_fits_work_area() {
    let mut state = make_state(1920, 1080);
    let id = WindowId(3);
    windows::add_window(
        &mut state,
        id,
        "Test Window".into(),
        Rect { x: 100, y: 100, width: 400, height: 300 },
        "com.test.bl224".into(),
    );

    let _serial = sankasi_compositor::xdg_shell::request_maximize(&mut state, id)
        .expect("request_maximize should succeed");

    let ws = state.windows.get(&id).unwrap();
    let pending = ws.pending_configure.as_ref().expect("pending configure must exist");
    let mr = windows::maximized_rect(&state, true);

    assert_eq!(
        pending.geometry.width, mr.width,
        "BL224: maximized window width={} must equal maximized_rect.width={}",
        pending.geometry.width, mr.width
    );
}

/// BL224: maximized geometry exactly matches maximized_rect for chrome windows.
#[test]
fn bl224_maximize_geometry_equals_maximized_rect() {
    let mut state = make_state(2560, 1440);
    let id = WindowId(4);
    windows::add_window(
        &mut state,
        id,
        "Test Window".into(),
        Rect { x: 200, y: 200, width: 1024, height: 768 },
        "com.test.bl224".into(),
    );

    let _serial = sankasi_compositor::xdg_shell::request_maximize(&mut state, id)
        .expect("request_maximize should succeed");

    let ws = state.windows.get(&id).unwrap();
    let pending = ws.pending_configure.as_ref().expect("pending configure must exist");
    let mr = windows::maximized_rect(&state, true);

    assert_eq!(
        pending.geometry, mr,
        "BL224: maximized geometry {:?} must equal maximized_rect {:?}",
        pending.geometry, mr
    );
}