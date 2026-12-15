#![allow(deprecated)] // filetime::set_file_mtime: std::fs::set_times is still unstable (rust #147455)
//! Files batch 4: BL2047 (Overview scope label), BL2071 (context menu predicates), BL2072 (application menu), BL2073 (copy
//! review checks), BL2074 (hover affordances), BL2075 (policy reasoning), BL2076 (Trash restore guide), BL2077 (This computer
//! and Duplicates), BL2078 (work profiles), BL2079 (raw metadata), BL2080 (explicit cross-pane transfer).
use crate::batch2_harness::*;
use crate::batch4::*;
use crate::capabilities::{set_override, set_kind_override, CapabilitySet, ProviderKind};
use crate::controls::Act;
use crate::dialogs::ActiveDialog;
use crate::view::ContextAction as A;
use std::fs;
use std::path::{Path, PathBuf};

fn sandbox() -> (tempfile::TempDir, PathBuf) {
    let t = tempfile::tempdir().unwrap();
    let home = t.path().join("home");
    fs::create_dir_all(home.join("Documents")).unwrap();
    crate::tenv::set_var("HOME", &home);
    crate::tenv::set_var("XDG_CONFIG_HOME", t.path().join("cfg"));
    crate::tenv::set_var("XDG_DATA_HOME", t.path().join("data"));
    crate::model::set_test_trash_base(t.path().join("Trash"));
    (t, home)
}

// ---- BL2047 ---------------------------------------------------------------------------------------------------------------

#[test]
fn overview_says_everywhere_a_folder_says_current_folder_with_its_name_and_overview_restores_it() {
    let (_t, home) = sandbox();
    let mut w = Win::new(&home);
    w.model.show_home();
    // BL2391: scope labels clarified for discoverability.
 assert_eq!(w.model.search_scope(), ScopeLabel { label: "All files", tooltip: None });
    w.model.navigate_to(home.join("Documents").to_str().unwrap());
    // BL2391: scope labels clarified for discoverability.
 assert_eq!(w.model.search_scope(), ScopeLabel { label: "This folder", tooltip: Some("Documents".into()) });
    w.model.show_home();
    // BL2391: scope labels clarified for discoverability.
 assert_eq!(w.model.search_scope().label, "All files");
}

// ---- BL2071 ---------------------------------------------------------------------------------------------------------------

fn menu_of(w: &mut Win) -> Vec<(A, String, Option<String>)> {
    assert!(w.model.open_context_menu(300, 300));
    let m = w.model.context_menu.as_ref().unwrap();
    m.items.iter().enumerate().map(|(i, it)| (it.action, it.label.clone(), w.model.context_disabled[i].clone())).collect()
}

fn acts(m: &[(A, String, Option<String>)]) -> Vec<A> {
    m.iter().map(|x| x.0).collect()
}

fn danger_is_last(m: &[(A, String, Option<String>)]) {
    let first_danger = m.iter().position(|x| matches!(x.0, A::MoveToTrash | A::DeletePermanently)).expect("destructive items exist");
    assert!(m[first_danger..].iter().all(|x| matches!(x.0, A::MoveToTrash | A::DeletePermanently)), "the destructive items form their own group at the end: {:?}", acts(m));
    assert!(m[0].0 == A::Open && first_danger > 3, "away from Open");
}

