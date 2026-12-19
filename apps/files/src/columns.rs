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
        // BL5152: column divider removed; variable kept for future use if needed.
        let _divider = theme.token("divider").unwrap_or(muted);
        let rh = row_h();
        let first = first_visible(self.cols.len(), width);
        let visible = (height / rh).max(1) as usize;
        for (n, c) in self.cols.iter().enumerate().skip(first) {
            let cx = x + (n - first) as i32 * COL_W;
            if cx >= x + width {
                break;
            }
            // BL5152 (defect/loop37/files-vertical-stroke): removed the full-height 1 px
            // vertical divider at each column's right edge. This line crossed the location
            // field, file list and status bar near screen centre in column view, producing
            // a persistent thin stroke visible behind menus and overlays. Column separation
            // is now conveyed by content alignment alone — no structural divider needed.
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
                // BL10064: the column's icon carries the 7 px arrow badge on symbolic links.
                crate::icon::draw_entry_icon_with_link(buf, theme, icons, e, cx + 14, ry + (rh - 18) / 2, 18, fg);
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

    /// BL5152 (defect/loop37/files-vertical-stroke): column view must NOT draw
    /// a full-height vertical divider at column boundaries. The previous 1 px
    /// stroke at each column's right edge crossed the location field, file list
    /// and status bar near screen centre. This test renders two columns and
    /// verifies that the pixel column at the boundary (COL_W - 1) matches its
    /// neighbours — no distinct vertical line is present.
    #[test]
    fn bl5152_no_vertical_divider_at_column_boundary() {
        use sankasi_toolkit::render::Renderer;
        use sankasi_ui::theme::Theme;
        let d = tree();
        let mut b = ColumnBrowser::new();
        b.reset(d.path(), false, None);
        b.select(0, 0, false); // select first entry in first column to populate second column
        let theme = Theme::dark();
        let mut font = sankasi_toolkit::text::FontCache::new(13.0);
        let mut icons = sankasi_toolkit::icons::IconCache::new();
        let width = COL_W * 3; // wide enough for multiple columns
        let height = 400;
        let mut buf = Renderer::new(width as u32, height as u32);
        buf.clear(theme.bg);
        b.draw(&mut buf, &theme, &mut font, &mut icons, 0, 0, width, height);
        // The boundary between column 0 and column 1 is at x = COL_W - 1.
        // Sample pixels along that column and compare to neighbours at COL_W - 2 and COL_W.
        let boundary_x = COL_W - 1;
        let left_x = COL_W - 2;
        let right_x = COL_W;
        let mut mismatch = 0;
        for y in 0..height {
            let boundary_px = buf.pixels()[y as usize * width as usize + boundary_x as usize];
            let left_px = buf.pixels()[y as usize * width as usize + left_x as usize];
            let right_px = buf.pixels()[y as usize * width as usize + right_x as usize];
            // A divider would make boundary_px differ from both neighbours.
            // Allow minor AA differences but flag if boundary differs from BOTH.
            if boundary_px != left_px && boundary_px != right_px {
                mismatch += 1;
            }
        }
        // With no divider, the boundary column should match at least one neighbour
        // on nearly every row. Allow up to 5 % mismatch for icon/text edges.
        let threshold = height / 20;
        assert!(
            mismatch <= threshold,
            "BL5152: vertical divider detected at column boundary: {mismatch}/{height} rows differ from both neighbours (threshold {threshold})"
        );
    }
}
