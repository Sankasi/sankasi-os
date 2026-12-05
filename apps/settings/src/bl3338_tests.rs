//! BL3338: the Storage pane's breakdown, cache cleanup and large files, on a real directory tree.
use super::*;
use std::fs;
use std::io::Write;

fn file(p: &Path, bytes: usize) {
    fs::create_dir_all(p.parent().unwrap()).unwrap();
    fs::File::create(p).unwrap().write_all(&vec![7u8; bytes]).unwrap();
}
/// A big file without the disk: its length is what the scan reads.
fn big(p: &Path, bytes: u64) {
    fs::create_dir_all(p.parent().unwrap()).unwrap();
    fs::File::create(p).unwrap().set_len(bytes).unwrap();
}

fn tree() -> (tempfile::TempDir, Layout) {
    let d = tempfile::tempdir().unwrap();
    let h = d.path().join("home/alice");
    file(&h.join("Documents/a.txt"), 1000);
    file(&h.join("Downloads/b.pdf"), 500);
    file(&h.join("Pictures/p.jpg"), 2000);
    file(&h.join(".cache/app/x.bin"), 3000);
    file(&h.join(".cache/y.bin"), 4000);
    file(&h.join(".local/share/flatpak/z.bin"), 600);
    file(&h.join("notes-elsewhere.txt"), 700);
    let l = Layout::for_home(&h, None);
    (d, l)
}

#[test]
fn bl3338_the_breakdown_has_the_five_categories_with_their_sizes() {
    let (_d, l) = tree();
    let b = breakdown(&l);
    assert_eq!(b.size(Category::Apps), 600);
    assert_eq!(b.size(Category::Documents), 1500);
    assert_eq!(b.size(Category::Media), 2000);
    assert_eq!(b.size(Category::Cache), 7000);
    assert_eq!(b.size(Category::Other), 700, "Other is what the home holds beyond the rest");
    assert_eq!(b.total(), 600 + 1500 + 2000 + 7000 + 700);
    assert_eq!(Category::ALL.map(|c| c.label()), ["Apps", "Documents", "Media", "Cache", "Other"]);
}

#[test]
fn bl3338_the_cache_follows_xdg_cache_home() {
    let (d, mut l) = tree();
    let elsewhere = d.path().join("xdg-cache");
    file(&elsewhere.join("c.bin"), 900);
    l.cache = elsewhere;
    let b = breakdown(&l);
    assert_eq!(b.size(Category::Cache), 900);
    assert_eq!(b.size(Category::Other), 700 + 7000, "the old ~/.cache is then part of Other");
}

#[test]
fn bl3338_the_large_list_is_the_ten_biggest_files_over_100_mb_and_follows_no_link() {
    let (d, l) = tree();
    for i in 0..12u64 {
        big(&l.home.join(format!("Videos/v{i:02}.mkv")), LARGE_MIN + i * 1024);
    }
    big(&l.home.join("Videos/small.mkv"), LARGE_MIN - 1);
    let outside = d.path().join("outside");
    big(&outside.join("huge.iso"), LARGE_MIN * 5);
    std::os::unix::fs::symlink(&outside, l.home.join("linked")).unwrap();
    let v = large_files(&l.home, LARGE_MIN, LARGE_LIMIT);
    assert_eq!(v.len(), 10);
    assert_eq!(v[0].size, LARGE_MIN + 11 * 1024, "largest first");
    assert!(v.windows(2).all(|w| w[0].size >= w[1].size));
    assert!(v.iter().all(|f| f.size >= LARGE_MIN && f.path.starts_with(&l.home)), "no small file, nothing behind the link");
}

