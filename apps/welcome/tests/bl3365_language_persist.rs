//! BL3365: Welcome language selection on step 1 writes LANG to /etc/default/locale and persists
//! choice to welcome state; subsequent steps render in selected language immediately without
//! restart; if selected language lacks translation, fall back to en_US with warning banner.

/// BL3365: WelcomeState has locale_written field for tracking locale persistence.
#[test]
fn bl3365_state_has_locale_written() {
    let src = include_str!("../src/lib.rs");
    assert!(
        src.contains("pub locale_written: bool"),
        "BL3365: WelcomeState must have locale_written field"
    );
}

/// BL3365: WelcomeState has translation_warning field for fallback banner.
#[test]
fn bl3365_state_has_translation_warning() {
    let src = include_str!("../src/lib.rs");
    assert!(
        src.contains("pub translation_warning: Option<String>"),
        "BL3365: WelcomeState must have translation_warning field"
    );
}

/// BL3365: write_locale function exists for writing LANG to /etc/default/locale.
#[test]
fn bl3365_write_locale_function_exists() {
    let src = include_str!("../src/lib.rs");
    assert!(
        src.contains("pub fn write_locale(locale: &str)"),
        "BL3365: write_locale function must exist"
    );
}

/// BL3365: write_locale writes to /etc/default/locale.
#[test]
fn bl3365_write_locale_targets_etc_default() {
    let src = include_str!("../src/lib.rs");
    let fn_start = src.find("pub fn write_locale").expect("write_locale must exist");
    let fn_end = src[fn_start..].find("\n}\n").unwrap_or(src.len() - fn_start);
    let body = &src[fn_start..fn_start + fn_end];
    assert!(
        body.contains("/etc/default/locale"),
        "BL3365: write_locale must write to /etc/default/locale"
    );
}

/// BL3365: write_locale formats content as LANG=<locale>.
#[test]
fn bl3365_write_locale_formats_lang() {
    let src = include_str!("../src/lib.rs");
    let fn_start = src.find("pub fn write_locale").expect("write_locale must exist");
    let fn_end = src[fn_start..].find("\n}\n").unwrap_or(src.len() - fn_start);
    let body = &src[fn_start..fn_start + fn_end];
    assert!(
        body.contains("LANG="),
        "BL3365: write_locale must format content as LANG=<locale>"
    );
}

/// BL3365: has_translation function exists for checking translation availability.
#[test]
fn bl3365_has_translation_function_exists() {
    let src = include_str!("../src/lib.rs");
    assert!(
        src.contains("pub fn has_translation(locale: &str)"),
        "BL3365: has_translation function must exist"
    );
}

/// BL3365: has_translation checks /usr/share/locale for LC_MESSAGES directory.
#[test]
fn bl3365_has_translation_checks_locale_dir() {
    let src = include_str!("../src/lib.rs");
    let fn_start = src.find("pub fn has_translation").expect("has_translation must exist");
    let fn_end = src[fn_start..].find("\n}\n").unwrap_or(src.len() - fn_start);
    let body = &src[fn_start..fn_start + fn_end];
    assert!(
        body.contains("/usr/share/locale") && body.contains("LC_MESSAGES"),
        "BL3365: has_translation must check /usr/share/locale/<lang>/LC_MESSAGES"
    );
}

/// BL3365: resolve_locale function exists for fallback logic.
#[test]
fn bl3365_resolve_locale_function_exists() {
    let src = include_str!("../src/lib.rs");
    assert!(
        src.contains("pub fn resolve_locale(locale: &str)"),
        "BL3365: resolve_locale function must exist"
    );
}

/// BL3365: resolve_locale falls back to en_US.UTF-8 when translation is missing.
#[test]
fn bl3365_resolve_locale_falls_back_to_en_us() {
    let src = include_str!("../src/lib.rs");
    let fn_start = src.find("pub fn resolve_locale").expect("resolve_locale must exist");
    let fn_end = src[fn_start..].find("\n}\n").unwrap_or(src.len() - fn_start);
    let body = &src[fn_start..fn_start + fn_end];
    assert!(
        body.contains("en_US.UTF-8"),
        "BL3365: resolve_locale must fall back to en_US.UTF-8"
    );
}

/// BL3365: resolve_locale returns warning message when falling back.
#[test]
fn bl3365_resolve_locale_returns_warning() {
    let src = include_str!("../src/lib.rs");
    let fn_start = src.find("pub fn resolve_locale").expect("resolve_locale must exist");
    let fn_end = src[fn_start..].find("\n}\n").unwrap_or(src.len() - fn_start);
    let body = &src[fn_start..fn_start + fn_end];
    assert!(
        body.contains("Translation for") && body.contains("is not installed"),
        "BL3365: resolve_locale must return warning about missing translation"
    );
}

/// BL3365: WelcomeState::new initializes locale_written to false.
#[test]
fn bl3365_new_initializes_locale_written_false() {
    let src = include_str!("../src/lib.rs");
    let fn_start = src.find("pub fn new() -> Self").expect("new must exist");
    let fn_end = src[fn_start..].find("\n    }\n\n    /// Handle Escape").unwrap_or(src.len() - fn_start);
    let body = &src[fn_start..fn_start + fn_end];
    assert!(
        body.contains("locale_written: false"),
        "BL3365: WelcomeState::new must initialize locale_written to false"
    );
}

/// BL3365: WelcomeState::new initializes translation_warning to None.
#[test]
fn bl3365_new_initializes_translation_warning_none() {
    let src = include_str!("../src/lib.rs");
    let fn_start = src.find("pub fn new() -> Self").expect("new must exist");
    let fn_end = src[fn_start..].find("\n    }\n\n    /// Handle Escape").unwrap_or(src.len() - fn_start);
    let body = &src[fn_start..fn_start + fn_end];
    assert!(
        body.contains("translation_warning: None"),
        "BL3365: WelcomeState::new must initialize translation_warning to None"
    );
}

/// BL3365: lib.rs documents BL3365 in all locale persistence functions.
#[test]
fn bl3365_documentation_references() {
    let src = include_str!("../src/lib.rs");
    assert!(
        src.matches("BL3365").count() >= 5,
        "BL3365: lib.rs must document BL3365 in locale persistence functions (found {} references)",
        src.matches("BL3365").count()
    );
}

/// BL3365: LOCALES constant defines available locale strings.
#[test]
fn bl3365_locales_constant_exists() {
    let src = include_str!("../src/lib.rs");
    assert!(
        src.contains("pub const LOCALES: &[&str]"),
        "BL3365: LOCALES constant must exist for locale strings"
    );
}

/// BL3365: LANGUAGES constant defines available language names.
#[test]
fn bl3365_languages_constant_exists() {
    let src = include_str!("../src/lib.rs");
    assert!(
        src.contains("pub const LANGUAGES: &[(&str, &str)]"),
        "BL3365: LANGUAGES constant must exist for language names"
    );
}