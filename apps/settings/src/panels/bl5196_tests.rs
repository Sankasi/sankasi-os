//! BL5196 (loop47/settings-appearance, review 2026-12-10-2039): Appearance pane polish.
//! - Dark preview must look dark (dark interior bg, not lighter surface token).
//! - Tighten large gaps between related controls (retargeted by BL9881: the Palette control is gone).

// BL5301: restored `super::*` — a prior sweep removed it but left test
// bodies that depend on `hits`, `Act`, `draw_appearance`, `section_h`,
// `MODE_PREVIEW_H`, `parse_hex_colour`, `draw_theme_preview_with`,
// `Theme`, `FontCache` and `Renderer`.
use super::*;

/// BL5196: the Dark mode preview uses the theme's bg token (the real window
/// background) so its interior reads as dark, not the lighter panel/surface colour.
use super::*;
#[test]
fn bl5196_dark_preview_interior_uses_the_dark_bg_token() {
    let dark = Theme::dark();
    let light = Theme::light();
    let accent = parse_hex_colour("#3569BD");
    // Render at scale 1 into a buffer large enough that the preview sits
    // well away from any AA edge blending with the canvas background.
    let mut buf = Renderer::new_scaled_f(120, 80, 1.0);
    buf.clear([255, 255, 255]); // white canvas so dark pixels are visible
    draw_theme_preview_with(&mut buf, "dark", accent, 12, 13, 96, 54, false, &dark, &light);
    // Sample deep inside the preview interior at local (60, 40) — confirmed
    // by diagnostic to be the dark bg [9, 11, 15], well past the 14 px corner
    // radius, the 1 px edge ring, and the accent strip (x < 56).
    let (w, _) = buf.size_px();
    let px = sankasi_toolkit::render::u32_to_rgb(buf.pixels()[53 * w as usize + 72]);
    let dark_bg = dark.bg;
    let near = |a: [u8; 3], b: [u8; 3]| (0..3).all(|i| (a[i] as i32 - b[i] as i32).abs() <= 20);
    assert!(
        near(px, dark_bg),
        "BL5196: Dark preview interior must use the dark bg token {:?}, got {:?}",
        dark_bg, px
    );
}

/// BL5196 (retargeted by BL9881, owner/settings-mac-appearance-pane): the Palette control is gone; the
/// macOS sections follow one rhythm instead — the LIQUID GLASS section header sits SECTION_GAP below the
/// mode-preview card, and the glass slider is registered inside its card.
#[test]
fn bl5196_preview_to_glass_section_gap_is_the_rhythm() {
    let theme = Theme::dark();
    let mut font = FontCache::new(13.0);
    let mut buf = Renderer::new(700, 400);
    buf.clear(theme.bg);
    hits::clear();
    crate::panels::TEXT_LOG.with(|l| l.borrow_mut().clear());
    draw_appearance(&mut buf, &theme, &mut font, 20, 20, 640);
    // The preview card ends at y + section_h() + preview_h.
    let preview_bottom = 20 + section_h() as i32 + (8 + MODE_PREVIEW_H + 4 + 18 + 4) as i32;
    let glass_header_y = crate::panels::TEXT_LOG
        .with(|l| l.borrow().iter().find(|(t, _, _)| t == "LIQUID GLASS").map(|(_, _, y)| *y))
        .expect("the LIQUID GLASS section header");
    let gap = glass_header_y - preview_bottom;
    assert_eq!(
        gap, SECTION_GAP,
        "BL5196/BL5299: preview-to-Liquid-Glass gap is the shared rhythm, got {gap} px"
    );
    // The glass slider is registered as a control inside the pane.
    let all_hits = hits::all();
    assert!(
        all_hits.iter().any(|h| matches!(&h.act, Act::LiquidGlassSlider { .. })),
        "the Liquid Glass slider is a registered control: {all_hits:?}"
    );
}
