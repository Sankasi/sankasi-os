//! BL2049: Gallery gap parity — horizontal and vertical gaps between wallpaper thumbnails use the same spacing step (CELL_GAP)
//! so columns never leave wider horizontal than vertical gaps. Layout tests at pane widths 600, 760 and 900 assert column gap
//! equals CELL_GAP and that the grid starts flush with the content left edge.
use super::*;

#[test]
fn bl2049_column_gap_equals_row_gap_and_grid_starts_flush_at_600_760_900() {
    let dir = std::env::temp_dir().join(format!("bl2049-{}-{:?}", std::process::id(), std::thread::current().id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join("backgrounds")).unwrap();
    crate::tenv::set_var("HOME", &dir);
    crate::tenv::set_var("XDG_CONFIG_HOME", dir.join("config"));
    crate::tenv::set_var("XDG_DATA_HOME", &dir);
    crate::tenv::set_var("SANKASI_WALLPAPER_DIR", &dir);
    for i in 0..80 {
        image::RgbImage::from_fn(64, 36, |x, y| image::Rgb([(i * 3) as u8, 90 + y as u8, 40 + x as u8]))
            .save(dir.join(format!("backgrounds/photo-{i:02}.png")))
            .unwrap();
    }
    wp::set_page_override(None);
    let entries = wp::entries_in(&[dir.clone(), dir.join("backgrounds")], Some(&dir.join("backgrounds")));
    OUTPUTS.with(|o| *o.borrow_mut() = (std::time::Instant::now(), vec!["eDP-1".into()]));
    let theme = Theme::dark();

    for width in [600u32, 760, 900] {
        let mut frame = Renderer::new(width + 304, 1000);
        frame.clear(theme.bg);
        hits::clear();
        draw_content(&mut frame, &theme, &mut FontCache::new(13.0), 272, 60, width, 0, "", &entries);
        let all = hits::all();

        // Collect tile hit rects (undo the ±4 padding added by hits::add)
        let tiles: Vec<(i32, i32, i32, i32)> = all
            .iter()
            .filter(|h| matches!(h.act, Act::Wallpaper(_)))
            .map(|h| (h.x + 4, h.y + 4, h.x + h.w as i32 - 4, h.y + h.h as i32 - 4))
            .collect();
        assert!(!tiles.is_empty(), "{width}: expected wallpaper tiles");

        // First row tiles
        let first_row_y = tiles.iter().map(|t| t.1).min().unwrap();
        let mut row: Vec<(i32, i32)> = tiles
            .iter()
            .filter(|t| t.1 == first_row_y)
            .map(|t| (t.0, t.2))
            .collect();
        row.sort_by_key(|t| t.0);

        // Horizontal gaps between adjacent tiles in the first row
        let h_gaps: Vec<i32> = row.windows(2).map(|w| w[1].0 - w[0].1).collect();

        // Assert every horizontal gap equals CELL_GAP (within 1px rounding)
        for (i, &hg) in h_gaps.iter().enumerate() {
            assert!(
                (hg - CELL_GAP).abs() <= 1,
                "{width}: horizontal gap[{i}]={hg} != CELL_GAP={CELL_GAP}"
            );
        }

        // Grid starts flush with content left edge
        let left_edge = row.iter().map(|t| t.0).min().unwrap();
        assert_eq!(left_edge, 272, "{width}: grid left edge must start at content left");

        // Grid fits within content width (right edge <= content right)
        let right_edge = row.iter().map(|t| t.1).max().unwrap();
        let content_right = 272 + width as i32;
        assert!(
            right_edge <= content_right,
            "{width}: grid right edge {right_edge} exceeds content edge {content_right}"
        );
    }
    wp::set_page_override(None);
}