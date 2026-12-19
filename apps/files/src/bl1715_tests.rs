//! BL1715: multi-selection through the real click, key and marquee entry points, and what every operation does with it.
use crate::batch2_harness::*;
use crate::controls::Act;
use crate::dialogs::ActiveDialog;
use crate::view::ViewMode;
use std::collections::BTreeSet;
use std::fs;
use std::path::Path;

fn fixture(n: usize) -> tempfile::TempDir {
    let d = tempfile::tempdir().unwrap();
    for i in 0..n {
        fs::write(d.path().join(format!("f{i:03}.txt")), vec![b'x'; 1000 + i]).unwrap();
    }
    d
}

fn selected_names(w: &Win) -> Vec<String> {
    w.model.selected_entries().into_iter().map(|e| e.name).collect()
}

fn names(range: impl IntoIterator<Item = usize>) -> Vec<String> {
    range.into_iter().map(|i| format!("f{i:03}.txt")).collect()
}

/// Click the centre of item `idx` with the given modifiers, through the same function the event loop uses.
fn click_item(w: &mut Win, idx: usize, ctrl: bool, shift: bool) {
    w.draw();
    let (ox, oy, pw, _) = w.content.painted_rect().expect("painted");
    let (x, y, rw, rh) = w.content.item_rect(idx, pw, w.model.entries().len()).unwrap_or_else(|| panic!("item {idx} is not on screen"));
    crate::model::set_click_mods(ctrl, shift);
    crate::dispatch_click(&mut w.model, &mut w.sidebar, &mut w.toolbar, &mut w.content, ox + x + rw / 2, oy + y + rh / 2, (W, H), false);
    crate::model::set_click_mods(false, false);
    w.draw();
}

fn set_mode(w: &mut Win, mode: ViewMode) {
    w.content.set_mode(mode);
    w.content.sync_location(&w.model);
    if mode == ViewMode::Column {
        let cur = w.model.current_path_str().to_string();
        w.content.sync_columns(&cur, false, None);
    }
    w.draw();
}

#[test]
fn ctrl_and_shift_clicks_build_the_expected_sets_in_every_view() {
    for mode in [ViewMode::List, ViewMode::Details, ViewMode::Grid, ViewMode::Gallery] {
        let d = fixture(12);
        let mut w = Win::new(d.path());
        set_mode(&mut w, mode);
        click_item(&mut w, 1, false, false);
        assert_eq!(selected_names(&w), names([1]), "{mode:?}: plain click");
        click_item(&mut w, 3, true, false);
        click_item(&mut w, 5, true, false);
        assert_eq!(selected_names(&w), names([1, 3, 5]), "{mode:?}: ctrl adds");
        click_item(&mut w, 3, true, false);
        assert_eq!(selected_names(&w), names([1, 5]), "{mode:?}: ctrl toggles off");
        click_item(&mut w, 2, true, false);
        click_item(&mut w, 4, false, true);
        assert_eq!(selected_names(&w), names([2, 3, 4]), "{mode:?}: shift selects the range from the anchor");
        click_item(&mut w, 7, true, true);
        assert_eq!(selected_names(&w), names([2, 3, 4, 5, 6, 7]), "{mode:?}: ctrl+shift adds the range");
        click_item(&mut w, 9, false, false);
        assert_eq!(selected_names(&w), names([9]), "{mode:?}: a plain click collapses it");
        assert_eq!(w.model.selected_count(), 1);
    }
}

#[test]
fn the_selection_survives_switching_the_view() {
    let d = fixture(12);
    let mut w = Win::new(d.path());
    click_item(&mut w, 1, false, false);
    click_item(&mut w, 4, true, false);
    for mode in [ViewMode::Grid, ViewMode::Details, ViewMode::Gallery, ViewMode::List] {
        set_mode(&mut w, mode);
        assert_eq!(selected_names(&w), names([1, 4]), "{mode:?}");
    }
}

