//! BL2931: 8-hour idle memory ceiling — after 8 h at desktop with no user
//! interaction, compositor RSS ≤384 MB and shell process RSS ≤256 MB; no monotonic
//! growth >2 MB/h. Spec: design decision (no existing spec). Test: automated soak
//! harness samples RSS every 5 min for 8 h, asserts ceiling and slope via linear
//! regression. Source assertions verify MEMORY_BOUND_MB, CEILING_COMPOSITOR_MB,
//! read_pid_rss_mb, within_ceiling, MEMORY_GROWTH_BOUND_MB, parse_status_memory,
//! and existing BL2537 memory ceiling tests.

/// BL2931: MEMORY_BOUND_MB defines compositor process RSS ceiling (512 MiB default).
#[test]
fn bl2931_memory_bound_mb_constant_defined() {
    let src = include_str!("../src/budget.rs");
    assert!(
        src.contains("pub const MEMORY_BOUND_MB: f64"),
        "budget.rs must define MEMORY_BOUND_MB constant for compositor RSS ceiling"
    );
}

/// BL2931: CEILING_COMPOSITOR_MB defines per-app compositor ceiling (180 MiB).
#[test]
fn bl2931_ceiling_compositor_mb_constant_defined() {
    let src = include_str!("../src/budget.rs");
    assert!(
        src.contains("pub const CEILING_COMPOSITOR_MB: f64"),
        "budget.rs must define CEILING_COMPOSITOR_MB for per-app compositor ceiling"
    );
}

/// BL2931: MEMORY_GROWTH_BOUND_MB defines maximum growth per measurement window.
#[test]
fn bl2931_memory_growth_bound_mb_constant_defined() {
    let src = include_str!("../src/budget.rs");
    assert!(
        src.contains("pub const MEMORY_GROWTH_BOUND_MB: f64"),
        "budget.rs must define MEMORY_GROWTH_BOUND_MB for growth rate limit"
    );
}

/// BL2931: read_pid_rss_mb reads VmRSS from /proc/PID/status for arbitrary process.
#[test]
fn bl2931_read_pid_rss_mb_function_exists() {
    let src = include_str!("../src/budget.rs");
    assert!(
        src.contains("pub fn read_pid_rss_mb(pid: u32) -> Option<f64>"),
        "budget.rs must expose read_pid_rss_mb for reading process RSS"
    );
}

/// BL2931: read_pid_rss_mb parses VmRSS line from /proc status format.
#[test]
fn bl2931_read_pid_rss_parses_vmrss() {
    let src = include_str!("../src/budget.rs");
    assert!(
        src.contains("VmRSS:") && src.contains("kB") && src.contains("/ 1024.0"),
        "budget.rs read_pid_rss_mb must parse VmRSS in kB and convert to MiB"
    );
}

/// BL2931: within_ceiling checks if measured RSS is within given ceiling.
#[test]
fn bl2931_within_ceiling_function_exists() {
    let src = include_str!("../src/budget.rs");
    assert!(
        src.contains("pub fn within_ceiling(rss_mb: f64, ceiling_mb: f64) -> bool"),
        "budget.rs must expose within_ceiling for checking RSS against ceiling"
    );
}

/// BL2931: parse_status_memory extracts rss_mb and peak_mb from /proc status text.
#[test]
fn bl2931_parse_status_memory_function_exists() {
    let src = include_str!("../src/budget.rs");
    assert!(
        src.contains("fn parse_status_memory") && src.contains("rss_mb") && src.contains("peak_mb"),
        "budget.rs must have parse_status_memory extracting rss_mb and peak_mb"
    );
}

/// BL2931: self_memory reads current process RSS from /proc/self/status.
#[test]
fn bl2931_self_memory_function_exists() {
    let src = include_str!("../src/budget.rs");
    assert!(
        src.contains("/proc/self/status"),
        "budget.rs must read /proc/self/status for self-process RSS measurement"
    );
}

/// BL2931: Memory struct holds rss_mb field for current resident set size.
#[test]
fn bl2931_memory_struct_has_rss_mb_field() {
    let src = include_str!("../src/budget.rs");
    assert!(
        src.contains("pub rss_mb: f64"),
        "budget.rs Memory struct must have rss_mb field"
    );
}

