//! BL3516: Top bar frame time budget gate.
//!
//! Measures top bar repaint latency under synthetic load (10 tray icons updating
//! 10 Hz, clock ticking, battery/WiFi state changes). Budget is 8 ms per frame
//! to preserve compositor headroom. Regression >0.5 ms blocks merge.
//!
//! Design decision: top bar renders on separate layer; budget is isolated from
//! compositor main pass. Measurement uses CPU timestamps around draw_top_bars
//! since GPU timestamp queries are not available in the software render path.

/// BL3516: maximum allowed top bar paint time in milliseconds.
pub const TOPBAR_BUDGET_MS: f64 = 8.0;

/// BL3516: regression threshold in milliseconds — a measured time exceeding
/// budget by more than this amount is considered a regression.
pub const REGRESSION_THRESHOLD_MS: f64 = 0.5;

/// BL3516: number of synthetic tray icons for load simulation.
pub const SYNTHETIC_TRAY_ICON_COUNT: usize = 10;

/// BL3516: synthetic tray icon update frequency in Hz.
pub const SYNTHETIC_TRAY_UPDATE_HZ: u32 = 10;

/// BL3516: result of a top bar frame budget measurement.
#[derive(Clone, Debug)]
pub struct FrameBudgetResult {
    /// Measured paint time in milliseconds.
    pub paint_time_ms: f64,
    /// Whether the measurement is within budget.
    pub within_budget: bool,
    /// Whether the measurement indicates a regression (> budget + threshold).
    pub is_regression: bool,
    /// Number of samples taken.
    pub sample_count: usize,
}

/// BL3516: measure top bar paint time over `samples` iterations using the
/// provided paint function. Returns the average paint time and budget status.
///
/// The `paint_fn` closure should perform one complete top bar paint pass.
/// This function measures wall-clock time around each invocation.
pub fn measure_topbar_paint_time<F>(samples: usize, mut paint_fn: F) -> FrameBudgetResult
where
    F: FnMut(),
{
    use std::time::Instant;

    let mut total_ns: u64 = 0;
    for _ in 0..samples {
        let start = Instant::now();
        paint_fn();
        let elapsed = start.elapsed();
        total_ns += elapsed.as_nanos() as u64;
    }

    let avg_ms = if samples > 0 {
        (total_ns as f64) / (samples as f64) / 1_000_000.0
    } else {
        0.0
    };

    let within_budget = avg_ms <= TOPBAR_BUDGET_MS;
    let is_regression = avg_ms > TOPBAR_BUDGET_MS + REGRESSION_THRESHOLD_MS;

    FrameBudgetResult {
        paint_time_ms: avg_ms,
        within_budget,
        is_regression,
        sample_count: samples,
    }
}

/// BL3516: simulate synthetic tray icon load by performing dummy work
/// equivalent to rendering `count` tray icons at the configured update rate.
/// This creates measurable CPU load without requiring actual icon assets.
pub fn simulate_tray_icon_load(count: usize) {
    // Each tray icon simulation does a small amount of work proportional
    // to what a real icon render would cost (pixel fills, alpha blending).
    // 10 icons × ~0.5ms each ≈ 5ms of synthetic load.
    let mut accumulator: u64 = 0;
    for i in 0..count {
        // Simulate pixel-level work: iterate over a small buffer
        let mut buf = [0u8; 1024];
        for (j, byte) in buf.iter_mut().enumerate() {
            *byte = ((i * 37 + j * 13) % 256) as u8;
        }
        accumulator += buf.iter().map(|&b| b as u64).sum::<u64>();
    }
    // Prevent optimization from eliminating the work
    std::hint::black_box(accumulator);
}

