//! BL3167: Installer user account creation — inline validation and password strength.
//!
//! Form column 400 px max-width centred in 800×600 content area, 16 px gap
//! (`space.4`) between fields. Username validates `[a-z_][a-z0-9_-]*` real-time
//! with `danger` caption + 12×12 circle-exclamation icon fading in at `instant`
//! (80 ms). Password strength meter uses three segments: Weak=`danger`,
//! Fair=`warning`, Strong=`success`; label right-aligned 8 px from meter in
//! `caption` 12/16.
#![allow(dead_code)] // BL4845 warnings sweep: pre-existing unused items, removal is out of scope

// ---------------------------------------------------------------------------
// Form layout constants (installer-and-notifications.md §2.1)
// ---------------------------------------------------------------------------

/// Maximum width of the form column in logical pixels.
pub const FORM_MAX_WIDTH: u32 = 400;

/// Content area width for the installer user setup screen.
pub const CONTENT_WIDTH: u32 = 800;

/// Content area height for the installer user setup screen.
pub const CONTENT_HEIGHT: u32 = 600;

/// Vertical gap between form fields (`space.4` = 16 px).
pub const FIELD_GAP: u32 = 16;

/// Horizontal offset to centre the form column in the content area.
pub const FORM_OFFSET_X: u32 = (CONTENT_WIDTH - FORM_MAX_WIDTH) / 2;

// ---------------------------------------------------------------------------
// Inline validation constants (installer-and-notifications.md §2.2)
// ---------------------------------------------------------------------------

/// Duration of the error caption/icon fade-in animation (`instant` = 80 ms per look-and-feel.md §9).
pub const ERROR_FADE_IN_MS: u64 = 80;

/// BL3432: duration for password strength meter update animation (`fast` = 140 ms per look-and-feel.md §9).
pub const STRENGTH_METER_UPDATE_MS: u64 = 140;

/// BL3432: maximum time allowed for duplicate username check (`base` = 220 ms per look-and-feel.md §9).
pub const DUPLICATE_CHECK_BUDGET_MS: u64 = 220;

/// BL3432: the colour token for error caption text below the field (installer-and-notifications.md §2.1).
pub const ERROR_CAPTION_TOKEN: &str = "text_secondary";

/// Width and height of the circle-exclamation icon beside the error caption.
pub const ERROR_ICON_SIZE: u32 = 12;

/// Gap between the error icon and the error caption text.
pub const ERROR_ICON_GAP: u32 = 4;

/// The colour token for inline validation errors.
pub const ERROR_COLOUR_TOKEN: &str = "danger";

// ---------------------------------------------------------------------------
// Password strength meter constants (installer-and-notifications.md §2.3)
// ---------------------------------------------------------------------------

/// Number of segments in the password strength meter.
pub const METER_SEGMENTS: u8 = 3;

/// Height of each meter segment bar.
pub const METER_SEGMENT_HEIGHT: u32 = 4;

/// Gap between meter segments.
pub const METER_SEGMENT_GAP: u32 = 2;

/// Gap between the meter and its label.
pub const METER_LABEL_GAP: u32 = 8;

/// Colour token for Weak password strength.
pub const STRENGTH_WEAK_TOKEN: &str = "danger";

/// Colour token for Fair password strength.
pub const STRENGTH_FAIR_TOKEN: &str = "warning";

/// Colour token for Strong password strength.
pub const STRENGTH_STRONG_TOKEN: &str = "success";

/// Map a password strength level to its colour token.
pub fn strength_colour_token(strength: super::state::PasswordStrength) -> &'static str {
    match strength {
        super::state::PasswordStrength::Weak => STRENGTH_WEAK_TOKEN,
        super::state::PasswordStrength::Fair => STRENGTH_FAIR_TOKEN,
        super::state::PasswordStrength::Strong => STRENGTH_STRONG_TOKEN,
    }
}

/// Number of filled meter segments for a given strength level.
pub fn strength_filled_segments(strength: super::state::PasswordStrength) -> u8 {
    match strength {
        super::state::PasswordStrength::Weak => 1,
        super::state::PasswordStrength::Fair => 2,
        super::state::PasswordStrength::Strong => 3,
    }
}

// ---------------------------------------------------------------------------
// Validation state
// ---------------------------------------------------------------------------

