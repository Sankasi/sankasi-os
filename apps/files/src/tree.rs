//! BL1593: tree view mode (files-browser-ux.txt p.09, Mode 07): an expandable folder structure. Expansion, selection and
//! scroll live in a per-tab `TreeState`, so they survive collapse/expand of a parent and tab switches. Left collapses
//! (or moves to the parent), Right expands (or moves to the first child).
#![allow(dead_code)] // BL4845 warnings sweep: pre-existing unused items, removal is out of scope

use crate::model::Entry;
use sankasi_toolkit::icons::{blit_icon, IconCache};
use sankasi_toolkit::render::Renderer;
use sankasi_toolkit::text::FontCache;
use sankasi_ui::theme::Theme;
use sankasi_motion::micro::Disclosure;
use std::cell::RefCell;
use std::collections::{BTreeSet, HashMap};
use std::path::{Path, PathBuf};
use std::time::Instant;

/// Row pitch: the same compact row the list uses.
pub const ROW_H: i32 = crate::view::LIST_ROW_H;
/// Horizontal indent per depth level.
pub const INDENT: i32 = 16;
const PAD: i32 = 12;

/// One visible row of the flattened tree.
#[derive(Clone, Debug)]
pub struct TreeRow {
    pub entry: Entry,
    pub depth: usize,
    pub expanded: bool,
}

/// What a collapse hid: restored when that node is expanded again.
#[derive(Clone, Debug)]
struct Memo {
    selected: PathBuf,
    scroll: usize,
}

#[derive(Clone, Debug)]
pub struct TreeState {
    pub root: PathBuf,
    pub show_hidden: bool,
    expanded: BTreeSet<PathBuf>,
    pub selected: Option<PathBuf>,
    /// First visible row.
    pub scroll: usize,
    memo: HashMap<PathBuf, Memo>,
}

impl TreeState {
    pub fn new(root: &Path, show_hidden: bool) -> Self {
        Self { root: root.to_path_buf(), show_hidden, expanded: BTreeSet::new(), selected: None, scroll: 0, memo: HashMap::new() }
    }

    pub fn is_expanded(&self, p: &Path) -> bool {
        self.expanded.contains(p)
    }

    /// The visible rows, depth first; children are listed only below expanded folders.
    pub fn rows(&self) -> Vec<TreeRow> {
        let mut out = Vec::new();
        self.walk(&self.root, 0, &mut out);
        out
    }

    fn walk(&self, dir: &Path, depth: usize, out: &mut Vec<TreeRow>) {
        for entry in crate::columns::list_dir(dir, self.show_hidden) {
            let expanded = entry.is_dir && self.expanded.contains(&entry.path);
            let path = entry.path.clone();
            out.push(TreeRow { entry, depth, expanded });
            if expanded {
                self.walk(&path, depth + 1, out);
            }
        }
    }

    pub fn selected_index(&self, rows: &[TreeRow]) -> Option<usize> {
        let s = self.selected.as_ref()?;
        rows.iter().position(|r| &r.entry.path == s)
    }

    pub fn selected_entry(&self) -> Option<Entry> {
        let rows = self.rows();
        self.selected_index(&rows).map(|i| rows[i].entry.clone())
    }

    pub fn select(&mut self, path: &Path) {
        self.selected = Some(path.to_path_buf());
    }

    /// Expand a folder; when a collapse of it hid the selection and nothing moved it since, selection and scroll return.
    pub fn expand(&mut self, path: &Path) {
        if !path.is_dir() {
            return;
        }
        self.expanded.insert(path.to_path_buf());
        if let Some(m) = self.memo.remove(path) {
            if self.selected.as_deref() == Some(path) && m.selected.exists() {
                self.selected = Some(m.selected);
                self.scroll = m.scroll;
            }
        }
    }

    /// Collapse a folder. A selection inside it moves to the folder itself (and is remembered for the next expand).
    pub fn collapse(&mut self, path: &Path) {
        if !self.expanded.remove(path) {
            return;
        }
        if let Some(sel) = self.selected.clone() {
            if sel != path && sel.starts_with(path) {
                self.memo.insert(path.to_path_buf(), Memo { selected: sel, scroll: self.scroll });
                self.selected = Some(path.to_path_buf());
            }
        }
        let n = self.rows().len();
        self.scroll = self.scroll.min(n.saturating_sub(1));
    }

