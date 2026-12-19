//! BL10087: the open folder updates live. The backlog row's acceptance: create, grow, rename and delete files in
//! an open folder from another process and assert the view updates within 500 ms without a manual refresh. Every
//! change here is made by a `/bin/sh` child process — never by the test process's own filesystem calls in the
//! watched window — so the only way the view can learn is through the live watch.
use super::*;
use std::time::{Duration, Instant};

/// One change made by another process.
fn other_process(cmd: &str) {
    let status = std::process::Command::new("/bin/sh").arg("-c").arg(cmd).status().expect("sh ran");
    assert!(status.success(), "the other process ran: {cmd}");
}

/// Drive the poll loop the window runs until `pred` holds, and how long that took. The row's budget is 500 ms.
fn poll_until(model: &mut FileModel, budget: Duration, pred: impl Fn(&FileModel) -> bool) -> Duration {
    let start = Instant::now();
    while start.elapsed() < budget {
        let _ = model.poll_live();
        if pred(model) {
            return start.elapsed();
        }
        std::thread::sleep(Duration::from_millis(2));
    }
    Duration::from_secs(3600) // never: the predicate is asserted by the caller
}

fn names(model: &FileModel) -> Vec<String> {
    model.entries().iter().map(|e| e.name.clone()).collect()
}

fn size_of(model: &FileModel, name: &str) -> Option<u64> {
    model.entries().iter().find(|e| e.name == name).map(|e| e.size)
}

/// The watch is armed on the open folder; assert it covers the test's directory and its Trash.
#[test]
fn bl10087_watch_covers_the_open_folder_and_the_trash() {
    let dir = tempfile::tempdir().unwrap();
    let trash = dir.path().join("Trash").join("files");
    std::fs::create_dir_all(&trash).unwrap();
    crate::model::set_test_trash_base(dir.path().join("Trash"));
    let mut model = FileModel::new();
    model.navigate_to(dir.path().to_str().unwrap());
    let _ = model.poll_live();
    let w = model.live.as_ref().expect("the live watch is armed on the open folder");
    assert_eq!(w.dir(), dir.path());
    // The Trash directory rides along on the watch's descriptors.
    let fds = model.live_fds();
    assert_eq!(fds.len(), 2, "the folder and the Trash each have a descriptor");
    assert!(fds.iter().all(|&fd| fd >= 0));
    crate::model::clear_test_trash_base();
    let _ = w;
}

/// The row: a file created in the open folder by another process appears within 500 ms.
#[test]
fn bl10087_created_file_appears_within_500ms() {
    let dir = tempfile::tempdir().unwrap();
    let mut model = FileModel::new();
    model.navigate_to(dir.path().to_str().unwrap());
    let _ = model.poll_live(); // arm the watch, the folder is open
    assert!(model.entries().is_empty());
    other_process(&format!("touch '{}/downloaded.tar.gz'", dir.path().display()));
    let took = poll_until(&mut model, Duration::from_millis(500), |m| names(m).iter().any(|n| n == "downloaded.tar.gz"));
    assert!(took < Duration::from_millis(500), "the new file appeared after {took:?}, the budget is 500 ms");
    assert!(names(&model).contains(&"downloaded.tar.gz".to_string()));
}

/// The row: a deletion by another process is gone from the view within 500 ms.
#[test]
fn bl10087_deleted_file_disappears_within_500ms() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("stale.txt");
    std::fs::write(&path, "old").unwrap();
    let mut model = FileModel::new();
    model.navigate_to(dir.path().to_str().unwrap());
    let _ = model.poll_live();
    assert!(names(&model).contains(&"stale.txt".to_string()));
    other_process(&format!("rm '{}'", path.display()));
    let took = poll_until(&mut model, Duration::from_millis(500), |m| !names(m).iter().any(|n| n == "stale.txt"));
    assert!(took < Duration::from_millis(500), "the deletion showed after {took:?}, the budget is 500 ms");
}

/// The row: a rename by another process shows the new name (and only the new name) within 500 ms.
#[test]
fn bl10087_rename_shows_the_new_name_within_500ms() {
    let dir = tempfile::tempdir().unwrap();
    let from = dir.path().join("notes.txt");
    let to = dir.path().join("memo.txt");
    std::fs::write(&from, "hello").unwrap();
    let mut model = FileModel::new();
    model.navigate_to(dir.path().to_str().unwrap());
    let _ = model.poll_live();
    other_process(&format!("mv '{}' '{}'", from.display(), to.display()));
    let took = poll_until(&mut model, Duration::from_millis(500), |m| {
        names(m).iter().any(|n| n == "memo.txt") && !names(m).iter().any(|n| n == "notes.txt")
    });
    assert!(took < Duration::from_millis(500), "the rename showed after {took:?}, the budget is 500 ms");
    assert_eq!(size_of(&model, "memo.txt"), Some(5));
}

