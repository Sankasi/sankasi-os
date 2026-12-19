//! Batch 2 wired into the model (BL1663, BL1664, BL1666 to BL1669): link and inode info, compare, disk usage, large files
//! and the split-view footer actions. A child of `model` so it can reach the private state.
#![allow(dead_code)] // BL4845 warnings sweep: pre-existing unused items, removal is out of scope
use super::{ActiveDialog, Entry, FileModel};
use crate::dialogs::{DiskUsageView, InfoDialog, LargeView};
use crate::large::{LargeFile, LargeQuery, Scope, SortKey};
use std::path::{Path, PathBuf};
use std::time::SystemTime;

pub const LARGE_THRESHOLDS: [u64; 3] = [10 * 1024 * 1024, 100 * 1024 * 1024, 1024 * 1024 * 1024];

impl FileModel {
    /// Whether Undo has something to undo.
    pub fn can_undo(&self) -> bool {
        !self.undo_stack.is_empty()
    }

    fn selected_path(&self) -> Option<PathBuf> {
        self.selected_entry().map(|e| e.path.clone())
    }

    // ---- BL1663 / BL1664 ------------------------------------------------------------------------------------------

    /// Advanced properties: the link target and state, inode, link count, device and the other names.
    pub fn open_advanced_info(&mut self) {
        let Some(p) = self.selected_path() else { return };
        let name = p.file_name().unwrap_or_default().to_string_lossy().to_string();
        let root = self.current.clone();
        self.active_dialog = Some(ActiveDialog::Info(InfoDialog { title: format!("Advanced properties: {name}"), lines: crate::links::advanced_lines(&p, &root) }));
    }

    /// Make Link: a symbolic link to each selected item, next to it, named "Link to NAME", with a relative target.
    pub fn make_link_to_selected(&mut self) {
        if self.refuse_in_root_view() { return; }
        let picked = self.selected_entries();
        if picked.is_empty() { return; }
        let mut made = 0;
        for p in picked.iter().map(|e| e.path.clone()) {
            let name = p.file_name().unwrap_or_default().to_string_lossy().to_string();
            let link = crate::links::link_name(&self.current, &name);
            let target = crate::links::relative_target(&self.current, &p);
            match crate::links::create_symlink(&target, &link) {
                Ok(()) => made += 1,
                Err(e) => {
                    self.error_message = Some(format!("Could not make a link: {e}"));
                    break;
                }
            }
        }
        if made > 0 {
            self.error_message = None;
            self.op_notice = Some(if made == 1 { "Made 1 link.".to_string() } else { format!("Made {made} links.") });
            self.refresh();
        }
    }

    /// Edit target: point the selected symbolic link somewhere else.
    pub fn retarget_selected_link(&mut self, new_target: &str) -> Result<(), String> {
        let Some(p) = self.selected_path() else { return Err("No link selected".into()) };
        crate::links::edit_target(&p, Path::new(new_target)).map_err(|e| e.to_string())?;
        self.refresh();
        Ok(())
    }

    // ---- BL1669 -----------------------------------------------------------------------------------------------------

    /// Compare: select two files, then compare. Anything else says what to do.
    pub fn compare_selected(&mut self) {
        let picked = self.selected_entries();
        if picked.len() != 2 || picked.iter().any(|e| e.is_dir) {
            self.error_message = Some(if picked.iter().any(|e| e.is_dir) { "Compare works on files, not folders.".to_string() } else { "Select two files, then choose Compare.".to_string() });
            return;
        }
        let (first, second) = (picked[0].path.clone(), picked[1].path.clone());
        match crate::compare::compare_files(&first, &second) {
            Ok(out) => {
                let n = |x: &Path| x.file_name().unwrap_or_default().to_string_lossy().to_string();
                self.active_dialog = Some(ActiveDialog::Info(InfoDialog { title: format!("Compare: {} and {}", n(&first), n(&second)), lines: out.lines() }));
            }
            Err(e) => self.error_message = Some(format!("Could not compare: {e}")),
        }
    }

    // ---- BL1667 -----------------------------------------------------------------------------------------------------

    pub fn open_disk_usage(&mut self) {
        let root = self.current.clone();
        self.active_dialog = Some(ActiveDialog::DiskUsage(DiskUsageView { scan: crate::diskusage::Scan::spawn(root.clone(), false), cross_mounts: false, volume: crate::diskusage::volume_stats(&root) }));
    }

