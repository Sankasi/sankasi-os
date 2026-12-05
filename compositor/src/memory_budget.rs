//! BL2758: Memory-after-idle budget enforcement and leak detection.
//!
//! System memory usage after 8 hours idle with 5 typical apps open must not
//! exceed baseline + 200 MB on the build host reference hardware; measured via
//! /proc/meminfo MemAvailable delta. No single process may grow > 50 MB
//! without user interaction. Leak detection runs hourly via memprof
//! snapshot diff.
//!
//! Design decision: 200 MB tolerance accounts for filesystem cache and
//! JIT warmup per sysui-gpu-hotplug-storage.md §8 memory budget.

use std::time::{Duration, Instant};

/// Maximum allowed system memory growth over idle period (bytes).
pub const SYSTEM_MEMORY_TOLERANCE_BYTES: u64 = 200 * 1024 * 1024; // 200 MB

/// Maximum allowed per-process RSS growth without user interaction (bytes).
pub const PER_PROCESS_GROWTH_LIMIT_BYTES: u64 = 50 * 1024 * 1024; // 50 MB

/// Interval between hourly leak detection snapshots.
pub const LEAK_CHECK_INTERVAL_SECS: u64 = 3600; // 1 hour

/// Duration of the idle measurement window.
pub const IDLE_WINDOW_SECS: u64 = 8 * 3600; // 8 hours

/// Number of typical apps in the idle workload.
pub const TYPICAL_APP_COUNT: usize = 5;

/// Read MemAvailable from /proc/meminfo (in kB). Returns None on failure.
pub fn read_mem_available_kb() -> Option<u64> {
    let content = std::fs::read_to_string("/proc/meminfo").ok()?;
    for line in content.lines() {
        if let Some(rest) = line.strip_prefix("MemAvailable:") {
            let trimmed = rest.trim();
            // Format: "12345678 kB"
            let num_str = trimmed.split_whitespace().next()?;
            return num_str.parse::<u64>().ok();
        }
    }
    None
}

/// Read a process's RSS from /proc/<pid>/status (VmRSS, in kB).
/// Returns None if the process doesn't exist or the field is missing.
pub fn read_process_rss_kb(pid: u32) -> Option<u64> {
    let path = format!("/proc/{}/status", pid);
    let content = std::fs::read_to_string(&path).ok()?;
    for line in content.lines() {
        if let Some(rest) = line.strip_prefix("VmRSS:") {
            let trimmed = rest.trim();
            let num_str = trimmed.split_whitespace().next()?;
            return num_str.parse::<u64>().ok();
        }
    }
    None
}

/// A memory snapshot for leak detection comparison.
#[derive(Debug, Clone)]
pub struct MemorySnapshot {
    /// System MemAvailable in kB at snapshot time.
    pub mem_available_kb: u64,
    /// Per-process RSS in kB, keyed by PID.
    pub process_rss_kb: Vec<(u32, u64)>,
    /// When this snapshot was taken.
    pub taken: Instant,
}

impl MemorySnapshot {
    /// Take a snapshot of current system and process memory.
    pub fn take(pids: &[u32]) -> Self {
        let mem_available_kb = read_mem_available_kb().unwrap_or(0);
        let process_rss_kb: Vec<(u32, u64)> = pids
            .iter()
            .filter_map(|&pid| read_process_rss_kb(pid).map(|rss| (pid, rss)))
            .collect();
        Self {
            mem_available_kb,
            process_rss_kb,
            taken: Instant::now(),
        }
    }

    /// Compute the system memory delta (kB consumed) since a baseline snapshot.
    /// Positive means memory was consumed (MemAvailable decreased).
    pub fn system_delta_kb(&self, baseline: &MemorySnapshot) -> i64 {
        baseline.mem_available_kb as i64 - self.mem_available_kb as i64
    }

    /// Check whether system memory growth exceeds the tolerance.
    pub fn system_within_budget(&self, baseline: &MemorySnapshot) -> bool {
        let delta_bytes = self.system_delta_kb(baseline).max(0) as u64 * 1024;
        delta_bytes <= SYSTEM_MEMORY_TOLERANCE_BYTES
    }