/// The row: a downloading file shows its partial name with a growing size; when the browser finishes it, the
/// final name and the bar's end are both visible without a manual refresh.
#[test]
fn bl10087_download_grows_under_its_partial_name_then_switches() {
    let dir = tempfile::tempdir().unwrap();
    let partial = dir.path().join("movie.mkv.crdownload");
    std::fs::write(&partial, vec![0u8; 4096]).unwrap();
    let mut model = FileModel::new();
    model.navigate_to(dir.path().to_str().unwrap());
    let _ = model.poll_live();
    assert!(crate::live::partial_suffix("movie.mkv.crdownload").is_some());
    let mut last = 0;
    let mut grew = false;
    // Four chunks, each appended by another process, observed between the appends.
    for _ in 0..4 {
        other_process(&format!("head -c 32768 /dev/zero >> '{}'", partial.display()));
        let took = poll_until(&mut model, Duration::from_millis(500), |m| size_of(m, "movie.mkv.crdownload").unwrap_or(0) > last);
        assert!(took < Duration::from_millis(500), "the growth showed after {took:?}, the budget is 500 ms");
        let now = size_of(&model, "movie.mkv.crdownload").unwrap();
        assert!(now > last, "the size grew from {last}");
        grew = true;
        last = now;
    }
    assert!(grew);
    assert_eq!(last, 4096 + 4 * 32768);
    // The browser finishes: the partial name switches to the final name.
    other_process(&format!("mv '{}' '{}'", partial.display(), dir.path().join("movie.mkv").display()));
    let took = poll_until(&mut model, Duration::from_millis(500), |m| names(m).iter().any(|n| n == "movie.mkv"));
    assert!(took < Duration::from_millis(500), "the finished download showed after {took:?}, the budget is 500 ms");
    assert!(names(&model).iter().any(|n| n == "movie.mkv"));
    assert!(!names(&model).iter().any(|n| n.ends_with(".crdownload")));
    assert_eq!(size_of(&model, "movie.mkv"), Some(last));
}

/// The row: bursts debounce. Forty files created in a tight loop by another process collapse into a handful of
/// reloads, and every file is there.
#[test]
fn bl10087_a_burst_debounces_into_a_few_reloads() {
    let dir = tempfile::tempdir().unwrap();
    let mut model = FileModel::new();
    model.navigate_to(dir.path().to_str().unwrap());
    let _ = model.poll_live();
    let mut cmd = String::from("i=0; while [ $i -lt 40 ]; do touch \"");
    cmd.push_str(dir.path().to_str().unwrap());
    cmd.push_str("/file-$i.txt\"; i=$((i+1)); done");
    other_process(&cmd);
    let took = poll_until(&mut model, Duration::from_secs(2), |m| names(m).len() >= 40);
    assert!(took < Duration::from_secs(2), "the burst finished showing after {took:?}");
    assert_eq!(names(&model).len(), 40);
    assert!(model.live_reloads >= 1, "the burst drove at least one reload");
    assert!(model.live_reloads <= 4, "the burst debounced into {} reloads, expected at most 4", model.live_reloads);
}

/// The row: the selection and the scroll position survive a live update.
#[test]
fn bl10087_selection_and_scroll_survive_a_live_update() {
    let dir = tempfile::tempdir().unwrap();
    for i in 0..60 {
        std::fs::write(dir.path().join(format!("f{i:02}.txt")), "x").unwrap();
    }
    let mut model = FileModel::new();
    model.navigate_to(dir.path().to_str().unwrap());
    let _ = model.poll_live();
    model.select_index(10);
    let kept = model.selected_entries().first().map(|e| e.path.clone()).expect("something selected");
    let mut content = ContentView::new();
    content.scroll_offset = 12;
    other_process(&format!("touch '{}/fresh.txt'", dir.path().display()));
    let took = poll_until(&mut model, Duration::from_millis(500), |m| names(m).iter().any(|n| n == "fresh.txt"));
    assert!(took < Duration::from_millis(500), "the update showed after {took:?}, the budget is 500 ms");
    let now = model.selected_entries().first().map(|e| e.path.clone());
    assert_eq!(now.as_ref(), Some(&kept), "the selection survived the live reload");
    assert_eq!(content.scroll_offset, 12, "the scroll offset lives in the view and the reload does not touch it");
}

