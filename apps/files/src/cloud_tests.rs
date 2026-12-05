//! BL1933-BL1939 in the window: a cloud account (a local WebDAV fixture) as a place, availability states on rows, opening a
//! placeholder with progress and Cancel, quota in Properties and the tooltip, conflicts, and the pause and metered rules.
use crate::controls::{self, Act};
use crate::dialogs::ActiveDialog;
use crate::model::FileModel;
use sankasi_files_cloud::fixture::Fixture;
use sankasi_files_cloud::{Account, CloudProvider, Network};
use std::os::unix::fs::MetadataExt;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

struct World {
    fx: Fixture,
    cache: tempfile::TempDir,
    p: Arc<CloudProvider>,
}

fn world() -> World {
    crate::cloud::clear();
    crate::cloud::set_network(None);
    let fx = Fixture::start();
    let cache = tempfile::tempdir().unwrap();
    let root = cache.path().join("ana@localhost");
    let p = Arc::new(CloudProvider::new(Account { id: "ana@localhost".into(), url: fx.url.clone(), user: fx.user.clone() }, &fx.password, root));
    crate::cloud::register(p.clone());
    World { fx, cache, p }
}

fn into_docs(w: &World) -> FileModel {
    let mut m = FileModel::new();
    m.navigate_to(w.p.tree_dir().to_str().unwrap());
    // listing a cloud folder happens off the UI thread: wait for the worker, as the event loop would by polling
    assert!(wait(|| { m.poll_cloud(); crate::cloud::pending() == 0 && w.p.tree_path("docs").exists() }));
    m.navigate_to(w.p.tree_path("docs").to_str().unwrap());
    assert!(wait(|| { m.poll_cloud(); crate::cloud::pending() == 0 }));
    m.poll_cloud();
    m
}

fn select(m: &mut FileModel, name: &str) -> PathBuf {
    let i = m.entries().iter().position(|e| e.name == name).unwrap_or_else(|| panic!("{name} is listed: {:?}", m.entries().iter().map(|e| &e.name).collect::<Vec<_>>()));
    m.select_index(i);
    m.entries()[i].path.clone()
}

fn click(m: &mut FileModel, act: Act) {
    let mut tb = crate::toolbar::Toolbar::new();
    let mut view = crate::view::ContentView::new();
    controls::perform(&act, m, &mut tb, &mut view);
}

fn wait(mut f: impl FnMut() -> bool) -> bool {
    let t = Instant::now();
    while t.elapsed() < Duration::from_secs(10) {
        if f() { return true; }
        std::thread::sleep(Duration::from_millis(5));
    }
    false
}

fn panel_title(m: &FileModel) -> Option<String> {
    match m.active_dialog.as_ref() { Some(ActiveDialog::Panel(p)) => Some(p.title.clone()), _ => None }
}

fn paint_dialog(m: &FileModel) {
    controls::clear();
    let theme = sankasi_ui::theme::Theme::dark();
    let mut buf = sankasi_toolkit::render::Renderer::new(1100, 800);
    buf.clear(theme.bg);
    crate::view::draw_active_dialog(&mut buf, &theme, &mut sankasi_toolkit::text::FontCache::new(13.0), m.active_dialog.as_ref().unwrap(), 1100, 800);
}

struct Metered(AtomicBool);
impl Network for Metered {
    fn metered(&self) -> bool { self.0.load(Ordering::SeqCst) }
}

#[test]
#[serial_test::serial] // the account registry, the conflict list and the sync worker are process-wide: every world() clears them
fn bl1933_the_account_is_a_place_its_folder_lists_from_the_server_and_states_follow_the_cache() {
    let w = world();
    w.fx.put_file("docs/note.txt", &vec![7u8; 8192], 1_700_000_000);
    // the sidebar has the account
    let sb = crate::sidebar::Sidebar::new();
    assert!(sb.places_for_test().iter().any(|(l, p)| l == "Cloud: ana@localhost" && *p == w.p.tree_dir()));
    let mut m = into_docs(&w);
    let path = select(&mut m, "note.txt");
    assert_eq!(m.entries().iter().find(|e| e.name == "note.txt").unwrap().size, 8192, "the listing shows the size from PROPFIND");
    assert!(crate::capabilities::capabilities_for(&path).offline, "the account declares offline");
    assert_eq!(crate::availability::row_label(&path), Some("\u{2601} Online only"));
    assert_eq!(std::fs::metadata(&path).unwrap().blocks(), 0, "a placeholder holds no bytes");
    // Make available offline downloads and pins
    crate::availability::make_available_offline(&path).unwrap();
    assert!(wait(|| crate::availability::row_label(&path) == Some("\u{2713} Available offline")));
    assert_eq!(std::fs::read(&path).unwrap(), vec![7u8; 8192]);
    // Free up space keeps the remote file
    crate::availability::free_up_space(&path).unwrap();
    assert_eq!(crate::availability::row_label(&path), Some("\u{2601} Online only"));
    assert_eq!(std::fs::metadata(&path).unwrap().blocks(), 0);
    assert!(w.fx.has("docs/note.txt"));
    // the context menu offers both
    m.open_context_menu(5, 5);
    let acts: Vec<_> = m.context_menu.as_ref().unwrap().items.iter().map(|i| i.action).collect();
    assert!(acts.contains(&crate::view::ContextAction::MakeAvailableOffline) && acts.contains(&crate::view::ContextAction::FreeUpSpace));
    crate::cloud::clear();
    drop(w.cache);
}

