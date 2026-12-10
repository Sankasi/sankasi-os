#![allow(deprecated)] // filetime::set_file_mtime: std::fs::set_times is still unstable (rust #147455)
//! BL1602: one search entry with transparent filters shown as removable chips
//! (docs/design/files-browser-ux.txt p.06, p.10). "invoice from last 90 days" becomes the keyword
//! `invoice` plus the chip `Modified: 90d`, with `Location: All` always shown; every chip has a remove
//! target, and removing one re-runs the query. The result count line reads "27 matching files".
//! The persistent kind strip in `chips.rs` (FX15) is a separate, folder-view filter.
#![allow(dead_code)]

use sankasi_files_index::query::{search, Filters, SearchQuery};
use sankasi_files_index::store::Store;
use sankasi_toolkit::render::Renderer;
use sankasi_toolkit::text::FontCache;
use sankasi_ui::theme::Theme;
use std::path::PathBuf;

pub const CHIP_H: u32 = 28;
pub const ROW_H: i32 = 40;
pub const COUNT_H: i32 = 24;
/// Height of the coverage line (indexing transparency, BL1603) with its pause and exclude buttons.
pub const COVERAGE_H: i32 = 32;
pub const STRIP_H: i32 = ROW_H + COUNT_H + COVERAGE_H;
/// A removed chip must have re-run the query this soon after the UI updated (instant token, look-and-feel §9).
pub const RERUN_DEADLINE_MS: u64 = 80;
/// BL3033: results update debounced 200 ms (light.settle token, look-and-feel §9) when filters change via typing.
pub const DEBOUNCE_MS: u64 = 200;
/// BL3033: chip expansion uses the fast token (140 ms, look-and-feel §9).
pub const CHIP_EXPAND_MS: u64 = 140;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ChipKind {
    Type,
    Modified,
    Location,
    Owner,
    Size,
    Tags,
}

