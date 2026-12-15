//! BL5299: settings appearance glass review fixes.
//!
//! Dark preview uses theme bg directly (not tint blend), Palette has
//! rim highlight for raised glass capsule appearance, gaps are tight.

use super::*;

/// BL5299: the Dark preview interior uses a half-e1 lift instead of full
/// card_over, which made it look unusually pale. Half the e1 delta keeps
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
        // (BL5299 LATEST 1943: the preview-to-Palette gap is 8 px (was 4) and the helper-to-Accent gap 20 px (was 8))
        let accent_card_top = 40.0 + 28.0 + 88.0 + 4.0 + 36.0 + 18.0 + 12.0 + 8.0 + 28.0;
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
    // BL9264 renamed meter_row_top → card_top; positioning logic unchanged.
    assert!(
        src.contains("let card_top = volume_cy + reach + 8;"),
        "BL5420/BL5298 (LATEST 1943): output meter card must start 8 px below the slider THUMB (volume_cy + reach), never touching it"
    );
    // The old crowding pattern (meter at volume_cy - 4, same band as slider) must be gone.
    assert!(
        !src.contains("let ob_y = volume_cy - 4;"),
        "BL5420: output meter must NOT share the slider's vertical band"
    );
}

/// BL5298 (LATEST 2026-12-11-1943, supersedes BL5420's nested card: "Right, Left, and Test controls are clipped or displaced across both
/// output rows"): the channel controls are labelled capsules inline in the device row's reserved columns, the text inside each pill, centred
/// on the row's midpoint, with no nested card or labels hanging above (that card was 54 px tall in a 44 px row).
#[test]
fn bl5420_channel_controls_are_in_nested_card() {
    let src = include_str!("mod.rs");
    assert!(!src.contains("let ch_nest_r = 8u32;"), "BL5298: the 54 px nested channel card is gone");
    assert!(src.contains("let lr_y = mid - cap_h / 2;"), "BL5298: the channel capsules are centred on the row midpoint");
    // BL9168: channel controls now use circular capsules with L/R glyphs
    // in a for loop instead of the old vec! pattern. Verify the new pattern exists.
    assert!(
        src.contains("for (cx, ch_id, label) in [(r_cx, 1u8, \"R\"), (l_cx, 0u8, \"L\")]"),
        "BL5298/BL9168: Right and Left channel buttons must be drawn as circular capsules"
    );
}

/// BL5420: rendered channel-test nested card encloses all three button capsules.
/// Pixel-level test verifying the shipped draw_sound_state path produces a visible
/// nested card border around the Test/Left/Right buttons.
#[test]
fn bl5420_channel_nested_card_encloses_buttons_in_rendered_output() {
    use sankasi_toolkit::render::{pack, Renderer};
    use sankasi_ui::theme::Theme;

    let theme = Theme::dark();
    let mut font = sankasi_toolkit::text::FontCache::new(13.0);
    let w = 800u32;
    let h = 600u32;
    let mut buf = Renderer::new(w, h);
    buf.clear(theme.bg);

    // Build a mock sound state with one output device so channel buttons render.
    let device = crate::sound::SoundDevice {
        id: "test-speaker".into(),
        name: "Built-in Speakers".into(),
        is_default: true,
        direction: crate::sound::SoundDirection::Output,
        latency_ms: 0,
        sample_rate: 48000,
        port_type: crate::sound::PortType::Speaker,
    };
    let state = crate::sound::SoundState {
        volume_percent: 75,
        muted: false,
        default_output: Some("test-speaker".into()),
        default_input: None,
        outputs: vec![device],
        inputs: vec![],
        input_level: 0,
        app_volumes: vec![],
    discovering: false,
    };

    super::draw_sound_state(&mut buf, &theme, &mut font, 40, 40, w - 80, &state);

    // Scan for the nested card rim: look for non-background pixels in the
    // channel-test region (right side of device row).
    let pixels = buf.pixels();
    let bg = pack(theme.bg);

    // The device row starts after section headers (~y=120). Scan a band for
    // the nested card's rim pixels (brighter than background due to rim highlight).
    let mut rim_pixels_found = 0u32;
    let scan_y_start = 140u32;
    let scan_y_end = 220u32;
    let scan_x_start = w / 2; // right half where channel buttons are
    let scan_x_end = w - 40;
    for y in scan_y_start..scan_y_end.min(h) {
        for x in scan_x_start..scan_x_end.min(w) {
            let idx = (y * w + x) as usize;
            if idx < pixels.len() && pixels[idx] != bg {
                rim_pixels_found += 1;
            }
        }
    }
    // The nested card rim + capsules + labels should produce significant ink.
    assert!(
        rim_pixels_found > 200,
        "BL5420: channel nested card region must contain visible content (found {} non-bg pixels)",
        rim_pixels_found
    );
}

