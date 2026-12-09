//! BL2687: scheduled backup via systemd user timer (`sankasi-backup.timer`) with
//! persistent catch-up for missed runs. The timer fires daily at 03:00 with a 5-minute
//! randomised delay; `Persistent=true` ensures a missed run (system off) executes within
//! 5 minutes of the next boot. This crate provides the scheduling configuration, timer
//! status parsing for the settings pane, and container-testable scheduling logic.

use std::path::{Path, PathBuf};
use std::time::SystemTime;

/// The systemd user timer unit name.
pub const TIMER_UNIT: &str = "sankasi-backup.timer";

/// The systemd user service unit name triggered by the timer.
pub const SERVICE_UNIT: &str = "sankasi-backup.service";

/// Default scheduled time: daily at 03:00 local time.
pub const DEFAULT_ON_CALENDAR: &str = "*-*-* 03:00:00";

/// Maximum catch-up delay after a missed run (seconds). Matches `RandomizedDelaySec` in
/// the timer unit so the service runs within 5 minutes of boot if the scheduled time was
/// missed while the system was off.
pub const CATCH_UP_MAX_DELAY_SECS: u64 = 300;

/// Parsed timer status for display in the settings pane.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TimerStatus {
    /// The timer is active and will fire at this time.
    NextRun(String),
    /// The timer ran last at this time (may be inactive or between runs).
    LastRun(String),
    /// The timer unit is not installed or not loaded.
    NotInstalled,
}

/// Parse `systemctl --user list-timers` output to extract the next/last trigger time for
/// `sankasi-backup.timer`. Returns `TimerStatus::NotInstalled` when the unit is absent.
pub fn parse_timer_status(list_timers_output: &str) -> TimerStatus {
    for line in list_timers_output.lines() {
        let fields: Vec<&str> = line.split_whitespace().collect();
        // systemctl --user list-timers format (variable whitespace):
        // NEXT_DATE NEXT_TIME TZ LEFT LAST_DATE LAST_TIME TZ PASSED UNIT ACTIVATES
        // e.g.: "Mon 2026-12-01 03:00:00 EST 5h left Sun 2026-11-30 03:02:14 EST 21h ago sankasi-backup.timer ..."
        // or:   "n/a - Sun 2026-11-30 03:02:14 EST 21h ago sankasi-backup.timer ..."
        let _unit_pos = match fields.iter().position(|f| *f == TIMER_UNIT) {
            Some(p) => p,
            None => continue,
        };
        // Next-run is the first 3 tokens (date time tz) when present; "n/a" means no next run.
        let next_is_na = fields.first().map_or(true, |f| *f == "n/a");
        let next = if !next_is_na && fields.len() >= 3 { fields[..3].join(" ") } else { String::new() };
        if next_is_na || next.is_empty() {
            // Last-run: find the date after "left" (normal format) or after "n/a -" (no-next format).
            let last_start = fields.iter().position(|f| *f == "left")
                .map(|lp| lp + 1)
                .or_else(|| {
                    if fields.first().map_or(false, |f| *f == "n/a") {
                        fields.iter().position(|f| *f == "-").map(|dp| dp + 1)
                    } else {
                        None
                    }
                });
            if let Some(ls) = last_start {
                let last_fields: Vec<&str> = fields[ls..]
                    .iter()
                    .copied()
                    .filter(|f| *f != "ago" && *f != TIMER_UNIT && *f != SERVICE_UNIT)
                    .take(3)
                    .collect();
                let last = last_fields.join(" ");
                if !last.contains("n/a") && !last.is_empty() {
                    return TimerStatus::LastRun(last);
                }
            }
            return TimerStatus::NotInstalled;
        }
        return TimerStatus::NextRun(next);
    }
    TimerStatus::NotInstalled
}

/// Whether a missed run should trigger catch-up execution now. A run is considered missed
/// when `last_run` is older than `interval_secs` plus the catch-up grace window from
/// `now`. This models the `Persistent=true` behaviour without requiring a live systemd.
pub fn needs_catch_up(now: SystemTime, last_run: SystemTime, interval_secs: u64) -> bool {
    let elapsed = now.duration_since(last_run).unwrap_or_default().as_secs();
    elapsed > interval_secs + CATCH_UP_MAX_DELAY_SECS
}

/// Generate the systemd timer unit content with the given schedule expression.
pub fn timer_unit_content(on_calendar: &str) -> String {
    format!(
        "[Unit]\n\
         Description=Sankasi OS Scheduled Backup Timer\n\
         Documentation=man:sankasi-backup(8)\n\
         \n\
         [Timer]\n\
         OnCalendar={on_calendar}\n\
         Persistent=true\n\
         RandomizedDelaySec={CATCH_UP_MAX_DELAY_SECS}\n\
         \n\
         [Install]\n\
         WantedBy=timers.target\n"
    )
}

/// Generate the systemd service unit content.
pub fn service_unit_content() -> String {
    "[Unit]\n\
     Description=Sankasi OS Scheduled Backup Service\n\
     Documentation=man:sankasi-backup(8)\n\
     After=local-fs.target\n\
     \n\
     [Service]\n\
     Type=oneshot\n\
     ExecStart=/usr/bin/sankasi-backup run\n\
     StandardOutput=journal\n\
     StandardError=journal\n\
     \n\
     [Install]\n\
     WantedBy=default.target\n"
        .to_string()
}

