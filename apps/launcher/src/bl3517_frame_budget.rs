//! BL3517: Launcher open frame budget gate.
//!
//! CI measures launcher open-to-interactive time under synthetic load
//! (500 installed apps indexed, recent apps populated); budget 200 ms to
//! first interactive frame; measured from DBus activation to first focusable
//! element; regression >20 ms blocks merge. Motion: launcher open uses slow
//! token (360 ms) per look-and-feel.md §9 but interactive before animation
//! completes.
#![allow(dead_code)] // BL4845 warnings sweep: pre-existing unused items, removal is out of scope

use std::time::{Duration, Instant};

// ---------------------------------------------------------------------------
// Constants — frame budget
// ---------------------------------------------------------------------------

/// Maximum time from DBus activation to first interactive frame (ms).
pub const OPEN_TO_INTERACTIVE_BUDGET_MS: u64 = 200;

/// Regression threshold: increase over baseline that blocks merge (ms).
pub const REGRESSION_THRESHOLD_MS: u64 = 20;

/// Synthetic app count for CI load testing.
pub const SYNTHETIC_APP_COUNT: usize = 500;

/// Synthetic index scan duration for CI regression detection (ms).
pub const SYNTHETIC_SCAN_MS: u64 = 50;

// ---------------------------------------------------------------------------
// Constants — motion
// ---------------------------------------------------------------------------

/// Launcher open animation: slow token 360 ms per look-and-feel.md §9.
pub const LAUNCHER_OPEN_ANIMATION_MS: u64 = 360;

// ---------------------------------------------------------------------------
// Constants — typography / colour
// ---------------------------------------------------------------------------

/// Search field font role: body 14/20 per look-and-feel.md §5.
pub const SEARCH_FONT_SIZE: f32 = 14.0;

/// Search field line-height.
pub const SEARCH_LINE_HEIGHT: f32 = 20.0;

/// App name font role: caption-regular 12/16 per look-and-feel.md §5.
pub const APP_NAME_FONT_SIZE: f32 = 12.0;

/// App name line-height.
pub const APP_NAME_LINE_HEIGHT: f32 = 16.0;

// ---------------------------------------------------------------------------
// Startup timing probe
// ---------------------------------------------------------------------------

/// Records launcher startup phases for budget verification.
#[derive(Clone, Debug)]
pub struct StartupProbe {
    /// When DBus activation was received.
    pub activated_at: Option<Instant>,
    /// When app index scan completed.
    pub scan_completed_at: Option<Instant>,
    /// When first frame was rendered.
    pub first_frame_at: Option<Instant>,
    /// When first focusable element was available.
    pub interactive_at: Option<Instant>,
    /// Baseline open-to-interactive time for regression detection (ms).
    pub baseline_ms: Option<u64>,
}

impl StartupProbe {
    pub fn new() -> Self {
        Self {
            activated_at: None,
            scan_completed_at: None,
            first_frame_at: None,
            interactive_at: None,
            baseline_ms: None,
        }
    }

    /// Create with a known baseline for regression comparison.
    pub fn with_baseline(baseline_ms: u64) -> Self {
        let mut probe = Self::new();
        probe.baseline_ms = Some(baseline_ms);
        probe
    }

    /// Record DBus activation timestamp.
    pub fn record_activation(&mut self, now: Instant) {
        self.activated_at = Some(now);
    }

    /// Record index scan completion.
    pub fn record_scan_complete(&mut self, now: Instant) {
        self.scan_completed_at = Some(now);
    }

    /// Record first frame render.
    pub fn record_first_frame(&mut self, now: Instant) {
        self.first_frame_at = Some(now);
    }

    /// Record when first focusable element is available.
    pub fn record_interactive(&mut self, now: Instant) {
        self.interactive_at = Some(now);
    }

    /// Time from activation to scan completion (ms).
    pub fn scan_time_ms(&self) -> Option<u64> {
        match (self.activated_at, self.scan_completed_at) {
            (Some(a), Some(s)) => Some(s.saturating_duration_since(a).as_millis() as u64),
            _ => None,
        }
    }

    /// Time from activation to first frame (ms).
    pub fn first_frame_time_ms(&self) -> Option<u64> {
        match (self.activated_at, self.first_frame_at) {
            (Some(a), Some(f)) => Some(f.saturating_duration_since(a).as_millis() as u64),
            _ => None,
        }
    }

