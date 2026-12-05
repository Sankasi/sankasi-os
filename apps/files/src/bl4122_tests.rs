//! BL4122 (docs/design/dark-elevation.md addendum 4): card vs page in Files, on the fills the production painters use.
use sankasi_ui::theme::{luminance_y, Theme};

/// Check 1: the sidebar card over the sidebar page, and a `raised` card over the window page, are at least 0.025 lighter (linear Y) on Obsidian Black.
#[test]
fn bl4122_files_cards_are_lighter_than_their_page_by_at_least_0025() {
    let theme = Theme::dark();
    let side = theme.token("side").unwrap_or(theme.panel);
    let sidebar_card = theme.token("sidebar_card").unwrap_or_else(|| crate::sidebar::sidebar_card_fallback(&theme));
    let window = sankasi_toolkit::window_focus::root(theme.token("window").unwrap_or(theme.panel), &theme);
    let raised = sankasi_toolkit::controls::raised(&theme);
    for (what, card, page) in [("sidebar card on the sidebar", sidebar_card, side), ("raised card on the window page", raised, window)] {
        let d = luminance_y(card) - luminance_y(page);
        assert!(d >= 0.025, "Files {what}: {d:.4} lighter (needs 0.025): {card:?} over {page:?}");
    }
}
