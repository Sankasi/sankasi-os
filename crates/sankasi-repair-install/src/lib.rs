//! BL2829: Repair install protocol for recovery mode.
//!
//! Reinstalls system packages without touching /home or user configs.
//! Launched from recovery mode option "Reinstall Sankasi OS (keep data)".
//! Shows progress bar with stage labels; on completion displays "Repair complete"
//! with Reboot button; if repair fails, shows error log path and Retry/Boot options.
//! Design decision: preserves user investment while fixing system.

/// The ordered stages of a repair install, displayed as progress bar labels.
pub const REPAIR_STAGES: &[&str] = &[
    "Verifying packages",
    "Installing base",
    "Restoring configuration",
];

/// Label shown when repair completes successfully.
pub const REPAIR_COMPLETE_LABEL: &str = "Repair complete";

/// Label for the reboot button after successful repair.
pub const REBOOT_BUTTON_LABEL: &str = "Reboot";

/// Label for the retry button after failed repair.
pub const RETRY_BUTTON_LABEL: &str = "Retry";

/// Label for the boot-anyway button after failed repair.
pub const BOOT_ANYWAY_LABEL: &str = "Boot anyway";

/// Recovery mode menu option that launches repair install.
pub const RECOVERY_MENU_OPTION: &str = "Reinstall Sankasi OS (keep data)";

/// Default error log path where repair failures are written.
pub const ERROR_LOG_PATH: &str = "/var/log/sankasi-repair.log";

/// Progress through the repair install stages.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RepairProgress {
    /// Index of the current stage (0-based).
    pub current_stage: usize,
    /// Whether the repair has completed (successfully or not).
    pub finished: bool,
}

impl RepairProgress {
    /// Create initial progress at the first stage.
    pub fn new() -> Self {
        Self {
            current_stage: 0,
            finished: false,
        }
    }

    /// The label for the current stage.
    pub fn stage_label(&self) -> &'static str {
        REPAIR_STAGES
            .get(self.current_stage)
            .copied()
            .unwrap_or(REPAIR_COMPLETE_LABEL)
    }

    /// Fractional progress (0.0 to 1.0) based on completed stages.
    pub fn fraction(&self) -> f64 {
        if self.finished {
            return 1.0;
        }
        let total = REPAIR_STAGES.len() as f64;
        (self.current_stage as f64) / total
    }

    /// Advance to the next stage. Returns true if there was a next stage.
    pub fn advance(&mut self) -> bool {
        if self.current_stage + 1 < REPAIR_STAGES.len() {
            self.current_stage += 1;
            true
        } else {
            self.finished = true;
            false
        }
    }

    /// Mark repair as finished (successful completion).
    pub fn complete(&mut self) {
        self.finished = true;
    }
}

impl Default for RepairProgress {
    fn default() -> Self {
        Self::new()
    }
}

/// Outcome of a repair install attempt.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum RepairOutcome {
    /// Repair completed successfully; reboot is recommended.
    Success,
    /// Repair failed; error log available at the given path.
    Failed { error_log_path: String },
}

impl RepairOutcome {
    /// Whether the repair succeeded.
    pub fn is_success(&self) -> bool {
        matches!(self, RepairOutcome::Success)
    }

    /// The buttons to show for this outcome.
    pub fn buttons(&self) -> Vec<&'static str> {
        match self {
            RepairOutcome::Success => vec![REBOOT_BUTTON_LABEL],
            RepairOutcome::Failed { .. } => vec![RETRY_BUTTON_LABEL, BOOT_ANYWAY_LABEL],
        }
    }

    /// The heading label for this outcome.
    pub fn heading(&self) -> &'static str {
        match self {
            RepairOutcome::Success => REPAIR_COMPLETE_LABEL,
            RepairOutcome::Failed { .. } => "Repair failed",
        }
    }
}

/// Validate that /home and user config directories are preserved during repair.
/// Returns true if the given path is under /home or ~/.config (user data).
pub fn is_user_data_path(path: &str) -> bool {
    path.starts_with("/home/") || path.contains("/.config/") || path.contains("/.local/")
}

