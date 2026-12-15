//! BL1263: semantic viewport anchors, independent of row indices and tab order.
use super::{
    grid_card_h, grid_columns, ContentView, ViewMode, GRID_GAP, GRID_TOP, LIST_HEADER_H,
};
use crate::model::{FileModel, SortKey};
use std::{collections::HashMap, path::PathBuf};

type Key = (u64, PathBuf);
#[derive(Clone, Default)]
struct Position {
    offset: usize,
    anchor: Option<PathBuf>,
}
struct Snapshot {
    key: Key,
    position: Position,
    mode: ViewMode,
    sort: SortKey,
    selected: Option<PathBuf>,
}
#[derive(Default)]
pub(super) struct Context {
    current: Option<Snapshot>,
    saved: HashMap<Key, Position>,
}

impl ContentView {
    pub fn painted_height(&self) -> i32 {
        self.painted_bounds.get().map(|b| b.3 as i32).unwrap_or(400)
    }
    /// Rows the tree view showed in its last paint.
    pub fn tree_visible_rows(&self) -> usize {
        self.painted_bounds.get().map(|(_, _, _, h)| (h as i32 / crate::tree::ROW_H).max(1) as usize).unwrap_or(10)
    }
    fn capacity(&self) -> usize {
        let Some((_, _, w, h)) = self.painted_bounds.get() else {
            return 1;
        };
        match self.mode {
            ViewMode::Details => self.details.visible_rows(h as i32),
            ViewMode::Developer => ((h as i32 - crate::devview::HEADER_H) / crate::devview::ROW_H).max(1) as usize,
            ViewMode::Gallery => crate::gallery::Layout::new(w as i32, self.gallery.aspect).visible(h as i32),
            ViewMode::Grid => {
                (h.saturating_sub(GRID_TOP) / (grid_card_h() + GRID_GAP)).max(1) as usize
                    * grid_columns(w) as usize
            }
            // BL9663: match the drawing code's card margins (8 px top + 12 px bottom)
            // so scroll clamping allows the final row to be fully visible.
            _ => {
                let card_margins: u32 = 8 + 12;
                (h.saturating_sub(LIST_HEADER_H as u32 + card_margins) / crate::view::list_row_h() as u32).max(1) as usize
            }
        }
    }
    /// Reconcile after actual model actions; keep the top file, not a stale row
    /// number. Returning to a folder/tab restores its own viewport.
    pub fn sync_location(&mut self, model: &FileModel) {
        let key = (
            model.active_tab_id(),
            PathBuf::from(model.current_path_str()),
        );
        let tab_switched = self.context.current.is_some() && self.tab_id != model.active_tab_id();
        self.tab_id = model.active_tab_id();
        self.hidden_on = model.showing_hidden();
        self.on_home = model.current_path_str() == crate::home::PATH && model.search_query_text().is_empty();
        if self.on_home {
            self.home.refresh();
        }
        if tab_switched {
            self.pending_fade.set(Some("files.tab"));
        }
        if self.mode == ViewMode::Tree {
            self.tree_root = model.current_path_str().to_string();
            self.trees.ensure(self.tab_id, std::path::Path::new(model.current_path_str()), model.showing_hidden());
        }
        let selected = model.selected_entry().map(|e| e.path.clone());
        let mut structural = false;
        if let Some(previous) = self.context.current.take() {
            if previous.key != key {
                self.context.saved.insert(previous.key, previous.position);
                let saved = self.context.saved.get(&key).cloned().unwrap_or_default();
                self.scroll_offset = saved
                    .anchor
                    .and_then(|p| model.entries().iter().position(|e| e.path == p))
                    .unwrap_or(saved.offset);
                structural = true;
            } else {
                let manual_scroll = previous.position.offset != self.scroll_offset;
                let reordered = previous.sort != model.sort_key()
                    || (!manual_scroll
                        && previous.position.anchor.as_ref()
                            != model.entries().get(self.scroll_offset).map(|e| &e.path));
                if reordered {
                    self.scroll_offset = previous
                        .position
                        .anchor
                        .and_then(|p| model.entries().iter().position(|e| e.path == p))
                        .unwrap_or(self.scroll_offset);
                }
                if previous.mode != self.mode {
                    self.pending_fade.set(Some("files.tab"));
                }
                structural = reordered || manual_scroll || previous.mode != self.mode;
                if !structural
                    && previous.selected != selected
                    && self.mode != ViewMode::Column
                    && !model.is_select_all_active()
                {
                    if let Some(index) = model.selected_index() {
                        let visible = self.capacity();
                        if index < self.scroll_offset {
                            self.scroll_offset = index;
                        } else if index >= self.scroll_offset + visible {
                            self.scroll_offset = index + 1 - visible;
                        }
                    }
                }
            }
        }
        let before_clamp = self.scroll_offset;
        self.scroll_offset = self
            .scroll_offset
            .min(model.entries().len().saturating_sub(self.capacity()));
        structural |= before_clamp != self.scroll_offset;
        self.selected_index = model.selected_index();
        if structural {
            if self.mode == ViewMode::Column {
                // Enter with the same cached identities/order as list/grid,
                // including virtual folders that have no read_dir pathname.
                self.columns.root = PathBuf::from(model.current_path_str());
                self.columns.cols = vec![crate::columns::Col {
                    dir: self.columns.root.clone(),
                    entries: model.entries().to_vec(),
                    selected: None,
                }];
                self.columns.active = 0;
                if let Some(index) = model.selected_index() {
                    self.columns.select(0, index, model.showing_hidden());
                }
            }
            // The index now identifies another row. Never fade an old row's
            // selection/hover onto a different file after a reorder or scroll.
            self.hovered_index = None;
            *self.hover_anim.borrow_mut() = sankasi_toolkit::anim::HoverAnim::new();
            *self.sel_anim.borrow_mut() = sankasi_toolkit::anim::HoverAnim::new();
            self.anim_seen.set(false);
        }
        self.context.current = Some(Snapshot {
            key,
            position: Position {
                offset: self.scroll_offset,
                anchor: model
                    .entries()
                    .get(self.scroll_offset)
                    .map(|e| e.path.clone()),
            },
            mode: self.mode,
            sort: model.sort_key(),
            selected,
        });
        // Closed tabs cannot transfer their viewport to another tab.
        if self.context.saved.len() > 256 {
            let live: std::collections::HashSet<_> = model.tab_ids().collect();
            self.context.saved.retain(|(id, _), _| live.contains(id));
        }
    }
    /// Content-wheel input, bounded to the actual painted viewport.
    pub fn scroll_at(&mut self, x: i32, y: i32, dy: f64, len: usize) -> bool {
        let Some((left, top, w, h)) = self.painted_bounds.get() else {
            return false;
        };
        if self.mode == ViewMode::Timeline && x >= left && x < left + w as i32 && y >= top && y < top + h as i32 {
            let next = (self.timeline_scroll as i64 + (dy * 3.0).round() as i64).clamp(0, self.timeline.len().saturating_sub(1) as i64) as usize;
            let changed = next != self.timeline_scroll;
            self.timeline_scroll = next;
            return changed;
        }
        if self.mode == ViewMode::Tree && x >= left && x < left + w as i32 && y >= top && y < top + h as i32 {
            let root = std::path::PathBuf::from(&self.tree_root);
            let visible = (h as i32 / crate::tree::ROW_H).max(1) as usize;
            return self.trees.scroll_by(self.tab_id, &root, (dy * 3.0).round() as i64, visible);
        }
        if self.mode == ViewMode::Column
            || x < left
            || x >= left + w as i32
            || y < top
            || y >= top + h as i32
        {
            return false;
        }
        let columns = if self.mode == ViewMode::Grid {
            grid_columns(w) as i64
        } else if self.mode == ViewMode::Gallery {
            crate::gallery::Layout::new(w as i32, self.gallery.aspect).cols as i64
        } else {
            1
        };
        let max = len.saturating_sub(self.capacity());
        let next = (self.scroll_offset as i64 + (dy * 3.0).round() as i64 * columns)
            .clamp(0, max as i64) as usize;
        let changed = next != self.scroll_offset;
        self.scroll_offset = next;
        changed
    }
}
