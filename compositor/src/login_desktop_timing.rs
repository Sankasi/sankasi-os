//! BL2756: Login-to-desktop performance measurement.
//!
//! Measures the time from PAM authentication success to fully interactive
//! desktop (shell loaded, extensions initialized, windows restored). The
//! target is ≤ 2 seconds on the build host reference hardware per splash-v2.md §2.
//! Session restore with 10 saved windows must add ≤ 500 ms; any regression
//! > 200 ms is logged for investigation.

use std::sync::Mutex;
use std::time::Instant;

/// Maximum acceptable login-to-desktop time in milliseconds.
pub const LOGIN_TO_DESKTOP_TARGET_MS: u64 = 2000;

/// Maximum acceptable session restore overhead in milliseconds.
pub const SESSION_RESTORE_BUDGET_MS: u64 = 500;

/// Regression threshold: log a warning when restore adds more than this many ms.
pub const RESTORE_REGRESSION_THRESHOLD_MS: u64 = 200;

static TIMING: Mutex<Option<LoginDesktopTiming>> = Mutex::new(None);

/// Accumulated timing state for one login-to-desktop transition.
#[derive(Debug, Clone)]
pub struct LoginDesktopTiming {
    /// When PAM authentication succeeded.
    pub pam_success: Option<Instant>,
    /// When the desktop became fully interactive (shell + extensions + restored windows).
    pub desktop_ready: Option<Instant>,
    /// Duration of session restore (loading saved windows), if measured.
    pub session_restore_ms: Option<u64>,
    /// Number of windows restored during session restore.
    pub restored_window_count: Option<usize>,
}

impl LoginDesktopTiming {
    fn new() -> Self {
        Self {
            pam_success: None,
            desktop_ready: None,
            session_restore_ms: None,
            restored_window_count: None,
        }
    }

    /// Total login-to-desktop time in milliseconds, or None if either endpoint is missing.
    pub fn login_to_desktop_ms(&self) -> Option<u64> {
        match (self.pam_success, self.desktop_ready) {
            (Some(start), Some(end)) => Some(end.duration_since(start).as_millis() as u64),
            _ => None,
        }
    }

    /// Whether the login-to-desktop time meets the 2 s target.
    pub fn within_target(&self) -> bool {
        self.login_to_desktop_ms()
            .map(|ms| ms <= LOGIN_TO_DESKTOP_TARGET_MS)
            .unwrap_or(false)
    }

    /// Whether session restore is within the 500 ms budget.
    pub fn restore_within_budget(&self) -> bool {
        self.session_restore_ms
            .map(|ms| ms <= SESSION_RESTORE_BUDGET_MS)
            .unwrap_or(true) // no restore measured = within budget
    }

    /// Whether session restore exceeded the regression threshold (> 200 ms).
    pub fn restore_regression(&self) -> bool {
        self.session_restore_ms
            .map(|ms| ms > RESTORE_REGRESSION_THRESHOLD_MS)
            .unwrap_or(false)
    }

    /// Format a summary line for the session log.
    pub fn summary_line(&self) -> String {
        let l2d = self.login_to_desktop_ms()
            .map(|ms| format!("{}ms", ms))
            .unwrap_or_else(|| "unmeasured".into());
        let restore = self.session_restore_ms
            .map(|ms| format!("{}ms ({} wins)", ms, self.restored_window_count.unwrap_or(0)))
            .unwrap_or_else(|| "none".into());
        let target_ok = if self.within_target() { "OK" } else { "OVER" };
        let budget_ok = if self.restore_within_budget() { "OK" } else { "OVER" };
        format!(
            "BL2756 login_to_desktop={} [{}] session_restore={} [{}]",
            l2d, target_ok, restore, budget_ok
        )
    }
}

/// Record that PAM authentication succeeded. Call immediately after receiving
/// `AuthEvent::Success` from the PAM thread.
pub fn record_pam_success() {
    if let Ok(mut t) = TIMING.lock() {
        let timing = t.get_or_insert_with(LoginDesktopTiming::new);
        timing.pam_success = Some(Instant::now());
    }
}

/// Record that the desktop is fully interactive (shell loaded, extensions
/// initialized, windows restored). Call after the first complete frame is
/// presented post-login.
pub fn record_desktop_ready() {
    if let Ok(mut t) = TIMING.lock() {
        let timing = t.get_or_insert_with(LoginDesktopTiming::new);
        timing.desktop_ready = Some(Instant::now());
        // Log the summary once both endpoints are recorded.
        if timing.pam_success.is_some() {
            tracing::info!("{}", timing.summary_line());
            if !timing.within_target() {
                tracing::warn!(
                    "BL2756: login-to-desktop exceeded {}ms target",
                    LOGIN_TO_DESKTOP_TARGET_MS
                );
            }
            if timing.restore_regression() {
                tracing::warn!(
                    "BL2756: session restore {}ms exceeds {}ms regression threshold — investigate",
                    timing.session_restore_ms.unwrap_or(0),
                    RESTORE_REGRESSION_THRESHOLD_MS
                );
            }
        }
    }
}

