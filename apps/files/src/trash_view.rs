//! BL2632: the Trash view (docs/design/files-ql-trash-props-archive.md section 2): the details table with the Trash's
//! columns. Name, Original location (flex, minimum 200 px, the path cut at its start so the folder you came from stays
//! visible, the full path in a tooltip after 400 ms), Deleted (140 px, "2 hours ago" for a week, then the date) and Size
//! (80 px, right aligned). Headings are the overline role at 28 px and sort on a click; rows are 28 px with the hover
//! fill, and the selected row has the selected fill and a 3 px accent marker on its left edge.

use crate::controls::Act;
use crate::details::Column;
use crate::model::Entry;
use crate::trash_service::TrashRow;
use sankasi_toolkit::icons::IconCache;
use sankasi_toolkit::render::Renderer;
use sankasi_toolkit::text::FontCache;
use sankasi_ui::theme::Theme;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant, SystemTime};

pub const HEADER_H: i32 = 28;
pub const ROW_H: i32 = 28;
pub const DELETED_W: i32 = 140;
pub const SIZE_W: i32 = 80;
pub const ORIGINAL_MIN: i32 = 200;
/// BL10062: the Original location column is 160 px; Name takes what is left.
pub const ORIGINAL_W: i32 = 160;
pub const MARKER_W: i32 = 3;
/// How long the pointer rests on an Original location cell before the full path shows.
pub const TOOLTIP_DELAY_MS: u128 = 400;
const PAD: i32 = 16;
/// Deleted shows a relative time up to this age, then the date.
pub const RELATIVE_FOR: Duration = Duration::from_secs(7 * 86_400);
/// The rows are re-read from the .trashinfo files at most this often (the folder length also triggers a re-read).
const REFRESH: Duration = Duration::from_secs(2);

thread_local! {
    /// BL10062: the entry indices of the whole selection (Put Back works on all of them, so all of them are filled).
    static MARKED: std::cell::RefCell<Vec<usize>> = const { std::cell::RefCell::new(Vec::new()) };
}

/// BL10062: the frame tells the table the selection before it is drawn.
pub fn set_marked(indices: &[usize]) {
    MARKED.with(|m| *m.borrow_mut() = indices.to_vec());
}

/// The Trash rows the table shows, keyed by the path of the trashed item.
pub struct TrashData {
    rows: HashMap<PathBuf, TrashRow>,
    count: usize,
    at: Instant,
}

impl TrashData {
    pub fn load(base: &Path) -> Self {
        let rows: HashMap<PathBuf, TrashRow> = crate::trash_service::rows(base).into_iter().map(|r| (r.trash_path.clone(), r)).collect();
        Self { count: rows.len(), rows, at: Instant::now() }
    }
    pub fn stale(&self, entries: usize) -> bool {
        self.count != entries || self.at.elapsed() > REFRESH
    }
    pub fn row(&self, p: &Path) -> Option<&TrashRow> {
        self.rows.get(p)
    }
}

/// "Just now", "5 minutes ago", "2 hours ago", "3 days ago"; the date ("2026-11-12") for more than 7 days; empty when unknown.
pub fn deleted_text(now: SystemTime, then: Option<SystemTime>) -> String {
    let Some(then) = then else { return String::new() };
    let age = now.duration_since(then).unwrap_or_default();
    let plural = |n: u64, unit: &str| if n == 1 { format!("1 {unit} ago") } else { format!("{n} {unit}s ago") };
    if age > RELATIVE_FOR {
        crate::trash_service::format_deletion_date(then).chars().take(10).collect()
    } else if age.as_secs() < 60 {
        "Just now".into()
    } else if age.as_secs() < 3600 {
        plural(age.as_secs() / 60, "minute")
    } else if age.as_secs() < 86_400 {
        plural(age.as_secs() / 3600, "hour")
    } else {
        plural(age.as_secs() / 86_400, "day")
    }
}