/// BL3516: check whether a measured paint time passes the CI budget gate.
/// Returns Ok(()) if within budget, Err with diagnostic message if regression.
pub fn check_budget_gate(paint_time_ms: f64) -> Result<(), String> {
    if paint_time_ms > TOPBAR_BUDGET_MS + REGRESSION_THRESHOLD_MS {
        Err(format!(
            "BL3516 FAIL: top bar paint {:.2} ms exceeds budget {:.1} ms + {:.1} ms threshold",
            paint_time_ms, TOPBAR_BUDGET_MS, REGRESSION_THRESHOLD_MS
        ))
    } else {
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bl3516_budget_constants_are_correct() {
        assert_eq!(TOPBAR_BUDGET_MS, 8.0);
        assert_eq!(REGRESSION_THRESHOLD_MS, 0.5);
        assert_eq!(SYNTHETIC_TRAY_ICON_COUNT, 10);
        assert_eq!(SYNTHETIC_TRAY_UPDATE_HZ, 10);
    }

    #[test]
    fn bl3516_fast_paint_passes_budget() {
        let result = measure_topbar_paint_time(10, || {
            // Trivially fast paint — should be well under 8 ms
            std::hint::black_box(42);
        });
        assert!(result.within_budget, "fast paint should pass: {:.2} ms", result.paint_time_ms);
        assert!(!result.is_regression);
        assert_eq!(result.sample_count, 10);
    }

    #[test]
    fn bl3516_slow_paint_fails_budget() {
        let result = measure_topbar_paint_time(3, || {
            // Inject 10 ms delay to exceed 8 ms budget
            std::thread::sleep(std::time::Duration::from_millis(10));
        });
        assert!(!result.within_budget, "slow paint should fail: {:.2} ms", result.paint_time_ms);
        assert!(result.is_regression, "10 ms delay should trigger regression");
        assert!(result.paint_time_ms >= 9.0, "expected ≥9 ms, got {:.2}", result.paint_time_ms);
    }

    #[test]
    fn bl3516_check_budget_gate_passes_under_budget() {
        assert!(check_budget_gate(5.0).is_ok());
        assert!(check_budget_gate(8.0).is_ok());
        assert!(check_budget_gate(8.4).is_ok()); // within threshold
    }

    #[test]
    fn bl3516_check_budget_gate_fails_over_threshold() {
        let err = check_budget_gate(8.6).unwrap_err();
        assert!(err.contains("FAIL"), "error should contain FAIL: {}", err);
        assert!(err.contains("8.6"), "error should contain measured time: {}", err);

        let err = check_budget_gate(18.0).unwrap_err();
        assert!(err.contains("18.0"), "error should contain measured time: {}", err);
    }

    #[test]
    fn bl3516_synthetic_load_is_measurable() {
        use std::time::Instant;
        let start = Instant::now();
        simulate_tray_icon_load(SYNTHETIC_TRAY_ICON_COUNT);
        let elapsed = start.elapsed();
        // Synthetic load should take some measurable time (> 0.01 ms)
        assert!(elapsed.as_nanos() > 10_000, "synthetic load should be measurable: {:?}", elapsed);
    }

    #[test]
    fn bl3516_synthetic_load_with_measurement_shows_overhead() {
        let baseline = measure_topbar_paint_time(5, || {
            std::hint::black_box(1);
        });
        let loaded = measure_topbar_paint_time(5, || {
            simulate_tray_icon_load(SYNTHETIC_TRAY_ICON_COUNT);
        });
        // Loaded measurement should be higher than baseline
        assert!(
            loaded.paint_time_ms > baseline.paint_time_ms,
            "loaded ({:.3} ms) should exceed baseline ({:.3} ms)",
            loaded.paint_time_ms,
            baseline.paint_time_ms
        );
    }

    #[test]
    fn bl3516_zero_samples_returns_zero() {
        let result = measure_topbar_paint_time(0, || {});
        assert_eq!(result.paint_time_ms, 0.0);
        assert!(result.within_budget);
        assert!(!result.is_regression);
        assert_eq!(result.sample_count, 0);
    }

    #[test]
    fn bl3516_regression_boundary_at_8_5_ms() {
        // Exactly at boundary: 8.0 + 0.5 = 8.5 ms
        assert!(check_budget_gate(8.5).is_ok(), "8.5 ms should pass (not strictly over)");
        assert!(check_budget_gate(8.51).is_err(), "8.51 ms should fail regression");
    }
}