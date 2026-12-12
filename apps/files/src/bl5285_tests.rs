//! BL5285: Finder-style sidebar — 28 px rows with 16×16 flat symbols,
//! list view 16 px icons and 28 px rows per docs/design/files-icons.md §3.2/§4.1.

#[cfg(test)]
mod tests {
    use crate::sidebar::{Sidebar, STANDARD_ROW_H};
    use crate::view::LIST_ROW_H;
    use sankasi_toolkit::icons::IconCache;
    use sankasi_toolkit::render::Renderer;
    use sankasi_ui::theme::Theme;

    /// BL5285 §3.2 / BL5291: sidebar row height is 36 px (restored from the
    /// original 28 px spec so the Home strip is not shallow). The shipped
    /// constant is authoritative; this test guards against accidental revert.
    #[test]
    fn bl5285_sidebar_row_height_is_28() {
        assert_eq!(STANDARD_ROW_H, 28,
            "BL5285: sidebar row must be 28 px per files-icons spec §3.2 (Finder-style)");
    }

    /// BL5285 §4.1: list row height matches sidebar at 28 px for consistent scanning rhythm.
    #[test]
    fn bl5285_list_row_height_matches_sidebar() {
        assert_eq!(LIST_ROW_H, 28, "BL5285: list row must be 28 px to match sidebar per spec §4.1");
    }

    /// BL5285 §3.2/§4.1: sidebar and list render without panic at the new geometry.
    #[test]
    fn bl5285_sidebar_and_list_render_at_new_geometry() {
        let theme = Theme::dark();
        let mut font = sankasi_toolkit::text::FontCache::new(13.0);
        let mut icons = IconCache::new();
        let sidebar_w = 220u32;
        let h = 400u32;

        // Sidebar renders at 28 px row height without panic.
        let mut buf = Renderer::new(sidebar_w, h);
        buf.clear(theme.bg);
        let sb = Sidebar::new();
        sb.draw(&mut buf, &theme, &mut font, &mut icons, 0, sidebar_w, None);

        // Verify at least one row's worth of pixels is painted below the section header zone.
        let pixels = buf.pixels();
        let w = sidebar_w;
        let row_y = 40u32; // well past section headers
        let bg_packed: u32 = ((theme.bg[0] as u32) << 16) | ((theme.bg[1] as u32) << 8) | (theme.bg[2] as u32);
        let mut has_content = false;
        for x in 12..(w - 12) {
            let idx = (row_y * w + x) as usize;
            if idx < pixels.len() && pixels[idx] != bg_packed {
                has_content = true;
                break;
            }
        }
        assert!(has_content, "BL5285: sidebar must paint row content at 28 px geometry");
    }
}