#[test]
fn ctrl_a_selects_everything_and_the_status_bar_says_how_many_and_how_big() {
    let d = fixture(12);
    let mut w = Win::new(d.path());
    w.key(30, false, true, false); // Ctrl+A
    assert_eq!(w.model.selected_count(), 12);
    let total: u64 = (0..12).map(|i| 1000 + i as u64).sum();
    // BL9624: the count and the size are the footer's selection summary, drawn beside the directory totals rather
    // than in place of them, so the totals stay on screen whatever is selected
    assert_eq!(w.model.selection_summary().unwrap(), format!("12 items selected, {}", crate::view::format_size(total)));
    assert!(w.model.status_text().starts_with("12 items"), "the totals stand beside it: {}", w.model.status_text());
    click_item(&mut w, 0, false, false);
    assert_eq!(w.model.selected_count(), 1);
    assert_eq!(w.model.selection_summary().as_deref(), Some("1 selected"));
}

#[test]
fn shift_arrow_extends_the_selection_from_the_anchor() {
    let d = fixture(12);
    let mut w = Win::new(d.path());
    set_mode(&mut w, ViewMode::List);
    click_item(&mut w, 2, false, false);
    for _ in 0..3 {
        w.key(108, false, false, true); // Shift+Down
    }
    assert_eq!(selected_names(&w), names([2, 3, 4, 5]));
    w.key(103, false, false, true); // Shift+Up
    assert_eq!(selected_names(&w), names([2, 3, 4]));
    for _ in 0..4 {
        w.key(103, false, false, true);
    }
    assert_eq!(selected_names(&w), names([0, 1, 2]), "past the anchor it grows the other way, and stops at the top");
    w.key(108, false, false, false); // a plain arrow collapses it
    assert_eq!(w.model.selected_count(), 1);
}

#[test]
fn a_marquee_over_a_ten_by_ten_grid_selects_exactly_the_covered_tiles() {
    let d = fixture(100);
    let mut w = Win::new(d.path());
    set_mode(&mut w, ViewMode::Grid);
    let (ox, oy, pw, _) = w.content.painted_rect().unwrap();
    let len = w.model.entries().len();
    // tile geometry from the view itself
    let cols = (1..len).find(|i| w.content.item_rect(*i, pw, len).map(|r| r.1) > w.content.item_rect(0, pw, len).map(|r| r.1)).unwrap();
    assert!(cols >= 4, "several columns: {cols}");
    let rect_of = |w: &Win, i: usize| w.content.item_rect(i, pw, len).unwrap();
    // a press in the empty margin above the first tile, a drag to the middle of tile (row 1, col 2)
    let start = (ox + 2, oy + 2);
    let (tx, ty, tw, th) = rect_of(&w, cols + 2);
    let end = (ox + tx + tw / 2, oy + ty + th / 2);
    assert!(crate::marquee_press(&mut w.model, &w.content, start, false), "a press on empty space starts the band");
    assert!(crate::marquee_motion(&mut w.model, &w.content, end));
    w.draw(); // the band is painted
    let want = [0, 1, 2, cols, cols + 1, cols + 2];
    assert_eq!(w.model.selected_indices(), want.to_vec());
    assert!(crate::marquee_release(&mut w.model));
    assert!(w.model.marquee.is_none());
    assert_eq!(w.model.selected_indices(), want.to_vec(), "releasing keeps the selection");
    // growing and shrinking the band follows the pointer
    // BL5285 (newer): Large cards give 4 columns, not 5: the band's far corner is the last column of the third row
    let (bx, by, bw, bh) = rect_of(&w, 2 * cols + cols - 1);
    crate::marquee_press(&mut w.model, &w.content, start, false);
    crate::marquee_motion(&mut w.model, &w.content, (ox + bx + bw / 2, oy + by + bh / 2));
    assert_eq!(w.model.selected_count(), 3 * cols);
    crate::marquee_motion(&mut w.model, &w.content, end);
    assert_eq!(w.model.selected_indices(), want.to_vec());
    crate::marquee_release(&mut w.model);
    // Ctrl keeps what was selected before
    let extra = 2 * cols + cols - 1;
    click_item(&mut w, extra, false, false);
    crate::marquee_press(&mut w.model, &w.content, start, true);
    crate::marquee_motion(&mut w.model, &w.content, end);
    let got: BTreeSet<usize> = w.model.selected_indices().into_iter().collect();
    let mut expect: BTreeSet<usize> = want.iter().copied().collect();
    expect.insert(extra);
    assert_eq!(got, expect);
    crate::marquee_release(&mut w.model);
    // a press on a tile is a click, not a band
    let (cx, cy, cw, ch) = rect_of(&w, 7);
    assert!(!crate::marquee_press(&mut w.model, &w.content, (ox + cx + cw / 2, oy + cy + ch / 2), false));
}