/// `text` cut at its start so the end of the path stays: "/home/a/Projects/Atlas" becomes "/\u{2026}/Projects/Atlas" (whole
/// folders are dropped from the left first); a last folder that alone is too long loses its own start.
pub fn start_ellipsis(text: &str, max_w: i32, measure: &dyn Fn(&str) -> i32) -> String {
    if measure(text) <= max_w {
        return text.to_string();
    }
    let parts: Vec<&str> = text.split('/').filter(|p| !p.is_empty()).collect();
    for keep in (1..parts.len()).rev() {
        let s = format!("/\u{2026}/{}", parts[parts.len() - keep..].join("/"));
        if measure(&s) <= max_w {
            return s;
        }
    }
    let last = parts.last().copied().unwrap_or(text);
    let chars: Vec<char> = last.chars().collect();
    for from in 0..chars.len() {
        let s = format!("\u{2026}{}", chars[from..].iter().collect::<String>());
        if measure(&s) <= max_w {
            return s;
        }
    }
    "\u{2026}".into()
}

/// The folder an item came from, as shown in Original location.
pub fn original_folder(r: &TrashRow) -> String {
    r.original.parent().map(|p| p.display().to_string()).filter(|s| !s.is_empty()).unwrap_or_else(|| "/".into())
}

/// (column, x, width) of the four columns inside `width`: Original location 160 px (BL10062), Deleted and Size fixed, Name the rest.
pub fn columns(width: i32) -> [(Column, i32, i32); 4] {
    let rest = (width - 2 * PAD - DELETED_W - SIZE_W).max(0);
    let original = ORIGINAL_W.min(rest);
    let name = (rest - original).max(0);
    let nx = PAD;
    let ox = nx + name;
    let dx = ox + original;
    let sx = dx + DELETED_W;
    [(Column::Name, nx, name), (Column::Original, ox, original), (Column::Deleted, dx, DELETED_W), (Column::Size, sx, SIZE_W)]
}

/// The label of a column heading in the Trash.
pub fn heading(c: Column) -> &'static str {
    match c {
        Column::Original => "Original location",
        Column::Deleted => "Deleted",
        Column::Size => "Size",
        _ => "Name",
    }
}

/// The text of the tooltip for the Original location cell under (x, y) (view-relative), if any.
pub fn tooltip_at(st: &crate::details::DetailsState, entries: &[Entry], width: i32, x: i32, y: i32) -> Option<String> {
    let data = st.trash.borrow();
    let data = data.as_ref()?;
    let ei = st.row_entry(y, entries.len())?;
    let (_, ox, ow) = columns(width)[1];
    if x < ox || x >= ox + ow {
        return None;
    }
    data.row(&entries[ei].path).map(|r| r.tooltip())
}