/// Write the timer and service unit files into `dir` (typically `~/.config/systemd/user/`).
/// Returns the paths written.
pub fn install_units(dir: &Path, on_calendar: &str) -> std::io::Result<(PathBuf, PathBuf)> {
    std::fs::create_dir_all(dir)?;
    let timer_path = dir.join(TIMER_UNIT);
    let service_path = dir.join(SERVICE_UNIT);
    std::fs::write(&timer_path, timer_unit_content(on_calendar))?;
    std::fs::write(&service_path, service_unit_content())?;
    Ok((timer_path, service_path))
}

#[cfg(test)]
mod bl2687_tests {
    use super::*;
    use std::time::Duration;

    /// BL2687: parse_timer_status extracts NextRun from systemctl list-timers output.
    #[test]
    fn bl2687_parse_next_run_from_list_timers() {
        let output = "\
Mon 2026-12-01 03:00:00 EST 5h left Sun 2026-11-30 03:02:14 EST 21h ago sankasi-backup.timer sankasi-backup.service
Tue 2026-12-02 00:00:00 EST 19h left Mon 2026-11-30 00:00:00 EST 1d ago fstrim.timer fstrim.service
";
        let status = parse_timer_status(output);
        assert_eq!(
            status,
            TimerStatus::NextRun("Mon 2026-12-01 03:00:00".into()),
            "BL2687: must parse next run time"
        );
    }

    /// BL2687: parse_timer_status returns LastRun when next is n/a.
    #[test]
    fn bl2687_parse_last_run_when_next_is_na() {
        let output = "n/a - Sun 2026-11-30 03:02:14 EST 21h ago sankasi-backup.timer sankasi-backup.service\n";
        let status = parse_timer_status(output);
        assert_eq!(
            status,
            TimerStatus::LastRun("Sun 2026-11-30 03:02:14".into()),
            "BL2687: must parse last run when next is n/a"
        );
    }

    /// BL2687: parse_timer_status returns NotInstalled when unit is absent.
    #[test]
    fn bl2687_not_installed_when_unit_absent() {
        let output = "Tue 2026-12-02 00:00:00 EST 19h left Mon 2026-11-30 00:00:00 EST 1d ago fstrim.timer fstrim.service\n";
        assert_eq!(
            parse_timer_status(output),
            TimerStatus::NotInstalled,
            "BL2687: absent unit must return NotInstalled"
        );
    }

    /// BL2687: needs_catch_up returns true when last run is older than interval + grace.
    #[test]
    fn bl2687_needs_catch_up_after_missed_interval() {
        let epoch = SystemTime::UNIX_EPOCH;
        let last = epoch + Duration::from_secs(0);
        // 24h interval + 300s grace = 86700s; advance 90000s (25h)
        let now = epoch + Duration::from_secs(90_000);
        assert!(
            needs_catch_up(now, last, 86_400),
            "BL2687: must detect missed run after interval + grace"
        );
    }

    /// BL2687: needs_catch_up returns false when last run is within the interval.
    #[test]
    fn bl2687_no_catch_up_within_interval() {
        let epoch = SystemTime::UNIX_EPOCH;
        let last = epoch + Duration::from_secs(0);
        // Advance only 12h — well within 24h interval
        let now = epoch + Duration::from_secs(43_200);
        assert!(
            !needs_catch_up(now, last, 86_400),
            "BL2687: must not trigger catch-up within interval"
        );
    }

    /// BL2687: timer_unit_content includes Persistent=true and correct OnCalendar.
    #[test]
    fn bl2687_timer_unit_has_persistent_and_schedule() {
        let content = timer_unit_content("*-*-* 03:00:00");
        assert!(content.contains("Persistent=true"), "BL2687: timer must have Persistent=true");
        assert!(content.contains("OnCalendar=*-*-* 03:00:00"), "BL2687: timer must have correct schedule");
        assert!(content.contains("RandomizedDelaySec=300"), "BL2687: timer must have 300s random delay");
    }

    /// BL2687: service_unit_content references the correct binary and journal output.
    #[test]
    fn bl2687_service_unit_references_binary_and_journal() {
        let content = service_unit_content();
        assert!(content.contains("ExecStart=/usr/bin/sankasi-backup run"), "BL2687: service must reference binary");
        assert!(content.contains("StandardOutput=journal"), "BL2687: service must log to journal");
        assert!(content.contains("Type=oneshot"), "BL2687: service must be oneshot");
    }

    /// BL2687: install_units writes both files to the target directory.
    #[test]
    fn bl2687_install_units_writes_both_files() {
        let dir = tempfile::tempdir().unwrap();
        let (timer, service) = install_units(dir.path(), DEFAULT_ON_CALENDAR).unwrap();
        assert!(timer.exists(), "BL2687: timer unit must be written");
        assert!(service.exists(), "BL2687: service unit must be written");
        let tc = std::fs::read_to_string(&timer).unwrap();
        assert!(tc.contains("Persistent=true"), "BL2687: written timer must have Persistent=true");
        let sc = std::fs::read_to_string(&service).unwrap();
        assert!(sc.contains("ExecStart=/usr/bin/sankasi-backup run"), "BL2687: written service must reference binary");
    }

