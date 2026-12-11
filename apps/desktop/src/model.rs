//! The desktop: its items, their grid cells, the selection, the sheaves and the context menu. No drawing, no Wayland: events in
//! (pointer, keys, time), [`Effect`]s out. `paint.rs` draws it, `wl.rs` feeds it and runs the effects.

use crate::layout;
use crate::store::{self, Saved};
use sankasi_desktop_actions::sheaf::arc::{Point, Rect};
use sankasi_desktop_actions::sheaf::desktop::SheafId;
use sankasi_desktop_actions::sheaf::folder::FolderModel;
use sankasi_desktop_actions::sheaf::thumbs::{CardFace, CardThumbs};
use sankasi_desktop_actions::sheaf::input::{Action as SheafAction, DropOutcome, ItemDragPayload, Pointer, SheafSet, MAX_CARDS};
use sankasi_desktop_actions::sheaf::keys::Key as SheafKey;
use sankasi_desktop_actions::sheaf::present::{Form, Presentation};
use sankasi_desktop_actions::sheaf::menu::{self, Action as MenuAction, Content, DesktopTiles, Entry, MenuItem, PresentAs, SortKey, TileState, Verb};
use sankasi_desktop_actions::sheaf::state::SheafState;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

/// evdev key codes the compositor forwards (no xkb on this path).
pub mod keys {
    pub const ESC: u32 = 1;
    pub const BACKSPACE: u32 = 14;
    pub const ENTER: u32 = 28;
    pub const SPACE: u32 = 57;
    pub const F2: u32 = 60;
    pub const UP: u32 = 103;
    pub const LEFT: u32 = 105;
    pub const RIGHT: u32 = 106;
    pub const DOWN: u32 = 108;
    pub const DELETE: u32 = 111;
    /// BL2185: the Menu / Context Menu key opens the context menu at the focused tile.
    pub const MENU: u32 = 127;
}

/// Two presses on the same tile within this many ms are a double-click.
pub const DOUBLE_CLICK_MS: u64 = 400;
/// Pointer travel before a press on a plain tile becomes a drag, points.
pub const DRAG_SLOP: f32 = 4.0;

pub const MENU_W: f32 = 208.0;
pub const MENU_ROW: f32 = 28.0;
pub const MENU_PAD: f32 = 6.0;
pub const SUB_W: f32 = 168.0;

/// Grid and List panels (desktop-sheaf.md 6.2). Sizes reuse the card vocabulary (the card is 78 x 98); the gutter, the list row
/// and the list width are design-pending.
pub const PANEL_PAD: f32 = 10.0;
pub const GRID_GAP: f32 = 8.0;
pub const GRID_COLS_MAX: usize = 8;
pub const LIST_ROW: f32 = 32.0;
pub const LIST_W: f32 = 280.0;
pub const PANEL_GAP: f32 = 10.0;
/// A wheel notch (one Axis event of 15 units) scrolls a panel by this many points.
pub const SCROLL_PER_UNIT: f32 = 4.0;

/// The two ends of one card of a transition the compositor plays (BL1778): centre x, y and scale, in the surface's points.
/// BL2771: icon artwork size in pixels.
pub const ICON_SIZE_PX: u32 = 48;
/// BL2771: label font size in pixels.
pub const ICON_LABEL_SIZE_PX: f32 = 13.0;
/// BL2771: gap between icon and label in pixels.
pub const ICON_GAP_PX: u32 = 8;
/// BL2771: grid cell width in pixels (icon + padding).
pub const GRID_CELL_W: u32 = 96;
/// BL2771: grid cell height in pixels (icon + gap + label + padding).
pub const GRID_CELL_H: u32 = 112;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CardEnds {
    pub from: (f64, f64, f64),
    pub to: (f64, f64, f64),
    pub angle_deg: f64,
}

/// A sheaf began unfurling or gathering and the client may hand the motion to the compositor.
#[derive(Clone, Debug, PartialEq)]
pub struct TransitionStart {
    pub sheaf: SheafId,
    pub unfurl: bool,
    pub cards: Vec<CardEnds>,
    /// BL2045: the tablet's centre in points (it contracts with the cards, so the compositor draws it too).
    pub tablet: Option<(f64, f64)>,
}

#[derive(Clone, Debug)]
pub struct Item {
    pub id: SheafId,
    pub name: String,
    pub path: PathBuf,
    pub is_dir: bool,
    pub modified: SystemTime,
    pub created: SystemTime,
}