    pub fn toggle(&mut self, path: &Path) {
        if self.is_expanded(path) {
            self.collapse(path);
        } else {
            self.expand(path);
        }
    }

    /// Left: collapse an expanded folder, otherwise select the parent folder. Returns whether anything changed.
    pub fn left(&mut self) -> bool {
        let Some(sel) = self.selected.clone() else { return false };
        if self.is_expanded(&sel) {
            self.collapse(&sel);
            return true;
        }
        match sel.parent() {
            Some(p) if p != self.root && p.starts_with(&self.root) => {
                self.selected = Some(p.to_path_buf());
                true
            }
            _ => false,
        }
    }

    /// Right: expand a collapsed folder, otherwise select the first child of an expanded one.
    pub fn right(&mut self) -> bool {
        let Some(sel) = self.selected.clone() else { return false };
        if !sel.is_dir() {
            return false;
        }
        if !self.is_expanded(&sel) {
            self.expand(&sel);
            return true;
        }
        match crate::columns::list_dir(&sel, self.show_hidden).first() {
            Some(c) => {
                self.selected = Some(c.path.clone());
                true
            }
            None => false,
        }
    }

    /// Up / Down (no wrap; the first press with nothing selected picks the first row), keeping the row on screen.
    pub fn move_sel(&mut self, delta: i32, visible: usize) {
        let rows = self.rows();
        if rows.is_empty() {
            return;
        }
        let next = match self.selected_index(&rows) {
            None => 0,
            Some(i) => (i as i32 + delta).clamp(0, rows.len() as i32 - 1) as usize,
        };
        self.selected = Some(rows[next].entry.path.clone());
        self.ensure_visible(next, visible);
    }

    pub fn ensure_visible(&mut self, index: usize, visible: usize) {
        let visible = visible.max(1);
        if index < self.scroll {
            self.scroll = index;
        } else if index >= self.scroll + visible {
            self.scroll = index + 1 - visible;
        }
    }

    /// Row (and whether the pointer is on its disclosure chevron) at view-relative (x, y).
    pub fn hit(&self, rows: &[TreeRow], x: i32, y: i32, width: i32) -> Option<(usize, bool)> {
        if x < 0 || x >= width || y < 0 || animating() {
            return None;
        }
        let i = (y / ROW_H) as usize + self.scroll;
        let r = rows.get(i)?;
        let cx = PAD + r.depth as i32 * INDENT;
        Some((i, r.entry.is_dir && x >= cx - 2 && x < cx + 14))
    }
}

/// One `TreeState` per tab: expansion, selection and scroll never leak between tabs.
#[derive(Default)]
pub struct TreeStore {
    by_tab: HashMap<u64, TreeState>,
}

impl TreeStore {
    /// The tab's state, restarted only when its folder changed (or hidden files were toggled).
    pub fn ensure(&mut self, tab: u64, root: &Path, show_hidden: bool) -> &mut TreeState {
        let st = self.by_tab.entry(tab).or_insert_with(|| TreeState::new(root, show_hidden));
        if st.root != root || st.show_hidden != show_hidden {
            *st = TreeState::new(root, show_hidden);
        }
        st
    }

    pub fn peek(&self, tab: u64, root: &Path) -> Option<&TreeState> {
        self.by_tab.get(&tab).filter(|s| s.root == root)
    }

    /// Wheel scroll of the tab tree by `rows` (positive = down); returns whether the offset moved.
    pub fn scroll_by(&mut self, tab: u64, root: &Path, rows: i64, visible: usize) -> bool {
        let Some(st) = self.by_tab.get_mut(&tab).filter(|s| s.root == root) else { return false };
        let max = st.rows().len().saturating_sub(visible) as i64;
        let next = (st.scroll as i64 + rows).clamp(0, max) as usize;
        let changed = next != st.scroll;
        st.scroll = next;
        changed
    }