    /// A treemap cell was clicked: go there.
    pub fn disk_usage_open(&mut self, path: &str) {
        self.active_dialog = None;
        let p = Path::new(path);
        if p.is_dir() {
            self.navigate_to(path);
        } else if let Some(parent) = p.parent() {
            self.navigate_to(&parent.to_string_lossy());
        }
    }

    /// Count other mounts or not, and walk again.
    pub fn disk_usage_toggle_mounts(&mut self) {
        if let Some(ActiveDialog::DiskUsage(v)) = &self.active_dialog {
            let (root, cross) = (v.scan.root.clone(), !v.cross_mounts);
            self.active_dialog = Some(ActiveDialog::DiskUsage(DiskUsageView { scan: crate::diskusage::Scan::spawn(root.clone(), cross), cross_mounts: cross, volume: crate::diskusage::volume_stats(&root) }));
        }
    }

    // ---- BL1668 -----------------------------------------------------------------------------------------------------

    fn scope_for(&self, index: u8) -> Scope {
        match index % 3 {
            0 => Scope::ThisFolder(self.current.clone()),
            1 => Scope::Volume(volume_root(&self.current)),
            _ => Scope::Home(dirs::home_dir().unwrap_or_else(|| PathBuf::from("/"))),
        }
    }

    fn run_large(&self, q: &LargeQuery) -> Vec<LargeFile> {
        // through the index planner when it is ready, by walking otherwise
        if let Some(svc) = crate::index_service::global().filter(|s| s.ready() && self.large_use_index) {
            if let Some(page) = svc.search(&q.to_search_query()) {
                let mut v: Vec<LargeFile> = page
                    .hits
                    .into_iter()
                    .filter(|h| !h.is_dir && !q.excluded.iter().any(|e| h.path.starts_with(e)))
                    .map(|h| LargeFile { path: h.path, size: h.size, modified: SystemTime::UNIX_EPOCH + std::time::Duration::from_secs(h.mtime.max(0) as u64) })
                    .collect();
                crate::large::sort(&mut v, SortKey::Size);
                return v;
            }
        }
        q.run_walk()
    }

    pub fn open_large_files(&mut self) {
        let excluded = crate::index_service::global().map(|s| s.excluded_paths()).unwrap_or_default();
        let query = LargeQuery { threshold: LARGE_THRESHOLDS[1], scope: self.scope_for(0), excluded };
        let results = self.run_large(&query);
        self.active_dialog = Some(ActiveDialog::Large(LargeView { query, results, sort: SortKey::Size, now: SystemTime::now() }));
    }

    /// Re-run with a different scope (0 folder, 1 volume, 2 home) or threshold, keeping the sort.
    pub fn large_set(&mut self, scope: Option<u8>, next_threshold: bool) {
        let Some(ActiveDialog::Large(v)) = &self.active_dialog else { return };
        let mut query = v.query.clone();
        let sort = v.sort;
        if let Some(s) = scope {
            query.scope = self.scope_for(s);
        }
        if next_threshold {
            let i = LARGE_THRESHOLDS.iter().position(|t| *t == query.threshold).map(|i| (i + 1) % LARGE_THRESHOLDS.len()).unwrap_or(0);
            query.threshold = LARGE_THRESHOLDS[i];
        }
        let mut results = self.run_large(&query);
        crate::large::sort(&mut results, sort);
        self.active_dialog = Some(ActiveDialog::Large(LargeView { query, results, sort, now: SystemTime::now() }));
    }

    pub fn large_sort(&mut self, key: SortKey) {
        if let Some(ActiveDialog::Large(v)) = self.active_dialog.as_mut() {
            v.sort = key;
            crate::large::sort(&mut v.results, key);
        }
    }

    /// A result row was clicked: show it in its folder.
    pub fn large_open(&mut self, index: usize) {
        let Some(ActiveDialog::Large(v)) = &self.active_dialog else { return };
        let Some(f) = v.results.get(index) else { return };
        let (dir, name) = (f.path.parent().map(|p| p.to_path_buf()), f.path.file_name().map(|n| n.to_string_lossy().to_string()));
        self.active_dialog = None;
        if let (Some(d), Some(n)) = (dir, name) {
            self.navigate_to(&d.to_string_lossy());
            if let Some(i) = self.entries().iter().position(|e| e.name == n) {
                self.select_index(i);
            }
        }
    }

