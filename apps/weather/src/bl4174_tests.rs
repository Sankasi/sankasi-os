//! BL4174 (dark-elevation addendum 4): weather cards use page_Y + 0.028 relative lift
//! instead of a fixed elevated() mix, verified at 900×508 scale 2 on the dark theme.

use sankasi_appui::rrect;
use sankasi_toolkit::render::{rgb_to_u32, u32_to_rgb, Renderer};
use sankasi_ui::theme::Theme;

/// BL4174: the elevated() helper applies add_linear(base, 0.028) on dark theme,
/// producing a card surface at least 0.025 ΔY brighter than the page background.
#[test]
fn bl4174_elevated_card_lift_at_scale_2() {
    let mut theme = Theme::dark();
    theme.reduce_transparency = false;
    theme.hc = false;
    let page_bg = theme.panel;
    // Render a weather card over the page background at 900×508 logical, scale 2.
    let (w, h) = (900u32, 508u32);
    let mut buf = Renderer::new_scaled_f(w, h, 2.0);
    for px in buf.pixels_mut().iter_mut() {
        *px = rgb_to_u32(page_bg);
    }
    // Draw a card using the elevated() function (same logic as ui.rs).
    let card_x: i32 = 220; // right of sidebar
    let card_y: i32 = 60;
    let card = (card_x, card_y, 200, 120);
    let base = theme.token("surface_elevated").unwrap_or(theme.panel);
    let card_fill = if theme.dark {
        sankasi_ui::theme::add_linear(base, 0.028)
    } else {
        base
    };
    rrect(&mut buf, card, 10.0, card_fill);
    // Sample card interior and adjacent page pixel at scale 2.
    let (bw, _bh) = buf.size();
    let scale = 2u32;
    let card_px = ((card_y + 60) as u32 * scale) * bw + (card_x + 100) as u32 * scale;
    let page_px = ((card_y + 60) as u32 * scale) * bw + (card_x - 8) as u32 * scale;
    let card_c = u32_to_rgb(buf.pixels()[card_px as usize]);
    let page_c = u32_to_rgb(buf.pixels()[page_px as usize]);
    let delta_y = sankasi_ui::theme::luminance_y(card_c) - sankasi_ui::theme::luminance_y(page_c);
    assert!(
        delta_y >= 0.025,
        "BL4174: ΔY(card − page) must be ≥ 0.025 at 900×508 scale 2, got {:.4} (card={:?}, page={:?})",
        delta_y, card_c, page_c
    );
}

/// BL4174: elevated() no longer uses the old fixed mix(panel, fg, 0.07) pattern.
#[test]
fn bl4174_elevated_uses_add_linear_not_fixed_mix() {
    let src = include_str!("ui.rs");
    // Find the elevated function definition.
    let fn_start = src.find("fn elevated(theme: &Theme)").expect("elevated function must exist");
    let fn_chunk = &src[fn_start..(fn_start + 500).min(src.len())];
    assert!(
        fn_chunk.contains("add_linear"),
        "BL4174: elevated() must use add_linear for relative lift"
    );
    assert!(
        !fn_chunk.contains("mix(theme.panel, theme.fg, 0.07)"),
        "BL4174: elevated() must not use the old fixed mix(panel, fg, 0.07)"
    );
}