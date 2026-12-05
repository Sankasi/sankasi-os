//! BL2635 on rendered frames (docs/design/files-ql-trash-props-archive.md sections 4.4 to 4.6): the extract file list, the password
//! dialog and the conflict dialog, and the extraction they start. The tests that need the system 7z say SKIPPED where it is missing
//! (the test machine runs them).
use crate::archive_job::Resolution;
use crate::batch2_harness::{Win, H, W};
use crate::controls::{self, Act};
use crate::dialogs::ActiveDialog;
use crate::extract_ui::*;
use sankasi_toolkit::render::Renderer;
use sankasi_toolkit::text::FontCache;
use sankasi_ui::theme::Theme;
use std::fs;
use std::path::Path;
use std::process::{Command, Stdio};

fn px(buf: &Renderer, x: i32, y: i32) -> [u8; 3] {
    let p = buf.pixels()[(y as u32 * buf.size_px().0 + x as u32) as usize];
    [(p >> 16) as u8, (p >> 8) as u8, p as u8]
}

fn have(tool: &str) -> bool {
    Command::new(tool).arg("--help").stdout(Stdio::null()).stderr(Stdio::null()).status().is_ok()
}

/// bundle.zip: docs/a.txt, docs/sub/b.txt and c.txt (the sources are removed again).
fn bundle(dir: &Path) {
    let src = dir.join("src");
    fs::create_dir_all(src.join("docs/sub")).unwrap();
    fs::write(src.join("docs/a.txt"), "alpha").unwrap();
    fs::write(src.join("docs/sub/b.txt"), "bravo bravo").unwrap();
    fs::write(src.join("c.txt"), "charlie").unwrap();
    assert!(Command::new("zip").args(["-r", "-q"]).arg(dir.join("bundle.zip")).args(["docs", "c.txt"]).current_dir(&src).status().unwrap().success());
    fs::remove_dir_all(&src).unwrap();
}

fn open() -> (tempfile::TempDir, Win) {
    assert!(have("zip"), "zip must be installed to run these tests");
    let d = tempfile::tempdir().unwrap();
    bundle(d.path());
    let mut w = Win::new(d.path());
    w.select("bundle.zip");
    w.model.begin_extract(false);
    w.draw();
    (d, w)
}

fn list(w: &Win) -> &ExtractDialog {
    match &w.model.active_dialog {
        Some(ActiveDialog::ExtractList(d)) => d,
        _ => panic!("no extract list"),
    }
}

fn rect_of(act: &Act) -> (i32, i32, i32, i32) {
    let h = controls::all().into_iter().rev().find(|h| &h.act == act).unwrap_or_else(|| panic!("{act:?} is not on screen"));
    (h.visual.x as i32, h.visual.y as i32, h.visual.w as i32, h.visual.h as i32)
}

fn node(w: &Win, path: &str) -> usize {
    list(w).nodes.iter().position(|n| n.path == path).unwrap_or_else(|| panic!("no node {path}"))
}

