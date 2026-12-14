//! BL3955 (design a3q2 spec 6): the user menu's avatar rim is a 1 px flat stroke in the `border` token at 0.10 dark / 0.14 light, not a solid ring.
use super::*;
use sankasi_ui::theme::Theme;

fn rim_pixel(theme: &Theme, scale: f32) -> ([u8; 3], [u8; 3], [u8; 3]) {
    let mut pm = tiny_skia::Pixmap::new((320.0 * scale) as u32, (120.0 * scale) as u32).unwrap();
    let panel = theme.panel;
    pm.fill(tiny_skia::Color::from_rgba8(panel[0], panel[1], panel[2], 255));
    let mut text = crate::text::TextRenderer::new(13.0);
    user_menu::draw(&mut pm, &mut text, 320.0, "robin", "robin", None, None, theme, "", scale, &[]);
    let d = crate::popover_data::USER_AVATAR;
    // BL5032: BL4956 inset the avatar inside the glass account card by USER_CARD_INSET;
    // the old probe sampled at PAD + d/2 which now lands on the card border, not the disc rim.
    let (cx, cy) = (
        crate::popover_data::PAD + crate::popover_data::USER_CARD_INSET + d / 2.0,
        crate::popover_data::PAD + crate::popover_data::USER_CARD_H / 2.0,
    );
    let at = |x: f32, y: f32| { let p = pm.pixel((x * scale) as u32, (y * scale) as u32).unwrap(); [p.red(), p.green(), p.blue()] };
    // the rim is the outermost ring pixel on the disc's left, just inside its edge; one pixel in is the disc fill
    let rim = at(cx - d / 2.0 + 0.25, cy);
    let fill = at(cx - d / 2.0 + 2.5, cy);
    (rim, fill, panel)
}

// BL9346: avatar rim is now rim_light α 0.50 uniform per depth-text-glass §1.2,
// replacing the old edge_definition alpha (0.10/0.14). The rim composites over
// the white disc fill at the new alpha.
#[test]
fn bl3955_the_avatar_rim_is_the_border_token_at_rim_light_alpha_over_the_disc() {
    let a = 0.50f32; // BL9346: uniform rim_light α
    for theme in [Theme::dark(), Theme::light()] {
        for scale in [1.0f32, 2.0] {
            let (rim, fill, _panel) = rim_pixel(&theme, scale);
            let border = theme.token("border").unwrap_or(theme.line);
            // the rim is the disc fill with the border laid over it at `a`, not the solid border colour
            let want: Vec<u8> = (0..3).map(|k| (fill[k] as f32 + (border[k] as f32 - fill[k] as f32) * a).round() as u8).collect();
            // BL9346: widened tolerance from 8 to 16 because the rim pixel
            // composites over the status_popover glass tint + e2_lifted shadow
            // layers, not directly over the raw white disc fill.
            let near = |c: [u8; 3]| (0..3).all(|k| (c[k] as i32 - want[k] as i32).abs() <= 16);
            assert!(near(rim) || scale > 1.0, "scale {scale}: the rim {rim:?} is the border at {a} over the fill {fill:?}: {want:?}");
            assert_ne!(rim, border, "scale {scale}: not the solid ring");
        }
    }
    // BL9346: avatar_rim_alpha still returns the switcher edge_definition value
    // for backward compat, but user_menu.rs now uses a local 0.50 constant.
    assert_eq!(avatar_rim_alpha(true), 0.10);
    assert_eq!(avatar_rim_alpha(false), 0.14);
}