#[test]
#[serial_test::serial] // the account registry, the conflict list and the sync worker are process-wide: every world() clears them
fn bl1933_entering_a_cloud_folder_does_not_wait_for_the_server() {
    let w = world();
    w.fx.put_file("docs/slow.txt", b"hello", 1_700_000_000);
    let mut m = FileModel::new();
    m.navigate_to(w.p.tree_dir().to_str().unwrap());
    assert!(wait(|| { m.poll_cloud(); crate::cloud::pending() == 0 && w.p.tree_path("docs").exists() }));
    // the server now takes half a second to answer a listing
    w.fx.set_propfind_delay(500);
    let t = Instant::now();
    m.navigate_to(w.p.tree_path("docs").to_str().unwrap());
    assert!(t.elapsed() < Duration::from_millis(200), "entering the folder took {:?}: the window waited for the server", t.elapsed());
    assert!(crate::cloud::pending() > 0, "the listing is on its way");
    assert!(m.entries().is_empty(), "nothing to show yet");
    // when it arrives the folder reloads by itself
    assert!(wait(|| { m.poll_cloud(); m.entries().iter().any(|e| e.name == "slow.txt") }));
    crate::cloud::clear();
}

#[test]
#[serial_test::serial] // the account registry, the conflict list and the sync worker are process-wide: every world() clears them
fn bl1935_opening_a_placeholder_downloads_with_progress_and_cancel_leaves_nothing() {
    let w = world();
    let data: Vec<u8> = (0..2_000_000u32).map(|i| (i % 251) as u8).collect();
    w.fx.put_file("docs/big.bin", &data, 1_700_000_000);
    let mut m = into_docs(&w);
    let path = select(&mut m, "big.bin");
    // cancel at about half
    w.fx.set_slow(64 * 1024, 15);
    assert!(m.open_selected());
    assert!(m.cloud_busy());
    assert!(panel_title(&m).unwrap().starts_with("Downloading big.bin"));
    assert!(wait(|| { m.poll_cloud(); w.p.progress("docs/big.bin").is_some_and(|(d, t)| d * 2 >= t) }));
    paint_dialog(&m);
    assert!(controls::all().iter().any(|h| h.act == Act::CloudCancel), "the download has a Cancel");
    click(&mut m, Act::CloudCancel);
    assert!(m.active_dialog.is_none() && m.cloud_open.is_none());
    assert!(wait(|| w.p.progress("docs/big.bin").is_none()));
    std::thread::sleep(Duration::from_millis(100));
    assert!(std::fs::read_dir(w.p.root().join("partial")).unwrap().next().is_none(), "no partial file is left");
    assert_eq!(std::fs::metadata(&path).unwrap().blocks(), 0, "still a placeholder");
    // a completed open launches the file with identical bytes
    w.fx.clear_slow();
    let launches = crate::provenance::LAUNCHES.load(Ordering::Relaxed);
    assert!(m.open_selected());
    assert!(wait(|| { m.poll_cloud(); m.cloud_open.is_none() }));
    assert!(m.active_dialog.is_none());
    assert!(crate::provenance::LAUNCHES.load(Ordering::Relaxed) > launches, "the file was opened");
    assert!(std::fs::read(&path).unwrap() == data);
    crate::cloud::clear();
}

#[test]
#[serial_test::serial] // the account registry, the conflict list and the sync worker are process-wide: every world() clears them
fn bl1938_the_quota_shows_in_properties_and_the_tooltip() {
    let w = world();
    w.fx.put_file("docs/a.txt", b"hello", 1_700_000_000);
    w.fx.set_quota(5_000_000_000, 10_000_000_000);
    assert_eq!(crate::cloud::quota_text(&w.p.tree_dir()).as_deref(), Some("5 GB used of 15 GB"));
    let mut m = into_docs(&w);
    select(&mut m, "a.txt");
    m.open_properties();
    let Some(ActiveDialog::Properties(p)) = m.active_dialog.as_ref() else { panic!() };
    let rows = crate::view::properties_general_fields(p);
    assert_eq!(rows.iter().find(|r| r.0 == "CLOUD QUOTA").map(|r| r.1.as_str()), Some("5 GB used of 15 GB"));
    let sb = crate::sidebar::Sidebar::new();
    assert!(sb.tooltip_for_path(&w.p.tree_dir()).unwrap().contains("5 GB used of 15 GB"));
    // and the sync view says it too
    click(&mut m, Act::OpenCloudSync);
    let Some(ActiveDialog::Panel(panel)) = m.active_dialog.as_ref() else { panic!() };
    assert!(panel.lines.iter().any(|l| l.text.contains("5 GB used of 15 GB")));
    crate::cloud::clear();
}