    // ---- BL1666 -----------------------------------------------------------------------------------------------------

    pub fn split_pane_info(&self, pane: usize) -> Option<crate::panes::PaneInfo> {
        if !self.split_view {
            return None;
        }
        let path = if pane == 0 { self.current.clone() } else { self.split_path.clone()? };
        Some(crate::panes::PaneInfo::probe(&path))
    }

    fn split_selection(&self) -> Vec<Entry> {
        if self.focused_pane != 0 {
            return Vec::new(); // the right pane does not track a selection yet
        }
        self.selected_entries()
    }

    pub fn split_selection_summary(&self) -> crate::panes::SelectionSummary {
        let v: Vec<(PathBuf, bool, u64)> = self.split_selection().into_iter().map(|e| (e.path, e.is_dir, e.size)).collect();
        crate::panes::SelectionSummary::of(&v)
    }

    /// Whether Copy > / Move > can run now; Err is the reason shown beside the disabled button.
    pub fn split_action_state(&self) -> Result<(), String> {
        let target = if self.focused_pane == 0 { self.split_pane_info(1) } else { self.split_pane_info(0) };
        match target {
            None => Err("Split view is not open".to_string()),
            Some(t) => crate::panes::action_state(&self.split_selection_summary(), &t),
        }
    }

    /// Copy > or Move >: from the active pane to the other, through the tracked operation (no silent overwrite).
    pub fn split_transfer(&mut self, copy: bool) {
        if let Err(reason) = self.split_action_state() {
            self.error_message = Some(reason);
            return;
        }
        let dst = if self.focused_pane == 0 { self.split_path.clone() } else { Some(self.current.clone()) };
        let Some(dst) = dst else { return };
        let sources: Vec<PathBuf> = self.split_selection().into_iter().map(|e| e.path).collect();
        let kind = if copy { crate::ops::OpKind::Copy } else { crate::ops::OpKind::Move };
        let mut op = crate::ops::FileOperation::new(kind, sources, dst, crate::ops::ConflictPolicy::Ask);
        op.verify_content = copy;
        op.run(&mut |_| {});
        self.refresh();
        match op.toast() {
            Some(t) if op.report.failed.is_empty() => {
                self.error_message = None;
                self.op_notice = Some(t);
            }
            Some(t) => self.error_message = Some(t),
            None => self.error_message = Some(op.recovery_message().unwrap_or_else(|| op.report.summary())),
        }
    }
}

/// The mount point holding `p`: the highest ancestor still on the same device.
pub fn volume_root(p: &Path) -> PathBuf {
    use std::os::unix::fs::MetadataExt;
    let Ok(dev) = std::fs::metadata(p).map(|m| m.dev()) else { return p.to_path_buf() };
    let mut best = p.to_path_buf();
    for a in p.ancestors() {
        match std::fs::metadata(a) {
            Ok(m) if m.dev() == dev => best = a.to_path_buf(),
            _ => break,
        }
    }
    best
}

// ---------------------------------------------------------------------------
// BL1715: multi-selection
// ---------------------------------------------------------------------------

thread_local! {
    /// (ctrl, shift) held when the pointer button went down; the event loop sets it, tests set it directly.
    static CLICK_MODS: std::cell::Cell<(bool, bool)> = const { std::cell::Cell::new((false, false)) };
}

pub fn set_click_mods(ctrl: bool, shift: bool) {
    CLICK_MODS.with(|m| m.set((ctrl, shift)));
}

pub fn click_mods() -> (bool, bool) {
    CLICK_MODS.with(|m| m.get())
}

impl FileModel {
    /// Everything selected, as paths. Works for any list the selection was made in (the folder, a column, the tree).
    pub fn selection_paths(&self) -> std::collections::BTreeSet<PathBuf> {
        let entries = self.entries();
        if self.select_all_active {
            return entries.iter().map(|e| e.path.clone()).collect();
        }
        if !self.sel.is_empty() {
            return self.sel.clone();
        }
        self.selected.and_then(|i| entries.get(i)).map(|e| e.path.clone()).into_iter().collect()
    }

    /// Indices (in the folder listing) of everything selected, in listing order.
    pub fn selected_indices(&self) -> Vec<usize> {
        let entries = self.entries();
        // the common case (one or nothing selected) never walks the listing: it is asked for on every frame
        if !self.select_all_active && self.sel.is_empty() {
            return self.selected.filter(|i| *i < entries.len()).into_iter().collect();
        }
        let set = self.selection_paths();
        entries.iter().enumerate().filter(|(_, e)| set.contains(&e.path)).map(|(i, _)| i).collect()
    }

