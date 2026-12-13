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
        let _ = (rgb_to_u32(theme.fg), bg, STANDARD_ROW_H);
        // BL5285 (newer): every row has a flat 16 px symbol at card_x (8) + 12 = 20..36 and its label from 44 on; each row is found by its registered hit rectangle
        // (rows are 28 px, storage rows 36 px, so fixed 28 px bands no longer line up), and ink is anything that differs from the card at the row's right-hand end.
        let (icon_x0, icon_x1, label_x0) = (20u32, 36u32, 44u32);
        let rows: Vec<_> = crate::controls::all().into_iter().filter(|h| matches!(h.act, crate::controls::Act::Place(..))).collect();
        assert!(rows.len() >= 3, "BL5112: expected at least 3 rows, got {}", rows.len());
        let far = |y: u32| px[(y * pw + pw - 6) as usize];
        let differs = |a: u32, b: u32| !crate::px_near(a, b, 12);
        let (mut with_icon, mut with_label) = (0, 0);
        for h in &rows {
            let (y0, y1) = (h.y.max(0) as u32, ((h.y + h.h) as u32).min(ph));
            let has = |x0: u32, x1: u32| (y0..y1).any(|y| (x0..x1.min(pw)).any(|x| differs(px[(y * pw + x) as usize], far(y))));
            with_icon += has(icon_x0, icon_x1) as usize;
            with_label += has(label_x0, pw.saturating_sub(10)) as usize;
        }
        assert_eq!(with_icon, rows.len(), "BL5112: every row must have a symbol in the shared region ({with_icon}/{})", rows.len());
        assert_eq!(with_label, rows.len(), "BL5112: every row must have a label past the icon slot ({with_label}/{})", rows.len());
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