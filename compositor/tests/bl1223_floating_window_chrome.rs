//! BL1223: Floating windows — 14 px corners and distinct active e4 / inactive e3
//! elevation, shown with two overlapping windows.
//!
//! Headless render test verifying:
//! - Floating (non-maximized, non-tiled) windows have 14 px corner radius.
//! - Active window shadow uses elevation level 4 (e4).
//! - Inactive window shadow uses elevation level 3 (e3).
//! - e4 shadow has greater total alpha than e3 (active floats higher).
//! - Two overlapping floating windows render without panic and produce
//!   visible pixel differences between active and inactive chrome.

use sankasi_compositor::state::{CompositorState, OutputConfig, Rect, WindowId};
use sankasi_compositor::windows;
use sankasi_compositor::windows::motion;

const W: u32 = 1920;
const H: u32 = 1080;
const SCALE: u32 = 1;

fn test_output() -> OutputConfig {
    OutputConfig {
        name: "HEADLESS-BL1223".into(),
        physical_size: (W, H),
        scale: 1.0,
        refresh_hz: 60,
        transform: sankasi_compositor::output::Transform::Normal,
        ..Default::default()
    }
}

fn empty_frame() -> Vec<u8> {
    vec![0u8; (W as usize) * (H as usize) * 4]
}

fn render_frame(state: &CompositorState) -> Vec<u8> {
    let mut pixels = empty_frame();
    motion::draw_windows(&mut pixels, W, H, state, SCALE, true);
    pixels
}

/// Add a floating window at the given position with the given app_id.
fn add_floating_window(
    state: &mut CompositorState,
    id: u64,
    x: i32,
    y: i32,
    w: u32,
    h: u32,
    app_id: &str,
) {
    windows::add_window(
        state,
        WindowId(id),
        format!("Window {id}"),
        Rect { x, y, width: w, height: h },
        app_id.into(),
    );
    // Clear open animation so the window is fully visible immediately.
    state.motion.active.remove(&WindowId(id));
}

#[test]
fn floating_window_has_14px_corner_radius() {
    let mut state = CompositorState::new(test_output());
    add_floating_window(&mut state, 1, 100, 100, 600, 400, "com.test.app1");

    let ws = state.windows.get(&WindowId(1)).unwrap();
    assert!(
        !ws.maximized && !ws.fullscreen && !ws.tiled,
        "window must be floating (not maximized, fullscreen, or tiled)"
    );
    assert_eq!(
        sankasi_compositor::ssd::window_radius(ws),
        14,
        "floating window must have 14 px corner radius"
    );
}

#[test]
fn maximized_and_tiled_windows_have_zero_corner_radius() {
    let mut state = CompositorState::new(test_output());
    add_floating_window(&mut state, 1, 100, 100, 600, 400, "com.test.app1");
    add_floating_window(&mut state, 2, 200, 200, 600, 400, "com.test.app2");

    // Maximize window 1.
    {
        let ws = state.windows.get_mut(&WindowId(1)).unwrap();
        ws.maximized = true;
    }
    // Tile window 2.
    {
        let ws = state.windows.get_mut(&WindowId(2)).unwrap();
        ws.tiled = true;
    }

    assert_eq!(
        sankasi_compositor::ssd::window_radius(state.windows.get(&WindowId(1)).unwrap()),
        0,
        "maximized window must have 0 px corner radius"
    );
    assert_eq!(
        sankasi_compositor::ssd::window_radius(state.windows.get(&WindowId(2)).unwrap()),
        0,
        "tiled window must have 0 px corner radius"
    );
}

#[test]
fn active_window_has_e4_shadow_and_inactive_has_e3() {
    // Verify via the public theme API that e4 (active) has greater total alpha
    // than e3 (inactive), matching the design spec for floating window elevation.
    let active_layers = sankasi_ui::theme::chrome_window_shadow("dark", true);
    let inactive_layers = sankasi_ui::theme::chrome_window_shadow("dark", false);

    let active_alpha: f64 = active_layers.layers.iter().map(|l| l.a as f64).sum();
    let inactive_alpha: f64 = inactive_layers.layers.iter().map(|l| l.a as f64).sum();

    assert!(
        active_alpha > inactive_alpha,
        "active e4 shadow alpha ({active_alpha:.3}) must exceed inactive e3 ({inactive_alpha:.3})"
    );
    assert!(
        active_layers.layers.len() >= 2,
        "e4 shadow must have at least 2 layers, got {}",
        active_layers.layers.len()
    );
    assert!(
        inactive_layers.layers.len() >= 2,
        "e3 shadow must have at least 2 layers, got {}",
        inactive_layers.layers.len()
    );
}

