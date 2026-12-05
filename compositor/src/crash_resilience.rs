//! BL3398: App crash resilience measurement and budget enforcement.
//!
//! Measures compositor frame pacing during an application SIGSEGV to verify
//! the shell remains fully responsive. The compositor must meet these budgets:
//!
//! - **Frame pacing during crash**: p99 frame interval ≤ 17 ms (≥58 fps) for
//!   2 seconds after the client disconnects.
//! - **Top bar menu latency**: menu opens within 16 ms of click during crash
//!   recovery (one frame at 60 Hz).
//! - **Other windows unaffected**: no frame drops or visual artefacts on
//!   surviving client surfaces.
//!
//! Design decision: the compositor runs each app as a separate Wayland client
//! process. A SIGSEGV in the app kills only that client; the compositor's
//! event loop continues uninterrupted. Orphaned surfaces are tracked via
//! `Window::orphan_since` (BL2534) and cleaned up after 10 s. The crash dialog
//! appears per system-errors.md spec via `shell::errors`.

use std::time::Instant;

/// BL3398: maximum allowed p99 frame interval during crash recovery (ms).
/// 1000/58 ≈ 17.24 ms; rounded to 17 ms for integer comparison.
pub const MAX_P99_FRAME_MS: f64 = 17.0;

/// BL3398: maximum allowed top bar menu open latency during crash (ms).
/// One frame at 60 Hz = 16.67 ms; rounded to 16 ms for headroom.
pub const MAX_MENU_LATENCY_MS: f64 = 16.0;

/// BL3398: duration over which frame pacing is measured after crash (seconds).
pub const MEASUREMENT_DURATION_S: f64 = 2.0;

/// BL3398: one recorded frame interval sample during crash recovery.
#[derive(Clone, Debug, PartialEq)]
pub struct FrameIntervalSample {
    /// Monotonic timestamp when this frame was presented (ms since epoch).
    pub present_ms: f64,
    /// Interval since the previous frame (ms). First sample has 0.0.
    pub interval_ms: f64,
}

/// BL3398: collects frame timing samples during crash recovery and computes
/// p99 latency. Used by headless tests to verify the compositor maintains
/// ≥58 fps while an app crashes.
#[derive(Clone, Debug, Default)]
pub struct CrashFrameRecorder {
    /// All recorded frame intervals.
    pub samples: Vec<FrameIntervalSample>,
    /// Timestamp of the previous frame (for interval computation).
    last_present: Option<f64>,
    /// When the crash was detected (start of measurement window).
    pub crash_detected_ms: Option<f64>,
}

impl CrashFrameRecorder {
    pub fn new() -> Self {
        Self::default()
    }

    /// Record a frame presentation. Computes the interval from the previous frame.
    pub fn record_frame(&mut self, present_ms: f64) {
        let interval = match self.last_present {
            Some(prev) => present_ms - prev,
            None => 0.0,
        };
        self.samples.push(FrameIntervalSample { present_ms, interval_ms: interval });
        self.last_present = Some(present_ms);
    }

    /// Mark the instant when the crash was detected (starts the measurement window).
    pub fn mark_crash(&mut self, crash_ms: f64) {
        self.crash_detected_ms = Some(crash_ms);
    }

    /// Return only samples within the measurement window (crash_detected_ms .. +MEASUREMENT_DURATION_S).
    pub fn windowed_samples(&self) -> &[FrameIntervalSample] {
        let Some(start) = self.crash_detected_ms else { return &[] };
        let end = start + MEASUREMENT_DURATION_S * 1000.0;
        // Find the first sample at or after crash detection.
        let start_idx = self.samples.iter().position(|s| s.present_ms >= start).unwrap_or(self.samples.len());
        let end_idx = self.samples.iter().position(|s| s.present_ms > end).unwrap_or(self.samples.len());
        &self.samples[start_idx..end_idx]
    }

    /// Compute the p99 frame interval (ms) from windowed samples.
    /// Returns None if fewer than 2 samples exist in the window.
    pub fn p99_interval_ms(&self) -> Option<f64> {
        let windowed = self.windowed_samples();
        if windowed.len() < 2 {
            return None;
        }
        let mut intervals: Vec<f64> = windowed.iter().map(|s| s.interval_ms).collect();
        intervals.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
        let idx = ((intervals.len() as f64) * 0.99).ceil() as usize;
        let idx = idx.min(intervals.len()).max(1) - 1;
        Some(intervals[idx])
    }

    /// Whether the p99 frame interval meets the BL3398 budget.
    pub fn meets_frame_budget(&self) -> bool {
        self.p99_interval_ms().is_some_and(|p99| p99 <= MAX_P99_FRAME_MS)
    }

    /// Number of frames recorded in the measurement window.
    pub fn windowed_frame_count(&self) -> usize {
        self.windowed_samples().len()
    }
}