    /// The whole selection: the folder's entries first, in listing order, then anything selected from a deeper column or
    /// tree row. Every operation works from this.
    /// BL1964: what the inspector shows: the one selected item, or a summary of several, never one arbitrary item.
    pub fn inspected(&self) -> crate::preview::Inspected {
        crate::preview::inspect(self.selected_entries())
    }

    pub fn selected_entries(&self) -> Vec<Entry> {
        let set = self.selection_paths();
        let mut out: Vec<Entry> = self.entries().iter().filter(|e| set.contains(&e.path)).cloned().collect();
        for p in &set {
            if out.iter().any(|e| &e.path == p) {
                continue;
            }
            if let Some(e) = entry_from_disk(p) {
                out.push(e);
            }
        }
        out
    }

    /// How many things are selected, without building them (it is asked for on every frame).
    pub fn selected_count(&self) -> usize {
        if self.select_all_active {
            self.entries().len()
        } else if !self.sel.is_empty() {
            self.sel.len()
        } else {
            self.selected.filter(|i| *i < self.entries().len()).is_some() as usize
        }
    }

    pub fn selection_bytes(&self) -> u64 {
        self.selected_entries().iter().map(|e| e.size).sum()
    }

    /// "5 items selected, 12.3 MB" once more than one thing is selected.
    pub fn selection_status(&self) -> Option<String> {
        let n = self.selected_count();
        (n > 1).then(|| format!("{n} items selected, {}", crate::view::format_size(self.selection_bytes())))
    }

    /// BL9624 (astra58/files-selected-count-status): the footer's selection summary, on its own. It answers for every
    /// nonempty selection — one entry says "1 selected", several carry the count with what they add up to — so the
    /// directory totals beside it never have to give way to it. `None` when nothing is selected.
    pub fn selection_summary(&self) -> Option<String> {
        match self.selected_count() {
            0 => None,
            1 => Some("1 selected".to_string()),
            _ => self.selection_status(),
        }
    }

    pub fn clipboard_paths(&self) -> &[PathBuf] {
        &self.clipboard
    }

    fn set_selection_paths(&mut self, set: std::collections::BTreeSet<PathBuf>, focus: Option<&Path>) {
        self.selected = focus.and_then(|f| self.entries().iter().position(|e| e.path == f));
        self.sel = set;
        self.select_all_active = false;
    }

    /// Ctrl/Shift click on item `idx` of `list` (the paths of the list the click was made in). `hint` is what was
    /// selected there before, so a first Ctrl+click keeps it.
    pub fn click_select_in(&mut self, list: &[PathBuf], idx: usize, ctrl: bool, shift: bool, hint: Option<&Path>) {
        let Some(path) = list.get(idx).cloned() else { return };
        self.op_notice = None;
        if !ctrl && !shift {
            self.sel.clear();
            self.select_all_active = false;
            self.selected = self.entries().iter().position(|e| e.path == path);
            self.sel_anchor = Some(path);
            return;
        }
        let mut current = self.selection_paths();
        // a selection made in another list does not carry into this one
        if !current.is_empty() && !current.iter().all(|p| list.contains(p)) && hint.is_some_and(|h| !current.contains(h)) {
            current.clear();
        }
        if current.is_empty() {
            current.extend(hint.map(|h| h.to_path_buf()));
        }
        if shift {
            let anchor = self.sel_anchor.clone().filter(|a| list.contains(a)).or_else(|| hint.map(|h| h.to_path_buf())).unwrap_or_else(|| path.clone());
            let a = list.iter().position(|p| *p == anchor).unwrap_or(idx);
            let (lo, hi) = (a.min(idx), a.max(idx));
            let range: std::collections::BTreeSet<PathBuf> = list[lo..=hi].iter().cloned().collect();
            let set = if ctrl { current.union(&range).cloned().collect() } else { range };
            self.set_selection_paths(set, Some(&path));
            self.sel_anchor = Some(anchor);
        } else {
            if !current.remove(&path) {
                current.insert(path.clone());
            }
            let focus = if current.contains(&path) { Some(path.clone()) } else { current.iter().next_back().cloned() };
            self.set_selection_paths(current, focus.as_deref());
            self.sel_anchor = Some(path);
        }
    }

