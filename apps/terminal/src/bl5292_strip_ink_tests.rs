//! BL5292 (defect/11-terminal, loop #42): the strip controls must share one ink family. The split
//! glyphs previously auto-picked black/white (BL9432) while the plus/search use the theme-derived
//! strip ink, so black split glyphs dominated and construction looked inconsistent. These tests
//! render the shipped frame and assert the split glyph and the plus glyph carry the SAME shared
//! strip ink (text_secondary pulled 80% toward text_primary), not pure black, in the dark theme.

#[cfg(test)]
mod tests {
    use crate::tabs::{self, TabManager};
    use crate::config::TermConfig;
    use crate::draw_frame;
    use sankasi_toolkit::render::{u32_to_rgb, Renderer};
    use sankasi_ui::theme::Theme;

    fn shared_ink(theme: &Theme) -> [u8; 3] {
        crate::titlerow::strip_glyph_ink(theme)
    }

    #[test]
    fn bl5292_split_and_plus_glyphs_share_one_theme_ink_not_black() {
        let theme = Theme::dark();
        let want = shared_ink(&theme);
        let mut tabs = TabManager::new_with_size(&TermConfig::default(), 900, 600);
        tabs.new_tab(&TermConfig::default());
        let scale = 2u32;
        let mut buf = Renderer::new_scaled(900, 600, scale);
        let mut font = sankasi_toolkit::text::FontCache::new(13.0);
        draw_frame(&mut buf, &theme, &mut font, &tabs);
        let (pw, _) = buf.size_px();
        let at = |x: f64, y: f64| u32_to_rgb(buf.pixels()[((y * scale as f64) as usize) * pw as usize + (x * scale as f64) as usize]);
        let near = |c: [u8; 3], t: [u8; 3]| (0..3).all(|k| (c[k] as i32 - t[k] as i32).abs() <= 40);

        // plus glyph: horizontal stroke at the new-tab capsule centre
        let (nx, ny, nw, nh) = tabs.new_tab_rect(900);
        let (cx, cy) = (nx + nw as i32 / 2, ny + nh as i32 / 2);
        let plus = at((cx - 3) as f64, cy as f64);
        assert!(near(plus, want), "plus glyph must carry the shared strip ink, got {plus:?} want {want:?}");
        assert!(plus != [0, 0, 0], "plus glyph must not be pure black");

        // split glyph: divider through the glyph middle
        let (x, y, bw, bh) = tabs::strip_button_rect(900, tabs::StripButton::SplitStacked);
        let gs = crate::STRIP_GLYPH as i32;
        let (gx, gy) = (x + (bw as i32 - gs) / 2, y + (bh as i32 - gs) / 2);
        let mid = (gs - 1) as f64 / 2.0;
        let split = at(gx as f64 + mid, gy as f64 + mid);
        assert!(near(split, want), "split glyph must carry the same shared strip ink as the plus, got {split:?} want {want:?}");
        assert!(split != [0, 0, 0], "split glyph must not be pure black in the dark theme");
    }
}
