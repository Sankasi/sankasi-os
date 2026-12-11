//! BL5299: settings appearance glass review fixes.
//!
//! Dark preview uses theme bg directly (not tint blend), Palette has
//! rim highlight for raised glass capsule appearance, gaps are tight.

use super::*;

/// BL5299: the Dark preview interior uses a half-e1 lift instead of full
/// card_over, which made it look unusually pale. Half the e1 delta keeps
/// the tile visually distinct from the canvas (BL5421) without the
/// washed-out appearance of full glass elevation.
#[test]
fn bl5299_dark_preview_uses_half_e1_lift() {
    let src = include_str!("mod.rs");
    let fn_start = src.find("fn draw_theme_preview_with(").expect("draw_theme_preview_with must exist");
    let fn_end = src[fn_start..].find("\n/// The text size").map(|i| fn_start + i).unwrap_or(src.len());
    let fn_body = &src[fn_start..fn_end];
    assert!(fn_body.contains("dark_lift(\"e1\", true) * 0.5"),
        "BL5299: dark preview must use half-e1 lift, not full card_over");
    assert!(!fn_body.contains("card_over(t.bg"),
        "BL5299: full card_over lift must be removed (too pale)");
    assert!(!fn_body.contains("sankasi_toolkit::anim::mix(base, tint, alpha)"),
        "BL5299: old tint-blend interior computation must be removed");
}

/// BL5299: the Palette control has a rim highlight so it reads as a
/// raised glass capsule, not a thin outlined strip.
#[test]
fn bl5299_palette_has_rim_highlight() {
    let src = include_str!("mod.rs");
    // Find the Palette rendering section (after sy0 assignment).
    let palette_section = src.find("let sy0 = y + section_h() + preview_h").expect("Palette section must exist");
    let accent_section = src[palette_section..].find("ACCENT COLOUR section").map(|i| palette_section + i).unwrap_or(src.len());
    let palette_body = &src[palette_section..accent_section];
    assert!(palette_body.contains("draw_rounded_ring_rect"),
        "BL5299: Palette must have a rim highlight via draw_rounded_ring_rect");
    assert!(palette_body.contains("rim_colour"),
        "BL5299: Palette rim must use text_primary-derived rim_colour");
}

