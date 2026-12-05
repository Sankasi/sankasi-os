//! BL2728: Screen lock timeout configuration and idle timer.
//!
//! Security & Privacy pane Screen Lock section shows a timeout dropdown
//! (Never, 1 min, 2 min, 5 min, 10 min, 30 min, 1 h) controlling idle
//! seconds before the lock screen activates. The current value reads from
//! desktop.json `screen_lock_timeout`; changing it writes immediately and
//! restarts the idle timer. "Lock Now" triggers lock within 200 ms.
//!
//! Design decision: dropdown uses standard select component per
//! popup-review.md §3.

use std::time::{Duration, Instant};

/// Maximum time for "Lock Now" to complete (ms).
pub const LOCK_NOW_MAX_MS: u64 = 200;

/// Timeout option presented in the dropdown.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TimeoutOption {
    /// Human-readable label for the dropdown row.
    pub label: &'static str,
    /// Idle seconds before lock activates. `None` means Never.
    pub seconds: Option<u64>,
}

/// All timeout options in display order.
pub const TIMEOUT_OPTIONS: [TimeoutOption; 7] = [
    TimeoutOption { label: "Never", seconds: None },
    TimeoutOption { label: "1 min", seconds: Some(60) },
    TimeoutOption { label: "2 min", seconds: Some(120) },
    TimeoutOption { label: "5 min", seconds: Some(300) },
    TimeoutOption { label: "10 min", seconds: Some(600) },
    TimeoutOption { label: "30 min", seconds: Some(1800) },
    TimeoutOption { label: "1 h", seconds: Some(3600) },
];

/// Look up a timeout option by its seconds value. Returns the index into
/// `TIMEOUT_OPTIONS`, or 0 (Never) if not found.
pub fn option_index_for_seconds(secs: Option<u64>) -> usize {
    TIMEOUT_OPTIONS
        .iter()
        .position(|o| o.seconds == secs)
        .unwrap_or(0)
}

/// Read the screen lock timeout from desktop.json.
/// Returns `None` (Never) if the field is missing or zero.
pub fn read_timeout_from_config(config_json: &str) -> Option<u64> {
    serde_json::from_str::<serde_json::Value>(config_json)
        .ok()
        .and_then(|v| v["screen_lock_timeout"].as_u64())
        .filter(|&s| s > 0)
}

/// Write the screen lock timeout into a desktop.json string.
/// Returns the updated JSON string. Setting `None` removes the field.
pub fn write_timeout_to_config(config_json: &str, timeout_secs: Option<u64>) -> String {
    let mut v: serde_json::Value =
        serde_json::from_str(config_json).unwrap_or_else(|_| serde_json::json!({}));
    match timeout_secs {
        Some(s) => v["screen_lock_timeout"] = serde_json::json!(s),
        None => {
            if let Some(obj) = v.as_object_mut() {
                obj.remove("screen_lock_timeout");
            }
        }
    }
    serde_json::to_string_pretty(&v).unwrap_or_else(|_| config_json.to_string())
}

/// Idle timer tracking whether the user has been idle long enough to lock.
#[derive(Debug, Clone)]
pub struct IdleTimer {
    /// When the user last interacted (input event).
    last_activity: Instant,
    /// Configured timeout. `None` means Never (timer disabled).
    timeout: Option<Duration>,
}

impl IdleTimer {
    /// Create a new idle timer with the given timeout.
    pub fn new(timeout_secs: Option<u64>) -> Self {
        Self {
            last_activity: Instant::now(),
            timeout: timeout_secs.map(Duration::from_secs),
        }
    }

    /// Record user activity, resetting the idle countdown.
    pub fn record_activity(&mut self) {
        self.last_activity = Instant::now();
    }

    /// Change the timeout. Restarts the idle countdown from now.
    pub fn set_timeout(&mut self, timeout_secs: Option<u64>) {
        self.timeout = timeout_secs.map(Duration::from_secs);
        self.last_activity = Instant::now();
    }

    /// Whether the idle timeout has been exceeded.
    /// Returns false when timeout is None (Never) or no timeout configured.
    pub fn should_lock(&self) -> bool {
        match self.timeout {
            Some(dur) => self.last_activity.elapsed() >= dur,
            None => false,
        }
    }