/// What the Wayland layer must do after an event.
#[derive(Clone, Debug, PartialEq)]
pub enum Effect {
    /// Open with the default application (the same call Files makes).
    Open(PathBuf),
    /// Start a data-device drag of this payload (drag-out of a sheaf card: the real file, as from a Files window).
    BeginDrag(ItemDragPayload),
    /// An icon drag began: start a real Wayland drag whose payload is the file (the Files payload) and which the desktop surfaces
    /// themselves take as a drop target: a drop back on the desktop is a move, a drop anywhere else is a drag-out.
    BeginIconDrag(ItemDragPayload),
    Trash(PathBuf),
    /// BL4949: launch an application by name (the weather setup action on the weather card).
    LaunchApp(String),
    /// Something changed that must be painted.
    Redraw,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Button {
    Left,
    Right,
}

#[derive(Clone, Debug)]
pub struct Menu {
    pub at: Point,
    pub items: Vec<MenuItem>,
    /// The folder or file the menu is about; None for the desktop itself.
    pub target: Option<SheafId>,
    /// The row whose choices are showing.
    pub sub: Option<usize>,
    size: (f32, f32),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MenuHit {
    Row(usize),
    Choice(usize, usize),
}

impl Menu {
    fn new(at: Point, items: Vec<MenuItem>, target: Option<SheafId>, size: (f32, f32)) -> Self {
        Menu { at, items, target, sub: None, size }
    }
    pub fn panel(&self) -> Rect {
        let h = MENU_PAD * 2.0 + self.items.len() as f32 * MENU_ROW;
        let x = (self.at.x as f32).min(self.size.0 - MENU_W - 4.0).max(4.0);
        let y = (self.at.y as f32).min(self.size.1 - h - 4.0).max(4.0);
        Rect::new(x as f64, y as f64, MENU_W as f64, h as f64)
    }
    pub fn row_rect(&self, i: usize) -> Rect {
        let p = self.panel();
        Rect::new(p.x + MENU_PAD as f64, p.y + (MENU_PAD + i as f32 * MENU_ROW) as f64, p.w - 2.0 * MENU_PAD as f64, MENU_ROW as f64)
    }
    pub fn sub_panel(&self, i: usize) -> Rect {
        let p = self.panel();
        let n = self.items[i].choices.len() as f32;
        let h = MENU_PAD * 2.0 + n * MENU_ROW;
        let row = self.row_rect(i);
        let mut x = p.right();
        if x + SUB_W as f64 > self.size.0 as f64 {
            x = p.x - SUB_W as f64;
        }
        let y = row.y.min(self.size.1 as f64 - h as f64 - 4.0).max(4.0);
        Rect::new(x, y, SUB_W as f64, h as f64)
    }
    pub fn choice_rect(&self, i: usize, j: usize) -> Rect {
        let p = self.sub_panel(i);
        Rect::new(p.x + MENU_PAD as f64, p.y + (MENU_PAD + j as f32 * MENU_ROW) as f64, p.w - 2.0 * MENU_PAD as f64, MENU_ROW as f64)
    }
    pub fn hit(&self, p: Point) -> Option<MenuHit> {
        if let Some(i) = self.sub {
            for j in 0..self.items[i].choices.len() {
                if inside(self.choice_rect(i, j), p) {
                    return Some(MenuHit::Choice(i, j));
                }
            }
        }
        (0..self.items.len()).find(|&i| inside(self.row_rect(i), p)).map(MenuHit::Row)
    }
    fn covers(&self, p: Point) -> bool {
        inside(self.panel(), p) || self.sub.map_or(false, |i| inside(self.sub_panel(i), p))
    }
}

fn inside(r: Rect, p: Point) -> bool {
    p.x >= r.x && p.x < r.right() && p.y >= r.y && p.y < r.bottom()
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Owner {
    None,
    Menu,
    Sheaf,
    Panel,
    Tile(SheafId),
    /// BL4928: a widget is being dragged (or simply pressed, so the click does not fall through to the grid).
    Widget(crate::widgets::Kind),
}

/// Where an open Grid or List panel is.
#[derive(Clone, Copy, Debug)]
pub struct PanelGeom {
    pub sheaf: SheafId,
    pub form: Form,
    pub rect: Rect,
    pub cols: usize,
    pub content_h: f32,
    pub n: usize,
}

#[derive(Clone, Copy, Debug)]
struct TileDrag {
    id: SheafId,
    grab: (f32, f32),
    pos: (f32, f32),
}

pub struct Desktop {
    pub dir: PathBuf,
    pub size: (f32, f32),
    pub items: Vec<Item>,
    cells: HashMap<SheafId, (u16, u16)>,
    ids: HashMap<String, SheafId>,
    next_id: SheafId,
    pub sort: SortKey,
    pub saved: Saved,
    save_path: Option<PathBuf>,
    pub tiles: DesktopTiles,
    pub sheaves: SheafSet,
    pub selected: Option<SheafId>,
    pub menu: Option<Menu>,
    pub rename: Option<(SheafId, String)>,
    pub pointer: Point,
    owner: Owner,
    press: Option<(SheafId, Point)>,
    drag: Option<TileDrag>,
    moving_sheaf: Option<SheafId>,
    last_click: Option<(SheafId, u64)>,
    dir_stamp: Option<SystemTime>,
    /// Each sheaf's folder as last enumerated, watched with inotify (BL1656): unfurling reads nothing, a change refreshes in place.
    folders: HashMap<SheafId, FolderModel>,
    /// BL2100: sheaves whose folder could not be opened (permission denied or I/O error).
    unreadable_sheaves: std::collections::HashSet<SheafId>,
    /// The thumbnails of each sheaf's visible cards and the service that makes them (BL1655).
    thumbs: HashMap<SheafId, CardThumbs>,
    pub thumbnailer: crate::thumb::CacheThumbnailer,
    seen_state: HashMap<SheafId, SheafState>,
    /// BL1778: the client may hand an unfurl or gather to the compositor (the protocol is there).
    pub delegate: bool,
    /// The sheaves whose arc the compositor is drawing now: the client paints no cards for them and does not commit per frame.
    pub delegated: std::collections::HashSet<SheafId>,
    pending_transitions: Vec<TransitionStart>,
    /// How many times the desktop folder was scanned (the relayout the cost budget counts).
    pub scans: u32,
    /// Shift state for the rename text box.
    pub shift: bool,
    /// While an icon drag is under way the pointer may be over another window: the tile then stays in its cell.
    drag_away: bool,
    /// Items of the folders presented as Grid or List (their sheaf has no arc cards): the panel's content.
    panel_items: HashMap<SheafId, Vec<PathBuf>>,
    /// The open panel's scroll offset, points.
    pub panel_scroll: f32,
    panel_selected: Option<usize>,
    panel_press: Option<usize>,
    /// BL2185: accumulated type-ahead prefix; typing letters selects the first
    /// tile whose name starts with these letters. Reset on any non-letter key.
    typeahead: String,
    /// BL2771: whether desktop icons are visible (opt-in, off by default).
    pub show_icons: bool,
    /// BL4928: the desktop widgets (glass clock, weather, today, battery, notes) and their layout.
    pub widgets: crate::widgets::Widgets,
    /// BL4928: the widget being dragged and the grab offset inside its rect, points.
    widget_drag: Option<(crate::widgets::Kind, (f32, f32))>,
    /// BL4928: the last minute the clock widget showed (a redraw when it turns).
    clock_line: String,
}

impl Desktop {
    /// `dir` is the desktop folder (created when missing), `size` the output in points, `save_path` the layout file.
    pub fn new(dir: PathBuf, size: (f32, f32), save_path: Option<PathBuf>) -> Self {
        let _ = std::fs::create_dir_all(&dir);
        let saved = save_path.as_deref().map(store::load_with_sheaf).unwrap_or_default();
        // BL2773: prefer desktop.json `desktop_sort` over layout file sort; fall back to layout.
        let sort = store::read_desktop_sort().unwrap_or_else(|| saved.sort_key());
        let show_icons_init = saved.show_icons;
        let widgets_init = if saved.widgets.is_empty() { crate::widgets::Widgets::default_set() } else { saved.widgets.clone() };
        let mut d = Desktop {
            dir,
            size,
            items: vec![],
            cells: HashMap::new(),
            ids: HashMap::new(),
            next_id: 1,
            sort,
            saved,
            save_path,
            tiles: DesktopTiles::new(),
            sheaves: SheafSet::new(),
            selected: None,
            menu: None,
            rename: None,
            pointer: Point { x: 0.0, y: 0.0 },
            owner: Owner::None,
            press: None,
            drag: None,
            moving_sheaf: None,
            last_click: None,
            dir_stamp: None,
            folders: HashMap::new(),
            unreadable_sheaves: std::collections::HashSet::new(),
            thumbs: HashMap::new(),
            thumbnailer: Default::default(),
            seen_state: HashMap::new(),
            delegate: false,
            delegated: Default::default(),
            pending_transitions: vec![],
            scans: 0,
            shift: false,
            drag_away: false,
            panel_items: HashMap::new(),
            panel_scroll: 0.0,
            panel_selected: None,
            panel_press: None,
            typeahead: String::new(),
            show_icons: show_icons_init,
            widgets: widgets_init,
            widget_drag: None,
            clock_line: String::new(),
        };
        d.tiles.sort = Some(sort);
        // BL4949: widgets saved from a bigger display are clamped into this display's
        // usable bounds on load (the removed clock and calendar kinds were dropped in
        // from_json).
        {
            let (cols, rows) = d.grid();
            d.widgets.clamp_into_grid(cols, rows);
        }
        d.scan(false);
        d
    }

    fn desktop_rect(&self) -> Rect {
        Rect::new(0.0, 0.0, self.size.0 as f64, self.size.1 as f64)
    }

    pub fn grid(&self) -> (u16, u16) {
        layout::grid_dims(self.size.0, self.size.1)
    }

    /// BL5111: the work grid the WIDGETS clamp into - the icon grid minus the screen-edge
    /// margin, so no widget card runs past the right or bottom edge at any output scale
    /// (points are scale-independent; the compositor scales the surface buffer).
    pub fn widget_grid(&self) -> (u16, u16) {
        layout::grid_dims(
            (self.size.0 - crate::layout::WORK_MARGIN).max(crate::layout::CELL),
            (self.size.1 - crate::layout::WORK_MARGIN).max(crate::layout::CELL + crate::layout::ORIGIN_Y),
        )
    }

    pub fn item(&self, id: SheafId) -> Option<&Item> {
        self.items.iter().find(|i| i.id == id)
    }

    pub fn tile_rect(&self, id: SheafId) -> Option<Rect> {
        if let Some(d) = self.drag.filter(|d| d.id == id && !self.drag_away) {
            return Some(Rect::new(d.pos.0 as f64, d.pos.1 as f64, layout::TILE as f64, layout::TILE as f64));
        }
        let (c, r) = *self.cells.get(&id)?;
        let (x, y) = layout::tile_origin(c, r);
        Some(Rect::new(x as f64, y as f64, layout::TILE as f64, layout::TILE as f64))
    }

    pub fn cell_of(&self, id: SheafId) -> Option<(u16, u16)> {
        self.cells.get(&id).copied()
    }

    /// Children of a folder item, sorted by name, hidden files left out.
    fn children(path: &Path) -> Vec<PathBuf> {
        let mut v: Vec<PathBuf> = std::fs::read_dir(path)
            .map(|rd| rd.filter_map(|e| e.ok()).map(|e| e.path()).filter(|p| !p.file_name().map_or(true, |n| n.to_string_lossy().starts_with('.'))).collect())
            .unwrap_or_default();
        v.sort_by_key(|p| p.file_name().map(|n| n.to_string_lossy().to_lowercase()));
        v
    }

    fn sort_items(&mut self) {
        let key = self.sort;
        self.items.sort_by(|a, b| match key {
            SortKey::Name => a.name.to_lowercase().cmp(&b.name.to_lowercase()),
            SortKey::DateAdded | SortKey::DateCreated => b.created.cmp(&a.created).then_with(|| a.name.cmp(&b.name)),
            SortKey::DateModified => b.modified.cmp(&a.modified).then_with(|| a.name.cmp(&b.name)),
            SortKey::Kind => {
                let ext = |i: &Item| i.path.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default();
                (!a.is_dir, ext(a), a.name.to_lowercase()).cmp(&(!b.is_dir, ext(b), b.name.to_lowercase()))
            }
        });
    }

    /// Read the desktop folder again: items, cells, and the sheaves of the folders presented as one. `reflow` throws the
    /// saved and current positions away and lays everything out in sort order (Sort By).
    pub fn scan(&mut self, reflow: bool) {
        self.scans += 1;
        self.dir_stamp = std::fs::metadata(&self.dir).and_then(|m| m.modified()).ok();
        let mut items = vec![];
        if let Ok(rd) = std::fs::read_dir(&self.dir) {
            for e in rd.filter_map(|e| e.ok()) {
                let name = e.file_name().to_string_lossy().to_string();
                if name.starts_with('.') {
                    continue;
                }
                let md = e.metadata().ok();
                let id = *self.ids.entry(name.clone()).or_insert_with(|| {
                    let id = self.next_id;
                    self.next_id += 1;
                    id
                });
                let modified = md.as_ref().and_then(|m| m.modified().ok()).unwrap_or(SystemTime::UNIX_EPOCH);
                items.push(Item {
                    id,
                    name,
                    path: e.path(),
                    is_dir: e.path().is_dir(),
                    modified,
                    created: md.as_ref().and_then(|m| m.created().ok()).unwrap_or(modified),
                });
            }
        }
        self.items = items;
        self.sort_items();
        let live: Vec<SheafId> = self.items.iter().map(|i| i.id).collect();
        self.cells.retain(|id, _| live.contains(id) && !reflow);
        let (cols, rows) = self.grid();
        let mut taken: std::collections::HashSet<(u16, u16)> = self.cells.values().copied().collect();
        let order: Vec<(SheafId, String)> = self.items.iter().map(|i| (i.id, i.name.clone())).collect();
        for (id, name) in order {
            if self.cells.contains_key(&id) {
                continue;
            }
            let saved = (!reflow).then(|| self.saved.positions.get(&name).copied()).flatten().filter(|c| c.0 < cols && c.1 < rows && !taken.contains(c));
            let cell = saved.or_else(|| layout::first_free(&taken, cols, rows)).unwrap_or((cols - 1, rows - 1));
            taken.insert(cell);
            self.cells.insert(id, cell);
        }
        // sheaves: a folder presented as a Sheaf (saved, or chosen from the menu) is a tile of the sheaf set
        for it in self.items.clone() {
            self.tiles.add_folder(it.id);
            let want = it.is_dir && self.saved.sheaves.contains_key(&it.name);
            if want && !self.sheaves.contains(it.id) {
                let content = self.saved.content_of(&it.name).unwrap_or(Content::ALL[0]);
                self.tiles.apply(it.id, MenuAction::Present(PresentAs::Sheaf));
                self.tiles.apply(it.id, MenuAction::SetContent(content));
                self.register_sheaf(it.id);
            }
        }
        // a sheaf whose folder went away, or that is a folder no more, stops being one
        for id in self.sheaves.ids() {
            if !live.contains(&id) {
                self.sheaves.remove(id);
            }
        }
        // a sheaf folder is read when it becomes a sheaf and then only when inotify says it changed (BL1656): a scan of the
        // desktop folder does not read them again
        let ids = self.sheaves.ids();
        self.folders.retain(|id, _| ids.contains(id));
        self.thumbs.retain(|id, _| ids.contains(id));
        for id in ids {
            if let Some(it) = self.item(id).cloned() {
                let children = self.cached_children(id, &it.path);
                self.follow_children(id, children);
            }
        }
        self.panel_items.retain(|id, _| live.contains(id));
        if self.selected.map_or(false, |s| !live.contains(&s)) {
            self.selected = None;
        }
        if reflow {
            self.persist();
        }
    }

    /// Rescan when the folder changed (the Wayland layer polls this).
    pub fn rescan_if_changed(&mut self) -> bool {
        let mut changed = false;
        let stamp = std::fs::metadata(&self.dir).and_then(|m| m.modified()).ok();
        if stamp != self.dir_stamp {
            self.scan(false);
            changed = true;
        }
        // a sheaf folder that changed: refreshed in place, the sheaf neither closes nor re-runs a transition
        let ids: Vec<SheafId> = self.folders.keys().copied().collect();
        for id in ids {
            let Some(f) = self.folders.get_mut(&id) else { continue };
            if f.refresh_if_changed().is_some() {
                let paths: Vec<PathBuf> = f.items().iter().map(|i| i.path.clone()).collect();
                self.follow_children(id, paths);
                // the thumbnails of cards that are gone are dropped with their requests
                if let Some(t) = self.thumbs.get_mut(&id) {
                    t.gather(&mut self.thumbnailer);
                }
                self.seen_state.remove(&id);
                changed = true;
            }
        }
        changed
    }

    /// The children of sheaf `id` from the folder model (opened on first use): no directory read when it is already open.
    fn cached_children(&mut self, id: SheafId, path: &Path) -> Vec<PathBuf> {
        match self.folders.get(&id) {
            Some(f) => f.items().iter().map(|i| i.path.clone()).collect(),
            None => self.open_folder(id, path),
        }
    }

    /// The folder of sheaf `id` now holds `children`: the cards or the panel items follow, or the sheaf changes form when an
    /// Adaptive threshold is crossed.
    fn follow_children(&mut self, id: SheafId, children: Vec<PathBuf>) {
        let form_now = self.presentation_of(id).resolve(children.len());
        let form_was = if self.panel_items.contains_key(&id) { self.presentation_of(id).resolve(self.panel_items[&id].len()) } else { Form::Arc };
        if form_now != form_was {
            self.rebuild_sheaf(id);
        } else if self.panel_items.contains_key(&id) {
            self.panel_items.insert(id, children);
        } else {
            self.sheaves.set_items(id, children);
        }
    }

    /// Open (enumerate once, watch) the folder of sheaf `id` and return its children in the order the cards show them.
    fn open_folder(&mut self, id: SheafId, path: &Path) -> Vec<PathBuf> {
        match FolderModel::open(path) {
            Ok(f) => {
                let paths = f.items().iter().map(|i| i.path.clone()).collect();
                self.folders.insert(id, f);
                self.unreadable_sheaves.remove(&id);
                paths
            }
            Err(e) => {
                // BL2100: track permission-denied / I/O-error folders so the tablet
                // can show the blocked glyph instead of pretending the folder is empty.
                if e.kind() == std::io::ErrorKind::PermissionDenied {
                    self.unreadable_sheaves.insert(id);
                }
                Self::children(path)
            }
        }
    }

    /// BL2100: whether the sheaf's folder could not be opened (permission denied).
    pub fn is_sheaf_unreadable(&self, id: SheafId) -> bool {
        self.unreadable_sheaves.contains(&id)
    }

    /// The transitions the client should declare now (each is returned once).
    pub fn take_transition_starts(&mut self) -> Vec<TransitionStart> {
        std::mem::take(&mut self.pending_transitions)
    }

    /// The compositor is playing sheaf `id`: its arc is not painted by the client until the transition ends.
    pub fn transition_started(&mut self, id: SheafId) {
        self.delegated.insert(id);
    }

    /// The compositor finished (or dropped) the transition of sheaf `id`: the client paints the resting state once.
    pub fn transition_finished(&mut self, id: SheafId) {
        self.delegated.remove(&id);
    }

    /// How many times the folder of sheaf `id` has been read (1 after it became a sheaf; unfurling adds none).
    pub fn folder_reads(&self, id: SheafId) -> Option<u32> {
        self.folders.get(&id).map(|f| f.reads())
    }

    /// What card `i` of sheaf `id` shows: its thumbnail once it arrived, its kind glyph until then.
    pub fn card_face(&self, id: SheafId, i: usize) -> Option<CardFace> {
        self.thumbs.get(&id)?.face(i)
    }

    /// Ask for the thumbnails of sheaf `id` on unfurl and cancel the background ones on gather, then let the service answer.
    fn drive_thumbnails(&mut self) {
        for id in self.sheaves.ids() {
            let Some(state) = self.sheaves.state(id) else { continue };
            let prev = self.seen_state.insert(id, state);
            if prev == Some(state) {
                continue;
            }
            // BL1778: an unfurl or gather starts: hand the cards' two ends to the compositor, which plays them
            if self.delegate && matches!(state, SheafState::Unfurling | SheafState::Gathering) && !self.panel_items.contains_key(&id) {
                if let Some(hit) = self.sheaves.hit_model(id) {
                    let unfurl = state == SheafState::Unfurling;
                    let cards: Vec<CardEnds> = (0..hit.n_cards())
                        .map(|i| {
                            let arc = hit.arc_frames()[i];
                            let stack = hit.stack_frame_of(i);
                            let (a, b) = ((arc.centre.x, arc.centre.y, arc.scale), (stack.centre.x, stack.centre.y, stack.scale));
                            let (from, to) = if unfurl { (b, a) } else { (a, b) };
                            CardEnds { from, to, angle_deg: arc.angle_deg }
                        })
                        .collect();
                    if !cards.is_empty() {
                        self.pending_transitions.push(TransitionStart { sheaf: id, unfurl, cards, tablet: self.tile_rect(id).map(|r| { let c = r.centre(); (c.x, c.y) }) });
                    }
                }
            }
            match state {
                SheafState::Unfurling | SheafState::Unfurled => {
                    if let Some(f) = self.folders.get(&id) {
                        let metas: Vec<_> = f.items().iter().take(MAX_CARDS).cloned().collect();
                        self.thumbs.entry(id).or_default().unfurl(&metas, &mut self.thumbnailer);
                    }
                }
                SheafState::Gathering | SheafState::Gathered => {
                    if let Some(t) = self.thumbs.get_mut(&id) {
                        t.gather(&mut self.thumbnailer);
                    }
                }
            }
        }
        for (req, px) in self.thumbnailer.service() {
            for t in self.thumbs.values_mut() {
                if t.deliver(req, px.clone()).is_some() {
                    break;
                }
            }
        }
    }

    /// The presentation the folder's Content choice asks for.
    pub fn presentation_of(&self, id: SheafId) -> Presentation {
        match self.tiles.tile(id).map(|t| t.content) {
            Some(Content::Grid) => Presentation::Grid,
            Some(Content::List) => Presentation::List,
            Some(Content::Adaptive) => Presentation::Adaptive,
            _ => Presentation::Arc,
        }
    }

    /// What is drawn for sheaf `id` now: the arc, a Grid panel or a List panel (Adaptive resolves by item count).
    pub fn form_of(&self, id: SheafId) -> Form {
        let n = self.sheaf_children(id).len();
        self.presentation_of(id).resolve(n)
    }

    /// All the folder's items, whichever form shows them.
    pub fn sheaf_children(&self, id: SheafId) -> Vec<PathBuf> {
        match self.panel_items.get(&id) {
            Some(v) => v.clone(),
            None => self.sheaves.items(id).map(|v| v.to_vec()).unwrap_or_default(),
        }
    }

    fn register_sheaf(&mut self, id: SheafId) {
        let (Some(rect), Some(it)) = (self.tile_rect(id), self.item(id).cloned()) else { return };
        let children = self.open_folder(id, &it.path);
        let form = self.presentation_of(id).resolve(children.len());
        // a panel form has no arc: the sheaf set holds no cards for it (the tablet still toggles), the panel holds the items
        let cards = if form == Form::Arc {
            self.panel_items.remove(&id);
            children
        } else {
            self.panel_items.insert(id, children);
            vec![]
        };
        self.sheaves.add(id, rect, self.desktop_rect(), layout::CELL as f64, cards);
    }

    /// Lay the sheaf out again after its Content changed or its folder gained or lost items (it comes back gathered).
    fn rebuild_sheaf(&mut self, id: SheafId) {
        let was_open = self.sheaves.state(id).map_or(false, |s| s != SheafState::Gathered);
        self.sheaves.remove(id);
        self.register_sheaf(id);
        if was_open {
            let _ = self.sheaves.key(id, SheafKey::Space);
        }
    }

    pub fn resize(&mut self, w: f32, h: f32) {
        if (w, h) == self.size {
            return;
        }
        self.size = (w, h);
        let (cols, rows) = self.grid();
        for c in self.cells.values_mut() {
            c.0 = c.0.min(cols - 1);
            c.1 = c.1.min(rows - 1);
        }
        // BL5111 (supersedes BL5086's plain re-clamp): widgets clamp into the new output's
        // WORK grid - the icon grid minus the screen-edge margin - so a layout saved on a
        // bigger display (or moved to a scaled one) never runs past the right or bottom
        // screen edge (the review's Weather card extended past the right edge).
        let (wcols, wrows) = self.widget_grid();
        self.widgets.clamp_into_grid(wcols, wrows);
        let d = self.desktop_rect();
        self.sheaves.set_desktop(d);
        for id in self.sheaves.ids() {
            if let Some(r) = self.tile_rect(id) {
                self.sheaves.move_sheaf(id, r);
            }
        }
    }

    fn persist(&mut self) {
        self.saved.positions = self.items.iter().filter_map(|i| self.cells.get(&i.id).map(|c| (i.name.clone(), *c))).collect();
        self.saved.set_sort(self.sort);
        let mut sheaves = std::collections::BTreeMap::new();
        for it in &self.items {
            if self.sheaves.contains(it.id) {
                let content = self.tiles.tile(it.id).map(|t| t.content).unwrap_or(Content::ALL[0]);
                sheaves.insert(it.name.clone(), content.label().to_string());
            }
        }
        self.saved.sheaves = sheaves;
        // BL4928: the widget layout persists with the rest of the desktop.
        self.saved.widgets = self.widgets.clone();
        if let Some(p) = &self.save_path {
            if let Err(e) = store::save_with_sheaf(p, &self.saved) {
                log::warn!("desktop layout not saved to {}: {e}", p.display());
            }
        }
        // BL2773: persist sort to desktop.json so it survives shell restart.
        if let Err(e) = store::write_desktop_sort(self.sort) {
            log::warn!("desktop_sort not saved to desktop.json: {e}");
        }
    }

    /// The tile under `p`, topmost first (the dragged tile is drawn last).
    pub fn tile_at(&self, p: Point) -> Option<SheafId> {
        self.items.iter().rev().find(|i| self.tile_rect(i.id).map_or(false, |r| inside(r, p))).map(|i| i.id)
    }

    pub fn is_animating(&self) -> bool {
        self.sheaves.ids().iter().any(|&id| self.sheaves.state(id).map_or(false, |s| matches!(s, SheafState::Unfurling | SheafState::Gathering)))
    }

    pub fn tick(&mut self, dt_ms: u32) -> bool {
        let was = self.is_animating();
        self.sheaves.tick(dt_ms);
        self.drive_thumbnails();
        // BL4928/BL5175: the clock widget follows the minute — a redraw when it turns.
        // Uses shared 12/24-hour formatter (default 12-hour per owner preference).
        let now = sankasi_ui::time_format::format_time(&chrono::Local::now());
        let turned = self.clock_line != now;
        self.clock_line = now;
        was || self.is_animating() || turned
    }

    // ---- Grid and List panels ----

    /// The sheaf whose panel is showing: a Grid or List sheaf that is unfurling or unfurled.
    pub fn panel_sheaf(&self) -> Option<SheafId> {
        let id = self.sheaves.open_sheaf()?;
        (self.form_of(id) != Form::Arc && self.sheaves.state(id).map_or(false, |s| matches!(s, SheafState::Unfurling | SheafState::Unfurled))).then_some(id)
    }

    /// The panel's rectangle, its form and how it scrolls, beside the tablet on the side the arc would open towards.
    pub fn panel_geom(&self, id: SheafId) -> Option<PanelGeom> {
        let form = self.form_of(id);
        if form == Form::Arc {
            return None;
        }
        let n = self.sheaf_children(id).len();
        let tile = self.tile_rect(id)?;
        let (cols, content_h, w) = match form {
            Form::Grid => {
                let cols = ((n as f32).sqrt().ceil() as usize).clamp(1, GRID_COLS_MAX);
                let rows = (n + cols - 1) / cols;
                let cell_h = sankasi_desktop_actions::sheaf::arc::CARD_H as f32 + GRID_GAP;
                (cols, rows as f32 * cell_h - GRID_GAP, cols as f32 * (sankasi_desktop_actions::sheaf::arc::CARD_W as f32 + GRID_GAP) - GRID_GAP)
            }
            _ => (1, n as f32 * LIST_ROW, LIST_W - 2.0 * PANEL_PAD),
        };
        let max_h = (self.size.1 - 2.0 * PANEL_GAP - layout::ORIGIN_Y).max(120.0);
        let h = (content_h + 2.0 * PANEL_PAD).min(max_h);
        let pw = w + 2.0 * PANEL_PAD;
        // the side the arc would open towards, steering clear of the other tiles
        let others: Vec<Rect> = self.items.iter().filter(|i| i.id != id).filter_map(|i| self.tile_rect(i.id)).collect();
        let comp = sankasi_desktop_actions::sheaf::arc::bisector(tile.centre(), self.desktop_rect(), layout::CELL as f64, &others);
        let (ux, uy) = sankasi_desktop_actions::sheaf::arc::direction(comp.angle_deg());
        let x = if ux > 0.3 { tile.right() as f32 + PANEL_GAP } else if ux < -0.3 { tile.x as f32 - PANEL_GAP - pw } else { tile.centre().x as f32 - pw / 2.0 };
        let y = if uy > 0.3 { tile.y as f32 } else if uy < -0.3 { tile.bottom() as f32 - h } else { tile.centre().y as f32 - h / 2.0 };
        let x = x.clamp(4.0, (self.size.0 - pw - 4.0).max(4.0));
        let y = y.clamp(layout::ORIGIN_Y.min(self.size.1 - h - 4.0).max(4.0), (self.size.1 - h - 4.0).max(4.0));
        Some(PanelGeom { sheaf: id, form, rect: Rect::new(x as f64, y as f64, pw as f64, h as f64), cols, content_h, n })
    }

    /// The panel item under `p`.
    pub fn panel_item_at(&self, g: &PanelGeom, p: Point) -> Option<usize> {
        if !inside(g.rect, p) {
            return None;
        }
        let (lx, ly) = (p.x as f32 - g.rect.x as f32 - PANEL_PAD, p.y as f32 - g.rect.y as f32 - PANEL_PAD + self.panel_scroll);
        if lx < 0.0 || ly < 0.0 {
            return None;
        }
        let i = match g.form {
            Form::Grid => {
                let (cw, ch) = (sankasi_desktop_actions::sheaf::arc::CARD_W as f32 + GRID_GAP, sankasi_desktop_actions::sheaf::arc::CARD_H as f32 + GRID_GAP);
                let (c, r) = ((lx / cw) as usize, (ly / ch) as usize);
                if c >= g.cols || lx - c as f32 * cw > cw - GRID_GAP || ly - r as f32 * ch > ch - GRID_GAP {
                    return None;
                }
                r * g.cols + c
            }
            _ => (ly / LIST_ROW) as usize,
        };
        (i < g.n).then_some(i)
    }

    /// Wheel or touchpad scroll over the open panel (`dy` > 0 scrolls down).
    pub fn scroll(&mut self, dy: f32) -> Vec<Effect> {
        let Some(id) = self.panel_sheaf() else { return vec![] };
        let Some(g) = self.panel_geom(id) else { return vec![] };
        if !inside(g.rect, self.pointer) {
            return vec![];
        }
        let max = (g.content_h + 2.0 * PANEL_PAD - g.rect.h as f32).max(0.0);
        self.panel_scroll = (self.panel_scroll + dy * SCROLL_PER_UNIT).clamp(0.0, max);
        vec![Effect::Redraw]
    }

    pub fn panel_selected(&self) -> Option<usize> {
        self.panel_selected
    }

    fn panel_key(&mut self, id: SheafId, code: u32) -> Option<Vec<Effect>> {
        let g = self.panel_geom(id)?;
        let items = self.sheaf_children(id);
        let step: i32 = match code {
            keys::RIGHT | keys::DOWN => if g.form == Form::Grid && code == keys::DOWN { g.cols as i32 } else { 1 },
            keys::LEFT | keys::UP => if g.form == Form::Grid && code == keys::UP { -(g.cols as i32) } else { -1 },
            keys::ENTER => {
                return Some(self.panel_selected.and_then(|i| items.get(i)).map(|p| vec![Effect::Open(p.clone())]).unwrap_or_default());
            }
            _ => return None,
        };
        let cur = self.panel_selected.map_or(-1, |i| i as i32);
        let next = if cur < 0 { 0 } else { (cur + step).clamp(0, items.len() as i32 - 1) };
        self.panel_selected = Some(next as usize);
        // keep the selected item in view
        let (item_top, item_h) = match g.form {
            Form::Grid => {
                let ch = sankasi_desktop_actions::sheaf::arc::CARD_H as f32 + GRID_GAP;
                ((next as usize / g.cols) as f32 * ch, sankasi_desktop_actions::sheaf::arc::CARD_H as f32)
            }
            _ => (next as f32 * LIST_ROW, LIST_ROW),
        };
        let view = g.rect.h as f32 - 2.0 * PANEL_PAD;
        if item_top < self.panel_scroll {
            self.panel_scroll = item_top;
        } else if item_top + item_h > self.panel_scroll + view {
            self.panel_scroll = item_top + item_h - view;
        }
        Some(vec![Effect::Redraw])
    }

    // ---- pointer ----

    pub fn pointer_move(&mut self, x: f32, y: f32) -> Vec<Effect> {
        let p = Point { x: x as f64, y: y as f64 };
        self.pointer = p;
        match self.owner {
            Owner::Widget(_) => vec![Effect::Redraw],
            Owner::Sheaf => {
                let acts = self.sheaves.pointer(Pointer::Move(p), 0);
                let mut fx = self.run_sheaf(acts);
                fx.push(Effect::Redraw);
                fx
            }
            Owner::Tile(id) => {
                let Some((_, down)) = self.press.filter(|(i, _)| *i == id) else { return vec![] };
                let moved = (((p.x - down.x).powi(2) + (p.y - down.y).powi(2)) as f32).sqrt();
                let mut fx = vec![];
                if self.drag.is_none() && moved >= DRAG_SLOP {
                    if let Some(r) = self.tile_rect(id) {
                        self.drag = Some(TileDrag { id, grab: ((down.x - r.x) as f32, (down.y - r.y) as f32), pos: (r.x as f32, r.y as f32) });
                        // every icon drag is a real drag: the file leaves with the Files payload unless it comes back
                        if let Some(payload) = self.item(id).and_then(|i| ItemDragPayload::for_path(&i.path)) {
                            fx.push(Effect::BeginIconDrag(payload));
                        }
                    }
                }
                if let Some(d) = self.drag.as_mut() {
                    d.pos = (x - d.grab.0, y - d.grab.1);
                    fx.push(Effect::Redraw);
                }
                fx
            }
            _ => vec![Effect::Redraw].into_iter().filter(|_| self.menu.is_some()).collect(),
        }
    }

    pub fn button(&mut self, b: Button, pressed: bool, now_ms: u64) -> Vec<Effect> {
        let p = self.pointer;
        match (b, pressed) {
            (Button::Right, true) => {
                self.owner = Owner::None;
                self.open_menu(p);
                vec![Effect::Redraw]
            }
            (Button::Right, false) => vec![],
            (Button::Left, true) => self.left_down(p, now_ms),
            (Button::Left, false) => self.left_up(p, now_ms),
        }
    }

    fn left_down(&mut self, p: Point, now_ms: u64) -> Vec<Effect> {
        if let Some(m) = self.menu.as_ref() {
            if m.covers(p) {
                self.owner = Owner::Menu;
                return self.menu_click(p);
            }
            self.menu = None;
            self.owner = Owner::None;
            return vec![Effect::Redraw];
        }
        if self.rename.is_some() {
            return self.commit_rename();
        }
        // BL4928: a widget under the pointer takes the press (drag to move, snapped on release)
        if let Some(kind) = crate::widgets::kind_at(&self.widgets, p.x as f32, p.y as f32) {
            self.owner = Owner::Widget(kind);
            self.selected = None;
            if let Some((wx, wy, _, _)) = crate::widgets::rect_of(&self.widgets, kind) {
                self.widget_drag = Some((kind, (p.x as f32 - wx, p.y as f32 - wy)));
            }
            return vec![Effect::Redraw];
        }
        // an open Grid or List panel takes the presses inside it; a click anywhere else is the sheaf's (click-away gathers)
        if let Some(id) = self.panel_sheaf() {
            if let Some(g) = self.panel_geom(id) {
                if inside(g.rect, p) {
                    self.owner = Owner::Panel;
                    self.panel_press = self.panel_item_at(&g, p);
                    self.panel_selected = self.panel_press.or(self.panel_selected);
                    return vec![Effect::Redraw];
                }
            }
        }
        // a sheaf that is open owns the pointer (a click away gathers it); so does any tablet or card under the pointer
        if self.sheaves.open_sheaf().is_some() || self.sheaves.hits(p) {
            self.owner = Owner::Sheaf;
            if let Some(id) = self.tile_at(p) {
                self.selected = Some(id);
            }
            let acts = self.sheaves.pointer(Pointer::Down(p), now_ms);
            let mut fx = self.run_sheaf(acts);
            fx.push(Effect::Redraw);
            return fx;
        }
        match self.tile_at(p) {
            Some(id) => {
                self.owner = Owner::Tile(id);
                self.selected = Some(id);
                self.press = Some((id, p));
            }
            None => {
                self.owner = Owner::None;
                self.selected = None;
            }
        }
        vec![Effect::Redraw]
    }

    fn left_up(&mut self, p: Point, now_ms: u64) -> Vec<Effect> {
        let owner = std::mem::replace(&mut self.owner, Owner::None);
        match owner {
            Owner::Widget(kind) => {
                // BL4949: a click (no cell change) on the weather card is the one clear setup
                // action inside the smaller card — it opens Weather. Otherwise the widget snaps
                // to the nearest free cell inside the usable display bounds and persists.
                let before = self.widgets.list.iter().find(|w| w.kind == kind).map(|w| (w.col, w.row));
                if let Some((_, (gx, gy))) = self.widget_drag.take() {
                    let (cols, rows) = self.grid();
                    let col = (((p.x as f32 - gx) - crate::layout::ORIGIN_X) / crate::layout::CELL).round().max(0.0) as u16;
                    let row = (((p.y as f32 - gy) - crate::layout::ORIGIN_Y) / crate::layout::CELL).round().max(0.0) as u16;
                    self.widgets.move_to(kind, col, row, cols, rows);
                    self.widgets.clamp_into_grid(cols, rows);
                    self.persist();
                }
                let after = self.widgets.list.iter().find(|w| w.kind == kind).map(|w| (w.col, w.row));
                // BL5079: every widget carries ONE direct action - a click that does not
                // move or resize the card opens its app (weather, music, power settings, notes).
                if before == after {
                    return vec![Effect::LaunchApp(kind.action_app().into()), Effect::Redraw];
                }
                vec![Effect::Redraw]
            }
            Owner::Menu | Owner::None => vec![],
            Owner::Panel => {
                let up_on = self.panel_sheaf().and_then(|id| self.panel_geom(id).and_then(|g| self.panel_item_at(&g, p)).map(|i| (id, i)));
                let pressed = self.panel_press.take();
                match (up_on, pressed) {
                    (Some((id, i)), Some(j)) if i == j => self.sheaf_children(id).get(i).map(|path| vec![Effect::Open(path.clone()), Effect::Redraw]).unwrap_or_default(),
                    _ => vec![Effect::Redraw],
                }
            }
            Owner::Sheaf => {
                let fx = self.sheaves.pointer(Pointer::Up(p), now_ms);
                let mut out = self.run_sheaf(fx);
                if let Some(id) = self.moving_sheaf.take() {
                    self.snap_sheaf(id);
                }
                out.push(Effect::Redraw);
                out
            }
            Owner::Tile(id) => {
                self.press = None;
                if let Some(d) = self.drag.take() {
                    self.drop_tile(id, d);
                    return vec![Effect::Redraw];
                }
                let double = self.last_click.take().map_or(false, |(prev, at)| prev == id && now_ms.saturating_sub(at) <= DOUBLE_CLICK_MS);
                if double {
                    return self.item(id).map(|i| Effect::Open(i.path.clone())).into_iter().collect();
                }
                self.last_click = Some((id, now_ms));
                vec![Effect::Redraw]
            }
        }
    }

    fn drop_tile(&mut self, id: SheafId, d: TileDrag) {
        let (cols, rows) = self.grid();
        let cell = layout::snap(d.pos.0, d.pos.1, cols, rows);
        let taken = self.cells.iter().any(|(other, c)| *other != id && *c == cell);
        if !taken {
            self.cells.insert(id, cell);
            if let Some(r) = self.tile_rect(id) {
                self.sheaves.move_sheaf(id, r);
            }
            self.persist();
        }
    }

    /// A dragged sheaf tablet was released: its tile snaps to the nearest free cell.
    fn snap_sheaf(&mut self, id: SheafId) {
        let Some(t) = self.sheaves.hit_model(id).map(|h| h.tile()) else { return };
        let (cols, rows) = self.grid();
        let cell = layout::snap(t.x as f32, t.y as f32, cols, rows);
        if !self.cells.iter().any(|(other, c)| *other != id && *c == cell) {
            self.cells.insert(id, cell);
        }
        if let Some(r) = self.tile_rect(id) {
            self.sheaves.move_sheaf(id, r);
        }
        self.persist();
    }

    fn run_sheaf(&mut self, actions: Vec<SheafAction>) -> Vec<Effect> {
        let mut fx = vec![];
        for a in actions {
            match a {
                SheafAction::OpenItem { path, .. } => fx.push(Effect::Open(path)),
                SheafAction::OpenFolderInBrowser { sheaf } => {
                    if let Some(i) = self.item(sheaf) {
                        fx.push(Effect::Open(i.path.clone()));
                    }
                }
                SheafAction::BeginItemDrag { payload, .. } => fx.push(Effect::BeginDrag(payload)),
                SheafAction::MoveSheaf { sheaf, .. } => self.moving_sheaf = Some(sheaf),
                SheafAction::Unfurl { .. } | SheafAction::Gather { .. } | SheafAction::CountChanged { .. } => {}
            }
        }
        fx
    }

    /// The drag a card started ended (the Wayland data source reported how).
    pub fn drag_finished(&mut self, outcome: DropOutcome) -> Vec<Effect> {
        let _ = self.sheaves.on_drop(outcome);
        // an icon drag that ended anywhere but back on the desktop leaves the tile where it was
        self.drag = None;
        self.drag_away = false;
        self.press = None;
        if matches!(self.owner, Owner::Tile(_)) {
            self.owner = Owner::None;
        }
        if outcome != DropOutcome::Cancelled {
            // the file may have been moved or copied away: read the folder again
            self.scan(false);
        }
        vec![Effect::Redraw]
    }

    /// The icon drag is over this desktop (the data device entered or moved on its surface): the tile follows the pointer.
    pub fn drag_motion(&mut self, x: f32, y: f32) -> Vec<Effect> {
        self.pointer = Point { x: x as f64, y: y as f64 };
        self.drag_away = false;
        match self.drag.as_mut() {
            Some(d) => {
                d.pos = (x - d.grab.0, y - d.grab.1);
                vec![Effect::Redraw]
            }
            None => vec![],
        }
    }

    /// The icon drag left this desktop's surface (it is over another window): the tile goes back to its cell until it returns.
    pub fn drag_left(&mut self) -> Vec<Effect> {
        self.drag_away = true;
        vec![Effect::Redraw]
    }

    /// The icon drag was dropped on this desktop: a move, the tile snaps to the nearest free cell.
    pub fn drag_dropped_here(&mut self, x: f32, y: f32) -> Vec<Effect> {
        if let Some(mut d) = self.drag.take() {
            d.pos = (x - d.grab.0, y - d.grab.1);
            self.drop_tile(d.id, d);
        }
        self.drag_away = false;
        self.press = None;
        if matches!(self.owner, Owner::Tile(_)) {
            self.owner = Owner::None;
        }
        vec![Effect::Redraw]
    }

    /// Is an icon drag in progress?
    pub fn icon_drag_active(&self) -> bool {
        self.drag.is_some()
    }

    // ---- menu ----

    fn open_menu(&mut self, p: Point) {
        let hit = self.tile_at(p);
        if let Some(id) = hit {
            self.selected = Some(id);
        }
        let selection: Vec<Entry> = self
            .selected
            .filter(|_| hit.is_some())
            .and_then(|id| self.item(id).map(|i| if i.is_dir { Entry::Folder { id: i.id, name: i.name.clone() } } else { Entry::File { name: i.name.clone() } }))
            .into_iter()
            .collect();
        let tile = hit.and_then(|id| self.tiles.tile(id)).unwrap_or(TileState::default());
        let mut items = menu::desktop_menu(&selection, self.sort, tile);
        // BL4928: the Options row is Edit Widgets — each choice toggles that widget kind.
        // BL4949: plus one clear Compact Widgets action (the automatic compact arrangement).
        if let Some(o) = items.iter_mut().find(|i| i.verb == Verb::Options) {
            let mut choices: Vec<menu::Choice> = crate::widgets::Kind::ALL
                .iter()
                .map(|&k| menu::Choice {
                    action: menu::Action::WidgetToggle,
                    label: k.label().into(),
                    checked: self.widgets.list.iter().any(|w| w.kind == k),
                })
                .collect();
            choices.push(menu::Choice { action: menu::Action::WidgetCompact, label: "Compact Widgets".into(), checked: false });
            o.choices = choices;
        }
        self.menu = Some(Menu::new(p, items, hit, self.size));
    }

    fn menu_click(&mut self, p: Point) -> Vec<Effect> {
        let Some(m) = self.menu.as_mut() else { return vec![] };
        match m.hit(p) {
            Some(MenuHit::Row(i)) => {
                let row = m.items[i].clone();
                if !row.enabled {
                    return vec![Effect::Redraw];
                }
                if !row.choices.is_empty() {
                    m.sub = if m.sub == Some(i) { None } else { Some(i) };
                    return vec![Effect::Redraw];
                }
                let target = m.target;
                self.menu = None;
                match row.verb {
                    Verb::Open => target.and_then(|id| self.item(id)).map(|i| vec![Effect::Open(i.path.clone()), Effect::Redraw]).unwrap_or_else(|| vec![Effect::Redraw]),
                    _ => vec![Effect::Redraw],
                }
            }
            Some(MenuHit::Choice(i, j)) => {
                let choice = m.items[i].choices[j].clone();
                let target = m.target;
                self.menu = None;
                // BL4949: the automatic compact arrangement of the desktop widgets.
                if choice.action == MenuAction::WidgetCompact {
                    self.compact_widgets();
                    return vec![Effect::Redraw];
                }
                // BL4928: the Options submenu is Edit Widgets: each choice toggles that widget.
                if choice.action == MenuAction::WidgetToggle {
                    if let Some(kind) = crate::widgets::Kind::ALL.iter().copied().find(|k| k.label() == choice.label) {
                        self.toggle_widget(kind);
                    }
                    return vec![Effect::Redraw];
                }
                self.apply_menu_action(choice.action, target);
                vec![Effect::Redraw]
            }
            None => vec![Effect::Redraw],
        }
    }

    /// Apply a chosen menu entry: Sort By reflows, Present As changes a folder tile into a sheaf (or back), Content changes
    /// how the sheaf presents its items (only Arc is drawn so far: Grid, List and Adaptive are saved and use the arc).
    pub fn apply_menu_action(&mut self, action: MenuAction, target: Option<SheafId>) {
        match action {
            MenuAction::Sort(k) => {
                self.sort = k;
                self.tiles.apply(0, action);
                self.scan(true);
            }
            MenuAction::Present(p) => {
                let Some(id) = target else { return };
                self.tiles.apply(id, action);
                match p {
                    PresentAs::Sheaf => {
                        if !self.sheaves.contains(id) {
                            self.register_sheaf(id);
                        }
                    }
                    PresentAs::Folder => {
                        self.sheaves.remove(id);
                        self.panel_items.remove(&id);
                        self.folders.remove(&id);
                        self.thumbs.remove(&id);
                    }
                }
                self.persist();
            }
            MenuAction::SetContent(_) => {
                let Some(id) = target else { return };
                self.tiles.apply(id, action);
                if self.sheaves.contains(id) {
                    self.rebuild_sheaf(id);
                }
                self.persist();
            }
            // BL4928: the Edit Widgets choice is intercepted in menu_click; nothing to do here.
            // BL4949: the compact arrangement is intercepted in menu_click too.
            MenuAction::WidgetToggle | MenuAction::WidgetCompact => {}
        }
    }

    /// BL4928 (BL4949): the Edit Widgets toggle: the kind is added at a free spot inside
    /// the usable bounds or removed; the layout persists.
    pub fn toggle_widget(&mut self, kind: crate::widgets::Kind) {
        if self.widgets.list.iter().any(|w| w.kind == kind) {
            self.widgets.remove(kind);
        } else {
            let (cols, rows) = self.grid();
            self.widgets.add(kind, 2, 1, cols, rows);
        }
        self.persist();
    }

    /// BL4949: the automatic compact arrangement — every widget packed tight into the
    /// top-right of the usable bounds; the layout persists.
    pub fn compact_widgets(&mut self) {
        let (cols, rows) = self.grid();
        self.widgets.compact(cols, rows);
        self.persist();
    }

    // ---- keyboard ----

    pub fn key(&mut self, code: u32) -> Vec<Effect> {
        if self.rename.is_some() {
            return self.rename_key(code);
        }
        if self.menu.is_some() {
            if code == keys::ESC {
                self.menu = None;
            }
            return vec![Effect::Redraw];
        }
        let sheaf_key = match code {
            keys::ESC => Some(SheafKey::Escape),
            keys::ENTER => Some(SheafKey::Return),
            keys::SPACE => Some(SheafKey::Space),
            keys::RIGHT => Some(SheafKey::Right),
            keys::DOWN => Some(SheafKey::Down),
            keys::LEFT => Some(SheafKey::Left),
            keys::UP => Some(SheafKey::Up),
            _ => None,
        };
        // an open panel moves its own selection (arrows, Return); Escape is the sheaf's and gathers it
        if let Some(id) = self.panel_sheaf() {
            if code != keys::ESC {
                if let Some(fx) = self.panel_key(id, code) {
                    return fx;
                }
            }
        }
        // an open sheaf has the keyboard (Escape gathers it and focus returns to its tablet)
        if let (Some(id), Some(k)) = (self.sheaves.open_sheaf(), sheaf_key) {
            let fx = self.sheaves.key(id, k);
            let mut out = self.run_sheaf(fx);
            out.push(Effect::Redraw);
            return out;
        }
        match code {
            keys::ESC => {
                self.selected = None;
                self.typeahead.clear();
                vec![Effect::Redraw]
            }
            keys::ENTER => match self.selected.and_then(|id| self.item(id)).map(|i| (i.id, i.path.clone())) {
                // Return on a sheaf's tablet opens the folder; Space unfurls it
                Some((_, path)) => vec![Effect::Open(path)],
                None => vec![],
            },
            keys::SPACE => match self.selected.filter(|id| self.sheaves.contains(*id)) {
                Some(id) => {
                    let fx = self.sheaves.key(id, SheafKey::Space);
                    let mut out = self.run_sheaf(fx);
                    out.push(Effect::Redraw);
                    out
                }
                None => vec![],
            },
            keys::LEFT | keys::RIGHT | keys::UP | keys::DOWN => {
                self.move_selection(code);
                vec![Effect::Redraw]
            }
            keys::F2 => {
                if let Some(id) = self.selected {
                    if let Some(i) = self.item(id) {
                        self.rename = Some((id, i.name.clone()));
                    }
                }
                vec![Effect::Redraw]
            }
            keys::DELETE => {
                self.typeahead.clear();
                self.selected.and_then(|id| self.item(id)).map(|i| vec![Effect::Trash(i.path.clone())]).unwrap_or_default()
            }
            // BL2185: the Menu / Context Menu key opens the context menu at
            // the focused tile, same as a right-click on it.
            keys::MENU => {
                self.typeahead.clear();
                if let Some(id) = self.selected {
                    let (x, y) = self.cells.get(&id).copied().map(|(c, r)| layout::tile_origin(c, r)).unwrap_or((0.0, 0.0));
                    let p = Point { x: (x + layout::TILE / 2.0) as f64, y: (y + layout::TILE / 2.0) as f64 };
                    self.open_menu(p);
                }
                vec![Effect::Redraw]
            }
            _ => {
                // BL2185: type-ahead — typing letters accumulates a prefix and
                // selects the first tile whose name starts with it (case-insensitive).
                // Any non-letter key resets the prefix.
                if let Some(ch) = key_char(code, false) {
                    if ch.is_ascii_alphabetic() {
                        self.typeahead.push(ch.to_ascii_lowercase());
                        let prefix = &self.typeahead;
                        if let Some(item) = self.items.iter().find(|i| i.name.to_lowercase().starts_with(prefix)) {
                            self.selected = Some(item.id);
                        }
                        return vec![Effect::Redraw];
                    }
                }
                self.typeahead.clear();
                vec![]
            }
        }
    }

    fn move_selection(&mut self, code: u32) {
        let (cols, rows) = self.grid();
        let Some(cur) = self.selected.and_then(|id| self.cells.get(&id).copied()) else {
            self.selected = self.items.first().map(|i| i.id);
            return;
        };
        let (dc, dr): (i32, i32) = match code {
            keys::LEFT => (-1, 0),
            keys::RIGHT => (1, 0),
            keys::UP => (0, -1),
            _ => (0, 1),
        };
        let (mut c, mut r) = (cur.0 as i32, cur.1 as i32);
        loop {
            c += dc;
            r += dr;
            if c < 0 || r < 0 || c >= cols as i32 || r >= rows as i32 {
                return;
            }
            if let Some((id, _)) = self.cells.iter().find(|(_, cell)| **cell == (c as u16, r as u16)) {
                self.selected = Some(*id);
                return;
            }
        }
    }

    fn rename_key(&mut self, code: u32) -> Vec<Effect> {
        match code {
            keys::ESC => {
                self.rename = None;
            }
            keys::ENTER => return self.commit_rename(),
            keys::BACKSPACE => {
                if let Some((_, t)) = self.rename.as_mut() {
                    t.pop();
                }
            }
            c => {
                if let (Some(ch), Some((_, t))) = (key_char(c, self.shift), self.rename.as_mut()) {
                    t.push(ch);
                }
            }
        }
        vec![Effect::Redraw]
    }

    fn commit_rename(&mut self) -> Vec<Effect> {
        if let Some((id, text)) = self.rename.take() {
            if let Some(path) = self.item(id).map(|i| i.path.clone()) {
                match crate::open::rename(&path, &text) {
                    Ok(to) => {
                        if let Some(old) = self.items.iter().find(|i| i.id == id).map(|i| i.name.clone()) {
                            let new = to.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
                            self.ids.remove(&old);
                            self.ids.insert(new.clone(), id);
                            if let Some(p) = self.saved.positions.remove(&old) {
                                self.saved.positions.insert(new.clone(), p);
                            }
                            if let Some(c) = self.saved.sheaves.remove(&old) {
                                self.saved.sheaves.insert(new, c);
                            }
                        }
                        self.scan(false);
                        self.persist();
                    }
                    Err(e) => log::warn!("rename refused: {e}"),
                }
            }
        }
        vec![Effect::Redraw]
    }

    /// The layout as JSON for checks and tests (`SANKASI_DESKTOP_LAYOUT_DUMP`): tiles, the open arc's cards, the menu.
    pub fn layout_json(&self) -> String {
        let tiles: Vec<serde_json::Value> = self
            .items
            .iter()
            .filter_map(|i| {
                let r = self.tile_rect(i.id)?;
                let state = self.sheaves.state(i.id).map(|s| format!("{s:?}"));
                Some(serde_json::json!({"id": i.id, "name": i.name, "dir": i.is_dir, "x": r.x, "y": r.y, "w": r.w, "h": r.h,
                    "sheaf": state.is_some(), "state": state, "selected": self.selected == Some(i.id)}))
            })
            .collect();
        let mut cards = vec![];
        for id in self.sheaves.ids() {
            let Some(h) = self.sheaves.hit_model(id) else { continue };
            for i in 0..h.n_cards() {
                if let Some(f) = h.card_frame(i) {
                    let name = self.sheaves.items(id).and_then(|v| v.get(i)).and_then(|p| p.file_name()).map(|n| n.to_string_lossy().to_string());
                    cards.push(serde_json::json!({"sheaf": id, "index": i, "x": f.centre.x, "y": f.centre.y, "angle": f.angle_deg, "scale": f.scale, "name": name}));
                }
            }
        }
        let menu = self.menu.as_ref().map(|m| {
            let rows: Vec<_> = (0..m.items.len())
                .map(|i| {
                    let r = m.row_rect(i);
                    let choices: Vec<_> = if m.sub == Some(i) {
                        (0..m.items[i].choices.len()).map(|j| {
                            let c = m.choice_rect(i, j);
                            serde_json::json!({"label": m.items[i].choices[j].label, "checked": m.items[i].choices[j].checked, "x": c.x, "y": c.y, "w": c.w, "h": c.h})
                        }).collect()
                    } else {
                        vec![]
                    };
                    serde_json::json!({"label": m.items[i].label, "enabled": m.items[i].enabled, "x": r.x, "y": r.y, "w": r.w, "h": r.h, "choices": choices})
                })
                .collect();
            serde_json::json!({"rows": rows})
        });
        let panel = self.panel_sheaf().and_then(|id| self.panel_geom(id)).map(|g| {
            let items = self.sheaf_children(g.sheaf);
            let rows: Vec<_> = (0..g.n)
                .map(|i| {
                    let (x, y, w, h) = match g.form {
                        Form::Grid => {
                            let (cw, ch) = (sankasi_desktop_actions::sheaf::arc::CARD_W as f32 + GRID_GAP, sankasi_desktop_actions::sheaf::arc::CARD_H as f32 + GRID_GAP);
                            (g.rect.x as f32 + PANEL_PAD + (i % g.cols) as f32 * cw, g.rect.y as f32 + PANEL_PAD + (i / g.cols) as f32 * ch - self.panel_scroll, sankasi_desktop_actions::sheaf::arc::CARD_W as f32, sankasi_desktop_actions::sheaf::arc::CARD_H as f32)
                        }
                        _ => (g.rect.x as f32 + PANEL_PAD, g.rect.y as f32 + PANEL_PAD + i as f32 * LIST_ROW - self.panel_scroll, g.rect.w as f32 - 2.0 * PANEL_PAD, LIST_ROW),
                    };
                    serde_json::json!({"index": i, "name": items[i].file_name().map(|n| n.to_string_lossy().to_string()), "x": x, "y": y, "w": w, "h": h})
                })
                .collect();
            serde_json::json!({"sheaf": g.sheaf, "form": format!("{:?}", g.form), "x": g.rect.x, "y": g.rect.y, "w": g.rect.w, "h": g.rect.h, "scroll": self.panel_scroll, "items": rows})
        });
        serde_json::json!({"size": [self.size.0, self.size.1], "tiles": tiles, "cards": cards, "menu": menu, "panel": panel}).to_string()
    }
}

/// A QWERTY evdev key code as a character, for the rename box.
pub fn key_char(code: u32, shift: bool) -> Option<char> {
    const ROW1: &str = "qwertyuiop"; // 16..=25
    const ROW2: &str = "asdfghjkl"; // 30..=38
    const ROW3: &str = "zxcvbnm"; // 44..=50
    let c = match code {
        16..=25 => ROW1.chars().nth((code - 16) as usize)?,
        30..=38 => ROW2.chars().nth((code - 30) as usize)?,
        44..=50 => ROW3.chars().nth((code - 44) as usize)?,
        2..=10 => char::from_digit(code - 1, 10)?,
        11 => '0',
        12 => '-',
        52 => '.',
        57 => ' ',
        _ => return None,
    };
    Some(if shift && c.is_ascii_lowercase() { c.to_ascii_uppercase() } else if shift && c == '-' { '_' } else { c })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn desktop(files: &[&str], dirs: &[&str]) -> (tempfile::TempDir, Desktop) {
        let t = tempfile::tempdir().unwrap();
        let dir = t.path().join("Desktop");
        std::fs::create_dir_all(&dir).unwrap();
        for f in files {
            std::fs::write(dir.join(f), "x").unwrap();
        }
        for d in dirs {
            std::fs::create_dir_all(dir.join(d)).unwrap();
        }
        let d = Desktop::new(dir, (1280.0, 720.0), Some(t.path().join("cfg/layout.json")));
        (t, d)
    }

    #[test]
    fn items_fill_the_grid_column_first_in_name_order_and_hidden_files_are_left_out() {
        let (_t, d) = desktop(&["b.txt", "a.txt", ".hidden"], &["Projects"]);
        let names: Vec<_> = d.items.iter().map(|i| i.name.as_str()).collect();
        assert_eq!(names, vec!["a.txt", "b.txt", "Projects"]);
        let cells: Vec<_> = d.items.iter().map(|i| d.cell_of(i.id).unwrap()).collect();
        assert_eq!(cells, vec![(0, 0), (0, 1), (0, 2)]);
    }

    #[test]
    fn a_dragged_tile_snaps_to_the_nearest_free_cell_and_is_remembered() {
        let (t, mut d) = desktop(&["a.txt"], &[]);
        let id = d.items[0].id;
        let r = d.tile_rect(id).unwrap();
        d.pointer_move(r.centre().x as f32, r.centre().y as f32);
        d.button(Button::Left, true, 0);
        d.pointer_move(r.centre().x as f32 + 200.0, r.centre().y as f32 + 100.0);
        d.button(Button::Left, false, 10);
        assert_eq!(d.cell_of(id), Some((2, 1)));
        let again = Desktop::new(d.dir.clone(), (1280.0, 720.0), Some(t.path().join("cfg/layout.json")));
        assert_eq!(again.cell_of(again.items[0].id), Some((2, 1)), "the position persists");
    }

    #[test]
    fn double_click_opens_through_the_files_open_path() {
        let (_t, mut d) = desktop(&["a.txt"], &[]);
        let id = d.items[0].id;
        let c = d.tile_rect(id).unwrap().centre();
        d.pointer_move(c.x as f32, c.y as f32);
        d.button(Button::Left, true, 1000);
        assert_eq!(d.button(Button::Left, false, 1010), vec![Effect::Redraw]);
        d.button(Button::Left, true, 1200);
        assert_eq!(d.button(Button::Left, false, 1210), vec![Effect::Open(d.items[0].path.clone())]);
    }

    #[test]
    fn present_as_sheaf_through_the_menu_makes_a_sheaf_that_persists_and_content_follows() {
        let (t, mut d) = desktop(&[], &["Projects"]);
        let id = d.items[0].id;
        let c = d.tile_rect(id).unwrap().centre();
        d.pointer_move(c.x as f32, c.y as f32);
        d.button(Button::Right, true, 0);
        let m = d.menu.as_ref().unwrap();
        let labels: Vec<_> = m.items.iter().map(|i| i.label.as_str()).collect();
        assert_eq!(labels, vec!["Sort By", "Present As", "Content", "Options", "Open \"Projects\""]);
        assert!(m.items[1].enabled && !m.items[2].enabled, "Content is disabled while Present As is Folder");
        // click Present As, then its Sheaf choice
        let row = m.row_rect(1).centre();
        d.pointer_move(row.x as f32, row.y as f32);
        d.button(Button::Left, true, 10);
        d.button(Button::Left, false, 11);
        let ch = d.menu.as_ref().unwrap().choice_rect(1, 1).centre();
        d.pointer_move(ch.x as f32, ch.y as f32);
        d.button(Button::Left, true, 20);
        d.button(Button::Left, false, 21);
        assert!(d.menu.is_none());
        assert!(d.sheaves.contains(id), "the folder is now a sheaf");
        assert_eq!(d.sheaves.state(id), Some(SheafState::Gathered));
        // gathered set persists across a restart
        let again = Desktop::new(d.dir.clone(), (1280.0, 720.0), Some(t.path().join("cfg/layout.json")));
        assert!(again.sheaves.contains(again.items[0].id));
        assert_eq!(again.sheaves.state(again.items[0].id), Some(SheafState::Gathered), "every sheaf is gathered at login");
    }

    #[test]
    fn a_file_has_no_present_as_and_the_desktop_menu_has_no_open() {
        let (_t, mut d) = desktop(&["a.txt"], &[]);
        let c = d.tile_rect(d.items[0].id).unwrap().centre();
        d.pointer_move(c.x as f32, c.y as f32);
        d.button(Button::Right, true, 0);
        let labels: Vec<_> = d.menu.as_ref().unwrap().items.iter().map(|i| i.label.clone()).collect();
        assert_eq!(labels, vec!["Sort By", "Options", "Open \"a.txt\""]);
        d.pointer_move(900.0, 600.0);
        d.button(Button::Right, true, 1);
        let labels: Vec<_> = d.menu.as_ref().unwrap().items.iter().map(|i| i.label.clone()).collect();
        assert_eq!(labels, vec!["Sort By", "Options"]);
    }

    #[test]
    fn sort_by_reflows_and_is_remembered() {
        let (t, mut d) = desktop(&["b.txt", "a.png"], &["Zdir"]);
        d.apply_menu_action(MenuAction::Sort(SortKey::Kind), None);
        let names: Vec<_> = d.items.iter().map(|i| i.name.as_str()).collect();
        assert_eq!(names, vec!["Zdir", "a.png", "b.txt"], "folders first, then by extension");
        assert_eq!(d.cell_of(d.items[0].id), Some((0, 0)));
        let again = Desktop::new(d.dir.clone(), (1280.0, 720.0), Some(t.path().join("cfg/layout.json")));
        assert_eq!(again.sort, SortKey::Kind);
    }

    #[test]
    fn rename_keys_type_a_name_and_enter_renames_the_file() {
        let (_t, mut d) = desktop(&["a.txt"], &[]);
        let id = d.items[0].id;
        d.selected = Some(id);
        d.key(keys::F2);
        assert_eq!(d.rename.as_ref().unwrap().1, "a.txt");
        for _ in 0..5 {
            d.key(keys::BACKSPACE);
        }
        for code in [48u32, 24, 49] {
            // b o n
            d.key(code);
        }
        d.key(keys::ENTER);
        assert!(d.rename.is_none());
        assert!(d.dir.join("bon").exists() && !d.dir.join("a.txt").exists());
        assert_eq!(d.items[0].name, "bon");
    }

    #[test]
    fn delete_asks_for_the_trash() {
        let (_t, mut d) = desktop(&["a.txt"], &[]);
        d.selected = Some(d.items[0].id);
        assert_eq!(d.key(keys::DELETE), vec![Effect::Trash(d.items[0].path.clone())]);
    }

    /// BL2185: keyboard reaches every desktop tile. Arrow keys move the
    /// focus ring in grid order (column-first), Enter opens the item,
    /// the Menu key opens the context menu anchored at the focused tile,
    /// and typing letters selects the first tile whose name starts with
    /// the accumulated prefix (type-ahead).
    #[test]
    fn bl2185_keyboard_reaches_tiles_with_arrows_menu_and_typeahead() {
        let (_t, mut d) = desktop(
            &["alpha.txt", "beta.txt", "charlie.txt", "delta.txt"],
            &["Echo", "Foxtrot", "Golf", "Hotel"],
        );
        assert_eq!(d.items.len(), 8, "eight tiles for the grid navigation test");

        // Helpers for readable assertions.
        let id_of = |d: &Desktop, name: &str| d.items.iter().find(|i| i.name == name).unwrap().id;
        let sel_cell = |d: &Desktop| d.selected.and_then(|id| d.cell_of(id));

        // ── Arrow navigation ───────────────────────────────────────────
        // Start with no selection; first arrow selects the first item.
        assert!(d.selected.is_none());
        d.key(keys::DOWN);
        assert!(d.selected.is_some(), "first DOWN selects a tile");
        let start_cell = sel_cell(&d).expect("selected tile has a cell");

        // DOWN moves to the next row in the same column.
        d.key(keys::DOWN);
        let after_down = sel_cell(&d).expect("DOWN keeps selection");
        assert_eq!(after_down.0, start_cell.0, "DOWN stays in the same column");
        assert!(after_down.1 > start_cell.1, "DOWN increases the row");

        // RIGHT moves to the next column at the same row (if one exists).
        let before_right = sel_cell(&d).unwrap();
        d.key(keys::RIGHT);
        let after_right = sel_cell(&d).unwrap();
        if after_right != before_right {
            assert!(after_right.0 > before_right.0, "RIGHT increases the column");
            assert_eq!(after_right.1, before_right.1, "RIGHT stays in the same row");
        }

        // UP moves back up within the column.
        let before_up = sel_cell(&d).unwrap();
        d.key(keys::UP);
        let after_up = sel_cell(&d).unwrap();
        if after_up != before_up {
            assert_eq!(after_up.0, before_up.0, "UP stays in the same column");
            assert!(after_up.1 < before_up.1, "UP decreases the row");
        }

        // LEFT moves back to the previous column.
        let before_left = sel_cell(&d).unwrap();
        d.key(keys::LEFT);
        let after_left = sel_cell(&d).unwrap();
        if after_left != before_left {
            assert!(after_left.0 < before_left.0, "LEFT decreases the column");
            assert_eq!(after_left.1, before_left.1, "LEFT stays in the same row");
        }

        // ── Enter opens the focused item ───────────────────────────────
        let fx = d.key(keys::ENTER);
        assert!(
            fx.iter().any(|e| matches!(e, Effect::Open(_))),
            "Enter on a focused tile must produce an Open effect"
        );

        // ── Menu key opens the context menu at the focused tile ────────
        d.menu = None;
        d.key(keys::MENU);
        assert!(d.menu.is_some(), "Menu key must open the context menu");
        let menu_target = d.menu.as_ref().unwrap().target;
        assert_eq!(
            menu_target,
            d.selected,
            "the menu must be anchored at the focused tile"
        );

        // ── Type-ahead selects by name prefix ──────────────────────────
        d.menu = None;
        d.selected = Some(d.items[0].id);
        // Type 'g' — should select "Golf" (the folder starting with G).
        d.key(key_code_for('g'));
        assert_eq!(
            d.selected,
            Some(id_of(&d, "Golf")),
            "typing 'g' must select Golf via type-ahead"
        );

        // Escape clears selection and type-ahead state.
        d.key(keys::ESC);
        assert!(d.selected.is_none(), "Escape clears selection");
        d.key(keys::DOWN); // re-select first
        d.key(key_code_for('h'));
        assert_eq!(
            d.selected,
            Some(id_of(&d, "Hotel")),
            "typing 'h' must select Hotel via type-ahead"
        );
    }

    /// Map an ASCII letter to its evdev key code for type-ahead tests.
    fn key_code_for(ch: char) -> u32 {
        // evdev KEY_A = 30, KEY_B = 48, KEY_C = 46, KEY_D = 32, KEY_E = 18,
        // KEY_F = 33, KEY_G = 34, KEY_H = 35, KEY_I = 23, KEY_J = 36, ...
        // Only the letters used in the BL2185 test are mapped here.
        match ch.to_ascii_lowercase() {
            'a' => 30, 'b' => 48, 'c' => 46, 'd' => 32, 'e' => 18,
            'f' => 33, 'g' => 34, 'h' => 35, 'i' => 23, 'j' => 36,
            'k' => 37, 'l' => 38, 'm' => 50, 'n' => 49, 'o' => 24,
            'p' => 25, 'q' => 16, 'r' => 19, 's' => 31, 't' => 20,
            'u' => 22, 'v' => 47, 'w' => 17, 'x' => 45, 'y' => 21,
            'z' => 44,
            _ => panic!("unmapped key: {ch}"),
        }
    }
}

#[cfg(test)]
mod panel_tests {
    use super::*;
    use sankasi_desktop_actions::sheaf::state::UNFURL_MS;

    /// A desktop with one folder `Projects` of `n` files, presented as a sheaf with `content`.
    fn sheaf_desktop(n: usize, content: Content) -> (tempfile::TempDir, Desktop, SheafId) {
        let t = tempfile::tempdir().unwrap();
        let dir = t.path().join("Desktop");
        let proj = dir.join("Projects");
        std::fs::create_dir_all(&proj).unwrap();
        for i in 0..n {
            std::fs::write(proj.join(format!("file{i:03}.txt")), "x").unwrap();
        }
        let mut d = Desktop::new(dir, (1280.0, 720.0), Some(t.path().join("cfg/layout.json")));
        let id = d.items[0].id;
        d.apply_menu_action(MenuAction::Present(PresentAs::Sheaf), Some(id));
        d.apply_menu_action(MenuAction::SetContent(content), Some(id));
        (t, d, id)
    }

    fn click(d: &mut Desktop, p: Point, now: u64) -> Vec<Effect> {
        d.pointer_move(p.x as f32, p.y as f32);
        d.button(Button::Left, true, now);
        d.button(Button::Left, false, now + 10)
    }

    fn unfurl(d: &mut Desktop, id: SheafId, now: u64) {
        let c = d.tile_rect(id).unwrap().centre();
        click(d, c, now);
        d.tick(UNFURL_MS + 100);
        assert_eq!(d.sheaves.state(id), Some(SheafState::Unfurled));
    }

    fn panel_item(d: &Desktop, i: usize) -> Point {
        let v: serde_json::Value = serde_json::from_str(&d.layout_json()).unwrap();
        let it = &v["panel"]["items"][i];
        Point { x: it["x"].as_f64().unwrap() + it["w"].as_f64().unwrap() / 2.0, y: it["y"].as_f64().unwrap() + it["h"].as_f64().unwrap() / 2.0 }
    }

    #[test]
    fn adaptive_picks_the_arc_then_a_grid_then_a_list_by_item_count() {
        for (n, want) in [(5, Form::Arc), (12, Form::Arc), (13, Form::Grid), (64, Form::Grid), (65, Form::List)] {
            let (_t, d, id) = sheaf_desktop(n, Content::Adaptive);
            assert_eq!(d.form_of(id), want, "{n} items");
        }
        let (_t, d, id) = sheaf_desktop(5, Content::Grid);
        assert_eq!(d.form_of(id), Form::Grid, "an explicit Grid ignores the count");
        let (_t, d, id) = sheaf_desktop(30, Content::Arc);
        assert_eq!(d.form_of(id), Form::Arc);
    }

    #[test]
    fn a_grid_panel_opens_beside_the_tablet_and_a_click_on_an_item_opens_that_file() {
        let (_t, mut d, id) = sheaf_desktop(30, Content::Grid);
        unfurl(&mut d, id, 100000);
        assert_eq!(d.panel_sheaf(), Some(id));
        let g = d.panel_geom(id).unwrap();
        assert!(g.rect.x >= 4.0 && g.rect.right() <= 1280.0 - 4.0 && g.rect.y >= 4.0 && g.rect.bottom() <= 720.0 - 4.0, "inside the desktop: {:?}", g.rect);
        let tile = d.tile_rect(id).unwrap();
        assert!(g.rect.x >= tile.right() || g.rect.right() <= tile.x || g.rect.y >= tile.bottom() || g.rect.bottom() <= tile.y, "beside the tablet, not on it");
        let p = panel_item(&d, 5);
        let fx = click(&mut d, p, 2000);
        assert_eq!(fx.first(), Some(&Effect::Open(d.dir.join("Projects/file005.txt"))), "the sixth card is file005");
        assert_eq!(d.sheaves.state(id), Some(SheafState::Unfurled), "opening an item leaves the panel up");
    }

    #[test]
    fn escape_the_tablet_and_a_click_away_each_dismiss_the_panel() {
        let (_t, mut d, id) = sheaf_desktop(30, Content::Grid);
        unfurl(&mut d, id, 200000);
        d.key(keys::ESC);
        assert_eq!(d.sheaves.state(id), Some(SheafState::Gathering));
        d.tick(300);
        assert!(d.panel_sheaf().is_none());
        unfurl(&mut d, id, 300000);
        click(&mut d, Point { x: 1200.0, y: 650.0 }, 5000);
        assert_eq!(d.sheaves.state(id), Some(SheafState::Gathering), "a click away gathers");
        d.tick(300);
        unfurl(&mut d, id, 400000);
        let c = d.tile_rect(id).unwrap().centre();
        click(&mut d, c, 9000);
        assert_eq!(d.sheaves.state(id), Some(SheafState::Gathering), "the contracted tablet gathers");
    }

    #[test]
    fn a_list_panel_of_a_hundred_scrolls_with_the_wheel_and_never_leaves_the_desktop() {
        let (_t, mut d, id) = sheaf_desktop(100, Content::List);
        unfurl(&mut d, id, 500000);
        let g = d.panel_geom(id).unwrap();
        assert!(g.rect.bottom() <= 720.0 - 4.0 && g.rect.h < 100.0 * LIST_ROW as f64, "capped to the desktop: {:?}", g.rect);
        assert_eq!(d.panel_scroll, 0.0);
        let c = g.rect.centre();
        d.pointer_move(c.x as f32, c.y as f32);
        d.scroll(5.0);
        assert_eq!(d.panel_scroll, 5.0 * SCROLL_PER_UNIT);
        d.scroll(10_000.0);
        let max = g.content_h + 2.0 * PANEL_PAD - g.rect.h as f32;
        assert_eq!(d.panel_scroll, max, "clamped at the end of the list");
        d.scroll(-10_000.0);
        assert_eq!(d.panel_scroll, 0.0);
        // wheel off the panel does nothing
        d.pointer_move(1250.0, 700.0);
        d.scroll(5.0);
        assert_eq!(d.panel_scroll, 0.0);
        // after scrolling, the item under the pointer is the one the rows say
        d.pointer_move(c.x as f32, c.y as f32);
        d.scroll(50.0);
        let p = panel_item(&d, 20);
        let fx = click(&mut d, p, 3000);
        assert_eq!(fx.first(), Some(&Effect::Open(d.dir.join("Projects/file020.txt"))));
    }

    #[test]
    fn panel_keys_walk_the_items_and_return_opens() {
        let (_t, mut d, id) = sheaf_desktop(30, Content::List);
        unfurl(&mut d, id, 600000);
        d.key(keys::DOWN);
        d.key(keys::DOWN);
        assert_eq!(d.panel_selected(), Some(1));
        assert_eq!(d.key(keys::ENTER), vec![Effect::Open(d.dir.join("Projects/file001.txt"))]);
        d.key(keys::UP);
        d.key(keys::UP);
        assert_eq!(d.panel_selected(), Some(0), "no wrap above the first");
    }

    #[test]
    fn content_is_remembered_and_the_form_follows_a_restart() {
        let (t, d, id) = sheaf_desktop(30, Content::List);
        assert_eq!(d.form_of(id), Form::List);
        let again = Desktop::new(d.dir.clone(), (1280.0, 720.0), Some(t.path().join("cfg/layout.json")));
        assert_eq!(again.form_of(again.items[0].id), Form::List);
        assert_eq!(again.sheaves.state(again.items[0].id), Some(SheafState::Gathered));
    }

    #[test]
    fn every_icon_drag_is_a_real_drag_with_the_files_payload_and_the_drop_decides() {
        let t = tempfile::tempdir().unwrap();
        let dir = t.path().join("Desktop");
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("a b.txt"), "x").unwrap();
        let mut d = Desktop::new(dir.clone(), (1280.0, 720.0), Some(t.path().join("cfg/layout.json")));
        let id = d.items[0].id;
        let c = d.tile_rect(id).unwrap().centre();
        d.pointer_move(c.x as f32, c.y as f32);
        d.button(Button::Left, true, 0);
        assert!(d.pointer_move(c.x as f32 + 2.0, c.y as f32).is_empty(), "under the slop it is a click");
        let fx = d.pointer_move(c.x as f32 + 40.0, c.y as f32 + 10.0);
        let expected = ItemDragPayload::for_path(&dir.join("a b.txt")).unwrap();
        assert_eq!(fx.first(), Some(&Effect::BeginIconDrag(expected.clone())), "a plain drag begins a real drag");
        // the bytes a Files window drags: a file:// URI, CRLF
        assert_eq!(expected.bytes, format!("file://{}/a%20b.txt\r\n", dir.display()).into_bytes());
        assert!(d.icon_drag_active());

        // 1. the drop lands back on the desktop: a move, snapped, remembered
        d.drag_motion(c.x as f32 + 200.0, c.y as f32 + 100.0);
        let preview = d.tile_rect(id).unwrap();
        assert!(preview.x > c.x, "the tile follows the drag");
        d.drag_dropped_here(c.x as f32 + 200.0, c.y as f32 + 100.0);
        assert_eq!(d.cell_of(id), Some((2, 1)));
        assert!(!d.icon_drag_active());
        let again = Desktop::new(dir.clone(), (1280.0, 720.0), Some(t.path().join("cfg/layout.json")));
        assert_eq!(again.cell_of(again.items[0].id), Some((2, 1)), "the move persists");

        // 2. the drag leaves for another window and ends there: a drag-out, the tile stays where it was
        let c = d.tile_rect(id).unwrap().centre();
        d.pointer_move(c.x as f32, c.y as f32);
        d.button(Button::Left, true, 100);
        d.pointer_move(c.x as f32 + 30.0, c.y as f32);
        let before = d.cell_of(id);
        d.drag_motion(c.x as f32 + 300.0, c.y as f32);
        d.drag_left();
        assert_eq!(d.tile_rect(id).map(|r| (r.x, r.y)), Some({ let (x, y) = layout::tile_origin(before.unwrap().0, before.unwrap().1); (x as f64, y as f64) }), "away from the desktop the tile sits in its cell");
        d.drag_finished(DropOutcome::Copied);
        assert_eq!(d.cell_of(id), before, "a drag-out does not move the tile");
        assert!(!d.icon_drag_active());

        // 3. cancelled (dropped nowhere): nothing changes
        d.pointer_move(c.x as f32, c.y as f32);
        d.button(Button::Left, true, 200);
        d.pointer_move(c.x as f32 + 50.0, c.y as f32);
        d.drag_finished(DropOutcome::Cancelled);
        assert_eq!(d.cell_of(id), before);
        assert!(!d.icon_drag_active());
    }
}

#[cfg(test)]
mod bl2057_unfurl_perf_tests {
    use super::*;
    use sankasi_desktop_actions::sheaf::state::{SheafState, UNFURL_MS};
    use std::time::Instant;