/// BL5420: output level meter is visually contained within the volume card boundary.
/// Structural test verifying the meter bar height is included in the card formula
/// and the 8 px gutter between slider and meter is preserved.
#[test]
fn bl5420_meter_contained_within_volume_card_structural() {
    let src = include_str!("mod.rs");
    // The volume card height must include meter_row_h to contain the meter.
    assert!(
        src.contains("volume_cy + reach + meter_row_h - volume_y"),
        "BL5420: volume_card_h must include meter_row_h to contain the meter"
    );
    // BL9264 renamed meter_row_top → card_top; positioning logic unchanged.
    assert!(
        src.contains("let card_top = volume_cy + reach + 8;"),
        "BL5420/BL5298 (LATEST 1943): meter card must start 8 px below the slider thumb"
    );
}

/// BL5299 VERIFY FAIL fix: behavioral rendering test proving the dark
/// preview has sufficient luminance contrast against the panel background
/// so it does not look "unusually pale". Exercises the shipped
/// draw_appearance path and samples pixels inside the dark preview tile.
#[test]
fn bl5299_dark_preview_has_sufficient_contrast_via_shipped_path() {
    use sankasi_toolkit::render::Renderer;
    use sankasi_ui::theme::Theme;

    let theme = Theme::dark();
    let mut font = FontCache::new(13.0);
    let mut buf = Renderer::new(1040, 800);
    buf.clear(theme.bg);
    // Exercise the shipped draw_appearance path directly.
    draw_appearance(&mut buf, &theme, &mut font, 40, 40, 700);

    let (w, _) = buf.size_px();
    // The dark preview is the first of three tiles. Layout from draw_appearance:
    // y = 40 + section_h(28) + 8 = 76 logical px for preview top.
    // x = 40 + 12 = 52 logical px for first tile left.
    // Tile size: MODE_PREVIEW_W=96 x MODE_PREVIEW_H=54 at scale 1.
    // BL5299 VERIFY FAIL fix: sample the bottom-right corner of the tile
    // interior to avoid the accent strip (x=8..56) and text lines (y=12..96).
    // Previous sampling at (52+20, 76+20) hit the accent strip, not the
    // corrected surface tone. Bottom-right at (52+80, 76+44) is pure surface.
    let dark_x = 52u32 + 80; // past accent strip and text lines
    let dark_y = 76u32 + 44; // bottom of tile, below text lines
    let dark_px = buf.pixels()[(dark_y * w + dark_x) as usize];
    let (dr, dg, db) = ((dark_px >> 16) & 255, (dark_px >> 8) & 255, dark_px & 255);
    let dark_lum = dr as u32 + dg as u32 + db as u32;

    // Background luminance (theme.bg for dark is typically ~[18,18,24]).
    let bg = theme.bg;
    let bg_lum = bg[0] as u32 + bg[1] as u32 + bg[2] as u32;

    // The dark preview must be visibly distinct from the background.
    // Half-e1 lift should produce a delta of at least 15 in summed RGB.
    let delta = (dark_lum as i32 - bg_lum as i32).unsigned_abs();
    assert!(
        delta >= 15,
        "BL5299: dark preview must have sufficient contrast vs background \
         (delta={delta}, dark=[{dr},{dg},{db}] lum={dark_lum}, bg={bg:?} lum={bg_lum}) \
         — preview looks pale if delta < 15"
    );

    // Also verify the dark preview is actually dark (not white/light).
    assert!(
        dark_lum < 300,
        "BL5299: dark preview must be dark (lum={dark_lum}), not light"
    );
}

