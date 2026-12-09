//! FX4: the column browser (Miller columns). One column per folder level: the first lists the current folder, selecting
//! a folder opens its contents as the next column to the right, and so on. Up/Down move in the active column, Right
//! enters the selected folder, Left goes back one column. The pure state is here; `draw` paints it.

use crate::model::Entry;
use sankasi_toolkit::icons::IconCache;
use sankasi_toolkit::render::Renderer;
use sankasi_toolkit::text::FontCache;
use sankasi_ui::theme::Theme;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

pub const COL_W: i32 = 220;
/// BL4884: the column row pitch follows the adjustable density (BL1768's `columns_row_h`);
/// painting and hit testing share it so they can never drift. `ROW_H` stays the 100 % Standard pitch
/// for callers outside the browser.
pub fn row_h() -> i32 { crate::view::columns_row_h() }
pub const ROW_H: i32 = 30;

pub struct Col {
    pub dir: PathBuf,
    pub entries: Vec<Entry>,
    pub selected: Option<usize>,
}

pub struct ColumnBrowser {
    /// The folder the first column lists (the window's current folder).
    pub root: PathBuf,
    pub cols: Vec<Col>,
    /// The column the keyboard acts on.
    pub active: usize,
}

/// The entries of `dir`, folders first, then by name (case-insensitive); hidden files only when asked.
pub fn list_dir(dir: &Path, show_hidden: bool) -> Vec<Entry> {
    let mut v: Vec<Entry> = Vec::new();
    if let Ok(rd) = std::fs::read_dir(dir) {
        for de in rd.flatten() {
            let name = crate::names::display(&de.file_name());
            if !show_hidden && name.starts_with('.') {
                continue;
            }
            let path = de.path();
            let meta = de.metadata().ok();
            let is_dir = path.is_dir();
            let mime = if is_dir {
                "inode/directory".to_string()
            } else {
                mime_guess::from_path(&path).first().map(|m| m.to_string()).unwrap_or_else(|| "application/octet-stream".into())
            };
            v.push(Entry {
                name,
                path,
                is_dir,
                size: meta.as_ref().map(|m| m.len()).unwrap_or(0),
                modified: meta.and_then(|m| m.modified().ok()).unwrap_or(SystemTime::UNIX_EPOCH),
                mime,
            });
        }
    }
    let col = crate::collate::current();
    v.sort_by(|a, b| crate::collate::cmp_entries(a, b, &col));
    v
}

/// First visible column when `n` columns do not all fit in `width` px: the last ones stay in view.
pub fn first_visible(n: usize, width: i32) -> usize {
    let fit = (width / COL_W).max(1) as usize;
    n.saturating_sub(fit)
}

/// The first listed row of a column showing `visible` rows with `sel` selected: the selection is always on screen.
pub fn top_row(sel: Option<usize>, visible: usize) -> usize {
    match sel {
        Some(s) if visible > 0 && s >= visible => s + 1 - visible,
        _ => 0,
    }
}

impl ColumnBrowser {
    pub fn new() -> Self {
        Self { root: PathBuf::new(), cols: Vec::new(), active: 0 }
    }

    /// Start at `root`, selecting the entry called `sel_name` in the first column when there is one.
    pub fn reset(&mut self, root: &Path, show_hidden: bool, sel_name: Option<&str>) {
        self.root = root.to_path_buf();
        self.cols = vec![Col { dir: root.to_path_buf(), entries: list_dir(root, show_hidden), selected: None }];
        self.active = 0;
        if let Some(n) = sel_name {
            if let Some(i) = self.cols[0].entries.iter().position(|e| e.name == n) {
                self.select(0, i, show_hidden);
            }
        }
    }

    /// Select row `idx` of column `col`; deeper columns are dropped and, for a folder, its contents open as the next one.
    pub fn select(&mut self, col: usize, idx: usize, show_hidden: bool) {
        if col >= self.cols.len() || idx >= self.cols[col].entries.len() {
            return;
        }
        self.cols[col].selected = Some(idx);
        self.cols.truncate(col + 1);
        self.active = col;
        let e = &self.cols[col].entries[idx];
        if e.is_dir {
            let dir = e.path.clone();
            let entries = list_dir(&dir, show_hidden);
            self.cols.push(Col { dir, entries, selected: None });
        }
    }

    /// The deepest selected entry (what Open, Delete and the preview act on).
    pub fn selected_entry(&self) -> Option<&Entry> {
        self.cols.iter().rev().find_map(|c| c.selected.and_then(|i| c.entries.get(i)))
    }

