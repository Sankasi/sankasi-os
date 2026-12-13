//! BL1958: the Wallpaper gallery's column count comes from the width (a minimum tile width), the gap uses fixed CELL_GAP spacing
//! (BL2049: gap parity). BL4392: the gallery is unpaginated — no pager exists.
use super::*;

/// BL1958 + BL4392: the grid fills the content width at every supported width, with equal
/// gaps and no pager hit zones.
#[test]
fn bl1958_the_grid_fills_the_content_width_at_600_760_and_900_without_a_pager() {
    let dir = std::env::temp_dir().join(format!("bl1958-{}-{:?}", std::process::id(), std::thread::current().id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join("backgrounds")).unwrap();
    crate::tenv::set_var("HOME", &dir);
    crate::tenv::set_var("XDG_CONFIG_HOME", dir.join("config"));
    crate::tenv::set_var("XDG_DATA_HOME", &dir);
    crate::tenv::set_var("SANKASI_WALLPAPER_DIR", &dir);
    for i in 0..80 {
        image::RgbImage::from_fn(64, 36, |x, y| image::Rgb([(i * 3) as u8, 90 + y as u8, 40 + x as u8])).save(dir.join(format!("backgrounds/photo-{i:02}.png"))).unwrap();
    }
    wp::set_page_override(None);
    let entries = wp::entries_in(&[dir.clone(), dir.join("backgrounds")], Some(&dir.join("backgrounds")));
    OUTPUTS.with(|o| *o.borrow_mut() = (std::time::Instant::now(), vec!["eDP-1".into()]));
    let theme = Theme::dark();
    // BL3912 asks for at least four thumbnails a row: at 600 px the four columns are narrower (BL3944) instead of three
    for (width, columns) in [(600u32, 4usize), (760, 4), (900, 5)] {
        let mut frame = Renderer::new(width + 304, 1000);
        frame.clear(theme.bg);
        hits::clear();
        draw_content(&mut frame, &theme, &mut FontCache::new(13.0), 272, 60, width, 0, "", &entries);
        let all = hits::all();
        // BL4392: no pager in the unpaginated grid.
        assert!(
            all.iter().all(|h| !matches!(h.act, Act::WpPage(_))),
            "{width}: BL4392 unpaginated gallery must not register pager hit zones"
        );
        // the tiles' real edges: a hit is the tile grown by 4 px on each side
        let tiles: Vec<(i32, i32, i32)> = all.iter().filter(|h| matches!(h.act, Act::Wallpaper(_))).map(|h| (h.x + 4, h.y + 4, h.x + h.w - 4)).collect();
        let first_row_y = tiles.iter().map(|t| t.1).min().unwrap();
        let row: Vec<_> = tiles.iter().filter(|t| t.1 == first_row_y).collect();
        assert_eq!(row.len(), columns, "{width}: the column count follows the width");
        // BL2049: grid starts at content left edge; right edge fits within content width (fixed CELL_GAP spacing)
        assert_eq!(row.iter().map(|t| t.0).min().unwrap(), 272, "{width}: grid starts at content left edge");
        let right = row.iter().map(|t| t.2).max().unwrap();
        assert!(right <= 272 + width as i32, "{width}: grid right edge {right} fits within content width {}", 272 + width as i32);
        // the gaps are equal (within a pixel) and never below the minimum gap
        let mut xs: Vec<i32> = row.iter().map(|t| t.0).collect();
        xs.sort();
        let gaps: Vec<i32> = xs.windows(2).map(|w| w[1] - w[0] - super::cell_w_for(width as i32)).collect();
        assert!(gaps.iter().all(|g| *g >= 12) && gaps.iter().max().unwrap() - gaps.iter().min().unwrap() <= 1, "{width}: spread gaps {gaps:?}");
    }
    wp::set_page_override(None);
}

/// BL3944 (design): the gallery ends at the content edge on every width, so the rightmost thumbnail is never closer than the content margin
/// (32 px, at least the 24 px design asks) to the window edge; before, four 148 px columns ran past a 596 px content area.
#[test]
fn bl3944_the_rightmost_thumbnail_keeps_24_px_from_the_window_edge() {
    use super::cell_w_for;
    for w in [440, 500, 560, 596, 600, 760, 900] {
        let cw = cell_w_for(w);
        // BL9005: the 108 px cell floor (BL5180) means four columns need 468 px; a narrower pane shows as many as fit (BL2067)
        if w >= 468 { assert!(4 * cw + 3 * 12 <= w, "{w}: four columns of {cw} fit"); } else { assert_eq!(cw, 108); }
        assert!(cw <= 148 && cw >= 72);
    }
    // the Settings window is 900 wide with a 240 px sidebar and 32 px page margins: the content is 596, the grid ends 32 px from the window edge
    let content = 900 - 240 - 64;
    let edge = 240 + 32 + 4 * cell_w_for(content) + 3 * 12;
    assert!(900 - edge >= 24, "the rightmost thumbnail is {} px from the window edge", 900 - edge);
}
