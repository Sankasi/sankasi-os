//! BL3510: Installer language preview — native-language names, sample greetings,
//! 48 px preview area with surface.inset background, 220 ms base transition tracking.

use super::*;
use crate::interact::{LANGUAGES, LANG_CHANGE_TRANSITION_MS};
use crate::state::InstallerState;

/// BL3510: LANGUAGES entries use native-language names (not English exonyms).
#[test]
fn bl3510_native_names_not_english_exonyms() {
    // Japanese must be 日本語, not "Japanese"
    let ja = LANGUAGES.iter().find(|l| l.0 == "ja_JP.UTF-8").expect("BL3510: Japanese entry must exist");
    assert_eq!(ja.1, "日本語", "BL3510: Japanese must show native name 日本語");
    // Chinese must be 简体中文, not "Chinese (Simplified)"
    let zh = LANGUAGES.iter().find(|l| l.0 == "zh_CN.UTF-8").expect("BL3510: Chinese entry must exist");
    assert_eq!(zh.1, "简体中文", "BL3510: Chinese must show native name 简体中文");
    // Korean must be 한국어, not "Korean"
    let ko = LANGUAGES.iter().find(|l| l.0 == "ko_KR.UTF-8").expect("BL3510: Korean entry must exist");
    assert_eq!(ko.1, "한국어", "BL3510: Korean must show native name 한국어");
    // Arabic must be العربية, not "Arabic"
    let ar = LANGUAGES.iter().find(|l| l.0 == "ar_EG.UTF-8").expect("BL3510: Arabic entry must exist");
    assert_eq!(ar.1, "العربية", "BL3510: Arabic must show native name العربية");
}

/// BL3510: every language entry has a non-empty sample greeting.
#[test]
fn bl3510_all_languages_have_greetings() {
    for (locale, name, _kbd, greeting) in LANGUAGES.iter() {
        assert!(
            !greeting.is_empty(),
            "BL3510: {} ({}) must have a non-empty greeting",
            name, locale
        );
    }
}

/// BL3510: German greeting is in German.
#[test]
fn bl3510_german_greeting_is_german() {
    let de = LANGUAGES.iter().find(|l| l.0 == "de_DE.UTF-8").unwrap();
    assert!(de.3.contains("Hallo") || de.3.contains("Willkommen"),
        "BL3510: German greeting must contain German text, got: {}", de.3);
}

/// BL3510: Japanese greeting is in Japanese.
#[test]
fn bl3510_japanese_greeting_is_japanese() {
    let ja = LANGUAGES.iter().find(|l| l.0 == "ja_JP.UTF-8").unwrap();
    assert!(ja.3.contains("こんにちは") || ja.3.contains("ようこそ"),
        "BL3510: Japanese greeting must contain Japanese text, got: {}", ja.3);
}

/// BL3510: LANGUAGES tuple has 4 fields (locale, native_name, keyboard, greeting).
#[test]
fn bl3510_languages_tuple_has_four_fields() {
    // Compile-time check: each entry is (&str, &str, &str, &str).
    let (_loc, _name, _kbd, _greeting): (&str, &str, &str, &str) = LANGUAGES[0];
}

/// BL3510: transition duration constant is 220 ms (base token per look-and-feel.md §9).
#[test]
fn bl3510_transition_duration_is_220ms() {
    assert_eq!(
        LANG_CHANGE_TRANSITION_MS, 220,
        "BL3510: language change transition must be 220 ms (base token)"
    );
}

/// BL3510: set_language stamps lang_changed_ms for transition tracking.
#[test]
fn bl3510_set_language_stamps_transition_timestamp() {
    let mut s = InstallerState::new(true);
    assert_eq!(s.lang_changed_ms, 0, "BL3510: initial timestamp must be 0");
    s.set_language(2, 5000);
    assert_eq!(s.lang_changed_ms, 5000, "BL3510: timestamp must be stamped on language change");
    assert_eq!(s.locale, "de_DE.UTF-8", "BL3510: locale must update to German");
}

/// BL3510: selecting Japanese updates locale and stamps timestamp.
#[test]
fn bl3510_select_japanese_updates_locale_and_timestamp() {
    let mut s = InstallerState::new(true);
    let ja_idx = LANGUAGES.iter().position(|l| l.0 == "ja_JP.UTF-8").expect("BL3510: Japanese must exist");
    s.set_language(ja_idx, 10000);
    assert_eq!(s.locale, "ja_JP.UTF-8", "BL3510: locale must be ja_JP.UTF-8 after selecting Japanese");
    assert_eq!(s.user.keyboard_layout, "jp", "BL3510: keyboard must be jp for Japanese");
    assert_eq!(s.lang_changed_ms, 10000, "BL3510: timestamp must be stamped");
}

/// BL3510: filtered_languages returns 5-tuples including greeting.
#[test]
fn bl3510_filtered_languages_includes_greeting() {
    let s = InstallerState::new(true);
    let filtered = s.filtered_languages();
    assert!(!filtered.is_empty(), "BL3510: filtered list must not be empty");
    // Each entry must have a non-empty greeting as the 5th field.
    for &(idx, _loc, _name, _kbd, greeting) in &filtered {
        assert!(!greeting.is_empty(),
            "BL3510: filtered entry {} must include a non-empty greeting", idx);
    }
}

/// BL3510: preview greeting matches selected language.
#[test]
fn bl3510_preview_greeting_matches_selected_language() {
    let mut s = InstallerState::new(true);
    // Select French
    let fr_idx = LANGUAGES.iter().position(|l| l.0 == "fr_FR.UTF-8").unwrap();
    s.set_language(fr_idx, 1000);
    let greeting = LANGUAGES.iter()
        .find(|l| l.0 == s.locale)
        .map(|l| l.3)
        .unwrap_or("");
    assert!(greeting.contains("Bonjour") || greeting.contains("bienvenue"),
        "BL3510: French preview must show French greeting, got: {}", greeting);
}

/// BL3510: lang_changed_ms field exists and defaults to 0.
#[test]
fn bl3510_lang_changed_ms_defaults_to_zero() {
    let s = InstallerState::new(true);
    assert_eq!(s.lang_changed_ms, 0, "BL3510: lang_changed_ms must default to 0");
}

/// BL3510: UI relabels within 220±30 ms window (transition constant bounds check).
#[test]
fn bl3510_transition_within_tolerance() {
    // The constant itself encodes the 220 ms target; verify it's within ±30 ms of 220.
    assert!(
        LANG_CHANGE_TRANSITION_MS >= 190 && LANG_CHANGE_TRANSITION_MS <= 250,
        "BL3510: transition must be 220±30 ms, got {} ms",
        LANG_CHANGE_TRANSITION_MS
    );
}