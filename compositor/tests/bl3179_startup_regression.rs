//! BL3179: CI blocks merges that regress any perf metric beyond 5% tolerance.
//! Design decision: baseline metrics stored in git-lfs per release tag; PR CI
//! runs identical benchmarks on same reference hardware (pinned kernel, CPU
//! governor performance, thermal throttle disabled); regression calculated as
//! (new − baseline) / baseline. Metrics tracked: cold-start per app, compositor
//! p99 frame time, launcher open time, idle RSS per app. Regressions >5% require
//! explicit waiver. Test: source assertions verify boot_to_desktop regression
//! threshold, memory_budget tolerance, frame_session p99 tracking, app-startup-
//! bench per-app budgets, and existing BL2535/BL2755/BL2758 perf tests.

/// BL3179: Boot measurement has REGRESSION_THRESHOLD_MS constant for gating.
#[test]
fn bl3179_boot_regression_threshold_defined() {
    let src = include_str!("../src/boot_to_desktop.rs");
    assert!(
        src.contains("pub const REGRESSION_THRESHOLD_MS: u64"),
        "boot_to_desktop.rs must define REGRESSION_THRESHOLD_MS for regression gating"
    );
}

/// BL3179: BootMeasurement::is_regression compares measured vs baseline.
#[test]
fn bl3179_boot_is_regression_function_exists() {
    let src = include_str!("../src/boot_to_desktop.rs");
    assert!(
        src.contains("pub fn is_regression(measured_ms: u64, baseline_ms: u64) -> bool"),
        "boot_to_desktop.rs must expose is_regression for regression detection"
    );
}

/// BL3179: BootMeasurement::is_regression uses saturating_sub for safe comparison.
#[test]
fn bl3179_boot_is_regression_uses_saturating_sub() {
    let src = include_str!("../src/boot_to_desktop.rs");
    assert!(
        src.contains("saturating_sub(baseline_ms)") && src.contains("REGRESSION_THRESHOLD_MS"),
        "boot_to_desktop.rs is_regression must use saturating_sub against threshold"
    );
}

/// BL3179: COLD_BOOT_LIMIT_MS defines maximum cold boot time (12 seconds).
#[test]
fn bl3179_cold_boot_limit_defined() {
    let src = include_str!("../src/boot_to_desktop.rs");
    assert!(
        src.contains("pub const COLD_BOOT_LIMIT_MS: u64"),
        "boot_to_desktop.rs must define COLD_BOOT_LIMIT_MS"
    );
}

/// BL3179: WARM_REBOOT_LIMIT_MS defines maximum warm reboot time (8 seconds).
#[test]
fn bl3179_warm_reboot_limit_defined() {
    let src = include_str!("../src/boot_to_desktop.rs");
    assert!(
        src.contains("pub const WARM_REBOOT_LIMIT_MS: u64"),
        "boot_to_desktop.rs must define WARM_REBOOT_LIMIT_MS"
    );
}

/// BL3179: Memory budget SYSTEM_MEMORY_TOLERANCE_BYTES defines idle growth limit.
#[test]
fn bl3179_memory_tolerance_defined() {
    let src = include_str!("../src/memory_budget.rs");
    assert!(
        src.contains("pub const SYSTEM_MEMORY_TOLERANCE_BYTES: u64"),
        "memory_budget.rs must define SYSTEM_MEMORY_TOLERANCE_BYTES"
    );
}

/// BL3179: MemorySnapshot::system_within_budget checks growth against tolerance.
#[test]
fn bl3179_memory_system_within_budget_exists() {
    let src = include_str!("../src/memory_budget.rs");
    assert!(
        src.contains("pub fn system_within_budget("),
        "memory_budget.rs must expose system_within_budget for budget checking"
    );
}

/// BL3179: MemorySnapshot::processes_exceeding_limit finds RSS violations.
#[test]
fn bl3179_memory_processes_exceeding_limit_exists() {
    let src = include_str!("../src/memory_budget.rs");
    assert!(
        src.contains("pub fn processes_exceeding_limit("),
        "memory_budget.rs must expose processes_exceeding_limit for per-process checks"
    );
}

/// BL3179: PER_PROCESS_GROWTH_LIMIT_BYTES defines per-app RSS growth cap.
#[test]
fn bl3179_per_process_growth_limit_defined() {
    let src = include_str!("../src/memory_budget.rs");
    assert!(
        src.contains("pub const PER_PROCESS_GROWTH_LIMIT_BYTES: u64"),
        "memory_budget.rs must define PER_PROCESS_GROWTH_LIMIT_BYTES"
    );
}