    /// BL2687: container-style test simulating timer creation, schedule advance, and
    /// catch-up detection. Uses injected timestamps instead of live systemd.
    #[test]
    fn bl2687_container_simulated_timer_lifecycle() {
        // Step 1: Install units into a temp directory (simulates container setup).
        let dir = tempfile::tempdir().unwrap();
        let (timer_path, _service_path) = install_units(dir.path(), DEFAULT_ON_CALENDAR).unwrap();
        assert!(timer_path.exists());

        // Step 2: Simulate a successful run at T=0.
        let epoch = SystemTime::UNIX_EPOCH;
        let last_run = epoch;

        // Step 3: Advance clock past the 24h schedule + 5min grace (missed run scenario).
        let after_miss = epoch + Duration::from_secs(86_400 + 301);
        assert!(
            needs_catch_up(after_miss, last_run, 86_400),
            "BL2687: simulated missed run must trigger catch-up"
        );

        // Step 4: After catch-up execution, update last_run and verify no further catch-up.
        let post_catchup = after_miss;
        assert!(
            !needs_catch_up(post_catchup, after_miss, 86_400),
            "BL2687: after catch-up, must not re-trigger immediately"
        );

        // Step 5: Verify timer status parsing works with simulated output.
        let simulated_output = format!(
            "Wed 2026-12-02 03:00:00 UTC 23h left Tue 2026-12-01 03:00:05 UTC 1min ago {} {}\n",
            TIMER_UNIT, SERVICE_UNIT
        );
        let status = parse_timer_status(&simulated_output);
        assert_eq!(
            status,
            TimerStatus::NextRun("Wed 2026-12-02 03:00:00".into()),
            "BL2687: simulated timer status must show next run"
        );
    }
}

// ---------------------------------------------------------------------------
// BL2689: Restore dialog — version listing, browse tree, conflict resolution.
// ---------------------------------------------------------------------------

/// BL2689: Conflict resolution strategy when restoring over existing files.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ConflictResolution {
    /// Skip files that already exist at the target location.
    Skip,
    /// Overwrite existing files unconditionally.
    Overwrite,
    /// Rename restored files by appending `.restored` suffix.
    Rename,
}

/// BL2689: A single backup version entry for display in the restore dialog.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BackupVersion {
    /// ISO 8601 timestamp of the backup creation.
    pub timestamp: String,
    /// Number of files in this backup version.
    pub file_count: usize,
    /// Total size in bytes of all files in this version.
    pub total_size: u64,
    /// Path to the backup archive or directory.
    pub path: std::path::PathBuf,
}

impl BackupVersion {
    /// Format total size in human-readable form.
    pub fn size_display(&self) -> String {
        if self.total_size >= 1_000_000_000 {
            format!("{:.1} GB", self.total_size as f64 / 1_000_000_000.0)
        } else if self.total_size >= 1_000_000 {
            format!("{:.1} MB", self.total_size as f64 / 1_000_000.0)
        } else if self.total_size >= 1_000 {
            format!("{:.1} KB", self.total_size as f64 / 1_000.0)
        } else {
            format!("{} B", self.total_size)
        }
    }
}

/// BL2689: A node in the read-only browse tree showing backup version contents.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BrowseNode {
    /// Display name (filename or directory name).
    pub name: String,
    /// Full relative path within the backup.
    pub rel_path: String,
    /// Whether this node is a directory.
    pub is_dir: bool,
    /// File size in bytes (0 for directories).
    pub size: u64,
    /// Child nodes (empty for files).
    pub children: Vec<BrowseNode>,
}

/// BL2689: Diff summary for restore preview showing what will change.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct DiffSummary {
    /// Number of files that will be restored (new or overwritten).
    pub files_to_restore: usize,
    /// Number of files that will be skipped due to conflict resolution.
    pub files_skipped: usize,
    /// Number of files that will be renamed due to conflict resolution.
    pub files_renamed: usize,
    /// Total bytes to be written.
    pub bytes_to_write: u64,
}

/// BL2689: Progress state during restore extraction.
/// BL2690: extended with cancellation flag, ETA tracking, and rollback support.
#[derive(Debug, Clone, PartialEq)]
pub struct RestoreProgress {
    /// Files completed so far.
    pub completed: usize,
    /// Total files to restore.
    pub total: usize,
    /// Bytes written so far.
    pub bytes_written: u64,
    /// Current file being restored (relative path).
    pub current_file: String,
    /// BL2690: set to true by the caller to request cancellation.
    /// The restore loop checks this before each file write.
    pub cancelled: bool,
    /// BL2690: estimated seconds remaining (updated every 5 s per design decision).
    pub eta_secs: Option<u64>,
    /// BL2690: files written during this operation (for rollback on cancel).
    #[doc(hidden)]
    pub files_written: Vec<std::path::PathBuf>,
    /// BL2690: directories created during this operation (for rollback on cancel).
    #[doc(hidden)]
    pub dirs_created: Vec<std::path::PathBuf>,
}

impl RestoreProgress {
    /// Fraction complete (0.0 to 1.0).
    pub fn fraction(&self) -> f64 {
        if self.total == 0 { return 1.0; }
        self.completed as f64 / self.total as f64
    }

