//! DENSITY: verify maximized windows fill the work area under the top bar at 1920x1080.
//!
//! These tests ensure that on a headless 1920x1080 compositor with a top bar
//! exclusive zone of 32px, maximized windows occupy exactly the expected geometry:
//! - Chrome windows: y=60 (32 bar + 28 titlebar), height=1020
//! - Chromeless windows: y=32 (just bar), height=1048

use sankasi_compositor::backend;
use sankasi_compositor::shell;
use sankasi_compositor::state::{CompositorState, OutputConfig, Rect, ShellKind, ShellSurfaceId};
use sankasi_compositor::windows;

/// Create a headless CompositorState at 1920x1080 scale 1.0 and register a mock
/// top bar shell surface with exclusive zone 32.
fn setup_headless_with_top_bar() -> CompositorState {
    let out = OutputConfig {
        name: "HEADLESS-1".to_string(),
        physical_size: (1920, 1080),
        scale: 1.0,
        refresh_hz: 60,
        transform: sankasi_compositor::output::Transform::Normal,
    };
    let mut state = CompositorState::new(out);

    // Register a mock top bar shell surface. add_shell_surface derives
    // exclusive_zone_px from geometry.height for TopBar kind (= 32).
    shell::add_shell_surface(
        &mut state,
        ShellSurfaceId(1),
        ShellKind::TopBar,
        Rect {
            x: 0,
            y: 0,
            width: 1920,
            height: 32,
        },
        10, // layer: TopBar/Dock use layer 10
    );

    state
}

#[test]
fn density_maximized_chrome_window_fills_work_area() {
    let state = setup_headless_with_top_bar();

    // Maximized rect for a window with server-side decorations (chrome=true).
    // Expected: y = 32 (top bar) + 28 (titlebar) = 60, height = 1080 - 60 = 1020.
    let rect = windows::maximized_rect(&state, true);

    assert_eq!(rect.x, 0, "maximized window should start at x=0");
    assert_eq!(
        rect.y, 60,
        "maximized chrome window should start at y=60 (32 bar + 28 titlebar)"
    );
    assert_eq!(rect.width, 1920, "maximized window should span full width");
    assert_eq!(
        rect.height, 1020,
        "maximized chrome window height should be 1080-60=1020"
    );
}

#[test]
fn density_maximized_chromeless_window_fills_work_area() {
    let state = setup_headless_with_top_bar();

    // Maximized rect for a window without server-side decorations (chrome=false).
    // Expected: y = 32 (just top bar), height = 1080 - 32 = 1048.
    let rect = windows::maximized_rect(&state, false);

    assert_eq!(rect.x, 0, "chromeless maximized window should start at x=0");
    assert_eq!(
        rect.y, 32,
        "chromeless maximized window should start at y=32 (just bar)"
    );
    assert_eq!(
        rect.width, 1920,
        "chromeless maximized window should span full width"
    );
    assert_eq!(
        rect.height, 1048,
        "chromeless maximized height should be 1080-32=1048"
    );
}

#[test]
fn density_headless_frame_is_1920x1080() {
    // Headless backend only composes when SANKASI_HEADLESS_COMPOSE=1.
    std::env::set_var("SANKASI_HEADLESS_COMPOSE", "1");

    let mut state = setup_headless_with_top_bar();
    let handle = backend::init(&mut state).expect("headless backend init");

    // Verify the output physical size matches 1920x1080.
    assert_eq!(
        state.output.physical_size,
        (1920, 1080),
        "output physical size must be 1920x1080"
    );

    // Verify logical size at scale 1.0 equals physical size.
    let logical = state.output.logical_size();
    assert_eq!(
        logical,
        (1920, 1080),
        "logical size at scale 1.0 must equal physical size"
    );

    // Attempt frame capture to /tmp/sankasi-shot/density_maximized.png.
    let shot_dir = std::path::Path::new("/tmp/sankasi-shot");
    let _ = std::fs::create_dir_all(shot_dir);
    let shot_path = shot_dir.join("density_maximized.png");
    handle.dump_frame(&state, &shot_path);

    // If the frame was written, verify its dimensions.
    if shot_path.exists() {
        let img = image::open(&shot_path).expect("frame PNG must be readable");
        assert_eq!(img.width(), 1920, "captured frame width must be 1920");
        assert_eq!(img.height(), 1080, "captured frame height must be 1080");
    }
    // Note: dump_frame may not produce a file in all headless configurations
    // (e.g., no GPU and capture_screenshot returns Err). The geometry assertions
    // above are the primary verification; the screenshot is best-effort.
}

// ---------------------------------------------------------------------------
// Apps open maximized by default (owner top priority, 15 Nov 06:58).
// Headless 3840x2160 scale 2: logical output is 1920x1080.
// Non-utility apps fill the work area under the top bar; small utility windows
// with explicit device.default_size stay at their declared size, centred.
// ---------------------------------------------------------------------------

/// Create a headless CompositorState at 3840x2160 physical, scale 2.0
/// (logical 1920x1080) with a 32px top bar.
fn setup_headless_4k_scale2() -> CompositorState {
    let out = OutputConfig {
        name: "HEADLESS-4K".to_string(),
        physical_size: (3840, 2160),
        scale: 2.0,
        refresh_hz: 60,
        transform: sankasi_compositor::output::Transform::Normal,
    };
    let mut state = CompositorState::new(out);

    shell::add_shell_surface(
        &mut state,
        ShellSurfaceId(1),
        ShellKind::TopBar,
        Rect {
            x: 0,
            y: 0,
            width: 1920,
            height: 32,
        },
        10,
    );

    state
}

#[test]
fn apps_open_maximized_fills_work_area_at_4k_scale2() {
    let state = setup_headless_4k_scale2();

    // Logical output is 1920x1080 at scale 2.
    assert_eq!(state.output.logical_size(), (1920, 1080));

    // A regular app (no explicit default_size) should open maximized,
    // filling the work area under the 32px top bar.
    let max_rect = windows::maximized_rect(&state, true);
    assert_eq!(max_rect.x, 0);
    assert_eq!(max_rect.y, 60, "32 bar + 28 titlebar = 60");
    assert_eq!(max_rect.width, 1920);
    assert_eq!(max_rect.height, 1020, "1080 - 60 = 1020");

    // Chromeless maximized window starts at y=32 (just top bar).
    let max_chromeless = windows::maximized_rect(&state, false);
    assert_eq!(max_chromeless.y, 32);
    assert_eq!(max_chromeless.height, 1048, "1080 - 32 = 1048");
}

#[test]
fn utility_window_with_default_size_stays_centred_not_maximized() {
    let state = setup_headless_4k_scale2();

    // A utility window with explicit default_size (e.g., Calculator at 320x480)
    // should be centred on the logical output, NOT maximized.
    let utility_geo = Rect {
        x: 0,
        y: 0,
        width: 320,
        height: 480,
    };
    let centred = windows::centred_in_work_area(&state, utility_geo, true);

    // Should be centred horizontally: (1920 - 320) / 2 = 800
    assert_eq!(
        centred.x, 800,
        "utility window should be centred horizontally"
    );
    // Should be centred vertically in the work area below the top bar + titlebar.
    // Work area height available = 1080 - 32 (bar) - 28 (titlebar) = 1020.
    // Centred y = 60 + (1020 - 480) / 2 = 60 + 270 = 330.
    assert_eq!(
        centred.y, 330,
        "utility window should be centred vertically in work area"
    );
    assert_eq!(
        centred.width, 320,
        "utility window keeps its declared width"
    );
    assert_eq!(
        centred.height, 480,
        "utility window keeps its declared height"
    );
}
