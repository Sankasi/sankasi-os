//! BL1599-BL1602 wired into the model: the search field runs `SearchQuery` against the content index and the
//! parsed filters become removable chips. Declared as a child of `model` so it can fill the listing.
#![allow(dead_code)] // BL4845 warnings sweep: pre-existing unused items, removal is out of scope
use super::{Entry, FileModel};
use crate::search_chips::{count_line, ParsedQuery, SearchChip};
use sankasi_files_index::query::MatchKind;
use std::path::PathBuf;
use std::time::{Duration, Instant, SystemTime};

/// The state of an index-backed search.
#[derive(Clone, Debug)]
pub struct IndexSearch {
    pub parsed: ParsedQuery,
    pub total: usize,
    /// Real source path and highlighted preview per listed entry, in listing order.
    pub sources: Vec<(PathBuf, String, MatchKind)>,
    /// A newer query is waiting or running; the listing is still the previous answer.
    pub searching: bool,
}

impl IndexSearch {
    pub fn chips(&self) -> Vec<SearchChip> {
        self.parsed.chips()
    }
    pub fn count_line(&self) -> String {
        if self.searching {
            return "Searching\u{2026}".into();
        }
        count_line(self.total)
    }
}

impl FileModel {
    /// The search field's entry point. With the index ready, a keystroke updates the field and the chips at once
    /// and queues a debounced, cancellable request (`poll_search` delivers the answer); the previous results stay
    /// on screen meanwhile. Otherwise the folder is walked as before. Single characters only filter the open folder.
    pub fn search_live(&mut self, q: &str) {
        if q.len() < 2 {
            self.async_search.cancel_all();
            self.index_search = None;
            self.set_search(q);
            return;
        }
        if crate::index_service::backend().is_some_and(|b| b.ready()) {
            self.cancel_search();
            self.search_query = q.to_lowercase();
            let (total, sources) = self.index_search.as_ref().map(|s| (s.total, s.sources.clone())).unwrap_or_default();
            self.index_search = Some(IndexSearch { parsed: ParsedQuery::parse(q), total, sources, searching: true });
            self.async_search.submit(q, Instant::now());
            return;
        }
        self.async_search.cancel_all();
        self.index_search = None;
        self.search_recursive(q);
    }

    /// Whether an index search is waiting or running (the event loop keeps ticking while it is).
    pub fn search_busy(&self) -> bool {
        self.async_search.busy()
    }

    pub fn search_wake(&self, now: Instant) -> Option<Duration> {
        self.async_search.next_wake(now)
    }

    /// Drive the debounce and collect an answer. True when the listing changed.
    pub fn poll_search(&mut self, now: Instant) -> bool {
        let Some(backend) = crate::index_service::backend() else { return false };
        let home = dirs::home_dir();
        let make = |text: &str| {
            let unix = SystemTime::now().duration_since(SystemTime::UNIX_EPOCH).map(|d| d.as_secs() as i64).unwrap_or(0);
            ParsedQuery::parse(text).to_search_query(unix, &|name| {
                if name.eq_ignore_ascii_case("home") { home.clone() } else { home.as_ref().map(|h| h.join(name)).filter(|p| p.is_dir()) }
            })
        };
        let Some(done) = self.async_search.poll(now, &backend, &make) else { return false };
        let Some(page) = done.page else {
            // cancelled or failed: stop showing "searching" on the old results
            if let Some(s) = self.index_search.as_mut() {
                s.searching = false;
            }
            return true;
        };
        self.filtered.clear();
        self.selected = None;
        let mut sources = Vec::with_capacity(page.hits.len());
        for h in page.hits {
            let mime = if h.is_dir {
                "inode/directory".to_string()
            } else {
                mime_guess::from_path(&h.path).first().map(|m| m.to_string()).unwrap_or_else(|| "application/octet-stream".into())
            };
            sources.push((h.path.clone(), h.preview, h.kind));
            self.filtered.push(Entry {
                name: h.name,
                path: h.path,
                is_dir: h.is_dir,
                size: h.size,
                modified: SystemTime::UNIX_EPOCH + Duration::from_secs(h.mtime.max(0) as u64),
                mime,
            });
        }
        self.retain_passing();
        self.index_search = Some(IndexSearch { parsed: ParsedQuery::parse(&done.text), total: page.total, sources, searching: false });
        true
    }

    /// Run the event-loop steps until the search has answered (tests and scripts; the UI never blocks).
    pub fn settle_search(&mut self) {
        let t = Instant::now();
        while self.search_busy() && t.elapsed() < Duration::from_secs(30) {
            self.poll_search(Instant::now());
            std::thread::sleep(Duration::from_millis(5));
        }
    }

    /// Run the current search text again (after the index changed under it).
    pub fn rerun_search(&mut self) {
        let q = self.search_query.clone();
        self.search_live(&q);
    }

    /// Whether the chip strip for an index search is shown (the search text is still there).
    pub fn search_chips_visible(&self) -> bool {
        self.index_search.is_some() && !self.search_query.is_empty()
    }

    /// A chip's remove button was pressed: drop its filter and re-run the search.
    pub fn remove_search_chip(&mut self, idx: usize) -> bool {
        let Some(mut s) = self.index_search.clone() else { return false };
        if !s.parsed.remove_chip(idx) {
            return false;
        }
        let text = s.parsed.text();
        self.search_live(&text);
        true
    }

    /// BL1927: a chip's value was edited: apply it and re-run the search (no service call).
    pub fn edit_search_chip(&mut self, idx: usize, value: &str) -> bool {
        let Some(mut s) = self.index_search.clone() else { return false };
        if !s.parsed.set_chip_value(idx, value) {
            return false;
        }
        let text = s.parsed.text();
        self.search_live(&text);
        true
    }

    /// Real path of the selected search result, for the status bar.
    pub fn selected_search_source(&self) -> Option<String> {
        let s = self.index_search.as_ref()?;
        let sel = self.selected_entry()?;
        s.sources.iter().find(|(p, _, _)| *p == sel.path).map(|(p, preview, _)| {
            let p = p.to_string_lossy();
            if preview.is_empty() { p.into_owned() } else { format!("{p}  ·  {preview}") }
        })
    }
}
