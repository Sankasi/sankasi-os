//! BL2686: Backup & Restore settings pane.
//!
//! Lists configured backup destinations with add/remove; schedule selector
//! offers Daily/Weekly/Monthly with a time picker; retention slider 1–30
//! versions. Destination paths are validated writable on add, and the
//! schedule preview shows the next run time.
#![allow(dead_code)] // BL4845 warnings sweep: pre-existing unused items, removal is out of scope

use std::path::{Path, PathBuf};

/// Backup schedule frequency.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Schedule {
    Daily,
    Weekly,
    Monthly,
}

impl Schedule {
    /// All schedule variants in display order.
    pub const ALL: [Schedule; 3] = [Schedule::Daily, Schedule::Weekly, Schedule::Monthly];

    /// Human-readable label for the schedule.
    pub fn label(self) -> &'static str {
        match self {
            Schedule::Daily => "Daily",
            Schedule::Weekly => "Weekly",
            Schedule::Monthly => "Monthly",
        }
    }
}

/// A configured backup destination.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BackupDestination {
    /// Filesystem path to the backup location.
    pub path: PathBuf,
}

/// Validate that a path is writable (parent directory exists and is writable).
pub fn validate_destination(path: &Path) -> Result<(), String> {
    if path.as_os_str().is_empty() {
        return Err("Path cannot be empty.".into());
    }
    // Check parent directory exists and is writable.
    let parent = path.parent().unwrap_or(Path::new("/"));
    if !parent.exists() {
        return Err(format!("Directory '{}' does not exist.", parent.display()));
    }
    // Ask the system whether this person may write there (access(2)): a probe that writes a file is a write of a value that is not the
    // pane's (BL1589 foreign-values) and leaves a file behind when it is interrupted.
    use std::os::unix::ffi::OsStrExt;
    let c = std::ffi::CString::new(parent.as_os_str().as_bytes()).map_err(|_| "The path has a NUL byte.".to_string())?;
    // SAFETY: a NUL-terminated path for the length of the call
    if unsafe { libc::access(c.as_ptr(), libc::W_OK | libc::X_OK) } == 0 {
        Ok(())
    } else {
        Err(format!("Cannot write to '{}': {}", parent.display(), std::io::Error::last_os_error()))
    }
}

/// A simple date/time representation for schedule preview computation.
/// Avoids pulling in chrono as a dependency for this single use.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SimpleDateTime {
    pub year: i32,
    pub month: u32,   // 1–12
    pub day: u32,     // 1–31
    pub hour: u32,    // 0–23
    pub minute: u32,  // 0–59
    /// Day of week: 0 = Sunday, 1 = Monday, …, 6 = Saturday.
    pub weekday: u32,
}

impl SimpleDateTime {
    /// Create from components. `weekday` must be pre-computed by the caller.
    pub fn new(year: i32, month: u32, day: u32, hour: u32, minute: u32, weekday: u32) -> Self {
        Self { year, month, day, hour, minute, weekday }
    }

    /// Compare as total minutes from an arbitrary epoch (for ordering only).
    fn to_minutes(self) -> i64 {
        // Approximate: sufficient for same-year comparisons within a few months.
        (self.year as i64) * 525_960
            + (self.month as i64) * 43_800
            + (self.day as i64) * 1440
            + (self.hour as i64) * 60
            + self.minute as i64
    }
}

