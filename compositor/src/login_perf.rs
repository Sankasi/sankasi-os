//! BL2756: Login-to-desktop performance tracking.
//!
//! Measures time from PAM success to fully interactive desktop (shell loaded,
//! extensions initialized, windows restored). Target: ≤ 2 seconds on the build host
//! reference hardware. Session restore with 10 saved windows adds ≤ 500 ms.
//! Regressions > 200 ms are flagged for investigation.
//!
//! Design decision: 2 s target ensures perceived instant login per
//! splash-v2.md §2 transition timing.

use std::time::{Duration, Instant};

/// Maximum allowed login-to-desktop time (PAM success → desktop-ready).
pub const LOGIN_TO_DESKTOP_TARGET_MS: u64 = 2000;

/// Maximum additional time session restore may add for 10 saved windows.
pub const SESSION_RESTORE_BUDGET_MS: u64 = 500;

/// Regression threshold: any increase over baseline exceeding this is flagged.
pub const REGRESSION_THRESHOLD_MS: u64 = 200;

/// Number of saved windows the session restore budget is calibrated for.
pub const SESSION_RESTORE_WINDOW_COUNT: usize = 10;

/// Per-window restore budget derived from the total budget and window count.
pub const PER_WINDOW_RESTORE_BUDGET_MS: u64 = SESSION_RESTORE_BUDGET_MS / SESSION_RESTORE_WINDOW_COUNT as u64;

/// Phases of the login-to-desktop timeline.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LoginPhase {
    /// PAM authentication succeeded.
    PamSuccess,
    /// Shell/extensions initialization started.
    ShellInit,
    /// Session restore started (opening saved windows).
    SessionRestoreStart,
    /// Session restore completed.
    SessionRestoreDone,
    /// Desktop is fully interactive (all phases complete).
    DesktopReady,
}

/// Tracks timestamps for each login phase to compute elapsed durations.
#[derive(Debug, Clone)]
pub struct LoginTimeline {
    /// When PAM success was recorded.
    pam_success: Option<Instant>,
    /// When shell init started.
    shell_init: Option<Instant>,
    /// When session restore started.
    session_restore_start: Option<Instant>,
    /// When session restore completed.
    session_restore_done: Option<Instant>,
    /// When desktop became fully interactive.
    desktop_ready: Option<Instant>,
}

impl LoginTimeline {
    /// Create a new empty timeline.
    pub fn new() -> Self {
        Self {
            pam_success: None,
            shell_init: None,
            session_restore_start: None,
            session_restore_done: None,
            desktop_ready: None,
        }
    }

    /// Record a phase timestamp. Returns the elapsed time since PAM success
    /// if PAM success has already been recorded, or None otherwise.
    pub fn record(&mut self, phase: LoginPhase) -> Option<Duration> {
        let now = Instant::now();
        match phase {
            LoginPhase::PamSuccess => self.pam_success = Some(now),
            LoginPhase::ShellInit => self.shell_init = Some(now),
            LoginPhase::SessionRestoreStart => self.session_restore_start = Some(now),
            LoginPhase::SessionRestoreDone => self.session_restore_done = Some(now),
            LoginPhase::DesktopReady => self.desktop_ready = Some(now),
        }
        self.pam_success.map(|p| now.duration_since(p))
    }

    /// Total login-to-desktop time (PAM success → desktop ready).
    /// Returns None if either endpoint hasn't been recorded.
    pub fn total_login_time(&self) -> Option<Duration> {
        match (self.pam_success, self.desktop_ready) {
            (Some(start), Some(end)) => Some(end.duration_since(start)),
            _ => None,
        }
    }

    /// Session restore duration (start → done).
    /// Returns None if either endpoint hasn't been recorded.
    pub fn session_restore_time(&self) -> Option<Duration> {
        match (self.session_restore_start, self.session_restore_done) {
            (Some(start), Some(end)) => Some(end.duration_since(start)),
            _ => None,
        }
    }

    /// Whether the total login time meets the ≤ 2 s target.
    pub fn meets_target(&self) -> bool {
        self.total_login_time()
            .map(|d| d.as_millis() as u64 <= LOGIN_TO_DESKTOP_TARGET_MS)
            .unwrap_or(false)
    }

    /// Whether session restore is within the ≤ 500 ms budget.
    pub fn restore_within_budget(&self) -> bool {
        self.session_restore_time()
            .map(|d| d.as_millis() as u64 <= SESSION_RESTORE_BUDGET_MS)
            .unwrap_or(true) // no restore = within budget
    }

    /// Check if a measured duration exceeds the regression threshold relative
    /// to a baseline. Returns true if `measured - baseline > REGRESSION_THRESHOLD_MS`.
    pub fn is_regression(measured_ms: u64, baseline_ms: u64) -> bool {
        measured_ms.saturating_sub(baseline_ms) > REGRESSION_THRESHOLD_MS
    }

    /// Validate that a per-window restore time is within the per-window budget.
    pub fn per_window_within_budget(window_count: usize, total_restore_ms: u64) -> bool {
        if window_count == 0 {
            return true;
        }
        let budget = PER_WINDOW_RESTORE_BUDGET_MS * window_count as u64;
        total_restore_ms <= budget
    }
}