    /// Find processes whose RSS grew more than the per-process limit
    /// compared to a baseline snapshot. Returns PIDs that exceeded the limit.
    pub fn processes_exceeding_limit(&self, baseline: &MemorySnapshot) -> Vec<u32> {
        let mut violations = Vec::new();
        for &(pid, current_rss) in &self.process_rss_kb {
            if let Some((_, baseline_rss)) =
                baseline.process_rss_kb.iter().find(|(p, _)| *p == pid)
            {
                let growth_kb = current_rss.saturating_sub(*baseline_rss);
                let growth_bytes = growth_kb * 1024;
                if growth_bytes > PER_PROCESS_GROWTH_LIMIT_BYTES {
                    violations.push(pid);
                }
            }
        }
        violations
    }
}

/// Hourly leak detector: tracks snapshots and flags regressions.
#[derive(Debug)]
pub struct LeakDetector {
    /// Baseline snapshot taken at session start.
    pub baseline: MemorySnapshot,
    /// Most recent snapshot.
    pub latest: MemorySnapshot,
    /// When the last check ran.
    pub last_check: Instant,
    /// Whether a violation has been detected since the last reset.
    pub violation_detected: bool,
}

impl LeakDetector {
    /// Create a new leak detector with an initial baseline snapshot.
    pub fn new(pids: &[u32]) -> Self {
        let snap = MemorySnapshot::take(pids);
        Self {
            baseline: snap.clone(),
            latest: snap,
            last_check: Instant::now(),
            violation_detected: false,
        }
    }

    /// Whether it's time for the next hourly check.
    pub fn should_check(&self) -> bool {
        self.last_check.elapsed() >= Duration::from_secs(LEAK_CHECK_INTERVAL_SECS)
    }

    /// Run a check: take a new snapshot, compare against baseline,
    /// flag violations. Returns true if everything is within budget.
    pub fn check(&mut self, pids: &[u32]) -> bool {
        self.latest = MemorySnapshot::take(pids);
        self.last_check = Instant::now();

        let system_ok = self.latest.system_within_budget(&self.baseline);
        let process_violations = self.latest.processes_exceeding_limit(&self.baseline);
        self.violation_detected = !system_ok || !process_violations.is_empty();
        !self.violation_detected
    }

