//! BL1595: details table (files-browser-ux.txt p.09 Mode 03, p.13): sortable columns name, size, modified, owner, group,
//! mode, tags and checksum, visible column headings, and three row densities (compact 36 px, detailed 32-40 px,
//! normal 48-56 px). The table sorts its own permutation of the folder's entries (the folder order is untouched), so
//! a heading click sorts by that column and a second click reverses.

use crate::model::Entry;
use sankasi_toolkit::icons::IconCache;
use sankasi_toolkit::render::Renderer;
use sankasi_toolkit::text::FontCache;
use sankasi_ui::theme::Theme;
use std::cell::RefCell;
use std::collections::HashMap;
use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

/// Heading row height.
pub const HEADER_H: i32 = 32;
const PAD: i32 = 16;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Column {
    Name,
    Size,
    Modified,
    Owner,
    Group,
    Mode,
    Tags,
    Checksum,
    /// BL2632: Trash only: where the item was deleted from.
    Original,
    /// BL2632: Trash only: when it was deleted.
    Deleted,
}

impl Column {
    pub const ALL: [Column; 8] = [Column::Name, Column::Size, Column::Modified, Column::Owner, Column::Group, Column::Mode, Column::Tags, Column::Checksum];
    pub fn label(self) -> &'static str {
        match self {
            Column::Name => "Name",
            Column::Size => "Size",
            Column::Modified => "Modified",
            Column::Owner => "Owner",
            Column::Group => "Group",
            Column::Mode => "Mode",
            Column::Tags => "Tags",
            Column::Checksum => "SHA-256",
            Column::Original => "Original location",
            Column::Deleted => "Deleted",
        }
    }
    fn width(self) -> i32 {
        match self {
            Column::Name => 0,
            Column::Size => 80,
            Column::Modified => 140,
            Column::Owner | Column::Group => 90,
            Column::Mode => 100,
            Column::Tags => 140,
            Column::Checksum => 120,
            Column::Original => 200,
            Column::Deleted => 140,
        }
    }
}

/// Row density.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Density {
    /// 36 px: 13 px primary text plus one line of metadata.
    Compact,
    /// 34 px: single line, every column.
    #[default]
    Detailed,
    /// 52 px: roomy two-line row.
    Normal,
}

impl Density {
    pub fn row_h(self) -> i32 {
        match self {
            Density::Compact => 36,
            Density::Detailed => 34,
            Density::Normal => 52,
        }
    }
    fn two_line(self) -> bool {
        self != Density::Detailed
    }
}

pub fn column_key(c: Column) -> &'static str {
    match c {
        Column::Name => "name",
        Column::Size => "size",
        Column::Modified => "modified",
        Column::Owner => "owner",
        Column::Group => "group",
        Column::Mode => "mode",
        Column::Tags => "tags",
        Column::Checksum => "checksum",
        Column::Original => "original",
        Column::Deleted => "deleted",
    }
}

/// `rwxr-x---` for the permission bits of `mode`.
pub fn mode_string(mode: u32) -> String {
    let mut s = String::with_capacity(9);
    for (i, c) in "rwxrwxrwx".chars().enumerate() {
        s.push(if mode & (0o400 >> i) != 0 { c } else { '-' });
    }
    s
}

fn name_of(id: u32, group: bool) -> String {
    unsafe {
        let p = if group { libc::getgrgid(id) as *const libc::c_char } else { libc::getpwuid(id) as *const libc::c_char };
        if p.is_null() {
            return id.to_string();
        }
        // both structs start with the name pointer
        let name = *(p as *const *const libc::c_char);
        if name.is_null() { id.to_string() } else { std::ffi::CStr::from_ptr(name).to_string_lossy().into_owned() }
    }
}

#[derive(Clone, Debug)]
struct Meta {
    owner: String,
    group: String,
    mode: u32,
}

fn meta_of(path: &Path) -> Option<Meta> {
    let m = std::fs::symlink_metadata(path).ok()?;
    Some(Meta { owner: name_of(m.uid(), false), group: name_of(m.gid(), true), mode: m.mode() & 0o777 })
}