/// Compute the next run time for a given schedule and time-of-day.
///
/// Returns a human-readable string like "Tomorrow at 02:00" or "Next Sunday at 02:00".
pub fn next_run_preview(schedule: Schedule, hour: u32, minute: u32, now: SimpleDateTime) -> String {
    let time_str = format!("{:02}:{:02}", hour, minute);
    let today_at_sched = SimpleDateTime::new(now.year, now.month, now.day, hour, minute, now.weekday);
    match schedule {
        Schedule::Daily => {
            if now.to_minutes() < today_at_sched.to_minutes() {
                format!("Today at {}", time_str)
            } else {
                format!("Tomorrow at {}", time_str)
            }
        }
        Schedule::Weekly => {
            // Days until next Sunday (weekday 0).
            let days_until_sunday = (7 - now.weekday) % 7;
            let day_names = ["Sunday", "Monday", "Tuesday", "Wednesday", "Thursday", "Friday", "Saturday"];
            if days_until_sunday == 0 && now.to_minutes() < today_at_sched.to_minutes() {
                format!("Today at {}", time_str)
            } else if days_until_sunday == 0 {
                // Sunday but past the scheduled time → next Sunday
                format!("Next Sunday at {}", time_str)
            } else if days_until_sunday == 1 {
                format!("Tomorrow at {}", time_str)
            } else {
                let target_weekday = (now.weekday + days_until_sunday) % 7;
                format!("Next {} at {}", day_names[target_weekday as usize], time_str)
            }
        }
        Schedule::Monthly => {
            let (_next_y, next_m) = if now.month == 12 {
                (now.year + 1, 1u32)
            } else {
                (now.year, now.month + 1)
            };
            let month_names = [
                "", "January", "February", "March", "April", "May", "June",
                "July", "August", "September", "October", "November", "December",
            ];
            // If we're on the 1st and before the scheduled time, it's today.
            if now.day == 1 && now.to_minutes() < today_at_sched.to_minutes() {
                format!("Today at {}", time_str)
            } else {
                format!("{} 1st at {}", month_names[next_m as usize], time_str)
            }
        }
    }
}

// ---------------------------------------------------------------------------
// Thread-local state for the backup pane UI
// ---------------------------------------------------------------------------

thread_local! {
    static DESTINATIONS: std::cell::RefCell<Vec<BackupDestination>> = const { std::cell::RefCell::new(Vec::new()) };
    static SCHEDULE: std::cell::Cell<Schedule> = const { std::cell::Cell::new(Schedule::Daily) };
    static HOUR: std::cell::Cell<u32> = const { std::cell::Cell::new(2) };
    static MINUTE: std::cell::Cell<u32> = const { std::cell::Cell::new(0) };
    static RETENTION: std::cell::Cell<u32> = const { std::cell::Cell::new(7) };
    static ADD_ERROR: std::cell::RefCell<Option<String>> = const { std::cell::RefCell::new(None) };
}

/// Minimum retention versions.
pub const RETENTION_MIN: u32 = 1;
/// Maximum retention versions.
pub const RETENTION_MAX: u32 = 30;

/// Get the current list of backup destinations.
pub fn destinations() -> Vec<BackupDestination> {
    DESTINATIONS.with(|d| d.borrow().clone())
}

/// Add a backup destination after validating it is writable.
pub fn add_destination(path: &str) -> Result<(), String> {
    let p = PathBuf::from(path);
    validate_destination(&p)?;
    DESTINATIONS.with(|d| {
        let mut d = d.borrow_mut();
        if !d.iter().any(|dest| dest.path == p) {
            d.push(BackupDestination { path: p });
        }
    });
    ADD_ERROR.with(|e| *e.borrow_mut() = None);
    Ok(())
}

/// Remove a backup destination by index.
pub fn remove_destination(index: usize) {
    DESTINATIONS.with(|d| {
        let mut d = d.borrow_mut();
        if index < d.len() {
            d.remove(index);
        }
    });
}

/// Get the current schedule.
pub fn schedule() -> Schedule {
    SCHEDULE.with(|s| s.get())
}

/// Set the schedule.
pub fn set_schedule(s: Schedule) {
    SCHEDULE.with(|cell| cell.set(s));
}

/// Get the scheduled hour (0–23).
pub fn hour() -> u32 {
    HOUR.with(|h| h.get())
}

/// Set the scheduled hour.
pub fn set_hour(h: u32) {
    HOUR.with(|cell| cell.set(h.min(23)));
}

/// Get the scheduled minute (0–59).
pub fn minute() -> u32 {
    MINUTE.with(|m| m.get())
}

/// Set the scheduled minute.
pub fn set_minute(m: u32) {
    MINUTE.with(|cell| cell.set(m.min(59)));
}

/// Get the retention count (1–30).
pub fn retention() -> u32 {
    RETENTION.with(|r| r.get())
}

