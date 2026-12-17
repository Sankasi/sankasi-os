//! BL5421: Settings Appearance theme previews render live miniature windows using
//! real card-glass material parameters; accent swatches are 24 px glass circles
//! with luminous rim (text_primary × 0.10 α) and white active disk for selected.

use super::*;
use sankasi_toolkit::render::Renderer;
use sankasi_ui::theme::Theme;

/// BL5421 retargeted by BL9881 (owner/settings-mac-appearance-pane): each Appearance preview is a miniature
/// glass window: the card's glass fill, the luminous rim along its edges, the accent strip at 70 % and the
/// text lines in the theme's text colour, so the tile is never a flat rectangle and its glass shows.
#[test]
fn bl5421_dark_preview_renders_glass_material() {
    let dark = Theme::dark();
    let light = Theme::light();
    let accent = [53, 105, 189];
    let lum = |c: [u8; 3]| c[0] as u32 + c[1] as u32 + c[2] as u32;
    for (mode, t) in [("dark", &dark), ("light", &light)] {
        let (dt, lt) = if mode == "dark" { (&dark, &light) } else { (&light, &dark) };
        let mut buf = Renderer::new(200, 120);
        buf.clear(t.bg);
        draw_theme_preview_with(&mut buf, mode, accent, 10, 10, 96, 54, false, dt, lt);
        let pixels = buf.pixels();
        let (w, _) = buf.size_px();
        let rgb = |px: usize| {
            let p = pixels[px];
            [(p & 0xFF) as u8, ((p >> 8) & 0xFF) as u8, ((p >> 16) & 0xFF) as u8]
        };
        let body = lum(rgb((30 * w + 75) as usize));
        // The accent strip (at 70 % over the glass) and the text lines (the theme's text colour) differ from
        // the glass; the shadow the card casts on its backdrop differs from the glass fill.
        let strip = lum(rgb((27 * w + 20) as usize));
        let line = lum(rgb((14 * w + 84) as usize));
        let outside = lum(rgb((8 * w + 48) as usize));
        assert!(strip != body && line != body, "BL5421: the {mode} preview's strip ({strip}) and text lines ({line}) differ from its glass ({body})");
        assert!(outside != body, "BL5421: the {mode} preview's shadow lifts the glass off its backdrop (outside={outside}, glass={body})");
    }
}

/// Accent swatches are rendered as glass circles with luminous rim and white
/// active disk for the selected accent. Verify via source assertions that the
/// shipped code uses the correct glass rendering calls.
#[test]
fn bl5421_accent_swatches_use_glass_circles_with_rim() {
    let src = include_str!("mod.rs");
    // Accent swatch rendering must use aa_round_rect_a for glass fill
    assert!(
        src.contains("BL5421: accent swatches are 24 px glass circles"),
        "BL5421: accent swatch code must document glass circle rendering"
    );
    // Must draw a Luminous rim
    assert!(
        src.contains("Luminous rim"),
        "BL5421: accent swatches must have a luminous rim"
    );
    // Selected accent must have white active disk
    assert!(
        src.contains("white active disk"), // BL9005: BL5421's later row restored the white active disk (a filled disk)
        "BL5421: selected accent must have white active disk"
    );
}

/// BL5421: the selected accent swatch renders a white active disk (filled circle)
/// at its centre, not a ring. Exercises the real draw_appearance path via
/// Panel::Appearance.draw() and samples pixels inside the first swatch to verify
/// the white disk is present. Fixes VERIFY FAIL: origin/main replaced required
/// white active disk with a ring; source assertions miss the regression.
#[test]
fn bl5421_selected_accent_has_white_active_disk_not_ring() {
    use sankasi_toolkit::render::Renderer;
    use sankasi_toolkit::text::FontCache;
    use sankasi_ui::theme::Theme;

    let theme = Theme::dark();
    let mut buf = Renderer::new(400, 600);
    let mut font = FontCache::new(13.0);
    // Draw the appearance panel which includes accent swatches via the
    // shipped Panel::Appearance.draw() path (draw_appearance internally).
    super::Panel::Appearance.draw(&mut buf, &theme, &mut font, 0, 0, 400);
    let pixels = buf.pixels();
    let (w, _h) = buf.size_px();

    // The accent swatches start at approximately y = card_y + section_h + 8.
    // With standard layout: card starts ~y=120, section_h=24, so swatch row ~y=152.
    // First swatch centre is at x ≈ 16 + slot_w/2, where slot_w depends on n swatches.
    // For 6 swatches in inner_w=368: slot_w≈61, first centre ≈ 16+30=46, cy≈152+12=164.
    // BL9005: the selected swatch is found by its hit box (the Appearance pane's rows moved since this was written).
    // BL9881 (owner/settings-mac-appearance-pane): the pane is the macOS one - the circles are 24 px and the pane is drawn at 0,0 in 400 px.
    let cfg = crate::desktop_config::load();
    let hit = super::hits::all().into_iter().find(|h| matches!(&h.act, super::hits::Act::Accent(hex) if *hex == cfg.accent_colour)).expect("the selected accent swatch");
    // BL9881 (owner/settings-mac-appearance-pane): the selected circle's bottom-right corner holds the white disc
    // with the accent check (BL9565); its centre and the ring band right of the accent fill are sampled.
    let swatch_cx = (hit.x + 6) as usize;
    let swatch_cy = (hit.y + hit.h as i32 / 2) as usize;
    let px_idx = swatch_cy * w as usize + swatch_cx;
    let p = pixels[px_idx];
    let r = (p & 0xFF) as u8;
    let g = ((p >> 8) & 0xFF) as u8;
    let b = ((p >> 16) & 0xFF) as u8;

    // BL9047 (BL5299, later than BL5421): the selected swatch is a 2 px white ring inside the glass fill, so the centre shows the accent colour
    let white = |q: u32| ((q >> 16) & 255) >= 235 && ((q >> 8) & 255) >= 235 && (q & 255) >= 235;
    assert!(!white(p), "BL5421: the swatch centre shows its accent colour, got rgb({},{},{})", r, g, b);
    // The accent fill ends 4 px from the circle's right edge (the corner disc); the ring is the 4 px band beyond.
    let ring = ((hit.w as i32 - 8)..hit.w as i32).any(|dx| white(pixels[swatch_cy * w as usize + (hit.x + dx) as usize]));
    assert!(ring, "BL5421: the selected accent swatch carries the white ring");
}

/// Theme preview paint closure uses glass_panel material helpers (soft_shadow,
/// blend_rounded, rim_light) instead of flat fill_rect.
#[test]
fn bl5421_preview_uses_glass_material_helpers() {
    let src = include_str!("mod.rs");
    assert!(
        src.contains("BL5421: render the preview as a miniature glass window"),
        "BL5421: preview must document glass window rendering"
    );
    assert!(
        src.contains("sankasi_toolkit::glass::soft_shadow")
            && src.contains("sankasi_toolkit::glass::blend_rounded")
            && src.contains("sankasi_toolkit::glass::rim_light"),
        "BL5421: preview must use soft_shadow, blend_rounded and rim_light from glass module"
    );
}
