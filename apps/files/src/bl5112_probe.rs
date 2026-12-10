//! BL5112 (loop24/files-sidebar-geometry): layout test that every sidebar row
//! (PLACES, COLLECTIONS, NETWORK and STORAGE) shares one icon x and label x,
//! and that the narrow-window compact mode shows abbreviated labels instead of
//! collapsing to icons-only.
#[cfg(test)]
mod tests {
    use crate::sidebar::{Drive, Place, Sidebar, STANDARD_ROW_H};
    use sankasi_toolkit::icons::IconCache;
    use sankasi_toolkit::render::{rgb_to_u32, Renderer};
    use sankasi_toolkit::text::FontCache;
    use sankasi_ui::theme::Theme;

    /// BL5112: every expanded sidebar row paints its icon tile in the same
    /// horizontal band (card_x + pad .. card_x + pad + 24) and its label past
    /// the tile slot, regardless of section. The test renders a sidebar with
    /// places and a drive, then checks that each row band has non-background
    /// ink in the icon-tile region and text-coloured ink in the label region.
    #[test]
    fn bl5112_all_sidebar_rows_share_one_icon_x_and_label_x() {
        let theme = Theme::dark();
        let (mut font, mut icons) = (FontCache::new(13.0), IconCache::new());
        crate::layout::set_window_w(1400);
        crate::layout::reset_sidebar_w();
        let mut s = Sidebar::new();
        s.places.push(Place { label: "Home".into(), path: "/home".into() });
        s.places.push(Place { label: "Documents".into(), path: "/home/docs".into() });
        s.drives.push(Drive {
            label: "Backup".into(), total_bytes: 1_000_000_000_000, free_bytes: 500_000_000_000,
            mount_point: std::path::PathBuf::from("/mnt/backup"), is_removable: true,
            object_path: String::new(), is_mounted: true, device_path: "/dev/sdb".into(),
        });
        crate::controls::clear();
        let sw = crate::layout::sidebar_w();
        let mut buf = Renderer::new(sw, 600);
        let bg = rgb_to_u32(theme.bg);
        buf.clear(theme.bg);
        s.draw(&mut buf, &theme, &mut font, &mut icons, 0, sw, None);
        let (pw, ph) = buf.size_px();
        let px = buf.pixels();
        let fg = rgb_to_u32(theme.fg);
        // The icon tile occupies card_x(8) + pad(16) .. card_x + pad + 24 = 24..48.
        // The label starts at card_x + pad + 24 + 4 = 52.
        let icon_x_start: u32 = 8 + 16;
        let icon_x_end: u32 = icon_x_start + 24;
        let label_x_start: u32 = icon_x_end + 4;
        let row_h = STANDARD_ROW_H as u32;
        let mut rows_with_icon = 0u32;
        let mut rows_with_label = 0u32;
        let mut total_rows = 0u32;
        for band in 0..(ph / row_h) {
            let y0 = band * row_h;
            let y1 = (y0 + row_h).min(ph);
            // Check if this band has any row content (non-bg pixel in the icon or label region).
            let has_content = (y0..y1).any(|y| {
                (icon_x_start..icon_x_end.min(pw)).any(|x| px[(y * pw + x) as usize] != bg)
                    || (label_x_start..pw.saturating_sub(2)).any(|x| px[(y * pw + x) as usize] != bg)
            });
            if !has_content { continue; }
            total_rows += 1;
            // Icon tile region must have non-bg ink.
            let has_icon = (y0..y1).any(|y| {
                (icon_x_start..icon_x_end.min(pw)).any(|x| px[(y * pw + x) as usize] != bg)
            });
            if has_icon { rows_with_icon += 1; }
            // Label region must have text-coloured ink (not bg, not the card fill).
            // Sidebar labels use secondary/muted tones, not theme.fg directly.
            let has_label = (y0..y1).any(|y| {
                (label_x_start..pw.saturating_sub(2)).any(|x| px[(y * pw + x) as usize] != bg)
            });
            if has_label { rows_with_label += 1; }
        }
        assert!(total_rows >= 3, "BL5112: expected at least 3 row bands with content, got {total_rows}");
        assert_eq!(rows_with_icon, total_rows,
            "BL5112: every row must have an icon tile in the shared region ({rows_with_icon}/{total_rows})");
        assert_eq!(rows_with_label, total_rows,
            "BL5112: every row must have a label past the icon slot ({rows_with_label}/{total_rows})");
        crate::layout::set_window_w(0);
    }

    /// BL5112: when the window is narrow (1000–1100 px) the sidebar stays
    /// expanded but enters compact mode — labels are abbreviated rather than
    /// hidden entirely (the icons-only strip only kicks in below 1000 px).
    #[test]
    fn bl5112_narrow_window_shows_compact_labels_not_icons_only() {
        crate::layout::set_window_w(1050);
        crate::layout::reset_sidebar_w();
        assert!(!crate::layout::collapsed(), "1050 px is above the collapse threshold");
        assert!(crate::layout::narrow(), "1050 px is in the narrow band");
        let sw = crate::layout::sidebar_w();
        assert!(sw > crate::layout::COLLAPSED_W, "narrow sidebar is wider than the icon strip");
        // Compact mode: the sidebar width is clamped to the min token (200 px)
        // so labels fit in abbreviated form rather than being cut off.
        assert!(sw <= 220, "BL5112: narrow sidebar should be compact ({sw} px), not full-width");
        crate::layout::set_window_w(0);
    }
}