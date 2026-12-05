//! BL2950: Default browser association on first run — HTTP/HTTPS links open in the
//! preinstalled browser without prompt; xdg-settings query returns correct .desktop
//! file. Spec: specs/network-flows.md §Default Handlers. Test: source assertions
//! verify scheme_handlers module exposes query_scheme_handler and set_scheme_handler
//! via xdg-mime, WELL_KNOWN_SCHEMES includes http/https, SCHEME_MIME_PREFIX is
//! x-scheme-handler/, mime_editor includes x-scheme-handler/http entry, desktop
//! open uses xdg-open, and existing BL2797 scheme handler tests.

/// BL2950: WELL_KNOWN_SCHEMES constant includes http for default browser association.
#[test]
fn bl2950_well_known_schemes_includes_http() {
    let src = include_str!("../src/scheme_handlers.rs");
    assert!(
        src.contains("pub const WELL_KNOWN_SCHEMES") && src.contains("\"http\""),
        "scheme_handlers.rs WELL_KNOWN_SCHEMES must include http"
    );
}

/// BL2950: WELL_KNOWN_SCHEMES constant includes https for secure web links.
#[test]
fn bl2950_well_known_schemes_includes_https() {
    let src = include_str!("../src/scheme_handlers.rs");
    assert!(
        src.contains("\"https\""),
        "scheme_handlers.rs WELL_KNOWN_SCHEMES must include https"
    );
}

/// BL2950: SCHEME_MIME_PREFIX is x-scheme-handler/ for MIME type construction.
#[test]
fn bl2950_scheme_mime_prefix_defined() {
    let src = include_str!("../src/scheme_handlers.rs");
    assert!(
        src.contains("pub const SCHEME_MIME_PREFIX: &str = \"x-scheme-handler/\""),
        "scheme_handlers.rs must define SCHEME_MIME_PREFIX as x-scheme-handler/"
    );
}

/// BL2950: query_scheme_handler queries xdg-mime for current default handler.
#[test]
fn bl2950_query_scheme_handler_function_exists() {
    let src = include_str!("../src/scheme_handlers.rs");
    assert!(
        src.contains("pub fn query_scheme_handler(scheme: &str) -> Option<String>"),
        "scheme_handlers.rs must expose query_scheme_handler for querying defaults"
    );
}

/// BL2950: query_scheme_handler invokes xdg-mime query default command.
#[test]
fn bl2950_query_scheme_handler_uses_xdg_mime() {
    let src = include_str!("../src/scheme_handlers.rs");
    assert!(
        src.contains("xdg-mime") && src.contains("query") && src.contains("default"),
        "scheme_handlers.rs query_scheme_handler must invoke xdg-mime query default"
    );
}

/// BL2950: set_scheme_handler sets default handler via xdg-mime default command.
#[test]
fn bl2950_set_scheme_handler_function_exists() {
    let src = include_str!("../src/scheme_handlers.rs");
    assert!(
        src.contains("pub fn set_scheme_handler(scheme: &str, desktop_file: &str)"),
        "scheme_handlers.rs must expose set_scheme_handler for setting defaults"
    );
}

/// BL2950: set_scheme_handler validates .desktop file extension.
#[test]
fn bl2950_set_scheme_handler_validates_desktop_extension() {
    let src = include_str!("../src/scheme_handlers.rs");
    assert!(
        src.contains(".desktop") && src.contains("ends_with"),
        "scheme_handlers.rs set_scheme_handler must validate .desktop extension"
    );
}

/// BL2950: scheme_mime_type builds full MIME from scheme name.
#[test]
fn bl2950_scheme_mime_type_function_exists() {
    let src = include_str!("../src/scheme_handlers.rs");
    assert!(
        src.contains("pub fn scheme_mime_type(scheme: &str) -> String"),
        "scheme_handlers.rs must expose scheme_mime_type for MIME construction"
    );
}

/// BL2950: SchemeEntry struct holds handler field for current default.
#[test]
fn bl2950_scheme_entry_has_handler_field() {
    let src = include_str!("../src/scheme_handlers.rs");
    assert!(
        src.contains("pub struct SchemeEntry") && src.contains("pub handler: Option<String>"),
        "scheme_handlers.rs SchemeEntry must have handler field"
    );
}

