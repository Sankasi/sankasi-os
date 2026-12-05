//! BL2343 (extends BL1263): a 500-file folder. A file is selected and the list scrolled; sorting through every key, changing the view
//! (grid, columns, list) and navigating away and back keep the selected file and the scroll anchor (the file at the top), and a search whose
//! results still contain the selected file keeps it selected, while one that does not leaves nothing selected.
use super::*;
use crate::{
    controls::{self, Act},
    model::SortKey,
    view::ViewMode,
};
use std::path::PathBuf;

fn big() -> (tempfile::TempDir, FileModel, ContentView, Toolbar) {
    let root = tempfile::tempdir().unwrap();
    for dir in ["a", "b"] {
        let p = root.path().join(dir);
        std::fs::create_dir(&p).unwrap();
        for n in 0..500 {
            std::fs::write(p.join(format!("file-{n:03}.txt")), vec![b'x'; (n * 7) % 211 + 1]).unwrap();
        }
    }
    let mut m = FileModel::new();
    m.navigate_to(root.path().join("a").to_str().unwrap());
    let at = m.entries().iter().position(|e| e.name == "file-321.txt").expect("file-321 is listed");
    m.select_index(at);
    let mut v = ContentView::new();
    v.scroll_offset = at.saturating_sub(4);
    v.sync_location(&m);
    (root, m, v, Toolbar::new())
}

fn top(m: &FileModel, v: &ContentView) -> PathBuf {
    m.entries()[v.scroll_offset].path.clone()
}

fn selected(m: &FileModel) -> PathBuf {
    m.selected_entry().expect("a file is selected").path.clone()
}

#[test]
fn bl2343_sort_view_and_navigation_keep_the_selected_file_and_the_scroll_anchor_in_a_500_file_folder() {
    let (root, mut m, mut v, mut tb) = big();
    assert_eq!(m.entries().len(), 500);
    let keep = selected(&m);
    let anchor = top(&m, &v);

    // every sort key in turn, and back: the same file stays selected and the same file stays at the top
    for key in [SortKey::Size, SortKey::Date, SortKey::Type, SortKey::Name] {
        controls::perform(&Act::Sort(key), &mut m, &mut tb, &mut v);
        assert_eq!(selected(&m), keep, "{key:?}: the selection followed the file");
        assert_eq!(top(&m, &v), anchor, "{key:?}: the anchor file is still at the top");
    }
    // the views: grid, columns, list
    for act in [Act::ViewToggle, Act::ViewColumns, Act::ViewColumns] {
        controls::perform(&act, &mut m, &mut tb, &mut v);
        assert_eq!(selected(&m), keep, "{act:?}");
        assert_eq!(top(&m, &v), anchor, "{act:?}");
    }
    assert!(matches!(v.mode, ViewMode::List | ViewMode::Grid), "back in a list or grid view: {:?}", v.mode);

    // away to the other folder and back: each remembers its own place
    controls::perform(&Act::Crumb(root.path().join("b").to_string_lossy().into()), &mut m, &mut tb, &mut v);
    assert_eq!(v.scroll_offset, 0, "a different folder starts at the top");
    m.select_index(10);
    v.scroll_offset = 3;
    v.sync_location(&m);
    let (b_top, b_sel) = (top(&m, &v), selected(&m));
    controls::perform(&Act::Back, &mut m, &mut tb, &mut v);
    assert_eq!(selected(&m), keep, "back: the file selected there is still selected");
    assert_eq!(top(&m, &v), anchor, "back: the same file is at the top");
    controls::perform(&Act::Forward, &mut m, &mut tb, &mut v);
    assert_eq!((top(&m, &v), selected(&m)), (b_top, b_sel), "forward: the other folder's place");
    controls::perform(&Act::Back, &mut m, &mut tb, &mut v);

    // a search whose results still contain the selected file keeps it selected
    m.set_search("file-32");
    assert!(m.entries().iter().any(|e| e.path == keep), "the results contain the selected file");
    assert_eq!(selected(&m), keep, "the search kept the selection");
    // one that does not contain it selects nothing (never a neighbour)
    m.set_search("file-1");
    assert!(!m.entries().iter().any(|e| e.path == keep));
    assert_eq!(m.selected_index(), None, "no silent selection of something else");
    // and clearing the search shows the folder again
    m.set_search("");
    assert_eq!(m.entries().len(), 500);
}