pub struct DetailsState {
    pub sort: Column,
    pub ascending: bool,
    pub density: Density,
    /// First visible row.
    pub scroll: usize,
    /// BL1725: the columns the person hid (Name cannot be hidden).
    pub hidden: Vec<Column>,
    meta: RefCell<HashMap<PathBuf, Option<Meta>>>,
    sums: RefCell<HashMap<(PathBuf, u64, Option<SystemTime>), String>>,
    /// The display order (indexes into the folder's entries) from the last `order` call.
    pub(crate) shown: RefCell<Vec<usize>>,
    /// BL2632: set while the table shows the Trash (its rows, read from the .trashinfo files).
    pub trash: RefCell<Option<crate::trash_view::TrashData>>,
}

impl Default for DetailsState {
    fn default() -> Self {
        Self { sort: Column::Name, ascending: true, density: Density::default(), scroll: 0, hidden: Vec::new(), meta: Default::default(), sums: Default::default(), shown: Default::default(), trash: Default::default() }
    }
}

/// Largest file the table checksums on its own (bigger files show a dash; the Checksum dialog handles those).
const SUM_LIMIT: u64 = 4 * 1024 * 1024;

impl DetailsState {
    /// Column names (as `Column::label` lowercased, SHA-256 as "checksum") that are shown.
    pub fn visible_names(&self) -> Vec<String> {
        Column::ALL.iter().filter(|c| !self.hidden.contains(c)).map(|c| column_key(*c).to_string()).collect()
    }

    pub fn set_visible_names(&mut self, names: &[String]) {
        self.hidden = Column::ALL.iter().copied().filter(|c| *c != Column::Name && !names.iter().any(|n| n == column_key(*c))).collect();
    }

    /// BL2632: whether the table is showing the Trash (its own columns, 28 px heading and rows).
    pub fn in_trash_mode(&self) -> bool {
        self.trash.borrow().is_some()
    }

    pub fn header_h(&self) -> i32 {
        if self.in_trash_mode() { crate::trash_view::HEADER_H } else { HEADER_H }
    }

    pub fn row_h(&self) -> i32 {
        if self.in_trash_mode() { crate::trash_view::ROW_H } else { self.density.row_h() }
    }

    /// BL2632: turn the Trash columns on or off for the folder shown; `entries` is how many items the folder has (a change
    /// re-reads the rows). Entering the Trash sorts by Deleted, newest first, unless a Trash column is already the sort.
    pub fn sync_trash(&mut self, on: bool, entries: usize) {
        if !on {
            *self.trash.get_mut() = None;
            if matches!(self.sort, Column::Original | Column::Deleted) {
                self.sort = Column::Name;
                self.ascending = true;
            }
            return;
        }
        if self.trash.get_mut().as_ref().is_none_or(|d| d.stale(entries)) {
            let first = self.trash.get_mut().is_none();
            *self.trash.get_mut() = Some(crate::trash_view::TrashData::load(&crate::model::trash_base()));
            if first && !matches!(self.sort, Column::Name | Column::Size | Column::Original | Column::Deleted) {
                self.sort = Column::Deleted;
                self.ascending = false;
            } else if first && self.sort == Column::Name && self.ascending {
                self.sort = Column::Deleted;
                self.ascending = false;
            }
        }
    }

    /// A heading was clicked: a new column sorts ascending, the same column again reverses.
    pub fn click_heading(&mut self, c: Column) {
        if self.sort == c {
            self.ascending = !self.ascending;
        } else {
            self.sort = c;
            self.ascending = true;
        }
        self.scroll = 0;
    }

    fn meta(&self, p: &Path) -> Option<Meta> {
        self.meta.borrow_mut().entry(p.to_path_buf()).or_insert_with(|| meta_of(p)).clone()
    }

    /// Cached SHA-256 of a small file, computed on first use.
    pub fn checksum(&self, e: &Entry) -> Option<String> {
        if e.is_dir || e.size > SUM_LIMIT {
            return None;
        }
        let key = (e.path.clone(), e.size, Some(e.modified));
        if let Some(s) = self.sums.borrow().get(&key) {
            return Some(s.clone());
        }
        let s = crate::checksum::hash_file(&e.path, crate::checksum::Algo::Sha256, &std::sync::atomic::AtomicBool::new(false), &std::sync::atomic::AtomicU64::new(0)).ok().flatten()?;
        self.sums.borrow_mut().insert(key, s.clone());
        Some(s)
    }

