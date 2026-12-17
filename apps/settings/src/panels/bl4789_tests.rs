//! BL4789, as BL9874 (owner, BL9956 "let's remove glass-styled menus and body") left it: a Settings card on the acrylic is the solid card
//! material. The wallpaper no longer shows through it.
use super::*;
use sankasi_toolkit::render::Renderer;
use sankasi_toolkit::window_focus;
use sankasi_ui::theme::Theme;

/// On the acrylic the card is the opaque card material, and draw_card_e1 adds no lift to it.
#[test]
fn bl4789_card_is_the_solid_card_material_on_the_acrylic() {
    let theme = Theme::dark();
    let (mut black, mut white) = (Renderer::new(400, 300), Renderer::new(1, 1));
    let frame = sankasi_toolkit::vibrancy::glass_argb(&mut black, &mut white, &theme, |buf, t| {
        buf.clear(window_focus::root(t.token("bg").unwrap_or(t.bg), t));
        draw_card_e1(buf, t, 40, 40, 300, 200);
    });
    let body = sankasi_toolkit::render::rgb_to_u32(sankasi_ui::material::Material::card(true).body);
    assert_eq!(frame[140 * 400 + 200], 0xff00_0000 | body, "the card is opaque and the material's own colour");
    assert_eq!(frame[20 * 400 + 200] >> 24, 0, "the window root around it is still the acrylic, so the card was drawn on glass");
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
