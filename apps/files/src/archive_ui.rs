//! BL2634 (docs/design/files-ql-trash-props-archive.md section 4): the compress status bar and the "Compress as..." submenu.
//! The bar sits at the bottom of the window while a job runs: a 4 px progress bar along its top edge (accent fill on a `border` track,
//! radius xs), the file name, the percentage, the elapsed time and a cancel button. The submenu lists the five formats with a radio
//! on the current one, 32 px rows, and "Compress here" after a separator.
#![allow(dead_code)] // BL4845 warnings sweep: pre-existing unused items, removal is out of scope

use crate::archive_job::{Format, Job, State};
use crate::controls::{self, Act};
use sankasi_toolkit::controls::{aa_round_rect, aa_round_rect_a};
use sankasi_toolkit::render::Renderer;
use sankasi_toolkit::text::FontCache;
use sankasi_ui::theme::Theme;
use std::path::PathBuf;
use std::time::Instant;

pub const BAR_H: i32 = 32;
pub const PROGRESS_H: i32 = 4;
pub const SUBMENU_ROW_H: i32 = 32;
pub const SUBMENU_W: i32 = 220;
pub const NAME_MAX_W: i32 = 200;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RunKind {
    Compress,
    Extract,
}

/// A job the window is running and shows in its status bar.
pub struct ArchiveRun {
    pub job: Job,
    pub kind: RunKind,
    pub label: String,
    pub started: Instant,
    /// the format of a compression (for the completion message)
    pub format: Option<Format>,
}

/// The finished compression the toast is about.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Finished {
    pub archive: PathBuf,
    pub folder: PathBuf,
    /// BL2635: the job was an extraction (the toast says so)
    pub extracted: bool,
}

/// "0:12", "12:05", "1:02:03".
pub fn elapsed_label(secs: u64) -> String {
    if secs >= 3600 { format!("{}:{:02}:{:02}", secs / 3600, secs % 3600 / 60, secs % 60) } else { format!("{}:{:02}", secs / 60, secs % 60) }
}

/// The bar's rectangle in a `w` x `h` window.
pub fn bar_rect(w: u32, h: u32) -> (i32, i32, u32, u32) {
    (0, h as i32 - BAR_H, w, BAR_H as u32)
}

/// The cancel button's hit rectangle: 28 x 28 at the right end, centred in the bar's text row.
pub fn cancel_rect(w: u32, h: u32) -> (i32, i32, u32, u32) {
    let (bx, by, bw, _) = bar_rect(w, h);
    (bx + bw as i32 - 8 - 28, by + (BAR_H - 28) / 2 + PROGRESS_H / 2, 28, 28)
}