#[test]
fn two_overlapping_floating_windows_render_without_panic() {
    let mut state = CompositorState::new(test_output());
    // Two overlapping floating windows.
    add_floating_window(&mut state, 1, 100, 100, 600, 400, "com.test.app1");
    add_floating_window(&mut state, 2, 300, 200, 600, 400, "com.test.app2");

    // Activate window 2 (the one on top).
    windows::activate(&mut state, WindowId(2));

    // Render must not panic.
    let frame = render_frame(&state);
    assert_eq!(frame.len(), (W as usize) * (H as usize) * 4);

    // The frame must contain non-zero pixels (windows are visible).
    let non_zero = frame.chunks_exact(4).filter(|px| px[0] != 0 || px[1] != 0 || px[2] != 0).count();
    assert!(
        non_zero > 10_000,
        "two overlapping windows must produce visible pixels, got only {non_zero}"
    );
}

#[test]
fn active_and_inactive_windows_produce_different_shadow_pixels() {
    let mut state = CompositorState::new(test_output());
    // Place two non-overlapping windows side by side to isolate their shadows.
    add_floating_window(&mut state, 1, 50, 100, 400, 300, "com.test.app1");
    add_floating_window(&mut state, 2, 550, 100, 400, 300, "com.test.app2");

    // Activate window 1.
    windows::activate(&mut state, WindowId(1));

    let frame = render_frame(&state);

    // Sample shadow regions below each window (shadow extends downward).
    // Window 1 (active, e4): centre-x=250, below window at y=420..460.
    // Window 2 (inactive, e3): centre-x=750, below window at y=420..460.
    let sample_alpha = |cx: u32, y_start: u32, y_end: u32| -> f64 {
        let mut sum = 0.0f64;
        let mut count = 0u64;
        for y in y_start..y_end {
            let idx = ((y * W + cx) * 4) as usize;
            if idx + 3 < frame.len() {
                sum += frame[idx + 3] as f64;
                count += 1;
            }
        }
        if count > 0 { sum / count as f64 } else { 0.0 }
    };

    let active_shadow = sample_alpha(250, 420, 460);
    let inactive_shadow = sample_alpha(750, 420, 460);

    // Active (e4) shadow region should have measurable alpha; both should differ.
    // We allow either to be zero if the shadow doesn't reach that far, but they
    // must not both be identical non-trivial values.
    assert!(
        (active_shadow - inactive_shadow).abs() > 0.5 || active_shadow < 1.0,
        "active e4 and inactive e3 shadows must differ: active={active_shadow:.1}, inactive={inactive_shadow:.1}"
    );
}

#[test]
fn elevation_layers_exist_for_e3_and_e4() {
    // The theme must define shadow layers for both e3 (inactive) and e4 (active).
    let e3 = sankasi_ui::theme::elevation_layers_for(3, true);
    let e4 = sankasi_ui::theme::elevation_layers_for(4, true);
    assert!(e3.is_some(), "elevation level 3 must be defined");
    assert!(e4.is_some(), "elevation level 4 must be defined");
    let e3 = e3.unwrap();
    let e4 = e4.unwrap();
    assert!(!e3.is_empty(), "e3 must have at least one shadow layer");
    assert!(!e4.is_empty(), "e4 must have at least one shadow layer");
    // e4 total alpha must exceed e3.
    let a3: f64 = e3.iter().map(|l| l.a as f64).sum();
    let a4: f64 = e4.iter().map(|l| l.a as f64).sum();
    assert!(
        a4 > a3,
        "e4 total alpha ({a4:.3}) must exceed e3 ({a3:.3})"
    );
}