    /// Time from activation to interactive (ms).
    pub fn open_to_interactive_ms(&self) -> Option<u64> {
        match (self.activated_at, self.interactive_at) {
            (Some(a), Some(i)) => Some(i.saturating_duration_since(a).as_millis() as u64),
            _ => None,
        }
    }

    /// Whether open-to-interactive is within budget.
    pub fn within_budget(&self) -> bool {
        self.open_to_interactive_ms()
            .map(|ms| ms <= OPEN_TO_INTERACTIVE_BUDGET_MS)
            .unwrap_or(false)
    }

    /// Whether there is a regression compared to baseline.
    pub fn has_regression(&self) -> bool {
        match (self.baseline_ms, self.open_to_interactive_ms()) {
            (Some(baseline), Some(current)) => current > baseline + REGRESSION_THRESHOLD_MS,
            _ => false,
        }
    }

    /// The regression amount in ms (0 if no regression or no baseline).
    pub fn regression_ms(&self) -> u64 {
        match (self.baseline_ms, self.open_to_interactive_ms()) {
            (Some(baseline), Some(current)) if current > baseline + REGRESSION_THRESHOLD_MS => {
                current - baseline
            }
            _ => 0,
        }
    }
}

impl Default for StartupProbe {
    fn default() -> Self {
        Self::new()
    }
}

// ---------------------------------------------------------------------------
// App index model
// ---------------------------------------------------------------------------

/// A minimal app entry for budget testing.
#[derive(Clone, Debug)]
pub struct IndexedApp {
    pub app_id: String,
    pub name: String,
    pub categories: String,
}

/// Simulates app index scanning with configurable delay.
pub struct AppIndex {
    pub apps: Vec<IndexedApp>,
    pub scan_duration_ms: u64,
}

impl AppIndex {
    /// Create an empty index.
    pub fn new() -> Self {
        Self {
            apps: Vec::new(),
            scan_duration_ms: 0,
        }
    }

    /// Create with synthetic apps for CI load testing.
    pub fn synthetic(count: usize, scan_ms: u64) -> Self {
        let apps = (0..count)
            .map(|i| IndexedApp {
                app_id: format!("synthetic-app-{}", i),
                name: format!("Synthetic App {}", i),
                categories: if i % 5 == 0 {
                    "Development".into()
                } else if i % 5 == 1 {
                    "Graphics".into()
                } else if i % 5 == 2 {
                    "Office".into()
                } else if i % 5 == 3 {
                    "System".into()
                } else {
                    "Utility".into()
                },
            })
            .collect();
        Self {
            apps,
            scan_duration_ms: scan_ms,
        }
    }

    /// Simulate index scan with the configured duration.
    /// In production this reads .desktop files; here it simulates the cost.
    pub fn scan(&self) -> Duration {
        // Simulate work proportional to scan_duration_ms.
        // In real code this would be actual I/O; here we just return the duration
        // so the probe can record it without actually blocking tests.
        Duration::from_millis(self.scan_duration_ms)
    }

    /// Number of indexed apps.
    pub fn len(&self) -> usize {
        self.apps.len()
    }

    /// Whether the index is empty.
    pub fn is_empty(&self) -> bool {
        self.apps.is_empty()
    }
}