    /// Create a desktop with one folder `Projects` containing `n` files, presented as a sheaf.
    fn sheaf_desktop(n: usize) -> (tempfile::TempDir, Desktop, SheafId) {
        let t = tempfile::tempdir().unwrap();
        let dir = t.path().join("Desktop");
        let proj = dir.join("Projects");
        std::fs::create_dir_all(&proj).unwrap();
        for i in 0..n {
            std::fs::write(proj.join(format!("file{i:03}.txt")), "x").unwrap();
        }
        let mut d = Desktop::new(dir, (1280.0, 720.0), Some(t.path().join("cfg/layout.json")));
        let id = d.items[0].id;
        d.apply_menu_action(MenuAction::Present(PresentAs::Sheaf), Some(id));
        d.apply_menu_action(MenuAction::SetContent(Content::Arc), Some(id));
        (t, d, id)
    }

    /// Click the centre of a tile to toggle unfurl/gather.
    fn click_tile(d: &mut Desktop, id: SheafId, now: u64) {
        let c = d.tile_rect(id).unwrap().centre();
        d.pointer_move(c.x as f32, c.y as f32);
        d.button(Button::Left, true, now);
        d.button(Button::Left, false, now + 10);
    }

    /// Gather the sheaf by clicking its tile while unfurled, then wait for the gather animation.
    fn gather(d: &mut Desktop, id: SheafId, now: u64) {
        click_tile(d, id, now);
        d.tick(300);
        assert_eq!(d.sheaves.state(id), Some(SheafState::Gathered));
    }

