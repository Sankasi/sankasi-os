//! BL1903: stale query cancellation (files-browser-ux.txt p.22 budgets). Four characters typed against a slow fake index:
//! each keystroke after the first cancels the query in flight, only the last query's results are ever handed to the view,
//! and the keystroke itself is answered inside 80 ms on the injected clock (the coordinator never blocks on the backend).
use crate::index_service::SearchBackend;
use crate::search_async::Coordinator;
use sankasi_files_index::query::{Hit, MatchKind, Page, SearchQuery};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

struct SlowIndex {
    started: Mutex<Vec<String>>,
    cancelled: AtomicUsize,
    last_may_finish: AtomicBool,
}

impl SearchBackend for SlowIndex {
    fn ready(&self) -> bool {
        true
    }
    fn search(&self, q: &SearchQuery, cancel: &AtomicBool) -> Option<Page> {
        self.started.lock().unwrap().push(q.keyword.clone());
        for _ in 0..1500 {
            if cancel.load(Ordering::Relaxed) {
                self.cancelled.fetch_add(1, Ordering::SeqCst);
                return None;
            }
            if self.last_may_finish.load(Ordering::SeqCst) {
                break;
            }
            std::thread::sleep(Duration::from_millis(2));
        }
        let hit = Hit { path: PathBuf::from("/fake").join(format!("{}_result.txt", q.keyword)), name: format!("{}_result.txt", q.keyword), size: 1, mtime: 1_700_000_000, is_dir: false, kind: MatchKind::Filename, score: 0.0, preview: String::new() };
        Some(Page { hits: vec![hit], next: None, total: 1 })
    }
}

#[test]
fn four_keystrokes_cancel_three_queries_and_only_the_last_ones_results_reach_the_view() {
    let idx = Arc::new(SlowIndex { started: Mutex::new(vec![]), cancelled: AtomicUsize::new(0), last_may_finish: AtomicBool::new(false) });
    let backend: Arc<dyn SearchBackend> = idx.clone();
    let mut c = Coordinator::new();
    let make = |t: &str| SearchQuery::new(t);
    let t0 = Instant::now(); // the injected clock: every call below passes a time derived from it
    let mut delivered: Vec<String> = Vec::new();
    let mut worst = Duration::ZERO;
    for (k, text) in ["i", "in", "inv", "invo"].iter().enumerate() {
        let key_time = t0 + Duration::from_millis(400 * k as u64);
        let wall = Instant::now();
        c.submit(text, key_time);
        // what the keystroke costs the UI: the submit and one poll, neither waits for the backend
        if let Some(d) = c.poll(key_time + Duration::from_millis(300), &backend, &make) {
            delivered.push(d.text);
        }
        worst = worst.max(wall.elapsed());
        // let the debounce pass and the previous cancelled query leave, so this keystroke's query starts
        let deadline = Instant::now() + Duration::from_secs(3);
        while c.started < k + 1 && Instant::now() < deadline {
            if let Some(d) = c.poll(key_time + Duration::from_millis(300), &backend, &make) {
                delivered.push(d.text);
            }
            std::thread::sleep(Duration::from_millis(3));
        }
        assert_eq!(c.started, k + 1, "keystroke {text:?} started its query");
        if k == 3 {
            idx.last_may_finish.store(true, Ordering::SeqCst);
        }
    }
    assert!(worst < Duration::from_millis(80), "a keystroke is answered in {worst:?}");
    let deadline = Instant::now() + Duration::from_secs(3);
    while delivered.is_empty() && Instant::now() < deadline {
        if let Some(d) = c.poll(t0 + Duration::from_secs(5), &backend, &make) {
            assert!(d.page.as_ref().is_some_and(|p| p.hits.iter().all(|h| h.name == "invo_result.txt")), "the page answers the last query");
            delivered.push(d.text);
        }
        std::thread::sleep(Duration::from_millis(3));
    }
    assert_eq!(delivered, ["invo"], "results of superseded queries never reach the view");
    assert_eq!(idx.cancelled.load(Ordering::SeqCst), 3, "three cancellations for four keystrokes");
    assert_eq!(*idx.started.lock().unwrap(), ["i", "in", "inv", "invo"]);
    assert!(!c.busy());
}