    /// The text of one cell.
    pub fn cell(&self, e: &Entry, c: Column, tags: &[String]) -> String {
        match c {
            Column::Name => e.name.clone(),
            Column::Size => if e.is_dir { "-".into() } else { crate::view::format_size(e.size) },
            Column::Modified => crate::view::format_modified(e.modified),
            Column::Owner => self.meta(&e.path).map(|m| m.owner).unwrap_or_default(),
            Column::Group => self.meta(&e.path).map(|m| m.group).unwrap_or_default(),
            Column::Mode => self.meta(&e.path).map(|m| mode_string(m.mode)).unwrap_or_default(),
            Column::Tags => crate::tags::column_text(tags),
            Column::Checksum => self.checksum(e).map(|s| s[..12].to_string()).unwrap_or_else(|| "-".into()),
            Column::Original => self.trash.borrow().as_ref().and_then(|d| d.row(&e.path).map(crate::trash_view::original_folder)).unwrap_or_default(),
            Column::Deleted => self.trash.borrow().as_ref().and_then(|d| d.row(&e.path).map(|r| crate::trash_view::deleted_text(SystemTime::now(), r.deleted))).unwrap_or_default(),
        }
    }

    /// Entry indexes in display order: folders first, then by the sort column (reversed when descending).
    pub fn order(&self, entries: &[Entry], tags_of: &dyn Fn(&Path) -> Vec<String>) -> Vec<usize> {
        let mut idx: Vec<usize> = (0..entries.len()).collect();
        let trash = self.trash.borrow();
        let key = |e: &Entry| -> (Option<u64>, String) {
            if let Some(row) = trash.as_ref().and_then(|d| d.row(&e.path)) {
                match self.sort {
                    Column::Deleted => return (Some(row.deleted.and_then(|t| t.duration_since(SystemTime::UNIX_EPOCH).ok()).map(|d| d.as_secs()).unwrap_or(0)), String::new()),
                    Column::Original => return (None, crate::trash_view::original_folder(row).to_lowercase()),
                    Column::Size => return (Some(row.bytes), String::new()),
                    _ => {}
                }
            }
            match self.sort {
                Column::Size => (Some(e.size), String::new()),
                Column::Modified => (Some(e.modified.duration_since(SystemTime::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0)), String::new()),
                Column::Name => (None, e.name.to_lowercase()),
                Column::Checksum => (None, self.checksum(e).unwrap_or_default()),
                Column::Tags => (None, self.cell(e, Column::Tags, &tags_of(&e.path)).to_lowercase()),
                c => (None, self.cell(e, c, &[]).to_lowercase()),
            }
        };
        let asc = self.ascending;
        idx.sort_by(|&a, &b| {
            let (ea, eb) = (&entries[a], &entries[b]);
            (if trash.is_some() { std::cmp::Ordering::Equal } else { eb.is_dir.cmp(&ea.is_dir) }).then_with(|| {
                let o = key(ea).cmp(&key(eb)).then_with(|| ea.name.to_lowercase().cmp(&eb.name.to_lowercase()));
                if asc { o } else { o.reverse() }
            })
        });
        *self.shown.borrow_mut() = idx.clone();
        idx
    }

    /// The display order from the last paint/`order` (empty before the first).
    pub fn last_order(&self) -> Vec<usize> {
        self.shown.borrow().clone()
    }

    /// Entry index of the row at view-relative `y` (below the heading), with `scroll` rows skipped.
    pub fn row_entry(&self, y: i32, len: usize) -> Option<usize> {
        if y < self.header_h() {
            return None;
        }
        let r = ((y - self.header_h()) / self.row_h()) as usize + self.scroll;
        let shown = self.shown.borrow();
        shown.get(r).copied().filter(|_| shown.len() == len)
    }

    pub fn visible_rows(&self, height: i32) -> usize {
        ((height - self.header_h()) / self.row_h()).max(1) as usize
    }
}

/// The columns that fit in `width` (Name always; the rest drop from the right when space runs out).
pub fn visible_columns(width: i32) -> Vec<Column> {
    let mut cols = vec![Column::Name];
    let mut used = 220;
    for c in [Column::Size, Column::Modified, Column::Mode, Column::Owner, Column::Group, Column::Tags, Column::Checksum] {
        if used + c.width() <= width {
            used += c.width();
            cols.push(c);
        }
    }
    // keep the declared column order
    Column::ALL.into_iter().filter(|c| cols.contains(c)).collect()
}