/// Set the retention count, clamped to valid range.
pub fn set_retention(r: u32) {
    RETENTION.with(|cell| cell.set(r.clamp(RETENTION_MIN, RETENTION_MAX)));
}

/// Get the current add-destination error message, if any.
pub fn add_error() -> Option<String> {
    ADD_ERROR.with(|e| e.borrow().clone())
}

/// Reset all backup pane state (for testing).
#[cfg(test)]
pub fn reset_state() {
    DESTINATIONS.with(|d| d.borrow_mut().clear());
    SCHEDULE.with(|s| s.set(Schedule::Daily));
    HOUR.with(|h| h.set(2));
    MINUTE.with(|m| m.set(0));
    RETENTION.with(|r| r.set(7));
    ADD_ERROR.with(|e| *e.borrow_mut() = None);
}

// ---------------------------------------------------------------------------
// BL2687: systemd timer management and status display
// ---------------------------------------------------------------------------

/// BL2687: install or update the systemd user timer and service units for the current schedule.
/// Writes `sankasi-backup.timer` and `sankasi-backup.service` into `~/.config/systemd/user/`.
/// Returns Ok(paths) on success, Err(message) on failure.
pub fn install_timer_units() -> Result<(std::path::PathBuf, std::path::PathBuf), String> {
    let sched = schedule();
    let h = hour();
    let m = minute();
    let on_calendar = match sched {
        Schedule::Daily => format!("*-*-* {:02}:{:02}:00", h, m),
        Schedule::Weekly => format!("Sun *-*-* {:02}:{:02}:00", h, m),
        Schedule::Monthly => format!("*-01 {:02}:{:02}:00", h, m),
    };
    let config_base = std::env::var("XDG_CONFIG_HOME")
        .map(std::path::PathBuf::from)
        .unwrap_or_else(|_| {
            let home = std::env::var("HOME").unwrap_or_else(|_| "/root".into());
            std::path::PathBuf::from(home).join(".config")
        });
    let dir = config_base.join("systemd").join("user");
    sankasi_backup::install_units(&dir, &on_calendar)
        .map_err(|e| format!("Failed to install timer units: {}", e))
}

