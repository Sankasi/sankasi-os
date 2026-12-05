//! Frame budget test: composing a 1920×1080 desktop with one window on the
//! CPU path must complete in < 16 ms (release build). This guards against
//! regressions like the CG2 glReadPixels-on-every-frame bug that caused
//! 2.25 s frames on the test machine.
//!
//! In debug builds the threshold is relaxed to 200 ms to avoid false failures
//! from unoptimised code; the release-build gate is what matters for shipping.

use sankasi_compositor::shell;
use sankasi_compositor::state::{ClientBufferPixels, CompositorState, OutputConfig, Rect, WindowId};
use sankasi_compositor::windows;
use std::time::Instant;

fn headless_state() -> CompositorState {
    CompositorState::new(OutputConfig {
        name: "BUDGET-TEST".into(),
        physical_size: (1920, 1080),
        scale: 1.0,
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

#[test]
fn cpu_compose_1920x1080_one_window_under_16ms_release() {
    let mut state = headless_state();
    let rect = Rect {
        x: 200,
        y: 150,
        width: 1200,
        height: 800,
    };
    let wid = WindowId(100);

    windows::add_window(
        &mut state,
        wid,
        "Budget Test App".into(),
        rect,
        "budget-test".into(),
    );

    let ws = state.windows.get_mut(&wid).expect("window registered");
    ws.client_pixels = Some(app_buffer(rect.width, rect.height, [0x42, 0x87, 0xF5, 0xFF]));

    // Warm up: first compose may allocate caches.
    let _ = shell::capture_screenshot(&state);

    // Measure 20 composes and compute p95 to guard against tail latency.
    let mut samples: Vec<u64> = Vec::with_capacity(20);
    for _ in 0..20 {
        let t = Instant::now();
        let frame = shell::capture_screenshot(&state).expect("capture_screenshot succeeded");
        let elapsed = t.elapsed().as_micros() as u64;
        assert!(
            !frame.is_empty(),
            "frame buffer must not be empty"
        );
        samples.push(elapsed);
    }
    samples.sort_unstable();

    // p95 index: 95th percentile of 20 samples = index 18 (0-based).
    let p95_idx = ((samples.len() as f64 * 0.95).ceil() as usize).min(samples.len()) - 1;
    let p95_us = samples[p95_idx];
    let min_us = samples[0];
    let max_us = *samples.last().unwrap();

    // Print timing for CI script parsing.
    eprintln!(
        "BL516-TIMING: min={}us p95={}us max={}us samples={}",
        min_us, p95_us, max_us, samples.len()
    );

    // Release build: p95 < 16 ms (one frame at 60 Hz). Debug builds are much slower
    // due to lack of optimisation; we use a generous 200 ms ceiling there just to
    // catch catastrophic regressions (like the 2.25 s glReadPixels bug).
    let limit_ms: u64 = if cfg!(debug_assertions) { 200 } else { 16 };
    assert!(
        p95_us < limit_ms * 1000,
        "CPU compose p95 of 1920x1080 + one window took {} µs, must be < {} ms (release budget). \
         min={}µs max={}µs. If this fails in debug, check with `cargo test --release`.",
        p95_us,
        limit_ms,
        min_us,
        max_us,
    );
}