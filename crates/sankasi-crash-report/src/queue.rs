//! BL3299: reports that could not be sent are kept in a directory (`/var/lib/sankasi/crash-queue`), at most 20 (the oldest is dropped), and
//! tried again with exponential backoff: 1 minute after the first failure, then 5 minutes, 30 minutes and 2 hours as the cap.

use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

pub const DEFAULT_DIR: &str = "/var/lib/sankasi/crash-queue";
pub const MAX_REPORTS: usize = 20;
/// Seconds to wait after the 1st, 2nd, 3rd and later failures.
pub const BACKOFF_SECS: [u64; 4] = [60, 300, 1800, 7200];

pub fn backoff_secs(failures: u32) -> u64 {
    BACKOFF_SECS[(failures.max(1) as usize - 1).min(BACKOFF_SECS.len() - 1)]
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Entry {
    pub id: String,
    /// the JSON payload, as it will be sent
    pub payload: String,
    pub app_name: String,
    pub created: u64,
    pub failures: u32,
    /// not before this time (seconds since the epoch)
    pub next_try: u64,
    /// BL3299: the person paused it; it waits until resumed
    #[serde(default)]
    pub paused: bool,
}

pub struct Queue {
    dir: PathBuf,
}

impl Queue {
    pub fn new(dir: impl Into<PathBuf>) -> Queue {
        Queue { dir: dir.into() }
    }

    /// The queue of this computer: `SANKASI_CRASH_QUEUE` or the default folder.
    pub fn system() -> Queue {
        Queue::new(std::env::var_os("SANKASI_CRASH_QUEUE").map(PathBuf::from).unwrap_or_else(|| PathBuf::from(DEFAULT_DIR)))
    }

    pub fn dir(&self) -> &Path {
        &self.dir
    }

    fn path(&self, id: &str) -> PathBuf {
        self.dir.join(format!("{id}.json"))
    }

    /// Every entry, oldest first.
    pub fn entries(&self) -> Vec<Entry> {
        let Ok(rd) = std::fs::read_dir(&self.dir) else { return Vec::new() };
        let mut v: Vec<Entry> = rd.flatten().filter(|e| e.path().extension().is_some_and(|x| x == "json")).filter_map(|e| serde_json::from_str(&std::fs::read_to_string(e.path()).ok()?).ok()).collect();
        v.sort_by(|a, b| a.created.cmp(&b.created).then(a.id.cmp(&b.id)));
        v
    }

    pub fn count(&self) -> usize {
        self.entries().len()
    }

    fn write(&self, e: &Entry) -> std::io::Result<()> {
        std::fs::create_dir_all(&self.dir)?;
        let tmp = self.dir.join(format!(".{}.tmp", e.id));
        std::fs::write(&tmp, serde_json::to_string(e).unwrap_or_default())?;
        std::fs::rename(tmp, self.path(&e.id))
    }

    /// Add a report, due at once; the oldest are dropped beyond 20.
    pub fn enqueue(&self, app_name: &str, payload: &str, now: u64) -> std::io::Result<String> {
        let mut n = 0u32;
        let id = loop {
            let id = format!("{now:012}-{n}");
            if !self.path(&id).exists() {
                break id;
            }
            n += 1;
        };
        self.write(&Entry { id: id.clone(), payload: payload.to_string(), app_name: app_name.to_string(), created: now, failures: 0, next_try: now, paused: false })?;
        let all = self.entries();
        for old in all.iter().take(all.len().saturating_sub(MAX_REPORTS)) {
            let _ = std::fs::remove_file(self.path(&old.id));
        }
        Ok(id)
    }

    /// The entries whose time has come.
    pub fn due(&self, now: u64) -> Vec<Entry> {
        self.entries().into_iter().filter(|e| e.next_try <= now && !e.paused).collect()
    }

    /// An attempt failed: the next one waits the backoff.
    pub fn record_failure(&self, id: &str, now: u64) -> std::io::Result<()> {
        let mut e = self.entries().into_iter().find(|e| e.id == id).ok_or_else(|| std::io::Error::new(std::io::ErrorKind::NotFound, "no such report"))?;
        e.failures += 1;
        e.next_try = now + backoff_secs(e.failures);
        self.write(&e)
    }

    pub fn remove(&self, id: &str) {
        let _ = std::fs::remove_file(self.path(id));
    }

    fn find(&self, id: &str) -> std::io::Result<Entry> {
        self.entries().into_iter().find(|e| e.id == id).ok_or_else(|| std::io::Error::new(std::io::ErrorKind::NotFound, "no such report"))
    }

    /// BL3299 Retry: the report is due now and its backoff starts over (a paused one is let go).
    pub fn retry(&self, id: &str, now: u64) -> std::io::Result<()> {
        let mut e = self.find(id)?;
        e.failures = 0;
        e.next_try = now;
        e.paused = false;
        self.write(&e)
    }

    /// BL3299: pause a report (it is never due) or resume it.
    pub fn set_paused(&self, id: &str, paused: bool) -> std::io::Result<()> {
        let mut e = self.find(id)?;
        e.paused = paused;
        self.write(&e)
    }

    /// BL3299: put a deleted report back as it was (the undo of a delete).
    pub fn restore(&self, e: &Entry) -> std::io::Result<()> {
        self.write(e)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_paused_report_is_never_due_and_retry_starts_the_backoff_over() {
        let d = tempfile::tempdir().unwrap();
        let q = Queue::new(d.path().join("q"));
        let id = q.enqueue("Notes", "{}", 1000).unwrap();
        q.set_paused(&id, true).unwrap();
        assert!(q.due(u64::MAX).is_empty());
        for _ in 0..3 {
            q.record_failure(&id, 2000).unwrap();
        }
        q.retry(&id, 3000).unwrap();
        let e = &q.entries()[0];
        assert_eq!((e.failures, e.next_try, e.paused), (0, 3000, false));
        assert_eq!(q.due(3000).len(), 1);
    }

    #[test]
    fn an_entry_written_before_pausing_existed_still_reads() {
        let d = tempfile::tempdir().unwrap();
        let q = Queue::new(d.path());
        std::fs::write(d.path().join("000000001000-0.json"), r#"{"id":"000000001000-0","payload":"{}","app_name":"Notes","created":1000,"failures":0,"next_try":1000}"#).unwrap();
        assert_eq!(q.entries().len(), 1);
        assert!(!q.entries()[0].paused);
    }

    #[test]
    fn the_backoff_is_1_minute_5_minutes_30_minutes_and_2_hours_at_most() {
        assert_eq!([1, 2, 3, 4, 5, 20].map(backoff_secs), [60, 300, 1800, 7200, 7200, 7200]);
    }

    #[test]
    fn at_most_20_reports_are_kept_and_the_oldest_goes() {
        let d = tempfile::tempdir().unwrap();
        let q = Queue::new(d.path().join("q"));
        for i in 0..23u64 {
            q.enqueue("Notes", &format!("{{\"n\":{i}}}"), 1000 + i).unwrap();
        }
        let e = q.entries();
        assert_eq!(e.len(), 20);
        assert_eq!(e[0].payload, "{\"n\":3}", "the three oldest were dropped");
        assert_eq!(q.count(), 20);
    }

    #[test]
    fn a_failure_defers_the_report_by_the_backoff_and_a_sent_one_leaves() {
        let d = tempfile::tempdir().unwrap();
        let q = Queue::new(d.path());
        let id = q.enqueue("Notes", "{}", 1000).unwrap();
        assert_eq!(q.due(1000).len(), 1);
        q.record_failure(&id, 1000).unwrap();
        assert!(q.due(1059).is_empty() && q.due(1060).len() == 1, "1 minute");
        q.record_failure(&id, 1060).unwrap();
        assert!(q.due(1060 + 299).is_empty() && q.due(1060 + 300).len() == 1, "then 5 minutes");
        q.remove(&id);
        assert_eq!(q.count(), 0);
        assert!(q.record_failure(&id, 5).is_err());
    }

    #[test]
    fn the_queue_survives_a_restart_and_two_reports_in_the_same_second_both_stay() {
        let d = tempfile::tempdir().unwrap();
        Queue::new(d.path()).enqueue("A", "{\"a\":1}", 50).unwrap();
        Queue::new(d.path()).enqueue("B", "{\"b\":1}", 50).unwrap();
        assert_eq!(Queue::new(d.path()).entries().iter().map(|e| e.app_name.clone()).collect::<Vec<_>>(), ["A", "B"]);
    }
}
