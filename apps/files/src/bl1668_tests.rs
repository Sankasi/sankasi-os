//! BL1668: find large files, through the index planner and through the real dialog.
use crate::batch2_harness::*;
use crate::controls::Act;
use crate::dialogs::ActiveDialog;
use crate::large::*;
use sankasi_files_index::scan::{scan_volume, ScanConfig, Volume};
use sankasi_files_index::store::Store;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

const MB: u64 = 1024 * 1024;

fn sparse(p: &Path, size: u64, mtime_secs: u64) {
    fs::create_dir_all(p.parent().unwrap()).unwrap();
    let f = fs::File::create(p).unwrap();
    f.set_len(size).unwrap();
    f.set_times(fs::FileTimes::new().set_modified(SystemTime::UNIX_EPOCH + Duration::from_secs(mtime_secs))).unwrap();
}

/// 5 MB, 50 MB, 200 MB, 700 MB, 2 GB (sparse), plus small files, in nested folders and an excluded one.
fn fixture() -> (tempfile::TempDir, PathBuf) {
    let t = tempfile::tempdir().unwrap();
    let r = t.path().to_path_buf();
    sparse(&r.join("docs/small.bin"), 5 * MB, 1_700_000_000);
    sparse(&r.join("docs/medium.bin"), 50 * MB, 1_710_000_000);
    sparse(&r.join("video/clip.bin"), 200 * MB, 1_720_000_000);
    sparse(&r.join("video/deep/movie.bin"), 700 * MB, 1_730_000_000);
    sparse(&r.join("huge.bin"), 2048 * MB, 1_740_000_000);
    sparse(&r.join("cache/junk.bin"), 900 * MB, 1_750_000_000);
    let other = r.join("elsewhere");
    fs::create_dir(&other).unwrap();
    (t, r)
}

fn names(v: &[LargeFile]) -> Vec<String> {
    v.iter().map(|f| f.path.file_name().unwrap().to_string_lossy().to_string()).collect()
}

#[test]
fn the_planner_filters_by_threshold_scope_and_orders_by_size_and_leaves_out_excluded_folders() {
    let (_t, r) = fixture();
    let store = Store::open_memory().unwrap();
    let cfg = ScanConfig { index_content: false, exclude_paths: vec![r.join("cache")], ..ScanConfig::default() };
    scan_volume(&store, &Volume::local(&r), &cfg).unwrap();
    let q = |threshold, scope: Scope| LargeQuery { threshold, scope, excluded: vec![r.join("cache")] };

    // threshold: 100 MB and up, largest first; the 900 MB file in the excluded folder is absent
    let big = q(100 * MB, Scope::Volume(r.clone())).run_index(&store);
    assert_eq!(names(&big), ["huge.bin", "movie.bin", "clip.bin"]);
    assert!(big.windows(2).all(|w| w[0].size >= w[1].size));
    assert!(big.iter().all(|f| f.size >= 100 * MB));
    assert!(!names(&big).contains(&"junk.bin".to_string()), "excluded folder is absent");
    // a lower threshold adds more
    assert_eq!(names(&q(40 * MB, Scope::Volume(r.clone())).run_index(&store)), ["huge.bin", "movie.bin", "clip.bin", "medium.bin"]);
    // scope restriction
    assert_eq!(names(&q(1 * MB, Scope::ThisFolder(r.join("video"))).run_index(&store)), ["movie.bin", "clip.bin"]);
    assert_eq!(names(&q(1 * MB, Scope::ThisFolder(r.join("elsewhere"))).run_index(&store)), Vec::<String>::new());
    // even without the index having dropped it, the query-level exclusion removes it
    let store2 = Store::open_memory().unwrap();
    scan_volume(&store2, &Volume::local(&r), &ScanConfig { index_content: false, ..ScanConfig::default() }).unwrap();
    assert!(names(&q(100 * MB, Scope::Volume(r.clone())).run_index(&store2)).iter().all(|n| n != "junk.bin"));
    assert!(names(&LargeQuery { threshold: 100 * MB, scope: Scope::Volume(r.clone()), excluded: vec![] }.run_index(&store2)).contains(&"junk.bin".to_string()));
    // it is the BL1601 planner's own query type
    let sq = q(100 * MB, Scope::Volume(r.clone())).to_search_query();
    assert_eq!(sq.filters.min_size, Some(100 * MB));
    assert_eq!(sq.scope, vec![r.clone()]);
}