/// BL5299: the gap between mode previews and Palette is tight (4 px),
/// and the gap between Palette helper and Accent section is tight (8 px).
#[test]
fn bl5299_gaps_are_tight() {
    let src = include_str!("mod.rs");
    let palette_section = src.find("let sy0 = y + section_h() + preview_h").expect("Palette section must exist");
    let accent_section = src[palette_section..].find("ACCENT COLOUR section").map(|i| palette_section + i).unwrap_or(src.len());
    let layout_body = &src[palette_section..accent_section];
    // Mode-to-Palette gap: 4 px.
    assert!(layout_body.contains("+ 4;"),
        "BL5299: mode-to-Palette gap must be 4 px");
    // Palette-to-Accent gap includes font.line_height() + 8.
    assert!(src.contains("font.line_height().ceil() as i32 + 8"),
        "BL5299: Palette-to-Accent gap must include +8 px tightening");
}
/// BL5421: theme previews use real card-glass material (not flat bg), and accent
/// swatches render as 24 px glass circles with luminous rim and white active disk.
#[test]
fn bl5421_appearance_preview_uses_glass_material_and_accent_has_luminous_rim() {
    for scale in [1.0f32, 2.0] {
        let theme = Theme::dark();
        let mut font = FontCache::new(13.0);
        let mut buf = Renderer::new_scaled_f(900, 700, scale);
        buf.clear(theme.bg);
        draw_appearance(&mut buf, &theme, &mut font, 40, 40, 700);
        let (w, _) = buf.size_px();
        let k = scale;

        // 1. Dark preview uses card-glass elevation, not flat bg.
        //    The dark preview tile starts at y + section_h() + 8 ≈ 40 + 28 + 8 = 76 logical.
        //    Sample a pixel inside the dark preview interior (offset 20,20 from tile top-left).
        let preview_x = (40.0 + 12.0) * k; // first preview tile x
        let preview_y = (40.0 + 28.0 + 8.0 + 20.0) * k; // 20 px into tile
        let px = buf.pixels()[(preview_y as u32 * w + preview_x as u32) as usize];
        let (r, g, b) = ((px >> 16) & 255, (px >> 8) & 255, px & 255);
        // BL5299: half-e1 lift makes the interior slightly brighter than raw bg.
        // The lifted value should differ from bg by at least 2 in sum.
        let bg = theme.bg;
        let diff: i32 = (0..3)
            .map(|i| {
                let v = match i { 0 => r, 1 => g, _ => b };
                (v as i32 - bg[i] as i32).abs()
            })
            .sum();
        assert!(
            diff >= 2,
            "BL5421: dark preview must use glass material (diff from bg={diff}, pixel=[{r},{g},{b}], bg={:?})",
            bg
        );

        // 2. Accent swatch has luminous rim: sample the rim pixel at the top
        //    edge of the first swatch circle (centre_y - radius + 1). The rim
        //    is text_primary × 0.10 α blended over the glass fill.
        //    Layout: y=40 + section_h(28) + preview_card(8+54+4+18+4=88) + palette_row(36) + helper(~18) + gap(8) + accent_header(28) + card_pad(8) + swatch_offset(8)
        //    Swatch centre_y = accent_card_top + 8 + 12 (half of 24px swatch)
        let accent_card_top = 40.0 + 28.0 + 88.0 + 36.0 + 18.0 + 8.0 + 28.0;
        let swatch_cy = accent_card_top + 8.0 + 12.0;
        let rim_sample_y = (swatch_cy - 12.0 + 1.0) * k; // top edge of circle, 1 px inset
        let inner_w = 700.0 - 32.0;
        let n_colours = crate::desktop_config::available_accent_colours().len() as f32;
        let slot_w = inner_w / n_colours;
        let swatch_cx = (40.0 + 16.0 + (slot_w - 24.0) / 2.0 + 12.0) * k;
        let rim_px = buf.pixels()[(rim_sample_y as u32 * w + swatch_cx as u32) as usize];
        let (rr, rg, rb) = ((rim_px >> 16) & 255, (rim_px >> 8) & 255, rim_px & 255);
        // Rim pixel must not be pure background (something is drawn there).
        let rim_diff: i32 = (0..3)
            .map(|i| {
                let v = match i { 0 => rr, 1 => rg, _ => rb };
                (v as i32 - bg[i] as i32).abs()
            })
            .sum();
        assert!(
            rim_diff >= 4,
            "BL5421: accent swatch rim must be visible (diff from bg={rim_diff}, rim=[{rr},{rg},{rb}], bg={:?})",
            bg
        );
    }
}

/// BL5420: the output level meter occupies its own row below the volume slider
/// with an 8 px vertical gutter, so it never crowds the slider track.
#[test]
fn bl5420_output_meter_is_in_separate_row_below_slider() {
    let src = include_str!("mod.rs");
    // The meter row top must be computed as slider_track_y + slider_track_h + 8 (the gutter).
    assert!(
        src.contains("slider_track_y + slider_track_h as i32 + 8"),
        "BL5420: output meter must start 8 px below the slider track"
    );
    // The old crowding pattern (meter at volume_cy - 4, same band as slider) must be gone.
    assert!(
        !src.contains("let ob_y = volume_cy - 4;"),
        "BL5420: output meter must NOT share the slider's vertical band"
    );
}

/// BL5420: channel-test controls (Test/Left/Right) are wrapped in a nested card
/// with radius 8 px and 6 px gutter per card-glass.md §1.1/§2.1.
#[test]
fn bl5420_channel_controls_are_in_nested_card() {
    let src = include_str!("mod.rs");
    // Nested card must use radius 8 and gutter 6.
    assert!(
        src.contains("let nest_r = 8u32;"),
        "BL5420: channel-test nested card must have radius 8 px"
    );
    assert!(
        src.contains("let nest_gutter = 6i32;"),
        "BL5420: channel-test nested card must have 6 px gutter"
    );
    // The nested card must draw a rounded rect and rim highlight.
    assert!(
        src.contains("buf.fill_rounded_rect(nest_x, nest_y, nest_w, nest_h, nest_r, nest_surface);"),
        "BL5420: nested card must draw a rounded rectangle"
    );
    assert!(
        src.contains("draw_glass_rim(buf, nest_x, nest_y, nest_w, nest_h"),
        "BL5420: nested card must have a glass rim highlight"
    );
}
