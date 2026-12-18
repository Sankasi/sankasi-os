//! BL10022 (owner/files-folder-colour): "List view shows folders in blue, other views show them in yellow". One blue folder in every view.

use crate::icon::{draw_entry_icon, draw_view_icon};
use crate::model::{Entry, FileModel};
use crate::view::{ContentView, ViewMode};
use sankasi_toolkit::icons::IconCache;
use sankasi_toolkit::render::Renderer;
use sankasi_toolkit::text::FontCache;
use sankasi_ui::theme::Theme;

fn rgb(p: u32) -> [u8; 3] {
    [(p >> 16) as u8, (p >> 8) as u8, p as u8]
}

/// A saturated amber/yellow pixel: the colour of the old folder artwork.
fn amber(c: [u8; 3]) -> bool {
    c[0] > 150 && c[1] > 90 && c[1] < c[0] && (c[2] as i32) < c[1] as i32 - 40
}

fn folder(path: std::path::PathBuf) -> Entry {
    Entry {
        name: path.file_name().unwrap().to_string_lossy().into_owned(), path, is_dir: true, size: 0,
        modified: std::time::SystemTime::UNIX_EPOCH, mime: "inode/directory".into(),
    }
}

#[test]
fn every_size_and_every_special_folder_is_the_folder_list_draws() {
    let home = std::path::PathBuf::from(crate::tenv::var("HOME").unwrap());
    for theme in [Theme::dark(), Theme::light()] {
        let blue = theme.icon_hue("blue").unwrap().0;
        for size in [16, 18, 24, 32, 48, 64, 128] {
            for e in [folder("/x/Projects".into()), folder(home.join("Documents")), folder(home.join("Downloads")), folder(home.join("Pictures"))] {
                let paint = |list: bool| {
                    let mut b = Renderer::new(140, 140);
                    b.clear(theme.panel);
                    let mut icons = IconCache::new();
                    let ok = if list {
                        draw_entry_icon(&mut b, &theme, &mut icons, &e.name, true, 4, 4, size, false)
                    } else {
                        draw_view_icon(&mut b, &theme, &mut icons, &e, 4, 4, size, theme.fg)
                    };
                    assert!(ok, "{} at {size} px draws nothing", e.name);
                    b.pixels().to_vec()
                };
                let (list, other) = (paint(true), paint(false));
                assert!(list == other, "{} at {size} px is another icon than in List", e.name);
                let solid = other.iter().filter(|&&p| rgb(p) == blue).count() as i32;
                assert!(solid > size * size / 3, "{} at {size} px is not the solid blue folder: {solid} px", e.name);
            }
        }
    }
}

#[test]
fn each_view_mode_paints_the_blue_folder_and_no_yellow_one() {
    let dir = tempfile::tempdir().unwrap();
    for n in ["Alpha", "Beta"] {
        std::fs::create_dir(dir.path().join(n)).unwrap();
    }
    let path = dir.path().to_str().unwrap();
    let mut model = FileModel::new();
    model.navigate_to(path);
    for theme in [Theme::dark(), Theme::light()] {
        let blue = theme.icon_hue("blue").unwrap().0;
        for mode in [ViewMode::List, ViewMode::Grid, ViewMode::Column, ViewMode::Tree, ViewMode::Gallery, ViewMode::Details] {
            let mut v = ContentView::new();
            v.mode = mode;
            v.columns.reset(dir.path(), false, None);
            let mut b = Renderer::new(1000, 600);
            b.clear(theme.panel);
            if mode == ViewMode::Column {
                v.columns.draw(&mut b, &theme, &mut FontCache::new(13.0), &mut IconCache::new(), 0, 0, 1000, 600);
            } else {
                v.draw(&mut b, &theme, &mut FontCache::new(13.0), &mut IconCache::new(), 0, 0, 1000, 600, model.entries(), "", path, None, None);
            }
            let (mut solid, mut yellow) = (0, 0);
            for &p in b.pixels() {
                solid += (rgb(p) == blue) as usize;
                yellow += amber(rgb(p)) as usize;
            }
            assert!(solid > 200, "{mode:?} (dark {}): two blue folders are drawn: {solid} px", theme.dark);
            assert_eq!(yellow, 0, "{mode:?} (dark {}): yellow folder pixels", theme.dark);
        }
    }
}

/// Other programs (and the file dialogs of GTK and Qt apps) take the folder from the icon theme: it is blue there as well.
#[test]
fn the_icon_theme_folder_artwork_is_blue() {
    let f = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../design/icon-theme/Sankasi/scalable/mimetypes/inode-directory.svg");
    for px in [16, 32, 64, 128] {
        let b = sankasi_toolkit::icon_theme::render_file(&f, px, [0, 0, 0]).unwrap();
        let (mut blue, mut yellow) = (0u32, 0);
        for p in b.pixels.chunks_exact(4).filter(|p| p[3] > 200) {
            blue += (p[2] as i32 > p[0] as i32 + 60) as u32;
            yellow += amber([p[0], p[1], p[2]]) as u32;
        }
        assert!(blue > px * px / 4, "{px} px: {blue} blue pixels");
        assert_eq!(yellow, 0, "{px} px: yellow pixels");
    }
}
