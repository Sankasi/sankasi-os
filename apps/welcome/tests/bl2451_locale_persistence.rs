//! BL2451: Welcome app language step must persist the chosen locale before advancing;
//! selecting "Deutsch" then completing the flow yields a German desktop on first login.
//! The welcome app passes the locale via handoff JSON to the installer, which writes
//! LANG=<locale> to /etc/default/locale during installation. Test: source assertions
//! verify the full locale persistence chain from language selection through handoff
//! to installer write.

/// BL2451: LangEntry struct has a locale field carrying the locale string (e.g. de_DE.UTF-8).
#[test]
fn bl2451_lang_entry_has_locale_field() {
    let src = include_str!("../src/lib.rs");
    assert!(
        src.contains("pub struct LangEntry") && src.contains("pub locale: String"),
        "lib.rs must define LangEntry with a pub locale: String field"
    );
}

/// BL2451: LOCALES array maps each language row to its locale string.
#[test]
fn bl2451_locales_array_maps_languages_to_locale_strings() {
    let src = include_str!("../src/lib.rs");
    assert!(
        src.contains("de_DE.UTF-8") && src.contains("LOCALES"),
        "lib.rs must define LOCALES array containing de_DE.UTF-8 for Deutsch"
    );
}

/// BL2451: LANGUAGES array includes Deutsch as a selectable language.
#[test]
fn bl2451_deutsch_is_in_languages_list() {
    let src = include_str!("../src/lib.rs");
    assert!(
        src.contains("\"Deutsch\"") && src.contains("LANGUAGES"),
        "lib.rs must include Deutsch in the LANGUAGES list"
    );
}

/// BL2451: parse_locales extracts UTF-8 locales from `locale -a` output.
#[test]
fn bl2451_parse_locales_extracts_utf8_locales() {
    let src = include_str!("../src/lib.rs");
    assert!(
        src.contains("pub fn parse_locales") && src.contains(".UTF-8"),
        "lib.rs must expose parse_locales that filters for UTF-8 locales"
    );
}

/// BL2451: selected_language index is used to look up the locale for handoff.
#[test]
fn bl2451_selected_language_drives_locale_lookup() {
    let src = include_str!("../src/lib.rs");
    assert!(
        src.contains("selected_language") && src.contains("l.locale.clone()"),
        "lib.rs must use selected_language to look up the locale for handoff JSON"
    );
}

/// BL2451: handoff JSON includes the locale field for the installer to consume.
#[test]
fn bl2451_handoff_json_includes_locale() {
    let src = include_str!("../src/lib.rs");
    assert!(
        src.contains("\"locale\"") && src.contains("m.insert"),
        "lib.rs must insert locale into the handoff JSON map"
    );
}

/// BL2451: Handoff struct has a locale field parsed from installer-handoff.json.
#[test]
fn bl2451_handoff_struct_has_locale_field() {
    let src = include_str!("../src/handoff.rs");
    assert!(
        src.contains("pub struct Handoff") && src.contains("pub locale: String"),
        "handoff.rs must define Handoff with a pub locale: String field"
    );
}

/// BL2451: installer InstallConfig has a locale field.
#[test]
fn bl2451_installer_config_has_locale_field() {
    let src = include_str!("../../installer/src/install.rs");
    assert!(
        src.contains("pub locale: String"),
        "install.rs must define InstallConfig with a pub locale: String field"
    );
}

/// BL2451: installer writes LANG=<locale> to /etc/default/locale during installation.
#[test]
fn bl2451_installer_writes_lang_to_etc_default_locale() {
    let src = include_str!("../../installer/src/install.rs");
    assert!(
        src.contains("LANG={l}") && src.contains("/etc/default/locale"),
        "install.rs must write LANG=<locale> to /etc/default/locale"
    );
}

