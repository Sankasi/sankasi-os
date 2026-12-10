//! BL3104: Users pane Password Change dialog model.
//!
//! Dialog dimensions: 360×240 px. Requires current password, new password
//! (min 8 chars), and confirm new password. Submit is disabled until strength
//! ≥ medium and both new-password fields match. Strength meter uses three
//! segments: weak/danger, medium/warning, strong/success. Meter fill animates
//! with light.settle (200 ms) per fluid.md Appendix B.
#![allow(dead_code)] // BL4845 warnings sweep: pre-existing unused items, removal is out of scope

// ---------------------------------------------------------------------------
// Dialog dimensions
// ---------------------------------------------------------------------------

/// Dialog width in logical pixels.
pub const DIALOG_W: u32 = 360;

/// Dialog height in logical pixels.
pub const DIALOG_H: u32 = 240;

// ---------------------------------------------------------------------------
// Password requirements
// ---------------------------------------------------------------------------

/// Minimum password length.
pub const MIN_PASSWORD_LEN: usize = 8;

/// Duration of the strength meter fill animation (ms).
pub const METER_ANIMATION_MS: u64 = 200;

// ---------------------------------------------------------------------------
// Strength levels
// ---------------------------------------------------------------------------

/// Password strength level for the three-segment meter.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PasswordStrength {
    /// Weak: fewer than MIN_PASSWORD_LEN chars, or only one character class.
    Weak,
    /// Medium: meets minimum length with at least two character classes.
    Medium,
    /// Strong: meets minimum length with three or more character classes.
    Strong,
}

impl PasswordStrength {
    /// The colour token name for this strength level.
    pub fn colour_token(self) -> &'static str {
        match self {
            PasswordStrength::Weak => "danger",
            PasswordStrength::Medium => "warning",
            PasswordStrength::Strong => "success",
        }
    }

    /// Number of filled segments in the three-segment meter (1, 2, or 3).
    pub fn filled_segments(self) -> u8 {
        match self {
            PasswordStrength::Weak => 1,
            PasswordStrength::Medium => 2,
            PasswordStrength::Strong => 3,
        }
    }

    /// Whether this strength level permits submission.
    pub fn allows_submit(self) -> bool {
        !matches!(self, PasswordStrength::Weak)
    }
}

/// Compute password strength from the raw password string.
///
/// Scoring:
/// - Below `MIN_PASSWORD_LEN` → Weak
/// - At least `MIN_PASSWORD_LEN` with 1 character class → Weak
/// - At least `MIN_PASSWORD_LEN` with 2 character classes → Medium
/// - At least `MIN_PASSWORD_LEN` with 3+ character classes → Strong
///
/// Character classes: lowercase, uppercase, digit, special.
pub fn compute_strength(password: &str) -> PasswordStrength {
    if password.len() < MIN_PASSWORD_LEN {
        return PasswordStrength::Weak;
    }

    let mut classes: u8 = 0;
    let has_lower = password.chars().any(|c| c.is_ascii_lowercase());
    let has_upper = password.chars().any(|c| c.is_ascii_uppercase());
    let has_digit = password.chars().any(|c| c.is_ascii_digit());
    let has_special = password.chars().any(|c| !c.is_ascii_alphanumeric());

    if has_lower { classes += 1; }
    if has_upper { classes += 1; }
    if has_digit { classes += 1; }
    if has_special { classes += 1; }

    match classes {
        0 | 1 => PasswordStrength::Weak,
        2 => PasswordStrength::Medium,
        _ => PasswordStrength::Strong,
    }
}

// ---------------------------------------------------------------------------
// Dialog state
// ---------------------------------------------------------------------------

/// Headless password change dialog state for testing.
#[derive(Clone, Debug)]
pub struct PasswordChangeDialog {
    /// Current (old) password field value.
    pub current_password: String,
    /// New password field value.
    pub new_password: String,
    /// Confirm new password field value.
    pub confirm_password: String,
    /// Cached strength of the new password.
    pub strength: PasswordStrength,
}

impl PasswordChangeDialog {
    /// Create a new empty dialog.
    pub fn new() -> Self {
        Self {
            current_password: String::new(),
            new_password: String::new(),
            confirm_password: String::new(),
            strength: PasswordStrength::Weak,
        }
    }

    /// Update the new password field and recompute strength.
    pub fn set_new_password(&mut self, password: &str) {
        self.new_password = password.to_string();
        self.strength = compute_strength(password);
    }

