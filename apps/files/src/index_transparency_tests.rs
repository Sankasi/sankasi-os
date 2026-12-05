//! BL1603 through the live window: the search strip states what is indexed (and what is not), the pause
//! button stops index writes, the exclude button removes a folder's rows, and the battery policy pauses.
use crate::controls::{self, Act};
use crate::index_service::{self, IndexService};
use crate::index_status::{coverage_line, IndexStatus, Run, VolumeCoverage};
use crate::model::FileModel;
use crate::search_chips::{self, Target};
use crate::sidebar::Sidebar;
use crate::toolbar::Toolbar;
use crate::view::ContentView;
use sankasi_files_index::query::SearchQuery;
use sankasi_toolkit::icons::IconCache;
use sankasi_toolkit::render::Renderer;
use sankasi_toolkit::text::FontCache;
use sankasi_ui::theme::Theme;
use serial_test::serial;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

const W: u32 = 1100;
const H: u32 = 720;

fn wait_for(what: &str, secs: u64, mut f: impl FnMut() -> bool) {
    let t = Instant::now();
    while !f() {
        assert!(t.elapsed() < Duration::from_secs(secs), "timed out waiting for {what}");
        std::thread::sleep(Duration::from_millis(25));
    }
}

fn hits_for(svc: &IndexService, kw: &str) -> Vec<String> {
    let mut q = SearchQuery::new(kw);
    q.limit = 1000;
    svc.search(&q).map(|p| p.hits.into_iter().map(|h| h.path.to_string_lossy().into_owned()).collect()).unwrap_or_default()
}

#[test]
fn the_coverage_line_states_indexed_and_not_indexed_locations_and_renders() {
    let st = IndexStatus {
        run: Run::Active,
        volumes: vec![
            VolumeCoverage { label: "Home".into(), root: "/home/u".into(), indexed: true, items: 3 },
            VolumeCoverage { label: "SFTP /mnt/box".into(), root: "/mnt/box".into(), indexed: false, items: 0 },
        ],
        db_bytes: 12 * 1024,
        exclusions: vec![PathBuf::from("/home/u/Private")],
    };
    let line = coverage_line(&st);
    assert!(line.contains("Home: indexed, 3 items"), "{line}");
    assert!(line.contains("SFTP /mnt/box: not indexed"), "{line}");
    assert!(line.contains("12 KB used") && line.contains("1 folder excluded"), "{line}");
    assert!(line.contains("Full text indexing: available for supported locations"), "{line}");
    assert!(!line.to_lowercase().contains("all cloud"), "never claims to index all cloud data");
    assert!(coverage_line(&IndexStatus { run: Run::PausedByPolicy("low battery".into()), ..st.clone() }).contains("Indexing paused (low battery)"));

    for theme in [Theme::dark(), Theme::light()] {
        let mut buf = Renderer::new(900, search_chips::STRIP_H as u32);
        let mut font = FontCache::new(13.);
        let hits = search_chips::draw(&mut buf, &theme, &mut font, 0, 0, 900, &[], "3 matching files", &line, false);
        assert!(hits.iter().any(|h| h.target == Target::Pause && h.w >= 28 && h.h >= 28));
        assert!(hits.iter().any(|h| h.target == Target::Exclude));
        let surface = theme.token("surface").unwrap_or(theme.bg);
        let bg = sankasi_toolkit::render::rgb_to_u32(surface);
        let (w, _) = buf.size_px();
        let y0 = (search_chips::ROW_H + search_chips::COUNT_H) as usize;
        let inked = (y0..y0 + search_chips::COVERAGE_H as usize).flat_map(|y| (16..400usize).map(move |x| (x, y))).filter(|&(x, y)| buf.pixels()[y * w as usize + x] != bg).count();
        assert!(inked > 100, "the coverage text is painted ({inked} px)");
    }
}

struct Win {
    model: FileModel,
    sidebar: Sidebar,
    toolbar: Toolbar,
    content: ContentView,
    buf: Renderer,
    theme: Theme,
    font: FontCache,
    icons: IconCache,
}

impl Win {
    fn new(dir: &Path) -> Win {
        let mut model = FileModel::new();
        model.navigate_to(dir.to_str().unwrap());
        let mut toolbar = Toolbar::new();
        toolbar.search_active = true;
        model.chips_open = true;
        Win { model, sidebar: Sidebar::new(), toolbar, content: ContentView::new(), buf: Renderer::new(W, H), theme: Theme::dark(), font: FontCache::new(13.0), icons: IconCache::new() }
    }
    fn draw(&mut self) {
        crate::draw_frame(&mut self.buf, &self.theme, &mut self.font, &mut self.icons, &self.model, &self.sidebar, &self.toolbar, &self.content);
    }
    fn click(&mut self, act: &Act) {
        self.draw();
        let (x, y) = controls::centre_of(act).unwrap_or_else(|| panic!("{act:?} is not drawn"));
        crate::dispatch_click(&mut self.model, &mut self.sidebar, &mut self.toolbar, &mut self.content, x, y, (W, H), false);
    }
}