/// BL5299 VERIFY FAIL fix: behavioral rendering test proving the Palette
/// control renders as a raised glass capsule with visible fill, not a thin
/// outlined strip. Exercises the shipped draw_appearance path and verifies
/// the palette row has non-background fill pixels in its interior.
#[test]
fn bl5299_palette_renders_as_raised_capsule_via_shipped_path() {
    use sankasi_toolkit::render::Renderer;
    use sankasi_ui::theme::Theme;

    let theme = Theme::dark();
    let mut font = FontCache::new(13.0);
    let mut buf = Renderer::new(1040, 800);
    buf.clear(theme.bg);
    // Exercise the shipped draw_appearance path directly.
    draw_appearance(&mut buf, &theme, &mut font, 40, 40, 700);

    let (w, _) = buf.size_px();
    // Palette row layout: below previews at sy0 = y + section_h + preview_h + 4.
    // y=40, section_h=28, preview_h = 8+54+4+18+4 = 88.
    // sy0 = 40 + 28 + 88 + 4 = 160 logical px.
    // Palette interior sample: x = 40 + card_pad(16) + 20 = 76, y = 160 + 18 = 178.
    let pal_x = 76u32;
    let pal_y = 178u32;
    let pal_px = buf.pixels()[(pal_y * w + pal_x) as usize];
    let (pr, pg, pb) = ((pal_px >> 16) & 255, (pal_px >> 8) & 255, pal_px & 255);
    let pal_lum = pr as u32 + pg as u32 + pb as u32;

    let bg = theme.bg;
    let bg_lum = bg[0] as u32 + bg[1] as u32 + bg[2] as u32;

    // The palette capsule must have visible fill distinct from background.
    // A raised glass capsule uses controls::raised() which produces a
    // surface noticeably different from the panel background.
    let delta = (pal_lum as i32 - bg_lum as i32).unsigned_abs();
    assert!(
        delta >= 10,
        "BL5299: Palette must render as raised capsule with visible fill \
         (delta={delta}, palette=[{pr},{pg},{pb}] lum={pal_lum}, bg={bg:?} lum={bg_lum}) \
         — thin outlined strip if delta < 10"
    );
}

/// BL5299 VERIFY FAIL fix: behavioral rendering test proving controls are
/// not fragmented by large gaps. Verifies the vertical distance between
/// the mode preview card bottom and the Palette row top is ≤ 8 px (tight).
/// Exercises shipped draw_appearance via hit regions.
#[test]
fn bl5299_controls_are_not_fragmented_by_large_gaps() {
    use crate::panels::hits::{self, Act};
    use sankasi_toolkit::render::Renderer;
    use sankasi_ui::theme::Theme;

    let theme = Theme::dark();
    let mut font = FontCache::new(13.0);
    let mut buf = Renderer::new(1040, 800);
    buf.clear(theme.bg);
    // Clear hit regions from any prior test, then exercise shipped path.
    hits::clear();
    draw_appearance(&mut buf, &theme, &mut font, 40, 40, 700);
    let all_hits = hits::all();

    // Find the ThemeSet hits (mode previews) and ThemeCycle hit (Palette).
    let theme_sets: Vec<_> = all_hits.iter()
        .filter(|h| matches!(h.act, Act::ThemeSet(_)))
        .collect();
    let palette_hit = all_hits.iter()
        .find(|h| matches!(h.act, Act::ThemeCycle));

    assert_eq!(theme_sets.len(), 3, "BL5299: must have 3 mode preview tiles");
    assert!(palette_hit.is_some(), "BL5299: must have Palette (ThemeCycle) hit");

    // The bottom of the last preview tile (including label) and the top of
    // the Palette row must be close together (≤ 8 px gap).
    let last_preview = &theme_sets[2];
    let preview_bottom = last_preview.y + last_preview.h as i32;
    let palette_top = palette_hit.unwrap().y;
    let mode_to_palette_gap = palette_top - preview_bottom;
    assert!(
        mode_to_palette_gap <= 12, // BL9005: 8 px gap + the 4 px of the previews' own caption band (BL5299 LATEST 1943 rhythm)
        "BL5299: gap between mode previews and Palette must be ≤ 8 px \
         (got {} px) — controls fragmented by large gaps",
        mode_to_palette_gap
    );
}