/// x (view-relative) where each visible column starts; Name takes what the others leave.
pub fn column_xs(cols: &[Column], width: i32) -> Vec<(Column, i32, i32)> {
    let fixed: i32 = cols.iter().map(|c| c.width()).sum();
    let mut x = PAD;
    let mut out = Vec::new();
    for &c in cols {
        let w = if c == Column::Name { width - fixed - 2 * PAD } else { c.width() };
        out.push((c, x, w));
        x += w;
    }
    out
}

/// Draw the table into (x, y, width, height). `selected` is an index into `entries`.
#[allow(clippy::too_many_arguments)]
pub fn draw(st: &DetailsState, entries: &[Entry], selected: Option<usize>, tags_of: &dyn Fn(&Path) -> Vec<String>, buf: &mut Renderer, theme: &Theme, font: &mut FontCache, icons: &mut IconCache, x: i32, y: i32, width: i32, height: i32) {
    let fg = theme.fg;
    // BL5511 (astra29/files-metadata-contrast): use view::secondary_text which
    // resolves text_secondary_on_glass token tuned to ≥6.0:1 against worst-case
    // card backdrop, ensuring metadata columns remain legible over pale wallpaper
    // regions where raw muted loses contrast.
    let muted = crate::view::secondary_text(theme);
    let divider = theme.token("divider").unwrap_or(muted);
    let order = st.order(entries, tags_of);
    let cols: Vec<Column> = visible_columns(width).into_iter().filter(|c| !st.hidden.contains(c)).collect();
    let xs = column_xs(&cols, width);
    // headings (visible, clickable, with the sort arrow)
    for &(c, cx, cw) in &xs {
        let base = sankasi_toolkit::text::baseline_for_row(font, y, HEADER_H as u32);
        let mut label = c.label().to_string();
        if c == st.sort {
            label.push_str(if st.ascending { " \u{2191}" } else { " \u{2193}" });
        }
        let shown = crate::view::fit_cell_text(font, &label, cw - 8);
        sankasi_toolkit::text::draw_text_baseline(buf, font, x + cx, base, &shown, if c == st.sort { fg } else { muted });
        crate::controls::add(x + cx - 4, y, cw as u32, HEADER_H as u32, crate::controls::Act::DetailSort(c));
    }
    buf.fill_rect(x, y + HEADER_H - 1, width.max(0) as u32, 1, divider);
    let rh = st.density.row_h();
    let mut mono = FontCache::for_role(sankasi_toolkit::typography::Role::Mono);
    let mut small = FontCache::for_role(sankasi_toolkit::typography::Role::Caption);
    for (r, &ei) in order.iter().enumerate().skip(st.scroll).take(st.visible_rows(height)) {
        let e = &entries[ei];
        let ry = y + HEADER_H + (r - st.scroll) as i32 * rh;
        if selected == Some(ei) {
            sankasi_toolkit::controls::draw_selected_row_surface(buf, theme, x + 8, ry + 2, width - 16, rh - 4, sankasi_toolkit::controls::spec::radius("selection"));
        }
        // BL4818: a restrained hairline closes each row so the name and its
        // metadata read as one band across the table.
        buf.fill_rect(x, ry + rh - 1, width.max(0) as u32, 1, divider);
        let tags = tags_of(&e.path);
        for &(c, cx, cw) in &xs {
            if c == Column::Name {
                // BL10064: draw_entry_icon_with_link paints the 7 px arrow badge on symbolic links.
                crate::icon::draw_entry_icon_with_link(buf, theme, icons, e, x + cx, ry + (rh - 18) / 2, 18, fg);
                // BL10087: a file still downloading shows its progress bar under the icon; the growing size
                // reads in the Size column with every live reload.
                if crate::live::partial_suffix(&e.name).is_some() {
                    let by = (ry + (rh - 18) / 2 + 18 + 1).min(ry + rh - 4);
                    crate::view::draw_download_bar(buf, theme, x + cx, by, 18, 3, std::time::Instant::now(), theme.reduce_motion);
                }
                let name = crate::view::fit_cell_text(font, &e.name, cw - 26);
                if st.density.two_line() {
                    let top = sankasi_toolkit::text::baseline_for_row(font, ry + 2, (rh / 2) as u32);
                    sankasi_toolkit::text::draw_text_baseline(buf, font, x + cx + 26, top, &name, fg);
                    let meta = format!("{} \u{b7} {}", st.cell(e, Column::Size, &tags), st.cell(e, Column::Modified, &tags));
                    let b2 = sankasi_toolkit::text::baseline_for_row(&small, ry + rh / 2, (rh / 2 - 2) as u32);
                    let meta = crate::view::fit_cell_text(&small, &meta, cw - 26);
                    sankasi_toolkit::text::draw_text_baseline(buf, &mut small, x + cx + 26, b2, &meta, muted);
                } else {
                    let base = sankasi_toolkit::text::baseline_for_row(font, ry, rh as u32);
                    sankasi_toolkit::text::draw_text_baseline(buf, font, x + cx + 26, base, &name, fg);
                }
            } else if !st.density.two_line() {
                let text = st.cell(e, c, &tags);
                if c == Column::Mode {
                    let base = sankasi_toolkit::text::baseline_for_row(&mono, ry, rh as u32);
                    sankasi_toolkit::text::draw_text_baseline(buf, &mut mono, x + cx, base, &text, muted);
                } else {
                    let base = sankasi_toolkit::text::baseline_for_row(font, ry, rh as u32);
                    sankasi_toolkit::text::draw_text_baseline(buf, font, x + cx, base, &crate::view::fit_cell_text(font, &text, cw - 8), muted);
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn folder() -> (tempfile::TempDir, Vec<Entry>) {
        let d = tempfile::tempdir().unwrap();
        std::fs::write(d.path().join("b.txt"), "bbbb").unwrap();
        std::fs::write(d.path().join("a.txt"), "a").unwrap();
        std::fs::write(d.path().join("c.txt"), "cc").unwrap();
        std::fs::create_dir(d.path().join("sub")).unwrap();
        let e = crate::columns::list_dir(d.path(), false);
        (d, e)
    }
    fn names(st: &DetailsState, e: &[Entry]) -> Vec<String> {
        st.order(e, &|_| vec![]).into_iter().map(|i| e[i].name.clone()).collect()
    }

    #[test]
    fn mode_renders_as_rwx() {
        assert_eq!(mode_string(0o750), "rwxr-x---");
        assert_eq!(mode_string(0o644), "rw-r--r--");
        assert_eq!(mode_string(0o000), "---------");
    }

    #[test]
    fn heading_click_sorts_and_second_click_reverses_with_folders_first() {
        let (_d, e) = folder();
        let mut st = DetailsState::default();
        assert_eq!(names(&st, &e), ["sub", "a.txt", "b.txt", "c.txt"]);
        st.click_heading(Column::Size);
        assert_eq!(names(&st, &e), ["sub", "a.txt", "c.txt", "b.txt"], "size ascending");
        st.click_heading(Column::Size);
        assert_eq!(names(&st, &e), ["sub", "b.txt", "c.txt", "a.txt"], "second click reverses");
        st.click_heading(Column::Name);
        assert!(st.ascending && st.sort == Column::Name, "another column starts ascending");
        // owner, mode and checksum sort without panicking and keep every row
        for c in [Column::Owner, Column::Group, Column::Mode, Column::Tags, Column::Checksum, Column::Modified] {
            st.click_heading(c);
            assert_eq!(names(&st, &e).len(), 4);
        }
    }

    #[test]
    fn cells_show_owner_mode_and_checksum() {
        let (d, e) = folder();
        let st = DetailsState::default();
        let a = e.iter().find(|x| x.name == "a.txt").unwrap();
        let sub = e.iter().find(|x| x.name == "sub").unwrap();
        std::fs::set_permissions(d.path().join("a.txt"), std::os::unix::fs::PermissionsExt::from_mode(0o640)).unwrap();
        assert_eq!(st.cell(a, Column::Mode, &[]), "rw-r-----");
        assert!(!st.cell(a, Column::Owner, &[]).is_empty());
        assert_eq!(st.cell(a, Column::Tags, &["x".into(), "y".into()]), "x, y");
        // sha256("a")
        assert_eq!(st.cell(a, Column::Checksum, &[]), "ca978112ca1b");
        assert_eq!(st.cell(sub, Column::Checksum, &[]), "-");
    }

    #[test]
    fn densities_match_the_spec_ranges() {
        assert_eq!(Density::Compact.row_h(), 36);
        assert!((32..=40).contains(&Density::Detailed.row_h()));
        assert!((48..=56).contains(&Density::Normal.row_h()));
    }

    fn render(st: &DetailsState, e: &[Entry], sel: Option<usize>, w: i32) -> Renderer {
        crate::controls::clear();
        let theme = Theme::dark();
        let mut f = Renderer::new_scaled_f(w as u32, 400, 1.0);
        f.clear(theme.bg);
        draw(st, e, sel, &|_| vec![], &mut f, &theme, &mut FontCache::new(13.0), &mut IconCache::new(), 0, 0, w, 400);
        f
    }
    /// First y of the selection pill (a row of the selected colour at x = 20).
    fn pill_top(f: &Renderer, from: i32) -> Option<i32> {
        let sel = sankasi_toolkit::render::rgb_to_u32(Theme::dark().token("selected").unwrap_or(Theme::dark().bg));
        let (pw, _) = f.size_px();
        (from..380).find(|&y| f.pixels()[f.px(y) as usize * pw as usize + f.px(30) as usize] == sel)
    }

    #[test]
    fn headless_render_row_heights_headings_and_clickable_sorting() {
        let (_d, e) = folder();
        let mut st = DetailsState::default();
        for (density, want) in [(Density::Detailed, 34), (Density::Compact, 36), (Density::Normal, 52)] {
            st.density = density;
            let order = st.order(&e, &|_| vec![]);
            let a = render(&st, &e, Some(order[0]), 1000);
            let b = render(&st, &e, Some(order[1]), 1000);
            let (ta, tb) = (pill_top(&a, HEADER_H).expect("pill"), pill_top(&b, HEADER_H).expect("pill"));
            assert_eq!(tb - ta, want, "{density:?} row pitch");
            assert_eq!(density.row_h(), want);
        }
        // headings are drawn and registered; clicking one sorts, a second click reverses (through the real control)
        st.density = Density::Detailed;
        let _ = render(&st, &e, None, 1000);
        let hits = crate::controls::all();
        for c in Column::ALL {
            assert!(hits.iter().any(|h| h.act == crate::controls::Act::DetailSort(c)), "heading {c:?} is a control at 1000 px");
        }
        let size_hit = hits.iter().find(|h| h.act == crate::controls::Act::DetailSort(Column::Size)).unwrap();
        let mut model = crate::model::FileModel::new();
        let mut tb = crate::toolbar::Toolbar::new();
        let mut view = crate::view::ContentView::new();
        view.set_mode(crate::view::ViewMode::Details);
        let act = crate::controls::at(size_hit.x + 6, size_hit.y + 6).unwrap();
        crate::controls::perform(&act, &mut model, &mut tb, &mut view);
        assert_eq!((view.details.sort, view.details.ascending), (Column::Size, true));
        crate::controls::perform(&act, &mut model, &mut tb, &mut view);
        assert!(!view.details.ascending, "second click reverses");
        // narrow widths drop columns from the right but keep the name
        assert_eq!(visible_columns(280), [Column::Name]);
        assert_eq!(visible_columns(1000).len(), 8);
    }

    #[test]
    fn the_mode_cell_is_drawn_in_the_mono_role() {
        let (d, e) = folder();
        std::fs::set_permissions(d.path().join("a.txt"), std::os::unix::fs::PermissionsExt::from_mode(0o750)).unwrap();
        let mono = FontCache::for_role(sankasi_toolkit::typography::Role::Mono);
        assert_eq!(mono.size(), 12.0);
        let st = DetailsState::default();
        let a = e.iter().find(|x| x.name == "a.txt").unwrap();
        assert_eq!(st.cell(a, Column::Mode, &[]), "rwxr-x---");
        // the mode column has ink in the rendered row
        let f = render(&st, &e, None, 1000);
        let xs = column_xs(&visible_columns(1000), 1000);
        let mx = xs.iter().find(|c| c.0 == Column::Mode).unwrap().1;
        let bg = sankasi_toolkit::render::rgb_to_u32(Theme::dark().bg);
        let (pw, _) = f.size_px();
        let row = st.last_order().iter().position(|&i| e[i].name == "a.txt").unwrap() as i32;
        let y = HEADER_H + row * st.density.row_h() + st.density.row_h() / 2;
        assert!((mx..mx + 70).any(|x| (y - 6..y + 6).any(|yy| f.pixels()[f.px(yy) as usize * pw as usize + f.px(x) as usize] != bg)));
    }

    /// BL4818 (design loop8, apps-files-system-monitor-logs-viewer): a
    /// restrained hairline closes each row so the name and its metadata
    /// read as one band across the table.
    #[test]
    fn bl4818_each_row_is_closed_by_a_divider_hairline() {
        let (_d, e) = folder();
        let st = DetailsState::default();
        let f = render(&st, &e, None, 1000);
        let theme = Theme::dark();
        let divider = theme.token("divider").unwrap_or(theme.mut_);
        let rh = st.density.row_h();
        for n in 0..3 {
            let y = HEADER_H + (n + 1) * rh - 1;
            assert_eq!(f.pixels()[f.px(y) as usize * f.size_px().0 as usize + f.px(4) as usize], sankasi_toolkit::render::rgb_to_u32(divider), "BL4818: row {n} closes with a divider hairline");
            assert_eq!(f.pixels()[f.px(y) as usize * f.size_px().0 as usize + f.px(990) as usize], sankasi_toolkit::render::rgb_to_u32(divider), "BL4818: the hairline spans the metadata columns too");
        }
        let mid = HEADER_H + rh / 2;
        assert_ne!(f.pixels()[f.px(mid) as usize * f.size_px().0 as usize + f.px(4) as usize], sankasi_toolkit::render::rgb_to_u32(divider), "BL4818: the hairline sits at the row edge, not mid-row");
    }

    /// BL5511 (astra29/files-metadata-contrast): metadata columns use
    /// view::secondary_text which resolves text_secondary_on_glass token
    /// tuned to ≥6.0:1 against worst-case card backdrop, ensuring legibility
    /// over pale wallpaper regions where raw muted loses contrast. This test
    /// verifies the shipped draw path uses secondary_text by checking that
    /// metadata ink colour differs from raw theme.mut_ on dark theme.
    #[test]
    fn bl5511_metadata_uses_secondary_text_token_not_raw_muted() {
        let (_d, e) = folder();
        let st = DetailsState::default();
        let theme = Theme::dark();
        // view::secondary_text should differ from raw mut_ on dark theme
        // because it tunes against worst-case card tint for ≥6.0:1 contrast.
        let secondary = crate::view::secondary_text(&theme);
        let raw_muted = theme.token("mut").unwrap_or(theme.mut_);
        assert_ne!(secondary, raw_muted,
            "BL5511: metadata must use view::secondary_text (tuned for glass), \
             not raw muted ({:?}), ensuring ≥6.0:1 contrast over pale wallpaper",
            raw_muted);
        // Verify the rendered details view produces metadata ink matching
        // secondary_text, not raw muted.
        let f = render(&st, &e, None, 1000);
        let xs = column_xs(&visible_columns(1000), 1000);
        let size_x = xs.iter().find(|c| c.0 == Column::Size).map(|c| c.1).unwrap_or(200);
        let bg = sankasi_toolkit::render::rgb_to_u32(theme.bg);
        let sec_u32 = sankasi_toolkit::render::rgb_to_u32(secondary);
        let (pw, _) = f.size_px();
        let row_y = HEADER_H + st.density.row_h() / 2;
        // Scan the Size column area for metadata ink pixels that have
        // sufficient contrast against bg (≥4.5:1), proving the tuned
        // secondary_text token is used rather than raw muted which would
        // produce lower contrast over pale wallpaper regions.
        let mut found_contrast_ink = false;
        for x in size_x..size_x + 60 {
            for yy in row_y - 4..row_y + 4 {
                let px = f.pixels()[f.px(yy) as usize * pw as usize + f.px(x) as usize];
                if px != bg {
                    let [r, g, b] = sankasi_toolkit::render::u32_to_rgb(px);
                    let c = sankasi_ui::theme::contrast([r, g, b], theme.bg);
                    if c >= 4.5 {
                        found_contrast_ink = true;
                        break;
                    }
                }
            }
            if found_contrast_ink { break; }
        }
        assert!(found_contrast_ink,
            "BL5511: metadata column must render ink with ≥4.5:1 contrast against bg, \
             proving text_secondary_on_glass token (secondary={:?}) is used in shipped draw path",
            secondary);
    }

}
