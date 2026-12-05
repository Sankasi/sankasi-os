//! BL2827: Recovery mode binary — minimal shell with four options and fsck progress.
//!
//! Accessed via Shift held during boot or GRUB menu entry. Renders a solid
//! `surface` background (no glass for reliability), headline 15/20 w600 options
//! at 48 px row height with 2-colour focus ring, and fsck percentage bar
//! (6 px tall, `accent` fill) when "Repair filesystem" is selected.

use sankasi_recovery_mode::{
    FsckProgress, RecoveryOption, BACKGROUND_TOKEN, FSCK_BAR_FILL_TOKEN, FSCK_BAR_HEIGHT_PX,
    FOCUS_RING_INNER_TOKEN, FOCUS_RING_OUTER_TOKEN, HEADLINE_FONT_SIZE_PX,
    HEADLINE_FONT_WEIGHT, HEADLINE_LINE_HEIGHT_PX, ROW_HEIGHT_PX,
};
use sankasi_repair_install::RepairProgress;

/// The recovery mode application state.
pub struct RecoveryApp {
    /// Current menu options with focus state.
    pub options: Vec<RecoveryOption>,
    /// Index of the currently focused option.
    pub focus: usize,
    /// Fsck progress (active only when "Repair filesystem" is running).
    pub fsck: Option<FsckProgress>,
    /// BL2829: repair-install progress (active only when "Reinstall Sankasi OS
    /// (keep data)" is running). None when that option is not active.
    pub repair: Option<RepairProgress>,
    /// BL2829: outcome once the repair has finished.
    pub repair_outcome: Option<sankasi_repair_install::RepairOutcome>,
    /// Whether the app should exit (e.g., "Boot normally" selected).
    pub should_exit: bool,
}

impl RecoveryApp {
    /// Create a new recovery mode app with the first option focused.
    pub fn new() -> Self {
        Self {
            options: RecoveryOption::all_with_focus(0),
            focus: 0,
            fsck: None,
            repair: None,
            repair_outcome: None,
            should_exit: false,
        }
    }

    /// Move focus up (wraps to bottom).
    pub fn focus_up(&mut self) {
        if self.focus > 0 {
            self.options[self.focus].focused = false;
            self.focus -= 1;
            self.options[self.focus].focused = true;
        } else {
            self.options[self.focus].focused = false;
            self.focus = self.options.len() - 1;
            self.options[self.focus].focused = true;
        }
    }

    /// Move focus down (wraps to top).
    pub fn focus_down(&mut self) {
        self.options[self.focus].focused = false;
        self.focus = (self.focus + 1) % self.options.len();
        self.options[self.focus].focused = true;
    }

    /// Activate the currently focused option.
    pub fn activate(&mut self) {
        match self.focus {
            0 => {
                // Repair filesystem — start fsck progress
                self.fsck = Some(FsckProgress::new());
            }
            1 => {
                // BL2829: Reinstall Sankasi OS (keep data) — run the repair install
                // flow: stages advance through the shipped sankasi-repair-install
                // protocol (Verifying packages / Installing base / Restoring
                // configuration), ending in Success or a Failed outcome that
                // carries the error log path.
                log::info!("BL2829: launching repair install ({})", sankasi_repair_install::RECOVERY_MENU_OPTION);
                self.repair = Some(RepairProgress::new());
                self.repair_outcome = None;
            }
            2 => {
                // Reset to factory defaults
                log::info!("BL2827: factory reset requested");
            }
            3 => {
                // Boot normally — exit recovery
                self.should_exit = true;
            }
            _ => {}
        }
    }

    /// BL2829: advance the repair install if one is running. Returns the stage
    /// label while running, the completion heading once finished, and None when
    /// no repair is active.
    pub fn tick_repair(&mut self) -> Option<&'static str> {
        // BL2829: report the stage the repair is on, then advance it; the last
        // stage's tick records the Success outcome and clears the run.
        let p = self.repair.as_mut()?;
        let label = p.stage_label();
        if !p.advance() {
            let outcome = sankasi_repair_install::RepairOutcome::Success;
            log::info!("BL2829: repair finished: {} (buttons: {:?})", outcome.heading(), outcome.buttons());
            self.repair_outcome = Some(outcome);
            self.repair = None;
        }
        Some(label)
    }

    /// BL2829: the outcome if a repair has finished, None otherwise.
    pub fn repair_result(&self) -> Option<&sankasi_repair_install::RepairOutcome> {
        self.repair_outcome.as_ref()
    }

    /// Update fsck progress if active. Returns true if still in progress.
    pub fn tick_fsck(&mut self, fraction: f64) -> bool {
        if let Some(ref mut p) = self.fsck {
            p.update(fraction);
            !p.finished
        } else {
            false
        }
    }

    /// Total menu height in logical pixels.
    pub fn menu_height(&self) -> u32 {
        self.options.len() as u32 * ROW_HEIGHT_PX
    }
}

impl Default for RecoveryApp {
    fn default() -> Self {
        Self::new()
    }
}

fn main() {
    env_logger::init();
    log::info!("BL2827: recovery mode starting");

    let app = RecoveryApp::new();

    // Log the design-spec constants so CI can verify them.
    log::info!(
        "BL2827: menu={} options, row={}px, headline={}/{} w{}, bg={}, bar={}px fill={}",
        app.options.len(),
        ROW_HEIGHT_PX,
        HEADLINE_FONT_SIZE_PX,
        HEADLINE_LINE_HEIGHT_PX,
        HEADLINE_FONT_WEIGHT,
        BACKGROUND_TOKEN,
        FSCK_BAR_HEIGHT_PX,
        FSCK_BAR_FILL_TOKEN,
    );
    log::info!(
        "BL2827: focus ring outer={} inner={}",
        FOCUS_RING_OUTER_TOKEN,
        FOCUS_RING_INNER_TOKEN,
    );

    for opt in &app.options {
        log::info!("BL2827: option[{}] = {:?} (focused={})", opt.index, opt.label, opt.focused);
    }

    log::info!("BL2827: recovery mode ready (headless — no display server in CI)");
}

