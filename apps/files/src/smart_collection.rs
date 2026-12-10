#![allow(deprecated)] // filetime::set_file_mtime: std::fs::set_times is still unstable (rust #147455)
//! BL1597: smart collections (files-browser-ux.txt p.06 callout 4, "Save as smart collection"): a saved query that
//! stays live. It is re-evaluated when the index reports changes (and when files age out of a time window), in one
//! batch so the match count and the members change together. Predictable rules: members keep their order (new matches
//! append, nothing is re-sorted), and the selected item stays selected even if it stops matching (it is kept, flagged
//! stale, until the person moves the selection).
#![allow(dead_code)] // BL4845 warnings sweep: pre-existing unused items, removal is out of scope

use crate::model::Entry;
use crate::saved_search::SearchQuery;
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::time::SystemTime;

/// One change reported by the index.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum IndexEvent {
    Created(PathBuf),
    Modified(PathBuf),
    Removed(PathBuf),
    /// Time moved on: re-check every member and candidate against the time window.
    Tick,
}

/// A snapshot of the files under the collection roots.
#[derive(Clone, Debug, Default)]
pub struct Index {
    files: BTreeMap<PathBuf, Entry>,
}

const SCAN_LIMIT: usize = 50_000;

impl Index {
    pub fn scan(root: &Path) -> Self {
        Self::scan_limited(root, SCAN_LIMIT)
    }

    /// Scan at most `limit` entries (the sidebar count uses a small cap so startup stays quick).
    pub fn scan_limited(root: &Path, limit: usize) -> Self {
        let mut files = BTreeMap::new();
        for de in walkdir::WalkDir::new(root).follow_links(false).into_iter().filter_entry(|e| e.depth() == 0 || !e.file_name().to_string_lossy().starts_with('.')).flatten().take(limit) {
            if !de.file_type().is_file() {
                continue;
            }
            let meta = de.metadata().ok();
            let path = de.path().to_path_buf();
            let mime = mime_guess::from_path(&path).first().map(|m| m.to_string()).unwrap_or_else(|| "application/octet-stream".into());
            files.insert(
                path.clone(),
                Entry {
                    name: de.file_name().to_string_lossy().into_owned(),
                    path,
                    is_dir: false,
                    size: meta.as_ref().map(|m| m.len()).unwrap_or(0),
                    modified: meta.and_then(|m| m.modified().ok()).unwrap_or(SystemTime::UNIX_EPOCH),
                    mime,
                },
            );
        }
        Self { files }
    }

    /// The events that turn `self` into `newer`.
    pub fn diff(&self, newer: &Index) -> Vec<IndexEvent> {
        let mut ev = Vec::new();
        for (p, e) in &newer.files {
            match self.files.get(p) {
                None => ev.push(IndexEvent::Created(p.clone())),
                Some(o) if o.modified != e.modified || o.size != e.size => ev.push(IndexEvent::Modified(p.clone())),
                _ => {}
            }
        }
        for p in self.files.keys() {
            if !newer.files.contains_key(p) {
                ev.push(IndexEvent::Removed(p.clone()));
            }
        }
        ev
    }

    pub fn get(&self, p: &Path) -> Option<&Entry> {
        self.files.get(p)
    }
}

/// What a batch changed.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Delta {
    pub added: Vec<PathBuf>,
    pub removed: Vec<PathBuf>,
    pub count: usize,
}

pub struct SmartCollection {
    pub name: String,
    pub query: SearchQuery,
    index: Index,
    /// Members in stable order: first seen first.
    members: Vec<PathBuf>,
    pub selected: Option<PathBuf>,
    /// Selected item that no longer matches: kept visible until the selection moves.
    stale: BTreeSet<PathBuf>,
}

impl SmartCollection {
    pub fn new(name: &str, query: SearchQuery, index: Index, now: SystemTime) -> Self {
        let mut c = Self { name: name.into(), query, index, members: Vec::new(), selected: None, stale: BTreeSet::new() };
        let all: Vec<PathBuf> = c.index.files.keys().cloned().collect();
        for p in all {
            if c.matches(&p, now) {
                c.members.push(p);
            }
        }
        c
    }

    fn matches(&self, p: &Path, now: SystemTime) -> bool {
        self.index.get(p).is_some_and(|e| self.query.matches(e, now))
    }

    /// Members in order, with a selected item that stopped matching still listed.
    pub fn members(&self) -> &[PathBuf] {
        &self.members
    }

    pub fn is_stale(&self, p: &Path) -> bool {
        self.stale.contains(p)
    }

    /// The match count shown beside the name (stale pinned rows are not matches).
    pub fn count(&self) -> usize {
        self.members.len() - self.stale.len()
    }

    pub fn label(&self) -> String {
        format!("{} ({})", self.name, self.count())
    }

    /// Select an item (releasing a previously pinned stale selection).
    pub fn select(&mut self, p: Option<&Path>) {
        if let Some(old) = self.selected.take() {
            if self.stale.remove(&old) {
                self.members.retain(|m| *m != old);
            }
        }
        self.selected = p.map(Path::to_path_buf);
    }

