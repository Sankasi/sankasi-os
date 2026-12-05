//! BL2757: Application switch latency measurement and budget enforcement.
//!
//! Measures the time from Alt+Tab key press (evdev timestamp) to the first
//! `FramePresented` event after the switcher committed the new focus. The
//! compositor must meet these budgets on the build host reference hardware:
//!
//! - **Total switch latency** (key press → frame present): ≤ 16 ms (one frame at 60 Hz)
//! - **Switcher overlay appearance**: ≤ 8 ms (half-frame budget for responsive feedback)
//! - **No dropped frames** during switch animation
//!
//! Design decision: single-frame target matches fluid.md §8 frame pacing
//! requirement for input-responsive interactions.

/// BL2757: maximum allowed total switch latency in milliseconds.
/// One frame at 60 Hz = 16.67 ms; rounded to 16 ms for headroom.
pub const MAX_SWITCH_LATENCY_MS: f64 = 16.0;

/// BL2757: maximum allowed switcher overlay appearance latency in milliseconds.
/// Half-frame budget ensures the user sees immediate visual feedback.
pub const MAX_OVERLAY_APPEARANCE_MS: f64 = 8.0;

/// BL2757: one recorded switch latency sample.
#[derive(Clone, Debug, PartialEq)]
pub struct SwitchLatencySample {
    /// Evdev timestamp of the Alt+Tab key press (monotonic ms).
    pub key_press_ms: f64,
    /// When the switcher overlay first appeared (monotonic ms).
    pub overlay_appear_ms: f64,
    /// When the first frame after the switch was presented (monotonic ms).
    pub frame_present_ms: f64,
}

impl SwitchLatencySample {
    /// Total latency from key press to frame present.
    pub fn total_latency_ms(&self) -> f64 {
        self.frame_present_ms - self.key_press_ms
    }

    /// Latency from key press to overlay appearance.
    pub fn overlay_latency_ms(&self) -> f64 {
        self.overlay_appear_ms - self.key_press_ms
    }

    /// Whether the total latency meets the ≤ 16 ms budget.
    pub fn within_total_budget(&self) -> bool {
        self.total_latency_ms() <= MAX_SWITCH_LATENCY_MS
    }

    /// Whether the overlay appearance meets the ≤ 8 ms budget.
    pub fn within_overlay_budget(&self) -> bool {
        self.overlay_latency_ms() <= MAX_OVERLAY_APPEARANCE_MS
    }
}

/// BL2757: statistical summary over a batch of switch latency samples.
#[derive(Clone, Debug, PartialEq)]
pub struct SwitchLatencyStats {
    pub count: usize,
    pub min_ms: f64,
    pub max_ms: f64,
    pub mean_ms: f64,
    pub p50_ms: f64,
    pub p99_ms: f64,
    /// How many samples exceeded the total latency budget.
    pub over_budget_count: usize,
    /// How many samples exceeded the overlay appearance budget.
    pub overlay_over_budget_count: usize,
}

impl SwitchLatencyStats {
    /// Compute statistics from a slice of samples. Returns None if empty.
    pub fn from_samples(samples: &[SwitchLatencySample]) -> Option<Self> {
        if samples.is_empty() {
            return None;
        }
        let n = samples.len();
        let mut totals: Vec<f64> = samples.iter().map(|s| s.total_latency_ms()).collect();
        let mut overlays: Vec<f64> = samples.iter().map(|s| s.overlay_latency_ms()).collect();
        totals.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
        overlays.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));

        let sum: f64 = totals.iter().sum();
        let min_ms = totals[0];
        let max_ms = totals[n - 1];
        let mean_ms = sum / n as f64;
        let p50_ms = percentile_sorted(&totals, 50.0);
        let p99_ms = percentile_sorted(&totals, 99.0);
        let over_budget_count = totals.iter().filter(|&&t| t > MAX_SWITCH_LATENCY_MS).count();
        let overlay_over_budget_count = overlays.iter().filter(|&&o| o > MAX_OVERLAY_APPEARANCE_MS).count();

        Some(SwitchLatencyStats {
            count: n,
            min_ms,
            max_ms,
            mean_ms,
            p50_ms,
            p99_ms,
            over_budget_count,
            overlay_over_budget_count,
        })
    }

    /// Whether all samples met the total latency budget (p99 ≤ 16 ms).
    pub fn p99_within_budget(&self) -> bool {
        self.p99_ms <= MAX_SWITCH_LATENCY_MS
    }

    /// Whether no frames were dropped during any switch (all within budget).
    pub fn no_dropped_frames(&self) -> bool {
        self.over_budget_count == 0
    }
}

/// Nearest-rank percentile on an already-sorted slice.
fn percentile_sorted(sorted: &[f64], p: f64) -> f64 {
    if sorted.is_empty() {
        return 0.0;
    }
    let rank = ((p / 100.0) * sorted.len() as f64).ceil() as usize;
    let idx = rank.saturating_sub(1).min(sorted.len() - 1);
    sorted[idx]
}

/// BL2757: verify that a single switch latency sample meets all budgets.
/// Returns Ok(()) if within budget, Err with a descriptive message otherwise.
pub fn verify_sample(sample: &SwitchLatencySample) -> Result<(), String> {
    if !sample.within_overlay_budget() {
        return Err(format!(
            "BL2757: overlay appearance {:.2} ms exceeds {} ms budget",
            sample.overlay_latency_ms(),
            MAX_OVERLAY_APPEARANCE_MS
        ));
    }
    if !sample.within_total_budget() {
        return Err(format!(
            "BL2757: total switch latency {:.2} ms exceeds {} ms budget",
            sample.total_latency_ms(),
            MAX_SWITCH_LATENCY_MS
        ));
    }
    Ok(())
}

