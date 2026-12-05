//! BL2588 (performance/cpu-fallback-renderer, P2): CPU fallback renderer p99 <= 16.6 ms at 1280x720.
//! The headless CPU renderer composes the scripted drag and workspace-switch session (frame_session)
//! at 1280x720 and must meet the 60 fps budget (p99 <= 16.6 ms CPU time) in release builds.
//! This is the degraded GPU fallback path gate (BL2572); the production path uses the GPU.
#![cfg(not(debug_assertions))]
use sankasi_compositor::frame_session::{self, Session};

const BUDGET_MS: f64 = 16.6;
const FRAMES: u64 = 1000;
/// BL2588: 1280x720 — the full HD-ready resolution for the CPU fallback path gate.
const SIZE: (u32, u32) = (1280, 720);

fn p99(sorted: &[f64]) -> f64 {
    let idx = ((sorted.len() as f64 * 0.99).ceil() as usize).saturating_sub(1);
    sorted[idx.min(sorted.len() - 1)]
}

#[test]
fn bl2588_p99_cpu_frame_time_at_1280x720_is_within_16_6_ms() {
    let report = frame_session::run(&Session {
        refresh_hz: 60,
        seconds: FRAMES as f64 / 60.0,
        size: SIZE,
        stall: None,
    });
    let stats = |v: &[f64]| {
        let mut t = v.to_vec();
        t.sort_by(|a, b| a.partial_cmp(b).unwrap());
        (t[t.len() / 2], p99(&t), *t.last().unwrap())
    };
    assert!(
        report.frame_times.len() as u64 >= FRAMES,
        "the session recorded {} frames, expected {FRAMES}",
        report.frame_times.len()
    );
    let (w50, w99, wmax) = stats(&report.frame_times);
    let (p50, p99v, max) = stats(&report.cpu_frame_times);
    println!(
        "BL2588 {}x{}: {} frames; tracepoint (wall) p50 {w50:.3} p99 {w99:.3} max {wmax:.3} ms; \
         CPU time p50 {p50:.3} p99 {p99v:.3} max {max:.3} ms; budget p99 <= {BUDGET_MS} ms",
        SIZE.0,
        SIZE.1,
        report.frame_times.len()
    );
    assert!(
        p99v <= BUDGET_MS,
        "BL2588: p99 CPU frame time {p99v:.3} ms exceeds {BUDGET_MS} ms budget at {}x{} \
         (p50 {p50:.3}, max {max:.3}, {} frames)",
        SIZE.0,
        SIZE.1,
        report.frame_times.len()
    );
}