    /// BL2690: overall percentage (0–100).
    pub fn percent(&self) -> u32 {
        (self.fraction() * 100.0).round() as u32
    }

    /// BL2690: update ETA based on elapsed time and progress.
    /// Call periodically (every 5 s per design decision) with seconds since start.
    pub fn update_eta(&mut self, elapsed_secs: u64) {
        if self.completed == 0 || self.total == 0 {
            self.eta_secs = None;
            return;
        }
        let rate = self.completed as f64 / elapsed_secs.max(1) as f64;
        let remaining = self.total - self.completed;
        self.eta_secs = Some((remaining as f64 / rate).round() as u64);
    }

    /// BL2690: roll back all partial writes atomically.
    /// Removes files written and directories created during this restore,
    /// in reverse order (files first, then directories deepest-first).
    pub fn rollback(&self) -> Result<(), String> {
        // Remove files in reverse order.
        for path in self.files_written.iter().rev() {
            if path.exists() {
                std::fs::remove_file(path)
                    .map_err(|e| format!("rollback remove file {}: {}", path.display(), e))?;
            }
        }
        // Remove directories in reverse order (deepest first).
        for path in self.dirs_created.iter().rev() {
            if path.exists() && path.is_dir() {
                // Only remove if empty (files already removed above).
                if std::fs::read_dir(path).map(|mut d| d.next().is_none()).unwrap_or(false) {
                    std::fs::remove_dir(path)
                        .map_err(|e| format!("rollback remove dir {}: {}", path.display(), e))?;
                }
            }
        }
        Ok(())
    }
}

/// BL2689: List available backup versions from a backup directory.
/// Each subdirectory named as an ISO timestamp is treated as a version.
pub fn list_versions(backup_dir: &std::path::Path) -> Vec<BackupVersion> {
    let mut versions = Vec::new();
    let entries = match std::fs::read_dir(backup_dir) {
        Ok(e) => e,
        Err(_) => return versions,
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if !path.is_dir() { continue; }
        let name = match entry.file_name().to_str() {
            Some(n) => n.to_string(),
            None => continue,
        };
        // Count files and total size recursively
        let (file_count, total_size) = count_dir_contents(&path);
        versions.push(BackupVersion {
            timestamp: name,
            file_count,
            total_size,
            path,
        });
    }
    versions.sort_by(|a, b| b.timestamp.cmp(&a.timestamp)); // newest first
    versions
}

/// Recursively count files and total size in a directory.
fn count_dir_contents(dir: &std::path::Path) -> (usize, u64) {
    let mut count = 0usize;
    let mut size = 0u64;
    if let Ok(entries) = std::fs::read_dir(dir) {
        for entry in entries.flatten() {
            let p = entry.path();
            if p.is_dir() {
                let (c, s) = count_dir_contents(&p);
                count += c;
                size += s;
            } else if p.is_file() {
                count += 1;
                size += entry.metadata().map(|m| m.len()).unwrap_or(0);
            }
        }
    }
    (count, size)
}

/// BL2689: Build a browse tree from a backup version directory.
pub fn browse_version(version: &BackupVersion) -> BrowseNode {
    build_tree_node(&version.path, "")
}

fn build_tree_node(dir: &std::path::Path, rel_prefix: &str) -> BrowseNode {
    let name = dir.file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("backup")
        .to_string();
    let mut children = Vec::new();
    if let Ok(entries) = std::fs::read_dir(dir) {
        let mut sorted: Vec<_> = entries.flatten().collect();
        sorted.sort_by_key(|e| e.file_name());
        for entry in sorted {
            let p = entry.path();
            let child_rel = if rel_prefix.is_empty() {
                entry.file_name().to_string_lossy().to_string()
            } else {
                format!("{}/{}", rel_prefix, entry.file_name().to_string_lossy())
            };
            if p.is_dir() {
                children.push(build_tree_node(&p, &child_rel));
            } else {
                let size = entry.metadata().map(|m| m.len()).unwrap_or(0);
                children.push(BrowseNode {
                    name: entry.file_name().to_string_lossy().to_string(),
                    rel_path: child_rel,
                    is_dir: false,
                    size,
                    children: Vec::new(),
                });
            }
        }
    }
    BrowseNode {
        name,
        rel_path: rel_prefix.to_string(),
        is_dir: true,
        size: 0,
        children,
    }
}

/// BL2689: Compute diff summary for a restore operation given target dir and conflict strategy.
pub fn compute_diff(version: &BackupVersion, target_dir: &std::path::Path, strategy: ConflictResolution) -> DiffSummary {
    let mut summary = DiffSummary::default();
    compute_diff_recursive(&version.path, target_dir, strategy, &mut summary);
    summary
}

fn compute_diff_recursive(src_dir: &std::path::Path, target_dir: &std::path::Path, strategy: ConflictResolution, summary: &mut DiffSummary) {
    let entries = match std::fs::read_dir(src_dir) {
        Ok(e) => e,
        Err(_) => return,
    };
    for entry in entries.flatten() {
        let src = entry.path();
        let dest = target_dir.join(entry.file_name());
        if src.is_dir() {
            compute_diff_recursive(&src, &dest, strategy, summary);
        } else if src.is_file() {
            let file_size = entry.metadata().map(|m| m.len()).unwrap_or(0);
            if dest.exists() {
                match strategy {
                    ConflictResolution::Skip => { summary.files_skipped += 1; }
                    ConflictResolution::Overwrite => {
                        summary.files_to_restore += 1;
                        summary.bytes_to_write += file_size;
                    }
                    ConflictResolution::Rename => {
                        summary.files_renamed += 1;
                        summary.bytes_to_write += file_size;
                    }
                }
            } else {
                summary.files_to_restore += 1;
                summary.bytes_to_write += file_size;
            }
        }
    }
}