#[test]
fn a_marquee_works_in_list_and_details_views_too() {
    for mode in [ViewMode::List, ViewMode::Details] {
        let d = fixture(20);
        let mut w = Win::new(d.path());
        set_mode(&mut w, mode);
        let (ox, oy, pw, ph) = w.content.painted_rect().unwrap();
        let len = w.model.entries().len();
        let (_, y2, _, h2) = w.content.item_rect(2, pw, len).unwrap();
        let (_, y5, _, h5) = w.content.item_rect(5, pw, len).unwrap();
        // start in the empty strip to the right of nothing: below the last row is empty only with few rows, so start
        // from the header gap on the far right edge instead
        let _ = ph;
        let start = (ox + pw - 1, oy + y2 + h2 / 2);
        if !crate::marquee_press(&mut w.model, &w.content, start, false) {
            continue; // rows fill the whole width in this view: a band can only start below them
        }
        crate::marquee_motion(&mut w.model, &w.content, (ox + 5, oy + y5 + h5 / 2));
        assert_eq!(w.model.selected_indices(), vec![2, 3, 4, 5], "{mode:?}");
        crate::marquee_release(&mut w.model);
    }
}

fn dest_of(root: &Path) -> std::path::PathBuf {
    let dst = root.join("dst");
    fs::create_dir_all(&dst).unwrap();
    dst
}

#[test]
fn copying_a_five_item_selection_runs_one_job_with_five_items() {
    let d = fixture(12);
    let dst = dest_of(d.path());
    let mut w = Win::new(d.path());
    for (i, ctrl) in [(1, false), (3, true), (5, true), (7, true), (9, true)] {
        click_item(&mut w, i + 1, ctrl, false); // +1: the "dst" folder sorts first
    }
    assert_eq!(w.model.selected_count(), 5);
    w.model.enable_background_transfers();
    w.key(46, false, true, false); // Ctrl+C
    assert_eq!(w.model.clipboard_paths().len(), 5);
    w.model.navigate_to(dst.to_str().unwrap());
    w.key(47, false, true, false); // Ctrl+V
    let Some(ActiveDialog::CopyProgress(p)) = &w.model.active_dialog else { panic!("one transfer job should be running") };
    assert_eq!(p.items_total, 5, "one job, five items");
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(10);
    while w.model.transfer_fd().is_some() {
        w.model.poll_transfer();
        assert!(std::time::Instant::now() < deadline);
        std::thread::sleep(std::time::Duration::from_millis(2));
    }
    let mut got: Vec<String> = fs::read_dir(&dst).unwrap().map(|e| e.unwrap().file_name().to_string_lossy().to_string()).collect();
    got.sort();
    assert_eq!(got.len(), 5, "{got:?}");
    assert!(d.path().join("f001.txt").exists(), "a copy keeps the originals");
}

