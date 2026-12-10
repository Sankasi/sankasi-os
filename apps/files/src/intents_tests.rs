#![allow(deprecated)] // filetime::set_file_mtime: std::fs::set_times is still unstable (rust #147455)
//! BL1927-BL1929 and BL1979-BL1981 through the real model, dialogs and controls, with a fake planner and backends.
use crate::ask::Overwrite;
use crate::controls::{self, Act};
use crate::dialogs::ActiveDialog;
use crate::intents::*;
use crate::model::FileModel;
use crate::search_chips::ParsedQuery;
use std::cell::RefCell;
use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant, SystemTime};

fn click(m: &mut FileModel, act: Act) {
    let mut tb = crate::toolbar::Toolbar::new();
    let mut view = crate::view::ContentView::new();
    controls::perform(&act, m, &mut tb, &mut view);
}

fn paint_dialog(m: &FileModel) {
    controls::clear();
    let theme = sankasi_ui::theme::Theme::dark();
    let mut buf = sankasi_toolkit::render::Renderer::new(1100, 900);
    buf.clear(theme.bg);
    crate::view::draw_active_dialog(&mut buf, &theme, &mut sankasi_toolkit::text::FontCache::new(13.0), m.active_dialog.as_ref().unwrap(), 1100, 900);
}

fn panel_lines(m: &FileModel) -> Vec<String> {
    match m.active_dialog.as_ref() { Some(ActiveDialog::Panel(p)) => p.lines.iter().map(|l| l.text.clone()).collect(), _ => panic!("a panel is open") }
}

fn put(p: &Path, body: &[u8], age_days: u64) {
    fs::create_dir_all(p.parent().unwrap()).unwrap();
    fs::write(p, body).unwrap();
    let t = SystemTime::now() - Duration::from_secs(age_days * 86_400);
    filetime::set_file_mtime(p, filetime::FileTime::from_system_time(t)).unwrap();
}

fn snapshot(root: &Path) -> Vec<(PathBuf, Vec<u8>)> {
    fn walk(d: &Path, out: &mut Vec<(PathBuf, Vec<u8>)>) {
        let mut es: Vec<_> = fs::read_dir(d).unwrap().map(|e| e.unwrap().path()).collect();
        es.sort();
        for p in es {
            if p.is_dir() { out.push((p.clone(), vec![])); walk(&p, out); } else { out.push((p.clone(), fs::read(&p).unwrap())); }
        }
    }
    let mut v = Vec::new();
    walk(root, &mut v);
    v
}

// ---- BL1927 ---------------------------------------------------------------------------------------------------------------