#[allow(clippy::too_many_arguments)]
pub fn draw(st: &crate::details::DetailsState, entries: &[Entry], selected: Option<usize>, hovered: Option<usize>, buf: &mut Renderer, theme: &Theme, font: &mut FontCache, icons: &mut IconCache, x: i32, y: i32, width: i32, height: i32) {
    let fg = theme.fg;
    let muted = theme.token("mut").unwrap_or(theme.mut_);
    let divider = theme.token("divider").unwrap_or(muted);
    let accent = theme.token("accent").unwrap_or([53, 105, 189]);
    let hover = theme.token("hover").unwrap_or([37, 42, 50]);
    let selected_fill = theme.token("selected").unwrap_or(theme.panel);
    let order = st.order(entries, &|_| vec![]);
    let cols = columns(width);
    let mut over = FontCache::for_role(sankasi_toolkit::typography::Role::Overline);
    for &(c, cx, cw) in &cols {
        let mut label = heading(c).to_string();
        if c == st.sort {
            label.push_str(if st.ascending { " \u{2191}" } else { " \u{2193}" });
        }
        let base = sankasi_toolkit::text::baseline_for_row(&over, y, HEADER_H as u32);
        let shown = crate::view::fit_cell_text(&mut over, &label, cw - 8);
        if c == Column::Size {
            let w = over.measure(&shown).ceil() as i32;
            sankasi_toolkit::text::draw_text_baseline(buf, &mut over, x + cx + cw - w, base, &shown, if c == st.sort { fg } else { muted });
        } else {
            sankasi_toolkit::text::draw_text_baseline(buf, &mut over, x + cx, base, &shown, if c == st.sort { fg } else { muted });
        }
        crate::controls::add(x + cx - 4, y, cw as u32, HEADER_H as u32, Act::DetailSort(c));
    }
    buf.fill_rect(x, y + HEADER_H - 1, width.max(0) as u32, 1, divider);
    let now = SystemTime::now();
    let data = st.trash.borrow();
    for (r, &ei) in order.iter().enumerate().skip(st.scroll).take(((height - HEADER_H) / ROW_H).max(1) as usize) {
        let e = &entries[ei];
        let ry = y + HEADER_H + (r - st.scroll) as i32 * ROW_H;
        if selected == Some(ei) || MARKED.with(|m| m.borrow().contains(&ei)) {
            buf.fill_rect(x, ry, width.max(0) as u32, ROW_H as u32, selected_fill);
            buf.fill_rect(x, ry, MARKER_W as u32, ROW_H as u32, accent);
        } else if hovered == Some(ei) {
            buf.fill_rect(x, ry, width.max(0) as u32, ROW_H as u32, hover);
        }
        let row = data.as_ref().and_then(|d| d.row(&e.path));
        for &(c, cx, cw) in &cols {
            let base = sankasi_toolkit::text::baseline_for_row(font, ry, ROW_H as u32);
            match c {
                Column::Name => {
                    crate::icon::draw_entry_icon_with_link(buf, theme, icons, e, x + cx, ry + (ROW_H - 18) / 2, 18, fg);
                    let name = crate::view::fit_cell_text(font, &e.name, cw - 26 - 8);
                    sankasi_toolkit::text::draw_text_baseline(buf, font, x + cx + 26, base, &name, fg);
                }
                Column::Original => {
                    let text = row.map(original_folder).unwrap_or_default();
                    let shown = start_ellipsis(&text, cw - 12, &|s| font.measure(s).ceil() as i32);
                    sankasi_toolkit::text::draw_text_baseline(buf, font, x + cx, base, &shown, muted);
                }
                Column::Deleted => {
                    let text = deleted_text(now, row.and_then(|r| r.deleted));
                    sankasi_toolkit::text::draw_text_baseline(buf, font, x + cx, base, &text, fg);
                }
                _ => {
                    let text = crate::view::format_size(row.map(|r| r.bytes).unwrap_or(e.size));
                    let w = font.measure(&text).ceil() as i32;
                    sankasi_toolkit::text::draw_text_baseline(buf, font, x + cx + cw - w, base, &text, fg);
                }
            }
        }
    }
}

/// Paint the full original path in a small popover below the pointer (the look of the sidebar tooltip).
pub fn draw_tooltip(buf: &mut Renderer, theme: &Theme, font: &mut FontCache, text: &str, pointer: (i32, i32)) {
    let (bw, bh) = buf.size();
    let tw = font.measure(text).ceil() as i32;
    let (w, h) = ((tw + 20).min(bw as i32 - 8), 28);
    let x = (pointer.0 + 12).min(bw as i32 - w - 4).max(4);
    let y = (pointer.1 + 18).min(bh as i32 - h - 4).max(0);
    let bg = theme.token("popover").or_else(|| theme.token("surface")).unwrap_or(theme.panel);
    let edge = theme.token("line_strong").unwrap_or(theme.line);
    buf.fill_rounded_rect(x, y, w as u32, h as u32, 8, edge);
    buf.fill_rounded_rect(x + 1, y + 1, (w - 2) as u32, (h - 2) as u32, 7, bg);
    let shown = crate::view::fit_cell_text(font, text, w - 20);
    let base = sankasi_toolkit::text::baseline_for_row(font, y, h as u32);
    sankasi_toolkit::text::draw_text_baseline(buf, font, x + 10, base, &shown, theme.fg);
}
