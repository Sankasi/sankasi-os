//! BL1618: large-directory performance (docs/design/files-browser-ux.txt p.27) on generated 10k and 100k folders,
//! through the model's real listing path and the real content view.
use super::*;
use sankasi_toolkit::{render::Renderer, text::FontCache};
use sankasi_ui::theme::Theme;
use std::time::{Duration, Instant};

fn big_dir(n: usize) -> tempfile::TempDir {
    let d = tempfile::tempdir().unwrap();
    for i in 0..n {
        std::fs::File::create(d.path().join(format!("file_{i:06}.txt"))).unwrap();
    }
    d
}

fn frame(v: &ContentView, m: &FileModel, theme: &Theme) -> Duration {
    let mut out = Renderer::new(1120, 700);
    out.clear(theme.bg);
    // the frame's cost is this thread's CPU time, so a loaded host cannot fail the budget
    let t = crate::tenv::thread_cpu_time();
    v.draw(&mut out, theme, &mut FontCache::new(13.0), &mut sankasi_toolkit::icons::IconCache::new(),
        0, 0, 1120, 700, m.entries(), "", m.current_path_str(), m.selected_index(), None);
    crate::tenv::thread_cpu_time().saturating_sub(t)
}

/// Opens the folder as the window does (async listing on), then pumps the way the event loop does.
fn open_like_the_window(n: usize) -> (tempfile::TempDir, FileModel, Duration) {
    let dir = big_dir(n);
    let mut m = FileModel::new();
    m.set_async_listing(true);
    let t = crate::tenv::thread_cpu_time();
    m.navigate_to(dir.path().to_str().unwrap());
    let first = crate::tenv::thread_cpu_time().saturating_sub(t);
    (dir, m, first)
}

fn drain(m: &mut FileModel) -> Duration {
    let mut worst = Duration::ZERO;
    let deadline = Instant::now() + Duration::from_secs(60);
    while m.is_loading() {
        let t = crate::tenv::thread_cpu_time();
        m.pump_listing(4);
        worst = worst.max(crate::tenv::thread_cpu_time().saturating_sub(t));
        assert!(Instant::now() < deadline, "listing never finished");
        std::thread::sleep(Duration::from_millis(2));
    }
    worst
}

#[test]
fn bl1618_100k_first_viewport_is_ready_at_once_and_ui_never_blocks_16ms() {
    crate::tenv::isolated(|| {
    crate::tenv::retry_timing(|| {
    let (_d, mut m, first) = open_like_the_window(100_000);
    assert!(first < Duration::from_millis(150), "first viewport took {first:?} (limit 150 ms)");
    assert_eq!(m.entries().len(), crate::model::FIRST_PAGE, "only the first page is synchronous");
    assert!(m.is_loading(), "the rest streams in");
    let worst = drain(&mut m);
    assert!(worst < Duration::from_millis(16), "UI-thread merge took {worst:?} (limit 16 ms)");
    assert_eq!(m.entries().len(), 100_000);
    assert!(m.entries().windows(2).all(|w| w[0].name.to_lowercase() <= w[1].name.to_lowercase()), "final listing is sorted");
    });
    });
}

fn median_scroll_frame(n: usize, theme: &Theme) -> Duration {
    let (_d, mut m, _) = open_like_the_window(n);
    drain(&mut m);
    let mut v = ContentView::new();
    v.sync_location(&m);
    frame(&v, &m, theme); // warm
    let mut times = Vec::new();
    for step in 0..60 {
        v.scroll_offset = (step * 1_597) % (n - 40);
        times.push(frame(&v, &m, theme));
    }
    times.sort();
    times[times.len() / 2]
}

/// Rows are virtualised: a scroll frame costs the same for 100 entries as for 100 000 (and, in a release build, stays
/// inside the 60 Hz budget; the unoptimised test profile only has to prove the cost does not grow with the folder).
#[test]
fn bl1618_10k_and_100k_scrolling_stays_inside_the_60hz_budget() {
    crate::tenv::isolated(|| {
    crate::tenv::retry_timing(|| {
    let theme = Theme::dark();
    let base = median_scroll_frame(300, &theme);
    for n in [10_000usize, 100_000] {
        let median = median_scroll_frame(n, &theme);
        assert!(median <= base * 2 + Duration::from_millis(2), "{n} entries: scroll frame {median:?} grows with folder size (300 entries: {base:?})");
        if !cfg!(debug_assertions) {
            assert!(median < Duration::from_millis(16), "{n} entries: median scroll frame {median:?} exceeds 16 ms");
        }
    }
    });
    });
}

#[test]
fn bl1618_cancelling_a_100k_listing_stops_enumeration_within_100ms() {
    let (_d, mut m, _) = open_like_the_window(100_000);
    assert!(m.is_loading());
    let stopped = m.cancel_listing().expect("a listing was running");
    let t = Instant::now();
    while !stopped.load(std::sync::atomic::Ordering::Acquire) {
        assert!(t.elapsed() < Duration::from_millis(100), "worker still enumerating {:?} after cancel", t.elapsed());
        std::thread::sleep(Duration::from_millis(1));
    }
    assert!(!m.is_loading());
    assert!(m.entries().len() < 100_000, "cancelled listing must not have completed");
}

#[test]
fn bl1618_navigating_away_cancels_the_running_listing() {
    let (d, mut m, _) = open_like_the_window(100_000);
    let other = tempfile::tempdir().unwrap();
    m.navigate_to(other.path().to_str().unwrap());
    assert!(!m.is_loading());
    assert_eq!(m.entries().len(), 0);
    drop(d);
}

/// BL2160: resident memory growth loading a 100k directory stays under 200 MiB.
/// Each Entry is ~200 bytes; 100k entries ≈ 20 MiB of data plus sort buffers and
/// the view's virtualised row cache. The bound allows generous headroom for the
/// allocator while still catching unbounded growth (e.g. caching every thumbnail).
fn resident_kb() -> Option<u64> {
    std::fs::read_to_string("/proc/self/status")
        .ok()?
        .lines()
        .find(|l| l.starts_with("VmRSS:"))
        .and_then(|l| l.split_whitespace().nth(1))
        .and_then(|v| v.parse().ok())
}

#[test]
fn bl2160_100k_directory_resident_memory_stays_bounded() {
    crate::tenv::isolated(|| {
    let before = resident_kb().unwrap_or(0);
    let (_d, mut m, first) = open_like_the_window(100_000);
    assert!(first < Duration::from_millis(150), "first viewport took {first:?} (limit 150 ms)");
    drain(&mut m);
    assert_eq!(m.entries().len(), 100_000);
    let after = resident_kb().unwrap_or(0);
    let growth_mb = (after.saturating_sub(before)) / 1024;
    assert!(
        growth_mb < 200,
        "BL2160: resident memory grew {growth_mb} MiB loading 100k entries (limit 200 MiB)"
    );
    });
}