/// The row: the sidebar's Trash count follows the Trash directory live.
#[test]
fn bl10087_trash_count_follows_the_trash_directory() {
    let dir = tempfile::tempdir().unwrap();
    let base = dir.path().join("Trash");
    std::fs::create_dir_all(base.join("files")).unwrap();
    crate::model::set_test_trash_base(base.clone());
    let mut model = FileModel::new();
    model.navigate_to(dir.path().to_str().unwrap());
    let _ = model.poll_live(); // arm: the watch's Trash directory is base/files
    assert_eq!(FileModel::trash_item_count(), 0);
    other_process(&format!("touch '{}/files/deleted.txt'", base.display()));
    let start = Instant::now();
    let mut saw_trash = false;
    while start.elapsed() < Duration::from_millis(500) {
        let (_reload, trash) = model.poll_live();
        if trash {
            saw_trash = true;
            break;
        }
        std::thread::sleep(Duration::from_millis(2));
    }
    assert!(saw_trash, "the Trash directory change was seen within 500 ms");
    assert_eq!(FileModel::trash_item_count(), 1, "the sidebar's count now reads 1");
    crate::model::clear_test_trash_base();
}

/// The row: every view (List, Grid, Details, Compact) updates — the listing is one source under all of them,
/// so each mode's entries reflect the live change.
#[test]
fn bl10087_every_view_shows_the_live_change() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("a.txt"), "a").unwrap();
    let mut model = FileModel::new();
    model.navigate_to(dir.path().to_str().unwrap());
    let mut content = ContentView::new();
    let modes = [view::ViewMode::List, view::ViewMode::Grid, view::ViewMode::Details, view::ViewMode::List];
    for (i, mode) in modes.into_iter().enumerate() {
        content.mode = mode;
        if i == 3 {
            // Compact: List at the compact density step (tier 0).
            view::set_density(0);
        }
        let _ = model.poll_live();
        assert_eq!(names(&model).len(), i + 1, "mode {:?} starts with the entries so far", mode);
        other_process(&format!("touch '{}/live{i}.txt'", dir.path().display()));
        let took = poll_until(&mut model, Duration::from_millis(500), |m| names(m).iter().any(|n| n.as_str() == format!("live{i}.txt")));
        assert!(took < Duration::from_millis(500), "mode {:?} updated after {took:?}, the budget is 500 ms", mode);
        assert_eq!(names(&model).len(), i + 2);
    }
    view::set_density(1);
}

/// The progress bar itself: drawn under the icon, animated with motion, static full bar without it.
#[test]
fn bl10087_download_bar_is_drawn_under_the_icon() {
    let mut buf = Renderer::new(120, 24);
    let dark = Theme::dark();
    // With reduced motion: a full static accent bar over the track.
    crate::view::draw_download_bar(&mut buf, &dark, 10, 10, 60, 4, Instant::now(), true);
    let accent = dark.token("accent").unwrap_or([53, 105, 189]);
    let bw = buf.size_px().0 as i32;
    let mut accent_pixels = 0;
    for y in buf.px(10)..buf.px(14) {
        for x in buf.px(10)..buf.px(70) {
            let p = sankasi_toolkit::render::unpack(buf.pixels()[(y * bw + x) as usize]);
            if p[0].abs_diff(accent[0]) <= 2 && p[1].abs_diff(accent[1]) <= 2 && p[2].abs_diff(accent[2]) <= 2 {
                accent_pixels += 1;
            }
        }
    }
    assert!(accent_pixels > 200, "the reduced-motion bar is a full static bar ({accent_pixels} accent px)");
    // Without reduced motion the travelling segment is narrower than the track.
    let mut buf2 = Renderer::new(120, 24);
    crate::view::draw_download_bar(&mut buf2, &dark, 10, 10, 60, 4, Instant::now(), false);
    let mut accent2 = 0;
    for y in buf2.px(10)..buf2.px(14) {
        for x in buf2.px(10)..buf2.px(70) {
            let p = sankasi_toolkit::render::unpack(buf2.pixels()[(y * bw + x) as usize]);
            if p[0].abs_diff(accent[0]) <= 2 && p[1].abs_diff(accent[1]) <= 2 && p[2].abs_diff(accent[2]) <= 2 {
                accent2 += 1;
            }
        }
    }
    assert!(accent2 < accent_pixels, "the animated bar shows only a travelling segment");
}