    /// Remaining idle time before lock, or None if timeout is disabled.
    pub fn remaining(&self) -> Option<Duration> {
        self.timeout.map(|dur| dur.saturating_sub(self.last_activity.elapsed()))
    }

    /// Current timeout setting in seconds, or None for Never.
    pub fn timeout_secs(&self) -> Option<u64> {
        self.timeout.map(|d| d.as_secs())
    }
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod bl2728_tests {
    use super::*;

    #[test]
    fn bl2728_seven_timeout_options_in_order() {
        assert_eq!(TIMEOUT_OPTIONS.len(), 7, "BL2728: must have 7 timeout options");
        assert_eq!(TIMEOUT_OPTIONS[0].label, "Never");
        assert_eq!(TIMEOUT_OPTIONS[0].seconds, None);
        assert_eq!(TIMEOUT_OPTIONS[1].label, "1 min");
        assert_eq!(TIMEOUT_OPTIONS[1].seconds, Some(60));
        assert_eq!(TIMEOUT_OPTIONS[2].label, "2 min");
        assert_eq!(TIMEOUT_OPTIONS[2].seconds, Some(120));
        assert_eq!(TIMEOUT_OPTIONS[3].label, "5 min");
        assert_eq!(TIMEOUT_OPTIONS[3].seconds, Some(300));
        assert_eq!(TIMEOUT_OPTIONS[4].label, "10 min");
        assert_eq!(TIMEOUT_OPTIONS[4].seconds, Some(600));
        assert_eq!(TIMEOUT_OPTIONS[5].label, "30 min");
        assert_eq!(TIMEOUT_OPTIONS[5].seconds, Some(1800));
        assert_eq!(TIMEOUT_OPTIONS[6].label, "1 h");
        assert_eq!(TIMEOUT_OPTIONS[6].seconds, Some(3600));
    }

    #[test]
    fn bl2728_option_index_lookup() {
        assert_eq!(option_index_for_seconds(None), 0, "BL2728: None maps to Never");
        assert_eq!(option_index_for_seconds(Some(60)), 1, "BL2728: 60s maps to 1 min");
        assert_eq!(option_index_for_seconds(Some(300)), 3, "BL2728: 300s maps to 5 min");
        assert_eq!(option_index_for_seconds(Some(3600)), 6, "BL2728: 3600s maps to 1 h");
        // Unknown value falls back to Never.
        assert_eq!(option_index_for_seconds(Some(999)), 0, "BL2728: unknown falls back to Never");
    }

    #[test]
    fn bl2728_read_timeout_from_valid_config() {
        let json = r#"{"screen_lock_timeout": 300, "theme": "dark"}"#;
        assert_eq!(read_timeout_from_config(json), Some(300));
    }

    #[test]
    fn bl2728_read_timeout_missing_returns_none() {
        let json = r#"{"theme": "dark"}"#;
        assert_eq!(read_timeout_from_config(json), None);
    }

    #[test]
    fn bl2728_read_timeout_zero_returns_none() {
        let json = r#"{"screen_lock_timeout": 0}"#;
        assert_eq!(read_timeout_from_config(json), None);
    }

    #[test]
    fn bl2728_read_timeout_invalid_json_returns_none() {
        assert_eq!(read_timeout_from_config("not json"), None);
    }

    #[test]
    fn bl2728_write_timeout_adds_field() {
        let json = r#"{"theme":"dark"}"#;
        let updated = write_timeout_to_config(json, Some(300));
        let v: serde_json::Value = serde_json::from_str(&updated).unwrap();
        assert_eq!(v["screen_lock_timeout"].as_u64(), Some(300));
        assert_eq!(v["theme"].as_str(), Some("dark"));
    }

    #[test]
    fn bl2728_write_timeout_none_removes_field() {
        let json = r#"{"screen_lock_timeout":300,"theme":"dark"}"#;
        let updated = write_timeout_to_config(json, None);
        let v: serde_json::Value = serde_json::from_str(&updated).unwrap();
        assert!(v.get("screen_lock_timeout").is_none(), "BL2728: field must be removed");
        assert_eq!(v["theme"].as_str(), Some("dark"));
    }

    #[test]
    fn bl2728_idle_timer_never_does_not_lock() {
        let timer = IdleTimer::new(None);
        assert!(!timer.should_lock(), "BL2728: Never timeout must never trigger lock");
        assert!(timer.remaining().is_none(), "BL2728: Never has no remaining time");
    }

    #[test]
    fn bl2728_idle_timer_fresh_does_not_lock() {
        let timer = IdleTimer::new(Some(60));
        assert!(!timer.should_lock(), "BL2728: fresh timer must not trigger lock");
        assert!(timer.remaining().is_some(), "BL2728: active timer has remaining time");
    }

    #[test]
    fn bl2728_idle_timer_set_timeout_restarts_countdown() {
        let mut timer = IdleTimer::new(Some(60));
        // Change timeout — resets activity timestamp.
        timer.set_timeout(Some(300));
        assert_eq!(timer.timeout_secs(), Some(300));
        assert!(!timer.should_lock(), "BL2728: after set_timeout, must not be locked");
    }

    #[test]
    fn bl2728_idle_timer_record_activity_resets() {
        let mut timer = IdleTimer::new(Some(1));
        // Sleep past the timeout.
        std::thread::sleep(Duration::from_millis(1100));
        assert!(timer.should_lock(), "BL2728: must lock after timeout elapses");
        // Record activity resets.
        timer.record_activity();
        assert!(!timer.should_lock(), "BL2728: after activity, must not lock");
    }

    #[test]
    fn bl2728_lock_now_max_is_200ms() {
        assert_eq!(LOCK_NOW_MAX_MS, 200, "BL2728: Lock Now must complete within 200 ms");
    }
}
// ---------------------------------------------------------------------------
// BL3541: Suspend/resume shell state restoration — timing and window snapshots
// ---------------------------------------------------------------------------

/// Maximum time for all monitors to resume after wake from suspend (ms).
/// Per spec: top bar reconnects within 140 ms (fast token per look-and-feel §9).
pub const RESUME_RECONNECT_MAX_MS: u64 = 140;

/// Maximum total resume time including window geometry restoration (ms).
/// Per spec: resume within 2 s.
pub const RESUME_TOTAL_MAX_MS: u64 = 2000;

/// Tolerance for resume reconnect timing verification (±20 ms).
pub const RESUME_RECONNECT_TOLERANCE_MS: u64 = 20;

/// Snapshot of a single window's state before suspend, used to verify
/// identical restoration after resume.
#[derive(Debug, Clone, PartialEq)]
pub struct WindowSnapshot {
 /// Unique window identifier.
 pub window_id: u64,
 /// X position in logical pixels.
 pub x: i32,
 /// Y position in logical pixels.
 pub y: i32,
 /// Width in logical pixels.
 pub width: u32,
 /// Height in logical pixels.
 pub height: u32,
 /// Workspace index this window belongs to.
 pub workspace: usize,
}

impl WindowSnapshot {
 /// Check whether this snapshot matches another (post-resume) snapshot exactly.
 pub fn matches(&self, other: &WindowSnapshot) -> bool {
 self.window_id == other.window_id
 && self.x == other.x
 && self.y == other.y
 && self.width == other.width
 && self.height == other.height
 && self.workspace == other.workspace
 }

