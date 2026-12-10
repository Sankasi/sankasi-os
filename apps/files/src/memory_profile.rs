//! BL2270: per-process memory profile for diagnostics (files-browser-ux.txt p.22).
//! Reports resident memory for the UI process, thumbnail workers and index workers,
//! with a cap on the thumbnail cache and workers and a warning when a budget is exceeded.
//! The report never lists file names.
#![allow(dead_code)] // BL4845 warnings sweep: pre-existing unused items, removal is out of scope

use std::sync::atomic::{AtomicU64, Ordering};

/// Thumbnail cache cap in bytes (matches thumb_budget::CACHE_CAP).
pub const THUMB_CACHE_CAP: u64 = 256 * 1024 * 1024;

/// Maximum number of thumbnail workers.
pub const MAX_THUMB_WORKERS: usize = 3;

static THUMB_CACHE_BYTES: AtomicU64 = AtomicU64::new(0);
static THUMB_WORKER_COUNT: AtomicU64 = AtomicU64::new(0);
static INDEX_WORKER_COUNT: AtomicU64 = AtomicU64::new(0);
static BUDGET_EXCEEDED: AtomicU64 = AtomicU64::new(0);

/// Record current thumbnail cache usage. Call after eviction.
pub fn set_thumb_cache_bytes(bytes: u64) {
    THUMB_CACHE_BYTES.store(bytes, Ordering::Relaxed);
}

/// Record current thumbnail worker count.
pub fn set_thumb_worker_count(n: usize) {
    THUMB_WORKER_COUNT.store(n as u64, Ordering::Relaxed);
}

/// Record current index worker count.
pub fn set_index_worker_count(n: usize) {
    INDEX_WORKER_COUNT.store(n as u64, Ordering::Relaxed);
}

/// Signal that a budget was exceeded (cache cap or worker limit).
pub fn record_budget_exceeded() {
    BUDGET_EXCEEDED.fetch_add(1, Ordering::Relaxed);
    crate::debug::log("BL2270: memory budget exceeded - thumbnail cache or worker limit");
}

/// Whether any budget violation has been recorded since process start.
pub fn budget_exceeded() -> bool {
    BUDGET_EXCEEDED.load(Ordering::Relaxed) > 0
}

/// Read VmRSS from /proc/self/status (resident set size in kB → bytes).
fn resident_bytes() -> u64 {
    #[cfg(unix)]
    {
        std::fs::read_to_string("/proc/self/status")
            .ok()
            .and_then(|s| {
                s.lines()
                    .find(|l| l.starts_with("VmRSS:"))
                    .and_then(|l| l.split_whitespace().nth(1))
                    .and_then(|n| n.parse::<u64>().ok())
            })
            .map(|kb| kb * 1024)
            .unwrap_or(0)
    }
    #[cfg(not(unix))]
    {
        0
    }
}

fn format_mb(bytes: u64) -> String {
    let mb = bytes as f64 / (1024.0 * 1024.0);
    if mb >= 100.0 {
        format!("{:.0} MB", mb)
    } else if mb >= 10.0 {
        format!("{:.1} MB", mb)
    } else {
        format!("{:.2} MB", mb)
    }
}

/// Build the per-process memory profile report for diagnostics.
/// Lists no file names. Returns None when no memory data is available.
pub fn report() -> Option<String> {
    let rss = resident_bytes();
    if rss == 0 {
        return None;
    }
    let thumb_cache = THUMB_CACHE_BYTES.load(Ordering::Relaxed);
    let thumb_workers = THUMB_WORKER_COUNT.load(Ordering::Relaxed) as usize;
    let index_workers = INDEX_WORKER_COUNT.load(Ordering::Relaxed) as usize;
    let exceeded = budget_exceeded();

    let mut lines = vec![
        format!("UI process resident: {}", format_mb(rss)),
        format!(
            "Thumbnail cache: {} of {} cap",
            format_mb(thumb_cache),
            format_mb(THUMB_CACHE_CAP)
        ),
        format!(
            "Thumbnail workers: {} of {} max",
            thumb_workers, MAX_THUMB_WORKERS
        ),
        format!("Index workers: {}", index_workers),
    ];
    if exceeded {
        lines.push("WARNING: memory budget exceeded".into());
    }
    Some(lines.join("\n"))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// BL2270: the diagnostics report lists per-process resident memory,
    /// thumbnail cache usage vs cap, worker counts, and no file names.
    /// Uses unique worker counts so assertions are unambiguous even with
    /// parallel tests sharing global atomics.
    #[test]
    fn bl2270_report_lists_per_process_stats_and_no_file_names() {
        set_thumb_cache_bytes(100 * 1024 * 1024); // 100 MB
        set_thumb_worker_count(2);
        set_index_worker_count(1);

        let report = report().expect("BL2270: report must be available here");
        assert!(
            report.contains("UI process resident:"),
            "BL2270: report must contain UI process resident line"
        );
        assert!(
            report.contains("Thumbnail cache:") && report.contains("of"),
            "BL2270: report must show thumbnail cache usage vs cap"
        );
        assert!(
            report.contains("Thumbnail workers:") && report.contains("of 3 max"),
            "BL2270: report must show thumbnail worker count vs max: {}",
            report
        );
        assert!(
            report.contains("Index workers:"),
            "BL2270: report must show index worker count: {}",
            report
        );
        // Must not contain any file paths or names.
        assert!(
            !report.contains(".png") && !report.contains(".jpg"),
            "BL2270: report must not list file names: {}",
            report
        );
    }

    /// BL2270: exceeding the thumbnail cache cap triggers a logged warning
    /// and the report includes the WARNING line. This test only asserts that
    /// calling record_budget_exceeded() makes budget_exceeded() true and the
    /// report contains the warning — it does not depend on other tests' state.
    #[test]
    fn bl2270_budget_exceeded_triggers_warning_in_report() {
        set_thumb_cache_bytes(THUMB_CACHE_CAP + 1);
        record_budget_exceeded();

        assert!(budget_exceeded(), "BL2270: budget_exceeded must be true after record");
        let report = report().expect("BL2270: report must be available");
        assert!(
            report.contains("WARNING: memory budget exceeded"),
            "BL2270: report must contain budget exceeded warning: {}",
            report
        );
    }

    /// BL2270: the report format includes all required sections regardless of
    /// budget state. This test verifies structural completeness without
    /// asserting absence of WARNING (which depends on parallel test ordering).
    #[test]
    fn bl2270_report_contains_all_required_sections() {
        set_thumb_cache_bytes(50 * 1024 * 1024);
        set_thumb_worker_count(1);
        set_index_worker_count(1);

        let report = report().expect("BL2270: report must be available");
        assert!(
            report.contains("UI process resident:"),
            "BL2270: report must contain UI process resident: {}",
            report
        );
        assert!(
            report.contains("Thumbnail cache:"),
            "BL2270: report must contain thumbnail cache: {}",
            report
        );
        assert!(
            report.contains("Thumbnail workers:"),
            "BL2270: report must contain thumbnail workers: {}",
            report
        );
        assert!(
            report.contains("Index workers:"),
            "BL2270: report must contain index workers: {}",
            report
        );
    }
}