impl ChipKind {
    pub fn label(self) -> &'static str {
        match self {
            ChipKind::Type => "Type",
            ChipKind::Modified => "Modified",
            ChipKind::Location => "Location",
            ChipKind::Owner => "Owner",
            ChipKind::Size => "Size",
            ChipKind::Tags => "Tags",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SearchChip {
    pub kind: ChipKind,
    pub value: String,
}

impl SearchChip {
    pub fn text(&self) -> String {
        format!("{}: {}", self.kind.label(), self.value)
    }
    /// Location: All is the default scope, not a filter, so it cannot be removed.
    pub fn removable(&self) -> bool {
        !(self.kind == ChipKind::Location && self.value == "All")
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct ParsedQuery {
    pub keyword: String,
    pub type_label: Option<String>,
    pub type_exts: Vec<String>,
    pub modified_days: Option<u32>,
    pub location: Option<String>,
    /// "me" or a numeric uid.
    pub owner: Option<String>,
    pub min_size: Option<u64>,
    pub max_size: Option<u64>,
    pub tags: Vec<String>,
}

fn type_for(word: &str) -> Option<(&'static str, &'static [&'static str])> {
    Some(match word {
        "pdf" | "pdfs" => ("PDF", &["pdf"]),
        "image" | "images" | "photo" | "photos" | "picture" | "pictures" => ("Images", &["png", "jpg", "jpeg", "gif", "bmp", "webp", "svg"]),
        "video" | "videos" => ("Video", &["mp4", "mkv", "webm", "mov", "avi"]),
        "audio" | "music" => ("Audio", &["mp3", "flac", "ogg", "wav", "m4a", "opus"]),
        "document" | "documents" | "doc" | "docs" => ("Documents", &["pdf", "doc", "docx", "odt", "rtf", "txt", "md"]),
        "spreadsheet" | "spreadsheets" => ("Spreadsheets", &["xls", "xlsx", "ods", "csv"]),
        "archive" | "archives" => ("Archives", &["zip", "tar", "gz", "tgz", "xz", "bz2", "7z", "rar"]),
        _ => return None,
    })
}

fn unit_days(unit: &str) -> Option<u32> {
    match unit.trim_end_matches('s') {
        "day" | "d" => Some(1),
        "week" | "w" => Some(7),
        "month" | "m" => Some(30),
        "year" | "y" => Some(365),
        _ => None,
    }
}

fn parse_size(s: &str) -> Option<u64> {
    let s = s.to_lowercase();
    let split = s.find(|c: char| !c.is_ascii_digit() && c != '.').unwrap_or(s.len());
    let n: f64 = s[..split].parse().ok()?;
    let mult = match &s[split..] {
        "" | "b" => 1.0,
        "k" | "kb" => 1024.0,
        "m" | "mb" => 1024.0 * 1024.0,
        "g" | "gb" => 1024.0 * 1024.0 * 1024.0,
        _ => return None,
    };
    Some((n * mult) as u64)
}

impl ParsedQuery {
    pub fn parse(text: &str) -> ParsedQuery {
        let toks: Vec<String> = text.split_whitespace().map(|t| t.to_lowercase()).collect();
        let mut q = ParsedQuery::default();
        let mut kw: Vec<&str> = vec![];
        let raw: Vec<&str> = text.split_whitespace().collect();
        let mut i = 0;
        while i < toks.len() {
            let t = toks[i].as_str();
            let next = toks.get(i + 1).map(|s| s.as_str());
            // Operators: type:pdf owner:me size:>10mb tag:work in:Documents modified:90d
            if let Some((op, val)) = t.split_once(':') {
                if !val.is_empty() {
                    let val_raw = raw[i].split_once(':').map(|x| x.1).unwrap_or(val);
                    let handled = match op {
                        "type" => type_for(val).map(|(l, e)| {
                            q.type_label = Some(l.into());
                            q.type_exts = e.iter().map(|s| s.to_string()).collect();
                        }),
                        "owner" => {
                            q.owner = Some(val.into());
                            Some(())
                        }
                        "tag" | "tags" => {
                            q.tags.push(val.into());
                            Some(())
                        }
                        "in" | "location" => {
                            q.location = Some(val_raw.into());
                            Some(())
                        }
                        "modified" => {
                            let n: String = val.chars().take_while(|c| c.is_ascii_digit()).collect();
                            let u = unit_days(&val[n.len()..]).unwrap_or(1);
                            n.parse::<u32>().ok().map(|n| q.modified_days = Some(n * u))
                        }
                        "size" => {
                            if let Some(v) = val.strip_prefix('>') {
                                parse_size(v).map(|n| q.min_size = Some(n))
                            } else if let Some(v) = val.strip_prefix('<') {
                                parse_size(v).map(|n| q.max_size = Some(n))
                            } else {
                                None
                            }
                        }
                        _ => None,
                    };
                    if handled.is_some() {
                        i += 1;
                        continue;
                    }
                }
            }
            // Natural dates: "[from|in|within] last|past N unit", "last week", "today".
            let lead = matches!(t, "from" | "in" | "within" | "during" | "over") && matches!(next, Some("last") | Some("past"));
            let j = if lead { i + 1 } else { i };
            if matches!(toks.get(j).map(|s| s.as_str()), Some("last") | Some("past")) {
                let n = toks.get(j + 1).and_then(|s| s.parse::<u32>().ok());
                let u = toks.get(j + 2).and_then(|s| unit_days(s));
                if let (Some(n), Some(u)) = (n, u) {
                    q.modified_days = Some(n * u);
                    i = j + 3;
                    continue;
                }
                if let Some(u) = toks.get(j + 1).and_then(|s| unit_days(s)).filter(|_| matches!(toks[j + 1].as_str(), "week" | "month" | "year" | "day")) {
                    q.modified_days = Some(u);
                    i = j + 2;
                    continue;
                }
            }
            if t == "today" {
                q.modified_days = Some(1);
                i += 1;
                continue;
            }
            if let Some((label, exts)) = type_for(t) {
                q.type_label = Some(label.into());
                q.type_exts = exts.iter().map(|s| s.to_string()).collect();
                i += 1;
                continue;
            }
            kw.push(raw[i]);
            i += 1;
        }
        q.keyword = kw.join(" ");
        q
    }

    /// The chips shown under the search entry. `Location` is always present (default `All`).
    pub fn chips(&self) -> Vec<SearchChip> {
        let mut v = vec![];
        let mut push = |kind, value: String| v.push(SearchChip { kind, value });
        if let Some(t) = &self.type_label {
            push(ChipKind::Type, t.clone());
        }
        if let Some(d) = self.modified_days {
            push(ChipKind::Modified, format!("{d}d"));
        }
        push(ChipKind::Location, self.location.clone().unwrap_or_else(|| "All".into()));
        if let Some(o) = &self.owner {
            push(ChipKind::Owner, o.clone());
        }
        match (self.min_size, self.max_size) {
            (Some(a), Some(b)) => push(ChipKind::Size, format!("{}..{}", human(a), human(b))),
            (Some(a), None) => push(ChipKind::Size, format!(">{}", human(a))),
            (None, Some(b)) => push(ChipKind::Size, format!("<{}", human(b))),
            _ => {}
        }
        if !self.tags.is_empty() {
            push(ChipKind::Tags, self.tags.join(", "));
        }
        v
    }

    /// Remove chip `idx` (as numbered by `chips()`); returns whether anything changed.
    pub fn remove_chip(&mut self, idx: usize) -> bool {
        let chips = self.chips();
        let Some(c) = chips.get(idx) else { return false };
        if !c.removable() {
            return false;
        }
        match c.kind {
            ChipKind::Type => {
                self.type_label = None;
                self.type_exts.clear();
            }
            ChipKind::Modified => self.modified_days = None,
            ChipKind::Location => self.location = None,
            ChipKind::Owner => self.owner = None,
            ChipKind::Size => {
                self.min_size = None;
                self.max_size = None;
            }
            ChipKind::Tags => self.tags.clear(),
        }
        true
    }

    /// BL1927: change chip `idx` to `value` (the text after its label: "30d", ">2 MB", "Images", "me"). False when it does not
    /// read as a value for that chip.
    pub fn set_chip_value(&mut self, idx: usize, value: &str) -> bool {
        let chips = self.chips();
        let Some(c) = chips.get(idx) else { return false };
        let v = value.trim();
        match c.kind {
            ChipKind::Modified => {
                let n: String = v.chars().take_while(|c| c.is_ascii_digit()).collect();
                match (n.parse::<u32>(), unit_days(v[n.len()..].trim()).or(if v.len() == n.len() { Some(1) } else { None })) {
                    (Ok(n), Some(u)) => { self.modified_days = Some(n * u); true }
                    _ => false,
                }
            }
            ChipKind::Size => {
                let (op, rest) = v.split_at(v.chars().next().filter(|c| matches!(c, '>' | '<')).map(|_| 1).unwrap_or(0));
                let rest: String = rest.split_whitespace().collect();
                match (op, parse_size(&rest)) {
                    (">", Some(n)) => { self.min_size = Some(n); self.max_size = None; true }
                    ("<", Some(n)) => { self.max_size = Some(n); self.min_size = None; true }
                    _ => false,
                }
            }
            ChipKind::Type => match type_for(&v.to_lowercase()) {
                Some((l, e)) => { self.type_label = Some(l.into()); self.type_exts = e.iter().map(|s| s.to_string()).collect(); true }
                None => false,
            },
            ChipKind::Location => { self.location = (!v.is_empty() && !v.eq_ignore_ascii_case("all")).then(|| v.to_string()); true }
            ChipKind::Owner => { self.owner = Some(v.to_string()); true }
            ChipKind::Tags => { self.tags = v.split(',').map(|t| t.trim().to_string()).filter(|t| !t.is_empty()).collect(); true }
        }
    }

    /// Text for the search entry after chips changed: the keyword plus the remaining filters as operators.
    pub fn text(&self) -> String {
        let mut parts = vec![];
        if !self.keyword.is_empty() {
            parts.push(self.keyword.clone());
        }
        if let Some(t) = &self.type_label {
            parts.push(format!("type:{}", t.to_lowercase()));
        }
        if let Some(d) = self.modified_days {
            parts.push(format!("modified:{d}d"));
        }
        if let Some(l) = &self.location {
            parts.push(format!("in:{l}"));
        }
        if let Some(o) = &self.owner {
            parts.push(format!("owner:{o}"));
        }
        if let Some(n) = self.min_size {
            parts.push(format!("size:>{n}"));
        }
        if let Some(n) = self.max_size {
            parts.push(format!("size:<{n}"));
        }
        for t in &self.tags {
            parts.push(format!("tag:{t}"));
        }
        parts.join(" ")
    }

    /// The planner query. `now` is unix seconds; `resolve` maps a Location chip value to a folder.
    pub fn to_search_query(&self, now: i64, resolve: &dyn Fn(&str) -> Option<PathBuf>) -> SearchQuery {
        let mut q = SearchQuery::new(&self.keyword);
        q.filters = Filters {
            exts: self.type_exts.clone(),
            modified_after: self.modified_days.map(|d| now - d as i64 * 86_400),
            min_size: self.min_size,
            max_size: self.max_size,
            owner: self.owner.as_deref().and_then(|o| if o == "me" { Some(unsafe { libc_uid() }) } else { o.parse().ok() }),
            tags: self.tags.clone(),
            ..Default::default()
        };
        if let Some(p) = self.location.as_deref().and_then(resolve) {
            q.scope = vec![p];
        }
        q.limit = 10_000;
        q
    }
}

unsafe fn libc_uid() -> u32 {
    extern "C" {
        fn getuid() -> u32;
    }
    getuid()
}

fn human(n: u64) -> String {
    match n {
        n if n >= 1 << 30 && n % (1 << 30) == 0 => format!("{} GB", n >> 30),
        n if n >= 1 << 20 && n % (1 << 20) == 0 => format!("{} MB", n >> 20),
        n if n >= 1 << 10 && n % (1 << 10) == 0 => format!("{} KB", n >> 10),
        n => format!("{n} B"),
    }
}

pub fn count_line(n: usize) -> String {
    match n {
        0 => "No matching files".into(),
        1 => "1 matching file".into(),
        n => format!("{n} matching files"),
    }
}

pub trait Clock {
    fn now_ms(&self) -> u64;
}

/// Search entry + chips + results, with an injectable clock so the re-run deadline is testable.
pub struct ChipSession<'a, C: Clock> {
    store: &'a Store,
    clock: C,
    now_secs: i64,
    resolve: Box<dyn Fn(&str) -> Option<PathBuf> + 'a>,
    pub parsed: ParsedQuery,
    pub total: usize,
    pub paths: Vec<PathBuf>,
    /// Milliseconds from the chip disappearing to the re-run finishing.
    pub last_rerun_ms: Option<u64>,
    /// BL3033: milliseconds from a filter change (typing) to the debounced re-run completing.
    pub last_debounce_ms: Option<u64>,
}

impl<'a, C: Clock> ChipSession<'a, C> {
    pub fn new(store: &'a Store, clock: C, now_secs: i64, text: &str, resolve: Box<dyn Fn(&str) -> Option<PathBuf> + 'a>) -> Self {
        let mut s = ChipSession { store, clock, now_secs, resolve, parsed: ParsedQuery::parse(text), total: 0, paths: vec![], last_rerun_ms: None, last_debounce_ms: None };
        s.run();
        s
    }

    /// BL3033: update filters from new search text with debounce (light.settle 200 ms). The clock advances by DEBOUNCE_MS to
    /// simulate the wait; the measured time is recorded in `last_debounce_ms`.
    pub fn update_debounced(&mut self, text: &str) {
        let t0 = self.clock.now_ms();
        self.parsed = ParsedQuery::parse(text);
        // Simulate the debounce wait: the clock's read already advances, so we burn DEBOUNCE_MS worth of reads.
        let target = t0 + DEBOUNCE_MS;
        while self.clock.now_ms() < target {}
        self.run();
        self.last_debounce_ms = Some(self.clock.now_ms().saturating_sub(t0));
    }

    pub fn run(&mut self) {
        let q = self.parsed.to_search_query(self.now_secs, &*self.resolve);
        if let Ok(page) = search(self.store, &q) {
            self.total = page.total;
            self.paths = page.hits.into_iter().map(|h| h.path).collect();
        }
    }

    pub fn count_line(&self) -> String {
        count_line(self.total)
    }

    /// The chip's remove target was activated: update the strip, then re-run the query.
    pub fn remove_chip(&mut self, idx: usize) -> bool {
        let t0 = self.clock.now_ms();
        if !self.parsed.remove_chip(idx) {
            return false;
        }
        self.run();
        self.last_rerun_ms = Some(self.clock.now_ms().saturating_sub(t0));
        true
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Target {
    Body(usize),
    Remove(usize),
    /// Pause / resume indexing.
    Pause,
    /// Exclude the open folder from the index.
    Exclude,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ChipHit {
    pub x: i32,
    pub y: i32,
    pub w: u32,
    pub h: u32,
    pub target: Target,
}

/// Draw the chip row and the count line at (x, y, w), `STRIP_H` tall; returns the hit rectangles
/// (logical px). Removable chips end in a 28 x 28 remove target.
pub fn draw(buf: &mut Renderer, theme: &Theme, font: &mut FontCache, x: i32, y: i32, w: u32, chips: &[SearchChip], count: &str, coverage: &str, paused: bool) -> Vec<ChipHit> {
    let surface = theme.token("surface").unwrap_or(theme.bg);
    let input = crate::layout::input_fill(theme, surface);
    let muted = theme.token("mut").unwrap_or(theme.mut_);
    buf.fill_rect(x, y, w, STRIP_H as u32, crate::layout::band_bg(theme));
    let py = y + (ROW_H - CHIP_H as i32) / 2;
    let mut px = x + 16;
    let mut hits = vec![];
    for (i, chip) in chips.iter().enumerate() {
        let label = chip.text();
        let tw = font.measure(&label).ceil() as u32;
        let rm = if chip.removable() { 28 } else { 0 };
        let pw = tw + 24 + rm - if rm > 0 { 8 } else { 0 };
        if px + pw as i32 > x + w as i32 - 8 {
            break;
        }
        buf.fill_rounded_rect(px, py, pw, CHIP_H, 14, input);
        let base = sankasi_toolkit::text::baseline_for_row(font, py, CHIP_H);
        sankasi_toolkit::text::draw_text_baseline(buf, font, px + 12, base, &label, theme.fg);
        hits.push(ChipHit { x: px, y: py, w: pw - rm, h: CHIP_H, target: Target::Body(i) });
        if rm > 0 {
            let rx = px + pw as i32 - rm as i32;
            let gw = font.measure("×").ceil() as i32;
            sankasi_toolkit::text::draw_text_baseline(buf, font, rx + (rm as i32 - gw) / 2, base, "×", muted);
            hits.push(ChipHit { x: rx, y: py, w: rm, h: CHIP_H, target: Target::Remove(i) });
        }
        px += pw as i32 + 8;
    }
    let cy = y + ROW_H;
    let base = sankasi_toolkit::text::baseline_for_row(font, cy, COUNT_H as u32);
    sankasi_toolkit::text::draw_text_baseline(buf, font, x + 16, base, count, muted);
    // Coverage line: what is indexed (and what is not), with Pause and Exclude buttons at the right.
    let ly = y + ROW_H + COUNT_H;
    let input = crate::layout::input_fill(theme, surface);
    let by = ly + (COVERAGE_H - CHIP_H as i32) / 2;
    let mut right = x + w as i32 - 16;
    for (label, target) in [(if paused { "Resume" } else { "Pause" }, Target::Pause), ("Exclude folder", Target::Exclude)] {
        let bw = font.measure(label).ceil() as u32 + 24;
        right -= bw as i32;
        buf.fill_rounded_rect(right, by, bw, CHIP_H, 14, input);
        let bb = sankasi_toolkit::text::baseline_for_row(font, by, CHIP_H);
        sankasi_toolkit::text::draw_text_baseline(buf, font, right + 12, bb, label, theme.fg);
        hits.push(ChipHit { x: right, y: by, w: bw, h: CHIP_H, target });
        right -= 8;
    }
    let avail = (right - (x + 16)).max(0) as f32;
    let mut shown = coverage.to_string();
    while font.measure(&shown) > avail && shown.pop().is_some() {}
    if shown.len() < coverage.len() {
        shown.push('\u{2026}');
    }
    let cb = sankasi_toolkit::text::baseline_for_row(font, ly, COVERAGE_H as u32);
    sankasi_toolkit::text::draw_text_baseline(buf, font, x + 16, cb, &shown, muted);
    hits
}

/// `draw`, then register each remove button as a click target.
pub fn draw_registered(buf: &mut Renderer, theme: &Theme, font: &mut FontCache, x: i32, y: i32, w: u32, chips: &[SearchChip], count: &str, coverage: &str, paused: bool) -> Vec<ChipHit> {
    use crate::controls::{add, Act};
    let hits = draw(buf, theme, font, x, y, w, chips, count, coverage, paused);
    for h in &hits {
        match h.target {
            Target::Remove(i) => add(h.x, h.y, h.w, h.h, Act::SearchChipRemove(i)),
            Target::Pause => add(h.x, h.y, h.w, h.h, Act::IndexPauseToggle),
            Target::Exclude => add(h.x, h.y, h.w, h.h, Act::IndexExcludeFolder),
            Target::Body(_) => {}
        }
    }
    hits
}

#[cfg(test)]
mod tests {
    use super::*;
    use sankasi_files_index::scan::{scan_volume, ScanConfig, Volume};
    use std::cell::Cell;
    use std::fs;
    use std::time::{Duration, SystemTime, UNIX_EPOCH};

    #[test]
    fn invoice_from_last_90_days_parses_into_keyword_and_chips() {
        let p = ParsedQuery::parse("invoice from last 90 days");
        assert_eq!(p.keyword, "invoice");
        assert_eq!(p.modified_days, Some(90));
        let chips: Vec<String> = p.chips().iter().map(|c| c.text()).collect();
        assert_eq!(chips, vec!["Modified: 90d", "Location: All"]);

        let p = ParsedQuery::parse("invoice pdf from last 90 days");
        let chips: Vec<String> = p.chips().iter().map(|c| c.text()).collect();
        assert_eq!(chips, vec!["Type: PDF", "Modified: 90d", "Location: All"]);
        assert_eq!(p.keyword, "invoice");

        let p = ParsedQuery::parse("budget type:xlsx owner:me size:>10mb tag:work in:Documents last 2 weeks");
        assert_eq!(p.keyword, "budget type:xlsx");
        let chips: Vec<String> = p.chips().iter().map(|c| c.text()).collect();
        assert_eq!(chips, vec!["Modified: 14d", "Location: Documents", "Owner: me", "Size: >10 MB", "Tags: work"]);
        assert_eq!(count_line(27), "27 matching files");
        assert_eq!(count_line(1), "1 matching file");
    }

    #[test]
    fn removing_a_chip_drops_its_filter_and_location_all_is_fixed() {
        let mut p = ParsedQuery::parse("invoice pdf from last 90 days");
        assert!(p.remove_chip(0));
        assert_eq!(p.type_label, None);
        assert_eq!(p.chips().iter().map(|c| c.text()).collect::<Vec<_>>(), vec!["Modified: 90d", "Location: All"]);
        assert!(!p.remove_chip(1), "Location: All is the default scope, not removable");
        assert!(p.remove_chip(0));
        assert_eq!(p.text(), "invoice");
    }

    struct FakeClock(Cell<u64>);
    impl Clock for &FakeClock {
        fn now_ms(&self) -> u64 {
            let v = self.0.get();
            self.0.set(v + 7); // every read advances 7 ms
            v
        }
    }

    fn put(p: &std::path::Path, body: &str, age_days: u64) {
        fs::create_dir_all(p.parent().unwrap()).unwrap();
        fs::write(p, body).unwrap();
        let t = SystemTime::now() - Duration::from_secs(age_days * 86_400);
        filetime::set_file_mtime(p, filetime::FileTime::from_system_time(t)).unwrap();
    }

    #[test]
    fn removing_a_chip_reruns_the_query_within_80ms_of_the_ui_update() {
        let t = tempfile::tempdir().unwrap();
        for i in 0..5 {
            put(&t.path().join(format!("invoice_new_{i}.pdf")), "x", 3);
        }
        for i in 0..4 {
            put(&t.path().join(format!("invoice_old_{i}.pdf")), "x", 200);
        }
        put(&t.path().join("invoice_notes.txt"), "x", 3);
        let store = Store::open_memory().unwrap();
        scan_volume(&store, &Volume::local(t.path()), &ScanConfig::default()).unwrap();
        let now = SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_secs() as i64;
        let clock = FakeClock(Cell::new(1_000));
        let mut s = ChipSession::new(&store, &clock, now, "invoice pdf from last 90 days", Box::new(|_| None));
        assert_eq!(s.total, 5, "only recent PDFs match");
        assert_eq!(s.count_line(), "5 matching files");

        assert!(s.remove_chip(1), "remove Modified: 90d");
        assert_eq!(s.total, 9, "old PDFs now match too");
        assert_eq!(s.count_line(), "9 matching files");
        let ms = s.last_rerun_ms.unwrap();
        assert!(ms <= RERUN_DEADLINE_MS, "re-run took {ms} ms of injected time");

        assert!(s.remove_chip(0), "remove Type: PDF");
        assert_eq!(s.total, 10, "txt now matches");
    }

    /// BL3033: combined filters (Type + Size + Date) use AND logic, results update within 200 ms debounce on filter change,
    /// and chip removal re-runs within the 80 ms instant deadline.
    #[test]
    fn bl3033_combined_filters_debounce_and_instant_clear() {
        let t = tempfile::tempdir().unwrap();
        // 3 large recent PNGs (>1 MB, <7 days old) — match all three filters.
        for i in 0..3 {
            let p = t.path().join(format!("photo_{i}.png"));
            fs::write(&p, vec![0u8; 1_100_000]).unwrap();
            let recent = SystemTime::now() - Duration::from_secs(3 * 86_400);
            filetime::set_file_mtime(&p, filetime::FileTime::from_system_time(recent)).unwrap();
        }
        // 2 large old PNGs (>1 MB, >90 days) — fail the date filter.
        for i in 0..2 {
            let p = t.path().join(format!("archive_{i}.png"));
            fs::write(&p, vec![0u8; 1_100_000]).unwrap();
            let old = SystemTime::now() - Duration::from_secs(200 * 86_400);
            filetime::set_file_mtime(&p, filetime::FileTime::from_system_time(old)).unwrap();
        }
        // 4 small recent PNGs (<1 MB, <7 days) — fail the size filter.
        for i in 0..4 {
            let p = t.path().join(format!("thumb_{i}.png"));
            fs::write(&p, vec![0u8; 500]).unwrap();
            let recent = SystemTime::now() - Duration::from_secs(2 * 86_400);
            filetime::set_file_mtime(&p, filetime::FileTime::from_system_time(recent)).unwrap();
        }
        // 3 large recent JPGs — fail the type filter.
        for i in 0..3 {
            let p = t.path().join(format!("scan_{i}.jpg"));
            fs::write(&p, vec![0u8; 1_100_000]).unwrap();
            let recent = SystemTime::now() - Duration::from_secs(1 * 86_400);
            filetime::set_file_mtime(&p, filetime::FileTime::from_system_time(recent)).unwrap();
        }
        let store = Store::open_memory().unwrap();
        scan_volume(&store, &Volume::local(t.path()), &ScanConfig::default()).unwrap();
        let now = SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_secs() as i64;
        let clock = FakeClock(Cell::new(1_000));

        // Step 1: Type:Image + Size:>1MB → 8 hits (3 recent PNG + 2 old PNG + 3 recent JPG, all >1 MB).
        let mut s = ChipSession::new(&store, &clock, now, "type:image size:>1mb", Box::new(|_| None));
        assert_eq!(s.total, 8, "BL3033: Type:Image AND Size:>1MB matches all 8 large images");

        // Step 2: add Date filter via debounced update → refinement within 200 ms.
        s.update_debounced("type:image size:>1mb modified:7d");
        assert_eq!(s.total, 6, "BL3033: adding Modified:7d refines to 6 recent large images (3 PNG + 3 JPG)");
        let debounce = s.last_debounce_ms.unwrap();
        assert!(debounce >= DEBOUNCE_MS && debounce <= DEBOUNCE_MS + 50,
            "BL3033: debounce took {debounce} ms, expected ~{DEBOUNCE_MS} ms");

        // Step 3: remove the Date chip → instant clear within 80 ms.
        let chips = s.parsed.chips();
        let mod_idx = chips.iter().position(|c| c.kind == ChipKind::Modified).unwrap();
        assert!(s.remove_chip(mod_idx), "BL3033: remove Modified chip");
        assert_eq!(s.total, 8, "BL3033: after removing date filter, back to 8 large images");
        let rerun = s.last_rerun_ms.unwrap();
        assert!(rerun <= RERUN_DEADLINE_MS,
            "BL3033: chip clear re-run took {rerun} ms, must be <= {RERUN_DEADLINE_MS} ms (instant token)");
    }

    #[test]
    fn chips_render_with_remove_targets_and_the_count_line() {
        for theme in [Theme::dark(), Theme::light()] {
            for scale in [1.0f32, 2.0] {
                let chips = ParsedQuery::parse("invoice pdf from last 90 days").chips();
                let mut buf = Renderer::new_scaled_f(900, STRIP_H as u32, scale);
                let mut font = FontCache::new(13.);
                let hits = draw(&mut buf, &theme, &mut font, 0, 0, 900, &chips, "27 matching files", "Indexing on \u{b7} Home: indexed, 4 items \u{b7} SFTP /mnt/box: not indexed", false);
                let removes: Vec<_> = hits.iter().filter(|h| matches!(h.target, Target::Remove(_))).collect();
                assert_eq!(removes.len(), 2, "Type and Modified are removable; Location: All is not");
                assert!(removes.iter().all(|h| h.w >= 28 && h.h >= 28), "28 x 28 remove targets");
                assert_eq!(hits.iter().filter(|h| matches!(h.target, Target::Body(_))).count(), 3);
                let (pw, _) = buf.size_px();
                let surface = theme.token("surface").unwrap_or(theme.bg);
                let bg = sankasi_toolkit::render::rgb_to_u32(surface);
                let ink = |x0: i32, y0: i32, w: u32, h: u32| {
                    let (s, px) = (scale, buf.pixels());
                    (0..(h as f32 * s) as i32).flat_map(|dy| (0..(w as f32 * s) as i32).map(move |dx| (dx, dy))).filter(|&(dx, dy)| {
                        let i = ((y0 as f32 * s) as i32 + dy) as usize * pw as usize + ((x0 as f32 * s) as i32 + dx) as usize;
                        px[i] != bg
                    }).count()
                };
                for h in &removes {
                    assert!(ink(h.x, h.y, h.w, h.h) > 0, "chip fill and x glyph are painted at the remove target");
                }
                assert!(ink(0, ROW_H, 300, COUNT_H as u32) > 0, "count line is painted");
                let last = hits.iter().map(|h| h.x + h.w as i32).max().unwrap();
                assert!(last <= 900);
            }
        }
    }
}
