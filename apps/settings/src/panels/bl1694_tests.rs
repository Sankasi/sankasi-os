//! BL4392: the Wallpaper gallery is unpaginated — all thumbnails are laid out in one
//! scrolling grid. This replaces the old BL3927/BL1694 pager-positioning tests.
use super::*;

/// BL4392: with 60 wallpapers the gallery renders every entry in a single scrolling grid
/// and registers no pager hit zones at any window height.
#[test]
fn bl4392_unpaginated_grid_renders_all_entries_without_a_pager() {
    let dir = std::env::temp_dir().join(format!("bl4392-{}-{:?}", std::process::id(), std::thread::current().id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join("backgrounds")).unwrap();
    crate::tenv::set_var("HOME", &dir);
    crate::tenv::set_var("XDG_CONFIG_HOME", dir.join("config"));
    crate::tenv::set_var("XDG_DATA_HOME", &dir);
    crate::tenv::set_var("SANKASI_WALLPAPER_DIR", &dir);
    for i in 0..60 {
        image::RgbImage::from_fn(64, 36, |x, y| image::Rgb([(i * 4) as u8, 90 + y as u8, 40 + x as u8])).save(dir.join(format!("backgrounds/photo-{i:02}.png"))).unwrap();
    }
    wp::set_page_override(None);
    let entries = wp::entries_in(&[dir.clone(), dir.join("backgrounds")], Some(&dir.join("backgrounds")));
    OUTPUTS.with(|o| *o.borrow_mut() = (std::time::Instant::now(), vec!["eDP-1".into()]));
    let theme = Theme::dark();
    for height in [700u32, 900, 1100] {
        let mut frame = Renderer::new(1000, height);
        frame.clear(theme.bg);
        hits::clear();
        draw_content(&mut frame, &theme, &mut FontCache::new(13.0), 272, 60, 700, 0, "", &entries);
        let all = hits::all();
        assert!(
            all.iter().all(|h| !matches!(h.act, Act::WpPage(_))),
            "height {height}: BL4392 unpaginated gallery must not register pager hit zones"
        );
        let tiles: Vec<_> = all.iter().filter(|h| matches!(h.act, Act::Wallpaper(_))).collect();
        assert!(tiles.len() >= 60, "height {height}: all 60 wallpapers must be in the grid, got {}", tiles.len());
    }
    wp::set_page_override(None);
}