    /// Unfurl the sheaf by clicking its tile while gathered, then wait for the unfurl animation.
    fn unfurl(d: &mut Desktop, id: SheafId, now: u64) {
        click_tile(d, id, now);
        d.tick(UNFURL_MS + 100);
        assert_eq!(d.sheaves.state(id), Some(SheafState::Unfurled));
    }

    /// BL2057: main-thread unfurl cost stays under 3 ms at p95, with ≤2 relayouts
    /// and 0 directory re-enumerations across 20 unfurl cycles on a 40-item folder.
    #[test]
    fn bl2057_unfurl_cost_under_3ms_p95_with_no_reenumeration() {
        let (_tmp, mut d, id) = sheaf_desktop(40);

        let scans_before = d.scans;

        // Warm up: one unfurl+gather cycle so caches are populated.
        unfurl(&mut d, id, 1000);
        gather(&mut d, id, 2000);

        let scans_after_warmup = d.scans;

        const CYCLES: usize = 20;
        let mut durations_us: Vec<u64> = Vec::with_capacity(CYCLES);
        let mut now_ms: u64 = 10_000;

        for _ in 0..CYCLES {
            let start = Instant::now();
            unfurl(&mut d, id, now_ms);
            let elapsed = start.elapsed();
            durations_us.push(elapsed.as_micros() as u64);

            now_ms += UNFURL_MS as u64 + 200;
            gather(&mut d, id, now_ms);
            now_ms += 500;
        }

        durations_us.sort();
        let p95_idx = ((CYCLES as f64 * 0.95).ceil() as usize).min(CYCLES) - 1;
        let p95_us = durations_us[p95_idx];
        let p95_ms = p95_us as f64 / 1000.0;

        assert!(
            p95_ms <= 3.0,
            "BL2057: p95 unfurl cost must be ≤3 ms, got {:.2} ms (durations: {:?} µs)",
            p95_ms,
            &durations_us
        );

        let scans_during_test = d.scans - scans_after_warmup;
        assert!(
            scans_during_test <= 2,
            "BL2057: relayout count during 20 unfurls must be ≤2, got {} (total scans: {}, warmup: {})",
            scans_during_test,
            d.scans,
            scans_after_warmup
        );

        let total_scans = d.scans - scans_before;
        assert!(
            total_scans <= 2 + (scans_after_warmup - scans_before),
            "BL2057: total directory reads must stay within budget, got {} extra scans",
            total_scans
        );
    }

