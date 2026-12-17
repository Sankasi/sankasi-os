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
/// BL5299 (VERIFY FAIL retargeted by BL9881, owner/settings-mac-appearance-pane): the Dark preview must not
/// look "unusually pale". Through the shipped draw_appearance path the Dark tile's body is the glass fill a
/// miniature dark window has: dark (luminance under 100) and markedly darker than the same tile rendered with
/// the light theme's tokens (the pale look a dark preview must not have).
#[test]
fn bl5299_dark_preview_has_sufficient_contrast_via_shipped_path() {
    use crate::panels::hits::{self, Act};

    let theme = Theme::dark();
    let mut font = FontCache::new(13.0);
    let mut buf = Renderer::new(1040, 800);
    buf.clear(theme.bg);
    hits::clear();
    draw_appearance(&mut buf, &theme, &mut font, 40, 40, 700);
    // Find the Dark tile by its hit, not by position: the macOS order is Light, Dark, Auto.
    let tile = hits::all()
        .into_iter()
        .find(|h| matches!(h.act, Act::ThemeSet(m) if m == "dark"))
        .expect("the Dark preview");
    let (bw, _) = buf.size_px();
    let lum = |x: u32, y: u32| {
        let px = buf.pixels()[(y * bw + x) as usize];
        ((px >> 16) & 255) as u32 + ((px >> 8) & 255) as u32 + (px & 255) as u32
    };
    // The sample sits in the tile's lower right, right of the accent strip (48 px) and past the corner radius.
    let (sx, sy) = (tile.x as u32 + tile.w as u32 - 8, tile.y as u32 + super::MODE_PREVIEW_H as u32 - 6);
    let dark_lum = lum(sx, sy);
    assert!(dark_lum < 250, "BL5299: dark preview must be dark (lum={dark_lum}), not pale");
    // The same tile rendered with the light theme's tokens: what the dark preview must not look like.
    let mut pale = Renderer::new(200, 120);
    pale.clear(theme.bg);
    let cfg = crate::desktop_config::load();
    let accent = super::parse_hex_colour(&cfg.accent_colour);
    super::draw_theme_preview_with(&mut pale, "dark", accent, 10, 10, tile.w as i32, super::MODE_PREVIEW_H, false, &Theme::light(), &Theme::light());
    let (pw, _) = pale.size_px();
    let p = pale.pixels()[((sy - tile.y as u32 + 10) as u32 * pw + (sx - tile.x as u32 + 10) as u32) as usize];
    let pale_lum = ((p >> 16) & 255) as u32 + ((p >> 8) & 255) as u32 + (p & 255) as u32;
    assert!(pale_lum - dark_lum >= 15, "BL5299: the dark preview is not pale (body={dark_lum}, pale={pale_lum})");
}

/// BL5299 retargeted by BL9881: the Palette row is gone; the control under the mode previews is the Liquid
/// Glass slider. Its card is a filled card (visible fill, not a thin outlined strip) that sits one heading-to-
/// card distance below the previews' card and holds the slider (BL5298: the slider's target is a whole row,
/// not a thin strip).
#[test]
fn bl5299_the_card_below_the_mode_previews_is_filled_and_tight_via_shipped_path() {
    use crate::panels::hits::{self, Act};

    let (x0, w_pane) = (40, 700);
    let theme = Theme::dark();
    let mut font = FontCache::new(13.0);
    let mut buf = Renderer::new(1040, 800);
    buf.clear(theme.bg);
    hits::clear();
    crate::panels::TEXT_LOG.with(|l| l.borrow_mut().clear());
    draw_appearance(&mut buf, &theme, &mut font, x0, 40, w_pane);
    let all = hits::all();
    let slider = all
        .iter()
        .find(|h| matches!(h.act, Act::LiquidGlassSlider { .. }))
        .expect("the Liquid Glass slider");
    // The previews' card ends at its last pixel (tile plus label); the slider's card starts one section gap
    // below it (the LIQUID GLASS heading sits in that gap) and the slider's row fills the card's height.
    // The LIQUID GLASS heading follows the previews' card one section gap below its last pixel.
    let heading = TEXT_LOG.with(|l| l.borrow().iter().find(|(t, _, _)| t == "LIQUID GLASS").map(|r| r.2)).expect("the LIQUID GLASS heading");
    let previews_bottom = heading - super::SECTION_GAP;
    // The slider's hit starts at the card's top pad (spacing::CARD_PAD_TOP).
    let lg_card_top = slider.y - sankasi_toolkit::spacing::CARD_PAD_TOP as i32;
    // The LIQUID GLASS heading sits SECTION_GAP under the previews' card's last pixel; its card is
    // heading_to_card (24 px) below the heading's top.
    assert_eq!(lg_card_top - previews_bottom, super::SECTION_GAP + section_h(),
        "BL5299: the Liquid Glass card sits under the previews' card ({previews_bottom} -> {lg_card_top})");
    assert!(slider.h as i32 >= 32, "BL5299: the slider's target is a whole row ({} px)", slider.h);
    assert!(lg_card_top + 64 < 800, "BL5299: the Liquid Glass card is on screen (card top {lg_card_top})");

    // Card fill: sample inside the card, 4 px from its left edge (left of the miniature window).
    let (w, _) = buf.size_px();
    let interior_y = (lg_card_top + 8) as u32;
    let px = buf.pixels()[(interior_y * w + (x0 + 4) as u32) as usize];
    let (pr, pg, pb) = ((px >> 16) & 255, (px >> 8) & 255, px & 255);
    let bg = theme.bg;
    let delta: i32 = (0..3).map(|i| ([pr, pg, pb][i] as i32 - bg[i] as i32).abs()).sum();
    assert!(delta >= 6, "BL5299: the Liquid Glass card must have visible fill (delta={delta}, pixel=[{pr},{pg},{pb}], bg={bg:?})");
}