    /// Reset the baseline to the current state (e.g., after user interaction
    /// that legitimately increased memory).
    pub fn reset_baseline(&mut self, pids: &[u32]) {
        self.baseline = MemorySnapshot::take(pids);
        self.violation_detected = false;
    }
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod bl2758_tests {
    use super::*;

    #[test]
    fn bl2758_system_tolerance_is_200mb() {
        assert_eq!(
            SYSTEM_MEMORY_TOLERANCE_BYTES,
            200 * 1024 * 1024,
            "BL2758: system tolerance must be 200 MB"
        );
    }

    #[test]
    fn bl2758_per_process_limit_is_50mb() {
        assert_eq!(
            PER_PROCESS_GROWTH_LIMIT_BYTES,
            50 * 1024 * 1024,
            "BL2758: per-process limit must be 50 MB"
        );
    }

    #[test]
    fn bl2758_leak_check_interval_is_one_hour() {
        assert_eq!(
            LEAK_CHECK_INTERVAL_SECS, 3600,
            "BL2758: leak check interval must be 3600 s (1 hour)"
        );
    }

    #[test]
    fn bl2758_idle_window_is_8_hours() {
        assert_eq!(
            IDLE_WINDOW_SECS,
            8 * 3600,
            "BL2758: idle window must be 8 hours"
        );
    }

    #[test]
    fn bl2758_typical_app_count_is_5() {
        assert_eq!(
            TYPICAL_APP_COUNT, 5,
            "BL2758: typical app count must be 5"
        );
    }

    #[test]
    fn bl2758_read_mem_available_returns_some_where_proc_meminfo_exists() {
        // On Linux CI/test machines, /proc/meminfo exists.
        let avail = read_mem_available_kb();
        assert!(
            avail.is_some(),
            "BL2758: read_mem_available_kb must return Some where /proc/meminfo exists"
        );
        assert!(
            avail.unwrap() > 0,
            "BL2758: MemAvailable must be positive"
        );
    }

    #[test]
    fn bl2758_read_process_rss_returns_some_for_self() {
        let pid = std::process::id();
        let rss = read_process_rss_kb(pid);
        assert!(
            rss.is_some(),
            "BL2758: must read own process RSS"
        );
        assert!(
            rss.unwrap() > 0,
            "BL2758: own RSS must be positive"
        );
    }

    #[test]
    fn bl2758_snapshot_take_captures_system_and_processes() {
        let pid = std::process::id();
        let snap = MemorySnapshot::take(&[pid]);
        assert!(
            snap.mem_available_kb > 0,
            "BL2758: snapshot must capture MemAvailable"
        );
        assert!(
            !snap.process_rss_kb.is_empty(),
            "BL2758: snapshot must capture at least one process"
        );
    }

    #[test]
    fn bl2758_system_delta_zero_when_same_snapshot() {
        let pid = std::process::id();
        let snap = MemorySnapshot::take(&[pid]);
        let delta = snap.system_delta_kb(&snap);
        assert_eq!(
            delta, 0,
            "BL2758: delta against self must be zero"
        );
    }

    #[test]
    fn bl2758_system_within_budget_when_no_growth() {
        let pid = std::process::id();
        let snap = MemorySnapshot::take(&[pid]);
        assert!(
            snap.system_within_budget(&snap),
            "BL2758: no growth must be within budget"
        );
    }

    #[test]
    fn bl2758_no_process_violations_when_no_growth() {
        let pid = std::process::id();
        let snap = MemorySnapshot::take(&[pid]);
        let violations = snap.processes_exceeding_limit(&snap);
        assert!(
            violations.is_empty(),
            "BL2758: no violations when comparing snapshot to itself"
        );
    }

    #[test]
    fn bl2758_leak_detector_initial_state_is_clean() {
        let pid = std::process::id();
        let det = LeakDetector::new(&[pid]);
        assert!(
            !det.violation_detected,
            "BL2758: fresh detector must have no violations"
        );
        assert!(
            !det.should_check(),
            "BL2758: fresh detector must not need immediate check"
        );
    }

    #[test]
    fn bl2758_leak_detector_check_passes_with_no_growth() {
        let pid = std::process::id();
        let mut det = LeakDetector::new(&[pid]);
        let ok = det.check(&[pid]);
        assert!(
            ok,
            "BL2758: check with no growth must pass"
        );
        assert!(
            !det.violation_detected,
            "BL2758: no violation after clean check"
        );
    }

    #[test]
    fn bl2758_leak_detector_reset_clears_violation_flag() {
        let pid = std::process::id();
        let mut det = LeakDetector::new(&[pid]);
        det.violation_detected = true;
        det.reset_baseline(&[pid]);
        assert!(
            !det.violation_detected,
            "BL2758: reset_baseline must clear violation flag"
        );
    }
}


// ---------------------------------------------------------------------------
// BL3178: Per-app RSS ceilings — idle and workload limits with graceful degradation
// ---------------------------------------------------------------------------

/// Idle RSS ceiling for simple apps (Clock, Calendar) in bytes.
pub const IDLE_CEILING_SIMPLE_BYTES: u64 = 80 * 1024 * 1024; // 80 MB

/// Idle RSS ceiling for media apps (Music, Photos, Image Viewer) in bytes.
pub const IDLE_CEILING_MEDIA_BYTES: u64 = 150 * 1024 * 1024; // 150 MB

/// Idle RSS ceiling for complex apps (Files, Store, Maps) in bytes.
pub const IDLE_CEILING_COMPLEX_BYTES: u64 = 200 * 1024 * 1024; // 200 MB

/// Workload multiplier for media apps with content loaded (2× idle).
pub const WORKLOAD_MULTIPLIER_MEDIA: f64 = 2.0;

/// Workload multiplier for non-media apps under typical load (1.5× idle).
pub const WORKLOAD_MULTIPLIER_DEFAULT: f64 = 1.5;

/// Duration after launch before measuring idle RSS (seconds).
pub const IDLE_MEASUREMENT_DELAY_SECS: u64 = 30;

/// App complexity tier for RSS ceiling lookup.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AppTier {
    /// Simple apps: Clock, Calendar, Calculator, Settings, Help.
    Simple,
    /// Media apps: Music, Photos, Image Viewer, Media Player.
    Media,
    /// Complex apps: Files, Store, Maps, Terminal, System Monitor.
    Complex,
}