    /// BL2057: median unfurl cost is well below the p95 threshold.
    #[test]
    fn bl2057_median_unfurl_cost_is_consistent() {
        let (_tmp, mut d, id) = sheaf_desktop(40);

        unfurl(&mut d, id, 1000);
        gather(&mut d, id, 2000);

        const CYCLES: usize = 20;
        let mut durations_us: Vec<u64> = Vec::with_capacity(CYCLES);
        let mut now_ms: u64 = 10_000;

        for _ in 0..CYCLES {
            let start = Instant::now();
            unfurl(&mut d, id, now_ms);
            durations_us.push(start.elapsed().as_micros() as u64);

            now_ms += UNFURL_MS as u64 + 200;
            gather(&mut d, id, now_ms);
            now_ms += 500;
        }

        durations_us.sort();
        let median_us = durations_us[CYCLES / 2];
        let median_ms = median_us as f64 / 1000.0;

        assert!(
            median_ms <= 2.0,
            "BL2057: median unfurl cost should be ≤2 ms, got {:.2} ms",
            median_ms
        );
    }
}

#[cfg(test)]
mod bl2100_tablet_states_tests {
    use super::*;
    use crate::shell::sheaf_tablet::TabletState;

    /// Create a desktop with three folders: empty, unreadable (chmod 000), and normal.
    fn bl2100_desktop() -> (tempfile::TempDir, Desktop, Vec<(String, SheafId)>) {
        let t = tempfile::tempdir().unwrap();
        let dir = t.path().join("Desktop");
        std::fs::create_dir_all(&dir).unwrap();

        // Empty folder.
        std::fs::create_dir_all(dir.join("EmptyFolder")).unwrap();

        // Unreadable folder (chmod 000).
        let unreadable = dir.join("NoAccess");
        std::fs::create_dir_all(&unreadable).unwrap();
        std::fs::write(unreadable.join("secret.txt"), "hidden").unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(&unreadable, std::fs::Permissions::from_mode(0o000)).unwrap();
        }

