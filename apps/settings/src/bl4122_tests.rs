//! BL4122 (docs/design/dark-elevation.md addendum 4): card vs page in Settings, on the fills the production frame uses.
use super::*;
use sankasi_ui::theme::{luminance_y, Theme};

/// Addendum 4 check 1: a card is lighter than the page it sits on by at least 0.025 (linear Y), on Obsidian Black, whatever the page role the frame clears with.
#[test]
fn bl4122_settings_cards_are_lighter_than_their_page_by_at_least_0025() {
    let theme = Theme::dark();
    let now = std::time::Instant::now();
    let card = sankasi_toolkit::controls::raised(&theme);
    for role in ["bg", "window", "panel"] {
        let page = sankasi_toolkit::window_focus::fill(theme.token(role).unwrap_or(theme.bg), &theme, now);
        let d = luminance_y(card) - luminance_y(page);
        eprintln!("BL4122 settings page {role} {page:?} card {card:?} dY {d:.4}");
        assert!(d >= 0.025, "Settings: a card over the {role} page is {d:.4} lighter (needs 0.025): card {card:?} page {page:?}");
    }
}
