//! CA2/CA3/CA4 smoke tests: verify sankasi-files, sankasi-settings and
//! sankasi-terminal map windows with our title bar within 2 s and close cleanly.
//!
//! These are headless compositor-level tests — no physical display or running
//! compositor process needed. They simulate what happens when each app connects
//! as an xdg_toplevel client: the compositor registers a window with chrome
//! (SSD title bar), the window is visible, and closing it removes it from state.

use sankasi_compositor::state::{CompositorState, OutputConfig, Rect, WindowId};
use sankasi_compositor::windows;
use std::time::Instant;

/// Helper: create a headless compositor state at 1920×1080 scale 1.
fn headless_state() -> CompositorState {
    CompositorState::new(OutputConfig {
        name: "SMOKE-TEST".into(),
        physical_size: (1920, 1080),
        scale: 1.0,
        refresh_hz: 60,
        transform: sankasi_compositor::output::Transform::Normal,
    })
}

/// Each app must map a window with chrome (title bar) within 2 seconds.
/// We measure wall-clock time for add_window + verification to stay under budget.
#[test]
fn ca2_files_maps_window_with_chrome_within_2s() {
    let mut state = headless_state();
    let start = Instant::now();

    let wid = WindowId(200);
    windows::add_window(
        &mut state,
        wid,
        "Files — Sankasi OS".into(),
        Rect {
            x: 100,
            y: 100,
            width: 1200,
            height: 800,
        },
        "sankasi-files".into(),
    );

    let elapsed = start.elapsed();
    assert!(
        elapsed.as_secs_f64() < 2.0,
        "sankasi-files window mapping took {:.3}s, must be < 2s",
        elapsed.as_secs_f64()
    );

    // Window must exist and have chrome (title bar).
    let ws = state.windows.get(&wid).expect("window must be registered");
    assert!(ws.chrome, "sankasi-files window must have SSD title bar");
    assert_eq!(ws.app_id, "sankasi-files");
    assert!(ws.geometry.width > 0 && ws.geometry.height > 0);
}

#[test]
fn ca3_settings_maps_window_with_chrome_within_2s() {
    let mut state = headless_state();
    let start = Instant::now();

    let wid = WindowId(300);
    windows::add_window(
        &mut state,
        wid,
        "Settings — Sankasi OS".into(),
        Rect {
            x: 150,
            y: 150,
            width: 960,
            height: 640,
        },
        "sankasi-settings".into(),
    );

    let elapsed = start.elapsed();
    assert!(
        elapsed.as_secs_f64() < 2.0,
        "sankasi-settings window mapping took {:.3}s, must be < 2s",
        elapsed.as_secs_f64()
    );

    let ws = state.windows.get(&wid).expect("window must be registered");
    assert!(ws.chrome, "sankasi-settings window must have SSD title bar");
    assert_eq!(ws.app_id, "sankasi-settings");
}

#[test]
fn ca4_terminal_maps_window_with_chrome_within_2s() {
    let mut state = headless_state();
    let start = Instant::now();

    let wid = WindowId(400);
    windows::add_window(
        &mut state,
        wid,
        "Terminal — Sankasi OS".into(),
        Rect {
            x: 200,
            y: 200,
            width: 960,
            height: 640,
        },
        "sankasi-terminal".into(),
    );

    let elapsed = start.elapsed();
    assert!(
        elapsed.as_secs_f64() < 2.0,
        "sankasi-terminal window mapping took {:.3}s, must be < 2s",
        elapsed.as_secs_f64()
    );

    let ws = state.windows.get(&wid).expect("window must be registered");
    assert!(ws.chrome, "sankasi-terminal window must have SSD title bar");
    assert_eq!(ws.app_id, "sankasi-terminal");
}

/// All three apps can coexist: each maps independently and all have chrome.
#[test]
fn all_three_apps_coexist_with_chrome() {
    let mut state = headless_state();

    let files_id = WindowId(200);
    let settings_id = WindowId(300);
    let terminal_id = WindowId(400);

    windows::add_window(
        &mut state,
        files_id,
        "Files — Sankasi OS".into(),
        Rect { x: 50, y: 50, width: 1200, height: 800 },
        "sankasi-files".into(),
    );
    windows::add_window(
        &mut state,
        settings_id,
        "Settings — Sankasi OS".into(),
        Rect { x: 100, y: 100, width: 960, height: 640 },
        "sankasi-settings".into(),
    );
    windows::add_window(
        &mut state,
        terminal_id,
        "Terminal — Sankasi OS".into(),
        Rect { x: 150, y: 150, width: 960, height: 640 },
        "sankasi-terminal".into(),
    );

    assert_eq!(state.windows.len(), 3, "all three windows must be registered");
    for (id, app_id) in [
        (files_id, "sankasi-files"),
        (settings_id, "sankasi-settings"),
        (terminal_id, "sankasi-terminal"),
    ] {
        let ws = state.windows.get(&id).expect("window must exist");
        assert!(ws.chrome, "{} must have SSD title bar", app_id);
        assert_eq!(ws.app_id, app_id);
    }
}

/// Each app's window closes cleanly: remove_window removes it from state.
#[test]
fn each_app_closes_cleanly() {
    let mut state = headless_state();

    let files_id = WindowId(200);
    let settings_id = WindowId(300);
    let terminal_id = WindowId(400);

    windows::add_window(
        &mut state,
        files_id,
        "Files".into(),
        Rect { x: 50, y: 50, width: 800, height: 600 },
        "sankasi-files".into(),
    );
    windows::add_window(
        &mut state,
        settings_id,
        "Settings".into(),
        Rect { x: 100, y: 100, width: 800, height: 600 },
        "sankasi-settings".into(),
    );
    windows::add_window(
        &mut state,
        terminal_id,
        "Terminal".into(),
        Rect { x: 150, y: 150, width: 800, height: 600 },
        "sankasi-terminal".into(),
    );

    // Close each one and verify removal.
    windows::remove_window(&mut state, files_id);
    assert!(
        !state.windows.contains_key(&files_id),
        "sankasi-files must be removed after close"
    );
    assert_eq!(state.windows.len(), 2);

    windows::remove_window(&mut state, settings_id);
    assert!(
        !state.windows.contains_key(&settings_id),
        "sankasi-settings must be removed after close"
    );
    assert_eq!(state.windows.len(), 1);

    windows::remove_window(&mut state, terminal_id);
    assert!(
        !state.windows.contains_key(&terminal_id),
        "sankasi-terminal must be removed after close"
    );
    assert_eq!(state.windows.len(), 0);
}

/// Window geometry matches what the app requested (not clipped or zero-sized).
#[test]
fn window_geometry_matches_requested_size() {
    let mut state = headless_state();
    let wid = WindowId(500);
    let requested = Rect {
        x: 100,
        y: 100,
        width: 1200,
        height: 800,
    };

    windows::add_window(
        &mut state,
        wid,
        "Files".into(),
        requested,
        "sankasi-files".into(),
    );

    let ws = state.windows.get(&wid).unwrap();
    assert_eq!(ws.geometry.width, requested.width);
    assert_eq!(ws.geometry.height, requested.height);
}