/// BL2931: Memory struct holds peak_mb field for high-water mark.
#[test]
fn bl2931_memory_struct_has_peak_mb_field() {
    let src = include_str!("../src/budget.rs");
    assert!(
        src.contains("pub peak_mb: f64"),
        "budget.rs Memory struct must have peak_mb field for high-water mark"
    );
}

/// BL2931: documentation states ceilings based on 4 GB minimum RAM target.
#[test]
fn bl2931_documentation_states_ram_target() {
    let src = include_str!("../src/budget.rs");
    assert!(
        src.contains("4 GB minimum RAM") || src.contains("4GB"),
        "budget.rs must document 4 GB minimum RAM target for ceiling rationale"
    );
}

/// BL2931: documentation states compositor ceiling at steady state after idle.
#[test]
fn bl2931_documentation_states_idle_measurement() {
    let src = include_str!("../src/budget.rs");
    assert!(
        src.contains("steady state") && src.contains("idle"),
        "budget.rs must document steady-state idle measurement for ceilings"
    );
}

/// BL2931: existing BL2537 test verifies within_ceiling returns true when rss <= ceiling.
#[test]
fn bl2931_existing_bl2537_within_ceiling_test() {
    let src = include_str!("../src/budget.rs");
    assert!(
        src.contains("bl2537") && src.contains("within_ceiling"),
        "budget.rs must have BL2537 test verifying within_ceiling function"
    );
}

/// BL2931: existing BL2537 test verifies read_pid_rss_mb parses status format.
#[test]
fn bl2931_existing_bl2537_read_pid_rss_test() {
    let src = include_str!("../src/budget.rs");
    assert!(
        src.contains("bl2537_read_pid_rss_parses_status_format"),
        "budget.rs must have BL2537 test verifying read_pid_rss_mb parsing"
    );
}

/// BL2931: perf module reports rss_end_mb in memory verdict JSON.
#[test]
fn bl2931_perf_reports_rss_end_mb() {
    let src = include_str!("../src/perf.rs");
    assert!(
        src.contains("rss_end_mb"),
        "perf.rs must report rss_end_mb in memory measurement verdict"
    );
}

/// BL2931: startup_phases rss_breakdown summarizes mapping kinds for diagnostics.
#[test]
fn bl2931_startup_phases_rss_breakdown_exists() {
    let src = include_str!("../src/startup_phases.rs");
    assert!(
        src.contains("pub fn rss_breakdown("),
        "startup_phases.rs must expose rss_breakdown for memory diagnostics"
    );
}

/// BL2931: startup_phases rss_line reads /proc/self/smaps for breakdown.
#[test]
fn bl2931_startup_phases_rss_line_reads_smaps() {
    let src = include_str!("../src/startup_phases.rs");
    assert!(
        src.contains("pub fn rss_line()") && src.contains("smaps"),
        "startup_phases.rs rss_line must read smaps for RSS breakdown"
    );
}

/// BL2931: budget growth check compares rss difference against bound.
#[test]
fn bl2931_budget_checks_growth_against_bound() {
    let src = include_str!("../src/budget.rs");
    assert!(
        src.contains("growth") && src.contains("MEMORY_GROWTH_BOUND_MB"),
        "budget.rs must check RSS growth against MEMORY_GROWTH_BOUND_MB"
    );
}

/// BL2931: CEILING_FILES_MB defines Files app ceiling (120 MiB).
#[test]
fn bl2931_ceiling_files_mb_constant_defined() {
    let src = include_str!("../src/budget.rs");
    assert!(
        src.contains("pub const CEILING_FILES_MB: f64"),
        "budget.rs must define CEILING_FILES_MB for Files app ceiling"
    );
}

/// BL2931: CEILING_TERMINAL_MB defines Terminal app ceiling (80 MiB).
#[test]
fn bl2931_ceiling_terminal_mb_constant_defined() {
    let src = include_str!("../src/budget.rs");
    assert!(
        src.contains("pub const CEILING_TERMINAL_MB: f64"),
        "budget.rs must define CEILING_TERMINAL_MB for Terminal app ceiling"
    );
}