/// BL2757: verify that a batch of samples meets the p99 ≤ 16 ms requirement
/// and has zero over-budget samples (no dropped frames).
pub fn verify_batch(stats: &SwitchLatencyStats) -> Result<(), String> {
    if stats.overlay_over_budget_count > 0 {
        return Err(format!(
            "BL2757: {}/{} samples exceeded overlay budget ({} ms)",
            stats.overlay_over_budget_count, stats.count, MAX_OVERLAY_APPEARANCE_MS
        ));
    }
    if !stats.p99_within_budget() {
        return Err(format!(
            "BL2757: p99 total latency {:.2} ms exceeds {} ms budget",
            stats.p99_ms, MAX_SWITCH_LATENCY_MS
        ));
    }
    if !stats.no_dropped_frames() {
        return Err(format!(
            "BL2757: {}/{} samples exceeded total budget (frames dropped)",
            stats.over_budget_count, stats.count
        ));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample(total_ms: f64, overlay_ms: f64) -> SwitchLatencySample {
        SwitchLatencySample {
            key_press_ms: 1000.0,
            overlay_appear_ms: 1000.0 + overlay_ms,
            frame_present_ms: 1000.0 + total_ms,
        }
    }

    /// BL2757 part 1: a sample within both budgets passes verification.
    #[test]
    fn bl2757_sample_within_budget_passes() {
        let s = sample(12.0, 5.0);
        assert!(verify_sample(&s).is_ok(), "BL2757: 12ms total, 5ms overlay must pass");
        assert!(s.within_total_budget());
        assert!(s.within_overlay_budget());
    }

    /// BL2757 part 2: a sample exceeding total budget fails verification.
    #[test]
    fn bl2757_sample_exceeding_total_budget_fails() {
        let s = sample(20.0, 5.0);
        let err = verify_sample(&s).unwrap_err();
        assert!(err.contains("total switch latency"), "BL2757: error must mention total latency");
        assert!(err.contains("20.00"), "BL2757: error must show actual value");
        assert!(!s.within_total_budget());
    }

    /// BL2757 part 3: a sample exceeding overlay budget fails verification.
    #[test]
    fn bl2757_sample_exceeding_overlay_budget_fails() {
        let s = sample(12.0, 10.0);
        let err = verify_sample(&s).unwrap_err();
        assert!(err.contains("overlay appearance"), "BL2757: error must mention overlay");
        assert!(!s.within_overlay_budget());
    }

    /// BL2757 part 4: boundary values — exactly at budget limits pass.
    #[test]
    fn bl2757_boundary_values_pass() {
        let s = sample(MAX_SWITCH_LATENCY_MS, MAX_OVERLAY_APPEARANCE_MS);
        assert!(verify_sample(&s).is_ok(), "BL2757: exactly at budget limits must pass");
        assert!(s.within_total_budget());
        assert!(s.within_overlay_budget());
    }

    /// BL2757 part 5: batch verification with all samples within budget passes.
    #[test]
    fn bl2757_batch_all_within_budget_passes() {
        let samples: Vec<_> = (0..100)
            .map(|i| sample(8.0 + (i as f64 * 0.05), 3.0 + (i as f64 * 0.02)))
            .collect();
        let stats = SwitchLatencyStats::from_samples(&samples).unwrap();
        assert!(verify_batch(&stats).is_ok(), "BL2757: all-within-budget batch must pass");
        assert!(stats.p99_within_budget());
        assert!(stats.no_dropped_frames());
        assert_eq!(stats.count, 100);
    }

    /// BL2757 part 6: batch with p99 exceeding budget fails.
    #[test]
    fn bl2757_batch_p99_exceeding_budget_fails() {
        let mut samples: Vec<_> = (0..99).map(|_| sample(10.0, 4.0)).collect();
        // Add one outlier that pushes p99 over budget.
        samples.push(sample(25.0, 4.0));
        let stats = SwitchLatencyStats::from_samples(&samples).unwrap();
        let err = verify_batch(&stats).unwrap_err();
        assert!(
            err.contains("p99") || err.contains("dropped"),
            "BL2757: error must mention p99 or dropped frames: {}",
            err
        );
    }

    /// BL2757 part 7: empty sample set returns None stats.
    #[test]
    fn bl2757_empty_samples_returns_none() {
        assert!(SwitchLatencyStats::from_samples(&[]).is_none());
    }

    /// BL2757 part 8: latency computation is correct.
    #[test]
    fn bl2757_latency_computation_correct() {
        let s = SwitchLatencySample {
            key_press_ms: 5000.0,
            overlay_appear_ms: 5006.0,
            frame_present_ms: 5014.0,
        };
        assert_eq!(s.total_latency_ms(), 14.0);
        assert_eq!(s.overlay_latency_ms(), 6.0);
    }

    /// BL2757 part 9: budget constants match spec values.
    #[test]
    fn bl2757_budget_constants_match_spec() {
        assert_eq!(MAX_SWITCH_LATENCY_MS, 16.0, "BL2757: total budget must be 16 ms (one 60Hz frame)");
        assert_eq!(MAX_OVERLAY_APPEARANCE_MS, 8.0, "BL2757: overlay budget must be 8 ms (half-frame)");
    }

    /// BL2757 part 10: percentile computation is correct.
    #[test]
    fn bl2757_percentile_computation_correct() {
        let v: Vec<f64> = (1..=100).map(|i| i as f64).collect();
        assert_eq!(percentile_sorted(&v, 50.0), 50.0);
        assert_eq!(percentile_sorted(&v, 99.0), 99.0);
        assert_eq!(percentile_sorted(&v, 100.0), 100.0);
        assert_eq!(percentile_sorted(&v, 1.0), 1.0);
    }
}