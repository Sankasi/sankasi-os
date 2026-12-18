//! BL10061 (Files batch rename, P1): "Rename N Items..." on a selection opens a 520 pt solid sheet with Replace Text, Add Text and
//! Format (and Date, Pattern), Before / After columns; a destination that clashes (inside the batch or with another file of the
//! folder) turns Rename off and renames nothing; the whole batch is one undo.

use crate::controls::{self, Act};
use crate::dialogs::{rename_pairs, ActiveDialog, BatchRename, BatchRenameMode};
use crate::model::FileModel;
use crate::view::{batch_sheet_size, draw_batch_rename_dialog, ContextAction};
use sankasi_toolkit::render::Renderer;
use sankasi_toolkit::text::FontCache;
use sankasi_ui::theme::Theme;

/// Ten mixed names (spaces, capitals, no extension, two dots, brackets, unicode) plus two files that stay out of the batch.
const TEN: [&str; 10] = ["IMG 001.JPG", "IMG 002.jpg", "notes.txt", "Report final.pdf", "archive.tar.gz", "README", "Photo (1).png", "café menu.md", "a", "b"];

fn folder() -> (tempfile::TempDir, FileModel) {
    let d = tempfile::tempdir().unwrap();
    for n in TEN.iter().chain(["keep.txt", "other.doc"].iter()) {
        std::fs::write(d.path().join(n), format!("content of {n}")).unwrap();
    }
    let mut m = FileModel::new();
    m.navigate_to(d.path().to_str().unwrap());
    (d, m)
}

fn names_on_disk(d: &std::path::Path) -> Vec<String> {
    let mut v: Vec<String> = std::fs::read_dir(d).unwrap().flatten().map(|e| e.file_name().to_string_lossy().to_string()).collect();
    v.sort();
    v
}

fn select_ten(m: &mut FileModel) {
    let list: Vec<std::path::PathBuf> = m.entries().iter().map(|e| e.path.clone()).collect();
    let mut first = true;
    for (i, p) in list.iter().enumerate() {
        let name = p.file_name().unwrap().to_string_lossy().to_string();
        if TEN.contains(&name.as_str()) {
            m.click_select(i, !first, false);
            first = false;
        }
    }
}

#[test]
fn ten_mixed_names_get_text_added_after_the_name_and_one_undo_puts_them_all_back() {
    let (d, mut m) = folder();
    select_ten(&mut m);
    assert_eq!(m.selected_count(), 10, "the ten are selected: {:?}", m.selected_entries().iter().map(|e| e.name.clone()).collect::<Vec<_>>());
    m.open_batch_rename();
    let br = m.batch_rename_mut().expect("the sheet is open");
    assert_eq!(br.rows.len(), 10, "only the selection is in the batch, not keep.txt and other.doc");
    br.mode = BatchRenameMode::AddText;
    for ch in " v2".chars() {
        br.type_char(ch);
    }
    let after: Vec<(String, String)> = br.rows.iter().map(|r| (r.original.clone(), r.preview.clone())).collect();
    assert!(after.contains(&("IMG 001.JPG".into(), "IMG 001 v2.JPG".into())), "{after:?}");
    assert!(after.contains(&("archive.tar.gz".into(), "archive v2.tar.gz".into())), "the extension stays: {after:?}");
    assert!(after.contains(&("README".into(), "README v2".into())), "{after:?}");
    assert!(after.contains(&("Photo (1).png".into(), "Photo (1) v2.png".into())), "{after:?}");
    assert!(after.contains(&("café menu.md".into(), "café menu v2.md".into())), "{after:?}");
    assert!(br.blocker().is_none(), "nothing clashes");
    let before = names_on_disk(d.path());
    m.apply_batch_rename();
    assert!(m.active_dialog.is_none(), "the sheet closes after renaming");
    let renamed = names_on_disk(d.path());
    for (old, new) in &after {
        assert!(renamed.contains(new) && !renamed.contains(old), "{old} became {new}: {renamed:?}");
        assert_eq!(std::fs::read_to_string(d.path().join(new)).unwrap(), format!("content of {old}"), "the content went with the name");
    }
    assert!(renamed.contains(&"keep.txt".to_string()) && renamed.contains(&"other.doc".to_string()), "the rest is untouched");
    assert!(m.undo(), "one undo");
    assert_eq!(names_on_disk(d.path()), before, "one undo puts every name back");
}

#[test]
fn a_duplicate_destination_turns_rename_off_and_renames_nothing() {
    let (d, mut m) = folder();
    select_ten(&mut m);
    m.open_batch_rename();
    let br = m.batch_rename_mut().unwrap();
    // Format with a step of 0 gives every name the same number
    br.mode = BatchRenameMode::Numbering;
    br.number_step = 0;
    br.recompute_preview();
    assert!(br.has_conflicts(), "ten files cannot all be called 1");
    assert!(br.blocker().unwrap().contains("clash"), "the sheet says why: {:?}", br.blocker());
    let before = names_on_disk(d.path());
    m.apply_batch_rename();
    assert!(matches!(m.active_dialog, Some(ActiveDialog::BatchRename(_))), "the sheet stays open");
    assert_eq!(names_on_disk(d.path()), before, "nothing was renamed");
    // a name another file of the folder has (outside the batch) is a clash too, never an overwrite
    let br = m.batch_rename_mut().unwrap();
    br.mode = BatchRenameMode::FindReplace;
    br.field = 0;
    for ch in "notes".chars() {
        br.type_char(ch);
    }
    br.field = 1;
    for ch in "keep".chars() {
        br.type_char(ch);
    }
    let row = br.rows.iter().find(|r| r.original == "notes.txt").unwrap();
    assert_eq!(row.preview, "keep.txt");
    assert!(row.conflict, "keep.txt exists and is not in the batch");
    m.apply_batch_rename();
    assert_eq!(std::fs::read_to_string(d.path().join("keep.txt")).unwrap(), "content of keep.txt", "keep.txt is not overwritten");
    // the drawn sheet: Rename has no click target while a name clashes
    controls::clear();
    let br = m.batch_rename_mut().unwrap().clone();
    let mut r = Renderer::new(1200, 900);
    draw_batch_rename_dialog(&mut r, &Theme::dark(), &mut FontCache::new(13.0), &br, 1200, 900);
    assert!(!controls::all().iter().any(|c| matches!(c.act, Act::BatchApply)), "Rename is off");
}