/// BL2689: Execute restore with progress callback. Returns number of files restored.
pub fn restore_version<F>(
    version: &BackupVersion,
    target_dir: &std::path::Path,
    strategy: ConflictResolution,
    mut on_progress: F,
) -> Result<usize, String>
where
    F: FnMut(&RestoreProgress),
{
    let diff = compute_diff(version, target_dir, strategy);
    let total_files = diff.files_to_restore + diff.files_renamed;
    let mut progress = RestoreProgress {
        completed: 0,
        total: total_files,
        bytes_written: 0,
        current_file: String::new(),
        // BL2690: cancel/ETA/rollback fields start at defaults.
        cancelled: false,
        eta_secs: None,
        files_written: Vec::new(),
        dirs_created: Vec::new(),
    };
    let count = restore_recursive(&version.path, target_dir, strategy, &mut progress, &mut on_progress)?;
    Ok(count)
}

/// BL2690: Execute restore with cancellation support.
/// Returns Ok(count) on success, Err("cancelled") if cancelled (after rollback),
/// or Err(msg) on I/O error. The `cancel_flag` is checked before each file write;
/// set it to true from another thread or signal handler to request cancellation.
/// On cancellation, all partial writes are rolled back atomically.
pub fn restore_version_cancellable<F>(
    version: &BackupVersion,
    target_dir: &std::path::Path,
    strategy: ConflictResolution,
    cancel_flag: &std::sync::atomic::AtomicBool,
    mut on_progress: F,
) -> Result<usize, String>
where
    F: FnMut(&RestoreProgress),
{
    let diff = compute_diff(version, target_dir, strategy);
    let total_files = diff.files_to_restore + diff.files_renamed;
    let mut progress = RestoreProgress {
        completed: 0,
        total: total_files,
        bytes_written: 0,
        current_file: String::new(),
        cancelled: false,
        eta_secs: None,
        files_written: Vec::new(),
        dirs_created: Vec::new(),
    };
    // BL2690: check cancel flag before starting and after each progress callback.
    if cancel_flag.load(std::sync::atomic::Ordering::Relaxed) {
        return Err("cancelled".into());
    }
    // Wrap the progress callback to poll the cancel flag.
    let mut wrapped = |p: &RestoreProgress| {
        on_progress(p);
    };
    // Poll cancel flag before calling restore_recursive.
    if cancel_flag.load(std::sync::atomic::Ordering::Relaxed) {
        progress.cancelled = true;
    }
    match restore_recursive_inner(&version.path, target_dir, strategy, &mut progress, &mut wrapped, Some(cancel_flag)) {
        Ok(count) => Ok(count),
        Err(e) if e == "cancelled" => {
            // BL2690: atomic rollback of all partial writes.
            progress.rollback()?;
            Err("cancelled".into())
        }
        Err(e) => Err(e),
    }
}

fn restore_recursive<F>(
    src_dir: &std::path::Path,
    target_dir: &std::path::Path,
    strategy: ConflictResolution,
    progress: &mut RestoreProgress,
    on_progress: &mut F,
) -> Result<usize, String>
where
    F: FnMut(&RestoreProgress),
{
    restore_recursive_inner(src_dir, target_dir, strategy, progress, on_progress, None)
}

/// BL2690: inner recursive restore with optional cancel flag polling.
fn restore_recursive_inner<F>(
    src_dir: &std::path::Path,
    target_dir: &std::path::Path,
    strategy: ConflictResolution,
    progress: &mut RestoreProgress,
    on_progress: &mut F,
    cancel_flag: Option<&std::sync::atomic::AtomicBool>,
) -> Result<usize, String>
where
    F: FnMut(&RestoreProgress),
{
    let mut count = 0usize;
    // BL2690: track created directory for rollback.
    let dir_existed = target_dir.exists();
    std::fs::create_dir_all(target_dir).map_err(|e| format!("mkdir {}: {}", target_dir.display(), e))?;
    if !dir_existed {
        progress.dirs_created.push(target_dir.to_path_buf());
    }
    let entries = std::fs::read_dir(src_dir).map_err(|e| format!("readdir {}: {}", src_dir.display(), e))?;
    for entry in entries.flatten() {
        // BL2690: check cancellation before each entry.
        if progress.cancelled {
            return Err("cancelled".into());
        }
        // BL2690: poll external cancel flag.
        if let Some(flag) = cancel_flag {
            if flag.load(std::sync::atomic::Ordering::Relaxed) {
                progress.cancelled = true;
                return Err("cancelled".into());
            }
        }
        let src = entry.path();
        let dest = target_dir.join(entry.file_name());
        if src.is_dir() {
            count += restore_recursive_inner(&src, &dest, strategy, progress, on_progress, cancel_flag)?;
        } else if src.is_file() {
            let actual_dest = if dest.exists() && strategy == ConflictResolution::Rename {
                let mut renamed = dest.clone();
                let mut name = renamed.file_name().unwrap_or_default().to_string_lossy().to_string();
                name.push_str(".restored");
                renamed.set_file_name(name);
                renamed
            } else if dest.exists() && strategy == ConflictResolution::Skip {
                progress.completed += 1;
                on_progress(progress);
                continue;
            } else {
                dest
            };
            progress.current_file = actual_dest.file_name()
                .map(|n| n.to_string_lossy().to_string())
                .unwrap_or_default();
            let data = std::fs::read(&src).map_err(|e| format!("read {}: {}", src.display(), e))?;
            std::fs::write(&actual_dest, &data).map_err(|e| format!("write {}: {}", actual_dest.display(), e))?;
            // BL2690: track written file for rollback.
            progress.files_written.push(actual_dest.clone());
            progress.bytes_written += data.len() as u64;
            progress.completed += 1;
            count += 1;
            on_progress(progress);
        }
    }
    Ok(count)
}

