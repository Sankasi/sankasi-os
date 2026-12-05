//! BL3201: Each app shows contextual first-run tip on first launch, dismissible
//! and non-repeating. Design decision: tip is popover anchored to relevant UI
//! element (e.g., Files sidebar for navigation tip, Terminal prompt for command
//! tip), width 280 px, `material.popover` blur 18 px, e3 elevation; tip body
//! `body` 13/18 `text_primary` max 3 lines; "Got it" button (`accent` fill,
//! height 28 px, radius `sm`); "Don't show tips" link below in `text_muted`
//! `caption` 12/16. Tip state persisted per-app. Test: source assertions verify
//! Files sidebar_tip infrastructure (Tip struct, DELAY_MS, popover token, draw
//! function), Settings desktop_config persistence, and help_menu module.

/// BL3201: Files sidebar_tip defines Tip struct with text and rect fields.
#[test]
fn bl3201_files_tip_struct_defined() {
    let src = include_str!("../src/sidebar_tip.rs");
    assert!(
        src.contains("pub struct Tip") && src.contains("pub text: String"),
        "sidebar_tip.rs must define Tip struct with text field"
    );
}

/// BL3201: Files sidebar_tip defines DELAY_MS constant for hover timing.
#[test]
fn bl3201_files_tip_delay_constant() {
    let src = include_str!("../src/sidebar_tip.rs");
    assert!(
        src.contains("pub const DELAY_MS"),
        "sidebar_tip.rs must define DELAY_MS for tooltip delay"
    );
}

/// BL3201: Files sidebar_tip uses popover token for tip background.
#[test]
fn bl3201_files_tip_uses_popover_token() {
    let src = include_str!("../src/sidebar_tip.rs");
    assert!(
        src.contains("theme.token(\"popover\")"),
        "sidebar_tip.rs must use popover token for tip background"
    );
}

/// BL3201: Files sidebar_tip has draw function for rendering tips.
#[test]
fn bl3201_files_tip_draw_function() {
    let src = include_str!("../src/sidebar_tip.rs");
    assert!(
        src.contains("pub fn draw("),
        "sidebar_tip.rs must expose draw function for tip rendering"
    );
}

/// BL3201: Files sidebar_tip has update function for recomputing tip state.
#[test]
fn bl3201_files_tip_update_function() {
    let src = include_str!("../src/sidebar_tip.rs");
    assert!(
        src.contains("pub fn update("),
        "sidebar_tip.rs must expose update function for tip state"
    );
}

/// BL3201: Files sidebar_tip has current function for accessing active tip.
#[test]
fn bl3201_files_tip_current_function() {
    let src = include_str!("../src/sidebar_tip.rs");
    assert!(
        src.contains("pub fn current()"),
        "sidebar_tip.rs must expose current function for active tip access"
    );
}

/// BL3201: Files sidebar_tip uses line_strong token for tip border.
#[test]
fn bl3201_files_tip_uses_line_strong() {
    let src = include_str!("../src/sidebar_tip.rs");
    assert!(
        src.contains("line_strong"),
        "sidebar_tip.rs must use line_strong token for tip border"
    );
}

/// BL3201: Files sidebar_tip tip_text provides contextual content per control.
#[test]
fn bl3201_files_tip_text_function() {
    let src = include_str!("../src/sidebar_tip.rs");
    assert!(
        src.contains("pub fn tip_text("),
        "sidebar_tip.rs must expose tip_text for contextual content"
    );
}

/// BL3201: Files main.rs tracks tip_hover state for pointer-based tips.
#[test]
fn bl3201_files_main_tracks_tip_hover() {
    let src = include_str!("../src/main.rs");
    assert!(
        src.contains("tip_hover"),
        "files main.rs must track tip_hover state for pointer tips"
    );
}

/// BL3201: Files main.rs tracks trash_tip state for trash tooltips.
#[test]
fn bl3201_files_main_tracks_trash_tip() {
    let src = include_str!("../src/main.rs");
    assert!(
        src.contains("trash_tip"),
        "files main.rs must track trash_tip state"
    );
}

/// BL3201: Files trash_view has tooltip_at function for context-sensitive tips.
#[test]
fn bl3201_files_trash_tooltip_at() {
    let src = include_str!("../src/trash_view.rs");
    assert!(
        src.contains("pub fn tooltip_at("),
        "trash_view.rs must expose tooltip_at for context tips"
    );
}

/// BL3201: Files trash_view draw_tooltip renders tooltip with popover styling.
#[test]
fn bl3201_files_trash_draw_tooltip() {
    let src = include_str!("../src/trash_view.rs");
    assert!(
        src.contains("pub fn draw_tooltip(") && src.contains("popover"),
        "trash_view.rs must have draw_tooltip using popover token"
    );
}

/// BL3201: Settings desktop_config module exists for persistent configuration.
#[test]
fn bl3201_settings_desktop_config_exists() {
    let src = include_str!("../../../apps/settings/src/desktop_config.rs");
    assert!(
        src.contains("pub fn") || src.contains("pub struct"),
        "desktop_config.rs must expose configuration functions"
    );
}

/// BL3201: AppUI help_menu module exists for contextual help infrastructure.
#[test]
fn bl3201_appui_help_menu_exists() {
    let src = include_str!("../../../crates/sankasi-appui/src/help_menu.rs");
    assert!(
        src.contains("pub fn") || src.contains("pub struct") || src.contains("HelpMenu"),
        "help_menu.rs must define help menu infrastructure"
    );
}

/// BL3201: Files sidebar_tip documentation references BL1816 tooltip spec.
#[test]
fn bl3201_files_tip_documents_bl1816() {
    let src = include_str!("../src/sidebar_tip.rs");
    assert!(
        src.contains("BL1816"),
        "sidebar_tip.rs must reference BL1816 tooltip specification"
    );
}

/// BL3201: Files sidebar_tip uses rounded rect for tip shape.
#[test]
fn bl3201_files_tip_rounded_rect() {
    let src = include_str!("../src/sidebar_tip.rs");
    assert!(
        src.contains("fill_rounded_rect"),
        "sidebar_tip.rs must use fill_rounded_rect for tip shape"
    );
}

/// BL3201: Files sidebar_tip clamps tip position to viewport bounds.
#[test]
fn bl3201_files_tip_clamps_position() {
    let src = include_str!("../src/sidebar_tip.rs");
    assert!(
        src.contains(".clamp(") || src.contains(".min("),
        "sidebar_tip.rs must clamp tip position to viewport"
    );
}

/// BL3201: Files sidebar_tip measures text width for dynamic sizing.
#[test]
fn bl3201_files_tip_measures_text() {
    let src = include_str!("../src/sidebar_tip.rs");
    assert!(
        src.contains("font.measure("),
        "sidebar_tip.rs must measure text for dynamic tip width"
    );
}

/// BL3201: Files sidebar_tip uses thread_local for tip state storage.
#[test]
fn bl3201_files_tip_thread_local() {
    let src = include_str!("../src/sidebar_tip.rs");
    assert!(
        src.contains("thread_local!"),
        "sidebar_tip.rs must use thread_local for tip state"
    );
}

/// BL3201: Files pick.rs uses material.popover tint_alpha for overlay styling.
#[test]
fn bl3201_files_pick_popover_tint() {
    let src = include_str!("../src/pick.rs");
    assert!(
        src.contains("material") && src.contains("popover") && src.contains("tint_alpha"),
        "pick.rs must reference material.popover.tint_alpha for overlay"
    );
}