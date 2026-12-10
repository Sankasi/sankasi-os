//! The Logs Viewer's state: what the journal gave, the filters, the sort, the app selection, the permission state, the export.
//! The journal is read on a thread of its own (the loading state of docs/design/logs-viewer.md section 5 is what the window shows meanwhile).
#![allow(dead_code)] // BL4845 warnings sweep: pre-existing unused items, removal is out of scope

use sankasi_logs::journal::{access, journalctl_args, AppMatch, JournalAccess, JournalError, JournalQuery, JournalSource, Journalctl, PkexecJournalctl};
use sankasi_logs::{apply_filter, export, ExportFormat, LogEntry, LogFilter, Priority};
use sankasi_logs_viewer::{detect_marker, AppLogEntry, GutterMarker, LogRetention, DEFAULT_LINE_LIMIT};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{channel, Receiver, TryRecvError};
use std::sync::Arc;

/// The newest entries read for the table.
pub const TABLE_LINES: usize = 5000;
/// "Open Full Log" reads this many (the line limit removed; the journal is bounded by its own retention).
pub const FULL_LOG_LINES: usize = 200_000;
/// Follow: the journal is read again this often.
pub const FOLLOW_MS: u64 = 2000;
/// The time-range menu (docs/design/logs-viewer.md section 2): label and how far back, in seconds. The last, Custom, opens a date-range dialog.
pub const TIME_RANGES: [(&str, Option<u64>); 6] = [("Last 5 min", Some(300)), ("Last 15 min", Some(900)), ("Last hour", Some(3600)), ("Last 24 h", Some(86_400)), ("Last 7 days", Some(604_800)), ("Custom\u{2026}", None)];
/// The range on opening.
pub const DEFAULT_RANGE: usize = 3;
/// The index of Custom in [`TIME_RANGES`].
pub const CUSTOM_RANGE: usize = 5;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Col {
    Time,
    Priority,
    Source,
    Message,
}

/// What the person may see of the journal and what was chosen about it (docs/design/logs-viewer.md section 6).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Perm {
    /// the system journal is readable (a member of adm or systemd-journal, root, or after "Unlock System Logs")
    System,
    /// the permission block is up: choose the user journal only, or unlock the system's
    Prompt,
    /// "Show User Journal Only" was chosen: the session's own entries
    UserOnly,
}

/// The apps of the selector, from the installed .desktop files: display name, unit, desktop id.
pub fn apps_from(found: &[sankasi_app_discovery::DiscoveredApp]) -> Vec<AppLogEntry> {
    let mut v: Vec<AppLogEntry> = found
        .iter()
        .filter(|a| !a.app_id.is_empty())
        .map(|a| {
            let stem = a.app_id.trim_end_matches(".desktop");
            AppLogEntry::new(if a.name.is_empty() { stem.to_string() } else { a.name.clone() }, format!("{stem}.service"), format!("{stem}.desktop"))
        })
        .collect();
    v.sort_by(|a, b| a.display_name.to_lowercase().cmp(&b.display_name.to_lowercase()));
    v.dedup_by(|a, b| a.unit_name == b.unit_name);
    v
}

type Reply = Result<Vec<LogEntry>, JournalError>;

