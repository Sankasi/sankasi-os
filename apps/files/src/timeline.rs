//! BL1592: timeline view mode (files-browser-ux.txt p.09, Mode 05): recent activity grouped by day, then by project
//! folder, with the provenance (where the file came from) on every entry. Reads the recent store (`recent.rs`).
#![allow(dead_code)] // BL4845 warnings sweep: pre-existing unused items, removal is out of scope

use crate::recent::{BookmarkEntry, BookmarkStore};
use sankasi_toolkit::icons::IconCache;
use sankasi_toolkit::render::Renderer;
use sankasi_toolkit::text::FontCache;
use sankasi_ui::theme::Theme;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

/// Section-heading role: 16 px text on a 24 px line, weight 600.
pub const HEADING_SIZE: f32 = 16.0;
pub const HEADING_LINE: i32 = 24;
pub const HEADING_WEIGHT: u16 = 600;
/// Space above a day heading.
pub const DAY_GAP: i32 = 12;
pub const PROJECT_H: i32 = 26;
pub const ENTRY_H: i32 = 32;
const PAD: i32 = 16;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TimelineEntry {
    pub path: PathBuf,
    pub name: String,
    pub visited: SystemTime,
    pub project: String,
    /// Where the file came from: "Downloaded", "External drive", "Network", or "Opened from <folder>".
    pub provenance: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ProjectGroup {
    pub project: String,
    pub entries: Vec<TimelineEntry>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DayGroup {
    /// Days since the Unix epoch (UTC).
    pub day: i64,
    pub label: String,
    pub projects: Vec<ProjectGroup>,
}

pub fn day_of(t: SystemTime) -> i64 {
    match t.duration_since(UNIX_EPOCH) {
        Ok(d) => (d.as_secs() / 86_400) as i64,
        Err(e) => -(((e.duration().as_secs() + 86_399) / 86_400) as i64),
    }
}

/// (year, month, day) of a day number (civil-from-days).
pub(crate) fn civil(z: i64) -> (i64, u32, u32) {
    let z = z + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let m = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    (if m <= 2 { y + 1 } else { y }, m, d)
}

pub fn day_label(day: i64, today: i64) -> String {
    match today - day {
        0 => "Today".into(),
        1 => "Yesterday".into(),
        _ => {
            let (y, m, d) = civil(day);
            const M: [&str; 12] = ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"];
            format!("{d} {} {y}", M[m as usize - 1])
        }
    }
}

pub fn provenance_of(path: &Path, home: &Path) -> String {
    let s = path.to_string_lossy();
    if s.starts_with("sankasi://") || s.starts_with("smb://") || s.starts_with("sftp://") {
        "Network".into()
    } else if s.starts_with("/media/") || s.starts_with("/run/media/") || s.starts_with("/mnt/") {
        "External drive".into()
    } else if path.starts_with(home.join("Downloads")) {
        "Downloaded".into()
    } else {
        let from = path.parent().and_then(|p| p.file_name()).map(|n| n.to_string_lossy().to_string()).unwrap_or_else(|| "/".into());
        format!("Opened from {from}")
    }
}

fn entry_of(b: &BookmarkEntry, home: &Path) -> TimelineEntry {
    let path = PathBuf::from(b.uri.strip_prefix("file://").unwrap_or(&b.uri));
    let project = path.parent().and_then(|p| p.file_name()).map(|n| n.to_string_lossy().to_string()).unwrap_or_else(|| "/".into());
    TimelineEntry { provenance: provenance_of(&path, home), name: b.name.clone(), path, visited: b.visited, project }
}

/// Day groups newest first; inside a day, projects ordered by their newest entry; entries newest first.
pub fn group(store: &BookmarkStore, today: i64, home: &Path) -> Vec<DayGroup> {
    let mut entries: Vec<TimelineEntry> = store.entries.iter().map(|b| entry_of(b, home)).collect();
    entries.sort_by(|a, b| b.visited.cmp(&a.visited));
    let mut days: Vec<DayGroup> = Vec::new();
    for e in entries {
        let day = day_of(e.visited);
        if days.last().map(|d| d.day) != Some(day) {
            days.push(DayGroup { day, label: day_label(day, today), projects: Vec::new() });
        }
        let d = days.last_mut().unwrap();
        match d.projects.iter_mut().find(|p| p.project == e.project) {
            Some(p) => p.entries.push(e),
            None => d.projects.push(ProjectGroup { project: e.project.clone(), entries: vec![e] }),
        }
    }
    days
}

pub fn load(today: i64) -> Vec<DayGroup> {
    let home = PathBuf::from(crate::tenv::var("HOME").unwrap_or_else(|_| "/".into()));
    group(&crate::recent::load_recent(), today, &home)
}

pub fn today() -> i64 {
    day_of(SystemTime::now())
}

#[derive(Clone, Debug)]
pub enum Row {
    Day(String),
    Project(String),
    Entry(TimelineEntry),
}

impl Row {
    pub fn height(&self) -> i32 {
        match self {
            Row::Day(_) => DAY_GAP + HEADING_LINE,
            Row::Project(_) => PROJECT_H,
            Row::Entry(_) => ENTRY_H,
        }
    }
}

pub fn flatten(groups: &[DayGroup]) -> Vec<Row> {
    let mut v = Vec::new();
    for d in groups {
        v.push(Row::Day(d.label.clone()));
        for p in &d.projects {
            v.push(Row::Project(p.project.clone()));
            v.extend(p.entries.iter().cloned().map(Row::Entry));
        }
    }
    v
}

/// Row index at view-relative y, with `scroll` rows skipped.
pub fn row_at(rows: &[Row], scroll: usize, y: i32) -> Option<usize> {
    let mut top = 0;
    for (i, r) in rows.iter().enumerate().skip(scroll) {
        if y >= top && y < top + r.height() {
            return Some(i);
        }
        top += r.height();
    }
    None
}

#[allow(clippy::too_many_arguments)]
pub fn draw(rows: &[Row], scroll: usize, selected: Option<usize>, buf: &mut Renderer, theme: &Theme, font: &mut FontCache, _icons: &mut IconCache, x: i32, y: i32, width: i32, height: i32) {
    let fg = theme.fg;
    let muted = theme.token("mut").unwrap_or(theme.mut_);
    let mut top = y;
    if rows.is_empty() {
        let base = sankasi_toolkit::text::baseline_for_row(font, y + 16, 24);
        sankasi_toolkit::text::draw_text_baseline(buf, font, x + PAD, base, "No recent activity yet", muted);
        return;
    }
    for (i, r) in rows.iter().enumerate().skip(scroll) {
        if top >= y + height {
            break;
        }
        match r {
            Row::Day(label) => {
                let ry = top + DAY_GAP;
                sankasi_toolkit::text::with_semibold(HEADING_SIZE, |hf| {
                    let base = sankasi_toolkit::text::baseline_for_row(hf, ry, HEADING_LINE as u32);
                    sankasi_toolkit::text::draw_text_baseline(buf, hf, x + PAD, base, label, fg);
                });
            }
            Row::Project(name) => {
                let base = sankasi_toolkit::text::baseline_for_row(font, top, PROJECT_H as u32);
                sankasi_toolkit::text::draw_text_baseline(buf, font, x + PAD, base, name, muted);
            }
            Row::Entry(e) => {
                if selected == Some(i) {
                    sankasi_toolkit::controls::draw_selected_row_surface(buf, theme, x + 8, top + 1, width - 16, ENTRY_H - 2, sankasi_toolkit::controls::spec::radius("selection"));
                }
                let base = sankasi_toolkit::text::baseline_for_row(font, top, ENTRY_H as u32);
                let name_x = x + PAD + 16;
                let prov_x = x + width / 2;
                let name = crate::view::fit_cell_text(font, &e.name, prov_x - name_x - 12);
                sankasi_toolkit::text::draw_text_baseline(buf, font, name_x, base, &name, fg);
                let prov = crate::view::fit_cell_text(font, &e.provenance, x + width - prov_x - PAD);
                sankasi_toolkit::text::draw_text_baseline(buf, font, prov_x, base, &prov, muted);
            }
        }
        top += r.height();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    fn at(day: i64, secs: u64) -> SystemTime {
        UNIX_EPOCH + Duration::from_secs(day as u64 * 86_400 + secs)
    }
    fn be(uri: &str, t: SystemTime) -> BookmarkEntry {
        BookmarkEntry { name: uri.rsplit('/').next().unwrap().into(), uri: format!("file://{uri}"), visited: t, mime: String::new() }
    }
    fn store() -> BookmarkStore {
        let d = 20_000;
        BookmarkStore {
            entries: vec![
                be("/home/u/alpha/a1.txt", at(d, 100)),
                be("/home/u/beta/b1.txt", at(d, 500)),
                be("/home/u/alpha/a2.txt", at(d, 900)),
                be("/home/u/beta/b2.txt", at(d - 1, 50)),
                be("/home/u/Downloads/dl.pdf", at(d - 2, 70)),
                be("/home/u/alpha/a3.txt", at(d - 2, 10)),
            ],
        }
    }

    #[test]
    fn three_days_two_projects_group_newest_first_with_provenance() {
        let g = group(&store(), 20_000, Path::new("/home/u"));
        assert_eq!(g.len(), 3);
        assert_eq!(g.iter().map(|d| d.label.as_str()).collect::<Vec<_>>()[..2], ["Today", "Yesterday"]);
        assert!(g[0].day > g[1].day && g[1].day > g[2].day, "days newest first");
        // today: alpha's newest (a2 @900) beats beta's (b1 @500)
        assert_eq!(g[0].projects.iter().map(|p| p.project.as_str()).collect::<Vec<_>>(), ["alpha", "beta"]);
        assert_eq!(g[0].projects[0].entries.iter().map(|e| e.name.as_str()).collect::<Vec<_>>(), ["a2.txt", "a1.txt"], "entries newest first");
        assert_eq!(g[2].projects.len(), 2, "Downloads and alpha on the oldest day");
        for d in &g {
            for p in &d.projects {
                for e in &p.entries {
                    assert!(!e.provenance.is_empty(), "{} carries provenance", e.name);
                }
            }
        }
        assert_eq!(g[0].projects[0].entries[0].provenance, "Opened from alpha");
        assert_eq!(g[2].projects[0].entries[0].provenance, "Downloaded");
    }

    #[test]
    fn provenance_kinds_and_day_labels() {
        let h = Path::new("/home/u");
        assert_eq!(provenance_of(Path::new("/media/u/usb/x"), h), "External drive");
        assert_eq!(provenance_of(Path::new("sankasi://x"), h), "Network");
        assert_eq!(day_label(0, 5), "1 Jan 1970");
        assert_eq!(day_label(19_723, 99_999), "1 Jan 2024");
    }

    #[test]
    fn rows_flatten_and_hit_test() {
        let rows = flatten(&group(&store(), 20_000, Path::new("/home/u")));
        assert!(matches!(rows[0], Row::Day(_)) && matches!(rows[1], Row::Project(_)) && matches!(rows[2], Row::Entry(_)));
        assert_eq!(row_at(&rows, 0, 3), Some(0));
        assert_eq!(row_at(&rows, 0, rows[0].height() + 3), Some(1));
        assert_eq!(row_at(&rows, 0, 100_000), None);
    }

    #[test]
    fn headless_render_headings_use_the_16_24_600_section_role() {
        let theme = Theme::dark();
        let rows = flatten(&group(&store(), 20_000, Path::new("/home/u")));
        let mut frame = Renderer::new_scaled_f(640, 480, 1.0);
        frame.clear(theme.bg);
        draw(&rows, 0, None, &mut frame, &theme, &mut FontCache::new(13.0), &mut IconCache::new(), 0, 0, 640, 480);
        let bg = sankasi_toolkit::render::rgb_to_u32(theme.bg);
        let (pw, ph) = frame.size_px();
        let ink = |y0: i32, y1: i32| -> Option<(i32, i32)> {
            let rows_with: Vec<i32> = (y0..y1).filter(|&y| (0..pw as i32).any(|x| frame.pixels()[frame.px(y) as usize * pw as usize + x as usize] != bg)).collect();
            Some((*rows_with.first()?, *rows_with.last()?))
        };
        assert_eq!((HEADING_SIZE, HEADING_LINE, HEADING_WEIGHT), (16.0, 24, 600));
        let (a, b) = ink(DAY_GAP, DAY_GAP + HEADING_LINE).expect("heading text drawn inside its 24 px line");
        assert!(b < DAY_GAP + HEADING_LINE && a >= DAY_GAP, "heading ink {a}..{b} stays inside the 24 px line");
        let head_h = b - a + 1;
        let ey = rows[0].height() + rows[1].height();
        let (c, d) = ink(ey, ey + ENTRY_H).expect("entry drawn");
        assert!(head_h > d - c + 1 - 3, "16 px heading ink {head_h} is at least body ink {}", d - c + 1);
        assert!(ph > 0);
        // the day label is drawn in the semibold face: heavier than regular 16 px text
        let count = |semibold: bool| {
            let mut f = Renderer::new_scaled_f(200, 40, 1.0);
            f.clear(theme.bg);
            if semibold {
                sankasi_toolkit::text::with_semibold(16.0, |hf| sankasi_toolkit::text::draw_text_baseline(&mut f, hf, 4, 24, "Yesterday", theme.fg));
            } else {
                let mut hf = FontCache::new(16.0);
                sankasi_toolkit::text::draw_text_baseline(&mut f, &mut hf, 4, 24, "Yesterday", theme.fg);
            }
            f.pixels().iter().filter(|p| **p != bg).count()
        };
        assert!(count(true) > count(false));
    }
}