#[test]
fn the_walker_fallback_agrees_and_results_sort_by_size_age_and_path() {
    let (_t, r) = fixture();
    let mut v = LargeQuery { threshold: 100 * MB, scope: Scope::Volume(r.clone()), excluded: vec![r.join("cache")] }.run_walk();
    assert_eq!(names(&v), ["huge.bin", "movie.bin", "clip.bin"]);
    sort(&mut v, SortKey::Age);
    assert_eq!(names(&v), ["clip.bin", "movie.bin", "huge.bin"], "oldest first");
    sort(&mut v, SortKey::Path);
    let paths: Vec<_> = v.iter().map(|f| f.path.clone()).collect();
    let mut sorted = paths.clone();
    sorted.sort();
    assert_eq!(paths, sorted, "path order");
}

#[test]
fn ages_read_in_plain_units() {
    let now = SystemTime::UNIX_EPOCH + Duration::from_secs(100_000_000);
    let ago = |s| now - Duration::from_secs(s);
    assert_eq!(age_text(ago(120), now), "2 min");
    assert_eq!(age_text(ago(7200), now), "2 h");
    assert_eq!(age_text(ago(3 * 86400), now), "3 d");
    assert_eq!(age_text(ago(90 * 86400), now), "3 mo");
    assert_eq!(age_text(ago(800 * 86400), now), "2 y");
}

#[test]
fn ctrl_alt_l_opens_the_preset_and_its_chips_and_headers_work() {
    let (_t, r) = fixture();
    let mut w = Win::new(&r);
    w.model.large_use_index = false; // another test may have installed the process-wide index: this one walks the folders
    w.key(CTRL_ALT_L, true, true, false);
    let Some(ActiveDialog::Large(v)) = &w.model.active_dialog else { panic!("large files dialog expected") };
    assert_eq!(names(&v.results), ["huge.bin", "junk.bin", "movie.bin", "clip.bin"], "default 100 MB, this folder (no exclusions set in this process)");
    // the threshold chip steps 100 MB -> 1 GB
    assert!(w.click(&Act::LargeThreshold));
    let Some(ActiveDialog::Large(v)) = &w.model.active_dialog else { panic!() };
    assert_eq!(v.query.threshold, 1024 * MB);
    assert_eq!(names(&v.results), ["huge.bin"]);
    assert!(w.click(&Act::LargeThreshold)); // wraps to 10 MB
    assert!(w.click(&Act::LargeSort(2)));
    let Some(ActiveDialog::Large(v)) = &w.model.active_dialog else { panic!() };
    assert_eq!(v.sort, SortKey::Path);
    let paths: Vec<_> = v.results.iter().map(|f| f.path.clone()).collect();
    let mut sorted = paths.clone();
    sorted.sort();
    assert_eq!(paths, sorted);
    // sort by age
    assert!(w.click(&Act::LargeSort(1)));
    let Some(ActiveDialog::Large(v)) = &w.model.active_dialog else { panic!() };
    assert!(v.results.windows(2).all(|p| p[0].modified <= p[1].modified));
    // a row opens the file in its folder
    assert!(w.registered(&Act::LargeRow(0)));
    let first = match &w.model.active_dialog { Some(ActiveDialog::Large(v)) => v.results[0].path.clone(), _ => panic!() };
    assert!(w.click(&Act::LargeRow(0)));
    assert!(w.model.active_dialog.is_none());
    assert_eq!(w.model.current_path_str(), first.parent().unwrap().to_str().unwrap());
    assert_eq!(w.model.selected_entry().unwrap().path, first);
}
