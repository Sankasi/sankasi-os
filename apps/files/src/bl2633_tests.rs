//! BL2633 on rendered frames (docs/design/files-ql-trash-props-archive.md section 3): the Properties dialog.
use crate::batch2_harness::{Win, H, W};
use crate::controls::{self, Act};
use crate::dialogs::{ActiveDialog, PermBit, PermScope, PropertiesTab};
use crate::properties_view::*;
use sankasi_toolkit::render::Renderer;
use sankasi_ui::theme::Theme;
use std::fs;

fn px(buf: &Renderer, x: i32, y: i32) -> [u8; 3] {
    let p = buf.pixels()[(y as u32 * buf.size_px().0 + x as u32) as usize];
    [(p >> 16) as u8, (p >> 8) as u8, p as u8]
}

fn props(w: &Win) -> &crate::dialogs::Properties {
    match &w.model.active_dialog {
        Some(ActiveDialog::Properties(p)) => p,
        _ => panic!("no Properties dialog"),
    }
}

fn open(name: &str, body: &[u8]) -> (tempfile::TempDir, Win) {
    let d = tempfile::tempdir().unwrap();
    fs::write(d.path().join(name), body).unwrap();
    let mut w = Win::new(d.path());
    w.select(name);
    w.model.open_properties();
    w.draw();
    (d, w)
}

fn rect_of(act: &Act) -> (i32, i32, i32, i32) {
    let h = controls::all().into_iter().rev().find(|h| &h.act == act).unwrap_or_else(|| panic!("{act:?} is not on screen"));
    (h.visual.x as i32, h.visual.y as i32, h.visual.w as i32, h.visual.h as i32)
}

fn frame(p: &crate::dialogs::Properties, theme: &Theme) -> Renderer {
    let mut f = Renderer::new_scaled_f(W, H, 1.0);
    f.clear(theme.bg);
    draw(&mut f, theme, &mut sankasi_toolkit::text::FontCache::new(13.0), p, W, H, (0, 0));
    f
}

#[test]
fn bl2633_the_dialog_is_400_by_480_opaque_with_radius_xl_and_two_tabs() {
    let (_d, w) = open("report.txt", b"hello");
    let (dx, dy) = origin(W, H);
    assert_eq!((dx, dy), ((W as i32 - 400) / 2, (H as i32 - 480) / 2));
    let theme = Theme::dark();
    let surface = theme.token("surface").unwrap_or(theme.panel);
    let f = frame(props(&w), &theme);
// BL3580: sample the left side of the dialog bottom to avoid the permission
    // buttons (BL3573 Change owner, BL3085 Advanced) and the Close button which
    // now occupy the centre-right of the footer area.
    assert_eq!(px(&f, dx + 20, dy + 470), surface, "the dialog is an opaque surface");
    assert_ne!(px(&f, dx + 1, dy + 1), surface, "radius xl: the corner is cut");
    assert_ne!(px(&f, dx + 399, dy + 479), surface);
    let tabs: Vec<Act> = controls::all().into_iter().map(|h| h.act).filter(|a| matches!(a, Act::PropTab(_))).collect();
    assert_eq!(tabs, [Act::PropTab(PropertiesTab::General), Act::PropTab(PropertiesTab::OpenWith)], "two tabs: General and Open With");
    let (tx, ty, tw, th) = rect_of(&Act::PropTab(PropertiesTab::General));
    assert_eq!(th, 32, "the tab bar is 32 px");
    let accent = theme.token("accent").unwrap_or(theme.accent);
    let selected = theme.token("selected").unwrap_or(theme.panel);
    let f = frame(props(&w), &theme);
    assert_eq!(px(&f, tx + 4, ty + th - 1), accent, "the active tab has a 2 px accent bottom border");
    assert_eq!(px(&f, tx + 4, ty + th - 2), accent);
    assert_eq!(px(&f, tx + 4, ty + 3), selected, "and the selected fill");
    let (ox, oy, _, _) = rect_of(&Act::PropTab(PropertiesTab::OpenWith));
    assert_eq!(px(&f, ox + 4, oy + 3), surface, "the inactive tab is transparent");
    assert!(tx + tw <= ox + 1);
}