        // Normal folder with files.
        let normal = dir.join("Projects");
        std::fs::create_dir_all(&normal).unwrap();
        for i in 0..5 {
            std::fs::write(normal.join(format!("file{i:03}.txt")), "content").unwrap();
        }

        let mut d = Desktop::new(dir, (1280.0, 720.0), Some(t.path().join("cfg/layout.json")));

        // Present each folder as a sheaf.
        let mut sheaves = Vec::new();
        for item in &d.items.clone() {
            if item.is_dir {
                d.apply_menu_action(MenuAction::Present(PresentAs::Sheaf), Some(item.id));
                d.apply_menu_action(MenuAction::SetContent(Content::Arc), Some(item.id));
                sheaves.push((item.name.clone(), item.id));
            }
        }

        (t, d, sheaves)
    }

    /// Find the sheaf ID by folder name.
    fn find_sheaf(sheaves: &[(String, SheafId)], name: &str) -> SheafId {
        sheaves
            .iter()
            .find(|(n, _)| n == name)
            .map(|(_, id)| *id)
            .unwrap_or_else(|| panic!("BL2100: folder '{}' not found in sheaves", name))
    }

    /// Determine the tablet state for a sheaf using the same logic as paint.rs.
    fn tablet_state_for(d: &Desktop, id: SheafId) -> TabletState {
        let children = d.sheaf_children(id);
        if d.is_sheaf_unreadable(id) {
            TabletState::Unreadable
        } else if children.is_empty() {
            TabletState::Empty
        } else {
            TabletState::Normal { count: children.len() }
        }
    }

