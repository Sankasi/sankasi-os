//! BL43: CPU-path frame-time benchmarks at 1080p and 4K.
//!
//! Measures compose_frame latency for three workload profiles:
//!   - Idle: no windows, just wallpaper + shell surfaces
//!   - One window move: single window being dragged (simulated by repositioning)
//!   - 10 windows: ten overlapping windows composited back-to-front
//!
//! Each scenario runs at both 1920×1080 (scale 1) and 3840×2160 (scale 2).
//! Budget assertions use release-build thresholds; debug builds get a 10×
//! relaxation to avoid false failures from unoptimised code.
//!
//! Results are printed to stdout for capture into docs/lt-audit.md.

use sankasi_compositor::shell;
use sankasi_compositor::state::{ClientBufferPixels, CompositorState, OutputConfig, Rect, WindowId};
use sankasi_compositor::windows;
use std::time::Instant;

/// Release-build frame budget: 16 ms (one frame at 60 Hz).
const RELEASE_BUDGET_MS: u64 = 16;

/// Debug builds are ~10-50× slower; we use a generous ceiling to catch only
/// catastrophic regressions while keeping CI green in debug mode.
/// Heavy scenarios (many large windows at 4K) need extra headroom in debug
/// because the CPU rasteriser is unoptimised and pixel counts are enormous.
fn budget_ms(heavy: bool) -> u64 {
    if cfg!(debug_assertions) {
        if heavy { RELEASE_BUDGET_MS * 20 } else { RELEASE_BUDGET_MS * 10 }
    } else {
        RELEASE_BUDGET_MS
    }
}

fn headless_state_1080p() -> CompositorState {
    CompositorState::new(OutputConfig {
        name: "BL43-1080p".into(),
        physical_size: (1920, 1080),
        scale: 1.0,
        refresh_hz: 60,
        transform: sankasi_compositor::output::Transform::Normal,
    })
}

fn headless_state_4k() -> CompositorState {
    CompositorState::new(OutputConfig {
        name: "BL43-4K".into(),
        physical_size: (3840, 2160),
        scale: 2.0,
        refresh_hz: 60,
        transform: sankasi_compositor::output::Transform::Normal,
    })
}

fn app_buffer(w: u32, h: u32, rgba: [u8; 4]) -> ClientBufferPixels {
    let mut pixels = Vec::with_capacity((w as usize) * (h as usize) * 4);
    for _ in 0..(w as usize * h as usize) {
        pixels.extend_from_slice(&rgba);
    }
    ClientBufferPixels {
        width: w,
        height: h,
        scale: 1,
        pixels,
    }
}

/// Add a window with a solid-colour client buffer at the given position.
fn add_test_window(state: &mut CompositorState, id: u64, x: i32, y: i32, w: u32, h: u32, colour: [u8; 4]) {
    let wid = WindowId(id);
    let rect = Rect { x, y, width: w, height: h };
    windows::add_window(state, wid, format!("bench-app-{id}"), rect, format!("com.bench.app{id}"));
    let ws = state.windows.get_mut(&wid).expect("window registered");
    ws.client_pixels = Some(app_buffer(w, h, colour));
    // BL2761 (coordinator-approved fixture change): the scenarios are windows at rest, with real commits. So each window is already open
    // (no window.open spring running) and carries a commit number as a client commit gives it (what the frame remembers per commit).
    // The budgets are unchanged.
    // The workloads are windows at rest. add_window starts the window.open spring (about 285 ms of scaled, faded frames, which is a
    // different and dearer draw than a window sitting in place): the windows here are already open.
    state.motion.active.remove(&wid);
    // a real window has a commit number, as a client commit gives it; the frame remembers what it found in each commit (opaque or not)
    ws.client_seq = sankasi_compositor::state::next_commit();
}

/// Measure the minimum compose time over N iterations (warm-up included).
fn measure_min_compose_us(state: &CompositorState, iterations: u32) -> u64 {
    // Warm up: first compose may allocate caches.
    let _ = shell::capture_screenshot(state);

    let mut min_us = u64::MAX;
    for _ in 0..iterations {
        let t = Instant::now();
        let frame = shell::capture_screenshot(state).expect("capture_screenshot succeeded");
        let elapsed = t.elapsed().as_micros() as u64;
        assert!(!frame.is_empty(), "frame buffer must not be empty");
        if elapsed < min_us {
            min_us = elapsed;
        }
    }
    min_us
}