/// Real-time validation state for the user account form.
#[derive(Clone, Debug)]
pub struct UserAccountValidation {
    /// Current username input.
    pub username: String,
    /// Current password input.
    pub password: String,
    /// Current password confirmation input.
    pub password_confirm: String,
    /// Whether the username error is currently visible.
    pub username_error_visible: bool,
    /// BL3432: whether the duplicate username error is currently visible.
    pub duplicate_error_visible: bool,
    /// Current password strength.
    pub password_strength: super::state::PasswordStrength,
}

impl UserAccountValidation {
    /// Create a new empty validation state.
    pub fn new() -> Self {
        Self {
            username: String::new(),
            password: String::new(),
            password_confirm: String::new(),
            username_error_visible: false,
            duplicate_error_visible: false, // BL3432
            password_strength: super::state::PasswordStrength::Weak,
        }
    }

    /// Update the username field and recompute validation.
    /// Returns true if the error visibility changed.
    /// BL3432: also checks for duplicate usernames via username_exists().
    pub fn set_username(&mut self, name: &str) -> bool {
        self.username = name.to_string();
        let was_visible = self.username_error_visible;
        let was_dup = self.duplicate_error_visible;
        self.username_error_visible = super::state::username_error(name).is_some();
        // BL3432: duplicate check only when format is valid (no format error shown).
        self.duplicate_error_visible = !self.username_error_visible && super::state::username_exists(name);
        was_visible != self.username_error_visible || was_dup != self.duplicate_error_visible
    }

    /// Update the password field and recompute strength.
    pub fn set_password(&mut self, pw: &str) {
        self.password = pw.to_string();
        self.password_strength = super::state::PasswordStrength::from_password(pw);
    }

    /// Update the password confirmation field.
    pub fn set_password_confirm(&mut self, pw: &str) {
        self.password_confirm = pw.to_string();
    }

    /// Whether the username is currently valid (no error shown).
    pub fn username_valid(&self) -> bool {
        !self.username_error_visible
    }

    /// Whether passwords match and are non-empty.
    pub fn passwords_match(&self) -> bool {
        !self.password.is_empty() && self.password == self.password_confirm
    }

    /// Whether the entire form is valid for proceeding.
    pub fn form_valid(&self) -> bool {
        !self.username.is_empty()
            && self.username_valid()
            && self.passwords_match()
            && self.password_strength != super::state::PasswordStrength::Weak
    }

    /// The error message to display, if any.
    pub fn error_message(&self) -> Option<&'static str> {
        if self.username_error_visible {
            Some(super::state::USERNAME_ERROR)
        } else {
            None
        }
    }
}

impl Default for UserAccountValidation {
    fn default() -> Self {
        Self::new()
    }
}

