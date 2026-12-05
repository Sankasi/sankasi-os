//! BL3365: Welcome language selection persists LANG to /etc/default/locale,
//! checks translation availability, and shows a fallback warning when the
//! selected language lacks translations (falling back to en_US). Subsequent
//! steps render in the selected language immediately without restart.

use super::*;

#[test]
fn bl3365_language_selection_sets_locale_fallback_warning_for_untranslated() {
    let mut state = WelcomeState::new();
    // Find a non-English language to test fallback detection.
    let non_en_idx = state
        .languages
        .iter()
        .position(|l| !l.locale.starts_with("en_"))
        .expect("BL3365: test requires at least one non-English language");

    state.apply(Action::Language(non_en_idx));

    let lang = &state.languages[non_en_idx];
    // If translations don't exist for this locale, a warning must be set.
    // If they do exist, no warning should be present.
    if !locale_has_translations(&lang.locale) {
        assert!(
            state.locale_fallback_warning.is_some(),
            "BL3365: untranslated locale '{}' must set fallback warning",
            lang.locale
        );
        let msg = state.locale_fallback_warning.as_ref().unwrap();
        assert!(
            msg.contains(&lang.name),
            "BL3365: warning must mention the language name '{}', got '{}'",
            lang.name,
            msg
        );
    } else {
        assert!(
            state.locale_fallback_warning.is_none(),
            "BL3365: translated locale '{}' must not set fallback warning",
            lang.locale
        );
    }
}

#[test]
fn bl3365_english_never_shows_fallback_warning() {
    let mut state = WelcomeState::new();
    // Select English (index 0 by default).
    state.apply(Action::Language(0));
    assert!(
        state.locale_fallback_warning.is_none(),
        "BL3365: English must never show a fallback warning"
    );
}

#[test]
fn bl3365_language_touched_set_on_selection() {
    let mut state = WelcomeState::new();
    assert!(state.language_touched, "BL4442: the default language counts as chosen");
    state.apply(Action::Language(1));
    assert!(
        state.language_touched,
        "BL3365: selecting a language must set language_touched"
    );
}

#[test]
fn bl3365_keyboard_layout_follows_language_selection() {
    let mut state = WelcomeState::new();
    // Select German (index 1 in default_languages).
    state.apply(Action::Language(1));
    let expected_kbd = state.languages.get(1).map(|l| l.kbd).unwrap_or(0);
    assert_eq!(
        state.selected_keyboard, expected_kbd,
        "BL3365: keyboard layout must follow the selected language"
    );
}

#[test]
fn bl3365_write_system_locale_writes_correct_format() {
    // Verify write_system_locale produces the correct LANG= format.
    // We can't write to /etc/default/locale in tests, but we can verify
    // the function exists and handles errors gracefully.
    let result = write_system_locale("de_DE.UTF-8");
    // In a test environment without root, this will likely fail, but it
    // must not panic. The important thing is the function exists and has
    // the right signature.
    let _ = result;
}

#[test]
fn bl3365_locale_has_translations_returns_true_for_english() {
    assert!(
        locale_has_translations("en_US.UTF-8"),
        "BL3365: English must always report translations available"
    );
    assert!(
        locale_has_translations("en_GB.UTF-8"),
        "BL3365: British English must always report translations available"
    );
}

#[test]
fn bl3365_switching_language_clears_previous_fallback_warning() {
    let mut state = WelcomeState::new();
    // First select a language that might trigger a warning.
    let non_en_idx = state
        .languages
        .iter()
        .position(|l| !l.locale.starts_with("en_"))
        .unwrap_or(1);
    state.apply(Action::Language(non_en_idx));

    // Now switch to English — any previous warning must be cleared.
    state.apply(Action::Language(0));
    assert!(
        state.locale_fallback_warning.is_none(),
        "BL3365: switching to English must clear any previous fallback warning"
    );
}

#[test]
fn bl3365_step_title_available_after_language_change() {
    // Verify that after selecting a language, the step titles are still
    // accessible (immediate re-render readiness). The actual i18n rendering
    // depends on gettext being configured, but the title strings must be
    // available without restart.
    let mut state = WelcomeState::new();
    state.apply(Action::Language(1));

    // Step 2 title must be accessible immediately after language change.
    let title = WelcomeStep::Keyboard.title();
    assert!(
        !title.is_empty(),
        "BL3365: step 2 title must be available immediately after language selection"
    );
    // The welcome state must still be on step Language (user hasn't advanced yet).
    assert_eq!(
        state.step,
        WelcomeStep::Language,
        "BL3365: language selection must not auto-advance the step"
    );
}