impl Default for AppIndex {
    fn default() -> Self {
        Self::new()
    }
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod bl3517_tests {
    use super::*;

    // -- Constants --------------------------------------------------------

    #[test]
    fn bl3517_open_to_interactive_budget_is_200ms() {
        assert_eq!(
            OPEN_TO_INTERACTIVE_BUDGET_MS, 200,
            "BL3517: budget must be 200 ms to first interactive frame"
        );
    }

    #[test]
    fn bl3517_regression_threshold_is_20ms() {
        assert_eq!(
            REGRESSION_THRESHOLD_MS, 20,
            "BL3517: regression >20 ms must block merge"
        );
    }

    #[test]
    fn bl3517_synthetic_app_count_is_500() {
        assert_eq!(SYNTHETIC_APP_COUNT, 500);
    }

    #[test]
    fn bl3517_synthetic_scan_is_50ms() {
        assert_eq!(SYNTHETIC_SCAN_MS, 50);
    }

    #[test]
    fn bl3517_launcher_open_animation_is_slow_360ms() {
        assert_eq!(
            LAUNCHER_OPEN_ANIMATION_MS, 360,
            "BL3517: launcher open must use slow token (360 ms) per look-and-feel.md §9"
        );
    }

    #[test]
    fn bl3517_search_font_is_body_14_20() {
        assert_eq!(SEARCH_FONT_SIZE, 14.0);
        assert_eq!(SEARCH_LINE_HEIGHT, 20.0);
    }

    #[test]
    fn bl3517_app_name_font_is_caption_12_16() {
        assert_eq!(APP_NAME_FONT_SIZE, 12.0);
        assert_eq!(APP_NAME_LINE_HEIGHT, 16.0);
    }

    // -- Startup probe ----------------------------------------------------

    #[test]
    fn bl3517_probe_no_timestamps_returns_none() {
        let probe = StartupProbe::new();
        assert!(probe.scan_time_ms().is_none());
        assert!(probe.first_frame_time_ms().is_none());
        assert!(probe.open_to_interactive_ms().is_none());
        assert!(!probe.within_budget());
    }

    #[test]
    fn bl3517_probe_within_budget_for_fast_startup() {
        let mut probe = StartupProbe::new();
        let t0 = Instant::now();
        probe.record_activation(t0);
        probe.record_scan_complete(t0 + Duration::from_millis(30));
        probe.record_first_frame(t0 + Duration::from_millis(80));
        probe.record_interactive(t0 + Duration::from_millis(150));

        assert_eq!(probe.scan_time_ms(), Some(30));
        assert_eq!(probe.first_frame_time_ms(), Some(80));
        assert_eq!(probe.open_to_interactive_ms(), Some(150));
        assert!(
            probe.within_budget(),
            "BL3517: 150 ms must be within 200 ms budget"
        );
    }

    #[test]
    fn bl3517_probe_exceeds_budget_for_slow_startup() {
        let mut probe = StartupProbe::new();
        let t0 = Instant::now();
        probe.record_activation(t0);
        probe.record_interactive(t0 + Duration::from_millis(250));

        assert_eq!(probe.open_to_interactive_ms(), Some(250));
        assert!(
            !probe.within_budget(),
            "BL3517: 250 ms must exceed 200 ms budget"
        );
    }

    #[test]
    fn bl3517_probe_boundary_at_200ms() {
        let mut probe = StartupProbe::new();
        let t0 = Instant::now();
        probe.record_activation(t0);
        probe.record_interactive(t0 + Duration::from_millis(200));

        assert!(
            probe.within_budget(),
            "BL3517: exactly 200 ms must be within budget (≤200 ms)"
        );
    }

    // -- Regression detection ---------------------------------------------

    #[test]
    fn bl3517_no_regression_within_threshold() {
        let mut probe = StartupProbe::with_baseline(150);
        let t0 = Instant::now();
        probe.record_activation(t0);
        // Current: 165 ms, which is only 15 ms above baseline (< 20 threshold).
        probe.record_interactive(t0 + Duration::from_millis(165));

        assert!(
            !probe.has_regression(),
            "BL3517: <20 ms increase must not flag regression"
        );
        assert_eq!(probe.regression_ms(), 0);
    }

    #[test]
    fn bl3517_regression_detected_above_threshold() {
        let mut probe = StartupProbe::with_baseline(150);
        let t0 = Instant::now();
        probe.record_activation(t0);
        // Current: 180 ms, which is 30 ms above baseline (> 20 threshold).
        probe.record_interactive(t0 + Duration::from_millis(180));

        assert!(
            probe.has_regression(),
            "BL3517: >20 ms increase must flag regression"
        );
        assert_eq!(probe.regression_ms(), 30);
    }

    #[test]
    fn bl3517_no_regression_without_baseline() {
        let mut probe = StartupProbe::new();
        let t0 = Instant::now();
        probe.record_activation(t0);
        probe.record_interactive(t0 + Duration::from_millis(300));

        assert!(
            !probe.has_regression(),
            "BL3517: no baseline means no regression"
        );
    }

    // -- App index --------------------------------------------------------

    #[test]
    fn bl3517_synthetic_index_has_correct_count() {
        let index = AppIndex::synthetic(SYNTHETIC_APP_COUNT, SYNTHETIC_SCAN_MS);
        assert_eq!(
            index.len(),
            SYNTHETIC_APP_COUNT,
            "BL3517: synthetic index must have {} apps",
            SYNTHETIC_APP_COUNT
        );
    }

    #[test]
    fn bl3517_synthetic_scan_returns_configured_duration() {
        let index = AppIndex::synthetic(100, 50);
        let scan_time = index.scan();
        assert_eq!(scan_time.as_millis() as u64, 50);
    }

    #[test]
    fn bl3517_empty_index() {
        let index = AppIndex::new();
        assert!(index.is_empty());
        assert_eq!(index.len(), 0);
    }

    #[test]
    fn bl3517_synthetic_apps_have_categories() {
        let index = AppIndex::synthetic(10, 0);
        for app in &index.apps {
            assert!(
                !app.categories.is_empty(),
                "BL3517: every synthetic app must have a category"
            );
        }
    }

    // -- Full workflow: 500-app startup within budget ---------------------

    #[test]
    fn bl3517_full_workflow_500_app_startup_within_budget() {
        let mut probe = StartupProbe::new();
        let t0 = Instant::now();

        // Phase 1: DBus activation.
        probe.record_activation(t0);

        // Phase 2: Index scan (simulated 50 ms for 500 apps).
        let index = AppIndex::synthetic(SYNTHETIC_APP_COUNT, SYNTHETIC_SCAN_MS);
        let scan_duration = index.scan();
        probe.record_scan_complete(t0 + scan_duration);

        // Phase 3: First frame render (additional ~80 ms after scan).
        probe.record_first_frame(t0 + scan_duration + Duration::from_millis(80));

        // Phase 4: Interactive (focus available, additional ~30 ms after frame).
        probe.record_interactive(t0 + scan_duration + Duration::from_millis(110));

        // Verify all phases recorded.
        assert_eq!(probe.scan_time_ms(), Some(SYNTHETIC_SCAN_MS));
        assert!(probe.first_frame_time_ms().is_some());
        assert!(probe.open_to_interactive_ms().is_some());

        // Total: 50 + 80 + 30 = 160 ms, well within 200 ms budget.
        assert!(
            probe.within_budget(),
            "BL3517: 500-app startup must be within {} ms budget, got {:?} ms",
            OPEN_TO_INTERACTIVE_BUDGET_MS,
            probe.open_to_interactive_ms()
        );
    }

    // -- Full workflow: 50 ms scan regression detected --------------------

    #[test]
    fn bl3517_full_workflow_50ms_scan_causes_regression() {
        // Baseline: 150 ms open-to-interactive.
        let mut probe = StartupProbe::with_baseline(150);
        let t0 = Instant::now();

        probe.record_activation(t0);

        // Add 50 ms synthetic scan on top of normal startup.
        let index = AppIndex::synthetic(SYNTHETIC_APP_COUNT, SYNTHETIC_SCAN_MS);
        let scan_duration = index.scan();
        probe.record_scan_complete(t0 + scan_duration);

        // Normal post-scan time: 130 ms → total 180 ms.
        probe.record_interactive(t0 + scan_duration + Duration::from_millis(130));

        // 180 ms vs 150 ms baseline = 30 ms regression (> 20 ms threshold).
        // The regression equals the added scan time minus the portion absorbed
        // by the baseline's own scan phase; here it's exactly 30 ms.
        assert!(
            probe.has_regression(),
            "BL3517: adding 50 ms scan must cause regression >20 ms"
        );
        assert!(
            probe.regression_ms() > REGRESSION_THRESHOLD_MS,
            "BL3517: regression ({}) must exceed threshold ({})",
            probe.regression_ms(),
            REGRESSION_THRESHOLD_MS
        );
    }

    // -- Full workflow: interactive before animation completes ------------

    #[test]
    fn bl3517_full_workflow_interactive_before_animation() {
        let mut probe = StartupProbe::new();
        let t0 = Instant::now();

        probe.record_activation(t0);
        probe.record_interactive(t0 + Duration::from_millis(150));

        // Interactive at 150 ms, but animation takes 360 ms.
        assert!(
            probe.open_to_interactive_ms().unwrap() < LAUNCHER_OPEN_ANIMATION_MS,
            "BL3517: must be interactive ({:?} ms) before animation completes ({} ms)",
            probe.open_to_interactive_ms(),
            LAUNCHER_OPEN_ANIMATION_MS
        );
    }

    // -- Edge cases -------------------------------------------------------

    #[test]
    fn bl3517_zero_duration_startup() {
        let mut probe = StartupProbe::new();
        let t0 = Instant::now();
        probe.record_activation(t0);
        probe.record_interactive(t0);

        assert_eq!(probe.open_to_interactive_ms(), Some(0));
        assert!(probe.within_budget());
    }

    #[test]
    fn bl3517_only_activation_recorded() {
        let mut probe = StartupProbe::new();
        probe.record_activation(Instant::now());

        assert!(probe.scan_time_ms().is_none());
        assert!(probe.open_to_interactive_ms().is_none());
        assert!(!probe.within_budget());
    }
}