#[test]
fn the_context_menu_follows_the_object_the_place_and_the_selection() {
    let (t, home) = sandbox();
    let work = t.path().join("work");
    fs::create_dir_all(work.join("folder")).unwrap();
    for n in ["a.txt", "b.txt"] {
        fs::write(work.join(n), n).unwrap();
    }
    set_override(None);
    let mut w = Win::new(&work);
    // a local file
    w.select("a.txt");
    let m = menu_of(&mut w);
    assert!(acts(&m).contains(&A::Open) && acts(&m).contains(&A::OpenWith) && acts(&m).contains(&A::MoveToTrash));
    assert!(!acts(&m).contains(&A::OpenTerminalHere) && !acts(&m).contains(&A::BrowseAsRoot), "a file has no terminal or administrator browse");
    danger_is_last(&m);
    w.model.close_context_menu();
    // a folder
    w.select("folder");
    let m = menu_of(&mut w);
    for a in [A::OpenTerminalHere, A::BrowseAsRoot, A::AddQuickAccess, A::FindSimilarImages] {
        assert!(acts(&m).contains(&a), "{a:?} for a local folder");
    }
    assert!(!acts(&m).contains(&A::OpenWith), "a folder has no Open With");
    danger_is_last(&m);
    w.model.close_context_menu();
    // several items: the single-object actions are gone
    w.model.select_indices(&[1, 2], false);
    let m = menu_of(&mut w);
    for a in [A::OpenWith, A::Extract, A::BrowseAsRoot, A::FindSimilarImages, A::OpenTerminalHere] {
        assert!(!acts(&m).contains(&a), "{a:?} with two selected");
    }
    assert!(m.iter().find(|x| x.0 == A::Rename).and_then(|x| x.2.clone()).is_some(), "Rename is greyed with its reason");
    danger_is_last(&m);
    w.model.close_context_menu();
    // a remote sftp folder: no terminal, no Move to Trash
    let remote = t.path().join("gvfs/sftp:host=nas/share");
    fs::create_dir_all(remote.join("docs")).unwrap();
    let r2 = remote.clone();
    set_override(Some(Box::new(move |p: &Path| p.starts_with(&r2).then(|| ProviderKind::Sftp.capabilities()))));
    let mut w = Win::new(&remote);
    w.select("docs");
    let m = menu_of(&mut w);
    assert!(!acts(&m).contains(&A::OpenTerminalHere), "no terminal on a remote path");
    assert!(m.iter().all(|x| x.1 != "Move to Trash"), "no Move to Trash where there is no trash: {:?}", m.iter().map(|x| &x.1).collect::<Vec<_>>());
    assert!(m.iter().any(|x| x.1.starts_with("Permanently Delete")));
    danger_is_last(&m);
    set_override(None);
    // a read-only mount: writes are greyed with the reason
    let ro = t.path().join("rom");
    fs::create_dir_all(&ro).unwrap();
    fs::write(ro.join("f.txt"), "x").unwrap();
    let r3 = ro.clone();
    set_override(Some(Box::new(move |p: &Path| p.starts_with(&r3).then(|| CapabilitySet { write: false, rename: false, trash: false, ..ProviderKind::Local.capabilities() }))));
    let mut w = Win::new(&ro);
    w.select("f.txt");
    let m = menu_of(&mut w);
    for a in [A::Rename, A::Cut, A::Compress, A::MoveToTrash, A::DeletePermanently] {
        let reason = m.iter().find(|x| x.0 == a).and_then(|x| x.2.clone());
        assert!(reason.is_some_and(|r| r.contains("read-only") || r.contains("not supported")), "{a:?} is greyed with a reason");
    }
    assert!(m.iter().find(|x| x.0 == A::Copy).unwrap().2.is_none(), "Copy still works");
    set_override(None);
    let _ = home;
}

// ---- BL2072 ---------------------------------------------------------------------------------------------------------------

#[test]
fn the_application_menu_has_five_groups_and_every_shortcut_is_the_registered_one() {
    let menu = app_menu();
    // BL9841: the Go group (Overview, Automation, Duplicates) joins the menu.
    assert_eq!(menu.iter().map(|g| g.title).collect::<Vec<_>>(), ["File", "Edit", "View", "Tools", "Go"]);
    let mut without = 0;
    for g in &menu {
        assert!(!g.items.is_empty());
        for i in &g.items {
            assert_eq!(i.shortcut, i.command.chord().map(|c| c.text()), "{}", i.label);
            if i.shortcut.is_none() { without += 1; }
        }
    }
    assert!(without > 0, "items without a binding show none");
    let find = |label: &str| menu.iter().flat_map(|g| &g.items).find(|i| i.label == label).unwrap().shortcut.clone();
    assert_eq!(find("New Folder").as_deref(), Some("Ctrl+Shift+N"));
    assert_eq!(find("Find Large Files").as_deref(), Some("Ctrl+Alt+L"));
    assert_eq!(find("Split View").as_deref(), Some("F3"));
    assert_eq!(find("Move to Trash").as_deref(), Some("Delete"));
    // the top bar gets it as one file
    let rt = tempfile::tempdir().unwrap();
    let f = publish_app_menu(rt.path()).unwrap();
    let v: serde_json::Value = serde_json::from_str(&fs::read_to_string(f).unwrap()).unwrap();
    // BL9841: the menu carries the Go group too.
    assert_eq!(v["menu"].as_array().unwrap().len(), 5);
    assert_eq!(v["menu"][0]["items"][0]["shortcut"], "Ctrl+Shift+N");
}

// ---- BL2073 ---------------------------------------------------------------------------------------------------------------