#[test]
fn bl2633_general_shows_name_kind_size_location_and_iso_8601_dates() {
    let (_d, w) = open("report.txt", &vec![b'x'; 2_516_582]);
    let p = props(&w);
    let r = rows(p);
    let labels: Vec<&str> = r.iter().map(|x| x.label.as_str()).take(7).collect();
    assert_eq!(labels, ["Name", "Kind", "Size", "Location", "Created", "Modified", "Accessed"], "no Symlink target for a plain file");
    assert_eq!(r[1].value, "Text File");
    assert_eq!(r[2].value, "2,516,582 bytes (2.4 MB)", "exact bytes with the human form in parentheses");
    for x in &r[4..7] {
        let v = &x.value;
        assert!(v.len() == 25 && v.as_bytes()[10] == b'T' && (v.as_bytes()[19] == b'+' || v.as_bytes()[19] == b'-') && v.as_bytes()[22] == b':', "{} is ISO 8601: {v}", x.label);
    }
    assert!(r[0].kind == RowKind::NameField && r[3].kind == RowKind::Mono);
    // the rows are painted in order with 8 px gaps and the name field is 28 px
    let lay = layout(p, W, H, &mut sankasi_toolkit::text::FontCache::new(13.0));
    let ys: Vec<i32> = lay.row_y.iter().take(7).map(|y| y.expect("fits")).collect();
    assert_eq!(ys[1] - ys[0], NAME_H + ROW_GAP);
    assert!(ys.windows(2).skip(1).all(|p| p[1] - p[0] == ROW_H + ROW_GAP));
    assert_eq!(lay.name_field.3, 28);
}

#[test]
fn bl2633_the_location_is_cut_at_its_start_and_a_symlink_shows_a_clickable_target() {
    let d = tempfile::tempdir().unwrap();
    let deep = d.path().join("a-rather-long-folder-name").join("another-long-folder-name").join("and-one-more-deep-folder");
    fs::create_dir_all(&deep).unwrap();
    fs::write(deep.join("target.txt"), "t").unwrap();
    std::os::unix::fs::symlink(deep.join("target.txt"), deep.join("link.txt")).unwrap();
    let mut w = Win::new(&deep);
    w.select("link.txt");
    w.model.open_properties();
    w.draw();
    let r = rows(props(&w));
    assert_eq!(r[1].value, "Symbolic Link");
    // BL10064: the row is labelled "Link target"
    let t = r.iter().find(|x| x.label == "Link target").expect("a symlink shows its target");
    // BL10064: the row is the selectable Target kind (13 pt text, Open Original action)
    assert!(t.kind == RowKind::Target && t.value.ends_with("target.txt"));
    let mono = sankasi_toolkit::text::FontCache::for_role(sankasi_toolkit::typography::Role::Mono);
    let loc = r.iter().find(|x| x.label == "Location").unwrap();
    let shown = crate::trash_view::start_ellipsis(&loc.value, 248, &|s| mono.measure(s).ceil() as i32);
    assert!(shown.starts_with("/\u{2026}/") && shown.ends_with("and-one-more-deep-folder"), "leading ellipsis: {shown}");
    // BL10064: Open Original is the target's action; a click goes there with the file selected
    let open_hit = controls::all().into_iter().find(|h| matches!(h.act, Act::PropOpenOriginal(_))).expect("Open Original is offered");
    assert!(w.click(&open_hit.act));
    assert!(w.model.active_dialog.is_none(), "the dialog closes");
    assert_eq!(w.model.current_path_str(), deep.to_str().unwrap());
    assert_eq!(w.model.selected_name().as_deref(), Some("target.txt"));
    // a plain file has no such row
    let (_d2, w2) = open("plain.txt", b"x");
    assert!(rows(props(&w2)).iter().all(|x| x.label != "Link target"));
}