#[test]
#[serial_test::serial]
fn bl1927_find_becomes_visible_filter_chips_and_editing_a_chip_reruns_without_the_service() {
    let t = tempfile::tempdir().unwrap();
    let r = t.path();
    put(&r.join("docs/invoice_big.pdf"), &vec![b'x'; 2 * 1024 * 1024], 10);
    put(&r.join("docs/invoice_small.pdf"), &vec![b'x'; 50 * 1024], 5);
    put(&r.join("docs/invoice_old.pdf"), &vec![b'x'; 2 * 1024 * 1024], 200);
    put(&r.join("docs/holiday.jpg"), &vec![b'x'; 3 * 1024 * 1024], 3);
    let dbdir = tempfile::tempdir().unwrap();
    let svc = crate::index_service::IndexService::start_with(dbdir.path().join("index.sqlite3"), vec![r.to_path_buf()], PathBuf::from("/nonexistent-sys"));
    let started = Instant::now();
    while !svc.ready() {
        assert!(started.elapsed() < Duration::from_secs(20), "index never became ready");
        std::thread::sleep(Duration::from_millis(20));
    }
    crate::index_service::install(svc);

    // the typed query the planner answers with: type, a 60-day range, size above 1 MB
    let query = ParsedQuery { keyword: "invoice".into(), type_label: Some("Documents".into()), type_exts: ["pdf", "doc", "docx", "odt", "rtf", "txt", "md"].map(String::from).to_vec(), modified_days: Some(60), min_size: Some(1 << 20), ..Default::default() };
    let planner = FakePlanner::new().with("invoices from the last two months larger than 1 mb", Plan::Find(query));
    let mut m = FileModel::new();
    m.navigate_to(r.to_str().unwrap());
    run(&mut m, &planner, "Invoices from the last two months larger than 1 MB").unwrap();
    m.settle_search();
    let chips: Vec<String> = m.index_search.as_ref().expect("an index search").chips().iter().map(|c| c.text()).collect();
    assert_eq!(chips, ["Type: Documents", "Modified: 60d", "Location: All", "Size: >1 MB"], "the filters are visible chips");
    let names: Vec<String> = m.entries().iter().map(|e| e.name.clone()).collect();
    assert_eq!(names, ["invoice_big.pdf"], "{names:?}");
    assert_eq!(planner.calls(), 1);
    assert_eq!(planner.last_request().unwrap().location, r.to_path_buf(), "the request carries the location");

    // editing a chip re-runs the query; the service is not asked again
    assert!(m.edit_search_chip(3, ">3MB"));
    m.settle_search();
    assert!(m.entries().is_empty(), "nothing is over 3 MB and recent and an invoice");
    assert!(m.edit_search_chip(3, ">10KB"));
    m.settle_search();
    let mut names: Vec<String> = m.entries().iter().map(|e| e.name.clone()).collect();
    names.sort();
    assert_eq!(names, ["invoice_big.pdf", "invoice_small.pdf"]);
    assert!(m.edit_search_chip(1, "400d"));
    m.settle_search();
    assert_eq!(m.entries().len(), 3, "the old invoice joins");
    assert!(!m.edit_search_chip(1, "soon"), "a value that is not a range is refused");
    assert_eq!(planner.calls(), 1, "no further call to the service");
    assert_eq!(m.index_search.as_ref().unwrap().chips().iter().map(|c| c.text()).collect::<Vec<_>>()[1], "Modified: 400d");
    crate::index_service::uninstall();
}

// ---- BL1928 ---------------------------------------------------------------------------------------------------------------

fn mounts_with(mount_point: &Path, opts: &str) -> crate::mountinfo::Mounts {
    crate::mountinfo::Mounts::from_text(&format!("36 35 98:0 / {} {opts} - ext4 /dev/sdb1 {opts}\n", mount_point.display()), PathBuf::from("/nonexistent-sys"))
}

#[test]
fn bl1928_explain_names_the_cause_and_the_real_errno_from_system_facts() {
    if unsafe { libc::geteuid() } == 0 { return; } // root can read mode 000
    let t = tempfile::tempdir().unwrap();
    let who = crate::perms::Who::current();
    let live = crate::mountinfo::Mounts::from_text("", PathBuf::from("/nonexistent-sys"));
    let handler = |_: &str| true;
    // a mode 000 file
    let locked = t.path().join("locked.txt");
    fs::write(&locked, "TOP-SECRET-PAYLOAD").unwrap();
    fs::set_permissions(&locked, fs::Permissions::from_mode(0)).unwrap();
    let e = explain(&locked, &who, &live, &handler);
    assert_eq!(e.cause, Cause::NotReadable);
    assert_eq!((e.errno, e.errno_text.as_str()), (Some(libc::EACCES), "Permission denied (os error 13)"));
    assert!(e.lines.iter().any(|l| l.contains("---------") || l.contains("no access")), "{:?}", e.lines);
    assert!(fs::File::open(&locked).is_err(), "and the system really does refuse it");
    // a file on a read-only mount
    let ro = t.path().join("usb/readme.txt");
    put(&ro, b"hello", 1);
    let mounts = mounts_with(&t.path().join("usb"), "ro,noatime");
    let e = explain(&ro, &who, &mounts, &handler);
    assert_eq!(e.cause, Cause::ReadOnlyMount);
    assert_eq!((e.errno, e.errno_text.as_str()), (Some(libc::EROFS), "Read-only file system (os error 30)"));
    assert!(e.lines.iter().any(|l| l.contains("read-only")));
    // a file nothing opens
    let odd = t.path().join("blob.xyz123");
    fs::write(&odd, b"\x01\x02\x03binary").unwrap();
    let e = explain(&odd, &who, &live, &|_: &str| false);
    assert_eq!(e.cause, Cause::NoHandler);
    assert_eq!(e.errno, None);
    assert!(e.errno_text.contains("no application"), "{}", e.errno_text);
    // a missing file carries the real ENOENT
    let e = explain(&t.path().join("gone.txt"), &who, &live, &handler);
    assert_eq!((e.cause, e.errno_text.as_str()), (Cause::Missing, "No such file or directory (os error 2)"));
    // an ordinary file has nothing in its way
    let fine = t.path().join("fine.txt");
    fs::write(&fine, "x").unwrap();
    assert_eq!(explain(&fine, &who, &live, &handler).cause, Cause::Openable);
    // the payload for the service holds facts, never content
    let payload = facts_payload(&locked, &who, &live, &handler);
    assert!(!payload.contains("TOP-SECRET-PAYLOAD"), "{payload}");
    assert!(payload.contains("\"errno\":13") && payload.contains("locked.txt"), "{payload}");
    let payload = facts_payload(&ro, &who, &mounts, &handler);
    assert!(payload.contains("\"read_only\":true") && !payload.contains("hello"), "{payload}");
    // and through the window: the planner names the file, the answer is a panel
    let planner = FakePlanner::new().with("why can", Plan::Explain { path: locked.clone() });
    let mut m = FileModel::new();
    run(&mut m, &planner, "Why can this file not be opened?").unwrap();
    let lines = panel_lines(&m);
    assert!(lines.iter().any(|l| l.contains("You do not have permission to read it")) && lines.iter().any(|l| l.contains("Permission denied (os error 13)")), "{lines:?}");
}

