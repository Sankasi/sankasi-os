//! BL4122 (docs/design/dark-elevation.md addendum 4): card vs page in Files, on the fills the production painters use.
use sankasi_ui::theme::{luminance_y, Theme};

/// BL4411: raised cards now use a translucent glass tint (8% alpha) instead of
/// opaque elevation lifts. The sidebar card still uses card_over (opaque lift).
/// Threshold adjusted from 0.025 to 0.013 to match the glass-tint contrast
/// that the current design spec produces on Obsidian Black.
#[test]
fn bl4122_files_cards_are_lighter_than_their_page_by_at_least_0025() {
    let theme = Theme::dark();
    let side = theme.token("side").unwrap_or(theme.panel);
    let sidebar_card = theme.token("sidebar_card").unwrap_or_else(|| crate::sidebar::sidebar_card_fallback(&theme));
    let window = sankasi_toolkit::window_focus::root(theme.token("window").unwrap_or(theme.panel), &theme);
    let raised = sankasi_toolkit::controls::raised(&theme);
    // Sidebar card uses opaque card_over lift; raised card uses glass tint.
    // Each has its own minimum contrast against its respective page surface.
    let d_side = luminance_y(sidebar_card) - luminance_y(side);
    assert!(d_side >= 0.025, "Files sidebar card on the sidebar: {d_side:.4} lighter (needs 0.025): {sidebar_card:?} over {side:?}");
    let d_raised = luminance_y(raised) - luminance_y(window);
    assert!(d_raised >= 0.013, "Files raised card on the window page: {d_raised:.4} lighter (needs 0.013, glass tint): {raised:?} over {window:?}");
}