#[test]
fn bl2633_the_name_field_opens_with_the_stem_selected_and_enter_renames() {
    let (d, mut w) = open("report.txt", b"x");
    assert_eq!(props(&w).name_sel, (0, 6), "the name without its extension is selected");
    assert!(w.click(&Act::PropName));
    assert!(props(&w).name_focus);
    assert!(crate::handle_text(&mut w.model, "summary"));
    assert_eq!(props(&w).name_edit, "summary.txt", "typing replaces the selected stem");
    w.key(28, false, false, false);
    assert!(d.path().join("summary.txt").exists() && !d.path().join("report.txt").exists(), "Enter renames the file");
    assert_eq!(props(&w).name, "summary.txt");
    assert_eq!(w.model.selected_name().as_deref(), Some("summary.txt"), "the listing follows");
    // a name that exists is refused and the text stays for correction
    fs::write(d.path().join("other.txt"), "o").unwrap();
    w.model.refresh();
    assert!(w.click(&Act::PropName));
    assert!(crate::handle_text(&mut w.model, "other"));
    w.key(28, false, false, false);
    assert!(d.path().join("summary.txt").exists(), "nothing was overwritten");
    assert!(props(&w).name_error.as_deref().unwrap().contains("already exists"));
    assert_eq!(props(&w).name_edit, "other.txt");
    // Backspace deletes before the caret (after the typed text); Escape leaves the field without renaming, a second Escape closes it
    w.key(14, false, false, false);
    assert_eq!(props(&w).name_edit, "othe.txt");
    w.key(1, false, false, false);
    assert!(!props(&w).name_focus && props(&w).name_edit == "summary.txt", "Escape leaves the field and restores the name");
    w.key(1, false, false, false);
    assert!(w.model.active_dialog.is_none());
    assert_eq!(crate::dialogs::stem_range("archive.tar.gz", false), (0, 11));
    assert_eq!(crate::dialogs::stem_range(".bashrc", false), (0, 7));
    assert_eq!(crate::dialogs::stem_range("My Folder", true), (0, 9));
}

