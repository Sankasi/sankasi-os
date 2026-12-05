//! BL2827: Recovery mode menu and fsck progress display.
//!
//! Recovery mode accessed via Shift held during boot or GRUB menu; presents
//! minimal shell with four options: "Repair filesystem", "Reinstall Sankasi OS
//! (keep data)", "Reset to factory defaults", "Boot normally". Each option uses
//! headline 15/20 w600, 48 px row height, 2-colour focus ring per
//! focus-ring-and-rulings.md §2.2. Background solid `surface` (no glass effects
//! for reliability). Fsck progress shown as percentage bar (6 px tall, `accent` fill).

/// The four recovery mode menu options in display order.
pub const RECOVERY_OPTIONS: &[&str] = &[
    "Repair filesystem",
    "Reinstall Sankasi OS (keep data)",
    "Reset to factory defaults",
    "Boot normally",
];

/// Row height for each recovery menu option in logical pixels.
pub const ROW_HEIGHT_PX: u32 = 48;

/// Headline font size in px for menu options.
pub const HEADLINE_FONT_SIZE_PX: u32 = 15;

/// Headline line height in px for menu options.
pub const HEADLINE_LINE_HEIGHT_PX: u32 = 20;

/// Headline font weight for menu options.
pub const HEADLINE_FONT_WEIGHT: u32 = 600;

/// Fsck progress bar height in logical pixels.
pub const FSCK_BAR_HEIGHT_PX: u32 = 6;

/// Progress bar fill colour token reference.
pub const FSCK_BAR_FILL_TOKEN: &str = "accent";

/// Background colour token for recovery mode (solid, no glass).
pub const BACKGROUND_TOKEN: &str = "surface";

/// Focus ring specification: 2-colour ring per focus-ring-and-rulings.md §2.2.
pub const FOCUS_RING_OUTER_TOKEN: &str = "focus_ring_outer";
pub const FOCUS_RING_INNER_TOKEN: &str = "focus_ring_inner";

/// A recovery mode menu option with its index and selection state.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RecoveryOption {
    /// Zero-based index in the menu.
    pub index: usize,
    /// Display label.
    pub label: &'static str,
    /// Whether this option is currently focused.
    pub focused: bool,
}

impl RecoveryOption {
    /// Create all four recovery options with none focused.
    pub fn all() -> Vec<Self> {
        RECOVERY_OPTIONS
            .iter()
            .enumerate()
            .map(|(i, label)| Self {
                index: i,
                label,
                focused: false,
            })
            .collect()
    }

    /// Create all four recovery options with the given index focused.
    pub fn all_with_focus(focus_index: usize) -> Vec<Self> {
        let mut opts = Self::all();
        if let Some(opt) = opts.get_mut(focus_index) {
            opt.focused = true;
        }
        opts
    }
}

/// Fsck (filesystem check) progress state.
#[derive(Clone, Debug, PartialEq)]
pub struct FsckProgress {
    /// Progress fraction from 0.0 to 1.0.
    pub fraction: f64,
    /// Whether fsck has completed.
    pub finished: bool,
}

impl FsckProgress {
    /// Create initial progress at zero.
    pub fn new() -> Self {
        Self {
            fraction: 0.0,
            finished: false,
        }
    }

    /// Update progress to a new fraction (clamped to 0.0–1.0).
    pub fn update(&mut self, fraction: f64) {
        self.fraction = fraction.clamp(0.0, 1.0);
        if self.fraction >= 1.0 {
            self.finished = true;
        }
    }

    /// Mark fsck as complete.
    pub fn complete(&mut self) {
        self.fraction = 1.0;
        self.finished = true;
    }

    /// The filled width of the progress bar given a total bar width.
    pub fn filled_width(&self, total_width_px: u32) -> u32 {
        ((self.fraction * total_width_px as f64).round() as u32).min(total_width_px)
    }
}

impl Default for FsckProgress {
    fn default() -> Self {
        Self::new()
    }
}

