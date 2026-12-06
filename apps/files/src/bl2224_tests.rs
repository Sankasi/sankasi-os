//! BL2224: what a screen reader finds in the Files view modes for a six-file folder. List and details are a table with column headings
//! (sortable, the sorted one marked with its direction) and rows with their position; grid and gallery are a list of items with position
//! and column count; the column browser is a list per level. Ctrl+A says how many items are selected and a sort change says what the
//! folder is now sorted by and in which direction.
use crate::batch2_harness::*;
use crate::controls::Act;
use crate::details::Column;
use crate::model::SortKey;
use crate::view::ViewMode;
use sankasi_a11y::{SortDirection, Tree};
use sankasi_toolkit::focus::Role;

const NAMES: [&str; 6] = ["alpha.txt", "bravo.txt", "charlie.txt", "delta.txt", "echo.txt", "foxtrot.txt"];

fn folder() -> (tempfile::TempDir, Win) {
    let d = tempfile::tempdir().unwrap();
    for (i, n) in NAMES.iter().enumerate() {
        std::fs::write(d.path().join(n), vec![b'x'; 10 * (i + 1)]).unwrap();
    }
    let w = Win::new(d.path());
    (d, w)
}

fn tree_of(w: &mut Win) -> Tree {
    w.draw();
    let mut focus = crate::focusnav::FilesFocus::new();
    focus.sync();
    crate::a11y_tree::tree(&w.model, &w.content, &focus, (W, H), &crate::sidebar::Sidebar::new())
}

fn announced(t: &Tree) -> String {
    t.nodes.iter().find(|n| n.key == "transfer-status").map(|n| n.name.clone()).unwrap_or_default()
}

fn rows(t: &Tree, role: Role) -> Vec<&sankasi_a11y::Node> {
    t.nodes.iter().filter(|n| n.key.starts_with("file:") && n.role == role).collect()
}

#[test]
fn bl2224_list_and_details_are_a_table_with_sortable_column_headings_and_positioned_rows() {
    for mode in [ViewMode::List, ViewMode::Details] {
        let (_d, mut w) = folder();
        w.content.set_mode(mode);
        let t = tree_of(&mut w);
        let table = t.nodes.iter().find(|n| n.key == "file-list").unwrap();
        assert_eq!(table.role, Role::Table, "{mode:?}");
        assert!(t.meta["file-list"].columns.unwrap() >= 2, "{mode:?}: a table has columns");
        let heads: Vec<_> = t.nodes.iter().filter(|n| n.role == Role::ColumnHeader).collect();
        assert!(heads.len() >= 2 && heads[0].name == "Name", "{mode:?}: headings {:?}", heads.iter().map(|h| &h.name).collect::<Vec<_>>());
        assert!(heads.iter().all(|h| h.parent.as_deref() == Some("file-list") && t.meta[&h.key].sortable), "{mode:?}");
        let sorted: Vec<_> = heads.iter().filter(|h| t.meta[&h.key].sort.is_some()).collect();
        assert_eq!(sorted.len(), 1, "{mode:?}: exactly one heading carries the sort");
        assert_eq!((sorted[0].name.as_str(), t.meta[&sorted[0].key].sort), ("Name", Some(SortDirection::Ascending)), "{mode:?}");
        let r = rows(&t, Role::Row);
        assert_eq!(r.len(), 6, "{mode:?}: six rows");
        assert!(rows(&t, Role::ListItem).is_empty(), "{mode:?}: rows are rows, not list items");
        let positions: Vec<_> = r.iter().map(|n| t.meta[&n.key].position.unwrap()).collect();
        assert_eq!(positions, (1..=6).map(|i| (i, 6)).collect::<Vec<_>>(), "{mode:?}");
        assert_eq!(r[2].name, "charlie.txt", "{mode:?}: the third row is the third file");
    }
}

#[test]
fn bl2224_grid_and_gallery_are_a_list_of_items_with_position_and_columns() {
    for mode in [ViewMode::Grid, ViewMode::Gallery] {
        let (_d, mut w) = folder();
        w.content.set_mode(mode);
        let t = tree_of(&mut w);
        assert_eq!(t.nodes.iter().find(|n| n.key == "file-list").unwrap().role, Role::Grid, "{mode:?}: BL2815 gives the icon and gallery file list the grid role");
        assert!(t.meta["file-list"].columns.unwrap() >= 1, "{mode:?}");
        assert!(t.nodes.iter().all(|n| n.role != Role::ColumnHeader && n.role != Role::Row), "{mode:?}: no table parts");
        let items = rows(&t, Role::ListItem);
        assert_eq!(items.len(), 6, "{mode:?}");
        let third = items.iter().find(|n| n.name == "charlie.txt").unwrap();
        assert_eq!(t.meta[&third.key].position, Some((3, 6)), "{mode:?}: charlie is 3 of 6");
    }
}

#[test]
fn bl2224_the_column_browser_exposes_its_levels() {
    let (d, mut w) = folder();
    std::fs::create_dir(d.path().join("zulu")).unwrap();
    w.model.refresh();
    assert!(w.click(&Act::ViewColumns), "the Columns control");
    assert_eq!(w.content.mode, ViewMode::Column);
    let t = tree_of(&mut w);
    let level = t.nodes.iter().find(|n| n.key == "column-level:1").unwrap_or_else(|| panic!("the first level: {:?} cols {}", t.nodes.iter().map(|n| &n.key).collect::<Vec<_>>(), w.content.columns.cols.len()));
    assert_eq!(level.role, Role::List);
    assert_eq!(t.meta["column-level:1"].level, Some(1));
    assert!(level.name.contains("level 1 of 1"), "{}", level.name);
    let items: Vec<_> = t.nodes.iter().filter(|n| n.key.starts_with("column-item:1:")).collect();
    assert_eq!(items.len(), 7, "six files and the folder in the first level");
    assert!(items.iter().all(|n| t.meta[&n.key].level == Some(1) && n.parent.as_deref() == Some("column-level:1")));
    let positions: Vec<_> = items.iter().map(|n| t.meta[&n.key].position.unwrap().0).collect();
    assert_eq!(positions, (1..=7).collect::<Vec<_>>());
}

#[test]
fn bl2224_ctrl_a_announces_the_selection_count_and_a_sort_change_announces_the_new_sort() {
    let (_d, mut w) = folder();
    w.content.set_mode(ViewMode::List);
    assert_eq!(announced(&tree_of(&mut w)), "", "nothing is announced yet");
    w.key(30, false, true, false); // Ctrl+A
    assert_eq!(announced(&tree_of(&mut w)), "6 items selected");
    // a heading click sorts by it; the same one again reverses
    assert!(w.click(&Act::Sort(SortKey::Size)));
    let t = tree_of(&mut w);
    assert_eq!(announced(&t), "Sorted by Size, ascending");
    assert_eq!(t.meta["column:Size"].sort, Some(SortDirection::Ascending));
    assert!(w.click(&Act::Sort(SortKey::Size)));
    let t = tree_of(&mut w);
    assert_eq!(announced(&t), "Sorted by Size, descending");
    assert_eq!(t.meta["column:Size"].sort, Some(SortDirection::Descending));
    assert_eq!(t.meta["column:Name"].sort, None, "the old sort column is no longer marked");
    // the details table announces its own sort the same way
    w.content.set_mode(ViewMode::Details);
    assert!(w.click(&Act::DetailSort(Column::Modified)));
    let t = tree_of(&mut w);
    assert_eq!(announced(&t), "Sorted by Modified, ascending");
    assert_eq!(t.meta["column:Modified"].sort, Some(SortDirection::Ascending));
}