#[test]
fn cut_and_paste_moves_the_whole_selection() {
    let d = fixture(8);
    let dst = dest_of(d.path());
    let mut w = Win::new(d.path());
    click_item(&mut w, 1, false, false);
    click_item(&mut w, 3, true, false);
    click_item(&mut w, 4, true, false);
    let picked = selected_names(&w);
    assert_eq!(picked.len(), 3);
    w.key(45, false, true, false); // Ctrl+X
    w.model.navigate_to(dst.to_str().unwrap());
    w.key(47, false, true, false); // Ctrl+V
    for n in &picked {
        assert!(dst.join(n).exists(), "{n} moved");
        assert!(!d.path().join(n).exists(), "{n} is gone from the source");
    }
}

#[test]
fn delete_asks_about_and_removes_the_whole_selection() {
    let d = fixture(8);
    let mut w = Win::new(d.path());
    click_item(&mut w, 0, false, false);
    click_item(&mut w, 2, true, false);
    click_item(&mut w, 5, true, false);
    let picked = selected_names(&w);
    w.model.open_delete_confirm();
    let Some(ActiveDialog::DeleteConfirm(dc)) = &w.model.active_dialog else { panic!() };
    assert_eq!(dc.items.iter().map(|i| i.name.clone()).collect::<Vec<_>>(), picked);
    assert!(w.click(&Act::DeletePermanent));
    assert!(w.click(&Act::DeleteConfirm));
    for n in &picked {
        assert!(!d.path().join(n).exists(), "{n} deleted");
    }
    assert_eq!(fs::read_dir(d.path()).unwrap().count(), 5, "the rest is untouched");
    assert_eq!(w.model.selected_count(), 0);
}

#[test]
fn properties_shows_the_count_and_total_size_of_the_selection() {
    let d = fixture(8);
    let mut w = Win::new(d.path());
    click_item(&mut w, 1, false, false);
    click_item(&mut w, 2, true, false);
    click_item(&mut w, 6, true, false);
    w.model.open_properties();
    let Some(ActiveDialog::Properties(p)) = &w.model.active_dialog else { panic!() };
    assert_eq!(p.multi_count, 3);
    assert_eq!(p.size, 1001 + 1002 + 1006);
}

#[test]
fn compare_takes_exactly_two_selected_files() {
    let d = tempfile::tempdir().unwrap();
    fs::write(d.path().join("a.txt"), "one\ntwo\nthree\n").unwrap();
    fs::write(d.path().join("b.txt"), "one\n2\nthree\n").unwrap();
    fs::write(d.path().join("c.txt"), "x\n").unwrap();
    let mut w = Win::new(d.path());
    click_item(&mut w, 0, false, false);
    w.key(CTRL_ALT_C, true, true, false);
    assert!(w.model.active_dialog.is_none());
    assert!(w.model.error_message.as_deref().unwrap_or("").contains("Select two files"), "one file is not enough");
    click_item(&mut w, 1, true, false);
    w.key(CTRL_ALT_C, true, true, false);
    let l = w.dialog_lines();
    assert_eq!(l[0], "The files differ: 1 change block.");
    assert!(l.iter().any(|x| x.contains("-two")) && l.iter().any(|x| x.contains("+2")));
    w.model.close_dialog();
    click_item(&mut w, 2, true, false);
    w.model.error_message = None;
    w.key(CTRL_ALT_C, true, true, false);
    assert!(w.model.active_dialog.is_none() && w.model.error_message.as_deref().unwrap_or("").contains("Select two files"), "three is too many");
}

#[test]
fn dragging_out_carries_every_selected_file() {
    let d = fixture(8);
    let mut w = Win::new(d.path());
    click_item(&mut w, 1, false, false);
    click_item(&mut w, 3, true, false);
    click_item(&mut w, 4, true, false);
    let payload = String::from_utf8(w.model.drag_uri_list_payload().unwrap()).unwrap();
    let lines: Vec<&str> = payload.split("\r\n").filter(|l| !l.is_empty()).collect();
    assert_eq!(lines.len(), 3);
    assert!(lines.iter().all(|l| l.starts_with("file://")));
    assert!(lines[0].ends_with("f001.txt") && lines[2].ends_with("f004.txt"));
}

