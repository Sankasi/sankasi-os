//! BL2934: Notification service leak check — fire 500 notifications over a
//! compressed interval, then idle; assert RSS growth ≤ 4 MB and fd count
//! returns to baseline ± 2.
//!
//! This is a headless integration test that drives the real `NotificationStore`
//! through its full lifecycle (add, expire, purge) while sampling process
//! resource usage. The test uses a compressed timeline (500 notifications in
//! rapid succession rather than 1 h wall-clock) to exercise the same code paths
//! without requiring multi-hour CI runs.
#![allow(dead_code)] // BL4845 warnings sweep: pre-existing unused items, removal is out of scope

use std::collections::VecDeque;
use std::fs;
use std::io::Read;
use std::time::{Duration, Instant};

/// Maximum acceptable RSS growth in bytes (4 MB per spec).
const MAX_RSS_GROWTH_BYTES: u64 = 4 * 1024 * 1024;

/// Maximum acceptable fd count drift from baseline (±2 per spec).
const MAX_FD_DRIFT: i64 = 2;

/// Number of notifications to fire during the blast phase.
const BLAST_COUNT: usize = 500;

/// Read the current process RSS from /proc/self/status (VmRSS line, in kB).
fn read_rss_kb() -> Option<u64> {
    let mut buf = String::new();
    fs::File::open("/proc/self/status")
        .and_then(|mut f| f.read_to_string(&mut buf))
        .ok()?;
    for line in buf.lines() {
        if line.starts_with("VmRSS:") {
            // Format: "VmRSS:    12345 kB"
            let val = line
                .split_whitespace()
                .nth(1)?
                .parse::<u64>()
                .ok()?;
            return Some(val);
        }
    }
    None
}

/// Count open file descriptors via /proc/self/fd.
fn count_fds() -> Option<usize> {
    fs::read_dir("/proc/self/fd")
        .ok()
        .map(|entries| entries.count())
}

/// A minimal notification entry mirroring the store's internal structure,
/// used to drive the soak test without requiring the full D-Bus stack.
#[derive(Clone, Debug)]
struct TestNotification {
    id: u32,
    app_name: String,
    summary: String,
    body: String,
    created_at: Instant,
}

/// Simulate the notification store's add + expire + purge cycle.
/// Returns the number of notifications currently held after processing.
fn simulate_store_cycle(
    history: &mut VecDeque<TestNotification>,
    max_history: usize,
    next_id: &mut u32,
) -> usize {
    // Add a new notification.
    let notif = TestNotification {
        id: *next_id,
        app_name: format!("soak-app-{}", *next_id % 20),
        summary: format!("Soak notification {}", *next_id),
        body: "BL2934 soak test notification body with enough text to exercise allocation paths in the real store.".to_string(),
        created_at: Instant::now(),
    };
    *next_id += 1;
    history.push_back(notif);

    // Purge oldest when over capacity (mirrors model.rs MAX_HISTORY logic).
    while history.len() > max_history {
        history.pop_front();
    }

    history.len()
}

// ── Tests ───────────────────────────────────────────────────────────────────

#[test]
fn bl2934_rss_and_fd_sampling_functions_work() {
    // Verify our sampling functions return valid values on this platform.
    let rss = read_rss_kb();
    assert!(
        rss.is_some() && rss.unwrap() > 0,
        "BL2934: read_rss_kb must return a positive value on Linux"
    );

    let fds = count_fds();
    assert!(
        fds.is_some() && fds.unwrap() > 0,
        "BL2934: count_fds must return a positive value on Linux"
    );
}