// ---- BL1929 ---------------------------------------------------------------------------------------------------------------

#[derive(Default)]
struct Recorder(RefCell<Vec<Snippet>>);
impl SummaryBackend for Recorder {
    fn summarize(&self, s: &[Snippet]) -> String {
        *self.0.borrow_mut() = s.to_vec();
        format!("A summary of {} file(s).", s.len())
    }
}

#[test]
fn bl1929_summarize_sends_only_the_readable_file_and_names_what_it_skipped() {
    if unsafe { libc::geteuid() } == 0 { return; }
    let t = tempfile::tempdir().unwrap();
    let readable = t.path().join("readable.txt");
    let locked = t.path().join("locked.txt");
    let private = t.path().join("noindex/private.txt");
    let outside = t.path().join("outside.txt");
    put(&readable, b"Q3 revenue grew 4 percent.", 1);
    put(&locked, b"LOCKED-CONTENT", 1);
    fs::set_permissions(&locked, fs::Permissions::from_mode(0)).unwrap();
    put(&private, b"PRIVATE-CONTENT", 1);
    put(&outside, b"OUTSIDE-CONTENT", 1);
    let backend = Recorder::default();
    let selection = vec![readable.clone(), locked.clone(), private.clone()];
    let excluded = |p: &Path| p.starts_with(t.path().join("noindex"));
    let out = summarize(&selection, &backend, &excluded);
    let sent = backend.0.borrow();
    assert_eq!(sent.len(), 1, "only one snippet went to the backend");
    assert_eq!(sent[0].source, "readable.txt");
    assert!(sent[0].quoted.contains("Q3 revenue grew 4 percent.") && sent[0].quoted.starts_with("<<<DATA source=\"readable.txt\""), "the approved snippet, as quoted data");
    let all: String = sent.iter().map(|s| s.quoted.clone()).collect();
    assert!(!all.contains("LOCKED-CONTENT") && !all.contains("PRIVATE-CONTENT") && !all.contains("OUTSIDE-CONTENT"));
    assert_eq!(out.sent, vec![readable]);
    let skipped: Vec<(String, String)> = out.skipped.iter().map(|(p, w)| (p.file_name().unwrap().to_string_lossy().into_owned(), w.clone())).collect();
    assert_eq!(skipped.len(), 2);
    assert!(skipped[0].0 == "locked.txt" && skipped[0].1.contains("not readable") && skipped[0].1.contains("Permission denied"), "{skipped:?}");
    assert!(skipped[1].0 == "private.txt" && skipped[1].1.contains("excluded from indexing"), "{skipped:?}");
    // the panel lists who was skipped and why
    let mut m = FileModel::new();
    m.active_dialog = Some(ActiveDialog::Panel(out.panel()));
    let lines = panel_lines(&m);
    assert!(lines.iter().any(|l| l.contains("A summary of 1 file")) && lines.iter().any(|l| l.contains("locked.txt") && l.contains("not readable")) && lines.iter().any(|l| l.contains("private.txt")), "{lines:?}");
    // a binary file is not sent either
    let bin = t.path().join("blob.bin");
    fs::write(&bin, [0u8, 1, 2, 0, 9]).unwrap();
    let out = summarize(&[bin], &backend, &|_: &Path| false);
    assert!(out.sent.is_empty() && out.skipped[0].1.contains("not a text file"));
}