fn assert_under_budget(label: &str, measured_us: u64, heavy: bool) {
    let limit_ms = budget_ms(heavy);
    println!(
        "BL43 {}: {} µs ({:.2} ms), budget {} ms — {}",
        label,
        measured_us,
        measured_us as f64 / 1000.0,
        limit_ms,
        if measured_us < limit_ms * 1000 { "PASS" } else { "OVER BUDGET" },
    );
    assert!(
        measured_us < limit_ms * 1000,
        "BL43 {}: {} µs exceeds {} ms budget. Run with `cargo test --release` for accurate timing.",
        label,
        measured_us,
        limit_ms,
    );
}

// ---------------------------------------------------------------------------
// 1080p benchmarks
// ---------------------------------------------------------------------------

#[test]
fn bl43_idle_1080p_under_budget() {
    let state = headless_state_1080p();
    let us = measure_min_compose_us(&state, 5);
    assert_under_budget("idle-1080p", us, false);
}

#[test]
fn bl43_one_window_move_1080p_under_budget() {
    let mut state = headless_state_1080p();
    add_test_window(&mut state, 1, 200, 150, 1200, 800, [0x42, 0x87, 0xF5, 0xFF]);

    // Simulate a move by repositioning the window between warm-up and measurement.
    let wid = WindowId(1);
    let ws = state.windows.get_mut(&wid).unwrap();
    ws.geometry.x = 250;
    ws.geometry.y = 180;
    state.wayland_dirty = true;

    let us = measure_min_compose_us(&state, 5);
    assert_under_budget("one-window-move-1080p", us, false);
}

#[test]
fn bl43_ten_windows_1080p_under_budget() {
    let mut state = headless_state_1080p();
    // Ten overlapping windows spread across the screen.
    let colours: [[u8; 4]; 10] = [
        [0x42, 0x87, 0xF5, 0xFF], [0xE8, 0x74, 0x61, 0xFF], [0x66, 0xD7, 0xC0, 0xFF],
        [0xA7, 0x8B, 0xFA, 0xFF], [0xF5, 0x9E, 0x0B, 0xFF], [0x10, 0xB9, 0x81, 0xFF],
        [0xEC, 0x48, 0x99, 0xFF], [0x6B, 0x72, 0x80, 0xFF], [0x3B, 0x82, 0xF6, 0xFF],
        [0xEF, 0x44, 0x44, 0xFF],
    ];
    for i in 0..10 {
        let x = 100 + (i as i32 * 80);
        let y = 80 + (i as i32 * 60);
        add_test_window(&mut state, (i + 1) as u64, x, y, 800, 600, colours[i]);
    }
    let us = measure_min_compose_us(&state, 5);
    assert_under_budget("ten-windows-1080p", us, false);
}

// ---------------------------------------------------------------------------
// 4K benchmarks
// ---------------------------------------------------------------------------

#[test]
fn bl43_idle_4k_under_budget() {
    let state = headless_state_4k();
    let us = measure_min_compose_us(&state, 5);
    assert_under_budget("idle-4k", us, false);
}

#[test]
fn bl43_one_window_move_4k_under_budget() {
    let mut state = headless_state_4k();
    // 4K window: larger dimensions to match the output.
    add_test_window(&mut state, 1, 400, 300, 2400, 1600, [0x42, 0x87, 0xF5, 0xFF]);

    let wid = WindowId(1);
    let ws = state.windows.get_mut(&wid).unwrap();
    ws.geometry.x = 500;
    ws.geometry.y = 350;
    state.wayland_dirty = true;

    let us = measure_min_compose_us(&state, 5);
    assert_under_budget("one-window-move-4k", us, false);
}

#[test]
fn bl43_ten_windows_4k_under_budget() {
    let mut state = headless_state_4k();
    let colours: [[u8; 4]; 10] = [
        [0x42, 0x87, 0xF5, 0xFF], [0xE8, 0x74, 0x61, 0xFF], [0x66, 0xD7, 0xC0, 0xFF],
        [0xA7, 0x8B, 0xFA, 0xFF], [0xF5, 0x9E, 0x0B, 0xFF], [0x10, 0xB9, 0x81, 0xFF],
        [0xEC, 0x48, 0x99, 0xFF], [0x6B, 0x72, 0x80, 0xFF], [0x3B, 0x82, 0xF6, 0xFF],
        [0xEF, 0x44, 0x44, 0xFF],
    ];
    for i in 0..10 {
        let x = 200 + (i as i32 * 160);
        let y = 160 + (i as i32 * 120);
        add_test_window(&mut state, (i + 1) as u64, x, y, 1600, 1200, colours[i]);
    }
    let us = measure_min_compose_us(&state, 5);
    assert_under_budget("ten-windows-4k", us, true);
}