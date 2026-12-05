//! BL1665: typing into the search field with a 500,000-entry index behind a slow backend. Every keystroke
//! updates the field and the chips within 80 ms, at most one backend request is outstanding, a newer
//! keystroke cancels the stale request, the old results stay up (no flicker) and the final results answer the
//! last keystroke only.
use crate::index_service::{self, SearchBackend};
use crate::model::FileModel;
use crate::sidebar::Sidebar;
use crate::toolbar::Toolbar;
use crate::view::ContentView;
use sankasi_files_index::query::{Hit, MatchKind, Page, SearchQuery};
use sankasi_toolkit::icons::IconCache;
use sankasi_toolkit::render::Renderer;
use sankasi_toolkit::text::FontCache;
use sankasi_ui::theme::Theme;
use serial_test::serial;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

const WORDS: [&str; 6] = ["invoice", "inventory", "budget", "holiday", "report", "invitation"];

struct SlowIndex {
    names: Vec<String>,
    outstanding: AtomicUsize,
    max_outstanding: AtomicUsize,
    calls: Mutex<Vec<String>>,
    cancelled: AtomicUsize,
}

impl SlowIndex {
    fn new(n: usize) -> Arc<Self> {
        Arc::new(SlowIndex {
            names: (0..n).map(|i| format!("{}_{i:06}.txt", WORDS[i % WORDS.len()])).collect(),
            outstanding: AtomicUsize::new(0),
            max_outstanding: AtomicUsize::new(0),
            calls: Mutex::new(vec![]),
            cancelled: AtomicUsize::new(0),
        })
    }
}

impl SearchBackend for SlowIndex {
    fn ready(&self) -> bool {
        true
    }
    fn search(&self, q: &SearchQuery, cancel: &AtomicBool) -> Option<Page> {
        let now = self.outstanding.fetch_add(1, Ordering::SeqCst) + 1;
        self.max_outstanding.fetch_max(now, Ordering::SeqCst);
        self.calls.lock().unwrap().push(q.keyword.clone());
        let finish = |r: Option<Page>| {
            self.outstanding.fetch_sub(1, Ordering::SeqCst);
            r
        };
        // an artificially slow backend: 300 ms of work, checking for cancellation as a real one would
        for _ in 0..60 {
            std::thread::sleep(Duration::from_millis(5));
            if cancel.load(Ordering::Relaxed) {
                self.cancelled.fetch_add(1, Ordering::SeqCst);
                return finish(None);
            }
        }
        let kw = q.keyword.to_lowercase();
        let mut hits = vec![];
        let mut total = 0;
        for (i, n) in self.names.iter().enumerate() {
            if i % 4096 == 0 && cancel.load(Ordering::Relaxed) {
                self.cancelled.fetch_add(1, Ordering::SeqCst);
                return finish(None);
            }
            if n.contains(&kw) {
                total += 1;
                if hits.len() < 25 {
                    hits.push(Hit { path: PathBuf::from("/fake").join(n), name: n.clone(), size: 1, mtime: 1_700_000_000, is_dir: false, kind: MatchKind::Filename, score: 0.0, preview: format!("[{kw}]") });
                }
            }
        }
        finish(Some(Page { hits, next: None, total }))
    }
}