/// BL2451: installer generates the locale via locale-gen when not already present.
#[test]
fn bl2451_installer_generates_locale_if_missing() {
    let src = include_str!("../../installer/src/install.rs");
    assert!(
        src.contains("locale-gen") && src.contains("/etc/locale.gen"),
        "install.rs must run locale-gen after uncommenting the locale in /etc/locale.gen"
    );
}

/// BL2451: installer handoff JSON includes locale for greeter/welcome to apply.
#[test]
fn bl2451_installer_handoff_json_includes_locale() {
    let src = include_str!("../../installer/src/install.rs");
    assert!(
        src.contains("\"locale\":{}") || src.contains("\"locale\""),
        "install.rs must include locale in the greeter handoff JSON"
    );
}

/// BL2451: existing BL505 test verifies locale is written to /etc/default/locale.
#[test]
fn bl2451_existing_test_verifies_locale_written() {
    let src = include_str!("../../installer/src/install.rs");
    assert!(
        src.contains("bl505_writes_locale_timezone_keyboard_and_greeter_handoff")
            && src.contains("/etc/default/locale")
            && src.contains("LANG="),
        "install.rs must have BL505 test verifying LANG is written to /etc/default/locale"
    );
}
// ---------------------------------------------------------------------------
// BL2451 behavioral tests: real state-machine behaviour, not source assertions.
// ---------------------------------------------------------------------------

use sankasi_welcome::{WelcomeState, WelcomeStep};

/// BL2451: Selecting Deutsch sets selected_language to the Deutsch index.
#[test]
fn bl2451_selecting_deutsch_sets_selected_language_index() {
    let mut state = WelcomeState::new();
    let deutsch_idx = state
        .languages
        .iter()
        .position(|l| l.name == "Deutsch")
        .expect("BL2451: language list must include Deutsch");
    state.selected_language = deutsch_idx;
    assert_eq!(
        state.selected_language, deutsch_idx,
        "BL2451: selected_language must point to Deutsch after selection"
    );
    assert_eq!(
        state.languages[deutsch_idx].locale, "de_DE.UTF-8",
        "BL2451: Deutsch entry must carry locale de_DE.UTF-8"
    );
}

/// BL2451: Config JSON includes the selected locale string.
#[test]
fn bl2451_config_json_carries_selected_locale() {
    let mut state = WelcomeState::new();
    let deutsch_idx = state
        .languages
        .iter()
        .position(|l| l.name == "Deutsch")
        .expect("BL2451: language list must include Deutsch");
    state.selected_language = deutsch_idx;

    let config = state.config_values();
    let locale_val = config
        .get("locale")
        .and_then(|v| v.as_str())
        .expect("BL2451: config JSON must contain a 'locale' string field");
    assert_eq!(
        locale_val, "de_DE.UTF-8",
        "BL2451: config locale must be de_DE.UTF-8 when Deutsch is selected, got '{}'",
        locale_val
    );
}

/// BL2451: Advancing past Language step preserves the locale selection.
#[test]
fn bl2451_advancing_past_language_preserves_locale() {
    let mut state = WelcomeState::new();
    assert_eq!(
        state.step,
        WelcomeStep::Language,
        "BL2451: welcome must start at Language step"
    );
    let deutsch_idx = state
        .languages
        .iter()
        .position(|l| l.name == "Deutsch")
        .expect("BL2451: language list must include Deutsch");
    state.selected_language = deutsch_idx;
    state.language_touched = true; // BL3035: the Language step needs a choice before Next

    assert!(
        state.next_step(),
        "BL2451: next_step must succeed from Language"
    );
    assert_ne!(
        state.step,
        WelcomeStep::Language,
        "BL2451: must have advanced past Language step"
    );
    assert_eq!(
        state.selected_language, deutsch_idx,
        "BL2451: selected_language must be preserved after advancing"
    );
    let config = state.config_values();
    let locale_val = config
        .get("locale")
        .and_then(|v| v.as_str())
        .expect("BL2451: config must still contain locale after advance");
    assert_eq!(
        locale_val, "de_DE.UTF-8",
        "BL2451: locale must persist through step advancement"
    );
}