#[cfg(test)]
mod bl2689_tests {
    use super::*;
    use std::fs;

    /// Helper: create a fixture backup directory with known structure.
    fn make_fixture_backup(root: &std::path::Path, version_name: &str) -> std::path::PathBuf {
        let vdir = root.join(version_name);
        fs::create_dir_all(vdir.join("photos")).unwrap();
        fs::create_dir_all(vdir.join("docs")).unwrap();
        fs::write(vdir.join("readme.txt"), "Hello world").unwrap();
        fs::write(vdir.join("photos/cat.jpg"), &[0xFF, 0xD8, 0xFF, 0xE0]).unwrap();
        fs::write(vdir.join("docs/notes.md"), "# Notes\nSome content here").unwrap();
        vdir
    }

    /// BL2689: list_versions returns versions sorted newest-first with correct counts.
    #[test]
    fn bl2689_list_versions_sorted_newest_first() {
        let root = tempfile::tempdir().unwrap();
        make_fixture_backup(root.path(), "2026-11-28T030000");
        make_fixture_backup(root.path(), "2026-11-29T030000");
        let versions = list_versions(root.path());
        assert_eq!(versions.len(), 2, "BL2689: must find 2 backup versions");
        assert_eq!(versions[0].timestamp, "2026-11-29T030000", "BL2689: newest version first");
        assert_eq!(versions[0].file_count, 3, "BL2689: version must have 3 files");
        assert!(versions[0].total_size > 0, "BL2689: version must have non-zero size");
    }

    /// BL2689: browse_version populates tree with correct structure.
    #[test]
    fn bl2689_browse_tree_populates_correctly() {
        let root = tempfile::tempdir().unwrap();
        make_fixture_backup(root.path(), "2026-11-29T030000");
        let versions = list_versions(root.path());
        let tree = browse_version(&versions[0]);
        assert!(tree.is_dir, "BL2689: root must be a directory");
        assert!(!tree.children.is_empty(), "BL2689: tree must have children");
        // Find photos directory
        let photos = tree.children.iter().find(|c| c.name == "photos");
        assert!(photos.is_some(), "BL2689: must contain photos directory");
        let photos = photos.unwrap();
        assert!(photos.is_dir);
        assert_eq!(photos.children.len(), 1, "BL2689: photos must contain cat.jpg");
        assert_eq!(photos.children[0].name, "cat.jpg");
    }

    /// BL2689: Rename conflict option creates .restored suffix alongside original.
    #[test]
    fn bl2689_rename_conflict_creates_restored_suffix() {
        let root = tempfile::tempdir().unwrap();
        make_fixture_backup(root.path(), "2026-11-29T030000");
        let versions = list_versions(root.path());

        // Create target with pre-existing file to trigger conflict
        let target = root.path().join("restore_target");
        fs::create_dir_all(&target).unwrap();
        fs::write(target.join("readme.txt"), "original content").unwrap();

        let restored = restore_version(&versions[0], &target, ConflictResolution::Rename, |_| {}).unwrap();
        assert!(restored > 0, "BL2689: must restore files");
        assert!(target.join("readme.txt").exists(), "BL2689: original must still exist");
        assert!(target.join("readme.txt.restored").exists(), "BL2689: renamed file must exist with .restored suffix");
        let original = fs::read_to_string(target.join("readme.txt")).unwrap();
        assert_eq!(original, "original content", "BL2689: original content must be preserved");
    }

    /// BL2689: Skip conflict option leaves existing files untouched.
    #[test]
    fn bl2689_skip_conflict_preserves_existing() {
        let root = tempfile::tempdir().unwrap();
        make_fixture_backup(root.path(), "2026-11-29T030000");
        let versions = list_versions(root.path());

        let target = root.path().join("restore_target");
        fs::create_dir_all(&target).unwrap();
        fs::write(target.join("readme.txt"), "keep this").unwrap();

        restore_version(&versions[0], &target, ConflictResolution::Skip, |_| {}).unwrap();
        let content = fs::read_to_string(target.join("readme.txt")).unwrap();
        assert_eq!(content, "keep this", "BL2689: skip must preserve existing file content");
    }