    pub fn retain_tabs(&mut self, live: &std::collections::HashSet<u64>) {
        self.by_tab.retain(|id, _| live.contains(id));
    }
}

fn chevron(buf: &mut Renderer, x: i32, y: i32, open: bool, c: [u8; 3]) {
    // 4 px wide / 7 px tall triangle (right) or 7 wide / 4 tall (down), font independent.
    for i in 0..4 {
        if open {
            buf.fill_rect(x + i, y + 2 + i, (7 - 2 * i) as u32, 1, c);
        } else {
            buf.fill_rect(x + i, y + i, 1, (7 - 2 * i) as u32, c);
        }
    }
}

// ---- BL1754: expanding and collapsing a folder is one progress on geometry.quick ----------------------------------------------
//
// The chevron turns by the progress and the folder's rows are revealed by the same progress: the rows below slide down from
// where they were to where they will be (collapse runs in reverse), `ROW_H` per revealed row at progress 1.

thread_local! {
    static DISC: RefCell<HashMap<PathBuf, (Disclosure, Option<Instant>)>> = RefCell::new(HashMap::new());
    /// The rows below each folder the last time it was seen expanded: what a collapse keeps showing while it closes.
    static GHOST: RefCell<HashMap<PathBuf, Vec<TreeRow>>> = RefCell::new(HashMap::new());
}

fn fraction(path: &Path, open: bool, reduce: bool, now: Instant) -> f64 {
    DISC.with(|d| {
        let mut d = d.borrow_mut();
        let (disc, last) = d.entry(path.to_path_buf()).or_insert_with(|| (Disclosure::new(open), None));
        disc.set_open(open, reduce);
        if let Some(prev) = *last {
            disc.advance(now.saturating_duration_since(prev).as_secs_f64());
        }
        *last = Some(now);
        disc.fraction()
    })
}

/// A folder is still expanding or collapsing (the window redraws every frame until it rests).
pub fn animating() -> bool {
    DISC.with(|d| d.borrow().values().any(|(disc, _)| disc.animating()))
}

/// One row as drawn at an instant.
#[derive(Clone, Debug)]
pub struct DisplayRow {
    pub row: TreeRow,
    /// Index into `TreeState::rows()`; None for a row kept only while its folder closes.
    pub src: Option<usize>,
    /// Top of the row from the top of the list, px: `index * ROW_H` plus what the moving folders above have not yet taken.
    pub y: i32,
    /// Inside the revealed part of a moving folder (a row shows once the folder has opened past it).
    pub visible: bool,
    /// The chevron's progress, 0 (right) to 1 (down).
    pub turn: f64,
}

