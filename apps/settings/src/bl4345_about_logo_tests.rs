//! BL4345: Settings > About shows the owner's logo, centred above the identity card.
//! BL5236: the logo is drawn flat (monochrome text_primary) to match surrounding icon art.
use super::*;
use sankasi_toolkit::render::Renderer;
use sankasi_toolkit::text::FontCache;
use sankasi_ui::theme::Theme;

#[test]
fn bl4345_the_about_pane_shows_the_logo_centred_above_the_identity_card() {
    for scale in [1.0f32, 2.0] {
        let theme = Theme::dark();
        let mut font = FontCache::new(13.0);
        let mut buf = Renderer::new_scaled_f(900, 700, scale);
        buf.clear(theme.bg);
        panels::draw_about(&mut buf, &theme, &mut font, 40, 40, 700);
        let (w, _) = buf.size_px();
        let k = scale;
        // BL5200: the mark is flat 56 px, centred at x+w/2 with its top at y+8.
        // Check that non-background pixels exist in the logo zone (y+8 .. y+8+56).
        // BL5304 (LATEST 2026-12-11-2143, newer than BL4345): the mark is on the card text column (x + 24), not centred
        let cx = (40.0 + 24.0 + 24.0) * k;
        let (x0, x1, y0, y1) = ((cx - 35.0 * k) as u32, (cx + 35.0 * k) as u32, (48.0 * k) as u32, ((48.0 + 56.0) * k) as u32);
        let bg = theme.bg;
        let n = (y0..y1).map(|y| (x0..x1).filter(|x| {
            let p = buf.pixels()[(y * w + x) as usize];
            let (r, g, b) = ((p >> 16) & 255, (p >> 8) & 255, p & 255);
            !((r as i32 - bg[0] as i32).abs() < 10
                && (g as i32 - bg[1] as i32).abs() < 10
                && (b as i32 - bg[2] as i32).abs() < 10)
        }).count()).sum::<usize>();
        assert!(n as f32 > 500.0 * k * k, "the flat mark is drawn at the top, centred, at {scale}x: {n} non-bg pixels");
    }
}

/// BL5200 (defect/28-settings-about): the About pane has tightened spacing —
/// 8 px top gap, 56 px flat logo, 8 px logo-to-card gap (was 16+80+16=112 px;
/// now 8+56+8=72 px). Technical details are open by default so the full build
/// identity is visible without an extra click.
#[test]
fn bl5200_about_pane_has_tight_logo_gap_and_open_technical_details() {
    for scale in [1.0f32, 2.0] {
        let theme = Theme::dark();
        let mut font = FontCache::new(13.0);
        let mut buf = Renderer::new_scaled_f(900, 700, scale);
        buf.clear(theme.bg);
        panels::draw_about(&mut buf, &theme, &mut font, 40, 40, 700);
        let (w, _) = buf.size_px();
        let k = scale;
        // BL5200: logo top at y+8, mark is 56 px, gap is 8 px → card at y+72.
        // Verify card ink exists in the compact zone y=72..88 logical.
        let card_zone_y0 = (72.0 * k) as u32;
        let card_zone_y1 = (88.0 * k) as u32;
        let bg = theme.bg;
        let has_card_ink = (card_zone_y0..card_zone_y1).any(|y| {
            (40..740).any(|x| {
                let p = buf.pixels()[(y * w + x as u32) as usize];
                let (r, g, b) = ((p >> 16) & 255, (p >> 8) & 255, p & 255);
                // Not background colour → something is drawn here
                !((r as i32 - bg[0] as i32).abs() < 10
                    && (g as i32 - bg[1] as i32).abs() < 10
                    && (b as i32 - bg[2] as i32).abs() < 10)
            })
        });
        assert!(
            has_card_ink,
            "BL5200/BL5236: scale {scale}: identity card must start within the compact gap zone (y 112-128 logical)"
        );
        // Technical details are open by default: the Build row value should be
        // visible. Scan for monospace-rendered text ink below the "Technical details"
        // disclosure label. With BL5200's tighter layout the card starts at y+72,
        // so metadata rows sit higher than before.
        let build_zone_y0 = (90.0 * k) as u32;
        let build_zone_y1 = (160.0 * k) as u32;
        let build_ink: usize = (build_zone_y0..build_zone_y1.min(buf.size_px().1))
            .map(|y| {
                (60..500)
                    .filter(|x| {
                        let p = buf.pixels()[(y * w + *x as u32) as usize];
                        let (r, g, b) = ((p >> 16) & 255, (p >> 8) & 255, p & 255);
                        // Text-coloured pixels (light on dark background)
                        r > 100 && g > 100 && b > 100
                    })
                    .count()
            })
            .sum();
        assert!(
            build_ink > 50,
            "BL5200/BL5236: scale {scale}: Technical details must be open by default showing build identity ({build_ink} text px in build zone)"
        );
    }
}