#[test]
fn swapped_and_shifted_names_rename_in_one_go() {
    let d = tempfile::tempdir().unwrap();
    for n in ["1.txt", "2.txt", "3.txt", "x", "y"] {
        std::fs::write(d.path().join(n), n).unwrap();
    }
    let p = |n: &str| d.path().join(n);
    // shift: 1 -> 2, 2 -> 3, 3 -> 4; swap: x <-> y
    let done = rename_pairs(&[(p("1.txt"), p("2.txt")), (p("2.txt"), p("3.txt")), (p("3.txt"), p("4.txt")), (p("x"), p("y")), (p("y"), p("x"))]);
    assert_eq!(done.len(), 5);
    for (old, new) in [("1.txt", "2.txt"), ("2.txt", "3.txt"), ("3.txt", "4.txt"), ("x", "y"), ("y", "x")] {
        assert_eq!(std::fs::read_to_string(p(new)).unwrap(), old, "{old} is now {new}");
    }
    assert!(!p("1.txt").exists());
    assert_eq!(names_on_disk(d.path()).len(), 5, "no temporary name is left behind");
    // the reverse (undo) brings them all back
    let back: Vec<_> = done.into_iter().map(|(a, b)| (b, a)).collect();
    rename_pairs(&back);
    for n in ["1.txt", "2.txt", "3.txt", "x", "y"] {
        assert_eq!(std::fs::read_to_string(p(n)).unwrap(), n);
    }
}

#[test]
fn the_selection_menu_says_rename_n_items_and_opens_the_sheet() {
    let (_d, mut m) = folder();
    select_ten(&mut m);
    assert!(m.open_context_menu(300, 200));
    let menu = m.context_menu.as_mut().unwrap();
    let at = menu.items.iter().position(|i| i.action == ContextAction::RenameItems).expect("Rename N Items is in the menu");
    assert_eq!(menu.items[at].label, "Rename 10 Items\u{2026}");
    assert!(!menu.items.iter().any(|i| i.action == ContextAction::Rename), "the single Rename gives way to it");
    menu.selected = at;
    m.context_menu_activate();
    assert_eq!(m.batch_rename_mut().map(|b| b.rows.len()), Some(10));
    // one item selected: the plain Rename, no batch item
    m.close_dialog();
    m.select_index(0);
    assert!(m.open_context_menu(300, 200));
    let items = &m.context_menu.as_ref().unwrap().items;
    assert!(items.iter().any(|i| i.action == ContextAction::Rename) && !items.iter().any(|i| i.action == ContextAction::RenameItems));
}

#[test]
fn the_sheet_is_520_wide_solid_with_before_and_after_and_the_tabs_are_clickable() {
    let (_d, mut m) = folder();
    select_ten(&mut m);
    m.open_batch_rename();
    let br = m.batch_rename_mut().unwrap().clone();
    assert_eq!(batch_sheet_size(&br).0, 520);
    let labels: Vec<&str> = BatchRename::TABS.iter().map(|t| t.1).collect();
    assert_eq!(&labels[..3], &["Replace Text", "Add Text", "Format"]);
    for theme in [Theme::dark(), Theme::light()] {
        controls::clear();
        let (w, h) = (1200u32, 900u32);
        let mut r = Renderer::new(w, h);
        r.clear([255, 0, 255]);
        draw_batch_rename_dialog(&mut r, &theme, &mut FontCache::new(13.0), &br, w, h);
        let tabs: Vec<_> = controls::all().into_iter().filter(|c| matches!(c.act, Act::BatchMode(_))).collect();
        assert_eq!(tabs.len(), 5, "five tabs");
        // solid: inside the sheet, between rows, no magenta from below shows through
        let (sw, sh) = batch_sheet_size(&br);
        let (sx, sy) = ((w as i32 - sw) / 2, (h as i32 - sh) / 2);
        for (x, y) in [(sx + 8, sy + sh / 2), (sx + sw - 8, sy + 40), (sx + sw / 2, sy + sh - 6)] {
            let c = sankasi_toolkit::render::u32_to_rgb(r.pixels()[(y * w as i32 + x) as usize]);
            assert!(!(c[0] > 120 && c[1] < 60 && c[2] > 120), "dark {}: the sheet is solid at {x},{y}: {c:?}", theme.dark);
        }
        assert!(!controls::all().iter().any(|c| matches!(c.act, Act::BatchApply)), "no name changes yet: Rename is off");
    }
    // clicking Add Text switches the mode
    let add = controls::all().into_iter().find(|c| matches!(c.act, Act::BatchMode(1))).unwrap();
    let (mut tb, mut cv) = (crate::toolbar::Toolbar::new(), crate::view::ContentView::new());
    controls::perform(&add.act, &mut m, &mut tb, &mut cv);
    assert_eq!(m.batch_rename_mut().unwrap().mode, BatchRenameMode::AddText);
}
