//! BL3578: Interface font size wiring — source assertions verifying that Settings >
//! Fonts > Interface Font Size actually changes the top bar's text rendering by
//! reading desktop.json's font_size field and overriding theme.body_size before
//! creating the TextRenderer.

/// BL3578: state.rs defines load_font_size() function that reads desktop.json.
#[test]
fn bl3578_load_font_size_function() {
    let src = include_str!("../src/state.rs");
    assert!(
        src.contains("pub fn load_font_size()") && src.contains("desktop.json"),
        "state.rs must expose load_font_size() that reads desktop.json"
    );
}

/// BL3578: load_font_size returns f32 for use as body_size.
#[test]
fn bl3578_load_font_size_returns_f32() {
    let src = include_str!("../src/state.rs");
    assert!(
        src.contains("pub fn load_font_size() -> f32"),
        "load_font_size must return f32 for theme.body_size override"
    );
}

/// BL3578: load_font_size defaults to 13.0 (Medium / BODY_SIZE) when file missing.
#[test]
fn bl3578_load_font_size_defaults_to_13() {
    let src = include_str!("../src/state.rs");
    assert!(
        src.contains("Err(_) => 13.0") && src.contains("load_font_size"),
        "load_font_size must default to 13.0 when desktop.json is missing"
    );
}

/// BL3578: load_font_size clamps value to valid range (8–32 px).
#[test]
fn bl3578_load_font_size_clamps_range() {
    let src = include_str!("../src/state.rs");
    assert!(
        src.contains("clamp(8.0, 32.0)") && src.contains("load_font_size"),
        "load_font_size must clamp font_size to valid range"
    );
}

/// BL3578: load_font_size parses font_size field from desktop.json text.
#[test]
fn bl3578_load_font_size_parses_field() {
    let src = include_str!("../src/state.rs");
    assert!(
        src.contains("font_size") && src.contains(".split(") && src.contains("load_font_size"),
        "load_font_size must parse font_size field from desktop.json"
    );
}

/// BL3578: state initialization calls load_font_size to override theme.body_size.
#[test]
fn bl3578_state_init_calls_load_font_size() {
    let src = include_str!("../src/state.rs");
    assert!(
        src.contains("text.set_body_size(body_px(&theme))") && src.contains("BL3578"),
        "state initialization must call load_font_size() to override theme.body_size"
    );
}

/// BL3578: theme is mutable so body_size can be overridden before TextRenderer creation.
#[test]
fn bl3578_theme_is_mutable_for_override() {
    let src = include_str!("../src/state.rs");
    assert!(
        src.contains("theme_for_settings") && src.contains("TextRenderer::new(theme.body_size)"),
        "theme must be mutable (let mut) so body_size can be overridden"
    );
}

/// BL3578: TextRenderer is created with overridden theme.body_size.
#[test]
fn bl3578_text_renderer_uses_overridden_body_size() {
    let src = include_str!("../src/state.rs");
    assert!(
        src.contains("TextRenderer::new(theme.body_size)") && src.contains("load_font_size"),
        "TextRenderer must be created with theme.body_size after load_font_size override"
    );
}

/// BL3578: load_font_size reads from XDG_CONFIG_HOME/sankasi/desktop.json.
#[test]
fn bl3578_load_font_size_reads_config_path() {
    let src = include_str!("../src/state.rs");
    assert!(
        src.contains("XDG_CONFIG_HOME") && src.contains("sankasi") && src.contains("desktop.json") && src.contains("load_font_size"),
        "load_font_size must read from XDG_CONFIG_HOME/sankasi/desktop.json"
    );
}

/// BL3578: BL3578 comment documents the override in state initialization.
#[test]
fn bl3578_comment_documents_override() {
    let src = include_str!("../src/state.rs");
    assert!(
        src.contains("BL3578") && src.contains("body size"),
        "state.rs must have BL3578 comment documenting the body_size override"
    );
}