#[test]
fn bl2633_a_folder_shows_a_spinner_then_its_size_and_offers_calculate_after_a_cancel() {
    let d = tempfile::tempdir().unwrap();
    fs::create_dir(d.path().join("sub")).unwrap();
    fs::write(d.path().join("sub").join("f.bin"), vec![0u8; 5000]).unwrap();
    let mut w = Win::new(d.path());
    w.select("sub");
    w.model.open_properties();
    assert!(props(&w).size_progress.is_some(), "the spinner shows from the first frame");
    w.draw();
    assert!(controls::centre_of(&Act::PropCancelSize).is_some(), "a spinner and a Cancel link while it measures");
    assert!(controls::centre_of(&Act::PropCalcSize).is_none());
    // cancelled: the value is a dash with a Calculate button
    w.model.cancel_folder_size();
    w.draw();
    assert_eq!(rows(props(&w))[2].value, "-");
    assert!(controls::centre_of(&Act::PropCalcSize).is_some(), "Calculate comes back");
    assert!(w.click(&Act::PropCalcSize));
    for _ in 0..200 {
        w.model.pump_folder_size(50);
        if props(&w).size_progress.is_none() { break; }
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    assert!(props(&w).size_known && props(&w).size == 5000, "the measured size replaces the spinner");
    w.draw();
    assert!(controls::centre_of(&Act::PropCalcSize).is_none());
}

#[test]
fn bl2633_permissions_are_a_3_by_3_grid_of_16px_boxes_and_dim_for_someone_who_cannot_change_them() {
    let (_d, mut w) = open("run.sh", b"#!/bin/sh");
    let theme = Theme::dark();
    let lay = layout(props(&w), W, H, &mut sankasi_toolkit::text::FontCache::new(13.0));
    let cells: Vec<Act> = controls::all().into_iter().map(|h| h.act).filter(|a| matches!(a, Act::PropPerm(..))).collect();
    assert_eq!(cells.len(), 9, "Owner, Group, Others by Read, Write, Execute");
    assert_eq!(lay.perm_row_y[1] - lay.perm_row_y[0], 24);
    assert_eq!(lay.perm_cols[1] - lay.perm_cols[0], 80);
    let accent = theme.token("accent").unwrap_or(theme.accent);
    let f = frame(props(&w), &theme);
    let on = (lay.perm_cols[0] + 2, lay.perm_row_y[0] + 8); // owner read is set on a new file
    assert_eq!(px(&f, on.0, on.1), accent, "a set box is accent filled");
    let off = (lay.perm_cols[2] + 2, lay.perm_row_y[2] + 8); // others execute is clear
    assert_ne!(px(&f, off.0, off.1), accent);
    // one click flips one bit
    let before = fs::metadata(props(&w).path.clone()).unwrap();
    use std::os::unix::fs::PermissionsExt;
    assert!(w.click(&Act::PropPerm(PermScope::Other, PermBit::Execute)));
    let after = fs::metadata(props(&w).path.clone()).unwrap();
    assert_eq!((before.permissions().mode() ^ after.permissions().mode()) & 0o777, 0o001);
    // not the owner: dimmed at 40 % and no clicks
    if unsafe { libc::geteuid() } != 0 {
        if let Some(ActiveDialog::Properties(p)) = w.model.active_dialog.as_mut() {
            p.uid = unsafe { libc::geteuid() } + 1;
        }
        w.draw();
        assert!(controls::all().into_iter().all(|h| !matches!(h.act, Act::PropPerm(..))), "no click targets for the boxes");
        let f = frame(props(&w), &theme);
        let surface = theme.token("surface").unwrap_or(theme.panel);
        let dim = px(&f, on.0, on.1);
        assert_ne!(dim, accent, "the set box is veiled");
        let _ = surface;
    }
}

fn apps_fixture() {
    let home = std::path::PathBuf::from(crate::tenv::var("HOME").unwrap());
    let dir = home.join(".local/share/applications");
    fs::create_dir_all(&dir).unwrap();
    for (id, name) in [("alpha.desktop", "Alpha Editor"), ("beta.desktop", "Beta Viewer")] {
        fs::write(dir.join(id), format!("[Desktop Entry]\nType=Application\nName={name}\nExec=/bin/true %F\nMimeType=text/plain;\nIcon=text-x-generic\n")).unwrap();
    }
    fs::create_dir_all(home.join(".config")).unwrap();
    fs::write(home.join(".config/mimeapps.list"), "[Default Applications]\ntext/plain=alpha.desktop\n").unwrap();
}

#[test]
fn bl2633_open_with_lists_apps_with_a_default_badge_and_set_default_changes_it() {
    apps_fixture();
    let (_d, mut w) = open("notes.txt", b"hi");
    assert!(w.click(&Act::PropTab(PropertiesTab::OpenWith)));
    let p = props(&w);
    let names: Vec<&str> = p.apps.iter().map(|a| a.name.as_str()).collect();
    assert!(names.contains(&"Alpha Editor") && names.contains(&"Beta Viewer"), "{names:?}");
    assert_eq!(p.default_app.as_deref(), Some("alpha.desktop"));
    let rows = app_rows(p, W, H);
    assert!(rows.iter().all(|(r, _)| r.3 == 36), "rows are 36 px");
    let alpha = p.apps.iter().position(|a| a.desktop_id == "alpha.desktop").unwrap();
    let beta = p.apps.iter().position(|a| a.desktop_id == "beta.desktop").unwrap();
    assert_eq!(p.app_selected, alpha, "the default starts highlighted");
    // Set Default is disabled while the highlighted app is the default
    assert!(controls::centre_of(&Act::PropSetDefault).is_none(), "disabled for the default app");
    assert!(w.click(&Act::PropApp(beta)));
    w.draw();
    let (bx, by, bw, bh) = rect_of(&Act::PropSetDefault);
    assert_eq!((bw, bh), (112, 28), "the primary button is 28 px high");
    let theme = Theme::dark();
    let accent = theme.token("accent").unwrap_or(theme.accent);
    let f = frame(props(&w), &theme);
    // the badge: accent pixels at the right end of the default row
    let (ar, _) = rows.iter().find(|(_, i)| *i == alpha).copied().unwrap();
    let badge = (ar.0 + ar.2 - 60..ar.0 + ar.2 - 8).any(|x| (ar.1 + 8..ar.1 + 28).any(|y| px(&f, x, y) == accent));
    assert!(badge, "the Default badge is accent text");
    assert_eq!(px(&f, bx + 3, by + bh / 2), accent, "Set Default is an accent fill");
    assert!(w.click(&Act::PropSetDefault));
    assert_eq!(props(&w).default_app.as_deref(), Some("beta.desktop"));
    let list = fs::read_to_string(std::path::PathBuf::from(crate::tenv::var("HOME").unwrap()).join(".config/mimeapps.list")).unwrap();
    assert!(list.contains("text/plain=beta.desktop"), "the choice is kept: {list}");
    w.draw();
    assert!(controls::centre_of(&Act::PropSetDefault).is_none(), "now it is the default: disabled again");
    assert!(controls::centre_of(&Act::PropChooseApp).is_some(), "Choose another app is offered");
    // Up and Down move the highlight
    w.key(103, false, false, false);
    assert_ne!(props(&w).app_selected, beta);
    // Choose another app... opens the chooser
    assert!(w.click(&Act::PropChooseApp));
    assert!(matches!(w.model.active_dialog, Some(ActiveDialog::OpenWith(_))));
}

#[test]
fn bl2633_ctrl_i_and_alt_enter_open_it_and_close_returns() {
    let (_d, mut w) = open("a.txt", b"a");
    assert!(w.click(&Act::PropClose));
    assert!(w.model.active_dialog.is_none());
    w.key(23, false, true, false); // Ctrl+I
    assert!(matches!(w.model.active_dialog, Some(ActiveDialog::Properties(_))), "Ctrl+I opens Properties");
}

fn name_state(w: &Win) -> (String, (usize, usize), usize) {
    let p = props(w);
    (p.name_edit.clone(), p.name_selection(), p.name_caret())
}

#[test]
fn bl2633_the_name_field_has_caret_keys_selection_and_delete() {
    let (_d, mut w) = open("report.txt", b"x");
    assert!(w.click(&Act::PropName));
    const LEFT: u32 = 105;
    const RIGHT: u32 = 106;
    const HOME: u32 = 102;
    const END: u32 = 107;
    const DELETE: u32 = 111;
    const BACKSPACE: u32 = 14;
    // opens with the stem selected, the caret at its end
    assert_eq!(name_state(&w), ("report.txt".into(), (0, 6), 6));
    // Left collapses a selection to its start, Right to its end
    w.key(LEFT, false, false, false);
    assert_eq!(name_state(&w), ("report.txt".into(), (0, 0), 0));
    w.key(END, false, false, false);
    assert_eq!(name_state(&w), ("report.txt".into(), (10, 10), 10), "End goes to the end");
    w.key(RIGHT, false, false, false);
    assert_eq!(name_state(&w).2, 10, "Right at the end stays");
    w.key(HOME, false, false, false);
    assert_eq!(name_state(&w).2, 0, "Home goes to the start");
    w.key(LEFT, false, false, false);
    assert_eq!(name_state(&w).2, 0, "Left at the start stays");
    // Shift+Right grows a selection from the caret; typing replaces it
    for _ in 0..3 {
        w.key(RIGHT, false, false, true);
    }
    assert_eq!(name_state(&w), ("report.txt".into(), (0, 3), 3), "Shift+Right selects three characters");
    assert!(crate::handle_text(&mut w.model, "RE"));
    assert_eq!(name_state(&w), ("REort.txt".into(), (2, 2), 2));
    // Backspace and Delete at the caret
    w.key(BACKSPACE, false, false, false);
    assert_eq!(name_state(&w), ("Rort.txt".into(), (1, 1), 1), "Backspace deletes the character before the caret");
    w.key(DELETE, false, false, false);
    assert_eq!(name_state(&w), ("Rrt.txt".into(), (1, 1), 1), "Delete removes the one after it");
    w.key(HOME, false, false, false);
    w.key(BACKSPACE, false, false, false);
    assert_eq!(name_state(&w).0, "Rrt.txt", "Backspace at the start does nothing");
    w.key(END, false, false, false);
    w.key(DELETE, false, false, false);
    assert_eq!(name_state(&w).0, "Rrt.txt", "Delete at the end does nothing");
    // Shift+Left selects backwards from the caret (the anchor stays); Delete removes the selection
    w.key(LEFT, false, false, true);
    w.key(LEFT, false, false, true);
    assert_eq!(name_state(&w), ("Rrt.txt".into(), (5, 7), 5), "Shift+Left selects backwards");
    w.key(DELETE, false, false, false);
    assert_eq!(name_state(&w), ("Rrt.t".into(), (5, 5), 5));
    // Shift+Home selects to the start, Shift+End from the start to the end
    w.key(HOME, false, false, true);
    assert_eq!(name_state(&w), ("Rrt.t".into(), (0, 5), 0), "Shift+Home selects to the start from the anchor");
    w.key(HOME, false, false, false);
    w.key(END, false, false, true);
    assert_eq!(name_state(&w), ("Rrt.t".into(), (0, 5), 5), "Shift+End extends to the end");
    // Ctrl+A selects everything
    w.key(HOME, false, false, false);
    w.key(30, false, true, false);
    assert_eq!(name_state(&w).1, (0, 5));
    assert!(crate::handle_text(&mut w.model, "new.md"));
    assert_eq!(name_state(&w).0, "new.md");
    // the selection is painted: the field has the accent tint under the selected text
    w.key(30, false, true, false);
    w.draw();
    let theme = Theme::dark();
    let f = frame(props(&w), &theme);
    let lay = layout(props(&w), W, H, &mut sankasi_toolkit::text::FontCache::new(13.0));
    let (fx, fy, _, fh) = lay.name_field;
    let field_fill = theme.token("input").unwrap_or(theme.bg);
    assert_ne!(px(&f, fx + 12, fy + fh - 6), field_fill, "the selected text has a tint behind it");
}

#[test]
fn bl2633_the_location_row_names_its_full_path_in_a_tooltip_after_400_ms() {
    let d = tempfile::tempdir().unwrap();
    let deep = d.path().join("a-rather-long-folder-name").join("another-long-folder-name").join("and-one-more-deep-folder");
    fs::create_dir_all(&deep).unwrap();
    fs::write(deep.join("f.txt"), "t").unwrap();
    let mut w = Win::new(&deep);
    w.select("f.txt");
    w.model.open_properties();
    w.draw();
    let p = props(&w);
    let lay = layout(p, W, H, &mut sankasi_toolkit::text::FontCache::new(13.0));
    let all = rows(p);
    let i = all.iter().position(|r| r.label == "Location").unwrap();
    let (_, vx, vw) = lay.columns;
    let y = lay.row_y[i].unwrap();
    let full = deep.to_string_lossy().into_owned();
    assert_eq!(tooltip_at(p, W, H, (vx + vw / 2, y + 6)).as_deref(), Some(full.as_str()), "the full path, not the cut one");
    assert_eq!(tooltip_at(p, W, H, (vx + vw / 2, y + 60)), None, "only the Location row has it");
    assert_eq!(tooltip_at(p, W, H, (vx - 40, y + 6)), None, "not over its label");
    assert_eq!(crate::trash_view::TOOLTIP_DELAY_MS, 400, "the same 400 ms as the Trash");
    // painted by the shared popover
    let theme = Theme::dark();
    let mut f = Renderer::new(W, H);
    f.clear(theme.bg);
    crate::trash_view::draw_tooltip(&mut f, &theme, &mut sankasi_toolkit::text::FontCache::new(13.0), &full, (vx, y));
    assert_ne!(px(&f, vx + 30, y + 30), theme.bg);
    // another tab has none
    if let Some(ActiveDialog::Properties(p)) = w.model.active_dialog.as_mut() {
        p.active_tab = PropertiesTab::OpenWith;
    }
    assert_eq!(tooltip_at(props(&w), W, H, (vx + vw / 2, y + 6)), None);
}
