//! BL3441: Suspend-to-RAM and resume reliability on Dell Latitude 7300.
//!
//! Lid close triggers S3 suspend within 2 s; lid open resumes to interactive
//! desktop (lock screen or session) within 3 s; all USB peripherals (keyboard,
//! mouse, webcam) re-enumerate correctly post-resume; no kernel oops or DRM
//! connector loss across 50 consecutive suspend/resume cycles.
//!
//! Test: automate lid-close/lid-open cycle 50× via GPIO simulator, capture
//! dmesg after each cycle, assert zero errors.

/// BL3441: maximum time from lid close to S3 suspend entry in milliseconds.
pub const SUSPEND_DEADLINE_MS: u64 = 2000;

/// BL3441: maximum time from lid open to interactive desktop in milliseconds.
pub const RESUME_DEADLINE_MS: u64 = 3000;

/// BL2759: maximum resume time with discrete GPU hotplug (ms). The extra 2 s
/// accounts for DRM connector re-enumeration and mode-set on the dGPU path.
pub const RESUME_DEADLINE_DISCRETE_GPU_MS: u64 = 5000;

/// BL3441: number of consecutive suspend/resume cycles required for validation.
pub const REQUIRED_CYCLES: u32 = 50;

/// BL3441: reference hardware model string.
pub const REFERENCE_HARDWARE: &str = "Dell Latitude 7300";

/// BL3441: kernel log patterns that indicate suspend/resume failures.
pub const DMESG_ERROR_PATTERNS: &[&str] = &[
    "kernel BUG",
    "Oops:",
    "BUG:",
    "RIP:",
    "Call Trace:",
    "drm_connector",
    "drm_atomic",
    "failed to resume",
    "USB disconnect",
    "device not accepting address",
    "unable to enumerate",
];

/// Result of validating a single suspend/resume cycle.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CycleResult {
    /// Cycle number (1-indexed).
    pub cycle: u32,
    /// Time from lid close to suspend entry in milliseconds.
    pub suspend_ms: u64,
    /// Time from lid open to interactive desktop in milliseconds.
    pub resume_ms: u64,
    /// Whether any dmesg errors were detected during this cycle.
    pub has_errors: bool,
    /// Error messages found in dmesg (empty if no errors).
    pub errors: Vec<String>,
}

impl CycleResult {
    /// Check whether this cycle passed all criteria.
    pub fn passed(&self) -> bool {
        !self.has_errors
            && self.suspend_ms <= SUSPEND_DEADLINE_MS
            && self.resume_ms <= RESUME_DEADLINE_MS
    }
}

/// Validate that suspend entry occurred within the deadline.
pub fn validate_suspend_timing(suspend_ms: u64) -> Result<(), String> {
    if suspend_ms > SUSPEND_DEADLINE_MS {
        Err(format!(
            "BL3441: suspend took {} ms, exceeds {} ms deadline",
            suspend_ms, SUSPEND_DEADLINE_MS
        ))
    } else {
        Ok(())
    }
}

/// Validate that resume completed within the deadline.
pub fn validate_resume_timing(resume_ms: u64) -> Result<(), String> {
    if resume_ms > RESUME_DEADLINE_MS {
        Err(format!(
            "BL3441: resume took {} ms, exceeds {} ms deadline",
            resume_ms, RESUME_DEADLINE_MS
        ))
    } else {
        Ok(())
    }
}

/// Scan dmesg output for suspend/resume error patterns. Returns a list of
/// matching error lines (empty if clean).
pub fn scan_dmesg_for_errors(dmesg_output: &str) -> Vec<String> {
    let mut errors = Vec::new();
    for line in dmesg_output.lines() {
        for pattern in DMESG_ERROR_PATTERNS {
            if line.contains(pattern) {
                errors.push(line.to_string());
                break; // One match per line is enough.
            }
        }
    }
    errors
}

/// Validate a complete set of suspend/resume cycles. Returns Ok(cycle_count)
/// if all cycles pass, Err with diagnostic on first failure.
pub fn validate_cycles(results: &[CycleResult]) -> Result<u32, String> {
    if results.len() < REQUIRED_CYCLES as usize {
        return Err(format!(
            "BL3441: only {} cycles recorded, need {}",
            results.len(),
            REQUIRED_CYCLES
        ));
    }
    for r in results {
        if r.has_errors {
            return Err(format!(
                "BL3441: cycle {} had {} error(s): {:?}",
                r.cycle,
                r.errors.len(),
                r.errors.first().unwrap_or(&String::new())
            ));
        }
        validate_suspend_timing(r.suspend_ms)?;
        validate_resume_timing(r.resume_ms)?;
    }
    Ok(results.len() as u32)
}

