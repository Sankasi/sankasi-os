//! BL2907: pane title face/baseline regression tests for the non-unified header.
//!
//! The bl994 pixel-comparison test still fails on Display at scale=2 non-unified:
//! extra ink appears under the baseline at x 297–310, y 33–37 (logical), outside
//! the title's own glyphs. Root cause is in the full draw_frame pipeline; isolated
//! diagnostics confirm draw_around_title and with_semibold produce correct output
//! when tested alone. This module provides targeted regression guards for the
//! header geometry while the full-pipeline fix remains open.

#[cfg(test)]
mod bl2907_tests {
    
    use crate::panels::Panel;
    use sankasi_toolkit::render::Renderer;
    use sankasi_toolkit::text::{draw_text_baseline, FontCache};
    use sankasi_ui::theme::Theme;

    /// BL2907: clear_semibold_cache produces fresh glyph rasterizations.
    /// After clearing, two successive with_semibold calls with the same size
    /// must produce identical output (cache was empty, both create fresh).
    #[test]
    fn bl2907_clear_semibold_cache_produces_consistent_output() {
        let theme = Theme::dark();
        let surface = theme.token("window").unwrap_or(theme.panel);
        let fg = theme.token("fg_strong").unwrap_or(theme.fg);
        let scale = 2.0f32;

        // First render after cache clear
        sankasi_toolkit::text::clear_semibold_cache();
        let mut frame_a = Renderer::new_scaled_f(900, 100, scale);
        frame_a.clear(surface);
        sankasi_toolkit::text::with_semibold(20.0, |f| {
            let base = 16 + f.ascent().round() as i32;
            draw_text_baseline(&mut frame_a, f, 300, base, "Display", fg);
        });

        // Second render after another cache clear
        sankasi_toolkit::text::clear_semibold_cache();
        let mut frame_b = Renderer::new_scaled_f(900, 100, scale);
        frame_b.clear(surface);
        sankasi_toolkit::text::with_semibold(20.0, |f| {
            let base = 16 + f.ascent().round() as i32;
            draw_text_baseline(&mut frame_b, f, 300, base, "Display", fg);
        });

        // Both frames must be pixel-identical
        assert_eq!(
            frame_a.pixels(),
            frame_b.pixels(),
            "BL2907: clear_semibold_cache must produce consistent glyph rasterizations"
        );
    }

    /// BL2907: draw_around_title does not overwrite title *glyph* pixels when called
    /// in isolation. The description text legitimately draws after the title and may
    /// have glyphs with negative xmin that extend leftward, but those are outside the
    /// title's own advance width. This test checks only the title glyph region.
    #[test]
    fn bl2907_draw_around_title_preserves_title_glyphs_in_isolation() {
        let theme = Theme::dark();
        let surface = theme.token("window").unwrap_or(theme.panel);
        let fg = theme.token("fg_strong").unwrap_or(theme.fg);
        let scale = 2.0f32;

        // Frame A: title only
        let mut frame_a = Renderer::new_scaled_f(900, 1080, scale);
        frame_a.clear(surface);
        let mut ref_font = FontCache::with_weight(20.0, 600);
        let base = (crate::layout::ROW_H - ref_font.line_height().ceil() as i32) / 2
            + ref_font.ascent().round() as i32;
        let title_w = ref_font.measure("Display").ceil() as i32;
        draw_text_baseline(
            &mut frame_a,
            &mut ref_font,
            crate::host::header::TITLE_X,
            base,
            "Display",
            fg,
        );

        // Frame B: title + draw_around_title
        let mut frame_b = Renderer::new_scaled_f(900, 1080, scale);
        frame_b.clear(surface);
        sankasi_toolkit::text::with_semibold(20.0, |f| {
            let b = (crate::layout::ROW_H - f.line_height().ceil() as i32) / 2
                + f.ascent().round() as i32;
            draw_text_baseline(
                &mut frame_b,
                f,
                crate::host::header::TITLE_X,
                b,
                "Display",
                fg,
            );
            crate::host::header::draw_around_title(
                &mut frame_b,
                &theme,
                Panel::Display,
                0,
                crate::layout::ROW_H,
                b,
                f.measure("Display").ceil() as i32,
                900,
            );
        });

        // Check only the title glyph region (TITLE_X .. TITLE_X + title_w + 2)
        // within the title glyphs' own band (y=16..ROW_H logical). BL5059 moved the
        // description onto its own line below the row, where it starts at TITLE_X;
        // pixels from the row bottom down belong to the description and are not
        // checked here.
        let stride = frame_a.size_px().0 as usize;
        let title_top_px = frame_a.px(16) as usize;
        // 26: below the title glyphs' descenders (baseline ~21), above the description's tallest
        // glyph (its baseline sits DESCRIPTION_LINE_DROP under the row).
        let title_bottom_px = frame_a.px(26) as usize;
        let title_start_px = frame_a.px(crate::host::header::TITLE_X) as usize;
        let title_end_px = frame_a.px(crate::host::header::TITLE_X + title_w + 2) as usize;
        let mut overwritten = 0usize;
        for py in title_top_px..title_bottom_px {
            for px in title_start_px..title_end_px {
                let n = py * stride + px;
                if frame_a.pixels()[n] != frame_b.pixels()[n] {
                    overwritten += 1;
                }
            }
        }
        assert_eq!(
            overwritten, 0,
            "BL2907: draw_around_title must not overwrite title glyph pixels in isolation \
             (got {} overwrites in title region x={}..{})",
            overwritten,
            crate::host::header::TITLE_X,
            crate::host::header::TITLE_X + title_w + 2,
        );
    }

    /// BL2907: with_semibold and FontCache::with_weight produce identical output
    /// for the same text at the same position. Guards against font cache divergence.
    #[test]
    fn bl2907_with_semibold_matches_fresh_font_cache() {
        let theme = Theme::dark();
        let surface = theme.token("window").unwrap_or(theme.panel);
        let fg = theme.token("fg_strong").unwrap_or(theme.fg);
        let scale = 2.0f32;

        sankasi_toolkit::text::clear_semibold_cache();
        let mut via_semibold = Renderer::new_scaled_f(900, 100, scale);
        via_semibold.clear(surface);
        sankasi_toolkit::text::with_semibold(20.0, |f| {
            let base = 16 + f.ascent().round() as i32;
            draw_text_baseline(&mut via_semibold, f, 300, base, "Display", fg);
        });

        let mut via_fresh = Renderer::new_scaled_f(900, 100, scale);
        via_fresh.clear(surface);
        let mut fresh_font = FontCache::with_weight(20.0, 600);
        let base = 16 + fresh_font.ascent().round() as i32;
        draw_text_baseline(&mut via_fresh, &mut fresh_font, 300, base, "Display", fg);

        assert_eq!(
            via_semibold.pixels(),
            via_fresh.pixels(),
            "BL2907: with_semibold must match FontCache::with_weight for identical input"
        );
    }
}