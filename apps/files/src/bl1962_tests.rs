//! BL1962: the column browser (mode 04): selecting a folder opens it in the next column; Right and Left move across columns
//! with the real keys; going back keeps the earlier columns' selection and scroll position.
use crate::batch2_harness::*;
use crate::columns::top_row;
use crate::view::ViewMode;
use std::fs;
use std::path::PathBuf;

const UP: u32 = 103;
const DOWN: u32 = 108;
const LEFT: u32 = 105;
const RIGHT: u32 = 106;

/// root/ has 30 rows: d00..d29 folders (d25 has the deeper levels), then files. d25/ holds sub/ and notes.txt; sub/ holds deep.txt.
fn tree() -> (tempfile::TempDir, PathBuf) {
    let t = tempfile::tempdir().unwrap();
    let root = t.path().join("root");
    for i in 0..30 {
        fs::create_dir_all(root.join(format!("d{i:02}"))).unwrap();
    }
    fs::create_dir_all(root.join("d25/sub")).unwrap();
    fs::write(root.join("d25/notes.txt"), "n").unwrap();
    fs::write(root.join("d25/sub/deep.txt"), "deep").unwrap();
    fs::write(root.join("readme.txt"), "r").unwrap();
    (t, root)
}

fn sync(w: &mut Win) {
    let (path, hidden, sel) = (w.model.current_path_str().to_string(), w.model.showing_hidden(), w.model.selected_name());
    w.content.sync_columns(&path, hidden, sel.as_deref());
}

fn names(c: &crate::columns::Col) -> Vec<String> {
    c.entries.iter().map(|e| e.name.clone()).collect()
}

#[test]
fn selecting_opens_the_next_column_and_the_keys_move_across_three_levels() {
    let (_t, root) = tree();
    let mut w = Win::new(&root);
    w.content.set_mode(ViewMode::Column);
    sync(&mut w); // what the window loop does before each paint
    w.draw();
    assert_eq!(w.content.columns.cols.len(), 1);
    // pick d25 by pointer-equivalent selection: its contents become the second column
    w.content.columns.select(0, 25, false);
    assert_eq!(w.content.columns.cols.len(), 2);
    assert_eq!(names(&w.content.columns.cols[1]), ["sub", "notes.txt"], "folders first");
    // Right goes in and selects the first row (sub), which opens the third column
    w.key(RIGHT, false, false, false);
    assert_eq!(w.content.columns.active, 1);
    assert_eq!(w.content.columns.cols.len(), 3);
    assert_eq!(names(&w.content.columns.cols[2]), ["deep.txt"]);
    // Down moves in the active column and drops the third (a file has no children)
    w.key(DOWN, false, false, false);
    assert_eq!(w.content.columns.selected_entry().unwrap().name, "notes.txt");
    assert_eq!(w.content.columns.cols.len(), 2);
    w.key(UP, false, false, false);
    w.key(RIGHT, false, false, false);
    assert_eq!(w.content.columns.active, 2);
    assert_eq!(w.content.columns.selected_entry().unwrap().name, "deep.txt");
    // Right on a file does nothing
    w.key(RIGHT, false, false, false);
    assert_eq!(w.content.columns.active, 2);
}

#[test]
fn going_back_keeps_each_earlier_columns_selection_and_scroll_position() {
    let (_t, root) = tree();
    let mut w = Win::new(&root);
    w.content.set_mode(ViewMode::Column);
    sync(&mut w); // what the window loop does before each paint
    w.draw();
    w.content.columns.select(0, 25, false);
    w.key(RIGHT, false, false, false);
    w.key(RIGHT, false, false, false);
    let visible = 10;
    let first_sel = w.content.columns.cols[0].selected;
    let second_sel = w.content.columns.cols[1].selected;
    assert_eq!((first_sel, second_sel), (Some(25), Some(0)));
    let scroll_before = top_row(first_sel, visible);
    assert_eq!(scroll_before, 16, "row 25 of a ten-row view is on screen");
    // back to the first column, step by step
    w.key(LEFT, false, false, false);
    assert_eq!(w.content.columns.active, 1);
    w.key(LEFT, false, false, false);
    assert_eq!(w.content.columns.active, 0);
    w.key(LEFT, false, false, false);
    assert_eq!(w.content.columns.active, 0, "Left stops at the first column");
    assert_eq!(w.content.columns.cols[0].selected, first_sel, "the first column still has d25 selected");
    assert_eq!(top_row(w.content.columns.cols[0].selected, visible), scroll_before, "and shows the same rows");
    assert_eq!(w.content.columns.cols[1].selected, second_sel, "the second column too");
    assert_eq!(w.content.columns.cols.len(), 3, "the opened folders stay open beside it");
    // going forward again returns to where it was
    w.key(RIGHT, false, false, false);
    w.key(RIGHT, false, false, false);
    assert_eq!(w.content.columns.selected_entry().unwrap().name, "deep.txt", "the same place again");
    assert_eq!(w.content.columns.cols[0].selected, Some(25));
}

#[test]
fn a_column_remembers_its_own_selection_when_you_leave_and_come_back() {
    let (_t, root) = tree();
    let mut w = Win::new(&root);
    w.content.set_mode(ViewMode::Column);
    sync(&mut w);
    w.draw();
    w.content.columns.select(0, 25, false);
    w.key(RIGHT, false, false, false);
    w.key(DOWN, false, false, false); // notes.txt in the second column
    assert_eq!(w.content.columns.selected_entry().unwrap().name, "notes.txt");
    w.key(LEFT, false, false, false);
    assert_eq!(w.content.columns.cols[1].selected, Some(1), "the second column keeps notes.txt");
    w.key(RIGHT, false, false, false);
    assert_eq!(w.content.columns.active, 1);
    assert_eq!(w.content.columns.selected_entry().unwrap().name, "notes.txt", "coming back does not reset it to the first row");
}
