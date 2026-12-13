//! BL4789 (design loop 8, apps-shared-window-glass): a Settings card on the BL4477
//! acrylic is the shared translucent backing (window_focus::BACKING_CARD), not the
//! opaque page+e1 fill — the review's "large, pale card fills so they belong to the
//! dark glass system". The compositor's acrylic keeps the wallpaper contribution
//! (~38%, window_acrylic's BL4724 test) visible as blurred shapes and colour with
//! underlying detail illegible; the app must stop repainting it opaque.
use super::*;
use sankasi_toolkit::render::Renderer;
use sankasi_toolkit::window_focus::{self, CARD_TINT_ALPHA_DARK};
use sankasi_ui::theme::Theme;

/// BL5416: on the acrylic the card interior carries the card-specific glass
/// backing (CARD_TINT_ALPHA_DARK = 0.42) per card-glass.md §1.1, not the old
/// shared BACKING_CARD at 0.08 which produced muddy grey-brown frost.
/// draw_card_e1 adds no opaque lift on the acrylic.
#[test]
fn bl4789_card_is_the_shared_glass_backing_on_the_acrylic() {
    let theme = Theme::dark();
    let (mut black, mut white) = (Renderer::new(400, 300), Renderer::new(1, 1));
    let frame = sankasi_toolkit::vibrancy::glass_argb(&mut black, &mut white, &theme, |buf, t| {
        buf.clear(window_focus::root(t.token("bg").unwrap_or(t.bg), t));
        draw_card_e1(buf, t, 40, 40, 300, 200);
    });
    let px = frame[(140 * 400 + 200) as usize];
    let a = (px >> 24) as i32;
    // BL5416: card uses CARD_TINT_ALPHA_DARK (0.42) per card-glass.md §1.1,
    // not the old BACKING_CARD (0.08) which was too faint for proper glass.
    let want = (CARD_TINT_ALPHA_DARK * 255.0).round() as i32;
    assert!((a - want).abs() <= 4, "card backing alpha {a} vs card-glass spec {want}");
    assert!(a < 255, "the card is translucent on the acrylic, not the opaque page+e1 fill");
}

/// Without the compositor's acrylic (no glass key) the card keeps the shipped
/// opaque page+e1 fill, and high contrast stays solid on the acrylic too.
#[test]
fn bl4789_opaque_and_high_contrast_cards_keep_their_fill() {
    let theme = Theme::dark();
    let mut buf = Renderer::new(400, 300);
    buf.clear(window_focus::root(theme.token("bg").unwrap_or(theme.bg), &theme));
    draw_card(&mut buf, &theme, 40, 40, 300, 200);
    let card = sankasi_ui::theme::card_over(
        window_focus::window_bg(&theme, std::time::Instant::now()),
        true,
    );
    assert_eq!(sankasi_toolkit::render::u32_to_rgb(buf.pixels()[(140 * 400 + 200) as usize]), card);

    // High contrast never presents glass at all (glass_wanted is false even with
    // vibrancy), so its card is always the solid surface.
    let mut hc = Theme::dark();
    hc.hc = true;
    assert!(
        !sankasi_toolkit::vibrancy::glass_wanted(true, &hc),
        "high contrast keeps the solid card: glass is never presented"
    );
}