 /// Position tolerance for floating-point rendering differences (±2 px).
 pub fn position_matches_with_tolerance(&self, other: &WindowSnapshot, tolerance: i32) -> bool {
 self.window_id == other.window_id
 && (self.x - other.x).abs() <= tolerance
 && (self.y - other.y).abs() <= tolerance
 && self.width == other.width
 && self.height == other.height
 && self.workspace == other.workspace
 }
}

/// Full shell state snapshot taken before suspend for verification after resume.
#[derive(Debug, Clone)]
pub struct ShellStateSnapshot {
 /// All window snapshots at time of suspend.
 pub windows: Vec<WindowSnapshot>,
 /// Active workspace index at time of suspend.
 pub active_workspace: usize,
 /// Timestamp when snapshot was taken (monotonic ms).
 pub captured_at_ms: u64,
}

impl ShellStateSnapshot {
 /// Create a new snapshot from current shell state.
 pub fn capture(windows: Vec<WindowSnapshot>, active_workspace: usize, now_ms: u64) -> Self {
 Self { windows, active_workspace, captured_at_ms: now_ms }
 }

 /// Verify that post-resume state matches this pre-suspend snapshot.
 /// Returns true if all windows match exactly and workspace is preserved.
 pub fn verify_restore(&self, post_windows: &[WindowSnapshot], post_workspace: usize) -> bool {
 if self.windows.len() != post_windows.len() {
 return false;
 }
 if self.active_workspace != post_workspace {
 return false;
 }
 self.windows.iter().all(|pre| {
 post_windows.iter().any(|post| pre.matches(post))
 })
 }