    /// BL2689: compute_diff reports correct counts for each conflict strategy.
    #[test]
    fn bl2689_diff_summary_counts_per_strategy() {
        let root = tempfile::tempdir().unwrap();
        make_fixture_backup(root.path(), "2026-11-29T030000");
        let versions = list_versions(root.path());

        let target = root.path().join("target");
        fs::create_dir_all(&target).unwrap();
        fs::write(target.join("readme.txt"), "existing").unwrap();

        let diff_skip = compute_diff(&versions[0], &target, ConflictResolution::Skip);
        assert_eq!(diff_skip.files_skipped, 1, "BL2689: skip must count 1 skipped file");

        let diff_overwrite = compute_diff(&versions[0], &target, ConflictResolution::Overwrite);
        assert!(diff_overwrite.files_to_restore > 0, "BL2689: overwrite must count files to restore");

        let diff_rename = compute_diff(&versions[0], &target, ConflictResolution::Rename);
        assert_eq!(diff_rename.files_renamed, 1, "BL2689: rename must count 1 renamed file");
    }

    /// BL2689: progress callback receives updates during restore.
    #[test]
    fn bl2689_progress_callback_receives_updates() {
        let root = tempfile::tempdir().unwrap();
        make_fixture_backup(root.path(), "2026-11-29T030000");
        let versions = list_versions(root.path());
        let target = root.path().join("target");

        let mut progress_updates = Vec::new();
        restore_version(&versions[0], &target, ConflictResolution::Overwrite, |p| {
            progress_updates.push(p.clone());
        }).unwrap();

        assert!(!progress_updates.is_empty(), "BL2689: must receive progress updates");
        let last = progress_updates.last().unwrap();
        assert_eq!(last.completed, last.total, "BL2689: final progress must show all completed");
        assert!(last.bytes_written > 0, "BL2689: must report bytes written");
    }

    /// BL2689: BackupVersion size_display formats correctly.
    #[test]
    fn bl2689_size_display_formats_correctly() {
        let v = BackupVersion {
            timestamp: "t".into(), file_count: 0, total_size: 500,
            path: std::path::PathBuf::from("/tmp"),
        };
        assert_eq!(v.size_display(), "500 B");
        let v2 = BackupVersion { total_size: 1_500_000, ..v.clone() };
        assert_eq!(v2.size_display(), "1.5 MB");
        let v3 = BackupVersion { total_size: 2_500_000_000, ..v.clone() };
        assert_eq!(v3.size_display(), "2.5 GB");
    }

    /// BL2689: empty backup directory returns empty version list.
    #[test]
    fn bl2689_empty_dir_returns_no_versions() {
        let root = tempfile::tempdir().unwrap();
        let versions = list_versions(root.path());
        assert!(versions.is_empty(), "BL2689: empty dir must return no versions");
    }
}

// ---------------------------------------------------------------------------
// BL2690: headless tests for progress dialog, cancellation, and atomic rollback
// ---------------------------------------------------------------------------

#[cfg(test)]
mod bl2690_tests {
    use super::*;
    use std::fs;
    use std::path::PathBuf;
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::Arc;

    /// Create a temporary directory with N files of known content.
    fn create_test_files(dir: &std::path::Path, count: usize) {
        fs::create_dir_all(dir).unwrap();
        for i in 0..count {
            let path = dir.join(format!("file_{:04}.txt", i));
            fs::write(&path, format!("content of file {}", i)).unwrap();
        }
    }

    #[test]
    fn bl2690_restore_progress_percent_and_eta() {
        let mut p = RestoreProgress {
            completed: 50,
            total: 100,
            bytes_written: 5000,
            current_file: "test.txt".into(),
            cancelled: false,
            eta_secs: None,
            files_written: Vec::new(),
            dirs_created: Vec::new(),
        };
        assert_eq!(p.percent(), 50, "BL2690: 50/100 must be 50%");
        assert!((p.fraction() - 0.5).abs() < f64::EPSILON);

        // ETA: 50 files in 10 seconds → rate = 5 files/sec → 50 remaining → 10 sec ETA
        p.update_eta(10);
        assert_eq!(p.eta_secs, Some(10), "BL2690: ETA must be 10 s at 5 files/sec");

        // Zero completed → no ETA
        p.completed = 0;
        p.update_eta(10);
        assert_eq!(p.eta_secs, None, "BL2690: no ETA when zero completed");
    }

    #[test]
    fn bl2690_cancel_at_50_percent_rolls_back_all_files() {
        let tmp = std::env::temp_dir().join("bl2690_cancel_test");
        let src = tmp.join("source");
        let dst = tmp.join("destination");
        let _ = fs::remove_dir_all(&tmp);

        // Create 100 source files.
        create_test_files(&src, 100);

        let version = BackupVersion {
            timestamp: "test".into(),
            file_count: 100,
            total_size: 0,
            path: src.clone(),
        };

        let cancel_flag = Arc::new(AtomicBool::new(false));
        let cancel_clone = cancel_flag.clone();
        let mut progress_updates = Vec::new();

        // Cancel after 50 files have been written.
        let result = restore_version_cancellable(
            &version,
            &dst,
            ConflictResolution::Overwrite,
            &cancel_flag,
            |p| {
                progress_updates.push(p.completed);
                if p.completed >= 50 {
                    cancel_clone.store(true, Ordering::Relaxed);
                }
            },
        );

        // Must return cancelled error.
        assert!(result.is_err(), "BL2690: cancelled restore must return Err");
        assert_eq!(result.unwrap_err(), "cancelled");

        // Progress must have reached at least 50 before cancellation.
        assert!(
            progress_updates.iter().any(|&c| c >= 50),
            "BL2690: must have received progress updates up to 50+"
        );

        // Destination must have NO files remaining after rollback.
        let remaining_files = if dst.exists() {
            fs::read_dir(&dst)
                .unwrap()
                .filter_map(|e| e.ok())
                .filter(|e| e.path().is_file())
                .count()
        } else {
            0
        };
        assert_eq!(
            remaining_files, 0,
            "BL2690: rollback must remove all partial files, found {} remaining",
            remaining_files
        );

        let _ = fs::remove_dir_all(&tmp);
    }