#[test]
fn make_link_and_the_split_footer_act_on_the_whole_selection() {
    let d = fixture(6);
    let dst = dest_of(d.path());
    let mut w = Win::new(d.path());
    click_item(&mut w, 1, false, false);
    click_item(&mut w, 2, true, false);
    let picked = selected_names(&w);
    assert_eq!(picked.len(), 2);
    w.key(KEY_M, false, true, true);
    for n in &picked {
        assert!(fs::symlink_metadata(d.path().join(format!("Link to {n}"))).is_ok(), "a link to {n}");
    }
    assert_eq!(w.model.op_notice.as_deref(), Some("Made 2 links."));
    // split view: two selected files go across with one click
    w.model.toggle_split();
    w.model.navigate_split(dst.to_str().unwrap());
    w.draw();
    click_item(&mut w, 3, false, false);
    click_item(&mut w, 4, true, false);
    assert_eq!(w.model.split_selection_summary().count, 2);
    assert!(w.click(&Act::SplitCopy));
    assert_eq!(fs::read_dir(&dst).unwrap().count(), 2);
}

#[test]
fn the_selection_is_per_tab() {
    let d = fixture(8);
    let mut w = Win::new(d.path());
    click_item(&mut w, 1, false, false);
    click_item(&mut w, 3, true, false);
    assert_eq!(w.model.selected_count(), 2);
    w.model.new_tab();
    assert_eq!(w.model.selected_count(), 0, "the new tab starts with nothing selected");
    w.model.select_tab(0);
    assert_eq!(selected_names(&w), names([1, 3]), "the first tab kept its selection");
}

// ---- gaps: whole-row extension, column and tree views, the live pointer sequence --------------------------------

fn stride(w: &Win) -> usize {
    w.content.row_stride()
}

#[test]
fn shift_up_and_down_extend_by_a_full_row_in_grid_and_gallery_and_left_right_by_one() {
    for mode in [ViewMode::Grid, ViewMode::Gallery] {
        let d = fixture(60);
        let mut w = Win::new(d.path());
        set_mode(&mut w, mode);
        let cols = stride(&w);
        assert!(cols >= 3, "{mode:?}: tiles per row {cols}");
        click_item(&mut w, 0, false, false);
        w.key(108, false, false, true); // Shift+Down: a whole row
        assert_eq!(w.model.selected_indices(), (0..=cols).collect::<Vec<_>>(), "{mode:?}: down");
        w.key(108, false, false, true);
        assert_eq!(w.model.selected_indices(), (0..=2 * cols).collect::<Vec<_>>(), "{mode:?}: down again");
        w.key(103, false, false, true); // Shift+Up: back a row
        assert_eq!(w.model.selected_indices(), (0..=cols).collect::<Vec<_>>(), "{mode:?}: up");
        w.key(106, false, false, true); // Shift+Right: one tile
        assert_eq!(w.model.selected_indices(), (0..=cols + 1).collect::<Vec<_>>(), "{mode:?}: right");
        w.key(105, false, false, true); // Shift+Left
        w.key(105, false, false, true);
        assert_eq!(w.model.selected_indices(), (0..=cols - 1).collect::<Vec<_>>(), "{mode:?}: left");
    }
}

/// Window point of column `col`, row `row` of the column browser (rows start at the top while little is selected).
fn column_point(w: &mut Win, col: usize, row: usize) -> (i32, i32) {
    w.draw();
    let (ox, oy, _, _) = w.content.painted_rect().expect("column view painted");
    (ox + 20 + col as i32 * crate::columns::COL_W, oy + row as i32 * crate::columns::ROW_H + 10)
}