#[test]
#[serial]
fn pause_stops_index_writes_within_a_second_and_exclude_removes_rows() {
    let t = tempfile::tempdir().unwrap();
    let r = t.path().join("home");
    fs::create_dir_all(r.join("docs")).unwrap();
    fs::create_dir_all(r.join("private")).unwrap();
    fs::write(r.join("docs/invoice_docs.txt"), "x").unwrap();
    fs::write(r.join("private/invoice_private.txt"), "x").unwrap();
    let dbdir = tempfile::tempdir().unwrap();
    let sys = tempfile::tempdir().unwrap(); // no battery, no thermal zones
    let svc = IndexService::start_with(dbdir.path().join("i.sqlite3"), vec![r.clone()], sys.path().to_path_buf());
    wait_for("the first scan", 20, || svc.ready());
    svc.set_remote_mounts_text(Some("me@box:/ /mnt/box fuse.sshfs rw 0 0\n".into()));
    index_service::install(svc.clone());

    let mut w = Win::new(&r);
    w.model.search_live("invoice");
    w.model.settle_search();
    assert_eq!(w.model.entries().len(), 2);
    w.draw();
    let line = coverage_line(&svc.status());
    assert!(line.contains("/home: indexed") && line.contains("SFTP /mnt/box: not indexed"), "{line}");

    // Pause through the button: no index writes for the next second, however much changes on disk.
    w.click(&Act::IndexPauseToggle);
    assert!(svc.user_paused());
    std::thread::sleep(Duration::from_millis(1000));
    let frozen = svc.writes();
    for i in 0..20 {
        fs::write(r.join(format!("docs/invoice_new_{i}.txt")), "x").unwrap();
    }
    std::thread::sleep(Duration::from_millis(1500));
    assert_eq!(svc.writes(), frozen, "no writes while paused");
    assert!(hits_for(&svc, "invoice_new_3").is_empty());
    w.draw();
    assert!(controls::centre_of(&Act::IndexPauseToggle).is_some(), "the button now reads Resume and still works");

    // Resume: the watcher catches up.
    w.click(&Act::IndexPauseToggle);
    assert!(!svc.user_paused());
    wait_for("catch-up after resume", 10, || !hits_for(&svc, "invoice_new_3").is_empty());

    // Exclude the open folder: its rows leave the store and the results re-run without them.
    w.model.navigate_to(r.join("private").to_str().unwrap());
    w.model.search_live("invoice");
    w.model.settle_search();
    w.click(&Act::IndexExcludeFolder);
    wait_for("exclusion", 10, || hits_for(&svc, "invoice_private").is_empty());
    assert!(!hits_for(&svc, "invoice_docs").is_empty(), "other folders stay indexed");
    fs::write(r.join("private/invoice_private_again.txt"), "x").unwrap();
    std::thread::sleep(Duration::from_millis(800));
    assert!(hits_for(&svc, "invoice_private").is_empty(), "new files in an excluded folder are not indexed");
    assert!(svc.status().exclusions.iter().any(|p| p.ends_with("private")));
    assert!(coverage_line(&svc.status()).contains("1 folder excluded"));
    index_service::uninstall();
}

#[test]
#[serial]
fn low_battery_policy_pauses_indexing_before_the_first_scan() {
    let t = tempfile::tempdir().unwrap();
    let r = t.path().join("home");
    fs::create_dir_all(&r).unwrap();
    fs::write(r.join("a.txt"), "x").unwrap();
    let sys = tempfile::tempdir().unwrap();
    let bat = sys.path().join("power_supply/BAT0");
    fs::create_dir_all(&bat).unwrap();
    fs::write(bat.join("type"), "Battery\n").unwrap();
    fs::write(bat.join("status"), "Discharging\n").unwrap();
    fs::write(bat.join("capacity"), "9\n").unwrap();
    let dbdir = tempfile::tempdir().unwrap();
    let svc = IndexService::start_with(dbdir.path().join("i.sqlite3"), vec![r], sys.path().to_path_buf());
    std::thread::sleep(Duration::from_millis(700));
    assert!(!svc.ready(), "no scan on a low battery");
    assert_eq!(svc.writes(), 0);
    assert!(coverage_line(&svc.status()).starts_with("Indexing\u{2026}"), "{}", coverage_line(&svc.status()));
    svc.stop();
}