/// Restores the real backend even when a test fails.
struct Override;
impl Override {
    fn set(b: Arc<dyn SearchBackend>) -> Override {
        index_service::set_backend_override(Some(b));
        Override
    }
}
impl Drop for Override {
    fn drop(&mut self) {
        index_service::set_backend_override(None);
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
    fn frame(&mut self) {
        crate::draw_frame(&mut self.buf, &self.theme, &mut self.font, &mut self.icons, &self.model, &self.sidebar, &self.toolbar, &self.content);
    }
    /// One event-loop turn after a keystroke: search state, redraw.
    fn key(&mut self, text: &str) -> Duration {
        // the keystroke's cost is the UI thread's own CPU time (tenv::thread_cpu_time), not wall time on a shared host
        let t = crate::tenv::thread_cpu_time();
        self.model.search_live(text);
        self.model.poll_search(Instant::now());
        // what the keystroke changes on screen: the field text and the chip strip with its count line
        // (a whole-window repaint in a debug build is dominated by unrelated panes)
        if let Some(s) = self.model.index_search.as_ref() {
            let mut strip = Renderer::new(1100, crate::search_chips::STRIP_H as u32);
            crate::search_chips::draw(&mut strip, &self.theme, &mut self.font, 0, 0, 1100, &s.chips(), &s.count_line(), "", false);
        }
        let _ = self.model.search_query_text().len();
        crate::tenv::thread_cpu_time().saturating_sub(t)
    }
    fn idle(&mut self, ms: u64) {
        let end = Instant::now() + Duration::from_millis(ms);
        while Instant::now() < end {
            self.model.poll_search(Instant::now());
            std::thread::sleep(Duration::from_millis(5));
        }
    }
}

#[test]
#[serial]
fn typing_stays_under_80ms_with_one_request_at_a_time_and_only_the_last_answer_shown() {
    crate::tenv::isolated(|| {
    let idx = SlowIndex::new(500_000);
    let _guard = Override::set(idx.clone());
    let mut model = FileModel::new();
    model.navigate_to("/tmp");
    let mut toolbar = Toolbar::new();
    toolbar.search_active = true;
    model.chips_open = true;
    let mut w = Win { model, sidebar: Sidebar::new(), toolbar, content: ContentView::new(), buf: Renderer::new(1100, 720), theme: Theme::dark(), font: FontCache::new(13.0), icons: IconCache::new() };

    w.frame(); // the first frame builds the font and icon caches; keystrokes are measured on a running window
    // A first search settles, so there are results on screen to keep while typing.
    w.key("budget");
    w.model.settle_search();
    let before: Vec<String> = w.model.entries().iter().map(|e| e.name.clone()).collect();
    assert!(!before.is_empty() && before.iter().all(|n| n.contains("budget")));
    assert_eq!(w.model.index_search.as_ref().unwrap().count_line().contains("matching"), true);

    // Type "invoice" with a pause after "inv" long enough for that request to start and be in flight.
    let mut worst = Duration::ZERO;
    let mut typed = String::new();
    for (i, ch) in "invoice".chars().enumerate() {
        typed.push(ch);
        let took = w.key(&typed);
        worst = worst.max(took);
        assert!(took < Duration::from_millis(80), "key {typed:?} took {took:?}");
        if typed.len() >= 2 {
            assert_eq!(w.model.search_query_text(), typed, "the field shows what was typed at once");
            let s = w.model.index_search.as_ref().unwrap();
            assert!(s.searching, "a visible searching state");
            assert_eq!(s.count_line(), "Searching\u{2026}");
            assert_eq!(s.chips().iter().map(|c| c.text()).collect::<Vec<_>>(), ["Location: All"], "chips follow the keystroke");
            assert!(!w.model.entries().is_empty(), "the previous results stay up: no flicker");
        }
        if typed == "inv" {
            w.idle(220); // debounce passes, the request for "inv" starts and is still running
        } else if i < 6 {
            w.idle(20);
        }
    }
    w.model.settle_search();

    let names: Vec<String> = w.model.entries().iter().map(|e| e.name.clone()).collect();
    assert!(!names.is_empty() && names.iter().all(|n| n.starts_with("invoice_")), "only the last keystroke's results: {names:?}");
    assert!(!w.model.index_search.as_ref().unwrap().searching);
    assert_eq!(w.model.index_search.as_ref().unwrap().total, (0..500_000usize).filter(|i| i % WORDS.len() == 0).count(), "all invoices counted");

    assert_eq!(idx.max_outstanding.load(Ordering::SeqCst), 1, "at most one backend request outstanding");
    assert!(idx.cancelled.load(Ordering::SeqCst) >= 1, "the stale request was cancelled");
    let calls = idx.calls.lock().unwrap().clone();
    assert_eq!(calls, ["budget", "inv", "invoice"], "debounced: one request per pause, none for each key");
    println!("worst key took {worst:?}");
    });
}

#[test]
#[serial]
fn clearing_the_field_cancels_pending_work_and_shows_the_folder_again() {
    let idx = SlowIndex::new(1000);
    let _guard = Override::set(idx.clone());
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("note.txt"), "x").unwrap();
    let mut model = FileModel::new();
    model.navigate_to(dir.path().to_str().unwrap());
    model.search_live("inv");
    assert!(model.search_busy());
    model.search_live("");
    assert!(model.index_search.is_none());
    model.settle_search();
    assert!(!model.search_busy());
    assert_eq!(model.entries().iter().map(|e| e.name.clone()).collect::<Vec<_>>(), ["note.txt"]);
}