// ---------------------------------------------------------------------------
// BL3167 tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod bl3167_tests {
    use super::*;
    use crate::state::PasswordStrength;

    // -- Form layout constants ------------------------------------------

    #[test]
    fn bl3167_form_max_width_is_400() {
        assert_eq!(FORM_MAX_WIDTH, 400, "BL3167: form column must be 400 px max-width");
    }

    #[test]
    fn bl3167_content_area_is_800x600() {
        assert_eq!(CONTENT_WIDTH, 800, "BL3167: content area width must be 800 px");
        assert_eq!(CONTENT_HEIGHT, 600, "BL3167: content area height must be 600 px");
    }

    #[test]
    fn bl3167_field_gap_is_space_4() {
        assert_eq!(FIELD_GAP, 16, "BL3167: field gap must be space.4 (16 px)");
    }

    #[test]
    fn bl3167_form_is_centred() {
        assert_eq!(
            FORM_OFFSET_X,
            (CONTENT_WIDTH - FORM_MAX_WIDTH) / 2,
            "BL3167: form must be centred in content area"
        );
        assert_eq!(FORM_OFFSET_X, 200);
    }

    // -- Inline validation constants ------------------------------------

    #[test]
    fn bl3167_error_fade_in_is_instant_80ms() {
        assert_eq!(
            ERROR_FADE_IN_MS, 80,
            "BL3167: error fade-in must be instant (80 ms) per look-and-feel.md §9"
        );
    }

    #[test]
    fn bl3167_error_icon_is_12x12() {
        assert_eq!(ERROR_ICON_SIZE, 12, "BL3167: circle-exclamation icon must be 12×12 px");
    }

    #[test]
    fn bl3167_error_colour_is_danger() {
        assert_eq!(ERROR_COLOUR_TOKEN, "danger", "BL3167: error caption must use danger token");
    }

    // -- Password meter constants ---------------------------------------

    #[test]
    fn bl3167_meter_has_three_segments() {
        assert_eq!(METER_SEGMENTS, 3, "BL3167: password meter must have three segments");
    }

    #[test]
    fn bl3167_strength_weak_is_danger() {
        assert_eq!(STRENGTH_WEAK_TOKEN, "danger");
    }

    #[test]
    fn bl3167_strength_fair_is_warning() {
        assert_eq!(STRENGTH_FAIR_TOKEN, "warning");
    }

    #[test]
    fn bl3167_strength_strong_is_success() {
        assert_eq!(STRENGTH_STRONG_TOKEN, "success");
    }

    #[test]
    fn bl3167_strength_colour_mapping() {
        assert_eq!(strength_colour_token(PasswordStrength::Weak), "danger");
        assert_eq!(strength_colour_token(PasswordStrength::Fair), "warning");
        assert_eq!(strength_colour_token(PasswordStrength::Strong), "success");
    }

    #[test]
    fn bl3167_strength_filled_segments() {
        assert_eq!(strength_filled_segments(PasswordStrength::Weak), 1);
        assert_eq!(strength_filled_segments(PasswordStrength::Fair), 2);
        assert_eq!(strength_filled_segments(PasswordStrength::Strong), 3);
    }

    // -- Username validation: invalid inputs ----------------------------

    #[test]
    fn bl3167_uppercase_start_shows_error() {
        let mut v = UserAccountValidation::new();
        let changed = v.set_username("Admin");
        assert!(changed, "BL3167: error must appear for uppercase start");
        assert!(v.username_error_visible);
        assert_eq!(v.error_message(), Some(crate::state::USERNAME_ERROR));
    }

    #[test]
    fn bl3167_digit_start_shows_error() {
        let mut v = UserAccountValidation::new();
        v.set_username("1bad");
        assert!(v.username_error_visible, "BL3167: digit start must show error");
    }

    #[test]
    fn bl3167_space_in_name_shows_error() {
        let mut v = UserAccountValidation::new();
        v.set_username("has space");
        assert!(v.username_error_visible, "BL3167: space in username must show error");
    }

    #[test]
    fn bl3167_uppercase_in_middle_shows_error() {
        let mut v = UserAccountValidation::new();
        v.set_username("user_Name");
        assert!(v.username_error_visible, "BL3167: uppercase in middle must show error");
    }

    #[test]
    fn bl3167_special_char_shows_error() {
        let mut v = UserAccountValidation::new();
        v.set_username("user@name");
        assert!(v.username_error_visible, "BL3167: special char must show error");
    }

    #[test]
    fn bl3167_error_text_matches_spec() {
        let mut v = UserAccountValidation::new();
        v.set_username("Admin");
        let msg = v.error_message().unwrap();
        assert_eq!(
            msg,
            "Username must start with a-z or _ and contain only a-z, 0-9, _ or -",
            "BL3167: error text must match spec exactly"
        );
    }

    // -- Username validation: valid inputs ------------------------------

    #[test]
    fn bl3167_lowercase_start_is_valid() {
        let mut v = UserAccountValidation::new();
        v.set_username("alice");
        assert!(!v.username_error_visible, "BL3167: lowercase start must be valid");
        assert!(v.username_valid());
    }

    #[test]
    fn bl3167_underscore_start_is_valid() {
        let mut v = UserAccountValidation::new();
        v.set_username("_system");
        assert!(!v.username_error_visible, "BL3167: underscore start must be valid");
    }

    #[test]
    fn bl3167_digits_after_start_are_valid() {
        let mut v = UserAccountValidation::new();
        v.set_username("user123");
        assert!(!v.username_error_visible);
    }

    #[test]
    fn bl3167_hyphen_and_underscore_are_valid() {
        let mut v = UserAccountValidation::new();
        v.set_username("my-user_name");
        assert!(!v.username_error_visible);
    }

    #[test]
    fn bl3167_single_char_is_valid() {
        let mut v = UserAccountValidation::new();
        v.set_username("a");
        assert!(!v.username_error_visible);
    }

    // -- Error clears within 1 frame ------------------------------------

    #[test]
    fn bl3167_error_clears_when_fixed() {
        let mut v = UserAccountValidation::new();
        v.set_username("Admin");
        assert!(v.username_error_visible);
        let changed = v.set_username("admin");
        assert!(changed, "BL3167: error must clear when username becomes valid");
        assert!(!v.username_error_visible);
        assert_eq!(v.error_message(), None);
    }

    #[test]
    fn bl3167_error_appears_within_one_frame() {
        let mut v = UserAccountValidation::new();
        // Type one invalid character — error must appear immediately (within 1 frame).
        let changed = v.set_username("A");
        assert!(changed, "BL3167: error must appear within 1 frame of invalid input");
        assert!(v.username_error_visible);
    }

    // -- Password strength transitions ----------------------------------

    #[test]
    fn bl3167_empty_password_is_weak() {
        let mut v = UserAccountValidation::new();
        v.set_password("");
        assert_eq!(v.password_strength, PasswordStrength::Weak);
        assert_eq!(strength_filled_segments(v.password_strength), 1);
    }

    #[test]
    fn bl3167_short_password_is_weak() {
        let mut v = UserAccountValidation::new();
        v.set_password("abc");
        assert_eq!(v.password_strength, PasswordStrength::Weak);
    }

    #[test]
    fn bl3167_eight_chars_two_classes_is_fair() {
        let mut v = UserAccountValidation::new();
        v.set_password("Abcdefg1");
        assert_eq!(v.password_strength, PasswordStrength::Fair);
        assert_eq!(strength_filled_segments(v.password_strength), 2);
    }

    #[test]
    fn bl3167_twelve_chars_three_classes_is_strong() {
        let mut v = UserAccountValidation::new();
        v.set_password("Abcdefgh123!");
        assert_eq!(v.password_strength, PasswordStrength::Strong);
        assert_eq!(strength_filled_segments(v.password_strength), 3);
    }

    #[test]
    fn bl3167_meter_transitions_across_three_levels() {
        let mut v = UserAccountValidation::new();

        v.set_password("ab");
        assert_eq!(v.password_strength, PasswordStrength::Weak, "level 1: weak");

        v.set_password("Abcdefg1");
        assert_eq!(v.password_strength, PasswordStrength::Fair, "level 2: fair");

        v.set_password("Abcdefgh123!");
        assert_eq!(v.password_strength, PasswordStrength::Strong, "level 3: strong");
    }

    // -- Form validity --------------------------------------------------

    #[test]
    fn bl3167_form_invalid_when_empty() {
        let v = UserAccountValidation::new();
        assert!(!v.form_valid());
    }

    #[test]
    fn bl3167_form_invalid_with_bad_username() {
        let mut v = UserAccountValidation::new();
        v.set_username("Admin");
        v.set_password("Abcdefgh123!");
        v.set_password_confirm("Abcdefgh123!");
        assert!(!v.form_valid(), "BL3167: form must be invalid with bad username");
    }

    #[test]
    fn bl3167_form_invalid_with_weak_password() {
        let mut v = UserAccountValidation::new();
        v.set_username("alice");
        v.set_password("weak");
        v.set_password_confirm("weak");
        assert!(!v.form_valid(), "BL3167: form must be invalid with weak password");
    }

    #[test]
    fn bl3167_form_invalid_with_mismatched_passwords() {
        let mut v = UserAccountValidation::new();
        v.set_username("alice");
        v.set_password("Abcdefgh123!");
        v.set_password_confirm("Different123!");
        assert!(!v.form_valid(), "BL3167: form must be invalid with mismatched passwords");
    }

    #[test]
    fn bl3167_form_valid_with_all_correct() {
        let mut v = UserAccountValidation::new();
        v.set_username("alice");
        v.set_password("Abcdefgh123!");
        v.set_password_confirm("Abcdefgh123!");
        assert!(v.form_valid(), "BL3167: form must be valid with correct inputs");
    }

    #[test]
    fn bl3167_form_valid_with_fair_password() {
        let mut v = UserAccountValidation::new();
        v.set_username("bob");
        v.set_password("Abcdefg1");
        v.set_password_confirm("Abcdefg1");
        assert!(v.form_valid(), "BL3167: fair password must allow proceeding");
    }

    // -- Meter label gap ------------------------------------------------

    #[test]
    fn bl3167_meter_label_gap_is_8() {
        assert_eq!(METER_LABEL_GAP, 8, "BL3167: meter label must be 8 px from meter");
    }
}