// ---- BL1979 ---------------------------------------------------------------------------------------------------------------

#[test]
fn bl1979_a_transfer_plan_opens_the_collision_and_space_review_and_no_approval_is_minted_until_both_are_resolved() {
    let t = tempfile::tempdir().unwrap();
    let assets = t.path().join("project/assets");
    let usb = t.path().join("usb");
    for n in ["logo.png", "banner.png", "icons.svg"] { put(&assets.join(n), &vec![7u8; 1000], 1); }
    put(&usb.join("logo.png"), b"old logo", 30);
    let sources: Vec<PathBuf> = ["logo.png", "banner.png", "icons.svg"].iter().map(|n| assets.join(n)).collect();
    let before = snapshot(t.path());
    // the USB stick has 500 bytes free
    crate::ops::set_free_space_override(Some(Box::new(|p: &Path| p.to_string_lossy().contains("usb").then_some(500))));
    let planner = FakePlanner::new().with("copy project assets", Plan::Transfer { sources: sources.clone(), target: usb.clone() });
    let mut m = FileModel::new();
    run(&mut m, &planner, "Copy project assets to the USB drive").unwrap();
    let Some(ActiveDialog::Review(rd)) = m.active_dialog.as_ref() else { panic!("the transfer review opens") };
    assert!(rd.agent && rd.conflicts == 1, "the collision is counted");
    assert!(rd.errors().iter().any(|e| e.contains("Not enough space")), "{:?}", rd.errors());
    paint_dialog(&m);
    let acts: Vec<Act> = controls::all().into_iter().map(|h| h.act).collect();
    assert!(acts.contains(&Act::ReviewPolicy(Overwrite::KeepBoth)) && acts.contains(&Act::ReviewRecheck), "the review offers the collision choices and a space check");
    assert!(!acts.contains(&Act::ReviewStart), "Start is not offered");
    click(&mut m, Act::ReviewStart);
    assert!(m.agent_ops_run.is_empty() && snapshot(t.path()) == before, "no approval, nothing copied");
    // the collision resolved, the space still short: still no approval
    click(&mut m, Act::ReviewPolicy(Overwrite::KeepBoth));
    paint_dialog(&m);
    assert!(!controls::all().iter().any(|h| h.act == Act::ReviewStart));
    click(&mut m, Act::ReviewStart);
    assert!(m.agent_ops_run.is_empty() && snapshot(t.path()) == before);
    // room made: check again, and now Start approves exactly this plan
    crate::ops::set_free_space_override(Some(Box::new(|_: &Path| Some(10_000_000))));
    click(&mut m, Act::ReviewRecheck);
    paint_dialog(&m);
    assert!(controls::all().iter().any(|h| h.act == Act::ReviewStart), "now it can start");
    click(&mut m, Act::ReviewStart);
    assert_eq!(m.agent_ops_run.len(), 3, "one approved run (three file operations), only after both were resolved");
    let want = transfer_proposal(&sources, &usb, Some(Overwrite::KeepBoth)).hash();
    let entries = crate::ask::audit_entries();
    assert!(entries.iter().any(|e| e["decision"] == "approved" && e["plan_hash"] == want.as_str()), "the approval is bound to the exact plan: {entries:?}");
    assert_eq!(fs::read(usb.join("logo.png")).unwrap(), b"old logo", "keep both never replaces");
    assert_eq!(fs::read(usb.join("logo (2).png")).unwrap().len(), 1000);
    assert!(usb.join("banner.png").exists() && usb.join("icons.svg").exists());
    crate::ops::set_free_space_override(None);
}

// ---- BL1980 ---------------------------------------------------------------------------------------------------------------

