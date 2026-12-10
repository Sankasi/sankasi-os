//! BL3519: Greeter render budget gate.
//!
//! Measures time-to-interactive from display manager handoff to first focusable frame.
//! Budget: 800 ms on reference hardware. Includes wallpaper decode, user tile render,
//! a11y daemon start. Regression >50 ms blocks merge.
//!
//! Design decision: measured via custom probe at first focusable (a11y provider ready).
//! The probe records monotonic timestamps at key initialization milestones and validates
//! the total elapsed time against the budget.
#![allow(dead_code)] // BL4845 warnings sweep: pre-existing unused items, removal is out of scope

use std::time::Instant;

/// Render budget in milliseconds. Greeter must reach interactive state within this time.
pub const RENDER_BUDGET_MS: u64 = 800;

/// BL3532: Software-mode render budget in milliseconds. When the compositor draws on the CPU
/// (no DRM device), the first drawn frame must appear within 500 ms. The boot fade (220 ms)
/// is a separate visual transition that runs after the first frame is ready and does NOT count
/// toward this budget — it is measured from handoff to FirstFocusable, not to splash completion.
pub const SOFTWARE_BUDGET_MS: u64 = 500;

/// Regression threshold in milliseconds. A regression exceeding this value blocks merge.
pub const REGRESSION_THRESHOLD_MS: u64 = 50;

/// Milestones in greeter initialization that contribute to time-to-interactive.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RenderMilestone {
    /// Display manager handoff complete (greeter process started).
    #[cfg(test)]
    Handoff,
    /// Wallpaper decoded and ready for compositing.
    WallpaperDecoded,
    /// User tiles rendered (user list populated).
    UserTilesRendered,
    /// Accessibility daemon started and responsive.
    A11yReady,
    /// First focusable frame presented (interactive).
    FirstFocusable,
}

/// Records timestamps for greeter initialization milestones and validates against budget.
#[derive(Clone, Debug)]
pub struct RenderBudgetProbe {
    /// Timestamp of display manager handoff (process start or explicit mark).
    handoff_time: Instant,
    /// Recorded milestone timestamps.
    milestones: Vec<(RenderMilestone, Instant)>,
    /// Whether the probe has been finalized (first focusable reached).
    finalized: bool,
}

impl RenderBudgetProbe {
    /// Create a new probe, recording the current time as handoff.
    pub fn new() -> Self {
        Self {
            handoff_time: Instant::now(),
            milestones: Vec::new(),
            finalized: false,
        }
    }

    /// Create a probe with an explicit handoff timestamp (for testing or when
    /// handoff occurred before probe creation).
    #[cfg(test)]
    pub fn with_handoff(handoff_time: Instant) -> Self {
        Self {
            handoff_time,
            milestones: Vec::new(),
            finalized: false,
        }
    }

    /// Record a milestone timestamp.
    pub fn mark(&mut self, milestone: RenderMilestone) {
        if !self.finalized {
            self.milestones.push((milestone, Instant::now()));
            if milestone == RenderMilestone::FirstFocusable {
                self.finalized = true;
            }
        }
    }

    /// Record a milestone with an explicit timestamp (for testing).
    #[cfg(test)]
    pub fn mark_at(&mut self, milestone: RenderMilestone, time: Instant) {
        if !self.finalized {
            self.milestones.push((milestone, time));
            if milestone == RenderMilestone::FirstFocusable {
                self.finalized = true;
            }
        }
    }

    /// Total elapsed time from handoff to first focusable, in milliseconds.
    /// Returns None if first focusable hasn't been marked yet.
    pub fn elapsed_ms(&self) -> Option<u64> {
        self.milestones
            .iter()
            .find(|(m, _)| *m == RenderMilestone::FirstFocusable)
            .map(|(_, t)| t.duration_since(self.handoff_time).as_millis() as u64)
    }

    /// Time spent between two consecutive milestones, in milliseconds.
    /// Returns None if either milestone isn't recorded.
    #[cfg(test)]
    pub fn segment_ms(&self, from: RenderMilestone, to: RenderMilestone) -> Option<u64> {
        let from_time = self.milestones.iter().find(|(m, _)| *m == from).map(|(_, t)| t);
        let to_time = self.milestones.iter().find(|(m, _)| *m == to).map(|(_, t)| t);
        match (from_time, to_time) {
            (Some(f), Some(t)) => Some(t.duration_since(*f).as_millis() as u64),
            _ => None,
        }
    }

