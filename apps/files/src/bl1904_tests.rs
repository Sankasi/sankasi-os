//! BL1904: transfer announcements for assistive technology: 25/50/75/100 percent, failure with file and reason, cancel,
//! never closer than two seconds on the injected clock.
use crate::announce::{Announcer, AtSink, MIN_GAP};
use crate::ops::*;
use std::path::Path;
use std::time::{Duration, Instant};

#[derive(Default)]
struct FakeAtSpi(Vec<(Instant, String)>);
impl AtSink for FakeAtSpi {
    fn announce(&mut self, text: &str, at: Instant) {
        self.0.push((at, text.to_string()));
    }
}

fn clean(done: usize) -> Report {
    let mut r = Report::new("Copied");
    r.done = done;
    r
}

#[test]
fn a_hundred_file_copy_announces_at_25_50_75_and_100_percent() {
    let (mut a, mut at) = (Announcer::new(), FakeAtSpi::default());
    let t0 = Instant::now();
    let mut now = t0;
    for done in 1..=100usize {
        now = t0 + Duration::from_millis(500 * done as u64); // 50 s of copying
        a.progress(done, 100, now, &mut at);
    }
    a.finish(&clean(100), false, 100, now + Duration::from_millis(500), &mut at);
    let said: Vec<&str> = at.0.iter().map(|(_, t)| t.as_str()).collect();
    assert_eq!(said.len(), 4, "{said:?}");
    assert!(said[0].starts_with("25 percent") && said[1].starts_with("50 percent") && said[2].starts_with("75 percent"), "{said:?}");
    assert!(said[3].starts_with("100 percent") && said[3].contains("Copied 100 items"), "{said:?}");
}

#[test]
fn a_failure_announces_the_file_and_the_reason() {
    let (mut a, mut at) = (Announcer::new(), FakeAtSpi::default());
    let mut r = clean(40);
    r.failed.push(OpError::from_io(&std::io::Error::from_raw_os_error(libc::EACCES), Path::new("/data/report.odt")));
    a.progress(40, 100, Instant::now(), &mut at);
    a.finish(&r, false, 100, Instant::now() + Duration::from_secs(3), &mut at);
    let last = &at.0.last().unwrap().1;
    assert!(last.starts_with("Copied failed") && last.contains("report.odt") && last.contains("permission"), "{last}");
}

#[test]
fn a_cancel_is_announced_with_how_far_it_got() {
    let (mut a, mut at) = (Announcer::new(), FakeAtSpi::default());
    a.finish(&clean(30), true, 100, Instant::now(), &mut at);
    assert_eq!(at.0[0].1, "Copied cancelled after 30 of 100 items.");
}

#[test]
fn two_announcements_are_never_closer_than_two_seconds_and_the_newest_wins() {
    let (mut a, mut at) = (Announcer::new(), FakeAtSpi::default());
    let t0 = Instant::now();
    // a fast copy: 25, 50, 75 percent and the end all happen within one second
    for (i, done) in [25usize, 50, 75].into_iter().enumerate() {
        a.progress(done, 100, t0 + Duration::from_millis(100 * i as u64), &mut at);
    }
    a.finish(&clean(100), false, 100, t0 + Duration::from_millis(400), &mut at);
    assert_eq!(at.0.len(), 1, "one said at once, the rest waits: {:?}", at.0);
    assert!(a.waiting());
    assert!(a.tick(t0 + Duration::from_millis(1900), &mut at), "still inside the gap");
    assert_eq!(at.0.len(), 1);
    assert!(!a.tick(t0 + Duration::from_secs(2), &mut at));
    assert_eq!(at.0.len(), 2);
    assert!(at.0[1].1.starts_with("100 percent"), "the newest (the result) replaced the stale steps: {:?}", at.0);
    for w in at.0.windows(2) {
        assert!(w[1].0.duration_since(w[0].0) >= MIN_GAP);
    }
}

#[test]
fn the_window_exposes_the_newest_announcement_as_a_live_status_node() {
    use crate::{a11y_tree, focusnav::FilesFocus, sidebar::Sidebar, toolbar::Toolbar, view::ContentView};
    let t = tempfile::tempdir().unwrap();
    let (src, dst) = (t.path().join("src"), t.path().join("dst"));
    std::fs::create_dir_all(&src).unwrap();
    std::fs::create_dir_all(&dst).unwrap();
    for i in 0..100 {
        std::fs::write(src.join(format!("f{i:03}.txt")), "x").unwrap();
    }
    let mut model = crate::model::FileModel::new();
    model.enable_background_transfers();
    model.navigate_to(src.to_str().unwrap());
    model.select_all();
    // BL2224: selecting says the count; this test is about the transfer's announcements, so start from none
    model.status_line.log.clear();
    model.status_line.current = None;
    model.copy_selected();
    model.navigate_to(dst.to_str().unwrap());
    model.paste();
    if matches!(model.active_dialog, Some(crate::dialogs::ActiveDialog::Review(_))) {
        model.start_review(); // a hundred files show their plan first
    }
    let deadline = Instant::now() + Duration::from_secs(8);
    while model.status_line.log.is_empty() && Instant::now() < deadline {
        model.poll_transfer();
        model.announce_tick(Instant::now() + Duration::from_secs(3));
        std::thread::sleep(Duration::from_millis(10));
    }
    let said = model.status_line.log.last().expect("something was announced").1.clone();
    assert!(said.contains("percent"), "{said}");
    let content = ContentView::new();
    let mut focus = FilesFocus::new();
    focus.sync();
    let tree = a11y_tree::tree(&model, &content, &focus, (1200, 760), &crate::sidebar::Sidebar::new());
    assert!(tree.nodes.iter().any(|n| n.key == "transfer-status" && n.name == said), "the screen reader sees the status");
}