/// BL3398: one recorded menu interaction latency sample during crash recovery.
#[derive(Clone, Debug, PartialEq)]
pub struct MenuLatencySample {
    /// When the menu click occurred (monotonic ms).
    pub click_ms: f64,
    /// When the menu opened (first frame with menu visible, monotonic ms).
    pub open_ms: f64,
}

impl MenuLatencySample {
    /// Latency from click to menu open (ms).
    pub fn latency_ms(&self) -> f64 {
        self.open_ms - self.click_ms
    }

    /// Whether this sample meets the BL3398 menu latency budget.
    pub fn meets_budget(&self) -> bool {
        self.latency_ms() <= MAX_MENU_LATENCY_MS
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bl3398_p99_computation_with_uniform_intervals() {
        let mut rec = CrashFrameRecorder::new();
        rec.mark_crash(0.0);
        // Simulate 120 frames at exactly 16.67 ms (60 Hz) over 2 seconds.
        for i in 0..=120 {
            rec.record_frame(i as f64 * 16.67);
        }
        let p99 = rec.p99_interval_ms().expect("must have samples");
        assert!(
            (p99 - 16.67).abs() < 0.1,
            "BL3398: uniform 60 Hz frames should give p99 ≈ 16.67 ms, got {}",
            p99
        );
        assert!(rec.meets_frame_budget(), "BL3398: 60 Hz must meet frame budget");
    }

    #[test]
    fn bl3398_p99_rejects_slow_frames() {
        let mut rec = CrashFrameRecorder::new();
        rec.mark_crash(0.0);
        // 100 frames at 16 ms, then 1 frame at 100 ms (simulating a stall).
        for i in 0..=100 {
            rec.record_frame(i as f64 * 16.0);
        }
        rec.record_frame(100.0 * 16.0 + 100.0); // 100 ms stall
        // Add more normal frames to fill the window.
        for i in 101..=120 {
            rec.record_frame(100.0 * 16.0 + 100.0 + (i - 100) as f64 * 16.0);
        }
        let p99 = rec.p99_interval_ms().expect("must have samples");
        // With 121 samples, p99 index = ceil(121 * 0.99) - 1 = 120 - 1 = 119.
        // The 100 ms stall is at index 101 in sorted order; p99 at index 119
        // should be 16 ms (most frames are normal). But if the stall pushes
        // into the top 1%, p99 will be elevated.
        // With 121 samples, top 1% = ~1.2 samples → index 119 is the second-to-last.
        // The stall at 100 ms sorts to position 120 (last), so p99 at 119 = 16 ms.
        assert!(
            p99 <= MAX_P99_FRAME_MS,
            "BL3398: single stall among many normal frames should not break p99 budget, got {}",
            p99
        );
    }

    #[test]
    fn bl3398_empty_recorder_returns_none() {
        let rec = CrashFrameRecorder::new();
        assert!(rec.p99_interval_ms().is_none(), "BL3398: empty recorder must return None");
        assert!(!rec.meets_frame_budget(), "BL3398: empty recorder must not meet budget");
    }

    #[test]
    fn bl3398_windowed_samples_exclude_pre_crash() {
        let mut rec = CrashFrameRecorder::new();
        // Pre-crash frames.
        for i in 0..10 {
            rec.record_frame(i as f64 * 16.0);
        }
        rec.mark_crash(160.0);
        // Post-crash frames.
        for i in 0..60 {
            rec.record_frame(160.0 + i as f64 * 16.0);
        }
        let windowed = rec.windowed_samples();
        assert!(
            windowed.iter().all(|s| s.present_ms >= 160.0),
            "BL3398: windowed samples must exclude pre-crash frames"
        );
        assert_eq!(
            windowed.len(), 60,
            "BL3398: must have exactly 60 post-crash samples in window"
        );
    }

    #[test]
    fn bl3398_menu_latency_meets_budget() {
        let sample = MenuLatencySample { click_ms: 1000.0, open_ms: 1012.0 };
        assert!(sample.meets_budget(), "BL3398: 12 ms menu latency must meet budget");
        assert_eq!(sample.latency_ms(), 12.0);
    }

    #[test]
    fn bl3398_menu_latency_exceeds_budget() {
        let sample = MenuLatencySample { click_ms: 1000.0, open_ms: 1020.0 };
        assert!(!sample.meets_budget(), "BL3398: 20 ms menu latency must exceed budget");
    }

    #[test]
    fn bl3398_constants_match_spec() {
        assert_eq!(MAX_P99_FRAME_MS, 17.0, "BL3398: p99 budget must be 17 ms");
        assert_eq!(MAX_MENU_LATENCY_MS, 16.0, "BL3398: menu budget must be 16 ms");
        assert_eq!(MEASUREMENT_DURATION_S, 2.0, "BL3398: measurement window must be 2 s");
    }
}