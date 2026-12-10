//! BL1665: search typing stays responsive. A keystroke updates the field and the chips at once (no backend
//! work on the UI thread); the query itself is debounced by 150 ms, at most one backend request is ever in
//! flight, a newer keystroke cancels the stale one, and only the answer to the latest keystroke is shown.
#![allow(dead_code)] // BL4845 warnings sweep: pre-existing unused items, removal is out of scope
use crate::index_service::SearchBackend;
use sankasi_files_index::query::{Page, SearchQuery};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::Arc;
use std::time::{Duration, Instant};

pub const DEBOUNCE: Duration = Duration::from_millis(150);

struct InFlight {
    generation: u64,
    cancel: Arc<AtomicBool>,
}

pub struct Done {
    pub generation: u64,
    pub text: String,
    /// `None` when the request was cancelled or failed.
    pub page: Option<Page>,
}

pub struct Coordinator {
    generation: u64,
    pending: Option<(u64, String, Instant)>,
    inflight: Option<InFlight>,
    text_of: std::collections::HashMap<u64, String>,
    tx: Sender<Done>,
    rx: Receiver<Done>,
    /// Requests started so far (tests and diagnostics).
    pub started: usize,
}

impl Default for Coordinator {
    fn default() -> Self {
        Self::new()
    }
}

impl Coordinator {
    pub fn new() -> Self {
        let (tx, rx) = channel();
        Coordinator { generation: 0, pending: None, inflight: None, text_of: Default::default(), tx, rx, started: 0 }
    }

    /// A keystroke: replaces the pending request and cancels the one in flight. Never blocks.
    pub fn submit(&mut self, text: &str, now: Instant) {
        self.generation += 1;
        self.pending = Some((self.generation, text.to_string(), now + DEBOUNCE));
        if let Some(f) = &self.inflight {
            f.cancel.store(true, Ordering::Relaxed);
        }
    }

    /// Drop everything (the search field was cleared or closed).
    pub fn cancel_all(&mut self) {
        self.generation += 1;
        self.pending = None;
        if let Some(f) = &self.inflight {
            f.cancel.store(true, Ordering::Relaxed);
        }
    }

    /// Something is waiting to run or running.
    pub fn busy(&self) -> bool {
        self.pending.is_some() || self.inflight.is_some()
    }

    /// How long until the loop must look again (the debounce deadline, or a short tick while a request runs).
    pub fn next_wake(&self, now: Instant) -> Option<Duration> {
        if self.inflight.is_some() {
            return Some(Duration::from_millis(15));
        }
        self.pending.as_ref().map(|(_, _, due)| due.saturating_duration_since(now).max(Duration::from_millis(1)))
    }

    /// Advance: collect a finished request (returning it when it answers the latest keystroke) and start the
    /// pending one when its debounce has passed and nothing is in flight.
    pub fn poll(&mut self, now: Instant, backend: &Arc<dyn SearchBackend>, make_query: &dyn Fn(&str) -> SearchQuery) -> Option<Done> {
        let mut result = None;
        while let Ok(done) = self.rx.try_recv() {
            if self.inflight.as_ref().is_some_and(|f| f.generation == done.generation) {
                self.inflight = None;
            }
            self.text_of.remove(&done.generation);
            if done.generation == self.generation {
                result = Some(done);
            }
        }
        if self.inflight.is_none() {
            if let Some((generation, text, due)) = self.pending.clone() {
                if now >= due {
                    self.pending = None;
                    let cancel = Arc::new(AtomicBool::new(false));
                    self.inflight = Some(InFlight { generation, cancel: cancel.clone() });
                    self.started += 1;
                    let (backend, tx, query) = (backend.clone(), self.tx.clone(), make_query(&text));
                    std::thread::spawn(move || {
                        let page = backend.search(&query, &cancel);
                        let _ = tx.send(Done { generation, text, page: if cancel.load(Ordering::Relaxed) { None } else { page } });
                    });
                }
            }
        }
        result
    }
}