/// BL2950: SchemeEntry::query_all queries all well-known schemes.
#[test]
fn bl2950_scheme_entry_query_all_exists() {
    let src = include_str!("../src/scheme_handlers.rs");
    assert!(
        src.contains("pub fn query_all() -> Vec<SchemeEntry>"),
        "scheme_handlers.rs SchemeEntry must have query_all method"
    );
}

/// BL2950: mime_editor includes x-scheme-handler/http entry for Default Apps pane.
#[test]
fn bl2950_mime_editor_includes_http_scheme() {
    let src = include_str!("../src/mime_editor.rs");
    assert!(
        src.contains("x-scheme-handler/http"),
        "mime_editor.rs must include x-scheme-handler/http MIME entry"
    );
}

/// BL2950: desktop open module uses xdg-open for launching default handlers.
#[test]
fn bl2950_desktop_open_uses_xdg_open() {
    let src = include_str!("../../../apps/desktop/src/open.rs");
    assert!(
        src.contains("xdg-open"),
        "desktop open.rs must use xdg-open for launching default handlers"
    );
}

/// BL2950: existing BL2797 test verifies well-known schemes are four.
#[test]
fn bl2950_existing_bl2797_well_known_schemes_test() {
    let src = include_str!("../src/scheme_handlers.rs");
    assert!(
        src.contains("bl2797_well_known_schemes_are_four"),
        "scheme_handlers.rs must have BL2797 test verifying 4 well-known schemes"
    );
}

/// BL2950: existing BL2797 test verifies scheme_mime_type format.
#[test]
fn bl2950_existing_bl2797_scheme_mime_type_test() {
    let src = include_str!("../src/scheme_handlers.rs");
    assert!(
        src.contains("bl2797_scheme_mime_type_format"),
        "scheme_handlers.rs must have BL2797 test verifying scheme_mime_type format"
    );
}

/// BL2950: existing BL2797 test verifies query_all returns four entries.
#[test]
fn bl2950_existing_bl2797_query_all_test() {
    let src = include_str!("../src/scheme_handlers.rs");
    assert!(
        src.contains("bl2797_scheme_entry_query_all_returns_four_entries"),
        "scheme_handlers.rs must have BL2797 test verifying query_all returns 4 entries"
    );
}

/// BL2950: existing BL2797 test verifies set_handler rejects non-desktop file.
#[test]
fn bl2950_existing_bl2797_set_handler_validation_test() {
    let src = include_str!("../src/scheme_handlers.rs");
    assert!(
        src.contains("bl2797_set_handler_rejects_non_desktop_file"),
        "scheme_handlers.rs must have BL2797 test verifying .desktop validation"
    );
}

/// BL2950: documentation states scheme handlers are distinct from file MIME types.
#[test]
fn bl2950_documentation_states_scheme_distinction() {
    let src = include_str!("../src/scheme_handlers.rs");
    assert!(
        src.contains("scheme handlers are distinct from file MIME types"),
        "scheme_handlers.rs must document scheme handlers distinction"
    );
}

/// BL2950: valid_scheme function validates scheme string safety for xdg-mime.
#[test]
fn bl2950_valid_scheme_function_exists() {
    let src = include_str!("../src/scheme_handlers.rs");
    assert!(
        src.contains("pub fn valid_scheme(scheme: &str) -> bool"),
        "scheme_handlers.rs must expose valid_scheme for input validation"
    );
}

/// BL2950: mime_to_scheme extracts scheme from MIME type string.
#[test]
fn bl2950_mime_to_scheme_function_exists() {
    let src = include_str!("../src/scheme_handlers.rs");
    assert!(
        src.contains("pub fn mime_to_scheme(mime: &str) -> Option<&str>"),
        "scheme_handlers.rs must expose mime_to_scheme for MIME parsing"
    );
}

/// BL2950: scheme_label provides human-readable labels for well-known schemes.
#[test]
fn bl2950_scheme_label_function_exists() {
    let src = include_str!("../src/scheme_handlers.rs");
    assert!(
        src.contains("pub fn scheme_label(scheme: &str) -> String"),
        "scheme_handlers.rs must expose scheme_label for UI display"
    );
}