    /// Whether the measured time-to-interactive is within the render budget.
    pub fn within_budget(&self) -> bool {
        match self.elapsed_ms() {
            Some(ms) => ms <= RENDER_BUDGET_MS,
            None => false,
        }
    }

    /// BL3532: whether the measured time-to-interactive is within the software-mode budget.
    /// Software mode (no DRM device) has a tighter 500 ms budget; the boot fade does not count.
    pub fn within_software_budget(&self) -> bool {
        match self.elapsed_ms() {
            Some(ms) => ms <= SOFTWARE_BUDGET_MS,
            None => false,
        }
    }

    /// BL3532: log each segment between consecutive milestones so we can see where time goes.
    /// Returns a string like "Handoff→WallpaperDecoded: 120 ms, WallpaperDecoded→UserTilesRendered: 80 ms, ..."
    pub fn segment_summary(&self) -> String {
        let mut parts = Vec::new();
        for w in self.milestones.windows(2) {
            let (from_m, from_t) = &w[0];
            let (to_m, to_t) = &w[1];
            let ms = to_t.duration_since(*from_t).as_millis();
            parts.push(format!("{:?}→{:?}: {} ms", from_m, to_m, ms));
        }
        parts.join(", ")
    }

    /// Whether a regression exceeds the threshold that blocks merge.
    /// `baseline_ms` is the previously-measured time-to-interactive.
    /// Returns true if the current measurement exceeds baseline by more than the threshold.
    #[cfg(test)]
    pub fn regression_blocks_merge(&self, baseline_ms: u64) -> bool {
        match self.elapsed_ms() {
            Some(current) => current > baseline_ms + REGRESSION_THRESHOLD_MS,
            None => false,
        }
    }

    /// The number of milestones recorded.
    #[cfg(test)]
    pub fn milestone_count(&self) -> usize {
        self.milestones.len()
    }

    /// Whether the probe has been finalized (first focusable marked).
    #[cfg(test)]
    pub fn is_finalized(&self) -> bool {
        self.finalized
    }

    /// Get all recorded milestones as a slice.
    #[cfg(test)]
    pub fn milestones(&self) -> &[(RenderMilestone, Instant)] {
        &self.milestones
    }
}

impl Default for RenderBudgetProbe {
    fn default() -> Self {
        Self::new()
    }
}

