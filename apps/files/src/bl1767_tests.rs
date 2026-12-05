//! BL1767: locale-aware ordering, invalid UTF-8 names and right-to-left names.
use crate::batch2_harness::*;
use crate::collate;
use crate::model::FileModel;
use crate::names;
use std::ffi::OsStr;
use std::fs;
use std::os::unix::ffi::OsStrExt;
use std::path::Path;

fn fixture(names: &[&str]) -> tempfile::TempDir {
    let d = tempfile::tempdir().unwrap();
    for n in names {
        fs::write(d.path().join(n), n).unwrap();
    }
    d
}

fn listing(dir: &Path) -> Vec<String> {
    let mut m = FileModel::new();
    m.navigate_to(dir.to_str().unwrap());
    m.entries().iter().map(|e| e.name.clone()).collect()
}

fn with_locale(locale: &str, f: impl FnOnce()) {
    crate::tenv::set_var("LANG", locale);
    f();
    crate::tenv::remove_var("LANG");
}

#[test]
fn sv_se_de_de_and_c_order_the_same_names_differently() {
    let d = fixture(&["z", "\u{e4}", "a", "file10", "file2"]);
    with_locale("sv_SE.UTF-8", || {
        // Swedish: a-umlaut is its own letter after z; digit runs are numbers
        assert_eq!(listing(d.path()), ["a", "file2", "file10", "z", "\u{e4}"]);
        let cols: Vec<String> = crate::columns::list_dir(d.path(), false).into_iter().map(|e| e.name).collect();
        assert_eq!(cols, ["a", "file2", "file10", "z", "\u{e4}"], "the column view orders the same way");
    });
    with_locale("de_DE.UTF-8", || {
        // German: a-umlaut sorts next to a
        assert_eq!(listing(d.path()), ["a", "\u{e4}", "file2", "file10", "z"]);
    });
    // the C locale: plain case-folded order, as before
    crate::tenv::remove_var("LANG");
    assert_eq!(listing(d.path()), ["a", "file10", "file2", "z", "\u{e4}"]);
    with_locale("C", || assert_eq!(listing(d.path()), ["a", "file10", "file2", "z", "\u{e4}"]));
    with_locale("POSIX", || assert_eq!(collate::current().tag, "C"));
}

#[test]
fn ordering_ignores_case_and_keeps_folders_first_in_a_real_locale() {
    let d = fixture(&["b.txt", "A.txt", "c.txt", "B2.txt", "b10.txt"]);
    fs::create_dir(d.path().join("zeta")).unwrap();
    fs::create_dir(d.path().join("Alpha")).unwrap();
    with_locale("de_DE.UTF-8", || {
        assert_eq!(listing(d.path()), ["Alpha", "zeta", "A.txt", "b.txt", "B2.txt", "b10.txt", "c.txt"]);
    });
    // names that differ only in case still order totally (a stable result)
    let e = fixture(&["readme", "README", "Readme"]);
    with_locale("sv_SE.UTF-8", || {
        let a = listing(e.path());
        let b = listing(e.path());
        assert_eq!(a, b);
        assert_eq!(a.len(), 3);
    });
}

#[test]
fn the_comparator_itself_follows_the_locale() {
    let sv = collate::Collation::for_tag(Some("sv-SE"));
    let de = collate::Collation::for_tag(Some("de-DE"));
    assert!(sv.is_icu() && de.is_icu());
    use std::cmp::Ordering::*;
    assert_eq!(sv.compare("z", "\u{e4}"), Less);
    assert_eq!(de.compare("z", "\u{e4}"), Greater);
    assert_eq!(sv.compare("file2", "file10"), Less);
    assert_eq!(sv.compare("Apple", "apple pie"), Less);
    assert_eq!(collate::tag_of("sv_SE.UTF-8").as_deref(), Some("sv-SE"));
    assert_eq!(collate::tag_of("de_DE@euro").as_deref(), Some("de-DE"));
    assert_eq!(collate::tag_of("C.UTF-8"), None);
    assert_eq!(collate::tag_of(""), None);
}