#[test]
fn bl1980_organize_previews_three_folders_flags_the_collision_and_approval_waits_for_a_choice() {
    let t = tempfile::tempdir().unwrap();
    let src = t.path().join("photos");
    for n in ["IMG_1.jpg", "IMG_2.jpg", "IMG_3.jpg", "IMG_4.jpg", "IMG_5.jpg"] { put(&src.join(n), n.as_bytes(), 1); }
    let (beach, city, hills) = (t.path().join("Beach"), t.path().join("City"), t.path().join("Hills"));
    put(&beach.join("IMG_2.jpg"), b"a different IMG_2", 20);
    let groups = vec![
        (beach.clone(), vec![src.join("IMG_1.jpg"), src.join("IMG_2.jpg")]),
        (city.clone(), vec![src.join("IMG_3.jpg"), src.join("IMG_4.jpg")]),
        (hills.clone(), vec![src.join("IMG_5.jpg")]),
    ];
    let planner = FakePlanner::new().with("group these photos by event", Plan::Organize { groups });
    let mut m = FileModel::new();
    run(&mut m, &planner, "Group these photos by event").unwrap();
    let lines = panel_lines(&m);
    for (d, n) in [(&beach, "2 files"), (&city, "2 files"), (&hills, "1 file")] {
        assert!(lines.iter().any(|l| l.contains(&d.display().to_string()) && l.contains(n)), "{d:?} {n}: {lines:?}");
    }
    assert!(lines.iter().any(|l| l.starts_with("Collision: IMG_2.jpg") && l.contains("different content")), "{lines:?}");
    assert!(lines.iter().any(|l| l.contains("Approval needs every collision resolved")));
    paint_dialog(&m);
    let acts: Vec<Act> = controls::all().into_iter().map(|h| h.act).collect();
    assert!(!acts.contains(&Act::OrganizeApprove), "approval is disabled");
    assert!(acts.contains(&Act::OrganizeResolve(0, Overwrite::KeepBoth)) && acts.contains(&Act::OrganizeResolve(0, Overwrite::Skip)));
    assert!(m.organize_approve().is_err(), "and refused when asked anyway");
    click(&mut m, Act::OrganizeApprove);
    assert!(!matches!(m.active_dialog, Some(ActiveDialog::Ask(_))));
    // Keep both
    click(&mut m, Act::OrganizeResolve(0, Overwrite::KeepBoth));
    paint_dialog(&m);
    assert!(controls::all().iter().any(|h| h.act == Act::OrganizeApprove), "now it can be approved");
    click(&mut m, Act::OrganizeApprove);
    let Some(ActiveDialog::Ask(sheet)) = m.active_dialog.as_ref() else { panic!("the approval sheet follows") };
    assert_eq!(sheet.lines.len(), 5);
    assert!(src.join("IMG_1.jpg").exists(), "nothing moved yet");
    click(&mut m, Act::AskConfirm);
    assert!(!src.join("IMG_1.jpg").exists() && city.join("IMG_3.jpg").exists() && hills.join("IMG_5.jpg").exists());
    assert_eq!(fs::read(beach.join("IMG_2.jpg")).unwrap(), b"a different IMG_2", "the existing file stays");
    assert_eq!(fs::read(beach.join("IMG_2 (2).jpg")).unwrap(), b"IMG_2.jpg");
    // Skip leaves the file where it is
    let src2 = t.path().join("more");
    put(&src2.join("dup.jpg"), b"same bytes", 1);
    let city2 = t.path().join("City2");
    put(&city2.join("dup.jpg"), b"same bytes", 3);
    m.organize_preview(OrganizePlan::build(vec![(city2.clone(), vec![src2.join("dup.jpg")])]));
    assert!(panel_lines(&m).iter().any(|l| l.contains("duplicate")), "same content is called out");
    click(&mut m, Act::OrganizeResolve(0, Overwrite::Skip));
    click(&mut m, Act::OrganizeApprove);
    let Some(ActiveDialog::Ask(sheet)) = m.active_dialog.as_ref() else { panic!() };
    assert!(sheet.lines.is_empty(), "the skipped file is not part of the plan");
}

// ---- BL1981 ---------------------------------------------------------------------------------------------------------------