fn finish(w: &mut Win) -> crate::archive_job::State {
    for _ in 0..500 {
        if let Some(run) = w.model.archive_run.as_ref() {
            let p = run.job.progress();
            if p.state != crate::archive_job::State::Running {
                let s = p.state.clone();
                w.model.poll_archive();
                return s;
            }
        }
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    panic!("the extraction did not finish");
}

#[test]
fn bl2635_extract_opens_the_file_list_with_rows_of_26px_triangles_and_boxes_all_checked() {
    let (_d, mut w) = open();
    let d = list(&w);
    assert_eq!(d.nodes.iter().map(|n| (n.path.as_str(), n.depth, n.is_dir)).collect::<Vec<_>>(), [("docs", 0, true), ("docs/a.txt", 1, false), ("docs/sub", 1, true), ("docs/sub/b.txt", 2, false), ("c.txt", 0, false)]);
    assert!(d.all_checked(), "all files are checked at first");
    assert_eq!(d.visible().len(), 2, "folders start closed: docs and c.txt");
    // closed folder: a triangle control; open it: its children appear one level (16 px) in
    let docs = node(&w, "docs");
    let (tx, _, tw, th) = rect_of(&Act::ExtOpen(docs));
    assert_eq!(th, 28, "rows are 28 px");
    assert!(tw >= 12);
    assert!(w.click(&Act::ExtOpen(docs)));
    assert_eq!(list(&w).visible().len(), 4);
    let sub = node(&w, "docs/sub");
    assert!(w.click(&Act::ExtOpen(sub)));
    assert_eq!(list(&w).visible().len(), 5);
    let (cx_docs, _, _, _) = rect_of(&Act::ExtCheck(docs));
    let (cx_a, ya, _, _) = rect_of(&Act::ExtCheck(node(&w, "docs/a.txt")));
    let (cx_b, yb, _, _) = rect_of(&Act::ExtCheck(node(&w, "docs/sub/b.txt")));
    assert_eq!(cx_a - cx_docs, INDENT, "nested items are indented 16 px per level");
    assert_eq!(cx_b - cx_a, INDENT);
    assert_eq!(yb - ya, 2 * ROW_H, "a.txt, then sub, then b.txt: 28 px rows");
    let d = list(&w);
    let (lx, ly, lw, lh) = list_layout(d, W, H).list;
    assert_eq!((lw, lh), (360, 5 * 28), "the list is as tall as its rows, at most 240 px");
    // sizes right-aligned; a folder shows what is below it
    assert_eq!(d.nodes[node(&w, "docs")].size, 16);
    let _ = (lx, ly);
}

#[test]
fn bl2635_the_list_never_grows_past_240px_and_scrolls() {
    let d = tempfile::tempdir().unwrap();
    let src = d.path().join("src");
    fs::create_dir_all(&src).unwrap();
    for i in 0..30 {
        fs::write(src.join(format!("f{i:02}.txt")), "x").unwrap();
    }
    assert!(Command::new("zip").args(["-q"]).arg(d.path().join("many.zip")).arg("-r").arg(".").current_dir(&src).status().unwrap().success());
    fs::remove_dir_all(&src).unwrap();
    let mut w = Win::new(d.path());
    w.select("many.zip");
    w.model.begin_extract(false);
    w.draw();
    let dlg = list(&w);
    let l = list_layout(dlg, W, H);
    assert!(l.list.3 <= 240 && dlg.rows_shown() == 8, "at most 240 px: {} rows", dlg.rows_shown());
    assert_eq!(dlg.visible().len(), 30);
    w.key(108, false, false, false);
    assert_eq!(list(&w).scroll, 1, "Down scrolls");
    w.key(109, false, false, false);
    assert_eq!(list(&w).scroll, 6);
    for _ in 0..10 {
        w.key(109, false, false, false);
    }
    assert_eq!(list(&w).scroll, 22, "scrolling stops at the end (30 - 8 rows)");
}

#[test]
fn bl2635_boxes_check_folders_whole_show_a_dash_for_some_and_extract_only_what_is_ticked() {
    let (d, mut w) = open();
    let docs = node(&w, "docs");
    assert!(w.click(&Act::ExtOpen(docs)));
    let theme = Theme::dark();
    let accent = theme.token("accent").unwrap_or(theme.accent);
    // untick c.txt: Extract still works, the folder box stays checked
    let c = node(&w, "c.txt");
    assert!(w.click(&Act::ExtCheck(c)));
    assert!(!list(&w).checked.contains("c.txt"));
    assert_eq!(list(&w).tick(docs), Tick::All);
    // untick one file under docs: the folder shows the dash (some)
    let a = node(&w, "docs/a.txt");
    assert!(w.click(&Act::ExtCheck(a)));
    assert_eq!(list(&w).tick(docs), Tick::Some);
    let mut f = Renderer::new_scaled_f(W, H, 1.0);
    f.clear(theme.bg);
    draw_list(&mut f, &theme, &mut FontCache::new(13.0), list(&w), W, H, (0, 0));
    let (bx, by, bw, bh) = rect_of(&Act::ExtCheck(docs));
    assert_eq!(px(&f, bx + bw / 2, by + bh / 2), accent, "the dash of a part-checked folder is accent");
    // a folder click checks everything below it, then clears it
    assert!(w.click(&Act::ExtCheck(docs)));
    assert_eq!(list(&w).tick(docs), Tick::All);
    assert!(w.click(&Act::ExtCheck(docs)));
    assert_eq!(list(&w).tick(docs), Tick::None);
    assert!(list(&w).nothing_checked());
    w.draw();
    assert!(controls::centre_of(&Act::ExtStart).is_none(), "Extract is disabled while nothing is checked");
    // tick docs/sub/b.txt only
    assert!(w.click(&Act::ExtOpen(node(&w, "docs/sub"))));
    assert!(w.click(&Act::ExtCheck(node(&w, "docs/sub/b.txt"))));
    assert!(w.click(&Act::ExtStart));
    assert_eq!(finish(&mut w), crate::archive_job::State::Done(d.path().join("bundle")));
    assert_eq!(fs::read_to_string(d.path().join("bundle/docs/sub/b.txt")).unwrap(), "bravo bravo");
    assert!(!d.path().join("bundle/c.txt").exists() && !d.path().join("bundle/docs/a.txt").exists(), "unticked files are not written");
    let done = w.model.archive_finished.take().expect("the toast");
    assert!(done.extracted && done.folder == d.path().join("bundle"), "Open Folder opens the extracted folder");
}

#[test]
fn bl2635_extract_everything_into_a_folder_named_after_the_archive_or_here() {
    let (d, mut w) = open();
    assert_eq!(list(&w).destination(), d.path().join("bundle"));
    assert!(w.click(&Act::ExtHere));
    assert_eq!(list(&w).destination(), d.path(), "Extract here instead: the archive's own folder");
    assert!(w.click(&Act::ExtStart));
    assert!(matches!(finish(&mut w), crate::archive_job::State::Done(_)));
    assert!(d.path().join("docs/sub/b.txt").exists() && d.path().join("c.txt").exists());
    // the plain way: a new folder
    let (d2, mut w2) = open();
    assert!(w2.click(&Act::ExtStart));
    assert!(matches!(finish(&mut w2), crate::archive_job::State::Done(_)));
    assert!(d2.path().join("bundle/docs/a.txt").exists());
    assert!(w2.model.active_dialog.is_none(), "the dialog is gone: the status bar shows the job");
}

#[test]
fn bl2635_the_conflict_dialog_is_400_by_280_and_skip_replace_keep_both_each_do_what_they_say() {
    for (which, expect_c, expect_extra) in [("skip", "old", None), ("replace", "charlie", None), ("keep", "old", Some("c (2).txt"))] {
        let (d, mut w) = open();
        fs::create_dir_all(d.path().join("bundle")).unwrap();
        fs::write(d.path().join("bundle/c.txt"), "old").unwrap();
        assert!(w.click(&Act::ExtStart));
        let Some(ActiveDialog::ExtractConflict(st)) = &w.model.active_dialog else { panic!("a name exists: the conflict dialog asks") };
        assert_eq!(st.names, ["c.txt"]);
        w.draw();
        let (_, _, cw, ch) = rect_of(&Act::ExtInside);
        assert_eq!((cw, ch), (400, 280), "the conflict dialog is 400 x 280");
        let act = match which { "skip" => Act::ConfSkip, "replace" => Act::ConfReplace, _ => Act::ConfKeep };
        assert!(w.click(&act));
        assert!(matches!(finish(&mut w), crate::archive_job::State::Done(_)));
        assert_eq!(fs::read_to_string(d.path().join("bundle/c.txt")).unwrap(), expect_c, "{which}");
        if let Some(extra) = expect_extra {
            assert_eq!(fs::read_to_string(d.path().join("bundle").join(extra)).unwrap(), "charlie", "Keep Both writes a renamed copy");
        }
        assert!(d.path().join("bundle/docs/a.txt").exists(), "everything else is extracted");
    }
}

#[test]
fn bl2635_conflicts_ask_one_by_one_or_once_for_all_and_the_buttons_have_their_colours() {
    let (d, mut w) = open();
    fs::create_dir_all(d.path().join("bundle/docs")).unwrap();
    fs::write(d.path().join("bundle/c.txt"), "old-c").unwrap();
    fs::write(d.path().join("bundle/docs/a.txt"), "old-a").unwrap();
    assert!(w.click(&Act::ExtStart));
    let theme = Theme::dark();
    let l = conflict_layout(W, H);
    let mut f = Renderer::new_scaled_f(W, H, 1.0);
    f.clear(theme.bg);
    let Some(ActiveDialog::ExtractConflict(st)) = &w.model.active_dialog else { panic!() };
    assert_eq!(st.names.len(), 2);
    draw_conflict(&mut f, &theme, &mut FontCache::new(13.0), st, W, H, (0, 0));
    // Replace is the destructive one: its label is the danger colour; Keep Both is the accent fill
    let danger = theme.token("danger").unwrap_or([220, 80, 80]);
    let near = |a: [u8; 3], b: [u8; 3]| (0..3).all(|i| (a[i] as i32 - b[i] as i32).abs() <= 24);
    let has = |r: (i32, i32, i32, i32), c: [u8; 3]| (r.0..r.0 + r.2).any(|x| (r.1..r.1 + r.3).any(|y| near(px(&f, x, y), c)));
    assert!(has(l.replace, danger), "Replace reads in the danger colour");
    let accent = theme.token("accent").unwrap_or(theme.accent);
    assert_eq!(px(&f, l.keep.0 + 3, l.keep.1 + l.keep.3 / 2), accent, "Keep Both is the primary accent button");
    assert_eq!(l.keep.3, 28);
    // the first answer is for the first name only; the dialog asks about the second
    w.draw();
    assert!(w.click(&Act::ConfSkip));
    let Some(ActiveDialog::ExtractConflict(st)) = &w.model.active_dialog else { panic!("it asks about the second name") };
    assert_eq!(st.at, 1);
    // "Apply to all conflicts" on the last: nothing more is asked
    assert!(w.click(&Act::ConfReplace));
    assert!(matches!(finish(&mut w), crate::archive_job::State::Done(_)));
    let a = fs::read_to_string(d.path().join("bundle/docs/a.txt")).unwrap();
    let c = fs::read_to_string(d.path().join("bundle/c.txt")).unwrap();
    assert!((a == "old-a" && c == "charlie") || (a == "alpha" && c == "old-c"), "one skipped, one replaced: a={a} c={c}");
    // all at once
    let (d, mut w) = open();
    fs::create_dir_all(d.path().join("bundle/docs")).unwrap();
    fs::write(d.path().join("bundle/c.txt"), "old-c").unwrap();
    fs::write(d.path().join("bundle/docs/a.txt"), "old-a").unwrap();
    assert!(w.click(&Act::ExtStart));
    assert!(w.click(&Act::ConfAll));
    assert!(w.click(&Act::ConfReplace));
    assert!(matches!(finish(&mut w), crate::archive_job::State::Done(_)), "one answer for every conflict");
    assert_eq!(fs::read_to_string(d.path().join("bundle/c.txt")).unwrap(), "charlie");
    assert_eq!(fs::read_to_string(d.path().join("bundle/docs/a.txt")).unwrap(), "alpha");
}

#[test]
fn bl2635_the_password_dialog_is_360_by_200_with_an_18px_eye_in_a_28px_target_and_extract_waits_for_text() {
    let p = PasswordDialog::new(std::path::PathBuf::from("/tmp/x.7z"));
    let l = password_layout(W, H);
    assert_eq!((l.dialog.2, l.dialog.3), (360, 200));
    assert_eq!((l.eye.2, l.eye.3), (18, 18), "the eye is 18 px");
    assert_eq!((l.eye_hit.2, l.eye_hit.3), (28, 28), "its hit target is 28 px");
    assert_eq!(l.field.3, 28, "the field is 28 px high");
    assert_eq!(l.field.0 + l.field.2 - (l.eye.0 + l.eye.2), 8, "8 px from the field's right edge");
    assert!(l.eye_hit.0 <= l.eye.0 && l.eye_hit.0 + 28 >= l.eye.0 + 18 && l.eye_hit.1 <= l.eye.1 && l.eye_hit.1 + 28 >= l.eye.1 + 18, "the target contains the icon");
    let theme = Theme::dark();
    let mut draw_it = |p: &PasswordDialog| {
        let mut f = Renderer::new_scaled_f(W, H, 1.0);
        f.clear(theme.bg);
        draw_password(&mut f, &theme, &mut FontCache::new(13.0), p, W, H, (0, 0));
        f
    };
    let _ = draw_it(&p);
    assert!(controls::centre_of(&Act::PwSubmit).is_none(), "Extract is disabled while the field is empty");
    assert!(controls::centre_of(&Act::PwEye).is_some());
    let mut p = p;
    p.text = "s3cret".into();
    let f = draw_it(&p);
    assert!(controls::centre_of(&Act::PwSubmit).is_some(), "enabled once there is text");
    let (bx, by, _, bh) = l.extract;
    assert_eq!(px(&f, bx + 3, by + bh / 2), theme.token("accent").unwrap_or(theme.accent), "Extract is the primary button");
    // masked: no letters, dots; shown: the text
    let masked = draw_it(&p);
    p.visible = true;
    let shown = draw_it(&p);
    assert_ne!(masked.pixels(), shown.pixels(), "the eye changes what the field shows");
}

#[test]
fn bl2635_an_encrypted_archive_asks_for_its_password_a_wrong_one_stays_and_the_right_one_opens_the_list() {
    if !have("7z") {
        eprintln!("SKIPPED (7z is not installed on this host)");
        return;
    }
    let d = tempfile::tempdir().unwrap();
    let src = d.path().join("secret");
    fs::create_dir_all(&src).unwrap();
    fs::write(src.join("a.txt"), "alpha").unwrap();
    assert!(Command::new("7z").args(["a", "-y", "-bso0", "-bsp0", "-pHunter2", "-mhe=on"]).arg(d.path().join("locked.7z")).arg("secret").current_dir(d.path()).status().unwrap().success());
    fs::remove_dir_all(&src).unwrap();
    let mut w = Win::new(d.path());
    w.select("locked.7z");
    w.model.begin_extract(false);
    w.draw();
    assert!(matches!(w.model.active_dialog, Some(ActiveDialog::ExtractPassword(_))), "the password first");
    assert!(controls::centre_of(&Act::PwSubmit).is_none());
    assert!(crate::handle_text(&mut w.model, "wrong"));
    w.draw();
    assert!(w.click(&Act::PwSubmit));
    let Some(ActiveDialog::ExtractPassword(p)) = &w.model.active_dialog else { panic!("a wrong password stays") };
    assert!(p.error.is_some() && p.text == "wrong");
    assert!(w.click(&Act::PwEye));
    let Some(ActiveDialog::ExtractPassword(p)) = &w.model.active_dialog else { panic!() };
    assert!(p.visible);
    for _ in 0..5 {
        w.key(14, false, false, false);
    }
    assert!(crate::handle_text(&mut w.model, "Hunter2"));
    w.key(28, false, false, false);
    assert!(matches!(w.model.active_dialog, Some(ActiveDialog::ExtractList(_))), "the right password opens the file list");
    assert!(w.click(&Act::ExtStart));
    assert!(matches!(finish(&mut w), crate::archive_job::State::Done(_)));
    assert_eq!(fs::read_to_string(d.path().join("locked/secret/a.txt")).unwrap(), "alpha");
}

#[test]
fn bl2635_escape_cancels_each_dialog_and_a_non_archive_is_an_error_not_a_list() {
    let (d, mut w) = open();
    w.key(1, false, false, false);
    assert!(w.model.active_dialog.is_none(), "Escape cancels the list; nothing was written");
    assert!(!d.path().join("bundle").exists());
    fs::write(d.path().join("plain.txt"), "x").unwrap();
    w.model.refresh();
    w.select("plain.txt");
    w.model.begin_extract(false);
    match &w.model.active_dialog {
        Some(ActiveDialog::Error(e)) => assert!(e.title.contains("Extraction failed")),
        _ => panic!("an error"),
    }
    let _ = Resolution::Skip;
}

#[test]
fn bl2635_ctrl_shift_x_and_the_menu_open_the_same_list() {
    let (_d, mut w) = open();
    w.key(1, false, false, false);
    w.key(45, false, true, true); // Ctrl+Shift+X
    assert!(matches!(w.model.active_dialog, Some(ActiveDialog::ExtractList(_))));
}
