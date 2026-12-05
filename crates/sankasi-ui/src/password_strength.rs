//! BL1158: password strength scoring for the installer user-creation form.
//! Returns a strength level 0–4 based on length, character-class diversity,
//! and common-pattern rejection. The UI renders this as a coloured bar
//! (red/orange/yellow/green) next to the password field.

/// Strength level returned by [`score`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Level {
    /// Empty or trivially weak (≤3 chars).
    None,
    /// Below minimum requirements (< 8 chars or single class).
    Weak,
    /// Meets minimum but lacks diversity.
    Fair,
    /// Good length and multiple character classes.
    Good,
    /// Strong: long, diverse, no obvious patterns.
    Strong,
}

impl Level {
    /// Numeric value 0–4 for UI bar segments.
    pub fn value(self) -> u8 {
        match self {
            Self::None => 0,
            Self::Weak => 1,
            Self::Fair => 2,
            Self::Good => 3,
            Self::Strong => 4,
        }
    }
}

/// Score a password and return its strength level.
pub fn score(password: &str) -> Level {
    let len = password.len();
    if len == 0 {
        return Level::None;
    }
    if len <= 3 {
        return Level::None;
    }

    // Character-class counts.
    let has_lower = password.bytes().any(|b| b.is_ascii_lowercase());
    let has_upper = password.bytes().any(|b| b.is_ascii_uppercase());
    let has_digit = password.bytes().any(|b| b.is_ascii_digit());
    let has_symbol = password.bytes().any(|b| !b.is_ascii_alphanumeric());
    let classes = [has_lower, has_upper, has_digit, has_symbol]
        .iter()
        .filter(|&&c| c)
        .count();

    // Reject obvious patterns regardless of length.
    let lower = password.to_ascii_lowercase();
    if lower == "password" || lower == "qwerty" || lower == "abc123" || lower == "123456" {
        return Level::Weak;
    }

    // Scoring: length tiers + class bonuses.
    let mut points: u8 = 0;
    if len >= 8 {
        points += 1;
    }
    if len >= 12 {
        points += 1;
    }
    if len >= 16 {
        points += 1;
    }
    if classes >= 2 {
        points += 1;
    }
    if classes >= 3 {
        points += 1;
    }
    if classes >= 4 {
        points += 1;
    }

    match points {
        0..=1 => Level::Weak,
        2 => Level::Fair,
        3..=4 => Level::Good,
        _ => Level::Strong,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn empty_and_short_passwords_score_none() {
        assert_eq!(score(""), Level::None);
        assert_eq!(score("ab"), Level::None);
        assert_eq!(score("abc"), Level::None);
    }

    #[test]
    fn common_patterns_are_weak_regardless_of_classes() {
        assert_eq!(score("password"), Level::Weak);
        assert_eq!(score("PASSWORD"), Level::Weak);
        assert_eq!(score("qwerty"), Level::Weak);
        assert_eq!(score("abc123"), Level::Weak);
        assert_eq!(score("123456"), Level::Weak);
    }

    #[test]
    fn short_single_class_is_weak() {
        assert_eq!(score("abcdef"), Level::Weak);
        assert_eq!(score("12345678"), Level::Weak);
    }

    #[test]
    fn eight_chars_two_classes_is_fair() {
        assert_eq!(score("Abcdefgh"), Level::Fair);
        assert_eq!(score("abcd1234"), Level::Fair);
    }

    #[test]
    fn twelve_chars_three_classes_is_good() {
        assert_eq!(score("Abcdef123456"), Level::Good);
    }

    #[test]
    fn sixteen_chars_four_classes_is_strong() {
        assert_eq!(score("A1b!C2d@E3f#G4h$"), Level::Strong);
        assert_eq!(score("MyP@ssw0rd!sLong"), Level::Strong);
    }

    /// BL1158: installer user creation — password strength indicator must
    /// distinguish at least four meaningful levels so the UI can render
    /// a graduated bar. This test asserts the full range from None through
    /// Strong with representative inputs at each tier.
    #[test]
    fn bl1158_password_strength_indicator_covers_all_levels() {
        // None: empty input.
        assert_eq!(score("").value(), 0, "BL1158: empty password must be level 0");

        // Weak: common pattern.
        assert_eq!(
            score("password").value(),
            1,
            "BL1158: 'password' must be level 1 (weak)"
        );

        // Fair: meets minimum length with two classes.
        let fair = score("Abcdefgh");
        assert_eq!(fair.value(), 2, "BL1158: 8-char mixed-case must be level 2 (fair)");

        // Good: longer with three classes.
        let good = score("Abcdef123456");
        assert_eq!(good.value(), 3, "BL1158: 12-char three-class must be level 3 (good)");

        // Strong: long with all four classes.
        let strong = score("A1b!C2d@E3f#G4h$");
        assert_eq!(strong.value(), 4, "BL1158: 16-char four-class must be level 4 (strong)");

        // Levels must be strictly ordered for increasing quality passwords.
        assert!(
            score("ab").value()
                < score("password").value()
                && score("password").value() < score("Abcdefgh").value()
                && score("Abcdefgh").value() < score("Abcdef123456").value()
                && score("Abcdef123456").value() < score("A1b!C2d@E3f#G4h$").value(),
            "BL1158: strength levels must increase monotonically with password quality"
        );
    }
}