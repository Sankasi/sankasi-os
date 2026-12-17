//! BL1695: the Appearance mode previews are the real current material (the live palette's tokens, the frosted bar and the window's
//! shadow), not flat rectangles, and the two groups are named apart (BL1811's "Appearance mode" and "Palette" are the naming).
use super::*;

#[allow(dead_code)]
fn px(b: &Renderer, x: i32, y: i32) -> [u8; 3] {
    let (w, _) = b.size_px();
    sankasi_toolkit::render::u32_to_rgb(b.pixels()[(y as u32 * w + x as u32) as usize])
}

#[test]
fn bl1695_the_two_titles_are_distinct() {
    let theme = Theme::dark();
    // BL9881: the group names are now the macOS ones — "APPEARANCE" (the mode previews) and
    // "LIQUID GLASS" (the intensity slider) — and the mode previews are no longer labelled "Palette".
    TEXT_LOG.with(|l| l.borrow_mut().clear());
    let mut pane = Renderer::new(900, 900);
    pane.clear(theme.bg);
    draw_appearance(&mut pane, &theme, &mut FontCache::new(13.0), 272, 16, 596);
    let texts: Vec<String> = TEXT_LOG.with(|l| l.borrow().iter().map(|(t, _, _)| t.clone()).collect());
    assert!(texts.iter().any(|t| t == "APPEARANCE") && texts.iter().any(|t| t == "LIQUID GLASS"), "{texts:?}");
    assert!(!texts.iter().any(|t| t == "Palette"), "the mode previews are no longer the Palette control");
}
