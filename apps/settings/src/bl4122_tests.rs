//! BL4122 (docs/design/dark-elevation.md addendum 4): card vs page in Settings, measured on the pixels draw_card paints.
use super::*;
use crate::panels::draw_card;
use sankasi_ui::theme::{luminance_y, Theme};

fn rgb(b: &Renderer, x: i32, y: i32) -> [u8; 3] {
    let p = b.pixels()[(y as u32 * b.size_px().0 + x as u32) as usize];
    [(p >> 16) as u8, (p >> 8) as u8, p as u8]
}

/// Addendum 4 check 1: a card is lighter than the page it sits on by at least 0.025 (linear Y), on Obsidian Black.
/// The frame clears its page with `window_focus::window_bg` (page_bg, +0.000); draw_card fills with page + e1 (relative).
#[test]
fn bl4122_settings_cards_are_lighter_than_their_page_by_at_least_0025() {
    let theme = Theme::dark();
    let mut font = FontCache::new(13.0);
    let mut buf = Renderer::new(400, 200);
    let page = sankasi_toolkit::window_focus::window_bg(&theme, std::time::Instant::now());
    buf.clear(page);
    draw_card(&mut buf, &theme, 20, 20, 360, 100);
    let card = rgb(&buf, 200, 70);
    let d = luminance_y(card) - luminance_y(page);
    assert!(d >= 0.025, "Settings: a drawn card over the page is {d:.4} lighter (needs 0.025): card {card:?} page {page:?}");
}