#[test]
#[serial_test::serial]
fn bl1939_metered_asks_before_an_open_pause_is_remembered_and_the_queue_follows_the_connection() {
    let w = world();
    w.fx.put_file("docs/n.txt", &vec![1u8; 4000], 1_700_000_000);
    w.fx.put_file("docs/q.txt", &vec![2u8; 4000], 1_700_000_000);
    let net = Arc::new(Metered(AtomicBool::new(true)));
    crate::cloud::set_network(Some(net.clone()));
    let mut m = into_docs(&w);
    let path = select(&mut m, "n.txt");
    // an explicit open on a metered link asks first
    assert!(m.open_selected());
    assert!(wait(|| { m.poll_cloud(); m.cloud_open.as_ref().is_some_and(|c| c.asking) }));
    assert_eq!(panel_title(&m).as_deref(), Some("Download n.txt?"));
    paint_dialog(&m);
    assert!(controls::all().iter().any(|h| h.act == Act::CloudConfirmMetered));
    assert_eq!(w.p.state("docs/n.txt"), sankasi_files_cloud::Availability::OnlineOnly, "nothing was downloaded");
    click(&mut m, Act::CloudConfirmMetered);
    assert!(wait(|| { m.poll_cloud(); m.cloud_open.is_none() }));
    assert_eq!(std::fs::read(&path).unwrap().len(), 4000);
    // a background pin waits on the metered link, and runs when it is not
    let q = w.p.tree_path("docs/q.txt");
    crate::availability::make_available_offline(&q).unwrap();
    std::thread::sleep(Duration::from_millis(150));
    assert_eq!(w.p.state("docs/q.txt"), sankasi_files_cloud::Availability::Syncing, "queued, not downloaded");
    net.0.store(false, Ordering::SeqCst);
    crate::cloud::sync_pass();
    assert_eq!(w.p.state("docs/q.txt"), sankasi_files_cloud::Availability::AvailableOffline, "an unmetered link resumes the queue");
    // Pause sync stops transfers and survives a restart
    click(&mut m, Act::CloudPause("ana@localhost".into()));
    assert!(w.p.paused());
    let Some(ActiveDialog::Panel(panel)) = m.active_dialog.as_ref() else { panic!() };
    assert!(panel.lines.iter().any(|l| l.text.contains("Sync is paused")) && panel.footer.iter().any(|f| f.0 == "Resume sync"));
    let again = CloudProvider::new(w.p.account.clone(), &w.fx.password, w.p.root().to_path_buf());
    assert!(again.paused(), "paused across a restart");
    crate::cloud::set_network(None);
    crate::cloud::clear();
}

#[test]
#[serial_test::serial] // the account registry, the conflict list and the sync worker are process-wide: every world() clears them
fn bl1936_a_conflict_opens_keep_both_and_nothing_is_lost() {
    let w = world();
    w.fx.put_file("docs/plan.txt", b"v1", 1_700_000_000);
    let mut m = into_docs(&w);
    let path = select(&mut m, "plan.txt");
    crate::availability::make_available_offline(&path).unwrap();
    assert!(wait(|| crate::availability::row_label(&path) == Some("\u{2713} Available offline")));
    std::fs::write(&path, b"my local plan").unwrap();
    w.fx.put_file("docs/plan.txt", b"their remote plan", 1_700_000_100);
    crate::cloud::sync_pass();
    assert!(m.poll_cloud(), "the conflict is noticed");
    assert_eq!(panel_title(&m).as_deref(), Some("Sync conflict"));
    paint_dialog(&m);
    assert!(controls::all().iter().any(|h| matches!(&h.act, Act::CloudKeepBoth(id, rel) if id == "ana@localhost" && rel == "docs/plan.txt")));
    assert_eq!(std::fs::read(&path).unwrap(), b"my local plan", "nothing is overwritten while the question is open");
    click(&mut m, Act::CloudKeepBoth("ana@localhost".into(), "docs/plan.txt".into()));
    assert_eq!(std::fs::read(&path).unwrap(), b"their remote plan");
    assert_eq!(std::fs::read(w.p.tree_path("docs/plan (conflicted copy).txt")).unwrap(), b"my local plan");
    assert!(w.fx.has("docs/plan (conflicted copy).txt") && w.fx.has("docs/plan.txt"));
    assert!(w.p.history().iter().any(|h| h.kind == "conflict"));
    crate::cloud::clear();
}
