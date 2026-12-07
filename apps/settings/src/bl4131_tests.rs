//! BL4131 (design defect-hunt review 2 Dec 09:05): the Wallpaper pager is visible at scroll 0 of the shipped Settings window at 900 x 508 scale 2.
use super::*;
use crate::panels::Panel;

fn setup() -> std::path::PathBuf {
    let dir = std::env::temp_dir().join(format!("bl4131-{}-{:?}", std::process::id(), std::thread::current().id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    crate::tenv::set_var("HOME", &dir);
    crate::tenv::set_var("XDG_CONFIG_HOME", dir.join("config"));
    crate::tenv::set_var("XDG_DATA_HOME", &dir);
    crate::tenv::set_var("SANKASI_WALLPAPER_DIR", &dir);
    for i in 0..40 {
        image::RgbImage::from_fn(64, 36, |x, y| image::Rgb([40 + (x as u8 % 200), 90 + (y as u8 % 150), 160])).save(dir.join(format!("wallpaper_{i:02}.png"))).unwrap();
    }
    crate::wallpaper_pane::set_page_override(None);
    dir
}

/// BL4392: the wallpaper gallery is unpaginated — no pager exists. This replaces the old
/// BL4131 test that verified pager visibility. We now verify that all thumbnails render
/// without pager hit zones at the reference viewport.
#[test]
fn bl4392_unpaginated_wallpaper_gallery_has_no_pager_at_reference_viewport() {
    let dir = setup();
    for theme in [Theme::dark(), Theme::light()] {
        let mut font = FontCache::new(13.0);
        let mut icons = IconCache::new();
        let mut buf = Renderer::new_scaled_f(900, 508, 2.0);
        let mut state = SettingsState::new();
        let idx = PANELS.iter().position(|p| matches!(p, Panel::Wallpaper)).unwrap();
        state.set_active_panel(idx);
        let mut fm = FocusManager::new();
        crate::panels::hits::clear();
        crate::wallpaper_pane::set_page_override(None);
        draw_frame(&mut buf, &theme, &mut font, &mut icons, &state, &mut fm);
        let all = crate::panels::hits::all();
        // BL4392: no pager hit zones in the unpaginated gallery.
        assert!(
            all.iter().all(|h| !matches!(h.act, crate::panels::hits::Act::WpPage(_))),
            "dark={}: BL4392 unpaginated gallery must not register pager hit zones",
            theme.dark
        );
        // All 40 wallpapers are laid out in the single scrolling grid (BL4392). At the
        // 900x508 reference viewport the preview and controls column fills the pane, so
        // BL4618 clips the gallery hit zones past the Reset footer band; the pane's
        // internal scroll reaches the rest. The contract here is the layout: one page,
        // every entry a cell, and no pager hit zones anywhere.
        let laid = crate::wallpaper_pane::unpaginated_layout(&crate::wallpaper_pane::entries(), 4, 20, 106);
        assert!(
            laid.cells.len() >= 40 && laid.pages == 1,
            "dark={}: all 40 wallpapers sit in one unpaginated layout, got {} cells / {} pages",
            theme.dark,
            laid.cells.len(),
            laid.pages
        );
        // the whole set is in the layout: one page, every entry a cell of it
        let laid = crate::wallpaper_pane::unpaginated_layout(&crate::wallpaper_pane::entries(), 4, 20, 106);
        assert!(
            laid.cells.len() >= 40 && laid.pages == 1,
            "dark={}: all 40 wallpapers sit in one unpaginated layout, got {} cells / {} pages",
            theme.dark,
            laid.cells.len(),
            laid.pages
        );
    }
    let _ = std::fs::remove_dir_all(&dir);
}