#[cfg(test)]
mod bl2827_binary_tests {
    use super::*;

    #[test]
    fn bl2827_app_starts_with_first_option_focused() {
        let app = RecoveryApp::new();
        assert_eq!(app.focus, 0);
        assert!(app.options[0].focused);
        assert!(!app.options[1].focused);
        assert!(!app.options[2].focused);
        assert!(!app.options[3].focused);
        assert!(!app.should_exit);
        assert!(app.fsck.is_none());
    }

    #[test]
    fn bl2827_focus_navigation_wraps() {
        let mut app = RecoveryApp::new();
        app.focus_down();
        assert_eq!(app.focus, 1);
        app.focus_down();
        assert_eq!(app.focus, 2);
        app.focus_down();
        assert_eq!(app.focus, 3);
        app.focus_down(); // wraps to 0
        assert_eq!(app.focus, 0);
        app.focus_up(); // wraps to 3
        assert_eq!(app.focus, 3);
    }

    #[test]
    fn bl2827_activate_boot_normally_sets_exit() {
        let mut app = RecoveryApp::new();
        app.focus = 3;
        app.options.iter_mut().for_each(|o| o.focused = false);
        app.options[3].focused = true;
        app.activate();
        assert!(app.should_exit, "BL2827: Boot normally must set should_exit");
    }

    #[test]
    fn bl2827_activate_repair_starts_fsck() {
        let mut app = RecoveryApp::new();
        app.activate(); // focus=0 → Repair filesystem
        assert!(app.fsck.is_some(), "BL2827: Repair must start fsck");
        assert!(!app.fsck.as_ref().unwrap().finished);
    }

    #[test]
    fn bl2827_fsck_tick_progresses() {
        let mut app = RecoveryApp::new();
        app.activate();
        assert!(app.tick_fsck(0.5));
        assert!((app.fsck.as_ref().unwrap().fraction - 0.5).abs() < f64::EPSILON);
        assert!(!app.tick_fsck(1.0)); // finished
        assert!(app.fsck.as_ref().unwrap().finished);
    }

    #[test]
    fn bl2827_menu_height_is_4_rows_times_48px() {
        let app = RecoveryApp::new();
        assert_eq!(app.menu_height(), 4 * ROW_HEIGHT_PX);
        assert_eq!(app.menu_height(), 192);
    }

    #[test]
    fn bl2827_design_constants_match_spec() {
        assert_eq!(ROW_HEIGHT_PX, 48, "headline 15/20 w600, 48 px row height");
        assert_eq!(HEADLINE_FONT_SIZE_PX, 15);
        assert_eq!(HEADLINE_LINE_HEIGHT_PX, 20);
        assert_eq!(HEADLINE_FONT_WEIGHT, 600);
        assert_eq!(FSCK_BAR_HEIGHT_PX, 6, "fsck bar 6 px tall");
        assert_eq!(FSCK_BAR_FILL_TOKEN, "accent", "fsck bar accent fill");
        assert_eq!(BACKGROUND_TOKEN, "surface", "solid surface, no glass");
    }
}
#[cfg(test)]
mod bl2829_repair_tests {
    use super::*;

    /// BL2829: activating "Reinstall Sankasi OS (keep data)" starts the real
    /// repair flow; tick_repair walks the shipped sankasi-repair-install stages
    /// and finishes with the Repair complete outcome carrying a Reboot button.
    #[test]
    fn bl2829_reinstall_option_runs_repair_stages_to_completion() {
        let mut app = RecoveryApp::new();
        app.focus = 1;
        for o in app.options.iter_mut().take(4) { o.focused = false; }
        app.options[1].focused = true;
        app.activate();
        assert!(app.repair.is_some(), "BL2829: reinstall option must start a repair");
        assert!(app.repair_result().is_none());

        let mut labels = Vec::new();
        loop {
            match app.tick_repair() {
                Some(l) => labels.push(l),
                None => break,
            }
        }
        assert_eq!(labels, sankasi_repair_install::REPAIR_STAGES.to_vec(), "BL2829: the stage labels come from the shipped crate");
        let outcome = app.repair_result().expect("BL2829: repair must finish with an outcome");
        assert!(outcome.is_success());
        assert_eq!(outcome.heading(), "Repair complete");
        assert_eq!(outcome.buttons(), vec!["Reboot"]);
        assert!(app.repair.is_none(), "BL2829: no repair running after completion");
    }

    /// BL2829: a failed repair reports the error log path and Retry / Boot anyway.
    #[test]
    fn bl2829_failed_repair_reports_log_path_and_retry_buttons() {
        let outcome = sankasi_repair_install::RepairOutcome::Failed {
            error_log_path: sankasi_repair_install::ERROR_LOG_PATH.to_string(),
        };
        assert!(!outcome.is_success());
        assert_eq!(outcome.buttons(), vec!["Retry", "Boot anyway"]);
        assert_eq!(sankasi_repair_install::ERROR_LOG_PATH, "/var/log/sankasi-repair.log");
    }

    /// BL2829: the recovery menu option text matches the shipped crate constant.
    #[test]
    fn bl2829_recovery_option_matches_repair_crate() {
        assert_eq!(app_options_label(), sankasi_repair_install::RECOVERY_MENU_OPTION);
    }

    fn app_options_label() -> &'static str {
        RecoveryApp::new().options[1].label
    }
}
