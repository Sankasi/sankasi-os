//! BL3299 (docs/design/crash-dialog.md 6): Settings > Privacy > Diagnostics, the crash reports waiting in the queue (`/var/lib/sankasi/crash-queue`):
//! what is read from the queue, retried, paused or deleted (with five seconds to take a delete back) lives here; `panels/diagnostics.rs` draws it.

use sankasi_crash_report::queue::{Entry, Queue, BACKOFF_SECS};
use std::cell::RefCell;

/// How long a deleted report can be taken back.
pub const UNDO_MS: u64 = 5000;

#[allow(dead_code)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Status {
    Queued,
    Uploading,
    Sent,
    Failed,
    Paused,
}

impl Status {
    pub fn label(self) -> &'static str {
        match self {
            Status::Queued => "Queued",
            Status::Uploading => "Uploading\u{2026}",
            Status::Sent => "Sent",
            Status::Failed => "Failed",
            Status::Paused => "Paused",
        }
    }

    /// The retry button shows for a report that gave up or was paused.
    pub fn can_retry(self) -> bool {
        matches!(self, Status::Failed | Status::Paused)
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Row {
    pub id: String,
    pub app_name: String,
    /// unix seconds
    pub created: u64,
    pub status: Status,
}

/// A report that is paused, or whose backoff ran out, shows as such; every other waits.
pub fn status_of(e: &Entry) -> Status {
    if e.paused {
        Status::Paused
    } else if e.failures as usize >= BACKOFF_SECS.len() {
        Status::Failed
    } else {
        Status::Queued
    }
}

#[derive(Default)]
struct State {
    rows: Vec<Row>,
    /// the report just deleted, and when
    undo: Option<(Entry, u64)>,
    queue: Option<Queue>,
    now_ms: Option<u64>,
}

thread_local! {
    static STATE: RefCell<State> = RefCell::new(State::default());
}

fn queue() -> Queue {
    STATE.with(|s| s.borrow().queue.as_ref().map(|q| Queue::new(q.dir())).unwrap_or_else(Queue::system))
}

pub fn now_ms() -> u64 {
    STATE.with(|s| s.borrow().now_ms).unwrap_or_else(|| std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis() as u64).unwrap_or(0))
}

/// Read the queue again (when the pane opens, after every action). Newest first.
pub fn refresh() {
    let mut rows: Vec<Row> = queue().entries().iter().map(|e| Row { id: e.id.clone(), app_name: e.app_name.clone(), created: e.created, status: status_of(e) }).collect();
    rows.reverse();
    rows.truncate(sankasi_crash_report::queue::MAX_REPORTS);
    STATE.with(|s| s.borrow_mut().rows = rows);
}

pub fn rows() -> Vec<Row> {
    STATE.with(|s| s.borrow().rows.clone())
}

/// Immediately try again: the backoff starts over.
pub fn retry(i: usize) -> Result<String, String> {
    let row = rows().get(i).cloned().ok_or("no such report")?;
    queue().retry(&row.id, sankasi_crash_report::now_secs()).map_err(|e| e.to_string())?;
    refresh();
    Ok(format!("retrying the {} report", row.app_name))
}

/// Pause a waiting report, or let a paused one go on.
pub fn toggle_pause(i: usize) -> Result<String, String> {
    let row = rows().get(i).cloned().ok_or("no such report")?;
    let pause = row.status != Status::Paused;
    queue().set_paused(&row.id, pause).map_err(|e| e.to_string())?;
    refresh();
    Ok(format!("{} report {}", row.app_name, if pause { "paused" } else { "resumed" }))
}

/// Delete at once, no confirmation; the report can be taken back for five seconds.
pub fn delete(i: usize) -> Result<String, String> {
    let row = rows().get(i).cloned().ok_or("no such report")?;
    let q = queue();
    let entry = q.entries().into_iter().find(|e| e.id == row.id).ok_or("no such report")?;
    q.remove(&row.id);
    let at = now_ms();
    STATE.with(|s| s.borrow_mut().undo = Some((entry, at)));
    refresh();
    Ok(format!("deleted the {} report", row.app_name))
}

/// The deleted report, while it can still be taken back.
pub fn undo_available() -> Option<String> {
    let now = now_ms();
    STATE.with(|s| s.borrow().undo.as_ref().filter(|(_, at)| now < at + UNDO_MS).map(|(e, _)| e.app_name.clone()))
}

pub fn undo() -> Result<String, String> {
    let now = now_ms();
    let taken = STATE.with(|s| s.borrow_mut().undo.take());
    match taken {
        Some((e, at)) if now < at + UNDO_MS => {
            queue().restore(&e).map_err(|x| x.to_string())?;
            refresh();
            Ok(format!("brought back the {} report", e.app_name))
        }
        _ => Err("too late to take it back".into()),
    }
}

#[cfg(test)]
pub fn use_queue_for_test(dir: &std::path::Path) {
    STATE.with(|s| *s.borrow_mut() = State { queue: Some(Queue::new(dir)), ..State::default() });
}

#[cfg(test)]
pub fn set_now_for_test(ms: u64) {
    STATE.with(|s| s.borrow_mut().now_ms = Some(ms));
}

/// "2026-11-30 14:32" (UTC) from unix seconds.
pub fn format_when(secs: u64) -> String {
    let days = (secs / 86_400) as i64;
    let rem = secs % 86_400;
    // civil from days (Howard Hinnant)
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = if m <= 2 { y + 1 } else { y };
    format!("{y:04}-{m:02}-{d:02} {:02}:{:02}", rem / 3600, (rem % 3600) / 60)
}