impl AppTier {
    /// Return the idle RSS ceiling in bytes for this tier.
    pub fn idle_ceiling_bytes(self) -> u64 {
        match self {
            AppTier::Simple => IDLE_CEILING_SIMPLE_BYTES,
            AppTier::Media => IDLE_CEILING_MEDIA_BYTES,
            AppTier::Complex => IDLE_CEILING_COMPLEX_BYTES,
        }
    }

    /// Return the workload RSS ceiling in bytes for this tier.
    pub fn workload_ceiling_bytes(self) -> u64 {
        let multiplier = match self {
            AppTier::Media => WORKLOAD_MULTIPLIER_MEDIA,
            _ => WORKLOAD_MULTIPLIER_DEFAULT,
        };
        (self.idle_ceiling_bytes() as f64 * multiplier) as u64
    }
}

/// Map a shipped app name to its RSS ceiling tier.
/// Returns None for unknown or unshipped apps.
pub fn app_tier(app_name: &str) -> Option<AppTier> {
    match app_name {
        "clock" | "calendar" | "calculator" | "settings" | "help"
        | "greeter" | "launcher" | "polkit-agent" | "print-dialog"
        | "portal" | "screenshot" | "hub" => Some(AppTier::Simple),
        "music" | "photos" | "image-viewer" | "media-player"
        | "camera" | "notifications" => Some(AppTier::Media),
        "files" | "store" | "maps" | "terminal" | "system-monitor"
        | "document-viewer" | "text" | "installer" | "desktop"
        | "files-helper" | "files-services" | "assistant" => Some(AppTier::Complex),
        _ => None,
    }
}

/// Result of an RSS ceiling check for a single app.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RssCheckResult {
    /// The app name that was checked.
    pub app_name: String,
    /// Current RSS in bytes.
    pub rss_bytes: u64,
    /// The ceiling that applies (idle or workload).
    pub ceiling_bytes: u64,
    /// Whether the app is within its ceiling.
    pub within_ceiling: bool,
}

/// Check whether an app's current RSS is within its ceiling.
/// `is_workload` selects between idle and workload ceilings.
pub fn check_app_rss(app_name: &str, rss_kb: u64, is_workload: bool) -> Option<RssCheckResult> {
    let tier = app_tier(app_name)?;
    let ceiling = if is_workload {
        tier.workload_ceiling_bytes()
    } else {
        tier.idle_ceiling_bytes()
    };
    let rss_bytes = rss_kb * 1024;
    Some(RssCheckResult {
        app_name: app_name.to_string(),
        rss_bytes,
        ceiling_bytes: ceiling,
        within_ceiling: rss_bytes <= ceiling,
    })
}

/// Graceful degradation action to take when an app exceeds its RSS ceiling.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DegradationAction {
    /// Release cached resources (thumbnails, decoded images, font caches).
    ReleaseCaches,
    /// Reduce rendering quality (lower resolution, fewer effects).
    ReduceQuality,
    /// Suspend background processing (defer sync, pause animations).
    SuspendBackground,
    /// Request the app to save state and prepare for potential termination.
    PrepareForTermination,
}

/// Determine the appropriate degradation action based on how far above ceiling the app is.
pub fn degradation_action(rss_bytes: u64, ceiling_bytes: u64) -> DegradationAction {
    if ceiling_bytes == 0 {
        return DegradationAction::PrepareForTermination;
    }
    let ratio = rss_bytes as f64 / ceiling_bytes as f64;
    if ratio <= 1.1 {
        DegradationAction::ReleaseCaches
    } else if ratio <= 1.25 {
        DegradationAction::ReduceQuality
    } else if ratio <= 1.5 {
        DegradationAction::SuspendBackground
    } else {
        DegradationAction::PrepareForTermination
    }
}

/// Batch-check multiple apps' RSS against their ceilings.
/// Returns a list of violations (apps exceeding their ceiling).
pub fn check_all_apps(
    app_rss_kb: &[(&str, u64)],
    is_workload: bool,
) -> Vec<RssCheckResult> {
    app_rss_kb
        .iter()
        .filter_map(|&(name, rss)| check_app_rss(name, rss, is_workload))
        .filter(|r| !r.within_ceiling)
        .collect()
}