    /// Apply one batch of index events (`newer` is the index after them). Count and members change together.
    pub fn apply(&mut self, events: &[IndexEvent], newer: Index, now: SystemTime) -> Delta {
        self.index = newer;
        let mut touched: BTreeSet<PathBuf> = BTreeSet::new();
        let mut tick = false;
        for e in events {
            match e {
                IndexEvent::Created(p) | IndexEvent::Modified(p) | IndexEvent::Removed(p) => {
                    touched.insert(p.clone());
                }
                IndexEvent::Tick => tick = true,
            }
        }
        if tick {
            touched.extend(self.members.iter().cloned());
        }
        let mut delta = Delta::default();
        for p in touched {
            let now_match = self.matches(&p, now);
            let is_member = self.members.contains(&p);
            if now_match && (!is_member || self.stale.contains(&p)) {
                if self.stale.remove(&p) {
                    continue; // matches again: it never left the list
                }
                self.members.push(p.clone());
                delta.added.push(p);
            } else if !now_match && is_member && !self.stale.contains(&p) {
                if self.selected.as_deref() == Some(p.as_path()) {
                    self.stale.insert(p.clone()); // the selection is never pulled out from under the person
                } else {
                    self.members.retain(|m| *m != p);
                }
                delta.removed.push(p);
            }
        }
        delta.count = self.count();
        delta
    }

    /// Rescan `root` and apply the difference (plus a Tick for ageing) as one batch.
    pub fn refresh(&mut self, root: &Path, now: SystemTime) -> Delta {
        let newer = Index::scan(root);
        let mut events = self.index.diff(&newer);
        events.push(IndexEvent::Tick);
        self.apply(&events, newer, now)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::saved_search::Location;
    use std::time::Duration;

    fn q() -> SearchQuery {
        SearchQuery { text: String::new(), kind: Some("pdf".into()), modified_days: Some(30), location: Location::All }
    }
    fn touch(p: &Path, age_days: u64) {
        std::fs::write(p, "x").unwrap();
        let t = SystemTime::now() - Duration::from_secs(age_days * 86_400);
        filetime::set_file_mtime(p, filetime::FileTime::from_system_time(t)).unwrap();
    }

    #[test]
    fn pdf_modified_30d_gains_a_file_loses_it_when_it_ages_out_and_keeps_the_selection() {
        let d = tempfile::tempdir().unwrap();
        touch(&d.path().join("a.pdf"), 1);
        touch(&d.path().join("b.pdf"), 29); // ages out soon
        touch(&d.path().join("old.pdf"), 90);
        touch(&d.path().join("note.txt"), 1);
        let now = SystemTime::now();
        let mut c = SmartCollection::new("PDF modified < 30d", q(), Index::scan(d.path()), now);
        let names = |c: &SmartCollection| c.members().iter().map(|p| p.file_name().unwrap().to_string_lossy().to_string()).collect::<Vec<_>>();
        assert_eq!(names(&c), ["a.pdf", "b.pdf"]);
        assert_eq!(c.label(), "PDF modified < 30d (2)");
        c.select(Some(&d.path().join("a.pdf")));

        // a new PDF is created: it appears, the count changes in the same batch, order and selection are untouched
        touch(&d.path().join("c.pdf"), 0);
        let delta = c.refresh(d.path(), now);
        assert_eq!(delta.added, [d.path().join("c.pdf")]);
        assert_eq!((delta.count, c.count()), (3, 3));
        assert_eq!(names(&c), ["a.pdf", "b.pdf", "c.pdf"], "new matches append; nothing is re-sorted");
        assert_eq!(c.selected.as_deref(), Some(d.path().join("a.pdf").as_path()));

        // two days later b.pdf is 31 days old: it leaves, in the same batch the count drops
        let later = now + Duration::from_secs(2 * 86_400);
        let delta = c.refresh(d.path(), later);
        assert_eq!(delta.removed, [d.path().join("b.pdf")]);
        assert_eq!(delta.count, 2);
        assert_eq!(names(&c), ["a.pdf", "c.pdf"]);
        assert_eq!(c.selected.as_deref(), Some(d.path().join("a.pdf").as_path()), "the selected item stays selected");

        // deleting a file removes it too
        std::fs::remove_file(d.path().join("c.pdf")).unwrap();
        let delta = c.refresh(d.path(), later);
        assert_eq!((delta.removed.len(), c.count()), (1, 1));
    }

    #[test]
    fn a_selected_item_that_stops_matching_stays_listed_and_selected_until_the_selection_moves() {
        let d = tempfile::tempdir().unwrap();
        touch(&d.path().join("a.pdf"), 29);
        touch(&d.path().join("b.pdf"), 1);
        let now = SystemTime::now();
        let mut c = SmartCollection::new("x", q(), Index::scan(d.path()), now);
        c.select(Some(&d.path().join("a.pdf")));
        let later = now + Duration::from_secs(3 * 86_400);
        let delta = c.refresh(d.path(), later);
        assert_eq!(delta.removed, [d.path().join("a.pdf")]);
        assert_eq!(c.count(), 1, "the count counts matches only");
        assert!(c.members().contains(&d.path().join("a.pdf")) && c.is_stale(&d.path().join("a.pdf")), "pinned, flagged stale");
        assert_eq!(c.selected.as_deref(), Some(d.path().join("a.pdf").as_path()));
        c.select(Some(&d.path().join("b.pdf")));
        assert_eq!(c.members(), [d.path().join("b.pdf")], "released once the selection moved");
    }

    #[test]
    fn explicit_event_batches_update_count_and_members_together() {
        let d = tempfile::tempdir().unwrap();
        touch(&d.path().join("a.pdf"), 1);
        let now = SystemTime::now();
        let idx = Index::scan(d.path());
        let mut c = SmartCollection::new("x", q(), idx.clone(), now);
        touch(&d.path().join("n.pdf"), 0);
        touch(&d.path().join("n.txt"), 0);
        let newer = Index::scan(d.path());
        let events = idx.diff(&newer);
        assert_eq!(events.len(), 2);
        let delta = c.apply(&events, newer, now);
        assert_eq!(delta.added, [d.path().join("n.pdf")], "the .txt is not a match");
        assert_eq!(delta.count, 2);
    }
}