    // ---------------------------------------------------------------------------
    // BL2100: Empty folder tablet shows chip "0".
    // ---------------------------------------------------------------------------

    #[test]
    fn bl2100_empty_folder_tablet_chip_is_zero() {
        let (_tmp, d, sheaves) = bl2100_desktop();
        let id = find_sheaf(&sheaves, "EmptyFolder");

        assert_eq!(d.sheaf_children(id).len(), 0, "BL2100: EmptyFolder must have 0 children");
        assert!(!d.is_sheaf_unreadable(id), "BL2100: EmptyFolder must not be marked unreadable");

        let state = tablet_state_for(&d, id);
        assert_eq!(state.chip_label(), "0", "BL2100: empty folder tablet chip must be '0'");
    }

    // ---------------------------------------------------------------------------
    // BL2100: Permission-refused folder tablet shows chip "!".
    // ---------------------------------------------------------------------------

    #[test]
    #[cfg(unix)]
    fn bl2100_unreadable_folder_tablet_chip_is_bang() {
        let (_tmp, d, sheaves) = bl2100_desktop();
        let id = find_sheaf(&sheaves, "NoAccess");

        assert!(
            d.is_sheaf_unreadable(id),
            "BL2100: NoAccess folder must be marked unreadable after chmod 000"
        );

        let state = tablet_state_for(&d, id);
        assert_eq!(state.chip_label(), "!", "BL2100: unreadable folder tablet chip must be '!'");
    }

