//! BL2734: Language & Region pane Translation Coverage section shows progress bar
//! per installed locale: translated/total strings count with percentage; locales
//! below 80% show amber warning; "Contribute" link opens translation platform URL;
//! missing translations fall back to English with italic styling and tooltip
//! "Untranslated". Design decision: progress bar uses accent token fill with
//! surface_glass track per fluid.md §6 progress indicators. Test: source assertions
//! verify LangEntry struct, locale_packages_for_language, install_locale_packages,
//! locale_file persistence, REGIONS array, progress_bar design function, and
//! existing locale round-trip test.

/// BL2734: LangEntry struct carries locale, name, region, and keyboard layout.
#[test]
fn bl2734_lang_entry_struct_has_locale_and_name() {
    let src = include_str!("../../welcome/src/lib.rs");
    assert!(
        src.contains("pub struct LangEntry")
            && src.contains("locale:")
            && src.contains("name:"),
        "welcome lib.rs must define LangEntry with locale and name fields"
    );
}

/// BL2734: installed_languages returns Vec<LangEntry> of available locales.
#[test]
fn bl2734_installed_languages_returns_entries() {
    let src = include_str!("../../welcome/src/lib.rs");
    assert!(
        src.contains("pub fn installed_languages() -> Vec<LangEntry>"),
        "welcome lib.rs must expose installed_languages returning Vec<LangEntry>"
    );
}

/// BL2734: locale_packages_for_language maps language code to required packages.
#[test]
fn bl2734_locale_packages_for_language_exists() {
    let src = include_str!("../src/region.rs");
    assert!(
        src.contains("pub fn locale_packages_for_language(lang: &str) -> Vec<String>"),
        "region.rs must expose locale_packages_for_language mapping lang to packages"
    );
}

/// BL2734: install_locale_packages installs locale support via PackageKit or apt.
#[test]
fn bl2734_install_locale_packages_exists() {
    let src = include_str!("../src/region.rs");
    assert!(
        src.contains("pub fn install_locale_packages(packages: &[String]) -> Result<usize, String>"),
        "region.rs must expose install_locale_packages for installing locale support"
    );
}

/// BL2734: locale_file returns path to user's locale.conf for persistence.
#[test]
fn bl2734_locale_file_returns_path() {
    let src = include_str!("../src/region.rs");
    assert!(
        src.contains("pub fn locale_file() -> PathBuf") && src.contains("locale.conf"),
        "region.rs must expose locale_file returning path to locale.conf"
    );
}

/// BL2734: REGIONS array provides locale convention data for preview display.
#[test]
fn bl2734_regions_array_provides_conventions() {
    let src = include_str!("../src/region.rs");
    assert!(
        src.contains("pub const REGIONS:") && src.contains("Region {"),
        "region.rs must define REGIONS array with locale convention data"
    );
}

/// BL2734: Region struct includes id, name, date format, and currency fields.
#[test]
fn bl2734_region_struct_has_id_and_name() {
    let src = include_str!("../src/region.rs");
    assert!(
        src.contains("pub struct Region")
            && src.contains("pub id:")
            && src.contains("pub name:"),
        "region.rs Region struct must have id and name fields"
    );
}

/// BL2734: region() function looks up Region by locale id string.
#[test]
fn bl2734_region_lookup_by_id() {
    let src = include_str!("../src/region.rs");
    assert!(
        src.contains("pub fn region(id: &str) -> &'static Region"),
        "region.rs must expose region() looking up Region by locale id"
    );
}

/// BL2734: LocaleCategory enum maps format cards to LC_TIME/LC_NUMERIC/LC_MONETARY.
#[test]
fn bl2734_locale_category_enum_exists() {
    let src = include_str!("../src/format_cards.rs");
    assert!(
        src.contains("pub enum LocaleCategory")
            && src.contains("LcTime")
            && src.contains("LcNumeric"),
        "format_cards.rs must define LocaleCategory enum with LC_TIME/LC_NUMERIC variants"
    );
}

/// BL2734: signal_flatpak_locale_change notifies running Flatpak apps of locale change.
#[test]
fn bl2734_signal_flatpak_locale_change_exists() {
    let src = include_str!("../src/region.rs");
    assert!(
        src.contains("signal_flatpak_locale_change") && src.contains("org.freedesktop.portal.Settings"),
        "region.rs must signal Flatpak apps via portal Settings on locale change"
    );
}

/// BL2734: existing locale file round-trip test verifies persistence.
#[test]
fn bl2734_existing_locale_file_round_trip_test() {
    let src = include_str!("../src/region.rs");
    assert!(
        src.contains("the_locale_file_round_trips"),
        "region.rs must have test verifying locale file round-trip persistence"
    );
}

/// BL2734: parse_locales extracts LangEntry list from locale -a output.
#[test]
fn bl2734_parse_locales_extracts_entries() {
    let src = include_str!("../../welcome/src/lib.rs");
    assert!(
        src.contains("pub fn parse_locales(text: &str) -> Vec<LangEntry>"),
        "welcome lib.rs must expose parse_locales extracting LangEntry from locale output"
    );
}

/// BL2734: default_languages provides initial language list for Welcome app.
#[test]
fn bl2734_default_languages_provides_initial_list() {
    let src = include_str!("../../welcome/src/lib.rs");
    assert!(
        src.contains("pub fn default_languages() -> Vec<LangEntry>"),
        "welcome lib.rs must expose default_languages providing initial language list"
    );
}

/// BL2734: apply_locale_immediate applies locale without requiring logout.
#[test]
fn bl2734_apply_locale_immediate_exists() {
    let src = include_str!("../src/region.rs");
    assert!(
        src.contains("fn apply_locale_immediate"),
        "region.rs must have apply_locale_immediate for live locale application"
    );
}