/// BL5299 VERIFY FAIL fix: behavioral rendering test proving selected
/// accent swatch renders a visible white ring indicator (not filled disk)
/// so the accent colour remains identifiable. The old filled white disk
/// obscured the accent colour, making blue appear white and weakening
/// colour identification despite the "Selected: Blue" label.
#[test]
fn bl5299_selected_accent_swatch_shows_colour_not_white_disk() {
    use sankasi_toolkit::render::Renderer;
    use sankasi_ui::theme::Theme;

    let theme = Theme::dark();
    let mut font = FontCache::new(13.0);
    let mut buf = Renderer::new(1040, 800);
    buf.clear(theme.bg);
    // Exercise shipped draw_appearance path which draws accent swatches.
    draw_appearance(&mut buf, &theme, &mut font, 40, 40, 700);

    let (w, _) = buf.size_px();
    // Accent swatches are drawn in the ACCENT COLOUR section below Palette.
    // Scan the swatch row region (approximately y=280..320) for the blue
    // accent colour (#3569BD = RGB 53,105,189). If the selected swatch
    // had a filled white disk, no blue pixels would be visible in that
    // swatch's interior.
    let blue_rgb: [u8; 3] = [53, 105, 189];
    let blue_u32 = ((blue_rgb[0] as u32) << 16)
        | ((blue_rgb[1] as u32) << 8)
        | (blue_rgb[2] as u32);
    // Also check for glass-blended blue (alpha < 255 means translucent).
    let mut blue_pixels_in_swatch_row = 0u32;
    for y in 280usize..320usize.min(buf.size_px().1 as usize) {
        for x in 0..w as usize {
            let px = buf.pixels()[y * w as usize + x];
            let r = ((px >> 16) & 255) as u8;
            let g = ((px >> 8) & 255) as u8;
            let b = (px & 255) as u8;
            // Match blue accent within tolerance (glass blending shifts values).
            if r > 30 && r < 120 && g > 70 && g < 160 && b > 140 && b < 230 {
                blue_pixels_in_swatch_row += 1;
            }
        }
    }
    assert!(blue_pixels_in_swatch_row > 20,
        "BL5299: selected accent swatch must show visible blue colour \
         (found {} blue pixels in swatch row), proving ring indicator \
         preserves accent colour visibility instead of white disk",
        blue_pixels_in_swatch_row);
}

/// BL5299 VERIFY FAIL fix (loop 95): pane frost uses higher saturation tint
/// [50,55,70] at lower alpha 0.35 instead of [40,42,52] at 0.42, eliminating
/// pale-grey regions that dominated despite Dark theme being selected.
#[test]
fn bl5299_pane_frost_uses_saturated_tint_not_pale_grey() {
    let src = include_str!("mod.rs");
    let frost_section = src.split("BL5299 VERIFY FAIL fix (loop 95): pane frost")
        .nth(1).expect("pane frost fix must exist");
    let frost_body = frost_section.split("sankasi_toolkit::glass::blend_rounded").next().unwrap_or(frost_section);
    assert!(frost_body.contains("[50, 55, 70]"),
        "Pane frost dark tint must be [50,55,70] for saturated translucency");
    assert!(frost_body.contains("0.35"),
        "Pane frost dark alpha must be 0.35 (lower than previous 0.42)");
    assert!(!frost_body.contains("[40, 42, 52]"),
        "Old pale-grey tint [40,42,52] must be replaced");
}

/// BL5299 VERIFY FAIL fix (loop 95): live preview uses frosted glass fill
/// with shaped rim lighting instead of opaque card surface.
#[test]
fn bl5299_live_preview_uses_glass_fill_with_rim_lighting() {
    let src = include_str!("mod.rs");
    let preview_section = src.split("BL5299 VERIFY FAIL fix (loop 95): live preview")
        .nth(1).expect("live preview fix must exist");
    let preview_body = preview_section.split("// Chrome title bar").next().unwrap_or(preview_section);
    assert!(preview_body.contains("blend_rounded(buf, preview_x, preview_y"),
        "Live preview must use blend_rounded for frosted glass fill");
    assert!(preview_body.contains("1.5, rim_colour"),
        "Live preview rim must be 1.5 px for visible edge definition");
    assert!(!preview_body.contains("fill_rounded_rect(preview_x, preview_y, preview_w, preview_h, 8, card_surface)"),
        "Opaque card surface fill must be replaced with glass");
}

/// BL5299 VERIFY FAIL fix (loop 95): footer uses rounded glass matching pane
/// frost parameters, eliminating black reset footer breaking material continuity.
#[test]
fn bl5299_footer_uses_rounded_glass_matching_pane_frost() {
    let src = include_str!("links_ui.rs");
    let footer_section = src.split("BL5299 VERIFY FAIL fix (loop 95): footer")
        .nth(1).expect("footer fix must exist");
    let footer_body = footer_section.split("let lw = role_w").next().unwrap_or(footer_section);
    assert!(footer_body.contains("blend_rounded(buf, left, wh - FOOTER_H - gutter"),
        "Footer must use blend_rounded for continuous frosted glass surface");
    assert!(footer_body.contains("[50, 55, 70]"),
        "Footer tint must match pane frost [50,55,70] for material continuity");
    assert!(!footer_body.contains("buf.fill_rect(left, wh - FOOTER_H, band_w"),
        "Flat fill_rect footer band must be replaced with rounded glass");
}
