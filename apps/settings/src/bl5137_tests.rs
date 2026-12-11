//! BL5137 (loop44/window-chrome-frost): verify Settings declares a chrome-material
//! vibrancy region for the unified title bar so the compositor draws frosted glass
//! under it. Without this, glass_argb makes the title bar transparent but the
//! compositor shows the live frame behind it — sharp window content visible through
//! the title bar (Terminal tab/search field seen through Settings appearance pane).

/// main.rs must declare MATERIAL_CHROME vibrancy for the unified title bar area.
#[test]
fn bl5137_settings_declares_chrome_vibrancy_for_unified_titlebar() {
    let src = include_str!("main.rs");
    assert!(
        src.contains("MATERIAL_CHROME") && src.contains("set_vibrancy"),
        "BL5137: Settings main.rs must declare a MATERIAL_CHROME vibrancy region for the unified title bar"
    );
}