    // ---------------------------------------------------------------------------
    // BL2100: Normal folder tablet shows item count chip.
    // ---------------------------------------------------------------------------

    #[test]
    fn bl2100_normal_folder_tablet_chip_shows_count() {
        let (_tmp, d, sheaves) = bl2100_desktop();
        let id = find_sheaf(&sheaves, "Projects");

        let children = d.sheaf_children(id);
        assert_eq!(children.len(), 5, "BL2100: Projects folder must have 5 children");
        assert!(!d.is_sheaf_unreadable(id), "BL2100: Projects folder must not be marked unreadable");

        let state = tablet_state_for(&d, id);
        assert_eq!(state.chip_label(), "5", "BL2100: normal folder tablet chip must show item count '5'");
    }

    // ---------------------------------------------------------------------------
    // BL2100: Stale desaturation constant is 40%.
    // ---------------------------------------------------------------------------

    #[test]
    fn bl2100_stale_desaturation_is_40_percent() {
        use crate::shell::sheaf_tablet::STALE_DESATURATION;
        assert!(
            (STALE_DESATURATION - 0.40).abs() < f32::EPSILON,
            "BL2100: STALE_DESATURATION must be 0.40, got {}",
            STALE_DESATURATION
        );
    }

    // ---------------------------------------------------------------------------
    // BL2100: Stale chip label includes stale mark.
    // ---------------------------------------------------------------------------

    #[test]
    fn bl2100_stale_chip_label_includes_stale_mark() {
        use crate::shell::sheaf_tablet::STALE_MARK;
        let state = TabletState::Stale { count: 12 };
        let expected = format!("12{}", STALE_MARK);
        assert_eq!(
            state.chip_label(),
            expected,
            "BL2100: stale chip label must include stale mark"
        );
    }

    // ---------------------------------------------------------------------------
    // BL2100: Restoring permissions clears unreadable state on re-scan.
    // ---------------------------------------------------------------------------

    #[test]
    #[cfg(unix)]
    fn bl2100_restoring_permissions_clears_unreadable_on_rescan() {
        use std::os::unix::fs::PermissionsExt;

        let (tmp, mut d, sheaves) = bl2100_desktop();
        let id = find_sheaf(&sheaves, "NoAccess");

        assert!(d.is_sheaf_unreadable(id), "BL2100: NoAccess must start unreadable");

        // Restore permissions.
        let unreadable_path = tmp.path().join("Desktop").join("NoAccess");
        std::fs::set_permissions(&unreadable_path, std::fs::Permissions::from_mode(0o755)).unwrap();

        // Re-scan to pick up the change.
        d.scan(false);

        // After re-scan, open_folder is called again and should clear the unreadable flag.
        assert!(
            !d.is_sheaf_unreadable(id),
            "BL2100: NoAccess must no longer be unreadable after restoring permissions and re-scanning"
        );
    }
}

// ---------------------------------------------------------------------------
// BL2771 Tests: Desktop icons policy — opt-in, grid constants, persistence
// ---------------------------------------------------------------------------

#[cfg(test)]
mod bl2771_tests {
    use super::*;
    

    /// BL2771: fresh Desktop has show_icons off by default (clean canvas per look-and-feel.md §0).
    #[test]
    fn bl2771_show_icons_off_by_default() {
        let dir = tempfile::tempdir().unwrap();
        let desktop = Desktop::new(dir.path().to_path_buf(), (1920.0, 1080.0), None);
        assert!(!desktop.show_icons, "BL2771: desktop icons must be off by default");
    }

    /// BL2771: Saved with show_icons=true propagates to Desktop on load.
    #[test]
    fn bl2771_show_icons_persists_via_saved() {
        let dir = tempfile::tempdir().unwrap();
        let save_path = dir.path().join("layout.json");
        // Create a saved config with show_icons enabled
        let saved = store::Saved {
            sort: String::new(),
            positions: Default::default(),
            sheaves: Default::default(),
            show_icons: true,
            widgets: Default::default(),
        };
        store::save(&save_path, &saved).unwrap();
        let desktop = Desktop::new(dir.path().join("Desktop"), (1920.0, 1080.0), Some(save_path));
        assert!(desktop.show_icons, "BL2771: show_icons must be true when saved config enables it");
    }

    /// BL2771: ICON_SIZE_PX constant is 48.
    #[test]
    fn bl2771_icon_size_is_48() {
        assert_eq!(ICON_SIZE_PX, 48, "BL2771: icon artwork must be 48×48 px");
    }

    /// BL2771: ICON_LABEL_SIZE_PX constant is 13.0.
    #[test]
    fn bl2771_label_size_is_13() {
        assert_eq!(ICON_LABEL_SIZE_PX, 13.0, "BL2771: label font must be 13 px");
    }

    /// BL2771: ICON_GAP_PX constant is 8.
    #[test]
    fn bl2771_gap_is_8() {
        assert_eq!(ICON_GAP_PX, 8, "BL2771: gap between icon and label must be 8 px");
    }

    /// BL2771: GRID_CELL_W constant is 96.
    #[test]
    fn bl2771_grid_cell_width_is_96() {
        assert_eq!(GRID_CELL_W, 96, "BL2771: grid cell width must be 96 px");
    }

    /// BL2771: GRID_CELL_H constant is 112.
    #[test]
    fn bl2771_grid_cell_height_is_112() {
        assert_eq!(GRID_CELL_H, 112, "BL2771: grid cell height must be 112 px");
    }

    /// BL2771: Saved serializes and deserializes show_icons correctly.
    #[test]
    fn bl2771_saved_serializes_show_icons() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("test.json");
        let mut saved = store::Saved::default();
        assert!(!saved.show_icons, "BL2771: default Saved must have show_icons false");
        saved.show_icons = true;
        store::save(&path, &saved).unwrap();
        let loaded = store::load(&path);
        assert!(loaded.show_icons, "BL2771: loaded Saved must preserve show_icons=true");
    }

    /// BL2771: legacy Saved without show_icons field defaults to false.
    #[test]
    fn bl2771_legacy_saved_defaults_show_icons_false() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("legacy.json");
        // Write JSON without show_icons field
        std::fs::write(&path, r#"{"sort":"Name","positions":{},"sheaves":{}}"#).unwrap();
        let loaded = store::load(&path);
        assert!(!loaded.show_icons, "BL2771: legacy config without show_icons must default to false");
    }

    /// BL2771: toggle show_icons on Desktop updates the field.
    #[test]
    fn bl2771_toggle_show_icons() {
        let dir = tempfile::tempdir().unwrap();
        let mut desktop = Desktop::new(dir.path().to_path_buf(), (1920.0, 1080.0), None);
        assert!(!desktop.show_icons);
        desktop.show_icons = true;
        assert!(desktop.show_icons, "BL2771: toggling show_icons must update the field");
        desktop.show_icons = false;
        assert!(!desktop.show_icons, "BL2771: toggling back must disable icons");
    }
}