/// The rows as they are drawn at `now`: positions follow the disclosure progress of every folder.
pub fn layout(state: &TreeState, reduce: bool, now: Instant) -> Vec<DisplayRow> {
    let rows = state.rows();
    // remember what lies below each expanded folder, for its collapse
    GHOST.with(|g| {
        let mut g = g.borrow_mut();
        for (i, r) in rows.iter().enumerate() {
            if r.expanded {
                let n = rows[i + 1..].iter().take_while(|c| c.depth > r.depth).count();
                g.insert(r.entry.path.clone(), rows[i + 1..i + 1 + n].to_vec());
            }
        }
    });
    // the sequence to draw: the rows, plus the kept rows below a folder that is closing
    struct Item {
        row: TreeRow,
        src: Option<usize>,
        turn: f64,
        /// (rows below it that move, its progress) while it is neither fully open nor fully closed
        moving: Option<(usize, f64)>,
    }
    let mut seq: Vec<Item> = Vec::new();
    for (i, r) in rows.iter().enumerate() {
        let (turn, moving) = if r.entry.is_dir {
            let f = fraction(&r.entry.path, r.expanded, reduce, now);
            let below = if r.expanded {
                rows[i + 1..].iter().take_while(|c| c.depth > r.depth).count()
            } else {
                GHOST.with(|g| g.borrow().get(&r.entry.path).map_or(0, |v| v.len()))
            };
            // moving: an open folder not yet fully open (including its first frame), a closed one not yet fully closed
            let moving = if r.expanded { f < 1.0 } else { f > 0.0 };
            (f, (moving && below > 0).then_some((below, f)))
        } else {
            (0.0, None)
        };
        let closing_ghosts: Vec<TreeRow> = if !r.expanded && moving.is_some() {
            GHOST.with(|g| g.borrow().get(&r.entry.path).cloned().unwrap_or_default())
        } else {
            vec![]
        };
        seq.push(Item { row: r.clone(), src: Some(i), turn, moving });
        for g in closing_ghosts {
            let t = if g.expanded { 1.0 } else { 0.0 };
            seq.push(Item { row: g, src: None, turn: t, moving: None });
        }
    }
    // positions: a moving folder at index p with n rows below it and progress f hides (1 - f) * n rows of height
    let mut spans: Vec<(usize, usize, f64)> = Vec::new(); // (first row below, one past the last, progress)
    for (p, it) in seq.iter().enumerate() {
        if let Some((n, f)) = it.moving {
            spans.push((p + 1, p + 1 + n, f));
        }
    }
    seq.into_iter()
        .enumerate()
        .map(|(k, it)| {
            let mut shift = 0.0;
            let mut visible = true;
            for &(first, end, f) in &spans {
                let n = (end - first) as f64;
                if k >= end {
                    shift -= (1.0 - f) * n * ROW_H as f64;
                } else if k >= first {
                    // a row of the moving folder shows once the opened part covers it
                    let revealed = f * n * ROW_H as f64;
                    visible &= ((k - first + 1) as f64 * ROW_H as f64) <= revealed + 0.5;
                }
            }
            DisplayRow { row: it.row, src: it.src, y: (k as i32 * ROW_H) + shift.round() as i32, visible, turn: it.turn }
        })
        .collect()
}

/// The chevron turned `fraction` of the way from pointing right to pointing down.
fn chevron_turned(buf: &mut Renderer, x: i32, y: i32, fraction: f64, c: [u8; 3]) {
    if fraction <= 0.0 {
        return chevron(buf, x, y, false, c);
    }
    if fraction >= 1.0 {
        return chevron(buf, x, y, true, c);
    }
    let (sin, cos) = (fraction * std::f64::consts::FRAC_PI_2).sin_cos();
    // the closed triangle about its centre, turned; the centre moves from the closed box's to the open box's
    let (cx, cy) = (x as f64 + 2.0 + 1.5 * fraction, y as f64 + 3.5 + 0.5 * fraction);
    let tri = [(-2.0f64, -3.5f64), (2.0, 0.0), (-2.0, 3.5)].map(|(px, py)| (cx + px * cos - py * sin, cy + px * sin + py * cos));
    let edge = |a: (f64, f64), b: (f64, f64), p: (f64, f64)| (b.0 - a.0) * (p.1 - a.1) - (b.1 - a.1) * (p.0 - a.0);
    for py in (cy as i32 - 5)..(cy as i32 + 5) {
        for px in (cx as i32 - 5)..(cx as i32 + 5) {
            let p = (px as f64 + 0.5, py as f64 + 0.5);
            let (e0, e1, e2) = (edge(tri[0], tri[1], p), edge(tri[1], tri[2], p), edge(tri[2], tri[0], p));
            if (e0 >= 0.0 && e1 >= 0.0 && e2 >= 0.0) || (e0 <= 0.0 && e1 <= 0.0 && e2 <= 0.0) {
                buf.fill_rect(px, py, 1, 1, c);
            }
        }
    }
}