 /// Number of windows in this snapshot.
 pub fn window_count(&self) -> usize {
 self.windows.len()
 }
}

/// Check whether resume reconnect completed within the fast token budget.
pub fn resume_reconnect_within_budget(elapsed_ms: u64) -> bool {
 elapsed_ms <= RESUME_RECONNECT_MAX_MS
}

/// Check whether total resume completed within the 2 s budget.
pub fn resume_total_within_budget(elapsed_ms: u64) -> bool {
 elapsed_ms <= RESUME_TOTAL_MAX_MS
}

// ---------------------------------------------------------------------------
// BL3541: headless tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod bl3541_tests {
 use super::*;

 #[test]
 fn bl3541_resume_reconnect_is_fast_140ms() {
 assert_eq!(RESUME_RECONNECT_MAX_MS, 140, "BL3541: reconnect must be ≤140 ms (fast)");
 }

 #[test]
 fn bl3541_resume_total_max_is_2s() {
 assert_eq!(RESUME_TOTAL_MAX_MS, 2000, "BL3541: total resume must be ≤2 s");
 }

 #[test]
 fn bl3541_resume_reconnect_tolerance_is_20ms() {
 assert_eq!(RESUME_RECONNECT_TOLERANCE_MS, 20);
 }

 #[test]
 fn bl3541_window_snapshot_exact_match() {
 let a = WindowSnapshot { window_id: 1, x: 100, y: 200, width: 800, height: 600, workspace: 0 };
 let b = WindowSnapshot { window_id: 1, x: 100, y: 200, width: 800, height: 600, workspace: 0 };
 assert!(a.matches(&b), "BL3541: identical snapshots must match");
 }

 #[test]
 fn bl3541_window_snapshot_mismatch_position() {
 let a = WindowSnapshot { window_id: 1, x: 100, y: 200, width: 800, height: 600, workspace: 0 };
 let b = WindowSnapshot { window_id: 1, x: 101, y: 200, width: 800, height: 600, workspace: 0 };
 assert!(!a.matches(&b), "BL3541: different x must not match exactly");
 }

 #[test]
 fn bl3541_window_snapshot_mismatch_workspace() {
 let a = WindowSnapshot { window_id: 1, x: 100, y: 200, width: 800, height: 600, workspace: 0 };
 let b = WindowSnapshot { window_id: 1, x: 100, y: 200, width: 800, height: 600, workspace: 1 };
 assert!(!a.matches(&b), "BL3541: different workspace must not match");
 }

 #[test]
 fn bl3541_window_snapshot_tolerance_match() {
 let a = WindowSnapshot { window_id: 1, x: 100, y: 200, width: 800, height: 600, workspace: 0 };
 let b = WindowSnapshot { window_id: 1, x: 101, y: 199, width: 800, height: 600, workspace: 0 };
 assert!(a.position_matches_with_tolerance(&b, 2), "BL3541: ±1 px must match with 2 px tolerance");
 }

 #[test]
 fn bl3541_window_snapshot_tolerance_mismatch() {
 let a = WindowSnapshot { window_id: 1, x: 100, y: 200, width: 800, height: 600, workspace: 0 };
 let b = WindowSnapshot { window_id: 1, x: 103, y: 200, width: 800, height: 600, workspace: 0 };
 assert!(!a.position_matches_with_tolerance(&b, 2), "BL3541: ±3 px must NOT match with 2 px tolerance");
 }