/// Draw the status bar of `run` at the bottom of the window.
pub fn draw_bar(buf: &mut Renderer, theme: &Theme, font: &mut FontCache, run: &ArchiveRun, w: u32, h: u32) {
    let p = run.job.progress();
    let (bx, by, bw, bh) = bar_rect(w, h);
    let surface = theme.token("surface").unwrap_or(theme.panel);
    let border = theme.token("border").unwrap_or(theme.line);
    let accent = theme.token("accent").unwrap_or(theme.accent);
    let primary = theme.token("text_primary").unwrap_or(theme.fg);
    let secondary = theme.token("text_secondary").unwrap_or(theme.token("mut").unwrap_or(theme.mut_));
    let muted = theme.token("text_muted").unwrap_or(secondary);
    // elevation e1 above the bar, then the surface
    sankasi_toolkit::elevation::shadow(buf, theme, 1, bx, by, bw as i32, bh as i32, 0.0, 0.5);
    buf.fill_rect(bx, by, bw, bh, surface);
    // the progress bar: 4 px, full width along the top, radius xs, accent on the border track
    aa_round_rect(buf, bx as f32, by as f32, bw as f32, PROGRESS_H as f32, 2.0, border);
    let fill = (bw as f32 * p.percent as f32 / 100.0).round();
    if fill >= 1.0 {
        aa_round_rect(buf, bx as f32, by as f32, fill, PROGRESS_H as f32, 2.0, accent);
    }
    let ty = by + PROGRESS_H + (bh as i32 - PROGRESS_H - font.line_height().ceil() as i32) / 2;
    // the file name (what is being packed or unpacked), at most 200 px
    let name = if p.file.is_empty() { run.label.clone() } else { p.file.rsplit('/').next().unwrap_or(&p.file).to_string() };
    let name = crate::view::fit_cell_text(font, &name, NAME_MAX_W);
    let base = ty + font.ascent().round() as i32;
    sankasi_toolkit::text::draw_text_baseline(buf, font, 16, base, &name, primary);
    let mut x = 16 + font.measure(&name).ceil() as i32 + 12;
    let pct = format!("{}%", p.percent);
    sankasi_toolkit::text::draw_text_baseline(buf, font, x, base, &pct, primary);
    x += font.measure(&pct).ceil() as i32 + 8;
    let mut cap = FontCache::for_role(sankasi_toolkit::typography::Role::Caption);
    let cbase = ty + (font.line_height().ceil() as i32 - cap.line_height().ceil() as i32) / 2 + cap.ascent().round() as i32;
    sankasi_toolkit::text::draw_text_baseline(buf, &mut cap, x, cbase, &elapsed_label(p.elapsed.as_secs()), muted);
    // cancel: 28 x 28, a cross, `hover` fill under the pointer
    let (cx, cy, cw, ch) = cancel_rect(w, h);
    if buf.press.state((cx, cy, cw as i32, ch as i32)).hovered {
        aa_round_rect_a(buf, cx as f32, cy as f32, cw as f32, ch as f32, 6.0, theme.token("hover").unwrap_or(theme.hover), 1.0);
    }
    let (mx, my) = (cx + cw as i32 / 2, cy + ch as i32 / 2);
    for i in -5..=5 {
        buf.fill_rect(mx + i, my + i, 1, 1, secondary);
        buf.fill_rect(mx + i, my - i, 1, 1, secondary);
    }
    controls::add(cx, cy, cw, ch, Act::ArchiveCancel);
}

/// The text of a finished job for the completion toast: ("Archive created", the file name).
pub fn toast_text(run_kind: RunKind, state: &State) -> Option<(String, String)> {
    match state {
        State::Done(p) => {
            let name = p.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
            Some((if run_kind == RunKind::Compress { "Archive created" } else { "Extraction finished" }.to_string(), name))
        }
        _ => None,
    }
}

/// Whether the size estimate of `path` is cheap enough to show in the menu (a file, or a small folder): it walks the tree.
pub fn estimate_is_cheap(path: &std::path::Path) -> bool {
    path.is_file() || walkdir::WalkDir::new(path).max_depth(3).into_iter().take(500).count() < 500
}

// ---- the submenu ---------------------------------------------------------------------------------------------------------------

/// A row of the format submenu.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SubItem {
    Format(Format),
    /// "Compress here": with the format that is selected
    Here,
}

pub const SUBMENU_ITEMS: [SubItem; 6] = [
    SubItem::Format(Format::Zip),
    SubItem::Format(Format::TarGz),
    SubItem::Format(Format::TarXz),
    SubItem::Format(Format::SevenZ),
    SubItem::Format(Format::TarZst),
    SubItem::Here,
];

/// The submenu's rectangle beside the parent menu `(px, py, pw, _)`, at the row `row_y` of "Compress as...": to the right when there is
/// room, else to the left.
pub fn submenu_rect(parent: (i32, i32, i32, i32), row_y: i32, w: u32, h: u32) -> (i32, i32, i32, i32) {
    let sh = SUBMENU_ROW_H * SUBMENU_ITEMS.len() as i32 + 8 + 9;
    let right = parent.0 + parent.2 - 2;
    let x = if right + SUBMENU_W <= w as i32 { right } else { (parent.0 - SUBMENU_W + 2).max(0) };
    let y = row_y.min(h as i32 - sh).max(0);
    (x, y, SUBMENU_W, sh)
}