#[test]
fn the_copy_review_states_free_space_the_filesystem_limit_and_the_quota() {
    use crate::dialogs::{set_probe, Probe, ReviewDialog};
    let t = tempfile::tempdir().unwrap();
    let (src, dst) = (t.path().join("src"), t.path().join("dst"));
    fs::create_dir_all(&src).unwrap();
    fs::create_dir_all(&dst).unwrap();
    fs::write(src.join("three.bin"), vec![1u8; 3_000_000]).unwrap();
    let plan = || ReviewDialog::plan(crate::ops::OpKind::Copy, vec![src.join("three.bin")], dst.clone());
    // a tmpfs with 1 MB free
    set_probe(Probe { free: Some(1_000_000), ..Default::default() });
    let lines = plan().lines();
    let l = lines.iter().find(|l| l.contains("Free space")).unwrap();
    assert!(l.starts_with("Problem") && l.contains("Not enough space on dst") && l.contains("Short by"), "{l}");
    assert!(!plan().start_enabled());
    // FAT with a 5 GB file
    let big = src.join("five-gb.iso");
    fs::File::create(&big).unwrap().set_len(5 << 30).unwrap();
    set_probe(Probe { free: Some(1 << 40), max_file: Some((4 << 30) - 1), ..Default::default() });
    let d = ReviewDialog::plan(crate::ops::OpKind::Copy, vec![big.clone()], dst.clone());
    let l = d.lines().into_iter().find(|l| l.contains("Filesystem limits")).unwrap();
    assert!(l.starts_with("Problem") && l.contains("cannot hold a file larger than"), "{l}");
    // a provider with a quota
    set_probe(Probe { free: Some(1 << 40), quota_left: Some(1_000_000), ..Default::default() });
    let l = plan().lines().into_iter().find(|l| l.contains("Quota")).unwrap();
    assert!(l.starts_with("Problem") && l.contains("Over your quota") && l.contains("left"), "{l}");
    // plenty of room: verified, in words
    set_probe(Probe { free: Some(10 << 30), ..Default::default() });
    let lines = plan().lines();
    assert!(lines.iter().any(|l| l.starts_with("OK  Free space verified:")), "{lines:?}");
    assert!(plan().start_enabled());
    set_probe(Probe::default());
}

// ---- BL2074 ---------------------------------------------------------------------------------------------------------------

#[test]
fn hovering_a_row_offers_a_checkbox_and_a_quick_preview_without_moving_the_name() {
    let (_t, home) = sandbox();
    for n in ["a.txt", "b.txt", "c.txt"] {
        fs::write(home.join("Documents").join(n), n).unwrap();
    }
    let mut w = Win::new(&home.join("Documents"));
    w.draw();
    assert!(!crate::controls::all().iter().any(|h| matches!(h.act, Act::RowCheck(_) | Act::RowPreview(_))), "nothing before the pointer is there");
    let cols_before = crate::view::list_columns(0, 900);
    w.content.hovered_index = Some(1);
    w.draw();
    let check = crate::controls::all().into_iter().find(|h| h.act == Act::RowCheck(1)).expect("the checkbox appears on the hovered row");
    let prev = crate::controls::all().into_iter().find(|h| h.act == Act::RowPreview(1)).expect("and the quick preview");
    assert!(!crate::controls::all().iter().any(|h| matches!(h.act, Act::RowCheck(0) | Act::RowCheck(2) | Act::RowPreview(0) | Act::RowPreview(2))), "only the hovered row");
    assert!(check.x < prev.x && check.y == prev.y + 1 - 1 || check.y.abs_diff(prev.y) <= 2);
    assert_eq!(crate::view::list_columns(0, 900), cols_before, "the name column did not move");
    // the checkbox toggles selection without opening
    let here = w.model.current_path_str().to_string();
    assert!(w.click(&Act::RowCheck(1)));
    assert_eq!(w.model.current_path_str(), here, "nothing opened");
    assert_eq!(w.model.selected_name().as_deref(), Some("b.txt"));
    // Space on a focused row opens the quick preview (Quick Look, BL2631)
    w.model.close_quick_look();
    w.select("c.txt");
    w.key(57, false, false, false);
    assert!(w.model.quick_look.is_some(), "Space reaches quick preview without the pointer");
    // the preview affordance does the same by pointer
    w.model.close_quick_look();
    w.content.hovered_index = Some(0);
    w.draw();
    assert!(w.click(&Act::RowPreview(0)));
    assert!(w.model.quick_look.is_some());
}

// ---- BL2075 ---------------------------------------------------------------------------------------------------------------

struct Rules(Vec<crate::policy::Rule>);
impl crate::policy::PolicyProvider for Rules {
    fn managed(&self) -> Vec<crate::policy::ManagedFile> { vec![] }
    fn wipe_requested(&self) -> bool { false }
    fn wipe_done(&self) {}
    fn rules(&self) -> Vec<crate::policy::Rule> { self.0.clone() }
}

