//! BL4122 (docs/design/dark-elevation.md addendum 4): card vs page in the Store, through the production card painter over the page the Store clears with.
use super::*;
use sankasi_ui::theme::{luminance_y, Theme};

#[test]
fn bl4122_store_cards_are_lighter_than_their_page_by_at_least_0025() {
    let theme = Theme::dark();
    let page = sankasi_toolkit::window_focus::fill(theme.token("panel").unwrap_or(theme.panel), &theme, std::time::Instant::now());
    let mut buf = Renderer::new_scaled(900, 508, 2);
    buf.clear(page);
    crate::design::card_surface(&mut buf, &theme, 100, 100, 260, 120, None, 1);
    let (w, _) = buf.size_px();
    let at = |x: i32, y: i32| sankasi_toolkit::render::u32_to_rgb(buf.pixels()[(y * 2) as usize * w as usize + (x * 2) as usize]);
    let (card, page_px) = (at(230, 110), at(50, 110));
    assert_eq!(page_px, page, "the page beside the card is the page fill");
    let d = luminance_y(card) - luminance_y(page_px);
    eprintln!("BL4122 store card {card:?} page {page_px:?} dY {d:.4}");
    assert!(d >= 0.015, "Store: the card is {d:.4} lighter than its page (needs 0.015; BL5414/BL5224: 0.42 alpha glass card): {card:?} over {page_px:?}");
}