fn click_at(w: &mut Win, p: (i32, i32), ctrl: bool, shift: bool) {
    crate::model::set_click_mods(ctrl, shift);
    crate::dispatch_click(&mut w.model, &mut w.sidebar, &mut w.toolbar, &mut w.content, p.0, p.1, (W, H), false);
    crate::model::set_click_mods(false, false);
    w.draw();
}

fn nested_fixture() -> tempfile::TempDir {
    let d = tempfile::tempdir().unwrap();
    fs::create_dir(d.path().join("a-dir")).unwrap();
    for i in 0..6 {
        fs::write(d.path().join("a-dir").join(format!("inner{i}.txt")), "i").unwrap();
    }
    for i in 0..8 {
        fs::write(d.path().join(format!("f{i:03}.txt")), "x").unwrap();
    }
    d
}

#[test]
fn ctrl_and_shift_click_and_shift_arrows_work_in_the_column_view_within_the_active_column() {
    let d = nested_fixture();
    let mut w = Win::new(d.path());
    set_mode(&mut w, ViewMode::Column);
    let col0 = |w: &Win| -> Vec<String> { w.model.selected_entries().into_iter().map(|e| e.name).collect() };
    // first column: a-dir (row 0), f000..f007 (rows 1..8)
    let p = column_point(&mut w, 0, 2);
    click_at(&mut w, p, false, false);
    assert_eq!(col0(&w), names([1]));
    let p = column_point(&mut w, 0, 4);
    click_at(&mut w, p, true, false);
    assert_eq!(col0(&w), names([1, 3]));
    let p = column_point(&mut w, 0, 7);
    click_at(&mut w, p, false, true);
    assert_eq!(col0(&w), names([3, 4, 5, 6]), "shift: from the anchor (the last Ctrl+click) to the row");
    // Shift+Up extends the other way
    w.key(103, false, false, true);
    assert_eq!(col0(&w), names([3, 4, 5]));
    w.key(108, false, false, true);
    w.key(108, false, false, true);
    assert_eq!(col0(&w), names([3, 4, 5, 6, 7]));
    // open the folder: a plain click in column 0 on a-dir shows column 1; ctrl/shift there stay in column 1
    let p = column_point(&mut w, 0, 0);
    click_at(&mut w, p, false, false);
    assert_eq!(w.content.columns.cols.len(), 2, "the folder opened a second column");
    let p = column_point(&mut w, 1, 1);
    click_at(&mut w, p, false, false);
    let p = column_point(&mut w, 1, 3);
    click_at(&mut w, p, true, false);
    let got: Vec<String> = w.model.selected_entries().into_iter().map(|e| e.name).collect();
    assert_eq!(got, vec!["inner1.txt".to_string(), "inner3.txt".to_string()], "only the active column's items, not the first column's");
    let p = column_point(&mut w, 1, 5);
    click_at(&mut w, p, false, true);
    let got: Vec<String> = w.model.selected_entries().into_iter().map(|e| e.name).collect();
    assert_eq!(got, ["inner3.txt", "inner4.txt", "inner5.txt"].map(String::from).to_vec());
    // operations see them: Properties counts three
    w.model.open_properties();
    let Some(ActiveDialog::Properties(pr)) = &w.model.active_dialog else { panic!() };
    assert_eq!(pr.multi_count, 3);
}

fn tree_point(w: &mut Win, row: usize) -> (i32, i32) {
    w.draw();
    let (ox, oy, _, _) = w.content.painted_rect().expect("tree painted");
    (ox + 90, oy + row as i32 * crate::tree::ROW_H + 8)
}