impl Default for LoginTimeline {
    fn default() -> Self {
        Self::new()
    }
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod bl2756_tests {
    use super::*;

    #[test]
    fn bl2756_login_target_is_2_seconds() {
        assert_eq!(
            LOGIN_TO_DESKTOP_TARGET_MS, 2000,
            "BL2756: login-to-desktop target must be 2000 ms"
        );
    }

    #[test]
    fn bl2756_session_restore_budget_is_500ms_for_10_windows() {
        assert_eq!(
            SESSION_RESTORE_BUDGET_MS, 500,
            "BL2756: session restore budget must be 500 ms"
        );
        assert_eq!(
            SESSION_RESTORE_WINDOW_COUNT, 10,
            "BL2756: budget calibrated for 10 windows"
        );
        assert_eq!(
            PER_WINDOW_RESTORE_BUDGET_MS, 50,
            "BL2756: per-window budget must be 50 ms"
        );
    }

    #[test]
    fn bl2756_regression_threshold_is_200ms() {
        assert_eq!(
            REGRESSION_THRESHOLD_MS, 200,
            "BL2756: regression threshold must be 200 ms"
        );
    }

    #[test]
    fn bl2756_timeline_records_phases_and_computes_total() {
        let mut tl = LoginTimeline::new();
        assert!(tl.total_login_time().is_none(), "BL2756: no time before recording");

        tl.record(LoginPhase::PamSuccess);
        // Simulate some work.
        std::thread::sleep(Duration::from_millis(10));
        tl.record(LoginPhase::ShellInit);
        std::thread::sleep(Duration::from_millis(10));
        tl.record(LoginPhase::SessionRestoreStart);
        std::thread::sleep(Duration::from_millis(10));
        tl.record(LoginPhase::SessionRestoreDone);
        std::thread::sleep(Duration::from_millis(10));
        tl.record(LoginPhase::DesktopReady);

        let total = tl.total_login_time().expect("BL2756: total should be available");
        assert!(
            total.as_millis() >= 30,
            "BL2756: total login time must reflect elapsed sleep: {:?}",
            total
        );
        assert!(
            tl.meets_target(),
            "BL2756: ~40 ms login must meet 2 s target"
        );
    }

    #[test]
    fn bl2756_session_restore_time_is_measured() {
        let mut tl = LoginTimeline::new();
        tl.record(LoginPhase::PamSuccess);
        tl.record(LoginPhase::SessionRestoreStart);
        std::thread::sleep(Duration::from_millis(20));
        tl.record(LoginPhase::SessionRestoreDone);

        let restore = tl.session_restore_time().expect("BL2756: restore time should be available");
        assert!(
            restore.as_millis() >= 15,
            "BL2756: restore time must reflect elapsed sleep: {:?}",
            restore
        );
        assert!(
            tl.restore_within_budget(),
            "BL2756: ~20 ms restore must be within 500 ms budget"
        );
    }

    #[test]
    fn bl2756_meets_target_returns_false_when_over_2s() {
        // Construct a timeline where we manually set instants to simulate > 2 s.
        let mut tl = LoginTimeline::new();
        let base = Instant::now();
        tl.pam_success = Some(base);
        tl.desktop_ready = Some(base + Duration::from_millis(2500));
        assert!(
            !tl.meets_target(),
            "BL2756: 2500 ms must exceed 2000 ms target"
        );
    }

    #[test]
    fn bl2756_restore_within_budget_returns_false_when_over_500ms() {
        let mut tl = LoginTimeline::new();
        let base = Instant::now();
        tl.session_restore_start = Some(base);
        tl.session_restore_done = Some(base + Duration::from_millis(600));
        assert!(
            !tl.restore_within_budget(),
            "BL2756: 600 ms restore must exceed 500 ms budget"
        );
    }

    #[test]
    fn bl2756_is_regression_detects_threshold_exceedance() {
        assert!(
            !LoginTimeline::is_regression(1800, 1700),
            "BL2756: 100 ms increase must not be a regression"
        );
        assert!(
            LoginTimeline::is_regression(2000, 1700),
            "BL2756: 300 ms increase must be a regression (> 200 ms)"
        );
        assert!(
            !LoginTimeline::is_regression(1900, 1700),
            "BL2756: exactly 200 ms increase must not be a regression"
        );
        assert!(
            LoginTimeline::is_regression(1901, 1700),
            "BL2756: 201 ms increase must be a regression"
        );
    }

    #[test]
    fn bl2756_per_window_budget_scales_with_window_count() {
        assert!(
            LoginTimeline::per_window_within_budget(10, 500),
            "BL2756: 10 windows × 50 ms = 500 ms budget, exactly at limit"
        );
        assert!(
            !LoginTimeline::per_window_within_budget(10, 501),
            "BL2756: 501 ms for 10 windows exceeds budget"
        );
        assert!(
            LoginTimeline::per_window_within_budget(5, 250),
            "BL2756: 5 windows × 50 ms = 250 ms budget"
        );
        assert!(
            LoginTimeline::per_window_within_budget(0, 0),
            "BL2756: zero windows always within budget"
        );
    }

    #[test]
    fn bl2756_timeline_default_is_empty() {
        let tl = LoginTimeline::default();
        assert!(tl.total_login_time().is_none());
        assert!(tl.session_restore_time().is_none());
        assert!(!tl.meets_target(), "BL2756: empty timeline must not meet target");
        assert!(tl.restore_within_budget(), "BL2756: no restore is within budget");
    }

    #[test]
    fn bl2756_record_returns_elapsed_since_pam() {
        let mut tl = LoginTimeline::new();
        // Before PAM success, record returns None.
        assert!(tl.record(LoginPhase::ShellInit).is_none());

        tl.record(LoginPhase::PamSuccess);
        std::thread::sleep(Duration::from_millis(10));
        let elapsed = tl.record(LoginPhase::DesktopReady);
        assert!(elapsed.is_some(), "BL2756: record after PAM must return elapsed");
        assert!(
            elapsed.unwrap().as_millis() >= 5,
            "BL2756: elapsed must reflect sleep"
        );
    }
}