    /// A click on item `idx` of the folder listing: plain selects only it, Ctrl toggles it, Shift selects the range from
    /// the anchor (Ctrl+Shift adds the range).
    pub fn click_select(&mut self, idx: usize, ctrl: bool, shift: bool) {
        let len = self.entries().len();
        if idx >= len {
            return;
        }
        if !ctrl && !shift {
            self.select_index(idx);
            self.sel_anchor = self.entries().get(idx).map(|e| e.path.clone());
            return;
        }
        let list: Vec<PathBuf> = self.entries().iter().map(|e| e.path.clone()).collect();
        let hint = self.selected_entry().map(|e| e.path.clone());
        self.click_select_in(&list, idx, ctrl, shift, hint.as_deref());
    }

    /// Select the range from the anchor (or `from` when there is none) to `to`, in `list`; the focus is `to`.
    pub fn select_range_in(&mut self, list: &[PathBuf], from: usize, to: usize) {
        let (Some(from_p), Some(to_p)) = (list.get(from).cloned(), list.get(to).cloned()) else { return };
        let anchor = self.sel_anchor.clone().filter(|a| list.contains(a)).unwrap_or(from_p);
        let a = list.iter().position(|p| *p == anchor).unwrap_or(from);
        let (lo, hi) = (a.min(to), a.max(to));
        let set = list[lo..=hi].iter().cloned().collect();
        self.set_selection_paths(set, Some(&to_p));
        self.sel_anchor = Some(anchor);
    }

    /// Shift+arrow in the folder listing: extend by `delta` items (a whole row of tiles for Up/Down in a grid).
    pub fn extend_selection(&mut self, delta: i32) {
        let len = self.entries().len();
        if len == 0 {
            return;
        }
        let list: Vec<PathBuf> = self.entries().iter().map(|e| e.path.clone()).collect();
        let focus = self.selected.unwrap_or(0) as i32;
        let new = (focus + delta).clamp(0, len as i32 - 1) as usize;
        self.select_range_in(&list, focus as usize, new);
    }

    /// Replace (or, with `additive`, extend) the selection with exactly these items of the folder listing.
    pub fn select_indices(&mut self, indices: &[usize], additive: bool) {
        let mut all: Vec<usize> = if additive { self.selected_indices() } else { Vec::new() };
        all.extend_from_slice(indices);
        all.sort_unstable();
        all.dedup();
        let entries = self.entries();
        let set: std::collections::BTreeSet<PathBuf> = all.iter().filter_map(|i| entries.get(*i)).map(|e| e.path.clone()).collect();
        let anchor = all.first().and_then(|i| entries.get(*i)).map(|e| e.path.clone());
        let focus = all.last().copied();
        self.sel = set;
        self.select_all_active = false;
        self.selected = focus;
        self.sel_anchor = anchor;
    }

    /// Start a rubber band at window point (x, y).
    pub fn marquee_begin(&mut self, x: i32, y: i32, additive: bool) {
        self.marquee_base = if additive { self.selected_indices() } else { Vec::new() };
        self.marquee = Some((x, y, x, y));
        if !additive {
            self.select_indices(&[], false);
        }
    }

    /// The rubber band reached (x, y): select every item it covers.
    pub fn marquee_update(&mut self, content: &crate::view::ContentView, x: i32, y: i32, width: i32) {
        let Some((x0, y0, _, _)) = self.marquee else { return };
        self.marquee = Some((x0, y0, x, y));
        let hit = content.items_in_window_rect((x0.min(x), y0.min(y), x0.max(x), y0.max(y)), width, self.entries().len());
        let mut all = self.marquee_base.clone();
        all.extend(hit);
        self.select_indices(&all, false);
    }

    pub fn marquee_end(&mut self) {
        self.marquee = None;
        self.marquee_base.clear();
    }
}

fn entry_from_disk(p: &Path) -> Option<Entry> {
    let m = std::fs::symlink_metadata(p).ok()?;
    let is_dir = m.is_dir();
    Some(Entry {
        name: p.file_name()?.to_string_lossy().to_string(),
        path: p.to_path_buf(),
        is_dir,
        size: m.len(),
        modified: m.modified().unwrap_or(SystemTime::UNIX_EPOCH),
        mime: if is_dir { "inode/directory".to_string() } else { mime_guess::from_path(p).first_or_octet_stream().to_string() },
    })
}