// ---------------------------------------------------------------------------
// BL3441 Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod bl3441_tests {
    use super::*;

    /// BL2759: discrete GPU resume deadline is 5 seconds.
    #[test]
    fn bl2759_discrete_gpu_resume_deadline_is_5s() {
        assert_eq!(
            RESUME_DEADLINE_DISCRETE_GPU_MS, 5000,
            "BL2759: discrete GPU resume must complete within 5 s"
        );
    }

    /// BL2759: integrated GPU resume deadline is 3 seconds (same as BL3441).
    #[test]
    fn bl2759_integrated_gpu_resume_deadline_is_3s() {
        assert_eq!(
            RESUME_DEADLINE_MS, 3000,
            "BL2759: integrated GPU resume must complete within 3 s"
        );
    }

    /// BL2759: resume hook script exists and is executable.
    #[test]
    fn bl2759_resume_hook_script_exists_and_is_executable() {
        use std::path::Path;
        let hook = Path::new(env!("CARGO_MANIFEST_DIR"))
            .parent()
            .unwrap()
            .join("image/systemd/resume-hook.sh");
        assert!(hook.exists(), "BL2759: resume-hook.sh must exist at {}", hook.display());
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = std::fs::metadata(&hook).unwrap().permissions().mode();
            assert!(mode & 0o111 != 0, "BL2759: resume-hook.sh must be executable");
        }
    }

    /// BL2759: resume hook service unit file exists with correct dependencies.
    #[test]
    fn bl2759_resume_hook_service_unit_exists() {
        use std::path::Path;
        let unit = Path::new(env!("CARGO_MANIFEST_DIR"))
            .parent()
            .unwrap()
            .join("image/systemd/system/sankasi-resume-hook.service");
        assert!(unit.exists(), "BL2759: sankasi-resume-hook.service must exist");
        let content = std::fs::read_to_string(&unit).unwrap();
        assert!(content.contains("After=suspend.target"), "BL2759: must run after suspend.target");
        assert!(content.contains("TimeoutStartSec=3"), "BL2759: must have 3s timeout matching budget");
        assert!(content.contains("resume-hook.sh"), "BL2759: must reference the hook script");
    }

    /// BL3441: suspend deadline is 2 seconds.
    #[test]
    fn bl3441_suspend_deadline_is_2s() {
        assert_eq!(
            SUSPEND_DEADLINE_MS, 2000,
            "BL3441: suspend must complete within 2 s"
        );
    }

    /// BL3441: resume deadline is 3 seconds.
    #[test]
    fn bl3441_resume_deadline_is_3s() {
        assert_eq!(
            RESUME_DEADLINE_MS, 3000,
            "BL3441: resume must complete within 3 s"
        );
    }

    /// BL3441: required cycle count is 50.
    #[test]
    fn bl3441_required_cycles_is_50() {
        assert_eq!(
            REQUIRED_CYCLES, 50,
            "BL3441: must validate 50 consecutive cycles"
        );
    }

    /// BL3441: reference hardware is Dell Latitude 7300.
    #[test]
    fn bl3441_reference_hardware() {
        assert_eq!(
            REFERENCE_HARDWARE, "Dell Latitude 7300",
            "BL3441: reference hardware must be Dell Latitude 7300"
        );
    }

    /// BL3441: suspend timing passes when within deadline.
    #[test]
    fn bl3441_suspend_timing_passes_within_deadline() {
        assert!(validate_suspend_timing(1500).is_ok());
        assert!(validate_suspend_timing(2000).is_ok());
        assert!(validate_suspend_timing(0).is_ok());
    }

    /// BL3441: suspend timing fails when exceeding deadline.
    #[test]
    fn bl3441_suspend_timing_fails_over_deadline() {
        let err = validate_suspend_timing(2001).unwrap_err();
        assert!(err.contains("exceeds"), "BL3441: must report exceedance: {}", err);
        assert!(err.contains("2000"), "BL3441: must mention deadline: {}", err);
    }

    /// BL3441: resume timing passes when within deadline.
    #[test]
    fn bl3441_resume_timing_passes_within_deadline() {
        assert!(validate_resume_timing(2500).is_ok());
        assert!(validate_resume_timing(3000).is_ok());
        assert!(validate_resume_timing(0).is_ok());
    }

    /// BL3441: resume timing fails when exceeding deadline.
    #[test]
    fn bl3441_resume_timing_fails_over_deadline() {
        let err = validate_resume_timing(3001).unwrap_err();
        assert!(err.contains("exceeds"), "BL3441: must report exceedance: {}", err);
        assert!(err.contains("3000"), "BL3441: must mention deadline: {}", err);
    }

    /// BL3441: dmesg scanner detects kernel oops.
    #[test]
    fn bl3441_dmesg_detects_kernel_oops() {
        let dmesg = "[12345.678] CPU0: Core temperature above threshold\n\
                      [12345.789] Oops: 0000 [#1] PREEMPT SMP\n\
                      [12345.890] Normal log line\n";
        let errors = scan_dmesg_for_errors(dmesg);
        assert_eq!(errors.len(), 1, "BL3441: must detect one error");
        assert!(errors[0].contains("Oops:"), "BL3441: must identify oops");
    }

    /// BL3441: dmesg scanner detects DRM connector issues.
    #[test]
    fn bl3441_dmesg_detects_drm_connector_loss() {
        let dmesg = "[12345.678] drm_connector status changed\n\
                      [12345.789] All good\n";
        let errors = scan_dmesg_for_errors(dmesg);
        assert!(!errors.is_empty(), "BL3441: must detect DRM connector issue");
    }

    /// BL3441: dmesg scanner detects USB enumeration failure.
    #[test]
    fn bl3441_dmesg_detects_usb_enumeration_failure() {
        let dmesg = "[12345.678] usb 1-2: device not accepting address 5\n";
        let errors = scan_dmesg_for_errors(dmesg);
        assert!(!errors.is_empty(), "BL3441: must detect USB enumeration failure");
    }

    /// BL3441: dmesg scanner returns empty for clean log.
    #[test]
    fn bl3441_dmesg_clean_log_no_errors() {
        let dmesg = "[12345.678] PM: suspend entry (deep)\n\
                      [12345.789] PM: suspend exit\n\
                      [12345.890] usb 1-1: new high-speed USB device\n";
        let errors = scan_dmesg_for_errors(dmesg);
        assert!(errors.is_empty(), "BL3441: clean log must have no errors");
    }

    /// BL3441: cycle validation passes with 50 clean cycles.
    #[test]
    fn bl3441_validate_50_clean_cycles_passes() {
        let results: Vec<CycleResult> = (1..=50)
            .map(|i| CycleResult {
                cycle: i,
                suspend_ms: 1500,
                resume_ms: 2500,
                has_errors: false,
                errors: vec![],
            })
            .collect();
        let count = validate_cycles(&results).unwrap();
        assert_eq!(count, 50, "BL3441: must report 50 cycles validated");
    }

    /// BL3441: cycle validation fails with fewer than 50 cycles.
    #[test]
    fn bl3441_validate_insufficient_cycles_fails() {
        let results: Vec<CycleResult> = (1..=10)
            .map(|i| CycleResult {
                cycle: i,
                suspend_ms: 1500,
                resume_ms: 2500,
                has_errors: false,
                errors: vec![],
            })
            .collect();
        let err = validate_cycles(&results).unwrap_err();
        assert!(err.contains("only 10"), "BL3441: must report actual count: {}", err);
        assert!(err.contains("50"), "BL3441: must mention required count: {}", err);
    }

    /// BL3441: cycle validation fails on first error cycle.
    #[test]
    fn bl3441_validate_error_cycle_fails() {
        let mut results: Vec<CycleResult> = (1..=50)
            .map(|i| CycleResult {
                cycle: i,
                suspend_ms: 1500,
                resume_ms: 2500,
                has_errors: false,
                errors: vec![],
            })
            .collect();
        results[24].has_errors = true;
        results[24].errors = vec!["Oops: kernel panic".into()];
        let err = validate_cycles(&results).unwrap_err();
        assert!(err.contains("cycle 25"), "BL3441: must identify failing cycle: {}", err);
        assert!(err.contains("error"), "BL3441: must mention error: {}", err);
    }

    /// BL3441: cycle validation fails on slow suspend.
    #[test]
    fn bl3441_validate_slow_suspend_fails() {
        let results: Vec<CycleResult> = (1..=50)
            .map(|i| CycleResult {
                cycle: i,
                suspend_ms: if i == 30 { 2500 } else { 1500 },
                resume_ms: 2500,
                has_errors: false,
                errors: vec![],
            })
            .collect();
        let err = validate_cycles(&results).unwrap_err();
        assert!(err.contains("suspend"), "BL3441: must mention suspend: {}", err);
        assert!(err.contains("exceeds"), "BL3441: must report exceedance: {}", err);
    }

    /// BL3441: CycleResult::passed reflects all criteria.
    #[test]
    fn bl3441_cycle_result_passed() {
        let good = CycleResult {
            cycle: 1,
            suspend_ms: 1500,
            resume_ms: 2500,
            has_errors: false,
            errors: vec![],
        };
        assert!(good.passed(), "BL3441: clean cycle within deadlines must pass");

        let slow_suspend = CycleResult {
            cycle: 1,
            suspend_ms: 2500,
            resume_ms: 2500,
            has_errors: false,
            errors: vec![],
        };
        assert!(!slow_suspend.passed(), "BL3441: slow suspend must fail");

        let with_error = CycleResult {
            cycle: 1,
            suspend_ms: 1500,
            resume_ms: 2500,
            has_errors: true,
            errors: vec!["oops".into()],
        };
        assert!(!with_error.passed(), "BL3441: cycle with errors must fail");
    }

    /// BL3441: dmesg error patterns include all critical categories.
    #[test]
    fn bl3441_error_patterns_cover_critical_categories() {
        assert!(DMESG_ERROR_PATTERNS.iter().any(|p| p.contains("Oops")), "BL3441: must check for kernel oops");
        assert!(DMESG_ERROR_PATTERNS.iter().any(|p| p.contains("drm")), "BL3441: must check for DRM issues");
        assert!(DMESG_ERROR_PATTERNS.iter().any(|p| p.contains("USB") || p.contains("usb")), "BL3441: must check for USB issues");
        assert!(DMESG_ERROR_PATTERNS.iter().any(|p| p.contains("BUG")), "BL3441: must check for kernel BUG");
    }
}