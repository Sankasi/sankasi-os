//! BL4751 (loop7/pc3-core-wallpaper-settings, P1): the selected collection
//! displays matching thumbnails or an explicit state message — a chosen
//! collection that holds no pictures never leaves a silent blank grid; the
//! gallery explains the fallback (and the normal grid, tab and heading keep
//! agreeing, BL4663/BL4733).

use super::*;
use crate::wallpaper_pane as wp;
use sankasi_toolkit::render::Renderer;
use sankasi_toolkit::text::FontCache;
use sankasi_ui::theme::Theme;

fn fixture() -> std::path::PathBuf {
    let dir = std::env::temp_dir().join(format!("bl4751-{}-{:?}", std::process::id(), std::thread::current().id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join("backgrounds")).unwrap();
    crate::tenv::set_var("HOME", &dir);
    crate::tenv::set_var("XDG_CONFIG_HOME", dir.join("config"));
    crate::tenv::set_var("XDG_DATA_HOME", &dir);
    crate::tenv::set_var("SANKASI_WALLPAPER_DIR", &dir);
    for name in ["dynamic-dusk.png", "sk-dusk-dark.png"] {
        image::RgbImage::from_fn(64, 36, |x, y| image::Rgb([40 + x as u8, 90 + y as u8, 160])).save(dir.join(name)).unwrap();
    }
    crate::system_info::set_wallpaper("sk-dusk-dark.png").unwrap();
    dir
}

/// A chosen collection with no pictures (Photos, none added) explains the
/// fallback in the note and shows the applied collection's thumbnails — no
/// blank grid.
#[test]
fn bl4751_empty_chosen_collection_says_so_and_shows_the_applied_thumbnails() {
    let dir = fixture();
    let entries = wp::entries_in(&[dir.clone()], None);
    let theme = Theme::dark();
    // the Photos tab (index 2) holds no pictures in this fixture
    wp::set_selected_group(Some(wp::group_index(wp::Group::Photos)));
    let mut buf = Renderer::new_scaled_f(900, 1000, 1.0);
    let mut font = FontCache::new(13.0);
    buf.clear(theme.bg);
    hits::clear();
    wallpaper::draw_content(&mut buf, &theme, &mut font, 272, 40, 596, 0, "", &entries);
    let labels = crate::panels::TEXT_LOG.with(|l| l.borrow().clone());
    assert!(
        labels.iter().any(|(t, _, _)| t.contains("no pictures") && t.contains("instead")),
        "BL4751: an empty chosen collection explains the fallback, got {:?}",
        labels.iter().map(|(t, _, _)| t).collect::<Vec<_>>()
    );
    // the grid is not blank: the applied collection's tiles are registered
    let tiles: Vec<_> = hits::all().into_iter().filter_map(|h| match h.act { Act::Wallpaper(f) => entries.iter().find(|e| e.file == f), _ => None }).collect();
    assert!(!tiles.is_empty(), "BL4751: no blank gallery remains");
    assert!(tiles.iter().all(|e| wp::group_index(e.group) == wp::group_index(wp::Group::Sankasi)),
        "BL4751: the fallback shows the applied collection's thumbnails");
    wp::set_selected_group(None);
    std::fs::remove_dir_all(dir).unwrap();
}

/// The applied-collection grid keeps matching thumbnails (no unexplained blank:
/// every Sankasi tile the grid lays out is the collection's own pictures).
#[test]
fn bl4751_selected_collection_displays_its_own_thumbnails() {
    let dir = fixture();
    let entries = wp::entries_in(&[dir.clone()], None);
    let theme = Theme::dark();
    wp::set_selected_group(None);
    let mut buf = Renderer::new_scaled_f(900, 1000, 1.0);
    let mut font = FontCache::new(13.0);
    buf.clear(theme.bg);
    hits::clear();
    wallpaper::draw_content(&mut buf, &theme, &mut font, 272, 40, 596, 0, "", &entries);
    let tiles: Vec<_> = hits::all().into_iter().filter_map(|h| match h.act { Act::Wallpaper(f) => entries.iter().find(|e| e.file == f), _ => None }).collect();
    assert!(!tiles.is_empty(), "BL4751: the selected collection shows thumbnails");
    assert!(tiles.iter().all(|e| wp::group_index(e.group) == wp::group_index(wp::Group::Sankasi)),
        "BL4751: the thumbnails belong to the selected (applied) collection");
    wp::set_selected_group(None);
    std::fs::remove_dir_all(dir).unwrap();
}