    /// Up / Down in the active column (no wrap; the first Down with nothing selected picks the first row).
    pub fn move_sel(&mut self, delta: i32, show_hidden: bool) {
        let Some(c) = self.cols.get(self.active) else { return };
        if c.entries.is_empty() {
            return;
        }
        let next = match c.selected {
            None => 0,
            Some(i) => (i as i32 + delta).clamp(0, c.entries.len() as i32 - 1) as usize,
        };
        let a = self.active;
        self.select(a, next, show_hidden);
    }

    /// Right: go into the folder opened beside the selection (selecting its first row). Returns whether it moved.
    pub fn right(&mut self, show_hidden: bool) -> bool {
        let a = self.active;
        let opened = self.cols.get(a).and_then(|c| c.selected).map(|i| self.cols[a].entries[i].is_dir).unwrap_or(false);
        if opened && self.cols.len() > a + 1 {
            self.active = a + 1;
            // BL1962: coming back into a column that still has its own selection keeps it
            match self.cols[a + 1].selected {
                Some(i) if i < self.cols[a + 1].entries.len() => {
                    let keep = i;
                    // reopen what that row opened (select drops deeper columns, so this restores the same state)
                    if self.cols.len() <= a + 2 { self.select(a + 1, keep, show_hidden); }
                }
                _ => {
                    if !self.cols[a + 1].entries.is_empty() {
                        self.select(a + 1, 0, show_hidden);
                    }
                }
            }
            true
        } else {
            false
        }
    }

    /// Left: back to the previous column (the folder stays open beside it). Returns whether it moved.
    pub fn left(&mut self) -> bool {
        if self.active > 0 {
            self.active -= 1;
            true
        } else {
            false
        }
    }

    /// (column, row) under content-relative (x, y) in a view `width` x `height` px, if a row is there.
    pub fn hit(&self, x: i32, y: i32, width: i32, height: i32) -> Option<(usize, usize)> {
        if x < 0 || y < 0 || y >= height {
            return None;
        }
        let rh = row_h();
        let first = first_visible(self.cols.len(), width);
        let col = first + (x / COL_W) as usize;
        let c = self.cols.get(col)?;
        let visible = (height / rh).max(1) as usize;
        let row = top_row(c.selected, visible) + (y / rh) as usize;
        (row < c.entries.len()).then_some((col, row))
    }