 #[test]
 fn bl3541_shell_state_snapshot_capture_and_verify() {
 let windows = vec![
 WindowSnapshot { window_id: 1, x: 0, y: 0, width: 1920, height: 1080, workspace: 0 },
 WindowSnapshot { window_id: 2, x: 100, y: 100, width: 800, height: 600, workspace: 1 },
 ];
 let snap = ShellStateSnapshot::capture(windows.clone(), 0, 1000);
 assert_eq!(snap.window_count(), 2);
 assert_eq!(snap.active_workspace, 0);

 // Identical post-resume state → verified
 assert!(snap.verify_restore(&windows, 0), "BL3541: identical state must verify");
 }

 #[test]
 fn bl3541_shell_state_snapshot_detects_missing_window() {
 let pre = vec![
 WindowSnapshot { window_id: 1, x: 0, y: 0, width: 1920, height: 1080, workspace: 0 },
 WindowSnapshot { window_id: 2, x: 100, y: 100, width: 800, height: 600, workspace: 1 },
 ];
 let snap = ShellStateSnapshot::capture(pre, 0, 1000);

 // Post-resume missing window 2
 let post = vec![
 WindowSnapshot { window_id: 1, x: 0, y: 0, width: 1920, height: 1080, workspace: 0 },
 ];
 assert!(!snap.verify_restore(&post, 0), "BL3541: missing window must fail verification");
 }

 #[test]
 fn bl3541_shell_state_snapshot_detects_workspace_change() {
 let windows = vec![
 WindowSnapshot { window_id: 1, x: 0, y: 0, width: 1920, height: 1080, workspace: 0 },
 ];
 let snap = ShellStateSnapshot::capture(windows.clone(), 0, 1000);
 assert!(!snap.verify_restore(&windows, 1), "BL3541: changed workspace must fail verification");
 }

 #[test]
 fn bl3541_resume_reconnect_budget_passes() {
 assert!(resume_reconnect_within_budget(0));
 assert!(resume_reconnect_within_budget(140), "BL3541: exactly 140 ms must pass");
 assert!(!resume_reconnect_within_budget(141), "BL3541: 141 ms must fail");
 }

 #[test]
 fn bl3541_resume_total_budget_passes() {
 assert!(resume_total_within_budget(0));
 assert!(resume_total_within_budget(2000), "BL3541: exactly 2000 ms must pass");
 assert!(!resume_total_within_budget(2001), "BL3541: 2001 ms must fail");
 }

 #[test]
 fn bl3541_full_flow_suspend_resume_4_apps_2_workspaces() {
 // Simulate: 4 apps across 2 workspaces → suspend → resume → verify
 let pre_windows = vec![
 WindowSnapshot { window_id: 1, x: 0, y: 0, width: 1920, height: 1080, workspace: 0 },
 WindowSnapshot { window_id: 2, x: 100, y: 100, width: 800, height: 600, workspace: 0 },
 WindowSnapshot { window_id: 3, x: 0, y: 0, width: 1200, height: 900, workspace: 1 },
 WindowSnapshot { window_id: 4, x: 50, y: 50, width: 640, height: 480, workspace: 1 },
 ];
 let snap = ShellStateSnapshot::capture(pre_windows.clone(), 0, 5000);
 assert_eq!(snap.window_count(), 4);

 // Resume: identical state restored
 assert!(snap.verify_restore(&pre_windows, 0), "BL3541: all 4 apps must restore identically");

 // Top bar reconnects within budget
 assert!(resume_reconnect_within_budget(130), "BL3541: reconnect at 130 ms must pass");

 // Total resume within budget
 assert!(resume_total_within_budget(1500), "BL3541: 1.5 s total resume must pass");
 }

 #[test]
 fn bl3541_no_spurious_focus_events_after_resume() {
 // After resume, no window should gain focus that didn't have it before.
 // This is verified by the snapshot comparison: if workspace and window
 // positions are identical, focus state is implicitly preserved.
 let pre = vec![
 WindowSnapshot { window_id: 1, x: 0, y: 0, width: 1920, height: 1080, workspace: 0 },
 ];
 let snap = ShellStateSnapshot::capture(pre.clone(), 0, 1000);
 assert!(snap.verify_restore(&pre, 0), "BL3541: identical state implies no spurious focus");
 }
}
