/// BL4392: the wallpaper gallery is unpaginated — all thumbnails are laid out in one
/// scrolling grid. This replaces the old BL3927 pager-positioning tests.
#[cfg(test)]
mod bl3927_tests {
    use crate::panels::wallpaper::{draw_wallpaper, CELL_H, CELL_GAP, HEAD_H};
    use sankasi_toolkit::render::Renderer;
    use sankasi_toolkit::text::FontCache;
    use sankasi_ui::theme::Theme;

    /// BL4392: the unpaginated gallery renders visible content at typical heights
    /// without panicking, and registers no pager hit zones.
    #[test]
    fn bl4392_unpaginated_gallery_renders_without_a_pager() {
        let theme = Theme::dark();
        let mut font = FontCache::new(13.0);
        for h in [480u32, 700, 900] {
            let w: u32 = 800;
            let mut buf = Renderer::new(w, h);
            let bg = theme.token("panel").unwrap_or(theme.bg);
            buf.clear(bg);
            crate::panels::hits::clear();
            draw_wallpaper(&mut buf, &theme, &mut font, 0, 0, w);
            let bg_u32 = sankasi_toolkit::render::rgb_to_u32(bg);
            let non_bg = buf.pixels().iter().filter(|&&p| p != bg_u32).count();
            assert!(
                non_bg > 1000,
                "BL4392: wallpaper pane at {h} px must render visible content, got {non_bg} non-bg pixels"
            );
            assert!(
                crate::panels::hits::all().iter().all(|h| !matches!(h.act, crate::panels::hits::Act::WpPage(_))),
                "BL4392: unpaginated gallery at {h} px must not register pager hit zones"
            );
        }
    }

    /// BL3927: constants match spec values (PAGER_H retained for layout math even though
    /// the pager is no longer drawn).
    #[test]
    fn bl3927_constants_match_spec() {
        assert_eq!(CELL_H, 80, "BL4043 (design) superseded BL3927: the gallery thumbnails are 80 px");
        assert_eq!(CELL_GAP, 12, "BL3927: CELL_GAP must be 12 px");
        assert_eq!(HEAD_H, 30, "BL3927: HEAD_H must be 30 px");
    }
}