pub struct LogsModel {
    source: Arc<dyn JournalSource>,
    /// the source after "Unlock System Logs"
    elevated: Arc<dyn JournalSource>,
    clock: Arc<dyn Fn() -> u64 + Send + Sync>,
    /// the entries read, oldest first
    pub entries: Vec<LogEntry>,
    pub filter: LogFilter,
    /// index into [`TIME_RANGES`]
    pub range: usize,
    pub apps: Vec<AppLogEntry>,
    /// the app selected in the selector (None: All Apps)
    pub app: Option<usize>,
    /// "Open Full Log": the line limit of the app view removed
    pub full_log: bool,
    /// the Follow toggle
    pub follow: bool,
    pub retention: LogRetention,
    pub perm: Perm,
    /// BL3540: the applied custom range, microseconds since the epoch: from the start of the first day to the end of the last.
    pub custom_bounds: Option<(u64, u64)>,
    /// BL3540: custom date-range dialog state.
    pub custom_range: crate::bl3540_leftovers::CustomDateRange,
    /// BL3540: export save dialog state.
    pub export_dialog: crate::bl3540_leftovers::ExportSaveDialog,
    /// BL3540: detail pane vertical scroll state.
    pub detail_scroll: crate::bl3540_leftovers::DetailScroll,
    /// why the journal could not be read
    pub error: Option<String>,
    /// the sort column and its direction (default: Time, newest first)
    pub sort: (Col, bool),
    /// the selected row of [`LogsModel::view`]; the detail pane is open while one is selected
    pub selected: Option<usize>,
    /// the first visible row
    pub scroll: usize,
    /// a line for the person (export done, ...)
    pub notice: Option<String>,
    /// a read is running
    pub loading: bool,
    /// reads go through polkit's prompt ("Unlock System Logs" was chosen)
    use_elevated: bool,
    pending: Option<Receiver<(u64, Reply)>>,
    /// bumped by every read started: an older answer is dropped
    generation: u64,
    /// BL4488: the Source column width in logical px (resizable via drag handle between Source and Message headers).
    /// Default matches COLS[2]; clamped at runtime to keep Message ≥ 120 px.
    pub source_w: i32,
}

impl LogsModel {
    pub fn new(source: Arc<dyn JournalSource>, elevated: Arc<dyn JournalSource>, apps: Vec<AppLogEntry>, access: JournalAccess, clock: Arc<dyn Fn() -> u64 + Send + Sync>) -> LogsModel {
        LogsModel {
            source,
            elevated,
            clock,
            entries: Vec::new(),
            filter: LogFilter::default(),
            range: DEFAULT_RANGE,
            apps,
            app: None,
            full_log: false,
            follow: false,
            retention: LogRetention::default(),
            custom_bounds: None,
            custom_range: crate::bl3540_leftovers::CustomDateRange::new(),
            export_dialog: crate::bl3540_leftovers::ExportSaveDialog::new(),
            detail_scroll: crate::bl3540_leftovers::DetailScroll::new(),
            perm: if access == JournalAccess::Full { Perm::System } else { Perm::Prompt },
            error: None,
            sort: (Col::Time, false),
            selected: None,
            scroll: 0,
            notice: None,
            loading: false,
            source_w: crate::ui::COLS[2],
            use_elevated: false,
            pending: None,
            generation: 0,
        }
    }

