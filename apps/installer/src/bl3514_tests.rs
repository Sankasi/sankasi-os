//! BL3514: installer locale-timezone sync tests.

use super::state::{InstallerState, locale_to_timezone};
use super::interact::LANGUAGES;

/// Helper: create a default InstallerState for BL3514 tests.
fn bl3514_state() -> InstallerState {
    InstallerState::new(true)
}

#[test]
fn bl3514_locale_to_timezone_french_returns_paris() {
    assert_eq!(locale_to_timezone("fr_FR.UTF-8"), Some("Europe/Paris"));
}

#[test]
fn bl3514_locale_to_timezone_japanese_returns_tokyo() {
    assert_eq!(locale_to_timezone("ja_JP.UTF-8"), Some("Asia/Tokyo"));
}

#[test]
fn bl3514_locale_to_timezone_unknown_returns_none() {
    assert_eq!(locale_to_timezone("xx_XX.UTF-8"), None);
}

#[test]
fn bl3514_select_french_auto_suggests_paris() {
    let mut state = bl3514_state();
    // Find French in LANGUAGES
    let fr_idx = LANGUAGES.iter().position(|l| l.0 == "fr_FR.UTF-8").unwrap();
    state.set_language(fr_idx, 0);
    assert_eq!(state.user.timezone, "Europe/Paris");
    assert_eq!(state.locale, "fr_FR.UTF-8");
}

#[test]
fn bl3514_select_japanese_auto_suggests_tokyo() {
    let mut state = bl3514_state();
    let jp_idx = LANGUAGES.iter().position(|l| l.0 == "ja_JP.UTF-8").unwrap();
    state.set_language(jp_idx, 0);
    assert_eq!(state.user.timezone, "Asia/Tokyo");
}

#[test]
fn bl3514_toggle_off_prevents_auto_suggest() {
    let mut state = bl3514_state();
    state.auto_timezone = false;
    let original_tz = state.user.timezone.clone();
    let fr_idx = LANGUAGES.iter().position(|l| l.0 == "fr_FR.UTF-8").unwrap();
    state.set_language(fr_idx, 0);
    // Timezone should remain unchanged when auto_timezone is off
    assert_eq!(state.user.timezone, original_tz);
    assert_eq!(state.locale, "fr_FR.UTF-8");
}

#[test]
fn bl3514_manual_override_persists_after_language_change() {
    let mut state = bl3514_state();
    // Manually set timezone to UTC
    state.user.timezone = "UTC".to_string();
    state.timezone_manual_override = true;
    // Change language to French
    let fr_idx = LANGUAGES.iter().position(|l| l.0 == "fr_FR.UTF-8").unwrap();
    state.set_language(fr_idx, 0);
    // Timezone should remain UTC despite French suggesting Europe/Paris
    assert_eq!(state.user.timezone, "UTC");
}

#[test]
fn bl3514_auto_timezone_default_is_true() {
    let state = bl3514_state();
    assert!(state.auto_timezone);
}

#[test]
fn bl3514_manual_override_default_is_false() {
    let state = bl3514_state();
    assert!(!state.timezone_manual_override);
}

#[test]
fn bl3514_all_languages_have_timezone_mapping() {
    // Every locale in LANGUAGES should have a corresponding timezone mapping
    for (locale, name, _, _) in LANGUAGES.iter() {
        assert!(
            locale_to_timezone(locale).is_some(),
            "locale {} ({}) has no timezone mapping",
            locale,
            name
        );
    }
}