/// The y of each row, relative to the submenu top (a separator before "Compress here").
pub fn submenu_rows() -> Vec<i32> {
    let mut y = 4;
    SUBMENU_ITEMS
        .iter()
        .map(|it| {
            if *it == SubItem::Here {
                y += 9;
            }
            let r = y;
            y += SUBMENU_ROW_H;
            r
        })
        .collect()
}

pub fn submenu_hit(rect: (i32, i32, i32, i32), px: i32, py: i32) -> Option<usize> {
    if px < rect.0 || px >= rect.0 + rect.2 {
        return None;
    }
    submenu_rows().iter().position(|r| py >= rect.1 + r && py < rect.1 + r + SUBMENU_ROW_H)
}

/// Draw the submenu: the radio (8 px accent circle) on `current`, the format name, a size estimate when there is one.
pub fn draw_submenu(buf: &mut Renderer, theme: &Theme, font: &mut FontCache, rect: (i32, i32, i32, i32), selected: usize, current: Format, estimates: &[Option<u64>; 5]) {
    let (x, y, mw, mh) = rect;
    let border = theme.token("border").unwrap_or(theme.line);
    let surface = theme.token("raised").or_else(|| theme.token("surface")).unwrap_or(theme.panel);
    let accent = theme.token("accent").unwrap_or(theme.accent);
    let fg = theme.fg;
    let muted = theme.token("text_muted").unwrap_or(theme.token("mut").unwrap_or(theme.mut_));
    sankasi_toolkit::elevation::shadow(buf, theme, 3, x, y, mw, mh, 8.0, 1.0);
    buf.fill_rounded_rect(x, y, mw as u32, mh as u32, 8, border);
    buf.fill_rounded_rect(x + 1, y + 1, (mw - 2) as u32, (mh - 2) as u32, 7, surface);
    let rows = submenu_rows();
    let mut cap = FontCache::for_role(sankasi_toolkit::typography::Role::Caption);
    for (i, item) in SUBMENU_ITEMS.iter().enumerate() {
        let ry = y + rows[i];
        if *item == SubItem::Here {
            buf.fill_rect(x + 12, ry - 5, (mw - 24) as u32, 1, theme.token("divider").unwrap_or(border));
        }
        let hovered = buf.press.state((x + 4, ry, mw - 8, SUBMENU_ROW_H)).hovered;
        if i == selected || hovered {
            aa_round_rect(buf, (x + 4) as f32, ry as f32, (mw - 8) as f32, SUBMENU_ROW_H as f32, 5.0, crate::view::lighten(surface, crate::view::CONTEXT_HOVER_LIFT));
        }
        let ty = ry + (SUBMENU_ROW_H - font.line_height().ceil() as i32) / 2;
        match item {
            SubItem::Format(f) => {
                if *f == current {
                    buf.fill_circle(x + 12 + 4, ry + SUBMENU_ROW_H / 2, 4, accent);
                }
                let label = format!(".{}", f.ext());
                let base = ty + font.ascent().round() as i32;
                sankasi_toolkit::text::draw_text_baseline(buf, font, x + 12 + 8 + 8, base, &label, fg);
                if let Some(Some(bytes)) = estimates.get(Format::ALL.iter().position(|a| a == f).unwrap_or(99)) {
                    let s = format!("~{}", crate::view::format_size(*bytes));
                    let sw = cap.measure(&s).ceil() as i32;
                    let cbase = ty + (font.line_height().ceil() as i32 - cap.line_height().ceil() as i32) / 2 + cap.ascent().round() as i32;
                    sankasi_toolkit::text::draw_text_baseline(buf, &mut cap, x + mw - 12 - sw, cbase, &s, muted);
                }
            }
            SubItem::Here => {
                let base = ty + font.ascent().round() as i32;
                sankasi_toolkit::text::draw_text_baseline(buf, font, x + 12 + 8 + 8, base, "Compress here", fg);
            }
        }
    }
}