/// Paint the tree into (x, y, width, height); returns nothing, never mutates state.
#[allow(clippy::too_many_arguments)]
pub fn draw(state: &TreeState, buf: &mut Renderer, theme: &Theme, font: &mut FontCache, icons: &mut IconCache, x: i32, y: i32, width: i32, height: i32) {
    let fg = theme.fg;
    let muted = theme.token("mut").unwrap_or(theme.mut_);
    let rows = layout(state, theme.reduce_motion, Instant::now());
    let plain: Vec<TreeRow> = state.rows();
    let sel = state.selected_index(&plain);
    let top = state.scroll as i32 * ROW_H;
    for d in rows.iter() {
        let ry = y + d.y - top;
        if !d.visible || ry + ROW_H <= y || ry >= y + height {
            continue;
        }
        let r = &d.row;
        if d.src.is_some() && sel == d.src {
            // BL5411: inset glass capsule with rim highlight per card-glass.md §4.4
            sankasi_toolkit::controls::draw_sidebar_selected_capsule(buf, theme, x + 8, ry + 2, width - 16, ROW_H - 4);
        }
        let cx = x + PAD + r.depth as i32 * INDENT;
        if r.entry.is_dir {
            chevron_turned(buf, cx + 2, ry + (ROW_H - 7) / 2, d.turn, muted);
        }
        let icon = crate::view::icon_for_entry(&r.entry);
        if let Some(bmp) = icons.get(&icon, 18, fg) {
            blit_icon(buf, &bmp, cx + 14, ry + (ROW_H - 18) / 2);
        }
        let name_x = cx + 14 + 18 + 8;
        let max_w = (x + width - name_x - 12).max(0) as f32;
        let mut name = r.entry.name.clone();
        while name.chars().count() > 1 && font.measure(&name) > max_w {
            name.pop();
        }
        if name != r.entry.name {
            name.push('\u{2026}');
        }
        let base = sankasi_toolkit::text::baseline_for_row(font, ry, ROW_H as u32);
        sankasi_toolkit::text::draw_text_baseline(buf, font, name_x, base, &name, fg);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// root/a/b/c/leaf.txt, root/a/b/c/other.txt, root/a/side.txt, root/z.txt
    fn fixture() -> tempfile::TempDir {
        let d = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(d.path().join("a/b/c")).unwrap();
        std::fs::write(d.path().join("a/b/c/leaf.txt"), "x").unwrap();
        std::fs::write(d.path().join("a/b/c/other.txt"), "x").unwrap();
        std::fs::write(d.path().join("a/side.txt"), "x").unwrap();
        std::fs::write(d.path().join("z.txt"), "x").unwrap();
        d
    }
    fn names(s: &TreeState) -> Vec<String> {
        s.rows().iter().map(|r| format!("{}{}", " ".repeat(r.depth), r.entry.name)).collect()
    }

    #[test]
    fn expands_three_levels_and_lists_children_indented() {
        let d = fixture();
        let mut s = TreeState::new(d.path(), false);
        assert_eq!(names(&s), ["a", "z.txt"]);
        for p in ["a", "a/b", "a/b/c"] {
            s.expand(&d.path().join(p));
        }
        assert_eq!(names(&s), ["a", " b", "  c", "   leaf.txt", "   other.txt", " side.txt", "z.txt"]);
    }

    #[test]
    fn collapse_and_reexpand_restores_selection_and_scroll() {
        let d = fixture();
        let mut s = TreeState::new(d.path(), false);
        for p in ["a", "a/b", "a/b/c"] {
            s.expand(&d.path().join(p));
        }
        let leaf = d.path().join("a/b/c/leaf.txt");
        s.select(&leaf);
        s.scroll = 3;
        s.collapse(&d.path().join("a"));
        assert_eq!(names(&s), ["a", "z.txt"]);
        assert_eq!(s.selected.as_deref(), Some(d.path().join("a").as_path()), "the hidden selection rides on the folder");
        s.scroll = 0;
        s.expand(&d.path().join("a"));
        assert_eq!(s.selected.as_deref(), Some(leaf.as_path()), "selection restored");
        assert_eq!(s.scroll, 3, "scroll offset restored");
        assert!(s.is_expanded(&d.path().join("a/b/c")), "deeper expansion kept");
    }

    #[test]
    fn a_moved_selection_is_not_overridden_by_the_restore() {
        let d = fixture();
        let mut s = TreeState::new(d.path(), false);
        s.expand(&d.path().join("a"));
        s.select(&d.path().join("a/side.txt"));
        s.collapse(&d.path().join("a"));
        s.select(&d.path().join("z.txt"));
        s.expand(&d.path().join("a"));
        assert_eq!(s.selected.as_deref(), Some(d.path().join("z.txt").as_path()));
    }

    #[test]
    fn left_collapses_then_goes_to_parent_and_right_expands_then_enters() {
        let d = fixture();
        let a = d.path().join("a");
        let mut s = TreeState::new(d.path(), false);
        s.select(&a);
        assert!(s.right(), "Right expands a collapsed folder");
        assert!(s.is_expanded(&a));
        assert!(s.right(), "Right on an expanded folder enters its first child");
        assert_eq!(s.selected.as_deref(), Some(a.join("b").as_path()));
        assert!(s.left(), "Left on a collapsed child selects the parent");
        assert_eq!(s.selected.as_deref(), Some(a.as_path()));
        assert!(s.left(), "Left on an expanded node collapses it");
        assert!(!s.is_expanded(&a));
        assert!(!s.left(), "Left at the top level does nothing");
        s.select(&d.path().join("z.txt"));
        assert!(!s.right(), "a file has nothing to expand");
    }

    #[test]
    fn up_down_keep_the_row_visible_without_wrapping() {
        let d = fixture();
        let mut s = TreeState::new(d.path(), false);
        s.expand(&d.path().join("a"));
        s.move_sel(1, 2);
        assert_eq!(s.selected.as_deref(), Some(d.path().join("a").as_path()));
        s.move_sel(100, 2);
        assert_eq!(s.selected.as_deref(), Some(d.path().join("z.txt").as_path()));
        assert_eq!(s.scroll, s.rows().len() - 2, "scrolled so the last row is the bottom one");
        s.move_sel(-100, 2);
        assert_eq!(s.scroll, 0);
    }

    #[test]
    fn expansion_state_is_per_tab() {
        let d = fixture();
        let mut store = TreeStore::default();
        store.ensure(1, d.path(), false).expand(&d.path().join("a"));
        assert!(store.ensure(1, d.path(), false).is_expanded(&d.path().join("a")), "same tab keeps it");
        assert!(!store.ensure(2, d.path(), false).is_expanded(&d.path().join("a")), "another tab starts collapsed");
        assert!(store.peek(1, d.path()).unwrap().is_expanded(&d.path().join("a")), "switching back finds it");
        let sub = d.path().join("a");
        assert!(store.ensure(1, &sub, false).rows().iter().all(|r| r.depth == 0), "a new folder restarts the tab tree");
    }

    #[test]
    fn pointer_hit_finds_row_and_chevron() {
        let d = fixture();
        let mut s = TreeState::new(d.path(), false);
        s.expand(&d.path().join("a"));
        let rows = s.rows();
        assert_eq!(s.hit(&rows, PAD + 4, 3, 400), Some((0, true)));
        assert_eq!(s.hit(&rows, 200, 3, 400), Some((0, false)));
        assert_eq!(s.hit(&rows, 200, ROW_H + 3, 400).unwrap().0, 1);
        assert_eq!(s.hit(&rows, 200, ROW_H * 40, 400), None);
    }

    /// Leftmost x (view-relative px) where a row band differs from the background.
    fn leftmost(frame: &Renderer, bg: u32, y: i32, h: i32) -> Option<i32> {
        let (pw, _) = frame.size_px();
        (0..pw as i32).find(|&px| (frame.px(y)..frame.px(y + h)).any(|row| frame.pixels()[row as usize * pw as usize + px as usize] != bg))
    }

    #[test]
    fn headless_render_indents_children_and_highlights_the_selection() {
        let d = fixture();
        let theme = Theme::dark();
        let mut s = TreeState::new(d.path(), false);
        s.expand(&d.path().join("a"));
        s.select(&d.path().join("a/b"));
        let mut frame = Renderer::new_scaled_f(480, 240, 1.0);
        frame.clear(theme.bg);
        draw(&s, &mut frame, &theme, &mut FontCache::new(13.0), &mut IconCache::new(), 0, 0, 480, 240);
        let bg = sankasi_toolkit::render::rgb_to_u32(theme.bg);
        // rows: a, b (selected), side.txt (depth 1), z.txt (depth 0)
        let child = leftmost(&frame, bg, ROW_H * 2 + 4, ROW_H - 8).expect("child row draws");
        let top = leftmost(&frame, bg, ROW_H * 3 + 4, ROW_H - 8).expect("top row draws");
        assert!(child >= top + INDENT - 2, "child icon is indented by one level: {child} vs {top}");
        let (pw, _) = frame.size_px();
        let row_px = |y: i32| -> Vec<u32> { frame.pixels()[frame.px(y) as usize * pw as usize..(frame.px(y) as usize + 1) * pw as usize].to_vec() };
        assert_ne!(row_px(ROW_H + ROW_H / 2).iter().filter(|p| **p != bg).count(), 0, "selected row is painted");
        assert_ne!(row_px(ROW_H + ROW_H / 2), row_px(ROW_H * 3 + ROW_H / 2), "the selected row differs from a plain row");
    }

    /// BL1754: the rows below an expanding folder slide down from y to y + n * ROW_H, monotonically, over the token's settle
    /// time, with the chevron turning on the same progress; collapse runs in reverse; Reduce motion is instant.
    #[test]
    fn bl1754_rows_below_slide_monotonically_by_the_revealed_height() {
        let d = fixture();
        let mut s = TreeState::new(d.path(), false);
        let a = d.path().join("a");
        let t0 = Instant::now();
        let y_of = |rows: &[DisplayRow], name: &str| rows.iter().find(|r| r.row.entry.name == name).unwrap().y;
        let rows = layout(&s, false, t0);
        let y0 = y_of(&rows, "z.txt");
        assert_eq!(y0, ROW_H, "a, z.txt");
        s.expand(&a);
        // a's two children (b, side.txt) are revealed
        let n = 2;
        let mut last = y0;
        let mut settled_at = None;
        for ms in (0..1500).step_by(8) {
            let rows = layout(&s, false, t0 + std::time::Duration::from_millis(ms));
            let y = y_of(&rows, "z.txt");
            assert!(y >= last, "{ms} ms: monotone ({last} -> {y})");
            assert!(y <= y0 + n * ROW_H, "{ms} ms: never past the final place ({y})");
            let turn = rows.iter().find(|r| r.row.entry.name == "a").unwrap().turn;
            let revealed = (y - y0) as f64 / (n * ROW_H) as f64;
            assert!((turn - revealed).abs() <= 0.06, "{ms} ms: chevron {turn} vs rows {revealed}");
            if y == y0 + n * ROW_H && settled_at.is_none() {
                settled_at = Some(ms);
            }
            last = y;
        }
        assert!(settled_at.is_some_and(|ms| ms > 50 && ms < 700), "it settles within the token's time: {settled_at:?}");
        assert!(last == y0 + n * ROW_H && !animating());
        // a revealed child row shows only once the opened part covers it
        s.collapse(&a);
        let rows = layout(&s, false, t0 + std::time::Duration::from_millis(1600));
        assert!(rows.iter().any(|r| r.src.is_none()), "collapse keeps the rows while it closes");
        let mut last = y0 + n * ROW_H;
        for ms in (1600..3200).step_by(8) {
            let y = y_of(&layout(&s, false, t0 + std::time::Duration::from_millis(ms)), "z.txt");
            assert!(y <= last, "{ms} ms: collapse runs in reverse ({last} -> {y})");
            last = y;
        }
        assert_eq!(last, y0, "and ends where it began");
        assert!(!animating());
    }

    #[test]
    fn bl1754_reduced_motion_expands_at_once() {
        let d = fixture();
        let mut s = TreeState::new(d.path(), false);
        let t0 = Instant::now();
        layout(&s, true, t0);
        s.expand(&d.path().join("a"));
        let rows = layout(&s, true, t0 + std::time::Duration::from_millis(1));
        let z = rows.iter().find(|r| r.row.entry.name == "z.txt").unwrap().y;
        assert_eq!(z, 3 * ROW_H, "the rows below are already in their final place");
        assert!(rows.iter().all(|r| r.visible) && !animating());
    }
}