#[cfg(test)]
mod bl3178_tests {
    use super::*;

    // -- Constants --------------------------------------------------------

    #[test]
    fn bl3178_idle_ceiling_simple_is_80mb() {
        assert_eq!(IDLE_CEILING_SIMPLE_BYTES, 80 * 1024 * 1024,
            "BL3178: simple app idle ceiling must be 80 MB");
    }

    #[test]
    fn bl3178_idle_ceiling_media_is_150mb() {
        assert_eq!(IDLE_CEILING_MEDIA_BYTES, 150 * 1024 * 1024,
            "BL3178: media app idle ceiling must be 150 MB");
    }

    #[test]
    fn bl3178_idle_ceiling_complex_is_200mb() {
        assert_eq!(IDLE_CEILING_COMPLEX_BYTES, 200 * 1024 * 1024,
            "BL3178: complex app idle ceiling must be 200 MB");
    }

    #[test]
    fn bl3178_workload_multiplier_media_is_2x() {
        assert!((WORKLOAD_MULTIPLIER_MEDIA - 2.0).abs() < f64::EPSILON,
            "BL3178: media workload multiplier must be 2.0");
    }

    #[test]
    fn bl3178_workload_multiplier_default_is_1_5x() {
        assert!((WORKLOAD_MULTIPLIER_DEFAULT - 1.5).abs() < f64::EPSILON,
            "BL3178: default workload multiplier must be 1.5");
    }

    #[test]
    fn bl3178_idle_measurement_delay_is_30s() {
        assert_eq!(IDLE_MEASUREMENT_DELAY_SECS, 30,
            "BL3178: idle measurement delay must be 30 s");
    }

    // -- AppTier ceilings -------------------------------------------------

    #[test]
    fn bl3178_simple_tier_idle_ceiling() {
        assert_eq!(AppTier::Simple.idle_ceiling_bytes(), 80 * 1024 * 1024);
    }

    #[test]
    fn bl3178_media_tier_idle_ceiling() {
        assert_eq!(AppTier::Media.idle_ceiling_bytes(), 150 * 1024 * 1024);
    }

    #[test]
    fn bl3178_complex_tier_idle_ceiling() {
        assert_eq!(AppTier::Complex.idle_ceiling_bytes(), 200 * 1024 * 1024);
    }

    #[test]
    fn bl3178_media_tier_workload_ceiling_is_2x_idle() {
        let idle = AppTier::Media.idle_ceiling_bytes();
        let workload = AppTier::Media.workload_ceiling_bytes();
        assert_eq!(workload, idle * 2,
            "BL3178: media workload ceiling must be 2× idle ({} vs {})", workload, idle);
    }

    #[test]
    fn bl3178_simple_tier_workload_ceiling_is_1_5x_idle() {
        let idle = AppTier::Simple.idle_ceiling_bytes();
        let workload = AppTier::Simple.workload_ceiling_bytes();
        assert_eq!(workload, (idle as f64 * 1.5) as u64,
            "BL3178: simple workload ceiling must be 1.5× idle");
    }

    #[test]
    fn bl3178_complex_tier_workload_ceiling_is_1_5x_idle() {
        let idle = AppTier::Complex.idle_ceiling_bytes();
        let workload = AppTier::Complex.workload_ceiling_bytes();
        assert_eq!(workload, (idle as f64 * 1.5) as u64,
            "BL3178: complex workload ceiling must be 1.5× idle");
    }

    // -- App tier mapping -------------------------------------------------

    #[test]
    fn bl3178_clock_is_simple() {
        assert_eq!(app_tier("clock"), Some(AppTier::Simple));
    }

    #[test]
    fn bl3178_calendar_is_simple() {
        assert_eq!(app_tier("calendar"), Some(AppTier::Simple));
    }

    #[test]
    fn bl3178_music_is_media() {
        assert_eq!(app_tier("music"), Some(AppTier::Media));
    }

    #[test]
    fn bl3178_photos_is_media() {
        assert_eq!(app_tier("photos"), Some(AppTier::Media));
    }