    /// Update the confirm password field.
    pub fn set_confirm_password(&mut self, password: &str) {
        self.confirm_password = password.to_string();
    }

    /// Update the current password field.
    pub fn set_current_password(&mut self, password: &str) {
        self.current_password = password.to_string();
    }

    /// Whether the new password and confirm fields match.
    pub fn passwords_match(&self) -> bool {
        !self.new_password.is_empty() && self.new_password == self.confirm_password
    }

    /// Whether the Submit button should be enabled.
    ///
    /// Submit requires:
    /// 1. Current password is non-empty
    /// 2. New password strength ≥ Medium
    /// 3. New password and confirm password match
    pub fn submit_enabled(&self) -> bool {
        !self.current_password.is_empty()
            && self.strength.allows_submit()
            && self.passwords_match()
    }

    /// The number of filled meter segments for the current strength.
    pub fn meter_segments(&self) -> u8 {
        self.strength.filled_segments()
    }

    /// The colour token for the current strength meter.
    pub fn meter_colour(&self) -> &'static str {
        self.strength.colour_token()
    }
}

impl Default for PasswordChangeDialog {
    fn default() -> Self {
        Self::new()
    }
}

// ---------------------------------------------------------------------------
// BL3104 tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod bl3104_tests {
    use super::*;

    // -- Constants --------------------------------------------------------

    #[test]
    fn bl3104_dialog_dimensions() {
        assert_eq!(DIALOG_W, 360, "BL3104: dialog width must be 360 px");
        assert_eq!(DIALOG_H, 240, "BL3104: dialog height must be 240 px");
    }

    #[test]
    fn bl3104_min_password_length_is_8() {
        assert_eq!(MIN_PASSWORD_LEN, 8, "BL3104: minimum password length must be 8");
    }

    #[test]
    fn bl3104_meter_animation_is_200ms() {
        assert_eq!(
            METER_ANIMATION_MS, 200,
            "BL3104: meter fill must animate with light.settle (200 ms)"
        );
    }

    // -- Strength computation ---------------------------------------------

    #[test]
    fn bl3104_empty_password_is_weak() {
        assert_eq!(compute_strength(""), PasswordStrength::Weak);
    }

    #[test]
    fn bl3104_short_password_is_weak() {
        assert_eq!(compute_strength("Ab1!"), PasswordStrength::Weak);
        assert_eq!(compute_strength("abc1234"), PasswordStrength::Weak);
    }

    #[test]
    fn bl3104_single_class_at_min_length_is_weak() {
        assert_eq!(compute_strength("abcdefgh"), PasswordStrength::Weak);
        assert_eq!(compute_strength("ABCDEFGH"), PasswordStrength::Weak);
        assert_eq!(compute_strength("12345678"), PasswordStrength::Weak);
    }

    #[test]
    fn bl3104_two_classes_at_min_length_is_medium() {
        assert_eq!(compute_strength("abcdefgH"), PasswordStrength::Medium);
        assert_eq!(compute_strength("abcdefg1"), PasswordStrength::Medium);
        assert_eq!(compute_strength("Abcdefgh"), PasswordStrength::Medium);
    }

    #[test]
    fn bl3104_three_classes_is_strong() {
        assert_eq!(compute_strength("Abcdefg1"), PasswordStrength::Strong);
        assert_eq!(compute_strength("Abcdef1!"), PasswordStrength::Strong);
        assert_eq!(compute_strength("aB1!efgh"), PasswordStrength::Strong);
    }

    #[test]
    fn bl3104_four_classes_is_strong() {
        assert_eq!(compute_strength("Abc1!efg"), PasswordStrength::Strong);
        assert_eq!(compute_strength("P@ssw0rd"), PasswordStrength::Strong);
    }

    // -- Strength properties ----------------------------------------------

    #[test]
    fn bl3104_weak_does_not_allow_submit() {
        assert!(!PasswordStrength::Weak.allows_submit());
    }

    #[test]
    fn bl3104_medium_allows_submit() {
        assert!(PasswordStrength::Medium.allows_submit());
    }

    #[test]
    fn bl3104_strong_allows_submit() {
        assert!(PasswordStrength::Strong.allows_submit());
    }

    #[test]
    fn bl3104_weak_fills_one_segment() {
        assert_eq!(PasswordStrength::Weak.filled_segments(), 1);
    }

    #[test]
    fn bl3104_medium_fills_two_segments() {
        assert_eq!(PasswordStrength::Medium.filled_segments(), 2);
    }

    #[test]
    fn bl3104_strong_fills_three_segments() {
        assert_eq!(PasswordStrength::Strong.filled_segments(), 3);
    }

    #[test]
    fn bl3104_strength_colour_tokens() {
        assert_eq!(PasswordStrength::Weak.colour_token(), "danger");
        assert_eq!(PasswordStrength::Medium.colour_token(), "warning");
        assert_eq!(PasswordStrength::Strong.colour_token(), "success");
    }

    // -- Dialog state: submit gating --------------------------------------

    #[test]
    fn bl3104_submit_disabled_when_empty() {
        let d = PasswordChangeDialog::new();
        assert!(!d.submit_enabled(), "BL3104: submit must be disabled on empty dialog");
    }

    #[test]
    fn bl3104_submit_disabled_with_weak_password() {
        let mut d = PasswordChangeDialog::new();
        d.set_current_password("oldpass");
        d.set_new_password("weak");
        d.set_confirm_password("weak");
        assert!(!d.submit_enabled(), "BL3104: submit must be disabled for weak password");
    }

    #[test]
    fn bl3104_submit_disabled_when_passwords_differ() {
        let mut d = PasswordChangeDialog::new();
        d.set_current_password("oldpass");
        d.set_new_password("Abcdefg1");
        d.set_confirm_password("Abcdefg2");
        assert!(
            !d.submit_enabled(),
            "BL3104: submit must be disabled when passwords do not match"
        );
    }

    #[test]
    fn bl3104_submit_disabled_without_current_password() {
        let mut d = PasswordChangeDialog::new();
        d.set_new_password("Abcdefg1");
        d.set_confirm_password("Abcdefg1");
        assert!(
            !d.submit_enabled(),
            "BL3104: submit must be disabled without current password"
        );
    }

    #[test]
    fn bl3104_submit_enabled_with_strong_matching_passwords() {
        let mut d = PasswordChangeDialog::new();
        d.set_current_password("oldpass");
        d.set_new_password("Abcdefg1");
        d.set_confirm_password("Abcdefg1");
        assert!(
            d.submit_enabled(),
            "BL3104: submit must be enabled with strong matching passwords and current password"
        );
    }

    #[test]
    fn bl3104_submit_enabled_with_medium_matching_passwords() {
        let mut d = PasswordChangeDialog::new();
        d.set_current_password("oldpass");
        d.set_new_password("Abcdefgh");
        d.set_confirm_password("Abcdefgh");
        assert!(
            d.submit_enabled(),
            "BL3104: submit must be enabled with medium matching passwords"
        );
    }

    // -- Meter state ------------------------------------------------------

    #[test]
    fn bl3104_meter_segments_track_strength() {
        let mut d = PasswordChangeDialog::new();
        assert_eq!(d.meter_segments(), 1);

        d.set_new_password("abcdefgh");
        assert_eq!(d.meter_segments(), 1, "single class = weak = 1 segment");

        d.set_new_password("Abcdefgh");
        assert_eq!(d.meter_segments(), 2, "two classes = medium = 2 segments");

        d.set_new_password("Abcdefg1");
        assert_eq!(d.meter_segments(), 3, "three classes = strong = 3 segments");
    }

    #[test]
    fn bl3104_meter_colour_tracks_strength() {
        let mut d = PasswordChangeDialog::new();
        assert_eq!(d.meter_colour(), "danger");

        d.set_new_password("Abcdefgh");
        assert_eq!(d.meter_colour(), "warning");

        d.set_new_password("Abcdefg1");
        assert_eq!(d.meter_colour(), "success");
    }

    // -- Password match ---------------------------------------------------

    #[test]
    fn bl3104_passwords_match_when_identical() {
        let mut d = PasswordChangeDialog::new();
        d.set_new_password("test");
        d.set_confirm_password("test");
        assert!(d.passwords_match());
    }

    #[test]
    fn bl3104_passwords_do_not_match_when_different() {
        let mut d = PasswordChangeDialog::new();
        d.set_new_password("test1");
        d.set_confirm_password("test2");
        assert!(!d.passwords_match());
    }

    #[test]
    fn bl3104_passwords_do_not_match_when_empty() {
        let d = PasswordChangeDialog::new();
        assert!(!d.passwords_match(), "empty fields must not count as matching");
    }
}