// ---------------------------------------------------------------------------
// BL3519 Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod bl3519_tests {
    use super::*;
    use std::time::Duration;

    #[test]
    fn bl3519_render_budget_is_800ms() {
        assert_eq!(RENDER_BUDGET_MS, 800,
            "BL3519: render budget must be 800 ms per spec");
    }

    #[test]
    fn bl3519_regression_threshold_is_50ms() {
        assert_eq!(REGRESSION_THRESHOLD_MS, 50,
            "BL3519: regression threshold must be 50 ms per spec");
    }

    #[test]
    fn bl3519_probe_starts_unfinalized() {
        let probe = RenderBudgetProbe::new();
        assert!(!probe.is_finalized(), "BL3519: new probe must not be finalized");
        assert_eq!(probe.milestone_count(), 0);
        assert_eq!(probe.elapsed_ms(), None);
    }

    #[test]
    fn bl3519_within_budget_passes_under_800ms() {
        let handoff = Instant::now();
        let mut probe = RenderBudgetProbe::with_handoff(handoff);
        // Simulate milestones completing in 700 ms total
        probe.mark_at(RenderMilestone::WallpaperDecoded, handoff + Duration::from_millis(200));
        probe.mark_at(RenderMilestone::UserTilesRendered, handoff + Duration::from_millis(400));
        probe.mark_at(RenderMilestone::A11yReady, handoff + Duration::from_millis(600));
        probe.mark_at(RenderMilestone::FirstFocusable, handoff + Duration::from_millis(700));
        assert!(probe.within_budget(),
            "BL3519: 700 ms must be within 800 ms budget");
        assert_eq!(probe.elapsed_ms(), Some(700));
    }

    #[test]
    fn bl3519_exceeding_budget_fails_over_800ms() {
        let handoff = Instant::now();
        let mut probe = RenderBudgetProbe::with_handoff(handoff);
        // Simulate milestones completing in 900 ms total (over budget)
        probe.mark_at(RenderMilestone::WallpaperDecoded, handoff + Duration::from_millis(250));
        probe.mark_at(RenderMilestone::UserTilesRendered, handoff + Duration::from_millis(500));
        probe.mark_at(RenderMilestone::A11yReady, handoff + Duration::from_millis(750));
        probe.mark_at(RenderMilestone::FirstFocusable, handoff + Duration::from_millis(900));
        assert!(!probe.within_budget(),
            "BL3519: 900 ms must exceed 800 ms budget");
        assert_eq!(probe.elapsed_ms(), Some(900));
    }

    #[test]
    fn bl3519_exactly_at_budget_passes() {
        let handoff = Instant::now();
        let mut probe = RenderBudgetProbe::with_handoff(handoff);
        probe.mark_at(RenderMilestone::FirstFocusable, handoff + Duration::from_millis(800));
        assert!(probe.within_budget(),
            "BL3519: exactly 800 ms must pass (<= budget)");
    }

    #[test]
    fn bl3519_regression_within_threshold_does_not_block() {
        let handoff = Instant::now();
        let mut probe = RenderBudgetProbe::with_handoff(handoff);
        // Baseline was 700 ms, current is 740 ms (40 ms regression < 50 ms threshold)
        probe.mark_at(RenderMilestone::FirstFocusable, handoff + Duration::from_millis(740));
        assert!(!probe.regression_blocks_merge(700),
            "BL3519: 40 ms regression must not block merge (threshold 50 ms)");
    }

    #[test]
    fn bl3519_regression_exceeding_threshold_blocks() {
        let handoff = Instant::now();
        let mut probe = RenderBudgetProbe::with_handoff(handoff);
        // Baseline was 700 ms, current is 760 ms (60 ms regression > 50 ms threshold)
        probe.mark_at(RenderMilestone::FirstFocusable, handoff + Duration::from_millis(760));
        assert!(probe.regression_blocks_merge(700),
            "BL3519: 60 ms regression must block merge (threshold 50 ms)");
    }

    #[test]
    fn bl3519_regression_exactly_at_threshold_does_not_block() {
        let handoff = Instant::now();
        let mut probe = RenderBudgetProbe::with_handoff(handoff);
        // Baseline was 700 ms, current is 750 ms (exactly 50 ms regression)
        probe.mark_at(RenderMilestone::FirstFocusable, handoff + Duration::from_millis(750));
        assert!(!probe.regression_blocks_merge(700),
            "BL3519: exactly 50 ms regression must not block (> threshold required)");
    }

    #[test]
    fn bl3519_segment_timing_wallpaper_to_tiles() {
        let handoff = Instant::now();
        let mut probe = RenderBudgetProbe::with_handoff(handoff);
        probe.mark_at(RenderMilestone::WallpaperDecoded, handoff + Duration::from_millis(200));
        probe.mark_at(RenderMilestone::UserTilesRendered, handoff + Duration::from_millis(450));
        probe.mark_at(RenderMilestone::FirstFocusable, handoff + Duration::from_millis(700));
        assert_eq!(probe.segment_ms(RenderMilestone::WallpaperDecoded, RenderMilestone::UserTilesRendered),
            Some(250), "BL3519: wallpaper-to-tiles segment must be 250 ms");
    }

    #[test]
    fn bl3519_segment_missing_milestone_returns_none() {
        let handoff = Instant::now();
        let mut probe = RenderBudgetProbe::with_handoff(handoff);
        probe.mark_at(RenderMilestone::FirstFocusable, handoff + Duration::from_millis(700));
        assert_eq!(probe.segment_ms(RenderMilestone::WallpaperDecoded, RenderMilestone::UserTilesRendered),
            None, "BL3519: missing milestones must return None");
    }

    #[test]
    fn bl3519_finalize_stops_recording() {
        let handoff = Instant::now();
        let mut probe = RenderBudgetProbe::with_handoff(handoff);
        probe.mark_at(RenderMilestone::FirstFocusable, handoff + Duration::from_millis(700));
        assert!(probe.is_finalized());
        // Attempting to mark after finalization should be ignored
        probe.mark_at(RenderMilestone::A11yReady, handoff + Duration::from_millis(800));
        assert_eq!(probe.milestone_count(), 1,
            "BL3519: marks after FirstFocusable must be ignored");
    }

    #[test]
    fn bl3519_100ms_sync_io_exceeds_budget() {
        // This test simulates the CI scenario: adding 100 ms synchronous I/O
        // to a 750 ms baseline pushes total to 850 ms, exceeding 800 ms budget.
        let handoff = Instant::now();
        let mut probe = RenderBudgetProbe::with_handoff(handoff);
        // Normal init takes 750 ms
        probe.mark_at(RenderMilestone::WallpaperDecoded, handoff + Duration::from_millis(200));
        probe.mark_at(RenderMilestone::UserTilesRendered, handoff + Duration::from_millis(450));
        // 100 ms synchronous I/O added here
        probe.mark_at(RenderMilestone::A11yReady, handoff + Duration::from_millis(650));
        probe.mark_at(RenderMilestone::FirstFocusable, handoff + Duration::from_millis(850));
        assert!(!probe.within_budget(),
            "BL3519: 850 ms (750 + 100 ms sync I/O) must exceed 800 ms budget");
        assert!(probe.regression_blocks_merge(750),
            "BL3519: 100 ms regression from 750 ms baseline must block merge");
    }

    #[test]
    fn bl3519_deferred_io_passes_budget() {
        // After deferring the 100 ms I/O, init completes in 750 ms again.
        let handoff = Instant::now();
        let mut probe = RenderBudgetProbe::with_handoff(handoff);
        probe.mark_at(RenderMilestone::WallpaperDecoded, handoff + Duration::from_millis(200));
        probe.mark_at(RenderMilestone::UserTilesRendered, handoff + Duration::from_millis(450));
        probe.mark_at(RenderMilestone::A11yReady, handoff + Duration::from_millis(550));
        probe.mark_at(RenderMilestone::FirstFocusable, handoff + Duration::from_millis(750));
        assert!(probe.within_budget(),
            "BL3519: 750 ms (deferred I/O) must be within 800 ms budget");
        assert!(!probe.regression_blocks_merge(750),
            "BL3519: no regression must not block merge");
    }

    #[test]
    fn bl3519_a11y_available_before_focusable() {
        // Verify a11y milestone is recorded before first focusable.
        let handoff = Instant::now();
        let mut probe = RenderBudgetProbe::with_handoff(handoff);
        probe.mark_at(RenderMilestone::A11yReady, handoff + Duration::from_millis(500));
        probe.mark_at(RenderMilestone::FirstFocusable, handoff + Duration::from_millis(700));
        let a11y_time = probe.milestones()
            .iter()
            .find(|(m, _)| *m == RenderMilestone::A11yReady)
            .map(|(_, t)| *t);
        let focusable_time = probe.milestones()
            .iter()
            .find(|(m, _)| *m == RenderMilestone::FirstFocusable)
            .map(|(_, t)| *t);
        assert!(a11y_time.is_some() && focusable_time.is_some());
        assert!(a11y_time.unwrap() <= focusable_time.unwrap(),
            "BL3519: a11y must be ready before or at first focusable");
    }

    #[test]
    fn bl3519_elapsed_without_focusable_returns_none() {
        let handoff = Instant::now();
        let mut probe = RenderBudgetProbe::with_handoff(handoff);
        probe.mark_at(RenderMilestone::WallpaperDecoded, handoff + Duration::from_millis(200));
        probe.mark_at(RenderMilestone::A11yReady, handoff + Duration::from_millis(500));
        assert_eq!(probe.elapsed_ms(), None,
            "BL3519: elapsed_ms must return None without FirstFocusable");
        assert!(!probe.within_budget(),
            "BL3519: unfinalized probe must not be within budget");
    }
}