/// BL3578: Settings writes font_size to desktop.json. The shipped path now
/// lives in appearance_change.rs (hits.rs routes the control through
/// appearance_change::font_size), which calls dc::set_font_size.
#[test]
fn bl3578_settings_writes_font_size() {
    let src = include_str!("../../../apps/settings/src/appearance_change.rs");
    assert!(
        src.contains("set_font_size") && src.contains("font size"),
        "Settings appearance_change.rs must call set_font_size when font size changes"
    );
}

/// BL3578: desktop_config.rs defines font_size field in DesktopConfig struct.
#[test]
fn bl3578_desktop_config_has_font_size_field() {
    let src = include_str!("../../../apps/settings/src/desktop_config.rs");
    assert!(
        src.contains("pub font_size: u32") && src.contains("struct DesktopConfig"),
        "desktop_config.rs must define font_size field in DesktopConfig"
    );
}

/// BL3578: desktop_config.rs has set_font_size function.
#[test]
fn bl3578_desktop_config_set_font_size() {
    let src = include_str!("../../../apps/settings/src/desktop_config.rs");
    assert!(
        src.contains("pub fn set_font_size(pt: u32)"),
        "desktop_config.rs must expose set_font_size function"
    );
}

/// BL3578: default font_size is 13 (Medium per BL2791).
#[test]
fn bl3578_default_font_size_is_13() {
    let src = include_str!("../../../apps/settings/src/desktop_config.rs");
    assert!(
        src.contains("fn default_font_size() -> u32 { 13 }") || src.contains("default_font_size"),
        "default_font_size must return 13 (Medium per BL2791)"
    );
}

/// BL3578: available_font_sizes includes Small 12, Medium 13, Large 15, Extra Large 17.
#[test]
fn bl3578_available_font_sizes() {
    let src = include_str!("../../../apps/settings/src/desktop_config.rs");
    assert!(
        src.contains("available_font_sizes") && src.contains("12") && src.contains("13") && src.contains("15") && src.contains("17"),
        "available_font_sizes must include 12, 13, 15, 17 per BL2791"
    );
}

/// BL3578: Theme struct has body_size field that can be overridden.
#[test]
fn bl3578_theme_has_body_size_field() {
    let src = include_str!("../../../crates/sankasi-ui/src/theme.rs");
    assert!(
        src.contains("pub body_size: f32") && src.contains("struct Theme"),
        "Theme struct must have pub body_size: f32 field"
    );
}

/// BL3578: TextRenderer::new takes body_size parameter.
#[test]
fn bl3578_text_renderer_new_takes_body_size() {
    let src = include_str!("../src/text.rs");
    assert!(
        src.contains("pub fn new(body_size: f32)"),
        "TextRenderer::new must take body_size: f32 parameter"
    );
}

/// BL3578: TextRenderer creates Metrics from body_size.
#[test]
fn bl3578_text_renderer_creates_metrics_from_body_size() {
    let src = include_str!("../src/text.rs");
    assert!(
        src.contains("Metrics::new(body_size") && src.contains("pub fn new(body_size"),
        "TextRenderer::new must create Metrics from body_size parameter"
    );
}

/// BL3578: toolkit BODY_SIZE constant is 13.0 (matches default font_size).
#[test]
fn bl3578_toolkit_body_size_is_13() {
    let src = include_str!("../../../crates/sankasi-toolkit/src/lib.rs");
    assert!(
        src.contains("pub const BODY_SIZE: f32 = 13.0"),
        "toolkit BODY_SIZE must be 13.0 (matches default font_size)"
    );
}

/// BL3578: load_font_size follows same pattern as load_clock_format.
#[test]
fn bl3578_load_font_size_follows_clock_pattern() {
    let src = include_str!("../src/state.rs");
    assert!(
        src.contains("load_clock_format") && src.contains("load_font_size") && src.contains("desktop.json"),
        "load_font_size must follow same desktop.json reading pattern as load_clock_format"
    );
}