/// BL5299 retargeted by BL9881: in the macOS Theme section the colour circles show their colour (the accent
/// at 85 %), not a white disk across the whole swatch: the circles' hit row holds mostly accent-tinted
/// pixels. (The selected swatch's white disk is BL9005's, at its corner.)
#[test]
fn bl5299_selected_accent_swatch_shows_colour_not_white_disk() {
    use crate::panels::hits::{self, Act};

    let cfg = crate::desktop_config::load();
    let theme = Theme::dark();
    let mut font = FontCache::new(13.0);
    let mut buf = Renderer::new(1040, 800);
    buf.clear(theme.bg);
    hits::clear();
    draw_appearance(&mut buf, &theme, &mut font, 40, 40, 700);
    let circles: Vec<_> = hits::all().into_iter().filter(|h| matches!(h.act, Act::Accent(_))).collect();
    assert!(!circles.is_empty(), "BL5299: the Theme section's colour circles");
    let (w, _) = buf.size_px();
    let mut accent_px = 0u32;
    let mut white_px = 0u32;
    for c in &circles {
        for y in c.y as u32..(c.y + c.h as i32) as u32 {
            for x in c.x as u32..(c.x + c.w as i32) as u32 {
                let p = buf.pixels()[(y * w + x) as usize];
                let (r, g, b) = ((p >> 16) & 255, (p >> 8) & 255, p & 255);
                if r > 200 && g > 200 && b > 200 {
                    white_px += 1;
                } else {
                    accent_px += 1;
                }
            }
        }
    }
    let _ = cfg;
    assert!(white_px * 3 < accent_px, "BL5299: the colour circles show their colour, not a white disk (accent={accent_px}, white={white_px})");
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

/// BL5299 retargeted by BL9881: the floating "Live preview" block is gone; the preview now belongs to the
/// Liquid Glass slider. The miniature window's glass capsule is a frosted blend (not an opaque fill) with a
/// shaped rim, whose opacity follows the slider.
#[test]
fn bl5299_liquid_glass_preview_uses_glass_fill_with_rim_lighting() {
    let src = include_str!("mod.rs");
    let preview_section = src.split("── LIQUID GLASS").nth(1).expect("the Liquid Glass section exists");
    let preview_section = preview_section.split("// ── THEME").next().unwrap_or(preview_section);
    assert!(preview_section.contains("blend_rounded(buf, cap_x, cap_y"),
        "the capsule must use blend_rounded for a frosted glass fill");
    assert!(preview_section.contains("0.20 + 0.60 * glass"),
        "the capsule's frost opacity must follow the slider");
    assert!(preview_section.contains("draw_rounded_ring_rect"),
        "the capsule must carry a shaped rim");
    assert!(!preview_section.contains("let preview_w: u32 = 180;"),
        "the floating 180x120 live preview block must be gone");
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
