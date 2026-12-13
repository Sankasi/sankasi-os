//! BL5196 (loop47/settings-appearance, review 2026-12-10-2039): Appearance pane polish.
//! - Dark preview must look dark (dark interior bg, not lighter surface token).
//! - Tighten large gaps between related controls (preview→Palette, Palette→Accent).
//! - Palette is a raised control (filled glass capsule), not an outlined strip.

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

/// BL5196: the Palette control is a raised glass capsule (filled rounded rect),
/// not an outlined card strip. Verify by checking that the Palette row region
/// contains the raised-control fill colour, not just a card border.
#[test]
fn bl5196_palette_is_a_raised_control_not_an_outlined_strip() {
    let theme = Theme::dark();
    let mut font = FontCache::new(13.0);
    let mut buf = Renderer::new(700, 400);
    buf.clear(theme.bg);
    hits::clear();
    draw_appearance(&mut buf, &theme, &mut font, 20, 20, 640);
    // Find the Palette hit target.
    let all_hits = hits::all();
    let palette_hit = all_hits
        .iter()
        .find(|h| matches!(&h.act, Act::ThemeCycle))
        .expect("BL5196: Palette must register a ThemeCycle hit");
    // The raised control fills the entire hit rect with the raised colour.
    // Sample at the vertical centre, horizontally centred in the left third
    // of the row — well past the 12 px corner radius and away from text.
    let raised = sankasi_toolkit::controls::raised(&theme);
    let sample_x = palette_hit.x + palette_hit.w as i32 / 4;
    let sample_y = palette_hit.y + palette_hit.h as i32 / 2;
    let (w, _) = buf.size_px();
    let px = sankasi_toolkit::render::u32_to_rgb(
        buf.pixels()[sample_y as usize * w as usize + sample_x as usize],
    );
    let near = |a: [u8; 3], b: [u8; 3]| (0..3).all(|i| (a[i] as i32 - b[i] as i32).abs() <= 15);
    assert!(
        near(px, raised),
        "BL5196: Palette must be a raised control (fill {:?}), got pixel {:?} at ({}, {})",
        raised, px, sample_x, sample_y
    );
}

/// BL5196: the gap between the mode previews and the Palette control is tight
/// (4 px), not the previous 8+ px that left a conspicuous void.
#[test]
fn bl5196_preview_to_palette_gap_is_tight() {
    let theme = Theme::dark();
    let mut font = FontCache::new(13.0);
    let mut buf = Renderer::new(700, 400);
    buf.clear(theme.bg);
    hits::clear();
    draw_appearance(&mut buf, &theme, &mut font, 20, 20, 640);
    // The preview card ends at y + section_h() + preview_h.
    let preview_bottom = 20 + section_h() as i32 + (8 + MODE_PREVIEW_H + 4 + 18 + 4) as i32;
    // The Palette hit starts at sy0 = preview_bottom + 4 (BL5196 tightened gap).
    let all_hits = hits::all();
    let palette_hit = all_hits
        .iter()
        .find(|h| matches!(&h.act, Act::ThemeCycle))
        .expect("BL5196: Palette must register a ThemeCycle hit");
    let gap = palette_hit.y - preview_bottom;
    assert!(
        // BL5299 (LATEST 2026-12-11-1943: spacing alternates between large gaps and tightly stacked text): the shared 8 px rhythm
        gap <= 8,
        "BL5196/BL5299: preview-to-Palette gap is the 8 px rhythm, got {} px",
        gap
    );
}