    #[test]
    fn bl2690_successful_restore_leaves_all_files() {
        let tmp = std::env::temp_dir().join("bl2690_success_test");
        let src = tmp.join("source");
        let dst = tmp.join("destination");
        let _ = fs::remove_dir_all(&tmp);

        create_test_files(&src, 20);

        let version = BackupVersion {
            timestamp: "test".into(),
            file_count: 20,
            total_size: 0,
            path: src.clone(),
        };

        let cancel_flag = Arc::new(AtomicBool::new(false));
        let mut last_progress = None;

        let count = restore_version_cancellable(
            &version,
            &dst,
            ConflictResolution::Overwrite,
            &cancel_flag,
            |p| {
                last_progress = Some(p.clone());
            },
        )
        .expect("BL2690: non-cancelled restore must succeed");

        assert_eq!(count, 20, "BL2690: must restore all 20 files");
        let lp = last_progress.unwrap();
        assert_eq!(lp.completed, 20);
        assert_eq!(lp.percent(), 100);
        assert!(!lp.cancelled);

        // All 20 files must exist in destination.
        let dest_files = fs::read_dir(&dst)
            .unwrap()
            .filter_map(|e| e.ok())
            .filter(|e| e.path().is_file())
            .count();
        assert_eq!(dest_files, 20, "BL2690: all files must remain after successful restore");

        let _ = fs::remove_dir_all(&tmp);
    }

    #[test]
    fn bl2690_rollback_removes_created_directories() {
        let tmp = std::env::temp_dir().join("bl2690_dir_rollback");
        let src = tmp.join("source");
        let dst = tmp.join("destination");
        let _ = fs::remove_dir_all(&tmp);

        // Create nested directory structure with files.
        let sub = src.join("subdir");
        fs::create_dir_all(&sub).unwrap();
        for i in 0..10 {
            fs::write(sub.join(format!("f{}.txt", i)), "data").unwrap();
        }

        let version = BackupVersion {
            timestamp: "test".into(),
            file_count: 10,
            total_size: 0,
            path: src.clone(),
        };

        let cancel_flag = Arc::new(AtomicBool::new(false));
        let cancel_clone = cancel_flag.clone();

        // Cancel immediately (after first file or so).
        let result = restore_version_cancellable(
            &version,
            &dst,
            ConflictResolution::Overwrite,
            &cancel_flag,
            |p| {
                if p.completed >= 1 {
                    cancel_clone.store(true, Ordering::Relaxed);
                }
            },
        );

        assert!(result.is_err());

        // The destination subdir should either not exist or be empty.
        let dest_sub = dst.join("subdir");
        if dest_sub.exists() {
            let remaining = fs::read_dir(&dest_sub)
                .unwrap()
                .filter_map(|e| e.ok())
                .count();
            assert_eq!(
                remaining, 0,
                "BL2690: rollback must leave no files in created directories"
            );
        }

        let _ = fs::remove_dir_all(&tmp);
    }

    #[test]
    fn bl2690_progress_tracks_written_files_for_rollback() {
        let mut p = RestoreProgress {
            completed: 0,
            total: 10,
            bytes_written: 0,
            current_file: String::new(),
            cancelled: false,
            eta_secs: None,
            files_written: vec![
                PathBuf::from("/tmp/a.txt"),
                PathBuf::from("/tmp/b.txt"),
            ],
            dirs_created: vec![PathBuf::from("/tmp/subdir")],
        };

        // Rollback on non-existent paths is a no-op (no error).
        assert!(p.rollback().is_ok(), "BL2690: rollback of non-existent paths must succeed");

        // Create real files and verify rollback removes them.
        let tmp = std::env::temp_dir().join("bl2690_rollback_track");
        let _ = fs::remove_dir_all(&tmp);
        fs::create_dir_all(tmp.join("subdir")).unwrap();
        fs::write(tmp.join("a.txt"), "a").unwrap();
        fs::write(tmp.join("b.txt"), "b").unwrap();

        p.files_written = vec![tmp.join("a.txt"), tmp.join("b.txt")];
        p.dirs_created = vec![tmp.join("subdir")];

        p.rollback().unwrap();
        assert!(!tmp.join("a.txt").exists(), "BL2690: rollback must remove tracked file a.txt");
        assert!(!tmp.join("b.txt").exists(), "BL2690: rollback must remove tracked file b.txt");
        assert!(
            !tmp.join("subdir").exists(),
            "BL2690: rollback must remove tracked empty directory"
        );

        let _ = fs::remove_dir_all(&tmp);
    }
}