    /// Paint the columns into (x, y, width, height).
    #[allow(clippy::too_many_arguments)]
    pub fn draw(&self, buf: &mut Renderer, theme: &Theme, font: &mut FontCache, icons: &mut IconCache, x: i32, y: i32, width: i32, height: i32) {
        let fg = theme.fg;
        let muted = theme.token("mut").unwrap_or(theme.mut_);
        let divider = theme.token("divider").unwrap_or(muted);
        let rh = row_h();
        let first = first_visible(self.cols.len(), width);
        let visible = (height / rh).max(1) as usize;
        for (n, c) in self.cols.iter().enumerate().skip(first) {
            let cx = x + (n - first) as i32 * COL_W;
            if cx >= x + width {
                break;
            }
            buf.fill_rect(cx + COL_W - 1, y, 1, height.max(0) as u32, divider);
            let top = top_row(c.selected, visible);
            for (r, e) in c.entries.iter().enumerate().skip(top).take(visible) {
                let ry = y + (r - top) as i32 * rh;
                if c.selected == Some(r) {
                    // the shared selected row in the active column, the shared hover wash in the others
                    if n == self.active {
                        sankasi_toolkit::controls::draw_selected_row_surface(buf, theme, cx + 6, ry + 2, COL_W - 13, rh - 4, sankasi_toolkit::controls::spec::radius("selection"));
                    } else {
                        sankasi_toolkit::controls::draw_hover_row(buf, theme, cx + 6, ry + 2, COL_W - 13, rh - 4, 1.0);
                    }
                }
                // BL4094: file-type GLYPH icon using §4 extension→hue map via shared icon_glyph primitive.
                // Falls back to generic-folder blue for unknown extensions. Replaces monochrome blit_icon.
                crate::icon::draw_entry_icon(buf, theme, icons, &e.name, e.is_dir, cx + 14, ry + (rh - 18) / 2, 18, false);
                let max_w = (COL_W - 14 - 18 - 8 - 26) as f32;
                let mut name = crate::names::shown(&e.name).into_owned();
                while name.chars().count() > 1 && font.measure(&name) > max_w {
                    name.pop();
                }
                if name != e.name {
                    name.push('\u{2026}');
                }
                let base = sankasi_toolkit::text::baseline_for_row(font, ry, rh as u32);
                sankasi_toolkit::text::draw_text_baseline(buf, font, cx + 14 + 18 + 8, base, &name, fg);
                if e.is_dir {
                    let base = sankasi_toolkit::text::baseline_for_row(font, ry, rh as u32);
                    sankasi_toolkit::text::draw_text_baseline(buf, font, cx + COL_W - 24, base, "\u{203A}", muted);
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tree() -> tempfile::TempDir {
        let d = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(d.path().join("alpha/inner")).unwrap();
        std::fs::write(d.path().join("alpha/inner/deep.txt"), "x").unwrap();
        std::fs::write(d.path().join("alpha/a1.txt"), "x").unwrap();
        std::fs::create_dir(d.path().join("beta")).unwrap();
        std::fs::write(d.path().join("zfile.txt"), "x").unwrap();
        std::fs::write(d.path().join(".hidden"), "x").unwrap();
        d
    }

    #[test]
    fn first_column_lists_folders_first_and_hides_dotfiles() {
        let d = tree();
        let mut b = ColumnBrowser::new();
        b.reset(d.path(), false, None);
        let names: Vec<&str> = b.cols[0].entries.iter().map(|e| e.name.as_str()).collect();
        assert_eq!(names, ["alpha", "beta", "zfile.txt"]);
        b.reset(d.path(), true, None);
        assert!(b.cols[0].entries.iter().any(|e| e.name == ".hidden"));
    }

    #[test]
    fn selecting_a_folder_opens_it_as_the_next_column_and_a_file_does_not() {
        let d = tree();
        let mut b = ColumnBrowser::new();
        b.reset(d.path(), false, None);
        b.select(0, 0, false); // alpha
        assert_eq!(b.cols.len(), 2);
        assert_eq!(b.cols[1].entries.iter().map(|e| e.name.as_str()).collect::<Vec<_>>(), ["inner", "a1.txt"]);
        b.select(0, 2, false); // zfile.txt: the alpha column goes away
        assert_eq!(b.cols.len(), 1);
        assert_eq!(b.selected_entry().unwrap().name, "zfile.txt");
    }

    #[test]
    fn keyboard_up_down_right_left() {
        let d = tree();
        let mut b = ColumnBrowser::new();
        b.reset(d.path(), false, None);
        b.move_sel(1, false);
        assert_eq!(b.selected_entry().unwrap().name, "alpha", "first Down picks the first row");
        b.move_sel(1, false);
        assert_eq!(b.selected_entry().unwrap().name, "beta");
        b.move_sel(-1, false);
        assert!(b.right(false), "Right goes into alpha");
        assert_eq!(b.active, 1);
        assert_eq!(b.selected_entry().unwrap().name, "inner", "its first row is selected, and opens a third column");
        assert_eq!(b.cols.len(), 3);
        assert!(b.right(false));
        assert_eq!(b.selected_entry().unwrap().name, "deep.txt");
        assert!(!b.right(false), "a file has nothing to enter");
        assert!(b.left() && b.left());
        assert_eq!(b.active, 0);
        assert!(!b.left(), "Left stops at the first column");
        b.move_sel(100, false);
        assert_eq!(b.selected_entry().unwrap().name, "zfile.txt", "clamped, no wrap");
    }

    #[test]
    fn rows_are_found_by_pointer_and_scroll_keeps_the_selection_visible() {
        let d = tree();
        let mut b = ColumnBrowser::new();
        b.reset(d.path(), false, None);
        b.select(0, 0, false);
        assert_eq!(b.hit(10, 5, 900, 300), Some((0, 0)));
        assert_eq!(b.hit(10, ROW_H + 1, 900, 300), Some((0, 1)));
        assert_eq!(b.hit(COL_W + 10, 5, 900, 300), Some((1, 0)));
        assert_eq!(b.hit(10, ROW_H * 5, 900, 300), None, "below the last row");
        assert_eq!(top_row(Some(14), 10), 5);
        assert_eq!(top_row(Some(3), 10), 0);
        assert_eq!(first_visible(5, COL_W * 3), 2, "the last columns stay in view");
        assert_eq!(first_visible(2, COL_W * 3), 0);
    }

    #[test]
    fn reset_selects_the_named_entry() {
        let d = tree();
        let mut b = ColumnBrowser::new();
        b.reset(d.path(), false, Some("beta"));
        assert_eq!(b.selected_entry().unwrap().name, "beta");
        assert_eq!(b.cols.len(), 2, "beta is a folder: its (empty) column is open");
    }
}
