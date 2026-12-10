#![allow(deprecated)] // filetime::set_file_mtime: std::fs::set_times is still unstable (rust #147455)
//! BL1599-BL1602 through the real search entry point: type a query, get ranked indexed results with their
//! real paths and the filter chips, then click a chip's remove button and watch the results re-run.
use crate::controls::{self, Act};
use crate::index_service::{self, IndexService};
use crate::model::FileModel;
use crate::sidebar::Sidebar;
use crate::toolbar::Toolbar;
use crate::view::ContentView;
use sankasi_toolkit::icons::IconCache;
use sankasi_toolkit::render::Renderer;
use sankasi_toolkit::text::FontCache;
use sankasi_ui::theme::Theme;
use serial_test::serial;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant, SystemTime};

const W: u32 = 1100;
const H: u32 = 720;

fn put(p: &Path, body: &str, age_days: u64) {
    fs::create_dir_all(p.parent().unwrap()).unwrap();
    fs::write(p, body).unwrap();
    let t = SystemTime::now() - Duration::from_secs(age_days * 86_400);
    filetime::set_file_mtime(p, filetime::FileTime::from_system_time(t)).unwrap();
}

#[test]
#[serial]
fn typing_a_query_ranks_indexed_results_and_removing_a_chip_reruns_it() {
    let t = tempfile::tempdir().unwrap();
    let r = t.path();
    put(&r.join("docs/invoice_a.pdf"), "terms", 3);
    put(&r.join("docs/invoice_b.pdf"), "terms", 5);
    put(&r.join("docs/invoice_old.pdf"), "terms", 200);
    put(&r.join("docs/report.pdf"), "see the invoice attached", 4);
    put(&r.join("docs/invoice_notes.txt"), "text", 3);

    let dbdir = tempfile::tempdir().unwrap();
    let svc = IndexService::start_with(dbdir.path().join("index.sqlite3"), vec![r.to_path_buf()], PathBuf::from("/nonexistent-sys"));
    let started = Instant::now();
    while !svc.ready() {
        assert!(started.elapsed() < Duration::from_secs(20), "index never became ready");
        std::thread::sleep(Duration::from_millis(20));
    }
    index_service::install(svc);

    let mut model = FileModel::new();
    model.navigate_to(r.to_str().unwrap());
    let (mut sidebar, mut toolbar, mut content) = (Sidebar::new(), Toolbar::new(), ContentView::new());
    toolbar.search_active = true;
    model.chips_open = true;
    let (mut buf, theme, mut font, mut icons) = (Renderer::new(W, H), Theme::dark(), FontCache::new(13.0), IconCache::new());

    // The event loop calls exactly this for every typed character.
    model.search_live("invoice pdf from last 90 days");
    model.settle_search();

    let names: Vec<String> = model.entries().iter().map(|e| e.name.clone()).collect();
    assert_eq!(names.len(), 3, "recent PDFs only: {names:?}");
    assert_eq!(names[2], "report.pdf", "content-only hit ranks after the filename hits: {names:?}");
    assert!(names[..2].contains(&"invoice_a.pdf".to_string()) && names[..2].contains(&"invoice_b.pdf".to_string()));
    assert!(model.entries().iter().all(|e| e.path.starts_with(r)), "results carry their real paths");
    let s = model.index_search.as_ref().expect("index search state");
    let chips: Vec<String> = s.chips().iter().map(|c| c.text()).collect();
    assert_eq!(chips, ["Type: PDF", "Modified: 90d", "Location: All"]);
    assert_eq!(s.count_line(), "3 matching files");

    // The chips are drawn under the field with a remove button each (Location: All has none).
    crate::draw_frame(&mut buf, &theme, &mut font, &mut icons, &model, &sidebar, &toolbar, &content);
    assert!(controls::centre_of(&Act::SearchChipRemove(0)).is_some() && controls::centre_of(&Act::SearchChipRemove(1)).is_some());
    assert!(controls::centre_of(&Act::SearchChipRemove(2)).is_none(), "Location: All is not removable");
    assert_eq!(model.status_text(), "3 matching files");

    // Click Modified: 90d's remove button through the same dispatch the window uses.
    let (x, y) = controls::centre_of(&Act::SearchChipRemove(1)).unwrap();
    crate::dispatch_click(&mut model, &mut sidebar, &mut toolbar, &mut content, x, y, (W, H), false);
    model.settle_search();
    let names: Vec<String> = model.entries().iter().map(|e| e.name.clone()).collect();
    assert_eq!(names.len(), 4, "the old invoice joins once the date limit is gone: {names:?}");
    assert!(names.contains(&"invoice_old.pdf".to_string()));
    let chips: Vec<String> = model.index_search.as_ref().unwrap().chips().iter().map(|c| c.text()).collect();
    assert_eq!(chips, ["Type: PDF", "Location: All"]);
    assert_eq!(model.search_query_text(), "invoice type:pdf", "the search field text follows the chips");
    assert_eq!(model.status_text(), "4 matching files");

    // Removing Type: PDF re-runs again and now includes the text file.
    crate::draw_frame(&mut buf, &theme, &mut font, &mut icons, &model, &sidebar, &toolbar, &content);
    let (x, y) = controls::centre_of(&Act::SearchChipRemove(0)).unwrap();
    crate::dispatch_click(&mut model, &mut sidebar, &mut toolbar, &mut content, x, y, (W, H), false);
    model.settle_search();
    assert_eq!(model.entries().len(), 5);

    // Selecting a hit shows its real source path in the status bar.
    model.select_index(0);
    assert!(model.status_text().contains(r.to_str().unwrap()), "{}", model.status_text());

    index_service::uninstall();
}