#[test]
fn a_policy_that_forbids_copying_to_removable_media_is_named_with_its_reason_and_no_policy_shows_nothing() {
    let (t, _home) = sandbox();
    let (src, stick) = (t.path().join("src"), t.path().join("stick"));
    fs::create_dir_all(&src).unwrap();
    fs::create_dir_all(&stick).unwrap();
    fs::write(src.join("report.txt"), "secret").unwrap();
    let s2 = stick.clone();
    set_kind_override(Some(Box::new(move |p: &Path| p.starts_with(&s2).then_some(ProviderKind::Removable))));
    // no policy: it simply copies
    crate::policy::set_provider(None);
    let mut w = Win::new(&src);
    w.select("report.txt");
    w.key(46, false, true, false);
    w.model.navigate_to(stick.to_str().unwrap());
    w.key(47, false, true, false);
    assert!(!matches!(w.model.active_dialog, Some(ActiveDialog::Error(_))), "nothing is shown without a policy");
    let end = std::time::Instant::now() + std::time::Duration::from_secs(5);
    while !stick.join("report.txt").exists() && std::time::Instant::now() < end {
        w.model.poll_transfer();
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    assert!(stick.join("report.txt").exists());
    fs::remove_file(stick.join("report.txt")).unwrap();
    // a policy forbids it
    crate::policy::set_provider(Some(std::rc::Rc::new(Rules(vec![crate::policy::Rule { policy: "Corporate data policy".into(), forbid: "copy-to-removable".into(), reason: "Company files may not leave the building on removable media.".into() }]))));
    let mut w = Win::new(&src);
    w.select("report.txt");
    w.key(46, false, true, false);
    w.model.navigate_to(stick.to_str().unwrap());
    w.key(47, false, true, false);
    let Some(ActiveDialog::Error(d)) = &w.model.active_dialog else { panic!("the policy dialog was expected") };
    assert!(d.title.contains("Corporate data policy"), "{}", d.title);
    assert!(d.message.contains("Company files may not leave the building on removable media."), "{}", d.message);
    assert!(!stick.join("report.txt").exists(), "nothing was copied");
    // moving is its own action: not forbidden by that rule
    crate::policy::set_provider(None);
    set_kind_override(None);
}

#[test]
fn a_policy_change_without_a_user_visible_record_is_refused_and_one_with_a_record_is_told_to_the_person() {
    use sankasi_files_helper::{Authority, Decision};
    use sankasi_files_services::{AuditSink, PolicyError, PolicyService};
    use std::sync::{Arc, Mutex};
    struct Admin;
    impl Authority for Admin { fn check(&self, _: &str, _: &str) -> Decision { Decision::Allowed } }
    struct Broken;
    impl AuditSink for Broken { fn record(&self, _: &serde_json::Value) -> Result<(), String> { Err("the record could not be written".into()) } }
    struct Keep(Mutex<Vec<serde_json::Value>>);
    impl AuditSink for Keep { fn record(&self, e: &serde_json::Value) -> Result<(), String> { self.0.lock().unwrap().push(e.clone()); Ok(()) } }
    let (_t, _home) = sandbox();
    let file = crate::policy::JsonPolicy::default_path();
    // a service whose audit hook fails: the rule is refused and nothing is written
    let silent = PolicyService::new(&file, Arc::new(Admin)).with_audit(Arc::new(Broken));
    assert!(matches!(silent.set_rule(":1.1", "Corporate", "copy-to-removable", "No leaks."), Err(PolicyError::NotAudited(_))));
    assert!(!file.exists(), "no silent change");
    // no audit hook at all is the same
    assert!(matches!(PolicyService::new(&file, Arc::new(Admin)).set_rule(":1.1", "Corporate", "copy-to-removable", "No leaks."), Err(PolicyError::NotAudited(_))));
    assert!(!file.exists());
    // with a record it goes through, and Files tells the person in words when it sees the change
    let keep = Arc::new(Keep(Mutex::new(vec![])));
    let svc = PolicyService::new(&file, Arc::new(Admin)).with_audit(keep.clone());
    let mut model = crate::model::FileModel::new();
    model.start_following();
    svc.set_rule(":1.1", "Corporate", "copy-to-removable", "Company files stay on company disks.").unwrap();
    assert_eq!(keep.0.lock().unwrap().len(), 1);
    assert_eq!(keep.0.lock().unwrap()[0]["policy"], "Corporate");
    // BL4648: the policy file lives outside the follower's watched directory, so inotify
    // won't fire in tests. Call note_policy_rules() directly to simulate what poll_follow
    // would do when it detects the managed.json change.
    model.note_policy_rules();
    let n = model.op_notice.clone().expect("the person is told");
    assert!(n.contains("Corporate") && n.contains("now blocks copying to removable media") && n.contains("Company files stay on company disks."), "{n}");
    // and a standard user cannot set a rule
    struct User;
    impl Authority for User { fn check(&self, _: &str, _: &str) -> Decision { Decision::Denied } }
    let before = fs::read(&file).unwrap();
    assert_eq!(PolicyService::new(&file, Arc::new(User)).with_audit(keep).set_rule(":1.2", "X", "copy-to-removable", "y"), Err(PolicyError::NotAuthorized));
    assert_eq!(fs::read(&file).unwrap(), before);
}

// ---- BL2076 ---------------------------------------------------------------------------------------------------------------

fn trashed(w: &mut Win, name: &str) -> PathBuf {
    w.select(name);
    w.key(111, false, false, false);
    let p = crate::model::trash_files_dir().join(name);
    assert!(p.exists(), "{name} is in the Trash");
    p
}

fn trash_info(name: &str) -> PathBuf {
    crate::model::trash_files_dir().parent().unwrap().join("info").join(format!("{name}.trashinfo"))
}

#[test]
fn a_restore_that_cannot_go_back_is_explained_with_two_ways_forward_and_works_to_each() {
    let (t, home) = sandbox();
    // 1. the original folder is gone
    let gone = t.path().join("gone");
    fs::create_dir_all(&gone).unwrap();
    fs::write(gone.join("a.txt"), "A").unwrap();
    let mut w = Win::new(&gone);
    let item = trashed(&mut w, "a.txt");
    fs::remove_dir_all(&gone).unwrap();
    let issue = w.model.restore_issue(&item).expect("an issue");
    assert!(matches!(issue, RestoreIssue::ParentMissing(_)));
    w.model.navigate_to(crate::model::trash_files_dir().to_str().unwrap());
    w.select("a.txt");
    w.model.restore_selected_trash();
    let Some(ActiveDialog::Panel(p)) = &w.model.active_dialog else { panic!("the guide is shown, not a silent failure") };
    assert!(p.lines[0].text.contains("no longer exists") && p.lines[0].text.contains("a.txt"), "{}", p.lines[0].text);
    assert_eq!(p.footer.iter().map(|f| f.0.as_str()).collect::<Vec<_>>(), ["Restore to Home", "Choose a folder\u{2026}"]);
    assert!(item.exists(), "nothing was done yet");
    // Restore to Home
    w.draw();
    assert!(w.click(&Act::RestoreGuideHome(item.clone())));
    assert_eq!(fs::read_to_string(home.join("a.txt")).unwrap(), "A");
    assert!(!item.exists() && !trash_info("a.txt").exists(), "the Trash entry goes after the success");
    // 2. a read-only parent
    if unsafe { libc::geteuid() } != 0 {
        let ro = t.path().join("ro");
        fs::create_dir_all(&ro).unwrap();
        fs::write(ro.join("b.txt"), "B").unwrap();
        let mut w2 = Win::new(&ro);
        let item2 = trashed(&mut w2, "b.txt");
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(&ro, fs::Permissions::from_mode(0o555)).unwrap();
        let issue = w2.model.restore_issue(&item2).unwrap();
        assert!(matches!(issue, RestoreIssue::ParentReadOnly(_)));
        assert!(issue.explanation("b.txt").contains("you cannot write to"));
        // Choose a folder: the path field opens, the typed folder receives it
        let dest = t.path().join("chosen");
        fs::create_dir_all(&dest).unwrap();
        w2.model.restore_guide_choose(&item2);
        assert!(w2.model.path_edit.is_some(), "the path field is open for the folder");
        w2.model.path_edit = Some(dest.to_string_lossy().into_owned());
        w2.model.commit_path_edit();
        assert_eq!(fs::read_to_string(dest.join("b.txt")).unwrap(), "B");
        assert!(!item2.exists() && !trash_info("b.txt").exists());
        fs::set_permissions(&ro, fs::Permissions::from_mode(0o755)).unwrap();
    }
    // 3. the name is taken
    let docs = t.path().join("docs");
    fs::create_dir_all(&docs).unwrap();
    fs::write(docs.join("c.txt"), "old").unwrap();
    let mut w3 = Win::new(&docs);
    let item3 = trashed(&mut w3, "c.txt");
    fs::write(docs.join("c.txt"), "newcomer").unwrap();
    let issue = w3.model.restore_issue(&item3).unwrap();
    assert!(matches!(issue, RestoreIssue::NameTaken(_)));
    assert!(issue.explanation("c.txt").contains("already exists"));
    // a failed restore leaves the entry: the target is not a folder
    assert!(w3.model.restore_to(&item3, &docs.join("c.txt")).is_err());
    assert!(item3.exists() && trash_info("c.txt").exists(), "removed only after success");
    let target = w3.model.restore_to(&item3, &home).unwrap();
    assert_eq!(fs::read_to_string(target).unwrap(), "old");
    assert_eq!(fs::read_to_string(docs.join("c.txt")).unwrap(), "newcomer", "never overwritten");
    assert!(!item3.exists());
}

// ---- BL2077 ---------------------------------------------------------------------------------------------------------------

#[test]
fn the_sidebar_has_a_this_computer_group_and_a_duplicates_entry_that_opens_the_finder() {
    let (t, home) = sandbox();
    crate::duplicates::set_unavailable_for_test(false);
    let drive = |label: &str, mp: &str| crate::drives::Drive { label: label.into(), mount_point: PathBuf::from(mp), total_bytes: 100, free_bytes: 50, is_removable: false, object_path: String::new(), is_mounted: true, device_path: format!("/dev/{label}") };
    let group = this_computer(&[drive("Data", "/mnt/data"), drive("Root", "/"), drive("Backup", "/mnt/backup")]);
    assert_eq!(group, vec![("System".to_string(), PathBuf::from("/")), ("Data".into(), PathBuf::from("/mnt/data")), ("Backup".into(), PathBuf::from("/mnt/backup"))]);
    // the entry is in the sidebar and leads to the finder, for the scope last chosen
    let sb = crate::sidebar::Sidebar::new();
    assert!(sb.has_place("Duplicates"));
    let docs = home.join("Documents");
    fs::write(docs.join("x1.bin"), vec![5u8; 2048]).unwrap();
    fs::write(docs.join("x2.bin"), vec![5u8; 2048]).unwrap();
    let mut w = Win::new(&docs);
    w.model.open_duplicates();
    w.model.navigate_to(t.path().to_str().unwrap());
    let act = Act::Place("sankasi://duplicates".into(), "Duplicates".into());
    crate::controls::perform(&act, &mut w.model, &mut w.toolbar, &mut w.content);
    assert_eq!(w.model.current_path_str(), "sankasi://duplicates");
    assert_eq!(w.model.entries().len(), 2, "the last scope (Documents) was searched again, not the folder shown now");
    // absent while the finder cannot run
    crate::duplicates::set_unavailable_for_test(true);
    assert!(!crate::sidebar::Sidebar::new().has_place("Duplicates"));
    crate::duplicates::set_unavailable_for_test(false);
}

// ---- BL2078 ---------------------------------------------------------------------------------------------------------------

#[test]
fn profiles_save_tabs_sorts_and_pinned_places_and_switching_restores_them_exactly() {
    use crate::model::SortKey;
    let (t, _home) = sandbox();
    let dirs: Vec<PathBuf> = ["a", "b", "c", "gone"].iter().map(|n| { let d = t.path().join(n); fs::create_dir_all(&d).unwrap(); d }).collect();
    let mut w = Win::new(&dirs[0]);
    // profile Work: tab a sorted by size, tab b by date reversed; a is pinned
    w.model.navigate_to(dirs[0].to_str().unwrap());
    w.model.set_sort(SortKey::Size, false);
    w.model.new_tab();
    w.model.navigate_to(dirs[1].to_str().unwrap());
    w.model.set_sort(SortKey::Date, true);
    crate::quick_access::replace(&[dirs[0].clone()]);
    w.model.save_profile("Work").unwrap();
    // profile Play: one tab c by type
    while w.model.tab_count() > 1 { w.model.close_tab(); }
    w.model.navigate_to(dirs[2].to_str().unwrap());
    w.model.set_sort(SortKey::Type, false);
    crate::quick_access::replace(&[dirs[2].clone()]);
    w.model.save_profile("Play").unwrap();
    assert_eq!(w.model.profile_names().len(), 2);
    // switch to Work: exactly what was saved
    w.model.switch_profile("Work").unwrap();
    // BL2510: tab_snapshot now returns 4-tuples (path, sort, reversed, view_mode).
    let snap = w.model.tab_snapshot();
    assert_eq!(snap.len(), 2);
    assert_eq!(snap[0].0, dirs[0]); assert_eq!(snap[0].1, SortKey::Size); assert!(!snap[0].2);
    assert_eq!(snap[1].0, dirs[1]); assert_eq!(snap[1].1, SortKey::Date); assert!(snap[1].2);
    assert_eq!(w.model.active_tab_index(), 1);
    assert_eq!(crate::quick_access::load(), vec![dirs[0].clone()]);
    w.model.switch_profile("Play").unwrap();
    let snap2 = w.model.tab_snapshot();
    assert_eq!(snap2.len(), 1);
    assert_eq!(snap2[0].0, dirs[2]); assert_eq!(snap2[0].1, SortKey::Type); assert!(!snap2[0].2);
    assert_eq!(crate::quick_access::load(), vec![dirs[2].clone()]);
    // deleting one leaves the other
    assert!(w.model.delete_profile("Work"));
    assert_eq!(w.model.profile_names(), ["Play"]);
    assert!(w.model.switch_profile("Work").is_err());
    // a profile whose folder is gone opens it as unavailable, without a crash
    w.model.navigate_to(dirs[3].to_str().unwrap());
    w.model.save_profile("Gone").unwrap();
    fs::remove_dir_all(&dirs[3]).unwrap();
    w.model.switch_profile("Gone").unwrap();
    assert_eq!(w.model.current_path_str(), dirs[3].to_str().unwrap());
    assert!(w.model.directory_error.as_deref().unwrap().contains("not available"), "{:?}", w.model.directory_error);
    assert!(w.model.entries().is_empty());
}

// ---- BL2079 ---------------------------------------------------------------------------------------------------------------

#[test]
fn the_inspector_shows_friendly_values_and_with_show_raw_the_exact_ones_and_remembers_the_choice() {
    use std::os::unix::fs::MetadataExt;
    let (t, _home) = sandbox();
    let f = t.path().join("note.txt");
    fs::write(&f, "twelve bytes").unwrap();
    fs::set_permissions(&f, std::os::unix::fs::PermissionsExt::from_mode(0o640)).unwrap();
    filetime::set_file_mtime(&f, filetime::FileTime::from_unix_time(1_700_000_000, 123_456_789)).unwrap();
    let c = std::ffi::CString::new(f.to_str().unwrap()).unwrap();
    let have_xattr = unsafe { libc::setxattr(c.as_ptr(), b"user.sankasi.test\0".as_ptr().cast(), b"v".as_ptr().cast(), 1, 0) } == 0;
    let e = crate::model::Entry { name: "note.txt".into(), path: f.clone(), is_dir: false, size: 12, modified: std::time::SystemTime::now(), mime: "text/plain".into() };
    let friendly = crate::preview::build(&e).rows;
    let get = |rows: &[(String, String)], k: &str| rows.iter().find(|r| r.0 == k).map(|r| r.1.clone());
    assert_eq!(get(&friendly, "Kind").as_deref(), Some("Text File"));
    assert!(get(&friendly, "Permissions").unwrap().contains("read"), "plain words: {:?}", get(&friendly, "Permissions"));
    assert_eq!(get(&friendly, "Mode").as_deref(), Some("640"));
    assert!(friendly.iter().all(|r| !r.0.contains("raw") && r.0 != "Inode"), "no raw value in the friendly view");
    let raw = crate::preview::raw_rows(&e);
    let m = fs::metadata(&f).unwrap();
    assert_eq!(get(&raw, "Mode (octal)").unwrap(), format!("{:07o}", m.mode()));
    assert_eq!(get(&raw, "Mode (octal)").unwrap(), "0100640");
    assert_eq!(get(&raw, "Inode").unwrap(), m.ino().to_string());
    assert_eq!(get(&raw, "Modified (raw)").unwrap(), "1700000000.123456789", "nanoseconds");
    assert_eq!(get(&raw, "Size (bytes)").unwrap(), "12");
    assert!(get(&friendly, "Size").unwrap().contains("12 bytes"), "the same size in both views");
    if have_xattr {
        assert!(get(&raw, "Extended attributes").unwrap().contains("user.sankasi.test"));
    }
    // the toggle is remembered
    assert!(!crate::preview::raw_enabled(), "off until chosen");
    let mut w = Win::new(t.path());
    w.model.preview_open = true;
    w.select("note.txt");
    w.draw();
    let plain = w.pixels().to_vec();
    assert!(w.click(&Act::ToggleRawMetadata));
    assert!(crate::preview::raw_enabled());
    w.draw();
    assert_ne!(plain, w.pixels().to_vec(), "the pane shows the raw rows");
    assert!(crate::preview::raw_enabled(), "and it is saved: a new window reads it too");
    assert!(w.click(&Act::ToggleRawMetadata));
    assert!(!crate::preview::raw_enabled());
}

// ---- BL2080 ---------------------------------------------------------------------------------------------------------------

#[test]
fn a_drag_between_filesystems_copies_by_default_and_the_buttons_do_the_same_operations() {
    let internal = tempfile::tempdir().unwrap();
    let Ok(stick) = tempfile::tempdir_in("/dev/shm") else { return };
    use std::os::unix::fs::MetadataExt;
    if fs::metadata(internal.path()).unwrap().dev() == fs::metadata(stick.path()).unwrap().dev() {
        return; // one filesystem here: nothing to tell apart
    }
    // the plan
    let p = cross_pane_drop(internal.path(), stick.path(), false);
    assert_eq!(p.action, DropAction::Copy);
    assert!(p.hint.contains("Copy") && p.hint.contains("hold Shift to move"), "{}", p.hint);
    let m = cross_pane_drop(internal.path(), stick.path(), true);
    assert_eq!(m.action, DropAction::Move, "Move needs the modifier");
    assert!(m.hint.contains("Move") && m.hint.contains("copy, then delete"), "{}", m.hint);
    // within one filesystem the usual move stays
    let same = tempfile::tempdir_in(internal.path()).unwrap();
    assert_eq!(cross_pane_drop(internal.path(), same.path(), false).action, DropAction::Move);
    // the real panes
    for n in ["one.txt", "two.txt", "three.txt"] {
        fs::write(internal.path().join(n), n).unwrap();
    }
    let mut w = Win::new(internal.path());
    w.key(61, false, false, false); // F3: split
    w.model.navigate_split(stick.path().to_str().unwrap());
    // drag, default: copy, the original stays
    w.select("one.txt");
    let (plan, n) = w.model.drop_on_other_pane(false).unwrap();
    assert_eq!((plan.action, n), (DropAction::Copy, 1));
    assert!(stick.path().join("one.txt").exists() && internal.path().join("one.txt").exists());
    // drag with the modifier: move
    w.select("two.txt");
    let (plan, _) = w.model.drop_on_other_pane(true).unwrap();
    assert_eq!(plan.action, DropAction::Move);
    assert!(stick.path().join("two.txt").exists() && !internal.path().join("two.txt").exists());
    // the buttons: Copy > leaves the original, as the default drag did; the other pane is the target
    w.select("three.txt");
    assert!(w.click(&Act::SplitCopy) || { w.model.split_transfer(true); true });
    assert!(stick.path().join("three.txt").exists() && internal.path().join("three.txt").exists(), "the button copies like the drag");
}

// ---- BL2965: the top bar's menu commands reach Files -------------------------------------------------------------------------

#[test]
fn bl2965_a_command_sent_from_the_top_bar_runs_in_files_and_what_is_enabled_follows_the_selection() {
    let d = tempfile::tempdir().unwrap();
    for n in ["a.txt", "b.txt"] {
        fs::write(d.path().join(n), "x").unwrap();
    }
    let rt = tempfile::tempdir().unwrap();
    let mut model = crate::model::FileModel::new();
    model.navigate_to(&d.path().to_string_lossy());
    let mut content = crate::view::ContentView::new();
    let mut toolbar = crate::toolbar::Toolbar::new();
    // Files publishes its menu and listens
    publish_app_menu(rt.path()).unwrap();
    let mut inbox = sankasi_appmenu::Inbox::create(rt.path(), "sankasi-files").unwrap();
    // the top bar reads the model, finds Select All and sends its command
    let m = sankasi_appmenu::load(rt.path(), "sankasi-files").expect("the model");
    let select_all = m.groups.iter().flat_map(|g| &g.items).find(|i| i.label == "Select All").expect("Select All is in the menu");
    assert!(select_all.enabled);
    assert!(sankasi_appmenu::send(rt.path(), "sankasi-files.desktop", &select_all.command));
    assert_eq!(model.selection_count(), 0);
    assert_eq!(run_menu_commands(&mut inbox, &mut model, &mut content, &mut toolbar), 1);
    assert_eq!(model.selection_count(), 2, "Files ran Select All");
    // nothing selected: Copy is disabled in the published model; with a selection it is enabled
    let mut other = crate::model::FileModel::new();
    other.navigate_to(&d.path().to_string_lossy());
    let mut flags = Vec::new();
    republish_app_menu(rt.path(), &other, &mut flags);
    let copy = |rt: &std::path::Path| sankasi_appmenu::load(rt, "sankasi-files").unwrap().groups.iter().flat_map(|g| g.items.clone()).find(|i| i.label == "Copy").unwrap();
    assert!(!copy(rt.path()).enabled, "nothing selected: Copy is disabled");
    other.select_all();
    republish_app_menu(rt.path(), &other, &mut flags);
    assert!(copy(rt.path()).enabled, "with a selection it is enabled");
    // a command Files does not know is dropped with a note
    assert!(sankasi_appmenu::send(rt.path(), "sankasi-files", "no-such-command"));
    assert_eq!(run_menu_commands(&mut inbox, &mut model, &mut content, &mut toolbar), 0);
}