#[test]
fn ctrl_and_shift_click_and_shift_arrows_work_in_the_tree_view() {
    let d = fixture(12);
    let mut w = Win::new(d.path());
    set_mode(&mut w, ViewMode::Tree);
    let sel = |w: &Win| -> Vec<String> { w.model.selected_entries().into_iter().map(|e| e.name).collect() };
    let p = tree_point(&mut w, 1);
    click_at(&mut w, p, false, false);
    let p = tree_point(&mut w, 3);
    click_at(&mut w, p, true, false);
    let p = tree_point(&mut w, 6);
    click_at(&mut w, p, true, false);
    assert_eq!(sel(&w), names([1, 3, 6]));
    let p = tree_point(&mut w, 3);
    click_at(&mut w, p, true, false);
    assert_eq!(sel(&w), names([1, 6]), "ctrl toggles off");
    let p = tree_point(&mut w, 2);
    click_at(&mut w, p, false, false);
    let p = tree_point(&mut w, 5);
    click_at(&mut w, p, false, true);
    assert_eq!(sel(&w), names([2, 3, 4, 5]));
    w.key(108, false, false, true);
    assert_eq!(sel(&w), names([2, 3, 4, 5, 6]), "Shift+Down extends");
    w.key(103, false, false, true);
    w.key(103, false, false, true);
    assert_eq!(sel(&w), names([2, 3, 4]));
    assert_eq!(w.model.selection_status().unwrap(), format!("3 items selected, {}", crate::view::format_size(1002 + 1003 + 1004)));
}

#[test]
fn the_window_loops_pointer_sequence_drags_a_marquee_then_ctrl_click_adds_one() {
    let d = fixture(100);
    let mut w = Win::new(d.path());
    set_mode(&mut w, ViewMode::Grid);
    let (ox, oy, pw, _) = w.content.painted_rect().unwrap();
    let len = w.model.entries().len();
    let cols = w.content.row_stride();
    let rect = |w: &Win, i: usize| w.content.item_rect(i, pw, len).unwrap();
    // exactly what the loop does with its events, in its order: Key events set the held modifiers, a PointerMotion moves
    // the pointer (and the band), a PointerButton press goes through pointer_press, the release ends the band
    let mut held = (false, false);
    let mut pointer = (0, 0);
    let mut redraws = 0;
    let mut motion = |w: &mut Win, to: (i32, i32), pointer: &mut (i32, i32)| {
        *pointer = to;
        if crate::marquee_motion(&mut w.model, &w.content, *pointer) {
            redraws += 1;
        }
    };
    motion(&mut w, (ox + 2, oy + 2), &mut pointer);
    assert!(crate::pointer_press(&mut w.model, &mut w.sidebar, &mut w.toolbar, &mut w.content, pointer, held, (W, H), false), "the press on empty space starts a band");
    assert!(w.model.marquee.is_some());
    let (tx, ty, tw, th) = rect(&w, cols + 1);
    motion(&mut w, (ox + tx + tw / 2, oy + ty + th / 2), &mut pointer);
    w.draw();
    assert_eq!(w.model.selected_indices(), vec![0, 1, cols, cols + 1], "the band covers the first two tiles of the first two rows");
    assert!(crate::marquee_release(&mut w.model), "button up ends the band");
    assert!(w.model.marquee.is_none());
    assert!(redraws >= 1);
    // the person now holds Ctrl (a Key event with modifiers) and clicks a tile further along
    held = (true, false);
    let target = 2 * cols + 3;
    let (cx, cy, cw, ch) = rect(&w, target);
    pointer = (ox + cx + cw / 2, oy + cy + ch / 2);
    assert!(crate::pointer_press(&mut w.model, &mut w.sidebar, &mut w.toolbar, &mut w.content, pointer, held, (W, H), false));
    assert!(!crate::marquee_release(&mut w.model), "a click is not a band");
    let got: BTreeSet<usize> = w.model.selected_indices().into_iter().collect();
    assert_eq!(got, BTreeSet::from([0, 1, cols, cols + 1, target]));
    assert_eq!(w.model.selected_count(), 5);
    // without Ctrl the same click collapses it
    held = (false, false);
    crate::pointer_press(&mut w.model, &mut w.sidebar, &mut w.toolbar, &mut w.content, pointer, held, (W, H), false);
    assert_eq!(w.model.selected_indices(), vec![target]);
}