/// Record session restore duration and window count. Call after all saved
/// windows have been spawned.
pub fn record_session_restore(duration_ms: u64, window_count: usize) {
    if let Ok(mut t) = TIMING.lock() {
        let timing = t.get_or_insert_with(LoginDesktopTiming::new);
        timing.session_restore_ms = Some(duration_ms);
        timing.restored_window_count = Some(window_count);
    }
}

/// Get a snapshot of the current timing state (for tests and diagnostics).
pub fn snapshot() -> Option<LoginDesktopTiming> {
    TIMING.lock().ok().and_then(|t| t.clone())
}

/// Reset timing state (for tests only).
#[cfg(test)]
pub fn reset() {
    if let Ok(mut t) = TIMING.lock() {
        *t = None;
    }
}

// ---------------------------------------------------------------------------
// BL2756 tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod bl2756_tests {
    use super::*;
    use std::thread;
    use std::time::Duration;

    #[test]
    fn bl2756_pam_success_and_desktop_ready_produces_timing() {
        reset();
        record_pam_success();
        thread::sleep(Duration::from_millis(50));
        record_desktop_ready();

        let snap = snapshot().expect("BL2756: timing must be recorded");
        assert!(snap.pam_success.is_some(), "BL2756: pam_success must be set");
        assert!(snap.desktop_ready.is_some(), "BL2756: desktop_ready must be set");
        let ms = snap.login_to_desktop_ms().expect("BL2756: delta must be computable");
        assert!(ms >= 40, "BL2756: delta must reflect sleep, got {}ms", ms);
        assert!(ms < 500, "BL2756: delta must be reasonable, got {}ms", ms);
        reset();
    }

    #[test]
    fn bl2756_within_target_for_fast_login() {
        reset();
        record_pam_success();
        // Simulate a fast login (< 2 s).
        record_desktop_ready();

        let snap = snapshot().expect("BL2756: timing must exist");
        assert!(snap.within_target(), "BL2756: instant login must be within 2s target");
        reset();
    }

    #[test]
    fn bl2756_session_restore_within_budget_but_regression() {
        reset();
        record_session_restore(300, 5);

        let snap = snapshot().expect("BL2756: timing must exist");
        assert_eq!(snap.session_restore_ms, Some(300));
        assert_eq!(snap.restored_window_count, Some(5));
        assert!(snap.restore_within_budget(), "BL2756: 300ms must be within 500ms budget");
        assert!(snap.restore_regression(), "BL2756: 300ms must exceed 200ms regression threshold");
        reset();
    }

    #[test]
    fn bl2756_session_restore_under_threshold_not_regression() {
        reset();
        record_session_restore(150, 3);

        let snap = snapshot().expect("BL2756: timing must exist");
        assert!(snap.restore_within_budget(), "BL2756: 150ms must be within 500ms budget");
        assert!(!snap.restore_regression(), "BL2756: 150ms must not exceed 200ms regression threshold");
        reset();
    }

    #[test]
    fn bl2756_session_restore_over_budget_detected() {
        reset();
        record_session_restore(600, 10);

        let snap = snapshot().expect("BL2756: timing must exist");
        assert!(!snap.restore_within_budget(), "BL2756: 600ms must exceed 500ms budget");
        assert!(snap.restore_regression(), "BL2756: 600ms must exceed 200ms regression threshold");
        reset();
    }

    #[test]
    fn bl2756_no_restore_is_within_budget() {
        reset();
        record_pam_success();
        record_desktop_ready();

        let snap = snapshot().expect("BL2756: timing must exist");
        assert!(snap.restore_within_budget(), "BL2756: no restore must be within budget");
        assert!(!snap.restore_regression(), "BL2756: no restore must not be a regression");
        reset();
    }

    #[test]
    fn bl2756_summary_line_format() {
        reset();
        record_pam_success();
        record_session_restore(250, 4);
        record_desktop_ready();

        let snap = snapshot().expect("BL2756: timing must exist");
        let line = snap.summary_line();
        assert!(line.contains("BL2756"), "BL2756: summary must contain tag");
        assert!(line.contains("login_to_desktop="), "BL2756: summary must contain login time");
        assert!(line.contains("session_restore="), "BL2756: summary must contain restore time");
        assert!(line.contains("4 wins"), "BL2756: summary must contain window count");
        reset();
    }

    #[test]
    fn bl2756_constants_match_spec() {
        assert_eq!(LOGIN_TO_DESKTOP_TARGET_MS, 2000, "BL2756: target must be 2000ms per spec");
        assert_eq!(SESSION_RESTORE_BUDGET_MS, 500, "BL2756: restore budget must be 500ms per spec");
        assert_eq!(RESTORE_REGRESSION_THRESHOLD_MS, 200, "BL2756: regression threshold must be 200ms per spec");
    }
}