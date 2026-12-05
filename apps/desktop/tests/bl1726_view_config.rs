//! BL1726: the desktop sheaf's persistence lives in the Files per-context view config. A legacy `sheaf-desk0.json` with three
//! gathered folders, Grid presentation and a date sort is imported once into the desktop's context entry and renamed; the
//! desktop then reads and writes only the new store.

use sankasi_desktop_actions::sheaf::menu::{Content, PresentAs, SortKey};
use sankasi_desktop_actions::sheaf::view_store::{read, view_config_file};
use sankasi_desktop::model::{Button, Desktop};
use std::path::Path;

fn start(desk: &Path, layout: &Path) -> Desktop {
    Desktop::new(desk.to_path_buf(), (1280.0, 800.0), Some(layout.to_path_buf()))
}

#[test]
fn bl1726_a_legacy_sheaf_file_moves_into_the_desktop_context_of_the_view_config() {
    let root = tempfile::tempdir().unwrap();
    let desk = root.path().join("Desktop");
    let cfg = root.path().join("cfg");
    std::fs::create_dir_all(&cfg).unwrap();
    for f in ["Downloads", "Projects", "Photos"] {
        std::fs::create_dir_all(desk.join(f)).unwrap();
        for n in 0..4 {
            std::fs::write(desk.join(f).join(format!("f{n}.txt")), b"x").unwrap();
        }
    }
    std::fs::write(desk.join("notes.txt"), b"x").unwrap();
    let layout = cfg.join("desktop-layout-desk0.json");
    let legacy = cfg.join("sheaf-desk0.json");
    let gathered: Vec<String> = ["Downloads", "Projects", "Photos"].iter().map(|f| desk.join(f).to_string_lossy().to_string()).collect();
    std::fs::write(&legacy, serde_json::json!({ "gathered": gathered, "presentation": "Grid", "sort_key": "date" }).to_string()).unwrap();

    let mut d = start(&desk, &layout);
    // the three folders are sheaves with the imported presentation, and the sort key is the imported one
    for f in ["Downloads", "Projects", "Photos"] {
        let id = d.items.iter().find(|i| i.name == f).unwrap().id;
        let tile = d.tiles.tile(id).unwrap();
        assert_eq!((tile.present_as, tile.content), (PresentAs::Sheaf, Content::Grid), "{f}");
        assert!(d.sheaves.contains(id), "{f} is a sheaf of the desktop");
    }
    let notes = d.items.iter().find(|i| i.name == "notes.txt").unwrap().id;
    assert!(!d.sheaves.contains(notes), "a file is not one");
    assert_eq!(d.sort, SortKey::DateModified);

    // the unfurl uses them: the Grid presentation opens its panel
    let id = d.items.iter().find(|i| i.name == "Projects").unwrap().id;
    let r = d.tile_rect(id).unwrap();
    d.pointer_move((r.x + r.w / 2.0) as f32, (r.y + r.h / 2.0) as f32);
    d.button(Button::Left, true, 1000);
    d.button(Button::Left, false, 1040);
    for _ in 0..40 {
        d.tick(16);
    }
    assert_eq!(d.panel_sheaf(), Some(id), "the imported Grid presentation unfurls as a grid panel");

    // the legacy file was imported and renamed; the new store holds the values; the layout file holds only positions
    assert!(!legacy.exists() && cfg.join("sheaf-desk0.json.migrated").exists());
    let stored = read(&view_config_file(&cfg), "desktop:desk0").expect("the desktop context has the sheaf entry");
    let mut names: Vec<_> = stored.gathered.iter().map(|g| Path::new(g).file_name().unwrap().to_string_lossy().to_string()).collect();
    names.sort();
    assert_eq!(names, ["Downloads", "Photos", "Projects"]);
    assert_eq!(stored.sort_key, "Date Modified");
    assert!(stored.presentation.values().all(|p| p == "Grid"));
    let layout_text = std::fs::read_to_string(&layout).unwrap_or_default();
    assert!(!layout_text.contains("Grid") && !layout_text.contains("Date Modified"), "the layout file no longer carries the sheaf values: {layout_text}");

    // a change goes to the new store only
    d.apply_menu_action(sankasi_desktop_actions::sheaf::menu::Action::SetContent(Content::List), Some(id));
    let after = read(&view_config_file(&cfg), "desktop:desk0").unwrap();
    assert_eq!(after.presentation.get("Projects").map(String::as_str), Some("List"));
    assert!(!legacy.exists(), "and nothing writes the legacy file again");
    drop(d);

    // a second start does not import again, even when a legacy file reappears, and keeps what the desktop has
    std::fs::write(&legacy, serde_json::json!({ "gathered": ["/x/Other"], "presentation": "Arc", "sort_key": "name" }).to_string()).unwrap();
    let d2 = start(&desk, &layout);
    assert!(legacy.exists(), "the reappeared legacy file is not consumed");
    let id2 = d2.items.iter().find(|i| i.name == "Projects").unwrap().id;
    assert_eq!(d2.tiles.tile(id2).unwrap().content, Content::List, "the second start reads the new store");
    assert_eq!(d2.sort, SortKey::DateModified);
    assert_eq!(read(&view_config_file(&cfg), "desktop:desk0").unwrap().gathered.len(), 3);
}