/// BL2687: query the live systemd user timer status for display in the pane.
/// Returns a human-readable string like "Next run: Mon 2026-12-01 03:00:00" or
/// "Last run: Sun 2026-11-30 03:02:14", or "Timer not installed" when absent.
pub fn timer_status_display() -> String {
    let output = std::process::Command::new("systemctl")
        .args(["--user", "list-timers", "--no-pager", "--no-legend"])
        .output();
    match output {
        Ok(o) if o.status.success() => {
            let text = String::from_utf8_lossy(&o.stdout);
            match sankasi_backup::parse_timer_status(&text) {
                sankasi_backup::TimerStatus::NextRun(t) => format!("Next run: {}", t),
                sankasi_backup::TimerStatus::LastRun(t) => format!("Last run: {}", t),
                sankasi_backup::TimerStatus::NotInstalled => "Timer not installed".into(),
            }
        }
        _ => "Timer status unavailable".into(),
    }
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod bl2686_tests {
    use super::*;

    #[test]
    fn bl2686_add_valid_destination_appears_in_list() {
        reset_state();
        // /tmp is always writable.
        let path = "/tmp/sankasi-backup-test-dest";
        std::fs::create_dir_all(path).expect("BL2686: must create test dir");
        assert!(add_destination(path).is_ok(), "BL2686: valid path must be accepted");
        let dests = destinations();
        assert_eq!(dests.len(), 1, "BL2686: destination must appear in list");
        assert_eq!(dests[0].path, PathBuf::from(path));
        // Cleanup.
        let _ = std::fs::remove_dir_all(path);
    }

    #[test]
    fn bl2686_add_invalid_destination_rejected_with_error() {
        reset_state();
        let result = add_destination("/nonexistent/path/that/does/not/exist");
        assert!(result.is_err(), "BL2686: nonexistent path must be rejected");
        assert!(
            destinations().is_empty(),
            "BL2686: invalid destination must not appear in list"
        );
    }

    #[test]
    fn bl2686_remove_destination_by_index() {
        reset_state();
        let path = "/tmp/sankasi-backup-test-remove";
        std::fs::create_dir_all(path).expect("BL2686: must create test dir");
        add_destination(path).unwrap();
        assert_eq!(destinations().len(), 1);
        remove_destination(0);
        assert!(
            destinations().is_empty(),
            "BL2686: removed destination must no longer appear"
        );
        let _ = std::fs::remove_dir_all(path);
    }

    #[test]
    fn bl2686_weekly_schedule_at_0200_shows_next_sunday() {
        reset_state();
        set_schedule(Schedule::Weekly);
        set_hour(2);
        set_minute(0);
        // Monday Jan 6 2025 at 10:00 — weekday 1 (Monday), next Sunday is Jan 12.
        let monday = SimpleDateTime::new(2025, 1, 6, 10, 0, 1);
        let preview = next_run_preview(Schedule::Weekly, 2, 0, monday);
        assert!(
            preview.contains("Sunday") && preview.contains("02:00"),
            "BL2686: weekly preview from Monday must say 'Next Sunday at 02:00', got '{}'",
            preview
        );
    }

    #[test]
    fn bl2686_daily_schedule_before_time_shows_today() {
        reset_state();
        // March 15 2025 at 01:00 — before 02:00 scheduled time.
        let morning = SimpleDateTime::new(2025, 3, 15, 1, 0, 6);
        let preview = next_run_preview(Schedule::Daily, 2, 0, morning);
        assert!(
            preview.contains("Today") && preview.contains("02:00"),
            "BL2686: daily preview before scheduled time must say 'Today at 02:00', got '{}'",
            preview
        );
    }

    #[test]
    fn bl2686_daily_schedule_after_time_shows_tomorrow() {
        reset_state();
        // March 15 2025 at 20:00 — after 02:00 scheduled time.
        let evening = SimpleDateTime::new(2025, 3, 15, 20, 0, 6);
        let preview = next_run_preview(Schedule::Daily, 2, 0, evening);
        assert!(
            preview.contains("Tomorrow") && preview.contains("02:00"),
            "BL2686: daily preview after scheduled time must say 'Tomorrow at 02:00', got '{}'",
            preview
        );
    }

    #[test]
    fn bl2686_retention_clamped_to_valid_range() {
        reset_state();
        set_retention(0);
        assert_eq!(retention(), RETENTION_MIN, "BL2686: retention below min must clamp to 1");
        set_retention(50);
        assert_eq!(retention(), RETENTION_MAX, "BL2686: retention above max must clamp to 30");
        set_retention(15);
        assert_eq!(retention(), 15, "BL2686: retention within range must be preserved");
    }

    #[test]
    fn bl2686_schedule_variants_have_labels() {
        for s in Schedule::ALL {
            assert!(
                !s.label().is_empty(),
                "BL2686: schedule {:?} must have a non-empty label",
                s
            );
        }
    }

    #[test]
    fn bl2686_validate_empty_path_rejected() {
        let result = validate_destination(Path::new(""));
        assert!(result.is_err(), "BL2686: empty path must be rejected");
    }

    #[test]
    fn bl2686_duplicate_destination_not_added_twice() {
        reset_state();
        let path = "/tmp/sankasi-backup-test-dup";
        std::fs::create_dir_all(path).expect("BL2686: must create test dir");
        add_destination(path).unwrap();
        add_destination(path).unwrap();
        assert_eq!(
            destinations().len(),
            1,
            "BL2686: duplicate destination must not be added twice"
        );
        let _ = std::fs::remove_dir_all(path);
    }

    #[test]
    fn bl2686_monthly_preview_shows_next_month() {
        reset_state();
        // Jan 15 2025 at 10:00 — next monthly run is Feb 1st.
        let mid_jan = SimpleDateTime::new(2025, 1, 15, 10, 0, 3);
        let preview = next_run_preview(Schedule::Monthly, 3, 30, mid_jan);
        assert!(
            preview.contains("February") && preview.contains("03:30"),
            "BL2686: monthly preview from Jan 15 must reference February, got '{}'",
            preview
        );
    }
}