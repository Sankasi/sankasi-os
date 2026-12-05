//! BL1846: the Trash retention rule with an injected clock over fixture .trashinfo dates.
use crate::trash_service::*;
use std::fs;
use std::path::Path;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

const H: u64 = 3600;

fn now() -> SystemTime {
    UNIX_EPOCH + Duration::from_secs(1_800_000_000)
}

/// A trash with items deleted `age` ago, named after the age.
fn fixture(base: &Path) -> Vec<(&'static str, u64)> {
    let items: Vec<(&'static str, u64)> = vec![("two-hours", 2 * H), ("twenty-three-hours", 23 * H), ("three-days", 72 * H), ("ten-days", 240 * H), ("forty-days", 960 * H), ("hundred-days", 2400 * H)];
    fs::create_dir_all(base.join("files")).unwrap();
    fs::create_dir_all(base.join("info")).unwrap();
    for (name, age) in &items {
        fs::write(base.join("files").join(name), name).unwrap();
        let when = format_deletion_date(now() - Duration::from_secs(*age));
        fs::write(base.join("info").join(format!("{name}.trashinfo")), format!("[Trash Info]\nPath=/home/me/{name}\nDeletionDate={when}\n")).unwrap();
    }
    items
}

fn left(base: &Path) -> Vec<String> {
    let mut v: Vec<String> = fs::read_dir(base.join("files")).unwrap().map(|e| e.unwrap().file_name().to_string_lossy().to_string()).collect();
    v.sort();
    v
}

fn purged(rule: Retention) -> (Vec<String>, Vec<String>, usize) {
    let t = tempfile::tempdir().unwrap();
    fixture(t.path());
    let r = purge(t.path(), rule, now());
    let mut p = r.purged.clone();
    p.sort();
    let infos = fs::read_dir(t.path().join("info")).unwrap().count();
    (p, left(t.path()), infos)
}

#[test]
fn only_items_older_than_the_rule_are_purged() {
    let (p, kept, infos) = purged(Retention::Days(7));
    assert_eq!(p, ["forty-days", "hundred-days", "ten-days"]);
    assert_eq!(kept, ["three-days", "twenty-three-hours", "two-hours"]);
    assert_eq!(infos, 3, "the info files of purged items go too");
    let (p, kept, _) = purged(Retention::Days(30));
    assert_eq!(p, ["forty-days", "hundred-days"]);
    assert_eq!(kept.len(), 4);
    let (p, kept, _) = purged(Retention::Days(90));
    assert_eq!(p, ["hundred-days"]);
    assert_eq!(kept.len(), 5);
}

#[test]
fn never_purges_nothing() {
    let (p, kept, infos) = purged(Retention::Never);
    assert!(p.is_empty());
    assert_eq!(kept.len(), 6);
    assert_eq!(infos, 6);
    assert_eq!(Retention::Never.threshold(), None);
}

#[test]
fn nothing_under_24_hours_old_is_ever_purged_whatever_the_rule() {
    // even a 1-day rule keeps the 2-hour and 23-hour items; a zero-length rule would still keep them
    let (p, kept, _) = purged(Retention::Days(1));
    assert_eq!(p, ["forty-days", "hundred-days", "ten-days", "three-days"]);
    assert!(kept.contains(&"two-hours".to_string()) && kept.contains(&"twenty-three-hours".to_string()));
    assert!(Retention::Days(0).threshold().unwrap() >= DAY);
    assert_eq!(Retention::from_days(0), Retention::Never);
}

#[test]
fn an_item_whose_date_cannot_be_read_is_kept() {
    let t = tempfile::tempdir().unwrap();
    fixture(t.path());
    fs::write(t.path().join("files/mystery"), "m").unwrap(); // no .trashinfo at all
    fs::write(t.path().join("files/garbled"), "g").unwrap();
    fs::write(t.path().join("info/garbled.trashinfo"), "[Trash Info]\nPath=/x\nDeletionDate=last tuesday\n").unwrap();
    let r = purge(t.path(), Retention::Days(7), now());
    assert!(!r.purged.contains(&"mystery".to_string()) && !r.purged.contains(&"garbled".to_string()));
    assert!(left(t.path()).contains(&"mystery".to_string()) && left(t.path()).contains(&"garbled".to_string()));
}

#[test]
fn a_folder_in_the_trash_is_removed_whole() {
    let t = tempfile::tempdir().unwrap();
    fixture(t.path());
    fs::create_dir_all(t.path().join("files/old-folder/sub")).unwrap();
    fs::write(t.path().join("files/old-folder/sub/x.txt"), "x").unwrap();
    fs::write(t.path().join("info/old-folder.trashinfo"), format!("[Trash Info]\nPath=/x\nDeletionDate={}\n", format_deletion_date(now() - Duration::from_secs(400 * 24 * H)))).unwrap();
    purge(t.path(), Retention::Days(30), now());
    assert!(!t.path().join("files/old-folder").exists());
}

#[test]
fn the_deletion_date_round_trips_and_the_setting_is_saved_and_defaults_to_never() {
    let t = now();
    assert_eq!(parse_deletion_date(&format_deletion_date(t)), Some(t));
    assert_eq!(parse_deletion_date("nope"), None);
    assert_eq!(load(), Retention::Never, "the default is Never (BL2632, spec section 2.3): the OS deletes nothing unless the person chose it");
    save(Retention::Days(7)).unwrap();
    assert_eq!(load(), Retention::Days(7));
    save(Retention::Never).unwrap();
    assert_eq!(load(), Retention::Never);
    let on_disk: serde_json::Value = serde_json::from_slice(&fs::read(Path::new(&crate::tenv::var("HOME").unwrap()).join(".config/sankasi/trash.json")).unwrap()).unwrap();
    assert_eq!(on_disk["retention_days"], 0, "the file Settings writes");
}

#[test]
fn the_trash_banner_names_the_active_rule() {
    assert_eq!(crate::banner::rule_note(), "Items stay here until you empty the Trash", "the default rule is Never");
    save(Retention::Days(30)).unwrap();
    assert_eq!(crate::banner::rule_note(), "Items are deleted automatically after 30 days");
    save(Retention::Days(90)).unwrap();
    assert_eq!(crate::banner::rule_note(), "Items are deleted automatically after 90 days");
    save(Retention::Never).unwrap();
    assert_eq!(crate::banner::rule_note(), "Items stay here until you empty the Trash");
    assert!(crate::banner::note().contains("until you empty the Trash"));
}

#[test]
fn the_job_runs_from_the_cli_flag_the_timer_and_the_deb() {
    use crate::batch2_harness::*;
    let t = tempfile::tempdir().unwrap();
    crate::model::set_test_trash_base(t.path().join("Trash"));
    fixture(&t.path().join("Trash"));
    save(Retention::Days(30)).unwrap();
    let r = enforce(now());
    assert_eq!(r.purged.len(), 2, "the real Trash is purged by the saved rule");
    // the user timer and its service are shipped and start the same job
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../image");
    let timer = fs::read_to_string(root.join("systemd/user/sankasi-trash-purge.timer")).unwrap();
    assert!(timer.contains("OnStartupSec=") && timer.contains("OnUnitActiveSec=1d"), "at login, then daily: {timer}");
    let service = fs::read_to_string(root.join("systemd/user/sankasi-trash-purge.service")).unwrap();
    assert!(service.contains("ExecStart=/usr/bin/sankasi-files --purge-trash"));
    let deb = fs::read_to_string(root.join("build-deb.sh")).unwrap();
    assert!(deb.contains("sankasi-trash-purge.timer") && deb.contains("timers.target.wants/sankasi-trash-purge.timer"));
    // and the Trash view shows the rule in its banner while the window is in the Trash
    let mut w = Win::new(&t.path().join("Trash/files"));
    w.draw();
    assert!(w.model.in_trash());
}

/// BL2632: the Files preference offers never, 7 days, 30 days and on logout; on logout empties everything, whatever the age, and only
/// when it is the rule; the Trash view's rows carry the original path (tooltip), the deletion time and the size.
mod bl2632 {
    use super::*;
    use std::fs;

    fn trash_with(items: &[(&str, &str, &str, usize)]) -> tempfile::TempDir {
        let d = tempfile::tempdir().unwrap();
        fs::create_dir_all(d.path().join("files")).unwrap();
        fs::create_dir_all(d.path().join("info")).unwrap();
        for (name, original, when, size) in items {
            fs::write(d.path().join("files").join(name), vec![b'x'; *size]).unwrap();
            fs::write(d.path().join("info").join(format!("{name}.trashinfo")), format!("[Trash Info]\nPath={original}\nDeletionDate={when}\n")).unwrap();
        }
        d
    }

    #[test]
    fn the_files_selector_has_four_choices_and_on_logout_is_saved_for_files_only() {
        assert_eq!(Retention::FILES_STEPS, [Retention::Never, Retention::Days(7), Retention::Days(30), Retention::OnLogout]);
        let home = tempfile::tempdir().unwrap();
        crate::tenv::set_var("HOME", home.path());
        save(Retention::OnLogout).unwrap();
        assert_eq!(load(), Retention::OnLogout);
        let v: serde_json::Value = serde_json::from_slice(&fs::read(home.path().join(".config/sankasi/trash.json")).unwrap()).unwrap();
        assert_eq!(v["retention_days"], 0, "Settings reads this as Never: it never purges by age");
        assert_eq!(v["on_logout"], true);
        save(Retention::Days(7)).unwrap();
        assert_eq!(load(), Retention::Days(7));
        assert!(Retention::OnLogout.threshold().is_none(), "no age rule: it is emptied at logout");
        assert!(Retention::OnLogout.note().contains("log out"));
    }

    #[test]
    fn on_logout_empties_the_trash_whatever_the_age_and_the_cli_does_it_only_for_that_rule() {
        let d = trash_with(&[("old.txt", "/home/u/old.txt", "2020-01-01T10:00:00", 10), ("new.txt", "/home/u/new.txt", &format_deletion_date(SystemTime::now()), 20)]);
        let r = purge_all(d.path());
        assert_eq!(r.purged.len(), 2, "even the one deleted a minute ago");
        assert!(fs::read_dir(d.path().join("files")).unwrap().next().is_none() && fs::read_dir(d.path().join("info")).unwrap().next().is_none(), "files and their info are gone");
        // the age job does not touch this rule
        let d = trash_with(&[("a.txt", "/home/u/a.txt", "2020-01-01T10:00:00", 5)]);
        assert!(purge(d.path(), Retention::OnLogout, SystemTime::now()).purged.is_empty(), "the daily job keeps everything under the on-logout rule");
        // the logout service file exists and runs the logout form
        let unit = include_str!("../../../image/systemd/user/sankasi-trash-logout.service");
        assert!(unit.contains("ExecStop=/usr/bin/sankasi-files --purge-trash --logout"));
        let main = include_str!("main.rs");
        assert!(main.contains("trash_service::run_cli_logout()"));
    }

    #[test]
    fn the_trash_rows_carry_the_original_path_the_deletion_time_and_the_size() {
        let d = trash_with(&[("b.txt", "/home/u/docs/b.txt", "2026-11-28T09:00:00", 300), ("a.txt", "/home/u/a%20b.txt", "2026-11-29T10:15:00", 1200)]);
        fs::create_dir_all(d.path().join("files/folder")).unwrap();
        fs::write(d.path().join("files/folder/in.bin"), vec![0u8; 700]).unwrap();
        fs::write(d.path().join("info/folder.trashinfo"), "[Trash Info]\nPath=/home/u/folder\nDeletionDate=2026-11-27T08:00:00\n").unwrap();
        let rows = rows(d.path());
        assert_eq!(rows.iter().map(|r| r.name.as_str()).collect::<Vec<_>>(), ["a.txt", "b.txt", "folder"], "newest deletion first");
        assert_eq!(rows[0].tooltip(), "/home/u/a b.txt", "the tooltip is the original path (decoded)");
        assert_eq!(rows[0].deleted_label(), "2026-11-29T10:15:00", "ISO 8601");
        assert_eq!((rows[0].bytes, rows[1].bytes, rows[2].bytes), (1200, 300, 700), "a folder counts what is in it");
        assert!(rows[2].is_dir && !rows[0].is_dir);
    }
}

/// BL2632: the sankasi-files package ships the logout auto-empty user service and enables it for the session (the contents of the built
/// deb are checked by image/tests/test-files-package-contents.sh; this reads the same facts from the build script).
#[test]
fn the_files_package_ships_and_enables_the_logout_service() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../image");
    let deb = fs::read_to_string(root.join("build-deb.sh")).unwrap();
    let files_block = &deb[deb.find("sankasi-files.XXXXXX").unwrap()..deb.find("build_deb \"sankasi-files\"").unwrap()];
    assert!(files_block.contains("install -m644 \"$IMAGE_DIR/systemd/user/sankasi-trash-logout.service\" \"$STG/usr/lib/systemd/user/\""), "installed into the files package");
    assert!(files_block.contains("default.target.wants/sankasi-trash-logout.service"), "enabled for the session");
    let unit = fs::read_to_string(root.join("systemd/user/sankasi-trash-logout.service")).unwrap();
    assert!(unit.contains("Type=oneshot") && unit.contains("RemainAfterExit=yes") && unit.contains("ExecStop=/usr/bin/sankasi-files --purge-trash --logout"), "{unit}");
    assert!(unit.contains("WantedBy=default.target"));
    let script = fs::read_to_string(root.join("tests/test-files-package-contents.sh")).unwrap();
    assert!(script.contains("sankasi-trash-logout.service") && script.contains("default.target.wants"), "the deb-contents check names both");
}