#[test]
fn a_name_that_is_not_valid_utf8_is_listed_with_its_escape_and_stays_operable() {
    let d = tempfile::tempdir().unwrap();
    let raw = OsStr::from_bytes(b"bad\xFF\xFEname.txt");
    let raw_path = d.path().join(raw);
    fs::write(&raw_path, "raw content").unwrap();
    fs::write(d.path().join("plain.txt"), "p").unwrap();
    assert_eq!(names::display(raw), "bad\\xFF\\xFEname.txt");
    assert!(names::is_escaped(raw) && !names::is_escaped(OsStr::new("ok")));
    let mut w = Win::new(d.path());
    let shown: Vec<String> = w.model.entries().iter().map(|e| e.name.clone()).collect();
    assert!(shown.contains(&"bad\\xFF\\xFEname.txt".to_string()), "{shown:?}");
    assert!(shown.iter().all(|n| !n.contains('\u{FFFD}')), "no replacement characters: {shown:?}");
    let entry = w.model.entries().iter().find(|e| e.name.starts_with("bad")).unwrap().clone();
    assert_eq!(entry.path, raw_path, "the real path is kept");
    // it draws
    w.draw();
    // copy and paste it somewhere else: the raw name arrives intact
    let other = d.path().join("other");
    fs::create_dir(&other).unwrap();
    w.select(&entry.name);
    w.key(46, false, true, false); // Ctrl+C
    w.model.navigate_to(other.to_str().unwrap());
    w.key(47, false, true, false); // Ctrl+V
    assert_eq!(fs::read_to_string(other.join(raw)).unwrap(), "raw content");
    // rename it to something valid
    w.model.navigate_to(d.path().to_str().unwrap());
    w.select(&entry.name);
    w.model.begin_inline_rename();
    w.model.rename_selected("good.txt");
    assert!(d.path().join("good.txt").exists() && !raw_path.exists(), "renamed through the raw path");
    // delete another invalid name through the Delete dialog
    let raw2 = d.path().join(OsStr::from_bytes(b"\xC3(oops"));
    fs::write(&raw2, "x").unwrap();
    w.model.navigate_to(d.path().to_str().unwrap());
    let e2 = w.model.entries().iter().find(|e| e.path == raw2).unwrap().name.clone();
    assert_eq!(e2, "\\xC3(oops");
    w.select(&e2);
    w.model.open_delete_confirm();
    if let Some(crate::dialogs::ActiveDialog::DeleteConfirm(dc)) = w.model.active_dialog.as_mut() {
        dc.permanent = true;
    }
    w.model.confirm_delete();
    assert!(!raw2.exists(), "deleted by its real path: {:?}", w.model.error_message);
}

#[test]
fn right_to_left_names_are_isolated_so_the_path_stays_readable() {
    let arabic = "\u{645}\u{644}\u{641}.txt";
    let shown = names::shown(arabic);
    assert_eq!(shown.chars().next(), Some(names::FSI));
    assert_eq!(shown.chars().last(), Some(names::PDI));
    assert!(shown.contains(arabic));
    // Latin names are untouched, and isolating twice changes nothing more
    assert!(matches!(names::shown("report.txt"), std::borrow::Cow::Borrowed("report.txt")));
    assert_eq!(names::shown(&shown), shown);
    let hebrew = "\u{5e9}\u{5dc}\u{5d5}\u{5dd}";
    assert!(names::shown(hebrew).starts_with(names::FSI));
    // inside an LTR path only the RTL part is wrapped, and the order of the parts is the order on disk
    let p = std::path::PathBuf::from(format!("/home/me/Documents/{arabic}/report.txt"));
    let line = names::display_path(&p);
    assert_eq!(line, format!("/home/me/Documents/{}{arabic}{}/report.txt", names::FSI, names::PDI));
    let order: Vec<&str> = line.split('/').collect();
    assert_eq!(order[3], "Documents");
    assert!(order[4].contains(arabic) && order[5] == "report.txt");
    // the listing keeps the real name (operations use paths) and the frame draws it, in the list and the grid
    let d = tempfile::tempdir().unwrap();
    let dir = d.path().join(arabic);
    fs::create_dir(&dir).unwrap();
    fs::write(dir.join(arabic), "x").unwrap();
    fs::write(dir.join("latin.txt"), "x").unwrap();
    let mut w = Win::new(&dir);
    assert!(w.model.entries().iter().any(|e| e.name == arabic), "the name itself carries no marks");
    for mode in [crate::view::ViewMode::List, crate::view::ViewMode::Grid, crate::view::ViewMode::Column] {
        w.content.set_mode(mode);
        w.content.sync_location(&w.model);
        let cur = w.model.current_path_str().to_string();
        w.content.sync_columns(&cur, false, None);
        w.draw();
    }
    // sorting still sees the plain name
    with_locale("de_DE.UTF-8", || {
        assert_eq!(listing(&dir).len(), 2);
    });
}