    /// The real one: journalctl (and pkexec journalctl to unlock), the installed apps, this person's access, the system clock, the retention of the config file.
    pub fn system() -> LogsModel {
        let mut m = LogsModel::new(
            Arc::new(Journalctl),
            Arc::new(PkexecJournalctl),
            apps_from(&sankasi_app_discovery::all_apps()),
            access(),
            Arc::new(|| std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_micros() as u64).unwrap_or(0)),
        );
        m.retention = load_retention(&config_path());
        m
    }

    pub fn now_us(&self) -> u64 {
        (self.clock)()
    }

    fn range_since_us(&self) -> Option<u64> {
        if self.range == CUSTOM_RANGE {
            return self.custom_bounds.map(|b| b.0);
        }
        TIME_RANGES.get(self.range).and_then(|r| r.1).map(|s| self.now_us().saturating_sub(s * 1_000_000))
    }

    fn query(&self) -> JournalQuery {
        let app = self.app.and_then(|i| self.apps.get(i)).map(|a| AppMatch::from_unit(&a.unit_name));
        // an app's view keeps what its retention keeps (the later of that and the time range)
        let retention = app.as_ref().map(|_| self.now_us().saturating_sub(self.retention.days * 86_400 * 1_000_000));
        let since_us = match (self.range_since_us(), retention) {
            (Some(a), Some(b)) => Some(a.max(b)),
            (a, b) => a.or(b),
        };
        let until_us = if self.range == CUSTOM_RANGE { self.custom_bounds.map(|b| b.1) } else { None };
        JournalQuery { lines: if self.full_log && app.is_some() { FULL_LOG_LINES } else { TABLE_LINES }, app, since_us, until_us }
    }

    /// The `journalctl` arguments of the next read (tests).
    pub fn query_args(&self) -> Vec<String> {
        journalctl_args(&self.query())
    }

    fn active_source(&self) -> Arc<dyn JournalSource> {
        if self.use_elevated {
            self.elevated.clone()
        } else {
            self.source.clone()
        }
    }

    /// Start reading the journal on a thread; [`LogsModel::poll`] collects the answer.
    pub fn start_refresh(&mut self) {
        self.generation += 1;
        let (gen, q, src) = (self.generation, self.query(), self.active_source());
        let (tx, rx) = channel();
        self.pending = Some(rx);
        self.loading = true;
        std::thread::spawn(move || {
            let _ = tx.send((gen, src.read(&q)));
        });
    }

    /// Take the answer of the running read, if it came. True when the table changed.
    pub fn poll(&mut self) -> bool {
        let Some(rx) = &self.pending else { return false };
        match rx.try_recv() {
            Ok((gen, reply)) if gen == self.generation => {
                self.pending = None;
                self.loading = false;
                self.apply(reply);
                true
            }
            Ok(_) => false,
            Err(TryRecvError::Empty) => false,
            Err(TryRecvError::Disconnected) => {
                self.pending = None;
                self.loading = false;
                self.error = Some("The journal could not be read".into());
                true
            }
        }
    }

    /// Read the journal now and wait for it (tests, and the first frame of a headless run).
    pub fn refresh(&mut self) {
        self.start_refresh();
        while self.loading {
            if !self.poll() {
                std::thread::sleep(std::time::Duration::from_millis(1));
            }
        }
    }

    fn apply(&mut self, reply: Reply) {
        let keep = self.selected.and_then(|i| self.view().get(i).map(|e| (e.timestamp_us, e.message.clone())));
        match reply {
            Ok(v) => {
                self.entries = v;
                self.error = None;
            }
            Err(JournalError::Denied) => {
                // "Unlock System Logs" was dismissed or refused: the block stays up
                self.error = None;
                self.perm = Perm::Prompt;
                self.use_elevated = false;
            }
            Err(e) => self.error = Some(e.to_string()),
        }
        self.selected = keep.and_then(|(t, m)| self.view().iter().position(|e| e.timestamp_us == t && e.message == m));
        if self.follow {
            self.scroll = if self.sort == (Col::Time, false) { 0 } else { usize::MAX };
        }
        self.clamp_scroll(usize::MAX);
    }

    /// "Show User Journal Only".
    pub fn choose_user_only(&mut self) {
        if self.perm == Perm::Prompt {
            self.perm = Perm::UserOnly;
        }
    }

    /// "Unlock System Logs": the read is made through polkit's prompt; refused or dismissed, the block stays.
    pub fn unlock_system(&mut self) {
        if self.perm != Perm::System {
            self.perm = Perm::System;
            self.use_elevated = true;
            self.start_refresh();
        }
    }

    /// The filter with the time range resolved against the clock.
    fn effective_filter(&self) -> LogFilter {
        let mut f = self.filter.clone();
        if let Some(since) = self.range_since_us() {
            f.start_us = Some(since);
        }
        f
    }

    /// The rows of the table in the chosen sort (default newest first): the entries that pass the filters; an app's view is also limited to
    /// its newest 1000 lines until the full log is opened.
    pub fn view(&self) -> Vec<LogEntry> {
        let mut v = apply_filter(&self.entries, &self.effective_filter());
        v.sort_by_key(|e| std::cmp::Reverse(e.timestamp_us));
        if self.app.is_some() && !self.full_log && v.len() > DEFAULT_LINE_LIMIT {
            v.truncate(DEFAULT_LINE_LIMIT);
        }
        let (col, asc) = self.sort;
        match col {
            Col::Time => v.sort_by_key(|e| e.timestamp_us),
            Col::Priority => v.sort_by_key(|e| e.priority as u8),
            Col::Source => v.sort_by(|a, b| a.source.to_lowercase().cmp(&b.source.to_lowercase())),
            Col::Message => v.sort_by(|a, b| a.message.to_lowercase().cmp(&b.message.to_lowercase())),
        }
        if (col == Col::Time && !asc) || (col != Col::Time && !asc) {
            v.reverse();
        }
        v
    }

    /// A click on a column header: a new column sorts ascending (Time: newest first, its default), the same column flips.
    pub fn sort_by(&mut self, col: Col) {
        self.sort = if self.sort.0 == col { (col, !self.sort.1) } else { (col, col != Col::Time) };
        self.selected = None;
        self.scroll = 0;
    }

    /// The gutter bar of a row: only an app's view has them.
    pub fn marker(&self, e: &LogEntry) -> GutterMarker {
        if self.app.is_some() {
            detect_marker(&e.message)
        } else {
            GutterMarker::None
        }
    }

    /// The Priority segments: Some(level) shows it and every more severe one; clicking the selected one shows all again.
    pub fn set_level(&mut self, p: Option<Priority>) {
        self.filter.at_or_above = if self.filter.at_or_above == p { None } else { p };
        self.reset_view();
    }

    /// BL4448: the Level menu's choice: exactly this threshold (None: every level), never a toggle.
    pub fn set_level_exact(&mut self, p: Option<Priority>) {
        self.filter.at_or_above = if p == Some(Priority::Debug) { None } else { p };
        self.reset_view();
    }

    pub fn set_search(&mut self, s: &str) {
        self.filter.search = (!s.is_empty()).then(|| s.to_string());
        self.reset_view();
    }

    /// A time range from the menu; switching it reads the journal again (the loading state shows). Custom is not a preset.
    pub fn set_range(&mut self, i: usize) {
        if i == CUSTOM_RANGE {
            // BL3540: open the custom date-range dialog instead of showing a stub notice.
            self.custom_range.open_dialog();
            return;
        }
        self.range = i.min(TIME_RANGES.len() - 1);
        self.reset_view();
        self.start_refresh();
    }

    /// Select an app (None: All Apps): its unit and its processes are asked of the journal.
    pub fn select_app(&mut self, app: Option<usize>) {
        self.app = app.filter(|i| *i < self.apps.len());
        self.full_log = false;
        self.reset_view();
        self.start_refresh();
    }

    /// "Open Full Log".
    pub fn open_full_log(&mut self) {
        if self.app.is_some() && !self.full_log {
            self.full_log = true;
            self.start_refresh();
        }
    }

    fn reset_view(&mut self) {
        self.selected = None;
        self.scroll = 0;
    }

    pub fn select(&mut self, i: Option<usize>) {
        let n = self.view().len();
        let was = self.selected;
        self.selected = i.filter(|i| *i < n);
        if self.selected != was {
            self.detail_scroll.reset();
        }
    }

    /// The label of the time-range trigger: the preset, or the applied custom range.
    pub fn range_label(&self) -> String {
        match (self.range == CUSTOM_RANGE, &self.custom_bounds) {
            (true, Some((a, b))) => format!("{} to {}", crate::bl3540_leftovers::us_to_date(*a), crate::bl3540_leftovers::us_to_date(*b)),
            _ => TIME_RANGES[self.range].0.to_string(),
        }
    }

    /// The Custom dialog's Apply: "YYYY-MM-DD" start and end (both days included, UTC) become the range and the journal is read again.
    pub fn apply_custom_range(&mut self) -> Result<(), String> {
        let (s, e) = self.custom_range.apply().ok_or("Enter both dates as YYYY-MM-DD")?;
        let start = crate::bl3540_leftovers::date_to_us(&s).ok_or("Enter both dates as YYYY-MM-DD")?;
        let end = crate::bl3540_leftovers::date_to_us(&e).ok_or("Enter both dates as YYYY-MM-DD")? + 86_400_000_000 - 1_000_000;
        if start > end {
            self.custom_range.open = true;
            return Err("The start date is after the end date".into());
        }
        self.custom_bounds = Some((start, end));
        self.range = CUSTOM_RANGE;
        self.reset_view();
        self.start_refresh();
        Ok(())
    }

    /// The Export dialog's Save: the filtered view, oldest first, to `path` in `format`.
    pub fn export_as(&mut self, path: &Path, format: ExportFormat) -> Result<usize, String> {
        let mut rows = self.view();
        rows.sort_by_key(|e| e.timestamp_us);
        let body = export(&rows, format)?;
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir).map_err(|e| format!("Could not create {}: {e}", dir.display()))?;
        }
        std::fs::write(path, body).map_err(|e| format!("Could not write {}: {e}", path.display()))?;
        self.notice = Some(format!("Saved {} entries to {}", rows.len(), path.display()));
        Ok(rows.len())
    }

    pub fn move_selection(&mut self, delta: i32, page: usize) {
        let n = self.view().len();
        if n == 0 {
            return;
        }
        let cur = self.selected.map_or(if delta > 0 { -1 } else { n as i32 }, |i| i as i32);
        let next = (cur + delta).clamp(0, n as i32 - 1) as usize;
        self.selected = Some(next);
        if next < self.scroll {
            self.scroll = next;
        } else if next >= self.scroll + page.max(1) {
            self.scroll = next + 1 - page.max(1);
        }
    }

    pub fn clamp_scroll(&mut self, page: usize) {
        let n = self.view().len();
        let page = if page == usize::MAX { 1 } else { page };
        self.scroll = self.scroll.min(n.saturating_sub(page));
    }

    pub fn scroll_by(&mut self, rows: i32, page: usize) {
        let n = self.view().len();
        let max = n.saturating_sub(page.max(1)) as i32;
        self.scroll = (self.scroll as i32 + rows).clamp(0, max.max(0)) as usize;
    }

    /// Save the filtered view as text or JSON in `dir`: (the file, the number of entries). The view is saved oldest first.
    pub fn export_to(&mut self, dir: &Path, format: ExportFormat) -> Result<(PathBuf, usize), String> {
        let mut rows = self.view();
        rows.sort_by_key(|e| e.timestamp_us);
        let body = export(&rows, format)?;
        std::fs::create_dir_all(dir).map_err(|e| format!("Could not create {}: {e}", dir.display()))?;
        let name = format!("logs-{}.{}", sankasi_logs::journal::iso8601(self.now_us()).replace(':', "-"), if format == ExportFormat::Json { "json" } else { "txt" });
        let path = dir.join(name);
        std::fs::write(&path, body).map_err(|e| format!("Could not write {}: {e}", path.display()))?;
        self.notice = Some(format!("Saved {} entries to {}", rows.len(), path.display()));
        Ok((path, rows.len()))
    }
}

/// Where exports go: `$XDG_DOWNLOAD_DIR`, else `~/Downloads`.
pub fn export_dir() -> PathBuf {
    std::env::var_os("XDG_DOWNLOAD_DIR").map(PathBuf::from).unwrap_or_else(|| PathBuf::from(std::env::var_os("HOME").unwrap_or_else(|| "/tmp".into())).join("Downloads"))
}

/// `$XDG_CONFIG_HOME/sankasi/logs-viewer.json`: `{"retention_days": 7}` (Settings writes it).
pub fn config_path() -> PathBuf {
    let base = std::env::var_os("XDG_CONFIG_HOME").map(PathBuf::from).unwrap_or_else(|| PathBuf::from(std::env::var_os("HOME").unwrap_or_else(|| "/tmp".into())).join(".config"));
    base.join("sankasi").join("logs-viewer.json")
}

pub fn load_retention(path: &Path) -> LogRetention {
    let days = std::fs::read_to_string(path).ok().and_then(|t| serde_json::from_str::<serde_json::Value>(&t).ok()).and_then(|v| v["retention_days"].as_u64());
    match days.map(|d| LogRetention { days: d }) {
        Some(r) if r.is_valid() => r,
        _ => LogRetention::default(),
    }
}