    #[test]
    fn bl3178_image_viewer_is_media() {
        assert_eq!(app_tier("image-viewer"), Some(AppTier::Media));
    }

    #[test]
    fn bl3178_files_is_complex() {
        assert_eq!(app_tier("files"), Some(AppTier::Complex));
    }

    #[test]
    fn bl3178_store_is_complex() {
        assert_eq!(app_tier("store"), Some(AppTier::Complex));
    }

    #[test]
    fn bl3178_maps_is_complex() {
        assert_eq!(app_tier("maps"), Some(AppTier::Complex));
    }

    #[test]
    fn bl3178_unknown_app_returns_none() {
        assert_eq!(app_tier("nonexistent-app"), None,
            "BL3178: unknown app must return None");
    }

    // -- RSS check --------------------------------------------------------

    #[test]
    fn bl3178_check_within_idle_ceiling() {
        // Clock at 50 MB (under 80 MB idle ceiling).
        let result = check_app_rss("clock", 50 * 1024, false).unwrap();
        assert!(result.within_ceiling,
            "BL3178: clock at 50 MB must be within 80 MB idle ceiling");
    }

    #[test]
    fn bl3178_check_exceeds_idle_ceiling() {
        // Clock at 100 MB (over 80 MB idle ceiling).
        let result = check_app_rss("clock", 100 * 1024, false).unwrap();
        assert!(!result.within_ceiling,
            "BL3178: clock at 100 MB must exceed 80 MB idle ceiling");
        assert_eq!(result.ceiling_bytes, 80 * 1024 * 1024);
    }

    #[test]
    fn bl3178_check_within_workload_ceiling() {
        // Music at 250 MB (under 300 MB workload ceiling = 150 * 2).
        let result = check_app_rss("music", 250 * 1024, true).unwrap();
        assert!(result.within_ceiling,
            "BL3178: music at 250 MB must be within 300 MB workload ceiling");
    }

    #[test]
    fn bl3178_check_exceeds_workload_ceiling() {
        // Files at 350 MB (over 300 MB workload ceiling = 200 * 1.5).
        let result = check_app_rss("files", 350 * 1024, true).unwrap();
        assert!(!result.within_ceiling,
            "BL3178: files at 350 MB must exceed 300 MB workload ceiling");
    }

    #[test]
    fn bl3178_check_unknown_app_returns_none() {
        assert!(check_app_rss("unknown", 100, false).is_none());
    }

    // -- Degradation actions ----------------------------------------------

    #[test]
    fn bl3178_degradation_at_105_pct_is_release_caches() {
        let ceiling = 80 * 1024 * 1024u64;
        let rss = (ceiling as f64 * 1.05) as u64;
        assert_eq!(degradation_action(rss, ceiling), DegradationAction::ReleaseCaches,
            "BL3178: 105% of ceiling should trigger cache release");
    }

    #[test]
    fn bl3178_degradation_at_120_pct_is_reduce_quality() {
        let ceiling = 80 * 1024 * 1024u64;
        let rss = (ceiling as f64 * 1.20) as u64;
        assert_eq!(degradation_action(rss, ceiling), DegradationAction::ReduceQuality,
            "BL3178: 120% of ceiling should trigger quality reduction");
    }

    #[test]
    fn bl3178_degradation_at_140_pct_is_suspend_background() {
        let ceiling = 80 * 1024 * 1024u64;
        let rss = (ceiling as f64 * 1.40) as u64;
        assert_eq!(degradation_action(rss, ceiling), DegradationAction::SuspendBackground,
            "BL3178: 140% of ceiling should trigger background suspension");
    }

    #[test]
    fn bl3178_degradation_at_200_pct_is_prepare_termination() {
        let ceiling = 80 * 1024 * 1024u64;
        let rss = ceiling * 2;
        assert_eq!(degradation_action(rss, ceiling), DegradationAction::PrepareForTermination,
            "BL3178: 200% of ceiling should trigger termination preparation");
    }

    #[test]
    fn bl3178_degradation_at_exactly_ceiling_is_release_caches() {
        let ceiling = 80 * 1024 * 1024u64;
        assert_eq!(degradation_action(ceiling, ceiling), DegradationAction::ReleaseCaches,
            "BL3178: exactly at ceiling should start with cache release");
    }