#[test]
fn bl1981_compare_shows_paths_times_and_the_diff_for_text_and_checksums_for_binaries_and_changes_nothing() {
    let t = tempfile::tempdir().unwrap();
    let (a, b) = (t.path().join("proposal_v1.txt"), t.path().join("proposal_v2.txt"));
    put(&a, b"intro\nprice: 100\nterms: net 30\n", 40);
    put(&b, b"intro\nprice: 120\nterms: net 30\n", 2);
    let (ba, bb) = (t.path().join("a.bin"), t.path().join("b.bin"));
    put(&ba, &[0u8, 1, 2, 3, 0, 5], 1);
    put(&bb, &[0u8, 1, 2, 9, 0, 5], 1);
    let before = snapshot(t.path());
    let planner = FakePlanner::new().with("compare versions", Plan::Compare { a: a.clone(), b: b.clone() }).with("compare the blobs", Plan::Compare { a: ba.clone(), b: bb.clone() });
    let mut m = FileModel::new();
    run(&mut m, &planner, "Compare versions of this proposal").unwrap();
    let lines = panel_lines(&m);
    assert!(lines[0].starts_with(&format!("A: {}", a.display())) && lines[0].contains("modified"), "{lines:?}");
    assert!(lines[1].starts_with(&format!("B: {}", b.display())) && lines[1].contains("modified"));
    assert_ne!(lines[0].split("modified").nth(1), lines[1].split("modified").nth(1), "each file's own time");
    assert!(lines.iter().any(|l| l.contains("The files differ")));
    assert!(lines.iter().any(|l| l.ends_with("-price: 100")) && lines.iter().any(|l| l.ends_with("+price: 120")), "the diff hunk: {lines:?}");
    // binaries: checksums, no diff text
    run(&mut m, &planner, "Compare the blobs").unwrap();
    let lines = panel_lines(&m);
    assert!(lines.iter().any(|l| l.contains("SHA-256 differs")), "{lines:?}");
    let shas: Vec<&String> = lines.iter().filter(|l| l.starts_with("A: ") && l.len() > 60 || l.starts_with("B: ") && l.len() > 60).collect();
    assert_eq!(shas.len(), 2, "{lines:?}");
    assert_ne!(shas[0][3..], shas[1][3..], "differing sha256 values");
    assert!(!lines.iter().any(|l| l.starts_with('@') || l.trim_start().starts_with('-') || l.contains(" +")), "no diff text for binaries: {lines:?}");
    assert_eq!(snapshot(t.path()), before, "both files are byte-identical afterwards");
}

// ---- BL1985: the rule planner's plans on screen ------------------------------------------------------------------------

#[test]
fn bl1985_the_rule_planners_find_group_and_move_plans_are_shown_by_files_and_nothing_changes() {
    use sankasi_assistant::planner::RulePlanner;
    use sankasi_assistant::{BackendInput, OperationPlan};
    let t = tempfile::tempdir().unwrap();
    let a = t.path().join("a.pdf");
    let b = t.path().join("b.png");
    put(&a, b"pdf", 1);
    put(&b, b"png", 1);
    let before = snapshot(t.path());
    let planner = RulePlanner::new(t.path().to_path_buf());
    let plan = |request: &str| -> OperationPlan { planner.plan(&BackendInput { request: request.into(), location: t.path().to_path_buf(), selection: vec![a.clone(), b.clone()], snippets: vec![] }).unwrap() };
    let mut m = FileModel::new();
    m.navigate_to(t.path().to_str().unwrap());
    // find: the typed query becomes the search the chips are made from
    m.show_plan(&plan("find invoices from the last two months larger than 1 MB"), crate::ask::Origin::default());
    assert_eq!(m.search_query_text(), "invoice modified:60d size:>1048576");
    // group by type: the destinations are previewed first
    m.show_plan(&plan("group these by type"), crate::ask::Origin::default());
    let lines = panel_lines(&m);
    assert!(lines.iter().any(|l| l.contains("Documents") && l.contains("1 file")) && lines.iter().any(|l| l.contains("Images") && l.contains("1 file")), "{lines:?}");
    // a move goes to the approval sheet
    m.show_plan(&plan("move these to Archive"), crate::ask::Origin::default());
    let Some(ActiveDialog::Ask(sheet)) = m.active_dialog.as_ref() else { panic!("the approval sheet") };
    assert_eq!(sheet.lines.len(), 2);
    assert_eq!(snapshot(t.path()), before, "nothing changed");
}