// ---------------------------------------------------------------------------
// BL2827: headless tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod bl2827_tests {
    use super::*;

    #[test]
    fn bl2827_four_recovery_options_in_order() {
        assert_eq!(RECOVERY_OPTIONS.len(), 4, "BL2827: exactly four recovery options");
        assert_eq!(RECOVERY_OPTIONS[0], "Repair filesystem");
        assert_eq!(RECOVERY_OPTIONS[1], "Reinstall Sankasi OS (keep data)");
        assert_eq!(RECOVERY_OPTIONS[2], "Reset to factory defaults");
        assert_eq!(RECOVERY_OPTIONS[3], "Boot normally");
    }

    #[test]
    fn bl2827_row_height_is_48px() {
        assert_eq!(ROW_HEIGHT_PX, 48, "BL2827: each option row must be 48 px tall");
    }

    #[test]
    fn bl2827_headline_typography() {
        assert_eq!(HEADLINE_FONT_SIZE_PX, 15, "BL2827: headline 15 px");
        assert_eq!(HEADLINE_LINE_HEIGHT_PX, 20, "BL2827: headline 20 px line-height");
        assert_eq!(HEADLINE_FONT_WEIGHT, 600, "BL2827: headline weight 600");
    }

    #[test]
    fn bl2827_fsck_bar_is_6px_tall_with_accent_fill() {
        assert_eq!(FSCK_BAR_HEIGHT_PX, 6, "BL2827: fsck bar must be 6 px tall");
        assert_eq!(FSCK_BAR_FILL_TOKEN, "accent", "BL2827: fsck bar uses accent token");
    }

    #[test]
    fn bl2827_background_is_solid_surface_no_glass() {
        assert_eq!(BACKGROUND_TOKEN, "surface", "BL2827: background must be solid surface");
        // Design decision: no glass effects for reliability in recovery mode
    }

    #[test]
    fn bl2827_focus_ring_is_two_colour() {
        assert_eq!(FOCUS_RING_OUTER_TOKEN, "focus_ring_outer");
        assert_eq!(FOCUS_RING_INNER_TOKEN, "focus_ring_inner");
    }

    #[test]
    fn bl2827_recovery_option_all_creates_four_unfocused() {
        let opts = RecoveryOption::all();
        assert_eq!(opts.len(), 4);
        for opt in &opts {
            assert!(!opt.focused, "BL2827: default options must not be focused");
        }
        assert_eq!(opts[0].label, "Repair filesystem");
        assert_eq!(opts[3].label, "Boot normally");
    }

    #[test]
    fn bl2827_recovery_option_focus_selection() {
        let opts = RecoveryOption::all_with_focus(1);
        assert!(!opts[0].focused, "BL2827: non-selected must not be focused");
        assert!(opts[1].focused, "BL2827: selected option must be focused");
        assert!(!opts[2].focused);
        assert!(!opts[3].focused);
    }

    #[test]
    fn bl2827_fsck_progress_starts_at_zero() {
        let p = FsckProgress::new();
        assert!((p.fraction - 0.0).abs() < f64::EPSILON);
        assert!(!p.finished);
    }

    #[test]
    fn bl2827_fsck_progress_update_clamps() {
        let mut p = FsckProgress::new();
        p.update(0.5);
        assert!((p.fraction - 0.5).abs() < f64::EPSILON);
        assert!(!p.finished);

        p.update(1.5); // over 1.0 should clamp
        assert!((p.fraction - 1.0).abs() < f64::EPSILON);
        assert!(p.finished, "BL2827: reaching 1.0 must mark finished");

        p.update(-0.5); // under 0.0 should clamp
        assert!((p.fraction - 0.0).abs() < f64::EPSILON);
    }

    #[test]
    fn bl2827_fsck_progress_filled_width() {
        let mut p = FsckProgress::new();
        assert_eq!(p.filled_width(200), 0, "BL2827: 0% → 0 px filled");

        p.update(0.5);
        assert_eq!(p.filled_width(200), 100, "BL2827: 50% → 100 px of 200");

        p.complete();
        assert_eq!(p.filled_width(200), 200, "BL2827: 100% → full width");
    }

    #[test]
    fn bl2827_fsck_complete_marks_finished() {
        let mut p = FsckProgress::new();
        p.update(0.75);
        assert!(!p.finished);
        p.complete();
        assert!(p.finished);
        assert!((p.fraction - 1.0).abs() < f64::EPSILON);
    }

    #[test]
    fn bl2827_keyboard_navigation_contract() {
        // Recovery mode uses keyboard navigation (arrow keys + Enter).
        // Verify that focus can move through all four options.
        for focus_idx in 0..4 {
            let opts = RecoveryOption::all_with_focus(focus_idx);
            let focused_count = opts.iter().filter(|o| o.focused).count();
            assert_eq!(focused_count, 1, "BL2827: exactly one option focused at index {}", focus_idx);
            assert_eq!(opts[focus_idx].label, RECOVERY_OPTIONS[focus_idx]);
        }
    }
}