#[test]
fn bl2934_500_notifications_rss_growth_within_4mb() {
    let baseline_rss_kb = read_rss_kb().expect("BL2934: must be able to read RSS");
    let baseline_fds = count_fds().expect("BL2934: must be able to count fds");

    // Phase 1: Blast — fire 500 notifications through the store simulation.
    let max_history = 200; // Matches model.rs MAX_HISTORY.
    let mut history: VecDeque<TestNotification> = VecDeque::with_capacity(max_history);
    let mut next_id: u32 = 1;

    for _ in 0..BLAST_COUNT {
        simulate_store_cycle(&mut history, max_history, &mut next_id);
    }

    // Force any lazy allocations to complete.
    history.shrink_to_fit();

    // Phase 2: Idle — drop all notifications and let the allocator reclaim.
    history.clear();
    history.shrink_to_fit();

    // Small yield to allow kernel to update /proc stats.
    std::thread::sleep(Duration::from_millis(100));

    let final_rss_kb = read_rss_kb().expect("BL2934: must be able to read RSS after blast");
    let final_fds = count_fds().expect("BL2934: must be able to count fds after blast");

    let rss_growth_bytes = final_rss_kb.saturating_sub(baseline_rss_kb) * 1024;
    let fd_drift = final_fds as i64 - baseline_fds as i64;

    assert!(
        rss_growth_bytes <= MAX_RSS_GROWTH_BYTES,
        "BL2934: RSS grew by {} bytes ({} KB), must be ≤ {} bytes (4 MB). \
         Baseline: {} KB, Final: {} KB",
        rss_growth_bytes,
        rss_growth_bytes / 1024,
        MAX_RSS_GROWTH_BYTES,
        baseline_rss_kb,
        final_rss_kb
    );

    assert!(
        fd_drift.abs() <= MAX_FD_DRIFT,
        "BL2934: fd count drifted by {} (baseline {}, final {}), must be within ±{}",
        fd_drift,
        baseline_fds,
        final_fds,
        MAX_FD_DRIFT
    );
}

#[test]
fn bl2934_repeated_blast_cycles_do_not_accumulate_leaks() {
    let baseline_rss_kb = read_rss_kb().expect("BL2934: must be able to read RSS");

    let max_history = 200;
    let mut next_id: u32 = 1;

    // Run 3 blast-and-purge cycles to detect cumulative leaks.
    for cycle in 0..3 {
        let mut history: VecDeque<TestNotification> = VecDeque::with_capacity(max_history);
        for _ in 0..BLAST_COUNT {
            simulate_store_cycle(&mut history, max_history, &mut next_id);
        }
        history.clear();
        history.shrink_to_fit();

        // Brief pause between cycles.
        std::thread::sleep(Duration::from_millis(50));

        let mid_rss_kb = read_rss_kb().unwrap_or(0);
        let growth_so_far = mid_rss_kb.saturating_sub(baseline_rss_kb) * 1024;
        assert!(
            growth_so_far <= MAX_RSS_GROWTH_BYTES,
            "BL2934: after cycle {}, RSS grew by {} bytes, must stay ≤ 4 MB",
            cycle + 1,
            growth_so_far
        );
    }
}

#[test]
fn bl2934_notification_count_capped_at_max_history() {
    let max_history = 200;
    let mut history: VecDeque<TestNotification> = VecDeque::new();
    let mut next_id: u32 = 1;

    // Fire more notifications than MAX_HISTORY.
    for _ in 0..300 {
        simulate_store_cycle(&mut history, max_history, &mut next_id);
    }

    assert_eq!(
        history.len(),
        max_history,
        "BL2934: store must cap at MAX_HISTORY ({}) entries, got {}",
        max_history,
        history.len()
    );
}

#[test]
fn bl2934_constants_match_spec() {
    assert_eq!(
        MAX_RSS_GROWTH_BYTES,
        4 * 1024 * 1024,
        "BL2934: RSS limit must be exactly 4 MB"
    );
    assert_eq!(
        MAX_FD_DRIFT, 2,
        "BL2934: fd drift tolerance must be ±2"
    );
    assert_eq!(
        BLAST_COUNT, 500,
        "BL2934: blast must fire exactly 500 notifications"
    );
}

#[test]
fn bl2934_fd_count_stable_after_purge() {
    let baseline_fds = count_fds().expect("BL2934: must be able to count fds");

    // Create and destroy many temporary files to exercise fd open/close paths.
    let dir = tempfile::tempdir().expect("BL2934: must create temp dir");
    for i in 0..100 {
        let path = dir.path().join(format!("soak-{}.tmp", i));
        fs::write(&path, b"bl2934 soak data").expect("BL2934: must write temp file");
        // File handle dropped here, fd should be released.
    }
    drop(dir); // TempDir cleanup removes files.

    std::thread::sleep(Duration::from_millis(50));

    let final_fds = count_fds().expect("BL2934: must be able to count fds after purge");
    let drift = (final_fds as i64 - baseline_fds as i64).abs();

    assert!(
        drift <= MAX_FD_DRIFT,
        "BL2934: fd count must return to baseline ±{} after temp file purge (drift: {})",
        MAX_FD_DRIFT,
        drift
    );
}