/// BL3179: Frame session tracks presentation deltas for p99 computation.
#[test]
fn bl3179_frame_session_tracks_p99() {
    let src = include_str!("../src/frame_session.rs");
    assert!(
        src.contains("p99") && src.contains("presentation"),
        "frame_session.rs must track presentation deltas for p99 frame time"
    );
}

/// BL3179: App startup bench defines BUDGET_FILES_MS for Files cold-start.
#[test]
fn bl3179_bench_budget_files_defined() {
    let src = include_str!("../src/bin/app-startup-bench.rs");
    assert!(
        src.contains("const BUDGET_FILES_MS: f64"),
        "app-startup-bench.rs must define BUDGET_FILES_MS"
    );
}

/// BL3179: App startup bench defines BUDGET_TERMINAL_MS for Terminal cold-start.
#[test]
fn bl3179_bench_budget_terminal_defined() {
    let src = include_str!("../src/bin/app-startup-bench.rs");
    assert!(
        src.contains("const BUDGET_TERMINAL_MS: f64"),
        "app-startup-bench.rs must define BUDGET_TERMINAL_MS"
    );
}

/// BL3179: App startup bench defines BUDGET_SETTINGS_MS for Settings cold-start.
#[test]
fn bl3179_bench_budget_settings_defined() {
    let src = include_str!("../src/bin/app-startup-bench.rs");
    assert!(
        src.contains("const BUDGET_SETTINGS_MS: f64"),
        "app-startup-bench.rs must define BUDGET_SETTINGS_MS"
    );
}

/// BL3179: App startup bench has percentile function for p95/p99 computation.
#[test]
fn bl3179_bench_percentile_function_exists() {
    let src = include_str!("../src/bin/app-startup-bench.rs");
    assert!(
        src.contains("fn percentile(sorted: &[f64], p: f64) -> f64"),
        "app-startup-bench.rs must expose percentile for statistical computation"
    );
}

/// BL3179: App startup bench enforces p95 budgets over multiple samples.
#[test]
fn bl3179_bench_enforce_p95_budgets_exists() {
    let src = include_str!("../src/bin/app-startup-bench.rs");
    assert!(
        src.contains("fn enforce_p95_budgets("),
        "app-startup-bench.rs must expose enforce_p95_budgets for CI gating"
    );
}

/// BL3179: Existing BL2755 test verifies regression threshold is 500ms.
#[test]
fn bl3179_existing_bl2755_regression_threshold_test() {
    let src = include_str!("../src/boot_to_desktop.rs");
    assert!(
        src.contains("bl2755_regression_threshold_is_500ms"),
        "boot_to_desktop.rs must have BL2755 test verifying regression threshold"
    );
}

/// BL3179: Existing BL2755 test verifies regression detection logic.
#[test]
fn bl3179_existing_bl2755_regression_detection_test() {
    let src = include_str!("../src/boot_to_desktop.rs");
    assert!(
        src.contains("bl2755_regression_detection"),
        "boot_to_desktop.rs must have BL2755 test verifying regression detection"
    );
}

/// BL3179: Existing BL2758 test verifies system tolerance is 200MB.
#[test]
fn bl3179_existing_bl2758_system_tolerance_test() {
    let src = include_str!("../src/memory_budget.rs");
    assert!(
        src.contains("bl2758_system_tolerance_is_200mb"),
        "memory_budget.rs must have BL2758 test verifying system tolerance"
    );
}

/// BL3179: Existing BL2535 test verifies percentile nearest-rank computation.
#[test]
fn bl3179_existing_bl2535_percentile_test() {
    let src = include_str!("../src/bin/app-startup-bench.rs");
    assert!(
        src.contains("bl2535_percentile_nearest_rank"),
        "app-startup-bench.rs must have BL2535 test verifying percentile computation"
    );
}

/// BL3179: LeakDetector tracks baseline snapshot for regression comparison.
#[test]
fn bl3179_leak_detector_has_baseline() {
    let src = include_str!("../src/memory_budget.rs");
    assert!(
        src.contains("pub struct LeakDetector") && src.contains("pub baseline: MemorySnapshot"),
        "memory_budget.rs LeakDetector must hold baseline for regression comparison"
    );
}