    // -- Batch check ------------------------------------------------------

    #[test]
    fn bl3178_batch_check_finds_violations() {
        let apps: Vec<(&str, u64)> = vec![
            ("clock", 50 * 1024),     // 50 MB — under 80 MB ceiling ✓
            ("music", 200 * 1024),    // 200 MB — over 150 MB idle ceiling ✗
            ("files", 100 * 1024),    // 100 MB — under 200 MB ceiling ✓
        ];
        let violations = check_all_apps(&apps, false);
        assert_eq!(violations.len(), 1,
            "BL3178: only music should violate idle ceiling");
        assert_eq!(violations[0].app_name, "music");
    }

    #[test]
    fn bl3178_batch_check_no_violations() {
        let apps: Vec<(&str, u64)> = vec![
            ("clock", 50 * 1024),
            ("calendar", 40 * 1024),
        ];
        let violations = check_all_apps(&apps, false);
        assert!(violations.is_empty(),
            "BL3178: all apps within ceiling should produce no violations");
    }

    #[test]
    fn bl3178_batch_check_skips_unknown_apps() {
        let apps: Vec<(&str, u64)> = vec![
            ("unknown-app", 999 * 1024),
        ];
        let violations = check_all_apps(&apps, false);
        assert!(violations.is_empty(),
            "BL3178: unknown apps should be skipped, not flagged");
    }

    // -- Full scenario: idle measurement post-launch ----------------------

    #[test]
    fn bl3178_full_scenario_all_shipped_apps_within_idle_ceiling() {
        // Simulate RSS readings after 30s idle post-launch for all shipped apps.
        // These are representative values well within ceilings.
        let idle_readings: Vec<(&str, u64)> = vec![
            ("clock", 25 * 1024),           // 25 MB < 80 MB
            ("calendar", 30 * 1024),        // 30 MB < 80 MB
            ("calculator", 15 * 1024),      // 15 MB < 80 MB
            ("settings", 35 * 1024),        // 35 MB < 80 MB
            ("music", 60 * 1024),           // 60 MB < 150 MB
            ("photos", 80 * 1024),          // 80 MB < 150 MB
            ("image-viewer", 45 * 1024),    // 45 MB < 150 MB
            ("files", 90 * 1024),           // 90 MB < 200 MB
            ("store", 100 * 1024),          // 100 MB < 200 MB
            ("maps", 120 * 1024),           // 120 MB < 200 MB
            ("terminal", 50 * 1024),        // 50 MB < 200 MB
            ("system-monitor", 70 * 1024),  // 70 MB < 200 MB
        ];
        let violations = check_all_apps(&idle_readings, false);
        assert!(violations.is_empty(),
            "BL3178: all shipped apps must be within idle ceiling after 30s idle; violations: {:?}",
            violations.iter().map(|v| &v.app_name).collect::<Vec<_>>());
    }

    #[test]
    fn bl3178_full_scenario_media_app_workload_within_ceiling() {
        // Music with content loaded: 250 MB < 300 MB (150 * 2).
        let result = check_app_rss("music", 250 * 1024, true).unwrap();
        assert!(result.within_ceiling,
            "BL3178: music at 250 MB must be within 300 MB workload ceiling");
        assert_eq!(result.ceiling_bytes, 300 * 1024 * 1024);
    }

    #[test]
    fn bl3178_full_scenario_graceful_degradation_escalation() {
        let ceiling = IDLE_CEILING_SIMPLE_BYTES; // 80 MB
        // Verify escalation: 105% → caches, 120% → quality, 140% → suspend, 200% → terminate.
        assert_eq!(degradation_action((ceiling as f64 * 1.05) as u64, ceiling),
            DegradationAction::ReleaseCaches);
        assert_eq!(degradation_action((ceiling as f64 * 1.20) as u64, ceiling),
            DegradationAction::ReduceQuality);
        assert_eq!(degradation_action((ceiling as f64 * 1.40) as u64, ceiling),
            DegradationAction::SuspendBackground);
        assert_eq!(degradation_action(ceiling * 2, ceiling),
            DegradationAction::PrepareForTermination);
    }
}