#[test]
fn bl3338_cleaning_the_cache_empties_it_keeps_the_folder_and_reports_what_it_freed() {
    let (d, l) = tree();
    let outside = d.path().join("outside");
    file(&outside.join("keep.txt"), 50);
    std::os::unix::fs::symlink(&outside, l.cache.join("link")).unwrap();
    let r = clean_cache(&l).unwrap();
    assert_eq!(r.freed, 7000);
    assert_eq!(r.removed, 3, "two files, one folder and the link are three entries... of the cache's top level");
    assert_eq!(r.failed, 0);
    assert!(l.cache.is_dir(), "the cache folder itself stays");
    assert_eq!(dir_size(&l.cache), 0);
    assert!(outside.join("keep.txt").exists(), "a link in the cache is removed, never followed");
    assert!(l.home.join("Documents/a.txt").exists(), "nothing outside the cache is touched");
}

#[test]
fn bl3338_the_cleanup_refuses_the_home_the_root_and_a_link() {
    let (d, mut l) = tree();
    let home = l.home.clone();
    l.cache = home.clone();
    assert!(clean_cache(&l).is_err(), "never the home");
    l.cache = PathBuf::from("/");
    assert!(clean_cache(&l).is_err(), "never the root");
    let target = d.path().join("realcache");
    file(&target.join("f"), 10);
    let link = home.join("linkcache");
    std::os::unix::fs::symlink(&target, &link).unwrap();
    l.cache = link;
    assert!(clean_cache(&l).is_err(), "never a link");
    assert!(target.join("f").exists());
}

#[test]
fn bl3338_a_deletion_stays_inside_the_home_and_takes_regular_files_only() {
    let (d, l) = tree();
    let f = l.home.join("Videos/film.mkv");
    big(&f, LARGE_MIN);
    let out = d.path().join("elsewhere.bin");
    file(&out, 10);
    assert!(delete_large(&l, &out).is_err(), "outside the home");
    assert!(delete_large(&l, &l.home.join("Videos/../../elsewhere.bin")).is_err(), "no .. out of the home");
    assert!(delete_large(&l, &l.home.join("Documents")).is_err(), "not a folder");
    let link = l.home.join("film-link");
    std::os::unix::fs::symlink(&f, &link).unwrap();
    assert!(delete_large(&l, &link).is_err(), "not a link");
    assert_eq!(delete_large(&l, &f).unwrap(), LARGE_MIN);
    assert!(!f.exists());
}

fn wait_scan() -> Scan {
    for _ in 0..400 {
        ensure_started();
        if let Some(s) = snapshot() {
            return s;
        }
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    panic!("the scan did not finish");
}

#[test]
fn bl3338_the_pane_flow_asks_before_cleaning_and_before_deleting_and_rescans() {
    let (_d, l) = tree();
    big(&l.home.join("Videos/film.mkv"), LARGE_MIN + 5);
    big(&l.home.join("Videos/film2.mkv"), LARGE_MIN + 1);
    use_layout(Some(l.clone()));
    let first = wait_scan();
    assert_eq!(first.breakdown.size(Category::Cache), 7000);
    assert_eq!(first.large.len(), 2);

    // Clean Cache: a question first, nothing removed until it is answered
    request_clean().unwrap();
    assert_eq!(confirm_state(), Confirm::Clean(7000));
    assert_eq!(dir_size(&l.cache), 7000, "asking removes nothing");
    cancel();
    assert_eq!(confirm_state(), Confirm::None);
    assert_eq!(dir_size(&l.cache), 7000);
    request_clean().unwrap();
    let said = confirm().unwrap();
    assert!(said.contains("7000"), "{said}");
    assert_eq!(dir_size(&l.cache), 0);
    let after = wait_scan();
    assert_eq!(after.breakdown.size(Category::Cache), 0, "the cache size is reduced after the rescan");

    // delete the largest file of the list
    assert_eq!(after.large[0].size, LARGE_MIN + 5);
    request_delete(0).unwrap();
    assert!(l.home.join("Videos/film.mkv").exists(), "asking deletes nothing");
    confirm().unwrap();
    assert!(!l.home.join("Videos/film.mkv").exists());
    let list = wait_scan().large;
    assert_eq!(list.len(), 1, "the list updates");
    assert_eq!(list[0].size, LARGE_MIN + 1);
    assert!(request_delete(5).is_err(), "a row that is not in the list");
    assert_eq!(confirm(), Err("Nothing to confirm".to_string()));
    use_layout(None);
}