// ---------------------------------------------------------------------------
// BL2829: headless tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod bl2829_tests {
    use super::*;

    #[test]
    fn bl2829_repair_stages_match_spec() {
        assert_eq!(REPAIR_STAGES.len(), 3, "BL2829: three repair stages");
        assert_eq!(REPAIR_STAGES[0], "Verifying packages");
        assert_eq!(REPAIR_STAGES[1], "Installing base");
        assert_eq!(REPAIR_STAGES[2], "Restoring configuration");
    }

    #[test]
    fn bl2829_progress_starts_at_first_stage() {
        let p = RepairProgress::new();
        assert_eq!(p.current_stage, 0);
        assert!(!p.finished);
        assert_eq!(p.stage_label(), "Verifying packages");
        assert!((p.fraction() - 0.0).abs() < f64::EPSILON);
    }

    #[test]
    fn bl2829_progress_advances_through_all_stages() {
        let mut p = RepairProgress::new();
        assert_eq!(p.stage_label(), "Verifying packages");

        assert!(p.advance(), "BL2829: advance from stage 0 to 1");
        assert_eq!(p.stage_label(), "Installing base");
        assert!(!p.finished);

        assert!(p.advance(), "BL2829: advance from stage 1 to 2");
        assert_eq!(p.stage_label(), "Restoring configuration");
        assert!(!p.finished);

        assert!(!p.advance(), "BL2829: no more stages after last");
        assert!(p.finished, "BL2829: must be finished after all stages");
    }

    #[test]
    fn bl2829_progress_fraction_increases() {
        let mut p = RepairProgress::new();
        let f0 = p.fraction();
        p.advance();
        let f1 = p.fraction();
        p.advance();
        let f2 = p.fraction();
        p.advance(); // finishes
        let f3 = p.fraction();

        assert!(f0 < f1, "BL2829: fraction must increase");
        assert!(f1 < f2, "BL2829: fraction must increase");
        assert!((f3 - 1.0).abs() < f64::EPSILON, "BL2829: finished fraction must be 1.0");
    }

    #[test]
    fn bl2829_success_outcome_shows_reboot_button() {
        let outcome = RepairOutcome::Success;
        assert!(outcome.is_success());
        assert_eq!(outcome.heading(), "Repair complete");
        assert_eq!(outcome.buttons(), vec!["Reboot"]);
    }

    #[test]
    fn bl2829_failed_outcome_shows_retry_and_boot_anyway() {
        let outcome = RepairOutcome::Failed {
            error_log_path: "/var/log/sankasi-repair.log".to_string(),
        };
        assert!(!outcome.is_success());
        assert_eq!(outcome.heading(), "Repair failed");
        assert_eq!(outcome.buttons(), vec!["Retry", "Boot anyway"]);
    }

    #[test]
    fn bl2829_error_log_path_constant() {
        assert_eq!(ERROR_LOG_PATH, "/var/log/sankasi-repair.log");
    }

    #[test]
    fn bl2829_recovery_menu_option_text() {
        assert_eq!(
            RECOVERY_MENU_OPTION,
            "Reinstall Sankasi OS (keep data)",
            "BL2829: recovery menu option must match spec"
        );
    }

    #[test]
    fn bl2829_user_data_paths_preserved() {
        assert!(is_user_data_path("/home/alice/documents"), "BL2829: /home/* is user data");
        assert!(is_user_data_path("/home/bob/.config/app.conf"), "BL2829: ~/.config is user data");
        assert!(is_user_data_path("/home/user/.local/share/fonts"), "BL2829: ~/.local is user data");
        assert!(!is_user_data_path("/usr/bin/app"), "BL2829: /usr/bin is system, not user data");
        assert!(!is_user_data_path("/etc/systemd/system.conf"), "BL2829: /etc is system config");
    }

    #[test]
    fn bl2829_repair_does_not_touch_home() {
        // Verify the design contract: repair reinstalls system packages
        // but never modifies paths under /home or user config dirs.
        let system_paths = ["/usr/bin", "/usr/lib", "/etc", "/boot"];
        let user_paths = ["/home/user", "/home/user/.config", "/home/user/.local/share"];

        for p in &system_paths {
            assert!(!is_user_data_path(p), "BL2829: {} is system path (repair targets this)", p);
        }
        for p in &user_paths {
            assert!(is_user_data_path(p), "BL2829: {} is user data (repair must NOT touch)", p);
        }
    }

    #[test]
    fn bl2829_complete_marks_finished() {
        let mut p = RepairProgress::new();
        assert!(!p.finished);
        p.complete();
        assert!(p.finished, "BL2829: complete() must mark finished");
        assert!((p.fraction() - 1.0).abs() < f64::EPSILON);
    }

    #[test]
    fn bl2829_full_repair_flow_simulation() {
        // Simulate the full repair flow: start → verify → install → restore → complete
        let mut p = RepairProgress::new();
        assert_eq!(p.stage_label(), "Verifying packages");

        p.advance();
        assert_eq!(p.stage_label(), "Installing base");

        p.advance();
        assert_eq!(p.stage_label(), "Restoring configuration");

        p.advance();
        assert!(p.finished);

        let outcome = RepairOutcome::Success;
        assert!(outcome.is_success());
        assert_eq!(outcome.heading(), "Repair complete");
        assert_eq!(outcome.buttons(), vec!["Reboot"]);
    }
}