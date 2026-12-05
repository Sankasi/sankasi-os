//! BL98: CPU-path damaged-rect blit benchmark.
//!
//! Measures the performance improvement from threading damage rows through
//! the blit pipeline so only changed frame rows are copied during recomposition,
//! instead of full-window copies on every child commit.
//!
//! Two scenarios at 1080p and 4K:
//!   - Full blit: entire 1920×1080 / 3840×2160 window blitted (baseline)
//!   - Damaged rows: only 64 rows blitted (simulates Firefox scroll damage)
//!
//! Results are printed to stdout for capture into docs/lt-audit.md.
//! The test asserts that damaged-row blit is at least 2× faster than full blit.

use sankasi_compositor::shell;
use sankasi_compositor::state::ClientBufferPixels;
use std::time::Instant;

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

/// Measure blit latency over N iterations, returning median microseconds.
fn measure_blit(
    frame: &mut [u8],
    pw: u32,
    ph: u32,
    cb: &ClientBufferPixels,
    rows: Option<(i64, i64)>,
    iters: u32,
) -> u64 {
    let mut times = Vec::with_capacity(iters as usize);
    for _ in 0..iters {
        let t = Instant::now();
        shell::blit_client_scaled(frame, pw, ph, 0, 0, cb, 1, rows);
        times.push(t.elapsed().as_micros() as u64);
    }
    times.sort_unstable();
    times[times.len() / 2]
}

#[test]
fn bl98_damaged_rect_blit_is_faster_than_full() {
    let iters = if cfg!(debug_assertions) { 50 } else { 200 };

    for &(name, pw, ph) in &[("1080p", 1920u32, 1080u32), ("4K", 3840u32, 2160u32)] {
        let cb = app_buffer(pw, ph, [0x29, 0x2A, 0x2C, 255]);
        let mut frame = vec![0u8; (pw as usize) * (ph as usize) * 4];

        // Baseline: full-window blit (no damage rows).
        let full_us = measure_blit(&mut frame, pw, ph, &cb, None, iters);

        // Optimized: only 64 damaged rows (typical Firefox scroll damage).
        let damage_rows: i64 = 64;
        let damaged_us = measure_blit(
            &mut frame,
            pw,
            ph,
            &cb,
            Some((100, 100 + damage_rows)),
            iters,
        );

        let speedup = full_us as f64 / damaged_us.max(1) as f64;
        println!(
            "BL98 {} full={full_us}us damaged={damaged_us}us speedup={speedup:.1}x",
            name
        );

        // Damaged-row blit must be meaningfully faster. In debug builds the
        // ratio is lower due to unoptimised code, so we use a 1.5× threshold.
        let min_speedup = if cfg!(debug_assertions) { 1.5 } else { 2.0 };
        assert!(
            speedup >= min_speedup,
            "BL98 {}: damaged-row blit ({damaged_us}us) should be ≥{min_speedup}× faster \
             than full blit ({full_us}us), got {speedup:.1}×",
            name
        );
    }
}