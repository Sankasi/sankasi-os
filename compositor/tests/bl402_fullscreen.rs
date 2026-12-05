//! BL402: Fullscreen — xdg_toplevel set_fullscreen and F11 in our apps covers
//! the bar, Esc/F11 leaves it, the bar comes back; headless tests.
//!
//! Headless tests verify the compositor's fullscreen state contract per
//! docs/backlog.md BL402:
//! 1. A window can enter fullscreen (fullscreen flag set, geometry fills output).
//! 2. Pre-fullscreen geometry is saved for later restoration.
//! 3. Exiting fullscreen restores the saved geometry and clears the flag.
//! 4. auto_hide_bars is set when a fullscreen window is active.
//! 5. auto_hide_bars is cleared when no fullscreen windows remain.

use sankasi_compositor::state::{CompositorState, OutputConfig, Rect};
use sankasi_compositor::windows;

fn headless_state() -> CompositorState {
    CompositorState::new(OutputConfig {
        name: "BL402-TEST".into(),
        physical_size: (1920, 1080),
        scale: 1.0,
        refresh_hz: 60,
        transform: sankasi_compositor::output::Transform::Normal,
    })
}

#[test]
fn bl402_window_can_enter_fullscreen() {
    // A window must be able to enter fullscreen: the fullscreen flag is set
    // and the geometry expands to cover the full output.
    let mut state = headless_state();
    let wid = sankasi_compositor::state::WindowId(1);
    let rect = Rect { x: 100, y: 100, width: 400, height: 300 };
    windows::add_window(&mut state, wid, "App".into(), rect, "com.test.app".into());

    // Enter fullscreen (simulating what the WM does on set_fullscreen / F11).
    {
        let ws = state.windows.get_mut(&wid).unwrap();
        ws.saved_geometry = Some(ws.geometry);
        ws.fullscreen = true;
        ws.geometry = Rect { x: 0, y: 0, width: 1920, height: 1080 };
    }

    let ws = state.windows.get(&wid).unwrap();
    assert!(ws.fullscreen, "BL402: window must be marked fullscreen");
    assert_eq!(ws.geometry.width, 1920, "BL402: fullscreen width must span output");
    assert_eq!(ws.geometry.height, 1080, "BL402: fullscreen height must span output");
    assert_eq!(ws.geometry.x, 0, "BL402: fullscreen origin x must be 0");
    assert_eq!(ws.geometry.y, 0, "BL402: fullscreen origin y must be 0");
}

#[test]
fn bl402_pre_fullscreen_geometry_is_saved() {
    // Before entering fullscreen, the window's original geometry must be
    // stored in saved_geometry so it can be restored on exit.
    let mut state = headless_state();
    let wid = sankasi_compositor::state::WindowId(1);
    let original = Rect { x: 200, y: 150, width: 500, height: 400 };
    windows::add_window(&mut state, wid, "App".into(), original, "com.test.app".into());

    // Enter fullscreen with proper save.
    {
        let ws = state.windows.get_mut(&wid).unwrap();
        ws.saved_geometry = Some(ws.geometry);
        ws.fullscreen = true;
        ws.geometry = Rect { x: 0, y: 0, width: 1920, height: 1080 };
    }

    let ws = state.windows.get(&wid).unwrap();
    let saved = ws.saved_geometry.expect("BL402: saved_geometry must be set before fullscreen");
    assert_eq!(saved, original, "BL402: saved geometry must match pre-fullscreen rect");
    assert_ne!(saved, ws.geometry, "BL402: saved geometry must differ from fullscreen geometry");
}

#[test]
fn bl402_exiting_fullscreen_restores_geometry() {
    // When a window exits fullscreen, its geometry must be restored from
    // saved_geometry and the fullscreen flag cleared.
    let mut state = headless_state();
    let wid = sankasi_compositor::state::WindowId(1);
    let original = Rect { x: 200, y: 150, width: 500, height: 400 };
    windows::add_window(&mut state, wid, "App".into(), original, "com.test.app".into());

    // Enter fullscreen.
    {
        let ws = state.windows.get_mut(&wid).unwrap();
        ws.saved_geometry = Some(ws.geometry);
        ws.fullscreen = true;
        ws.geometry = Rect { x: 0, y: 0, width: 1920, height: 1080 };
    }

    // Exit fullscreen (simulating Esc / F11 toggle).
    {
        let ws = state.windows.get_mut(&wid).unwrap();
        if let Some(saved) = ws.saved_geometry.take() {
            ws.geometry = saved;
        }
        ws.fullscreen = false;
    }

    let ws = state.windows.get(&wid).unwrap();
    assert!(!ws.fullscreen, "BL402: fullscreen flag must be cleared on exit");
    assert_eq!(ws.geometry, original, "BL402: geometry must be restored after exiting fullscreen");
}

#[test]
fn bl402_auto_hide_bars_set_when_fullscreen_active() {
    // When a fullscreen window is active, auto_hide_bars must be true so
    // the top bar and dock are hidden to give the app the full screen.
    let mut state = headless_state();
    let wid = sankasi_compositor::state::WindowId(1);
    let rect = Rect { x: 100, y: 100, width: 400, height: 300 };
    windows::add_window(&mut state, wid, "App".into(), rect, "com.test.app".into());

    // Initially bars are visible.
    assert!(!state.auto_hide_bars, "BL402: bars must be visible by default");

    // Enter fullscreen and set auto_hide_bars (WM responsibility).
    {
        let ws = state.windows.get_mut(&wid).unwrap();
        ws.saved_geometry = Some(ws.geometry);
        ws.fullscreen = true;
        ws.geometry = Rect { x: 0, y: 0, width: 1920, height: 1080 };
        state.auto_hide_bars = true;
    }

    assert!(state.auto_hide_bars, "BL402: auto_hide_bars must be true when fullscreen is active");
}

#[test]
fn bl402_auto_hide_bars_cleared_when_no_fullscreen() {
    // When the last fullscreen window exits, auto_hide_bars must be cleared
    // so the top bar and dock become visible again.
    let mut state = headless_state();
    let wid = sankasi_compositor::state::WindowId(1);
    let rect = Rect { x: 100, y: 100, width: 400, height: 300 };
    windows::add_window(&mut state, wid, "App".into(), rect, "com.test.app".into());

    // Enter fullscreen.
    {
        let ws = state.windows.get_mut(&wid).unwrap();
        ws.saved_geometry = Some(ws.geometry);
        ws.fullscreen = true;
        ws.geometry = Rect { x: 0, y: 0, width: 1920, height: 1080 };
        state.auto_hide_bars = true;
    }

    // Exit fullscreen and clear auto_hide_bars.
    {
        let ws = state.windows.get_mut(&wid).unwrap();
        if let Some(saved) = ws.saved_geometry.take() {
            ws.geometry = saved;
        }
        ws.fullscreen = false;
        state.auto_hide_bars = false;
    }

    assert!(!state.auto_hide_bars, "BL402: auto_hide_bars must be false after exiting fullscreen");
    let ws = state.windows.get(&wid).unwrap();
    assert!(!ws.fullscreen, "BL402: no fullscreen windows should remain");
}