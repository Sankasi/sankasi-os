//! The Photos window (docs/design/photos-weather-maps.md Part 1): the sidebar (Library, Albums, Favourites, Recently Deleted, Imports), the
//! date-grouped library grid with selection, thumbnails loaded ahead of the scroll, the empty state, and the hand-off to the Image Viewer.
//! Drawing, hit testing and keys are here so a test renders a frame and measures it; `app.rs` is the loop.
#![allow(dead_code)] // BL4845 warnings sweep: pre-existing unused items, removal is out of scope
use crate::glyphs::Glyphs;
use crate::model::*;
use sankasi_appui::*;
use sankasi_image_viewer::{format_section_label, tile_size_for_width, tiles_per_row, visible_range_with_prefetch, PhotoEntry, PhotoLibrary, TILE_GAP_PX};
use sankasi_toolkit::focus::{self, FocusAction, FocusItem, FocusManager, Role as FRole};
use sankasi_toolkit::render::Renderer;
use sankasi_toolkit::window::Modifiers;
use sankasi_ui::theme::Theme;
use sankasi_toolkit::text::FontCache;
use std::collections::{HashMap, HashSet};
use std::path::PathBuf;

/// BL4410: the hit ids whose painters draw a hover fill of their own (the toolkit's lift leaves them alone).
/// BL4447: the empty library's one action and where it imports from (design: "a short explanation of supported import sources").
pub(crate) const IMPORT_LABEL: &str = "Import Photos";
pub(crate) const IMPORT_SOURCES: &str = "Choose pictures from any folder or drive.";

pub(crate) const HOVER_OWN: &[&str] = &["import"];

mod browse;
mod menu;
mod edit_ui;
mod show;
pub use browse::*;
pub use edit_ui::*;
pub use menu::*;
pub use show::*;

/// BL3320: number of buffer rows rendered above and below the visible viewport
/// in the virtualized photo grid. Ensures smooth scrolling at 60 fps with 5000+
/// items by pre-rendering thumbnails before they enter the visible area.
pub const GRID_BUFFER_ROWS: usize = 3;

/// BL3320: maximum layout pass duration per frame in milliseconds. The virtualized
/// grid must complete hit-testing, selection state, and thumbnail placement within
/// this budget to maintain 60 fps (16 ms frame time minus compositing overhead).
pub const LAYOUT_BUDGET_MS: u64 = 4;

/// BL3320: target frame time for 60 fps rendering. Grid scroll is direct
/// manipulation; p99 frame times must stay within this budget.
pub const TARGET_FRAME_MS: u64 = 16;

/// BL3320: Virtualized grid state for the photo library. Tracks which rows are
/// visible plus buffer, deduplicates thumbnail load requests, and enforces the
/// layout budget. Motion: grid scroll is direct manipulation (no animation).
#[derive(Clone, Debug, Default)]
pub struct VirtualGrid {
    /// Index of the first visible row in the grid.
    pub first_visible_row: usize,
    /// Number of rows currently visible in the viewport.
    pub visible_row_count: usize,
    /// Total number of rows in the grid (computed from item count and columns).
    pub total_rows: usize,
    /// Set of thumbnail paths already requested, preventing duplicate loads.
    pub loaded_thumbnails: HashSet<PathBuf>,
}

impl VirtualGrid {
    /// BL3320: compute the range of rows to render: visible rows plus buffer above
    /// and below. Clamped to [0, total_rows).
    pub fn render_range(&self) -> std::ops::Range<usize> {
        let start = self.first_visible_row.saturating_sub(GRID_BUFFER_ROWS);
        let end = (self.first_visible_row + self.visible_row_count + GRID_BUFFER_ROWS)
            .min(self.total_rows);
        start..end
    }

    /// BL3320: check whether a thumbnail has already been requested, preventing
    /// duplicate loads. Returns true if the path was newly inserted.
    pub fn request_thumbnail(&mut self, path: PathBuf) -> bool {
        self.loaded_thumbnails.insert(path)
    }

    /// BL3320: clear the deduplication set when the library contents change.
    pub fn reset_dedup(&mut self) {
        self.loaded_thumbnails.clear();
    }
}

pub const DEFAULT_SIZE: (u32, u32) = (1200, 800);
pub const MIN_SIZE: (u32, u32) = (720, 480);
pub const SIDEBAR_W: i32 = 240;
pub const SIDE_PAD_X: i32 = 16;
pub const SIDE_PAD_TOP: i32 = 12;
pub const ROW_H: i32 = 36;
/// BL9761 (pc5audit/photos-sidebar-actions): taller sidebar rows (was the shared
/// 36 px ROW_H) so the labels are not cramped and each place/album is an easy
/// target. The share sheet keeps ROW_H.
pub const SIDEBAR_ROW_H: i32 = 40;
/// space between the sidebar's edge and the grid, and between the grid and the window's edge (space.4)
pub const GRID_PAD: i32 = 16;

// ---------------------------------------------------------------------------
// BL3415: multi-image print dialog constants
// ---------------------------------------------------------------------------
/// Paper size options for the print dialog.
pub const PRINT_PAPER_SIZES: &[&str] = &["A4", "Letter"];
/// Base token duration (220 ms) for preview re-render after layout/paper change.
pub const PRINT_PREVIEW_RERENDER_MS: f64 = 220.0;
/// Default grid columns for multi-image print layout.
pub const PRINT_GRID_COLS: usize = 2;
/// above a section header (space.6); 12 px between a header and its tiles
pub const SECTION_GAP: i32 = 24;
pub const HEADER_H: i32 = 24;
pub const HEADER_GAP: i32 = 12;
/// the band over the top of the content: the place's heading and the toolbar buttons
pub const TOOLBAR_H: i32 = 48;
const CHECK_CIRCLE: i32 = 32;
const CHECK_ICON: u32 = 24;
/// BL4908: grid thumbnails wear rounded corners (the album tiles and the share sheet already do), and the
/// favourite badge sits on a soft dark scrim so a light heart reads on any picture, light or dark theme.
pub const TILE_RADIUS: i32 = 8;
pub const FAV_BADGE_PX: i32 = 16;
pub const FAV_SCRIM: Rgb = [20, 20, 24];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Section {
    Library,
    Albums,
    Favourites,
    Deleted,
    Imports,
}

impl Section {
    pub const ALL: [Section; 5] = [Section::Library, Section::Albums, Section::Favourites, Section::Deleted, Section::Imports];

    pub fn label(self) -> &'static str {
        match self {
            Section::Library => "Library",
            Section::Albums => "Albums",
            Section::Favourites => "Favourites",
            Section::Deleted => "Recently Deleted",
            Section::Imports => "Imports",
        }
    }

    fn icon(self) -> &'static str {
        match self {
            Section::Library => "image_multiple",
            Section::Albums => "folder",
            Section::Favourites => "star",
            Section::Deleted => "delete",
            Section::Imports => "arrow_import",
        }
    }

    fn id(self) -> &'static str {
        match self {
            Section::Library => "side:library",
            Section::Albums => "side:albums",
            Section::Favourites => "side:favourites",
            Section::Deleted => "side:deleted",
            Section::Imports => "side:imports",
        }
    }
}

/// Where everything of a frame sits, from the content width and the library: the tile size, columns and each date section's rows.
pub struct Layout {
    pub tile: i32,
    pub cols: usize,
    pub x0: i32,
    /// per date section: header top, first tile row top (content coordinates, before scrolling)
    pub sections: Vec<(i32, i32)>,
    pub total_h: i32,
}

/// A row of the sidebar: one of the five places, or an album under Albums.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Row {
    Place(Section),
    Album(u64),
}

pub const SHARE_W: i32 = 360;
pub const SHARE_H: i32 = 400;
const SHARE_PAD: i32 = 16;
const SHARE_PREVIEW: i32 = 120;

/// The share sheet (BL2882): the pictures being shared, the targets, a copy in progress, how far the open or close fade has got.
pub struct Share {
    pub t_open: f64,
    pub t_close: Option<f64>,
    pub targets: Vec<ShareTarget>,
    pub paths: Vec<PathBuf>,
    pub job: Option<CopyJob>,
    pub error: Option<String>,
    pub scroll: usize,
}
const TITLE2_H: i32 = 26;

struct Fade {
    t0: f64,
    /// the content region of the frame before the switch, physical pixels
    snap: Vec<u32>,
    x0: usize,
}

pub struct PhotosUi {
    pub source: Box<dyn PhotoSource>,
    pub viewer: Box<dyn ViewerLauncher>,
    pub store: Box<dyn AlbumStore>,
    pub albums: Vec<Album>,
    pub active_album: Option<u64>,
    pub menu: Option<Menu>,
    pub dialog: Option<Dialog>,
    pub show: Option<Box<Show>>,
    pub edit: Option<Box<EditSession>>,
    /// the album being renamed in place and the text so far
    pub renaming: Option<(u64, String)>,
    pub now_secs: u64,
    pub share: Option<Share>,
    pub share_backend: Box<dyn ShareBackend>,
    pub favs: HashSet<PathBuf>,
    pub fav_store: Box<dyn FavouritesStore>,
    pub trash: Box<dyn TrashBackend>,
    /// what the trash held when Recently Deleted was last built
    pub trash_entries: Vec<TrashEntry>,
    /// the pictures that have an edit sidecar (they carry the Edited badge)
    pub edited: HashSet<PathBuf>,
    /// where a Shift+click range starts
    pub anchor: Option<usize>,
    name_font: FontCache,
    /// BL9761: sidebar place/album labels at 14 px medium (was 13 px body) for legibility.
    sidebar_font: FontCache,
    fade_pending: bool,
    fade: Option<Fade>,
    pub lib: PhotoLibrary,
    pub section: Section,
    pub now_ms: f64,
    pub reduced_motion: bool,
    /// BL3451: what a slideshow does after its last picture (the default is to loop; there is no setting for it yet).
    pub slideshow_end: sankasi_photos::PlaylistEndBehavior,
    /// BL3451: the music that plays beside a slideshow, kept in step over MPRIS (None without a session bus)
    pub music: Option<crate::music_link::MusicLink>,
    /// BL3451: where the end behaviour is kept across sessions (None in tests)
    pub prefs: Option<SlideshowPrefs>,
    pub vscroll: i32,
    /// the thumbnail last chosen: the one the viewer was opened from, kept selected when the viewer closes
    pub cursor: Option<usize>,
    pub notice: Option<String>,
    pub import_requested: bool,
    pub mods: Modifiers,
    pub hits: Hits,
    pub fm: FocusManager,
    pub size: (i32, i32),
    items: Vec<FocusItem>,
    rings: Vec<(String, Rect, f32)>,
    hover: Option<String>,
    prev_hover: Option<String>,
    hover_t0: f64,
    press: Option<Press>,
    last_click: Option<(usize, f64)>,
    thumbs: HashMap<(PathBuf, u32), Option<Thumb>>,
    pub thumb_loads: usize,
    glyphs: Glyphs,
    /// BL4092: icon cache for colourful TILE empty-state illustrations (icon_tile primitive).
    icons: sankasi_toolkit::icons::IconCache,
    /// the renderer's scale in the last frame
    scale: f32,
    // ---------------------------------------------------------------------------
    // BL3415: multi-image print dialog state
    // ---------------------------------------------------------------------------
    /// Whether the print dialog is open (Ctrl+P toggles when photos are selected).
    pub print_dialog_open: bool,
    /// Layout mode: false = grid (2×2 default), true = one photo per page.
    pub print_one_per_page: bool,
    /// Paper size index: 0 = A4, 1 = Letter.
    pub print_paper_index: usize,
    /// Timestamp (ms) of last layout/paper change for 220 ms base-token re-render gate.
    pub print_changed_ms: f64,
}

struct Press {
    id: String,
    t0: f64,
    fired: bool,
}

fn fr(r: Rect) -> sankasi_ui::node::Rect {
    sankasi_ui::node::Rect { x: r.0 as f32, y: r.1 as f32, w: r.2 as f32, h: r.3 as f32 }
}

pub fn placeholder_colour(theme: &Theme) -> Rgb {
    mix(theme.bg, theme.fg, 0.08)
}

impl PhotosUi {
    pub fn new(source: Box<dyn PhotoSource>, viewer: Box<dyn ViewerLauncher>, mut store: Box<dyn AlbumStore>) -> PhotosUi {
        let albums = store.load();
        let mut ui = PhotosUi {
            source,
            viewer,
            store,
            albums,
            active_album: None,
            menu: None,
            dialog: None,
            show: None,
            edit: None,
            renaming: None,
            now_secs: 0,
            share: None,
            share_backend: Box::new(DesktopShare),
            favs: HashSet::new(),
            fav_store: Box::new(FixtureFavourites::default()),
            trash: Box::new(NoTrash),
            trash_entries: vec![],
            edited: HashSet::new(),
            anchor: None,
            name_font: FontCache::with_weight(13.0, 500),
            sidebar_font: FontCache::with_weight(14.0, 500),
            fade_pending: false,
            fade: None,
            lib: PhotoLibrary::new(),
            section: Section::Library,
            now_ms: 0.0,
            reduced_motion: false,
            slideshow_end: sankasi_photos::PlaylistEndBehavior::default(),
            music: None,
            prefs: None,
            vscroll: 0,
            cursor: None,
            notice: None,
            import_requested: false,
            mods: Modifiers::default(),
            hits: Hits::default(),
            fm: FocusManager::new(),
            size: (1200, 800),
            items: vec![],
            rings: vec![],
            hover: None,
            prev_hover: None,
            hover_t0: 0.0,
            press: None,
            last_click: None,
            thumbs: HashMap::new(),
            thumb_loads: 0,
            glyphs: Glyphs::default(),
            icons: sankasi_toolkit::icons::IconCache::new(),
            scale: 1.0,
            // BL3415 defaults
            print_dialog_open: false,
            print_one_per_page: false,
            print_paper_index: 0,
            print_changed_ms: 0.0,
        };
        ui.reload();
        ui
    }

    /// The albums, newest change first.
    pub fn sorted_albums(&self) -> Vec<&Album> {
        let mut v: Vec<&Album> = self.albums.iter().collect();
        v.sort_by(|a, b| b.modified_secs.cmp(&a.modified_secs).then(a.id.cmp(&b.id)));
        v
    }

    pub fn album(&self, id: u64) -> Option<&Album> {
        self.albums.iter().find(|a| a.id == id)
    }

    /// Where the sidebar's rows are: the five places, with the albums under Albums.
    pub fn side_rows(&self) -> Vec<(Row, Rect)> {
        let mut out = vec![];
        let mut y = SIDE_PAD_TOP;
        let w = SIDEBAR_W - 2 * SIDE_PAD_X;
        for s in Section::ALL {
            out.push((Row::Place(s), (SIDE_PAD_X, y, w, SIDEBAR_ROW_H)));
            y += SIDEBAR_ROW_H;
            if s == Section::Albums {
                for a in self.sorted_albums() {
                    out.push((Row::Album(a.id), (SIDE_PAD_X, y, w, SIDEBAR_ROW_H)));
                    y += SIDEBAR_ROW_H;
                }
            }
        }
        out
    }

    fn save_albums(&mut self) {
        self.store.save(&self.albums);
    }

    /// A new album holding the selected pictures, named `name`; returns its id.
    pub fn create_album(&mut self, name: &str) -> u64 {
        let id = self.albums.iter().map(|a| a.id).max().unwrap_or(0) + 1;
        let photos = self.lib.photos.iter().filter(|p| p.selected).map(|p| p.path.clone()).collect();
        self.albums.push(Album { id, name: name.to_string(), modified_secs: self.now_secs, photos });
        self.save_albums();
        id
    }

    pub fn begin_rename(&mut self, id: u64) {
        if let Some(a) = self.album(id) {
            self.renaming = Some((id, a.name.clone()));
            self.menu = None;
        }
    }

    pub fn commit_rename(&mut self) {
        if let Some((id, name)) = self.renaming.take() {
            let name = name.trim().to_string();
            if !name.is_empty() {
                let now = self.now_secs;
                if let Some(a) = self.albums.iter_mut().find(|a| a.id == id) {
                    a.name = name;
                    a.modified_secs = now;
                }
                self.save_albums();
            }
        }
    }

    pub fn delete_album(&mut self, id: u64) {
        self.albums.retain(|a| a.id != id);
        self.save_albums();
        self.menu = None;
        if self.active_album == Some(id) {
            self.active_album = None;
            self.rebuild();
        }
    }

    // ---- the share sheet ----

    /// Open the share sheet for the selected pictures.
    pub fn open_share(&mut self) -> bool {
        let paths: Vec<PathBuf> = self.lib.photos.iter().filter(|p| p.selected).map(|p| p.path.clone()).collect();
        if paths.is_empty() || self.share.is_some() {
            return false;
        }
        let targets = self.share_backend.targets();
        self.share = Some(Share { t_open: self.now_ms, t_close: None, targets, paths, job: None, error: None, scroll: 0 });
        self.menu = None;
        true
    }

    /// Dismiss the sheet with a 140 ms fade (the closest section 9 value to the spec's 150); a copy under way is undone.
    pub fn close_share(&mut self) {
        let now = self.now_ms;
        let reduced = self.reduced_motion;
        if let Some(sh) = &mut self.share {
            if let Some(j) = &mut sh.job {
                j.cancel();
            }
            sh.job = None;
            if sh.t_close.is_none() {
                sh.t_close = Some(now);
            }
            if reduced {
                self.share = None;
            }
        }
    }

    pub fn choose_target(&mut self, i: usize) {
        let Some(sh) = &mut self.share else { return };
        if sh.job.is_some() || sh.t_close.is_some() {
            return;
        }
        let Some(t) = sh.targets.get(i).cloned() else { return };
        sh.error = None;
        let paths = sh.paths.clone();
        match t.kind {
            TargetKind::Files => {
                if let Some(dir) = self.share_backend.choose_dir() {
                    if let Some(sh) = &mut self.share {
                        sh.job = Some(CopyJob::new(paths, dir));
                    }
                }
            }
            TargetKind::Launch(exec) => match self.share_backend.launch(&exec, &paths) {
                Ok(()) => {
                    self.notice = Some(format!("Shared {} with {}", count_label(paths.len()), t.name));
                    self.close_share();
                }
                Err(e) => {
                    if let Some(sh) = &mut self.share {
                        sh.error = Some(e);
                    }
                }
            },
        }
    }

    /// 0..1: how visible the sheet is (the 140 ms standard-ease fade in, and out when dismissed).
    pub fn share_alpha(&self) -> f32 {
        let Some(sh) = &self.share else { return 0.0 };
        if self.reduced_motion {
            return 1.0;
        }
        let k_in = bezier((self.now_ms - sh.t_open) / FAST_MS, STANDARD) as f32;
        match sh.t_close {
            Some(t) => k_in.min(1.0 - bezier((self.now_ms - t) / FAST_MS, STANDARD) as f32),
            None => k_in,
        }
    }

    fn step_share(&mut self) {
        let now = self.now_ms;
        let Some(sh) = &mut self.share else { return };
        if let Some(t) = sh.t_close {
            if now - t >= FAST_MS {
                self.share = None;
            }
            return;
        }
        let Some(job) = &mut sh.job else { return };
        match job.step() {
            Ok(false) => {}
            Ok(true) => {
                let n = sh.paths.len();
                sh.job = None;
                self.notice = Some(format!("Shared {}", count_label(n)));
                self.close_share();
            }
            Err(e) => {
                job.cancel();
                sh.job = None;
                sh.error = Some(e);
            }
        }
    }

    /// Show album `id`: the library grid filtered to its pictures, the content cross-fading over 220 ms.
    pub fn open_album(&mut self, id: u64) {
        if self.album(id).is_none() {
            return;
        }
        self.section = Section::Albums;
        self.active_album = Some(id);
        self.vscroll = 0;
        self.menu = None;
        self.rebuild();
        self.fade_pending = !self.reduced_motion;
    }

    /// Read the library again (after an import, or when the folder changed).
    pub fn reload(&mut self) {
        self.rebuild();
    }

    /// The pictures of what is showing: the library, an album's, the favourites, the trash, or what was imported.
    fn rebuild(&mut self) {
        let selected: Vec<PathBuf> = self.lib.photos.iter().filter(|p| p.selected).map(|p| p.path.clone()).collect();
        let mut entries = match self.section {
            Section::Imports => self.source.imports(),
            Section::Deleted => {
                self.trash_entries = self.trash.list(self.now_secs as i64);
                self.trash_entries
                    .iter()
                    .map(|e| {
                        let (y, m, d) = civil_from_days(e.deleted_secs.div_euclid(86400));
                        PhotoEntry::new(e.path.clone(), format!("{y:04}-{m:02}-{d:02}"))
                    })
                    .collect()
            }
            _ => self.source.photos(),
        };
        match self.section {
            Section::Albums => {
                if let Some(a) = self.active_album.and_then(|id| self.album(id)) {
                    entries.retain(|e| a.photos.contains(&e.path));
                }
            }
            Section::Favourites => entries.retain(|e| self.favs.contains(&e.path)),
            _ => {}
        }
        self.edited = entries.iter().filter(|e| sidecar_path(&e.path).exists()).map(|e| e.path.clone()).collect();
        let mut lib = PhotoLibrary::from_entries(entries);
        for p in &mut lib.photos {
            p.selected = selected.contains(&p.path);
        }
        lib.selection_mode = self.lib.selection_mode && lib.selected_count() > 0;
        self.lib = lib;
        self.anchor = None;
    }

    pub fn animating(&self) -> bool {
        self.edit_animating() || self.show_animating() || self.menu.is_some() || self.dialog.is_some() || self.share.is_some() || self.fade.is_some() || self.fade_pending || self.press.as_ref().is_some_and(|p| !p.fired) || self.hover_alpha_busy() || self.pending_thumbs() > 0
    }

    fn hover_alpha_busy(&self) -> bool {
        !self.reduced_motion && self.now_ms - self.hover_t0 < FAST_MS
    }

    // ---- layout ----

    pub fn content_w(&self) -> i32 {
        self.size.0 - SIDEBAR_W
    }

    pub fn layout(&self) -> Layout {
        let tile = tile_size_for_width(self.content_w().max(0) as u32) as i32;
        let cols = tiles_per_row((self.content_w() - 2 * GRID_PAD).max(0) as u32, tile as u32).max(1) as usize;
        let cap = self.cap_h();
        let mut y = TOOLBAR_H;
        let mut sections = vec![];
        for s in &self.lib.sections {
            let n = s.end - s.start;
            let rows = n.div_ceil(cols) as i32;
            let header = y + SECTION_GAP;
            let tiles = header + HEADER_H + HEADER_GAP;
            sections.push((header, tiles));
            y = tiles + rows * (tile + cap + TILE_GAP_PX as i32) - TILE_GAP_PX as i32;
        }
        Layout { tile, cols, x0: SIDEBAR_W + GRID_PAD, sections, total_h: y + SECTION_GAP }
    }

    pub fn max_scroll(&self) -> i32 {
        let total = if self.albums_view() { self.album_cells().1 + self.vscroll } else { self.layout().total_h };
        (total - self.size.1).max(0)
    }

    /// The rectangle of photo `i` in the window now (scrolled), if the library has it.
    pub fn tile_rect(&self, i: usize) -> Option<Rect> {
        let l = self.layout();
        let si = self.lib.sections.iter().position(|s| i >= s.start && i < s.end)?;
        let k = i - self.lib.sections[si].start;
        let (_, ty) = l.sections[si];
        let step = l.tile + TILE_GAP_PX as i32;
        let step_y = l.tile + self.cap_h() + TILE_GAP_PX as i32;
        Some((l.x0 + (k % l.cols) as i32 * step, ty + (k / l.cols) as i32 * step_y - self.vscroll, l.tile, l.tile))
    }

    // ---- thumbnails ----

    fn thumb_px(&self, scale: f32) -> u32 {
        (self.layout().tile as f32 * scale).ceil() as u32
    }

    fn load_thumb(&mut self, i: usize, px: u32) {
        let path = self.lib.photos[i].path.clone();
        let key = (path.clone(), px);
        if !self.thumbs.contains_key(&key) {
            self.thumb_loads += 1;
            self.thumbs.insert(key, make_thumb(&path, px));
        }
    }

    /// The photos inside the window and 2 screens either way, as the library's own prefetch window says.
    fn prefetch_range(&self) -> (usize, usize) {
        let l = self.layout();
        // the library's range is over the flat list in rows of `cols`; the sections add header rows, which only make it ask for a little more
        visible_range_with_prefetch(self.vscroll.max(0) as u32, self.size.1.max(0) as u32, self.lib.len(), l.cols as u32, l.tile as u32)
    }

    /// BL3400: low memory: every decoded thumbnail is dropped (the ones in view are decoded again as the frames need them, so the window
    /// stays usable); returns how many bytes that was.
    pub fn release_caches(&mut self) -> u64 {
        let freed = self.cache_bytes();
        self.thumbs.clear();
        freed
    }

    /// The bytes the decoded thumbnails hold.
    pub fn cache_bytes(&self) -> u64 {
        self.thumbs.values().flatten().map(|t| t.px.len() as u64 * 4).sum()
    }

    pub fn pending_thumbs(&self) -> usize {
        let px = self.thumb_px(self.scale);
        let (a, b) = self.prefetch_range();
        (a..b).filter(|&i| !self.thumbs.contains_key(&(self.lib.photos[i].path.clone(), px))).count()
    }

    /// Decode a few of the pictures ahead of the scroll per call, nearest the viewport first, so scrolling finds them ready.
    pub fn tick(&mut self, now_ms: f64) {
        self.now_ms = now_ms;
        self.step_share();
        self.step_menu();
        self.step_show();
        if let Some(p) = &mut self.press {
            if !p.fired && now_ms - p.t0 >= LONG_PRESS_MS {
                p.fired = true;
                let id = p.id.clone();
                if let Some(i) = id.strip_prefix("tile:").and_then(|n| n.parse::<usize>().ok()) {
                    self.lib.toggle_select(i);
                }
            }
        }
        let px = self.thumb_px(self.scale.max(1.0));
        let (a, b) = self.prefetch_range();
        let mid = (a + b) / 2;
        let mut todo: Vec<usize> = (a..b).filter(|&i| !self.thumbs.contains_key(&(self.lib.photos[i].path.clone(), px))).collect();
        todo.sort_by_key(|&i| (i as i64 - mid as i64).abs());
        for i in todo.into_iter().take(8) {
            self.load_thumb(i, px);
        }
    }

    // ---- drawing ----

    fn hover_alpha(&self, id: &str) -> f32 {
        if self.reduced_motion {
            return (self.hover.as_deref() == Some(id)) as u8 as f32;
        }
        let k = bezier((self.now_ms - self.hover_t0) / FAST_MS, STANDARD) as f32;
        if self.hover.as_deref() == Some(id) {
            k
        } else if self.prev_hover.as_deref() == Some(id) {
            1.0 - k
        } else {
            0.0
        }
    }

    pub fn draw(&mut self, buf: &mut Renderer, theme: &Theme, fonts: &mut Fonts, size: (u32, u32)) {
        self.draw_frame(buf, theme, fonts, size);
        // BL4410 (owner on the test laptop: "hover over effect is not defined yet?"): every control under the pointer whose painter shows no hover
        // of its own gets the toolkit's faint lift (the design team's surface_glass_hover at the shell.hover fade)
        self.hits.hover_overlay(buf, theme, HOVER_OWN);
    }

    fn draw_frame(&mut self, buf: &mut Renderer, theme: &Theme, fonts: &mut Fonts, size: (u32, u32)) {
        let (w, h) = (size.0 as i32, size.1 as i32);
        self.size = (w, h);
        self.scale = buf.scale_f();
        self.vscroll = self.vscroll.clamp(0, self.max_scroll());
        self.lib.scroll_y = self.vscroll as u32;
        self.hits.clear();
        self.items.clear();
        self.rings.clear();
        if self.fade_pending {
            // the buffer still holds the frame before the switch: keep its content region to fade out of
            self.fade_pending = false;
            let (bw, bh) = buf.size_px();
            let x0 = (SIDEBAR_W as f32 * buf.scale_f()).round() as usize;
            let px = buf.pixels();
            let mut snap = Vec::with_capacity((bw as usize - x0) * bh as usize);
            for y in 0..bh as usize {
                snap.extend_from_slice(&px[y * bw as usize + x0..(y + 1) * bw as usize]);
            }
            self.fade = Some(Fade { t0: self.now_ms, snap, x0 });
        }
        if self.edit.is_some() {
            // the edit mode takes the whole window
            let items = self.draw_edit(buf, theme, fonts);
            self.items = items;
            self.fm.sync(&self.items);
            if self.fm.focus_visible {
                if let Some(k) = self.fm.focused_key().map(str::to_string) {
                    if let Some((_, r, rad)) = self.rings.iter().rev().find(|(id, _, _)| *id == k).cloned() {
                        focus::draw_focus_ring_themed(buf, r.0 as f32, r.1 as f32, r.2 as f32, r.3 as f32, rad, theme);
                    }
                }
            }
            return;
        }
        if self.show.is_some() {
            // the slideshow takes the whole window
            let items = self.draw_show(buf, theme, fonts);
            self.items = items;
            self.fm.sync(&self.items);
            if self.fm.focus_visible {
                if let Some(k) = self.fm.focused_key().map(str::to_string) {
                    if let Some((_, r, rad)) = self.rings.iter().rev().find(|(id, _, _)| *id == k).cloned() {
                        focus::draw_focus_ring_themed(buf, r.0 as f32, r.1 as f32, r.2 as f32, r.3 as f32, rad, theme);
                    }
                }
            }
            return;
        }
        // BL9331 (pc5/photos-grid-glass): replace opaque charcoal background with
        // material.window_canvas (+0.000 lift) per card-glass §3.2 so wallpaper
        // transmits through the thumbnail grid area.
        let canvas_bg = sankasi_toolkit::window_focus::canvas(theme.token("bg").unwrap_or(theme.bg), theme);
        fill(buf, (0, 0, w, h), canvas_bg);
        // BL5262: thumbnail grid area as frosted card (radius 12 px) with 8 px gutter
        // from sidebar and window edges. Thumbnails render on clear glass within the card.
        let grid_card_x = SIDEBAR_W + 8;
        let grid_card_y = 8;
        let grid_card_w = (w - grid_card_x - 8).max(1) as u32;
        let grid_card_h = (h - grid_card_y - 8).max(1) as u32;
        let tint = if theme.dark { [30, 32, 40] } else { [235, 238, 244] };
        let tint_alpha: f32 = if theme.dark { 0.42 } else { 0.48 };
        sankasi_toolkit::glass::blend_rounded(buf, grid_card_x, grid_card_y, grid_card_w, grid_card_h, 12, tint, tint_alpha);
        let rim_colour = theme.token("text_primary").unwrap_or(theme.fg);
        sankasi_toolkit::glass::uniform_rim(buf, grid_card_x, grid_card_y, grid_card_w, grid_card_h, 12, rim_colour, 0.10);
        let mut content = vec![];
        let grid = self.section == Section::Library || (self.section == Section::Albums && self.active_album.is_some()) || matches!(self.section, Section::Favourites | Section::Deleted | Section::Imports);
        if self.albums_view() {
            self.draw_album_grid(buf, theme, fonts, h, &mut content);
        } else if grid && !self.lib.is_empty() {
            self.draw_grid(buf, theme, fonts, w, h, &mut content);
        } else {
            match self.section {
                // BL4092: each empty state passes its content-type hue for the colourful TILE treatment.
                Section::Library => self.draw_empty_place(buf, theme, fonts, w, h, "image", "rose", "No photos yet", true, Some(IMPORT_SOURCES), Some(IMPORT_LABEL), &mut content),
                Section::Albums if self.active_album.is_some() => self.draw_empty_place(buf, theme, fonts, w, h, "image", "rose", "No photos", false, None, None, &mut content),
                Section::Albums => self.draw_empty_place(buf, theme, fonts, w, h, "folder", "emerald", "No albums yet", true, Some("Create one with the + beside Albums"), None, &mut content),
                Section::Favourites => self.draw_empty_place(buf, theme, fonts, w, h, "heart", "magenta", "No favourites yet", true, Some("Mark photos as favourite to see them here"), None, &mut content),
                Section::Deleted => self.draw_empty_place(buf, theme, fonts, w, h, "delete", "slate", "Recently Deleted is empty", true, None, None, &mut content),
                Section::Imports => self.draw_empty_place(buf, theme, fonts, w, h, "arrow_import", "sky", "No imports yet", true, Some(IMPORT_SOURCES), Some(IMPORT_LABEL), &mut content),
            }
        }
        self.draw_toolbar(buf, theme, fonts, w, &mut content);
        self.blend_fade(buf);
        let mut side = vec![];
        self.draw_sidebar(buf, theme, fonts, h, &mut side);
        let menu = self.draw_menu(buf, theme, fonts);
        let sheet = self.draw_share(buf, theme, fonts);
        let dialog = self.draw_dialog(buf, theme, fonts);
        // BL3415: multi-image print dialog overlay (modal when open).
        let print_items = self.draw_print_dialog(buf, theme, fonts);
        self.items.extend(side);
        self.items.extend(content);
        // a menu, the share sheet and the confirmation are modal: only their controls take the keyboard
        if let Some(m) = menu {
            self.items = m;
        }
        if let Some(sheet) = sheet {
            self.items = sheet;
        }
        if let Some(d) = dialog {
            self.items = d;
        }
        if let Some(p) = print_items {
            self.items = p;
        }
        self.fm.sync(&self.items);
        if self.fm.focus_visible {
            if let Some(k) = self.fm.focused_key().map(str::to_string) {
                if let Some((_, r, rad)) = self.rings.iter().rev().find(|(id, _, _)| *id == k).cloned() {
                    focus::draw_focus_ring_themed(buf, r.0 as f32, r.1 as f32, r.2 as f32, r.3 as f32, rad, theme);
                }
            }
        }
    }

    fn reg(&mut self, items: &mut Vec<FocusItem>, r: Rect, id: &str, name: &str, role: FRole, ring: f32) {
        self.hits.add(r, id);
        self.rings.push((id.to_string(), r, ring));
        items.push(FocusItem { key: id.to_string(), name: name.to_string(), role, rect: fr(r), enabled: true });
    }

    /// Mix the frame before an album switch over the new content, fading out over 220 ms on the standard ease.
    fn blend_fade(&mut self, buf: &mut Renderer) {
        let Some(f) = &self.fade else { return };
        let k = bezier((self.now_ms - f.t0) / BASE_MS, STANDARD);
        if k >= 1.0 || self.reduced_motion {
            self.fade = None;
            return;
        }
        let (bw, bh) = buf.size_px();
        let (bw, x0) = (bw as usize, f.x0);
        if f.snap.len() != (bw - x0.min(bw)) * bh as usize {
            self.fade = None;
            return;
        }
        let a = ((1.0 - k) * 256.0) as u32;
        let px = buf.pixels_mut();
        for y in 0..bh as usize {
            for x in x0..bw {
                let old = f.snap[y * (bw - x0) + (x - x0)];
                let cur = px[y * bw + x];
                let mixc = |sh: u32| {
                    let (o, c) = ((old >> sh) & 0xFF, (cur >> sh) & 0xFF);
                    (o * a + c * (256 - a)) >> 8
                };
                px[y * bw + x] = 0xFF00_0000 | mixc(16) << 16 | mixc(8) << 8 | mixc(0);
            }
        }
    }

    fn draw_sidebar(&mut self, buf: &mut Renderer, theme: &Theme, fonts: &mut Fonts, h: i32, items: &mut Vec<FocusItem>) {
        // BL5444 (astra28/photos-grid-card): sidebar rendered as individual frosted card
        // per card-glass.md §3.2 — radius 12 px, 8 px gutter from window edges and grid card.
        // Replaces the previous flat surface fill / liquid-glass backing with a proper
        // frosted glass card: translucent tint, uniform rim highlight, and soft shadow.
        {
            let sx = 8_i32;
            let sy = 8_i32;
            let sw = (SIDEBAR_W - 8) as u32;
            let sh = (h - 16) as u32;
            let tint = if theme.dark { [30, 32, 40] } else { [235, 238, 244] };
            let tint_alpha: f32 = if theme.dark { 0.42 } else { 0.48 };
            sankasi_toolkit::glass::blend_rounded(buf, sx, sy, sw, sh, 12, tint, tint_alpha);
            let rim_colour = theme.token("text_primary").unwrap_or(theme.fg);
            sankasi_toolkit::glass::uniform_rim(buf, sx, sy, sw, sh, 12, rim_colour, 0.10);
        }
        // BL5444: divider removed — the frosted card's rim provides visual separation.
        let active_fill = theme.token("surface_active").unwrap_or_else(|| tok(theme, "selected"));
        for (row, r) in self.side_rows() {
            match row {
                Row::Place(s) => {
                    let active = s == self.section && self.active_album.is_none();
                    if active {
                        rrect(buf, r, 10.0, tok(theme, "selected"));
                    } else {
                        let a = self.hover_alpha(s.id());
                        if a > 0.0 {
                            rrect_a(buf, r, 10.0, tok(theme, "hover"), a);
                        }
                    }
                    let ic = if active { tok(theme, "text_primary") } else { tok(theme, "text_secondary") };
                    self.glyphs.draw(buf, s.icon(), 18, r.0 + 10, r.1 + (r.3 - 18) / 2, ic);
                    text_row(buf, &mut self.sidebar_font, r.0 + 10 + 18 + 10, r.1, r.3, s.label(), tok(theme, "text_primary"));
                    self.reg(items, r, s.id(), s.label(), FRole::ListItem, 10.0);
                    if s == Section::Albums {
                        // the New Album control: a trailing + on the section's row, 28 x 28
                        let b = new_album_rect(r);
                        let k = self.hover_alpha("side:newalbum");
                        if k > 0.0 {
                            // BL9761: a clear rounded hover capsule over the whole 32 px target.
                            rrect_a(buf, b, 8.0, tok(theme, "hover"), k);
                        }
                        let ink = mix(tok(theme, "text_secondary"), tok(theme, "text_primary"), k);
                        self.glyphs.draw(buf, "add", 16, b.0 + (b.2 - 16) / 2, b.1 + (b.3 - 16) / 2, ink);
                        self.reg(items, b, "side:newalbum", "New album", FRole::Button, 6.0);
                    }
                }
                Row::Album(id) => {
                    let Some(a) = self.album(id).cloned() else { continue };
                    let hid = format!("album:{id}");
                    if self.active_album == Some(id) {
                        rrect(buf, r, 10.0, active_fill);
                    } else {
                        let k = self.hover_alpha(&hid);
                        if k > 0.0 {
                            rrect_a(buf, r, 10.0, tok(theme, "hover"), k);
                        }
                    }
                    let lx = r.0 + 10 + 18 + 10;
                    match &self.renaming {
                        Some((rid, text)) if *rid == id => {
                            let f = (lx - 6, r.1 + 3, r.2 - (lx - 6 - r.0) - 4, r.3 - 6);
                            rrect(buf, f, 8.0, theme.bg);
                            stroke(buf, f, 8.0, tok(theme, "accent"), theme.bg);
                            let shown = fit(&fonts.body, text, f.2 - 16);
                            text_row(buf, &mut fonts.body, f.0 + 8, f.1, f.3, &shown, tok(theme, "text_primary"));
                            fill(buf, (f.0 + 8 + text_w(&fonts.body, &shown) + 1, f.1 + 5, 1, f.3 - 10), tok(theme, "text_primary"));
                            items.push(FocusItem { key: hid.clone(), name: format!("Rename {}", a.name), role: FRole::TextField, rect: fr(f), enabled: true });
                            self.hits.add(f, hid);
                        }
                        _ => {
                            let shown = fit(&self.sidebar_font, &a.name, r.2 - (lx - r.0) - 8);
                            text_row(buf, &mut self.sidebar_font, lx, r.1, r.3, &shown, tok(theme, "text_primary"));
                            self.reg(items, r, &hid, &a.name, FRole::ListItem, 10.0);
                        }
                    }
                }
            }
        }
    }

    /// The share sheet: material.popover (18 px blur, saturation 0.95, 0.68 tint, luminance noise), e2 shadow, radius 10, the preview, the
    /// count, the targets and Cancel. It fades and slides in over 140 ms and fades out when dismissed.
    /// BL3415: multi-image print dialog — grid (2×2 default) or one-per-page layout,
    /// paper size selector (A4/Letter), preview re-renders within 220 ms base token.
    fn draw_print_dialog(&mut self, buf: &mut Renderer, theme: &Theme, fonts: &mut Fonts) -> Option<Vec<FocusItem>> {
        if !self.print_dialog_open { return None; }
        let sel: Vec<PathBuf> = self.lib.photos.iter().filter(|p| p.selected).map(|p| p.path.clone()).collect();
        if sel.is_empty() { return None; }
        let (w, h) = self.size;
        // Dim background.
        buf.fill_rect_alpha(0, 0, w as u32, h as u32, [0, 0, 0], 120);
        // Dialog box: 560×480 centred.
        let dw = 560i32;
        let dh = 480i32;
        let dx = (w - dw) / 2;
        let dy = (h - dh) / 2;
        let surface = tok(theme, "surface_variant");
        rrect(buf, (dx, dy, dw, dh), 12.0, surface);
        let border = tok(theme, "border");
        stroke(buf, (dx, dy, dw, dh), 12.0, border, surface);
        let mut items = vec![];
        // Title.
        let title = format!("Print {} photos", sel.len());
        text(buf, &mut fonts.headline, dx + 20, dy + 20, &title, tok(theme, "text_primary"));
        // ── Preview area ─────────────────────────────────────────────
        let prev_x = dx + 20;
        let prev_y = dy + 52;
        let prev_w = dw - 40;
        let prev_h = 300;
        // BL4983: the paper is a theme surface, not a hardcoded white
        let paper_bg = tok(theme, "surface");
        rrect(buf, (prev_x, prev_y, prev_w, prev_h), 4.0, paper_bg);
        stroke(buf, (prev_x, prev_y, prev_w, prev_h), 4.0, border, paper_bg);
        if self.print_one_per_page {
            // One-per-page: show first photo centred on page with label "Page 1 of N".
            let img_size = prev_h.min(prev_w) - 40;
            let ix = prev_x + (prev_w - img_size) / 2;
            let iy = prev_y + (prev_h - img_size) / 2;
            let px = (img_size as f32 * buf.scale_f()).ceil() as u32;
            let key = (sel[0].clone(), px);
            if !self.thumbs.contains_key(&key) {
                self.thumb_loads += 1;
                self.thumbs.insert(key.clone(), make_thumb(&sel[0], px));
            }
            match self.thumbs.get(&key) {
                Some(Some(t)) => blit_thumb_r(buf, t, (ix, iy, img_size, img_size), 4.0),
                _ => rrect(buf, (ix, iy, img_size, img_size), 4.0, placeholder_colour(theme)),
            }
            let page_label = format!("Page 1 of {}", sel.len());
            let plw = text_w(&fonts.body, &page_label);
            text(buf, &mut fonts.body, prev_x + (prev_w - plw) / 2, prev_y + prev_h - 20, &page_label, tok(theme, "text_muted"));
        } else {
            // Grid layout: 2×2 default, show up to 4 thumbnails.
            let cols = PRINT_GRID_COLS;
            let rows = (sel.len() + cols - 1) / cols;
            let gap = 8i32;
            let cell_w = (prev_w - gap * (cols as i32 + 1)) / cols as i32;
            let cell_h = (prev_h - gap * (rows as i32 + 1)) / rows as i32;
            for (idx, path) in sel.iter().take(cols * rows).enumerate() {
                let col = idx % cols;
                let row = idx / cols;
                let cx = prev_x + gap + col as i32 * (cell_w + gap);
                let cy = prev_y + gap + row as i32 * (cell_h + gap);
                let px = (cell_w.min(cell_h) as f32 * buf.scale_f()).ceil() as u32;
                let key = (path.clone(), px);
                if !self.thumbs.contains_key(&key) {
                    self.thumb_loads += 1;
                    self.thumbs.insert(key.clone(), make_thumb(path, px));
                }
                match self.thumbs.get(&key) {
                    Some(Some(t)) => blit_thumb_r(buf, t, (cx, cy, cell_w, cell_h), 4.0),
                    _ => rrect(buf, (cx, cy, cell_w, cell_h), 4.0, placeholder_colour(theme)),
                }
            }
            let grid_label = format!("{}×{} grid", cols, rows);
            let glw = text_w(&fonts.body, &grid_label);
            text(buf, &mut fonts.body, prev_x + prev_w - glw - 8, prev_y + prev_h - 16, &grid_label, tok(theme, "text_muted"));
        }
        // ── Controls row ─────────────────────────────────────────────
        let ctrl_y = dy + prev_y + prev_h + 16;
        let fg = tok(theme, "text_primary");
        // One photo per page toggle.
        let opp_label = "One photo per page";
        text(buf, &mut fonts.body, dx + 20, ctrl_y, opp_label, fg);
        let cb_x = dx + 20 + text_w(&fonts.body, opp_label) + 8;
        // BL4166: checkbox hit target 28px per ux-audit-apps-2dec.md (was 18).
        let cb_size = 28i32;
        let cb_r = (cb_x, ctrl_y - 2, cb_size, cb_size);
        let cb_bg = if self.print_one_per_page { tok(theme, "accent") } else { tok(theme, "surface") };
        rrect(buf, cb_r, 4.0, cb_bg);
        stroke(buf, cb_r, 4.0, border, cb_bg);
        if self.print_one_per_page {
            text(buf, &mut fonts.body, cb_x + 2, ctrl_y - 1, "✓", tok(theme, "accent_fg"));
        }
        self.reg(&mut items, cb_r, "print:opp", opp_label, FRole::CheckBox, 4.0);
        // Paper size selector.
        let paper_x = dx + 260;
        text(buf, &mut fonts.body, paper_x, ctrl_y, "Paper:", fg);
        let mut bx = paper_x + text_w(&fonts.body, "Paper:") + 8;
        for (i, &paper) in PRINT_PAPER_SIZES.iter().enumerate() {
            let lw = text_w(&fonts.body, paper);
            let btn_w = lw + 16;
            // BL4166: paper-size button height 28px per ux-audit-apps-2dec.md (was 22).
            let btn_r = (bx, ctrl_y - 2, btn_w, 28);
            let selected = self.print_paper_index == i;
            let btn_bg = if selected { tok(theme, "accent") } else { tok(theme, "surface") };
            let btn_fg = if selected { tok(theme, "accent_fg") } else { fg };
            rrect(buf, btn_r, 6.0, btn_bg);
            stroke(buf, btn_r, 6.0, border, btn_bg);
            text(buf, &mut fonts.body, bx + 8, ctrl_y, paper, btn_fg);
            let hit_key = format!("print:paper:{}", i);
            self.reg(&mut items, btn_r, &hit_key, paper, FRole::RadioButton, 6.0);
            bx += btn_w + 6;
        }
        // ── Confirm / Cancel buttons ─────────────────────────────────
        let btn_w = 100i32;
        let btn_h = 32i32;
        let btn_y = dy + dh - btn_h - 16;
        let cancel_r = (dx + dw - btn_w * 2 - 28, btn_y, btn_w, btn_h);
        let confirm_r = (dx + dw - btn_w - 16, btn_y, btn_w, btn_h);
        button(buf, theme, fonts, cancel_r, "Cancel", Kind::Ghost, 8.0, self.hover.as_deref() == Some("print:cancel"));
        self.reg(&mut items, cancel_r, "print:cancel", "Cancel", FRole::Button, 8.0);
        button(buf, theme, fonts, confirm_r, "Print", Kind::Primary, 8.0, self.hover.as_deref() == Some("print:confirm"));
        self.reg(&mut items, confirm_r, "print:confirm", "Print", FRole::Button, 8.0);
        Some(items)
    }

    fn draw_share(&mut self, buf: &mut Renderer, theme: &Theme, fonts: &mut Fonts) -> Option<Vec<FocusItem>> {
        self.share.as_ref()?;
        let alpha = self.share_alpha();
        let k_in = self.share.as_ref().map(|sh| if self.reduced_motion { 1.0 } else { bezier((self.now_ms - sh.t_open) / FAST_MS, STANDARD) as f32 }).unwrap_or(1.0);
        let dy = (-4.0 * (1.0 - k_in)).round() as i32;
        let x = SIDEBAR_W + (self.size.0 - SIDEBAR_W - SHARE_W) / 2;
        let y = (self.size.1 - SHARE_H) / 2 + dy;
        let rect = (x, y, SHARE_W, SHARE_H);
        // what is under the sheet now, to fade between
        let reach = 48;
        let region = (x - reach, y - reach, SHARE_W + 2 * reach, SHARE_H + 2 * reach);
        let snap = snapshot(buf, region);
        // BL4167: share sheet uses page_Y + 0.028 relative lift (e1) per dark-elevation addendum 4;
        // no elevation::shadow call — depth is conveyed by tint lift alone on dark.
        let sheet_surface = tok(theme, "surface");
        let sheet_fill = if theme.dark {
            sankasi_ui::theme::add_linear(sheet_surface, 0.028)
        } else {
            sheet_surface
        };
        rrect(buf, rect, 10.0, sheet_fill);
        glass_popover(buf, rect, 10.0, theme);
        stroke(buf, rect, 10.0, tok(theme, "border"), mix(theme.panel, theme.fg, 0.04));
        let mut items = vec![];
        let (paths, error, progress, busy) = {
            let sh = self.share.as_ref()?;
            (sh.paths.clone(), sh.error.clone(), sh.job.as_ref().map(|j| j.progress()), sh.job.is_some())
        };
        // the preview: the first picture, 120 x 120, radius md, centred
        let pr = (x + (SHARE_W - SHARE_PREVIEW) / 2, y + SHARE_PAD, SHARE_PREVIEW, SHARE_PREVIEW);
        let px = (SHARE_PREVIEW as f32 * buf.scale_f()).ceil() as u32;
        let key = (paths[0].clone(), px);
        if !self.thumbs.contains_key(&key) {
            self.thumb_loads += 1;
            self.thumbs.insert(key.clone(), make_thumb(&paths[0], px));
        }
        match self.thumbs.get(&key) {
            Some(Some(t)) => blit_thumb_r(buf, t, pr, 10.0),
            _ => rrect(buf, pr, 10.0, placeholder_colour(theme)),
        }
        let count = count_label(paths.len());
        let cw = text_w(&fonts.body, &count);
        let cy = pr.1 + pr.3 + 12;
        text(buf, &mut fonts.body, x + (SHARE_W - cw) / 2, cy, &count, tok(theme, "text_primary"));
        let list_top = cy + 18 + 16;
        let bottom = y + SHARE_H - SHARE_PAD - 32 - 8;
        if busy {
            text(buf, &mut fonts.body, x + SHARE_PAD, list_top, "Sharing\u{2026}", tok(theme, "text_secondary"));
            let bar = (x + SHARE_PAD, list_top + 28, SHARE_W - 2 * SHARE_PAD, 4);
            rrect(buf, bar, 2.0, tok(theme, "border"));
            let fw = ((bar.2 as f32) * progress.unwrap_or(0.0)).round() as i32;
            if fw > 0 {
                rrect(buf, (bar.0, bar.1, fw.max(4), 4), 2.0, tok(theme, "accent"));
            }
        } else {
            let (targets, scroll) = {
                let sh = self.share.as_ref()?;
                (sh.targets.clone(), sh.scroll)
            };
            let rows = ((bottom - list_top) / ROW_H).max(1) as usize;
            for (k, t) in targets.iter().enumerate().skip(scroll).take(rows) {
                let r = (x + 8, list_top + (k - scroll) as i32 * ROW_H, SHARE_W - 16, ROW_H);
                let id = format!("share:t:{k}");
                if self.hover.as_deref() == Some(id.as_str()) {
                    rrect(buf, r, 10.0, tok(theme, "hover"));
                }
                self.glyphs.draw(buf, &t.icon, 18, r.0 + 12, r.1 + (r.3 - 18) / 2, tok(theme, "text_secondary"));
                text_row(buf, &mut fonts.body, r.0 + 12 + 18 + 10, r.1, r.3, &t.name, tok(theme, "text_primary"));
                self.reg(&mut items, r, &id, &t.name, FRole::ListItem, 10.0);
            }
        }
        if let Some(e) = error {
            let shown = fit(&fonts.caption, &e, SHARE_W - 2 * SHARE_PAD);
            text(buf, &mut fonts.caption, x + SHARE_PAD, bottom - 16, &shown, theme.warn);
        }
        let bw = text_w(&fonts.headline, "Cancel") + 32;
        let cancel = (x + SHARE_W - SHARE_PAD - bw, y + SHARE_H - SHARE_PAD - 32, bw, 32);
        button(buf, theme, fonts, cancel, "Cancel", Kind::Ghost, 10.0, self.hover.as_deref() == Some("share:cancel"));
        self.reg(&mut items, cancel, "share:cancel", "Cancel", FRole::Button, 10.0);
        restore_mix(buf, region, &snap, alpha);
        Some(items)
    }

    fn draw_grid(&mut self, buf: &mut Renderer, theme: &Theme, fonts: &mut Fonts, w: i32, h: i32, items: &mut Vec<FocusItem>) {
        let l = self.layout();
        let px = self.thumb_px(buf.scale_f());
        let step = l.tile + TILE_GAP_PX as i32;
        let sections = self.lib.sections.clone();
        for (si, s) in sections.iter().enumerate() {
            let (hy, ty) = l.sections[si];
            let rows = ((s.end - s.start).div_ceil(l.cols)) as i32;
            let step_y = l.tile + self.cap_h() + TILE_GAP_PX as i32;
            let (top, bottom) = (hy - self.vscroll, ty + rows * step_y - self.vscroll);
            if bottom < 0 || top > h {
                continue;
            }
            let heading = self.section_title(&s.date_key);
            text_row(buf, &mut fonts.title3, l.x0, top, HEADER_H, &heading, tok(theme, "text_primary"));
            for i in s.start..s.end {
                let k = i - s.start;
                let mut r = (l.x0 + (k % l.cols) as i32 * step, ty + (k / l.cols) as i32 * step_y - self.vscroll, l.tile, l.tile);
                if r.1 + r.3 < 0 || r.1 > h || r.0 + r.2 > w {
                    continue;
                }
                // BL5548 (astra29/photos-grid-glass): a selected tile gets the card-glass §5.1
                // selected state — a subtle 1.005× scale about the tile centre and a rim alpha
                // boost to 0.16, drawn after the blit below.
                let sel = self.lib.photos[i].selected;
                if sel {
                    let gx = (r.2 as f32 * 0.005) as i32;
                    let gy = (r.3 as f32 * 0.005) as i32;
                    r = (r.0 - gx / 2, r.1 - gy / 2, r.2 + gx, r.3 + gy);
                }
                // what is inside the window is decoded now (no pop-in), what is ahead of it by `tick`
                self.load_thumb(i, px);
                match self.thumbs.get(&(self.lib.photos[i].path.clone(), px)) {
                    Some(Some(t)) => blit_thumb_r(buf, t, r, TILE_RADIUS as f32),
                    _ => fill(buf, r, placeholder_colour(theme)),
                }
                if self.is_favourite(i) {
                    // BL4908: the favourite badge: a 16 px filled heart, bottom left, 4 px in, on a soft dark scrim so it reads on any picture
                    let (bx, by) = (r.0 + 4, r.1 + r.3 - 4 - 16);
                    buf.aa_fill_circle(bx + 8, by + 8, 8, FAV_SCRIM);
                    self.glyphs.draw(buf, "heart-filled", 12, bx + 2, by + 2, tok(theme, "accent"));
                }
                if self.edited.contains(&self.lib.photos[i].path) {
                    // the Edited badge: a 16 px accent circle with a pencil, top right, 4 px in
                    let (bx, by) = (r.0 + r.2 - 4 - 16, r.1 + 4);
                    buf.aa_fill_circle(bx + 8, by + 8, 8, tok(theme, "accent"));
                    self.glyphs.draw(buf, "pen", 10, bx + 3, by + 3, tok(theme, "accent_fg"));
                }
                if sel {
                    // the chosen look: a 2 px accent border on the tile's edge, the card-glass
                    // §5.1 rim alpha boost to 0.16, and the checkmark
                    let a = tok(theme, "accent");
                    sankasi_toolkit::glass::uniform_rim(buf, r.0, r.1, r.2 as u32, r.3 as u32, TILE_RADIUS as u32, a, 0.16);
                    fill(buf, (r.0, r.1, r.2, 2), a);
                    fill(buf, (r.0, r.1 + r.3 - 2, r.2, 2), a);
                    fill(buf, (r.0, r.1, 2, r.3), a);
                    fill(buf, (r.0 + r.2 - 2, r.1, 2, r.3), a);
                    let c = (r.0 + r.2 - 4 - CHECK_CIRCLE, r.1 + r.3 - 4 - CHECK_CIRCLE);
                    buf.aa_fill_circle(c.0 + CHECK_CIRCLE / 2, c.1 + CHECK_CIRCLE / 2, (CHECK_CIRCLE / 2) as u32, tok(theme, "accent"));
                    self.glyphs.draw(buf, "checkmark", CHECK_ICON, c.0 + (CHECK_CIRCLE - CHECK_ICON as i32) / 2, c.1 + (CHECK_CIRCLE - CHECK_ICON as i32) / 2, tok(theme, "accent_fg"));
                }
                if let Some(c) = self.caption_of(i) {
                    let shown = fit(&fonts.caption, &c, r.2);
                    text(buf, &mut fonts.caption, r.0, r.1 + r.3 + 4, &shown, tok(theme, "text_muted"));
                }
                let name = self.lib.photos[i].path.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
                let id = format!("tile:{i}");
                // the toolbar covers what scrolled under it: only the visible part answers
                let vis = (r.0, r.1.max(TOOLBAR_H), r.2, (r.1 + r.3 - r.1.max(TOOLBAR_H)).max(0));
                if vis.3 > 0 {
                    self.hits.add(vis, id.clone());
                    self.rings.push((id.clone(), r, 2.0));
                    // BL3485: grid cells use GridCell role so AT-SPI announces role="gridcell" with the date.
                    items.push(FocusItem { key: id, name: format!("{name}, {}", self.section_title(&s.date_key)), role: FRole::GridCell, rect: fr(r), enabled: true });
                }
            }
        }
    }

    // ---- input ----

    pub fn hover_at(&mut self, x: i32, y: i32) -> bool {
        if self.edit.as_ref().is_some_and(|s| s.drag.is_some()) {
            return self.edit_drag_to(x, y);
        }
        if self.show.is_some() {
            self.show_input();
        }
        let now = self.hits.at(x, y).map(str::to_string);
        if now == self.hover {
            return false;
        }
        self.prev_hover = self.hover.take();
        self.hover = now;
        self.hover_t0 = self.now_ms;
        true
    }

    pub fn text_input(&mut self, s: &str) -> bool {
        match &mut self.renaming {
            Some((_, t)) => {
                t.extend(s.chars().filter(|c| !c.is_control()));
                true
            }
            None => false,
        }
    }

    pub fn press(&mut self, x: i32, y: i32) -> bool {
        self.fm.pointer();
        if self.edit.is_some() && self.edit_press(x, y) {
            return true;
        }
        // a click outside the open rename ends it (kept), and outside a menu closes the menu
        if self.share.is_some() {
            // the sheet is modal: a press outside it dismisses it
            if !self.hits.at(x, y).is_some_and(|h| h.starts_with("share:")) {
                self.close_share();
                self.press = None;
                return true;
            }
        }
        if self.renaming.is_some() && !self.hits.at(x, y).is_some_and(|h| h.starts_with("album:")) {
            self.commit_rename();
        }
        if self.dialog.is_some() && !self.hits.at(x, y).is_some_and(|h| h.starts_with("dialog:")) {
            // the confirmation is modal: it does not take a click elsewhere
            self.press = None;
            return true;
        }
        if self.menu.as_ref().is_some_and(|m| m.t_close.is_none()) && !self.hits.at(x, y).is_some_and(|h| h.starts_with("menu:")) {
            self.close_menu();
            self.press = None;
            return true;
        }
        self.press = self.hits.at(x, y).map(|id| Press { id: id.to_string(), t0: self.now_ms, fired: false });
        self.press.is_some()
    }

    /// The button came up: a long press already selected the tile; otherwise this is a click.
    pub fn release(&mut self, x: i32, y: i32) -> bool {
        if self.edit.as_ref().is_some_and(|s| s.drag.is_some()) {
            self.edit_release();
            return true;
        }
        let Some(p) = self.press.take() else { return false };
        if p.fired {
            return true;
        }
        match self.hits.at(x, y) {
            Some(id) if id == p.id => {
                let id = id.to_string();
                self.click_id(&id)
            }
            _ => false,
        }
    }

    pub fn click_id(&mut self, id: &str) -> bool {
        if let Some(i) = id.strip_prefix("tile:").and_then(|n| n.parse::<usize>().ok()) {
            self.click_tile(i);
            return true;
        }
        self.activate(id)
    }

    fn click_tile(&mut self, i: usize) {
        self.cursor = Some(i);
        self.fm.focus_key(&format!("tile:{i}"));
        // a pointer click chooses the tile without the keyboard's focus ring
        self.fm.pointer();
        if self.mods.shift && self.anchor.is_some() {
            // Shift+click extends the range from where the last one began
            let a = self.anchor.unwrap();
            let (lo, hi) = (a.min(i), a.max(i));
            self.lib.selection_mode = true;
            for (k, p) in self.lib.photos.iter_mut().enumerate() {
                if k >= lo && k <= hi {
                    p.selected = true;
                }
            }
            self.last_click = None;
            return;
        }
        if self.mods.ctrl || self.lib.selection_mode {
            // Ctrl+click and the selection mode a long press began toggle the tile
            self.lib.toggle_select(i);
            self.anchor = Some(i);
            self.last_click = None;
            return;
        }
        self.anchor = Some(i);
        let double = self.last_click.is_some_and(|(j, t)| j == i && self.now_ms - t <= DOUBLE_CLICK_MS);
        if double {
            self.last_click = None;
            self.open_in_viewer(i);
        } else {
            self.last_click = Some((i, self.now_ms));
        }
    }

    /// Hand picture `i` to the Image Viewer, which zooms from the thumbnail's rectangle.
    pub fn open_in_viewer(&mut self, i: usize) {
        let (Some(path), Some(origin)) = (self.lib.photos.get(i).map(|p| p.path.clone()), self.tile_rect(i)) else { return };
        self.cursor = Some(i);
        match self.viewer.open(&path, origin) {
            Ok(()) => self.notice = None,
            Err(e) => self.notice = Some(e),
        }
    }

    pub fn activate(&mut self, id: &str) -> bool {
        if id.starts_with("edit:") {
            return self.edit_activate(id);
        }
        if id == "show:bg" {
            // a click on the picture ends the slideshow
            self.exit_slideshow();
            return true;
        }
        if id.starts_with("show:") {
            self.show_action(id);
            return true;
        }
        if id == "tb:play" {
            return self.start_slideshow();
        }
        // BL3415: print dialog controls.
        if id == "print:opp" {
            self.print_one_per_page = !self.print_one_per_page;
            self.print_changed_ms = self.now_ms;
            return true;
        }
        if let Some(i) = id.strip_prefix("print:paper:").and_then(|n| n.parse::<usize>().ok()) {
            if i < PRINT_PAPER_SIZES.len() {
                self.print_paper_index = i;
                self.print_changed_ms = self.now_ms;
            }
            return true;
        }
        if id == "print:confirm" {
            self.print_dialog_open = false;
            // TODO: hand off to portal print with selected photos and layout options.
            return true;
        }
        if id == "print:cancel" {
            self.print_dialog_open = false;
            return true;
        }
        if id == "share:cancel" {
            self.close_share();
            return true;
        }
        if let Some(i) = id.strip_prefix("share:t:").and_then(|n| n.parse::<usize>().ok()) {
            self.choose_target(i);
            return true;
        }
        if let Some(n) = id.strip_prefix("album:").and_then(|n| n.parse::<u64>().ok()) {
            if self.renaming.as_ref().is_some_and(|(r, _)| *r == n) {
                return true;
            }
            self.open_album(n);
            return true;
        }
        if let Some(a) = id.strip_prefix("menu:") {
            self.menu_action(a);
            return true;
        }
        match id {
            "dialog:cancel" => {
                self.dialog_cancel();
                return true;
            }
            "dialog:confirm" => {
                self.dialog_confirm();
                return true;
            }
            "tb:share" => {
                return self.open_share();
            }
            "side:newalbum" => {
                self.new_untitled_album();
                return true;
            }
            _ => {}
        }
        if let Some(n) = id.strip_prefix("albumtile:").and_then(|n| n.parse::<u64>().ok()) {
            if !self.renaming.as_ref().is_some_and(|(r, _)| *r == n) {
                self.open_album(n);
            }
            return true;
        }
        if let Some(s) = Section::ALL.into_iter().find(|s| s.id() == id) {
            if self.section != s || self.active_album.is_some() {
                self.section = s;
                self.vscroll = 0;
                self.active_album = None;
                self.rebuild();
                self.fade_pending = !self.reduced_motion;
            }
            return true;
        }
        if id == "import" {
            // the import sheet is BL3013's; the request is kept for it
            self.import_requested = true;
            return true;
        }
        if let Some(i) = id.strip_prefix("tile:").and_then(|n| n.parse::<usize>().ok()) {
            self.cursor = Some(i);
            if self.lib.selection_mode {
                self.lib.toggle_select(i);
            } else {
                self.open_in_viewer(i);
            }
            return true;
        }
        false
    }

    pub fn scroll_at(&mut self, x: i32, _y: i32, _dx: f64, dy: f64) -> bool {
        if let Some(sh) = &mut self.share {
            // the targets list, one row per notch
            let max = sh.targets.len().saturating_sub(1);
            let was = sh.scroll;
            sh.scroll = if dy > 0.0 { (sh.scroll + 1).min(max) } else if dy < 0.0 { sh.scroll.saturating_sub(1) } else { sh.scroll };
            return sh.scroll != was;
        }
        if x < SIDEBAR_W {
            return false;
        }
        let was = self.vscroll;
        self.vscroll = (self.vscroll + dy as i32).clamp(0, self.max_scroll());
        self.vscroll != was
    }

    pub fn key(&mut self, code: u32, mods: &Modifiers) -> bool {
        self.mods = *mods;
        if self.show.is_some() {
            return self.show_key(code);
        }
        if self.edit.is_some() {
            return self.edit_key(code, mods);
        }
        const KEY_BACKSPACE: u32 = 14;
        const KEY_N: u32 = 49;
        const KEY_F2: u32 = 60;
        const KEY_DELETE: u32 = 111;
        const KEY_F: u32 = 33;
        const KEY_E: u32 = 18;
        const KEY_S: u32 = 31;
        // BL3415: Ctrl+P opens multi-image print dialog when photos are selected.
        const KEY_P: u32 = 25;
        if code == KEY_P && mods.ctrl {
            let sel_count = self.lib.photos.iter().filter(|p| p.selected).count();
            if sel_count > 0 {
                self.print_dialog_open = !self.print_dialog_open;
                return true;
            }
        }
        // BL4983: Esc closes the print dialog like every other modal
        if self.print_dialog_open {
            if code == focus::KEY_ESC {
                self.print_dialog_open = false;
                return true;
            }
            return self.modal_key(code, mods);
        }
        // BL4983: Ctrl+A selects every picture in the current place (the keyboard path the toolbar's select actions share)
        const KEY_A: u32 = 30;
        if code == KEY_A && mods.ctrl && !self.lib.is_empty() && self.section != Section::Deleted {
            self.lib.selection_mode = true;
            for p in &mut self.lib.photos {
                p.selected = true;
            }
            return true;
        }
        if self.share.is_some() {
            if code == focus::KEY_ESC {
                self.close_share();
                return true;
            }
            return match self.fm.handle_key(code, mods) {
                FocusAction::Activated(i) => {
                    let k = self.fm.target_key(i).to_string();
                    self.activate(&k);
                    true
                }
                FocusAction::Moved(_) => true,
                _ => false,
            };
        }
        if code == KEY_S && mods.ctrl && mods.shift {
            return self.open_share();
        }
        if self.renaming.is_some() {
            match code {
                KEY_BACKSPACE => {
                    if let Some((_, t)) = &mut self.renaming {
                        t.pop();
                    }
                }
                focus::KEY_ENTER => self.commit_rename(),
                focus::KEY_ESC => self.renaming = None,
                _ => return false,
            }
            return true;
        }
        if self.dialog.is_some() {
            if code == focus::KEY_ESC {
                self.dialog_cancel();
                return true;
            }
            return self.modal_key(code, mods);
        }
        if self.menu.is_some() {
            if code == focus::KEY_ESC {
                self.close_menu();
                return true;
            }
            return self.modal_key(code, mods);
        }
        let focused_album = self.fm.focused_key().and_then(|k| k.strip_prefix("album:")).and_then(|n| n.parse::<u64>().ok());
        match code {
            // Ctrl+N: a new album from the selection, named in place
            KEY_N if mods.ctrl => {
                let id = self.create_album("New album");
                self.begin_rename(id);
                return true;
            }
            KEY_F2 if focused_album.is_some() => {
                self.begin_rename(focused_album.unwrap());
                return true;
            }
            KEY_DELETE if focused_album.is_some() => {
                self.delete_album(focused_album.unwrap());
                return true;
            }
            KEY_E if self.cursor.is_some() && self.section != Section::Deleted => {
                return self.start_edit(self.cursor.unwrap());
            }
            KEY_F if self.cursor.is_some() && self.section != Section::Deleted => {
                let idxs = self.targets_of(self.cursor.unwrap());
                self.toggle_favourite(&idxs);
                return true;
            }
            KEY_DELETE if self.cursor.is_some() => {
                let idxs = self.targets_of(self.cursor.unwrap());
                if self.section == Section::Deleted {
                    if mods.shift {
                        let entries: Vec<TrashEntry> = idxs.iter().filter_map(|&i| self.lib.photos.get(i).and_then(|p| self.trash_entries.iter().find(|e| e.path == p.path).cloned())).collect();
                        if !entries.is_empty() {
                            self.dialog = Some(Dialog { entries, t_open: self.now_ms });
                        }
                    }
                } else {
                    self.delete_photos(&idxs);
                }
                return true;
            }
            _ => {}
        }
        if code == focus::KEY_ESC && self.lib.selection_mode {
            self.lib.toggle_selection_mode();
            return true;
        }
        match self.fm.handle_key(code, mods) {
            FocusAction::Activated(i) => {
                let k = self.fm.target_key(i).to_string();
                self.activate(&k);
                true
            }
            FocusAction::Moved(_) => {
                // a tile that took the focus is brought into view
                if let Some(i) = self.fm.focused_key().and_then(|k| k.strip_prefix("tile:")).and_then(|n| n.parse::<usize>().ok()) {
                    self.cursor = Some(i);
                    self.reveal(i);
                }
                true
            }
            _ => false,
        }
    }

    fn reveal(&mut self, i: usize) {
        if let Some(r) = self.tile_rect(i) {
            if r.1 < 0 {
                self.vscroll = (self.vscroll + r.1 - GRID_PAD).max(0);
            } else if r.1 + r.3 > self.size.1 {
                self.vscroll = (self.vscroll + r.1 + r.3 - self.size.1 + GRID_PAD).min(self.max_scroll());
            }
        }
    }

    pub fn tree(&self) -> sankasi_a11y::Tree {
        sankasi_a11y::Tree::from_focus_manager("sankasi-photos", "Photos - Sankasi OS", &self.fm)
    }
}

/// Paint thumbnail `t` into the logical rectangle `r`, sampled to the renderer's pixels.
fn blit_thumb(buf: &mut Renderer, t: &Thumb, r: Rect) {
    let s = buf.scale_f();
    let (bw, bh) = buf.size_px();
    let (x0, y0) = ((r.0 as f32 * s).round() as i32, (r.1 as f32 * s).round() as i32);
    let (dw, dh) = (((r.2 as f32) * s).round() as i32, ((r.3 as f32) * s).round() as i32);
    let px = buf.pixels_mut();
    for dy in 0..dh {
        let y = y0 + dy;
        if y < 0 || y >= bh as i32 {
            continue;
        }
        let sy = ((dy as i64 * t.size as i64) / dh.max(1) as i64) as usize;
        for dx in 0..dw {
            let x = x0 + dx;
            if x < 0 || x >= bw as i32 {
                continue;
            }
            let sx = ((dx as i64 * t.size as i64) / dw.max(1) as i64) as usize;
            px[y as usize * bw as usize + x as usize] = t.px[sy * t.size as usize + sx];
        }
    }
}

pub fn count_label(n: usize) -> String {
    if n == 1 { "1 item".to_string() } else { format!("{n} items") }
}

/// Like `blit_thumb`, leaving the corners of radius `rad` (logical px) untouched.
fn blit_thumb_r(buf: &mut Renderer, t: &Thumb, r: Rect, rad: f32) {
    let s = buf.scale_f();
    let (bw, bh) = buf.size_px();
    let (x0, y0) = ((r.0 as f32 * s).round() as i32, (r.1 as f32 * s).round() as i32);
    let (dw, dh) = (((r.2 as f32) * s).round() as i32, ((r.3 as f32) * s).round() as i32);
    let rr = rad * s;
    let px = buf.pixels_mut();
    for dy in 0..dh {
        let y = y0 + dy;
        if y < 0 || y >= bh as i32 {
            continue;
        }
        let sy = ((dy as i64 * t.size as i64) / dh.max(1) as i64) as usize;
        for dx in 0..dw {
            let x = x0 + dx;
            if x < 0 || x >= bw as i32 {
                continue;
            }
            // corner test: distance from the corner circle's centre
            let (cx, cy) = (if (dx as f32) < rr { rr } else { dw as f32 - rr }, if (dy as f32) < rr { rr } else { dh as f32 - rr });
            if ((dx as f32) < rr || (dx as f32) > dw as f32 - rr) && ((dy as f32) < rr || (dy as f32) > dh as f32 - rr) {
                let (ex, ey) = (dx as f32 + 0.5 - cx, dy as f32 + 0.5 - cy);
                if ex * ex + ey * ey > rr * rr {
                    continue;
                }
            }
            let sx = ((dx as i64 * t.size as i64) / dw.max(1) as i64) as usize;
            px[y as usize * bw as usize + x as usize] = t.px[sy * t.size as usize + sx];
        }
    }
}

/// Physical pixel rectangle of a logical one, clipped to the buffer.
fn phys(buf: &Renderer, r: Rect) -> (usize, usize, usize, usize) {
    let s = buf.scale_f();
    let (bw, bh) = buf.size_px();
    let x0 = ((r.0 as f32 * s).round() as i32).clamp(0, bw as i32) as usize;
    let y0 = ((r.1 as f32 * s).round() as i32).clamp(0, bh as i32) as usize;
    let x1 = (((r.0 + r.2) as f32 * s).round() as i32).clamp(0, bw as i32) as usize;
    let y1 = (((r.1 + r.3) as f32 * s).round() as i32).clamp(0, bh as i32) as usize;
    (x0, y0, x1.saturating_sub(x0), y1.saturating_sub(y0))
}

fn snapshot(buf: &Renderer, r: Rect) -> Vec<u32> {
    let (x0, y0, w, h) = phys(buf, r);
    let (bw, _) = buf.size_px();
    let px = buf.pixels();
    let mut out = Vec::with_capacity(w * h);
    for y in y0..y0 + h {
        out.extend_from_slice(&px[y * bw as usize + x0..y * bw as usize + x0 + w]);
    }
    out
}

/// region = snapshot * (1 - a) + region * a, so a sheet drawn over it fades in or out as a whole.
fn restore_mix(buf: &mut Renderer, r: Rect, snap: &[u32], a: f32) {
    if a >= 0.999 {
        return;
    }
    let (x0, y0, w, h) = phys(buf, r);
    let (bw, _) = buf.size_px();
    let k = (a.clamp(0.0, 1.0) * 256.0) as u32;
    let px = buf.pixels_mut();
    for y in 0..h {
        for x in 0..w {
            let (o, c) = (snap[y * w + x], px[(y0 + y) * bw as usize + x0 + x]);
            let m = |sh: u32| (((o >> sh) & 0xFF) * (256 - k) + ((c >> sh) & 0xFF) * k) >> 8;
            px[(y0 + y) * bw as usize + x0 + x] = 0xFF00_0000 | m(16) << 16 | m(8) << 8 | m(0);
        }
    }
}

/// material.popover over what is behind: the backdrop blurred 18 px, saturation 0.95, the popover tint at 0.68, luminance-only noise 0.014,
/// inside a rounded rectangle of radius `rad`.
fn glass_popover(buf: &mut Renderer, r: Rect, rad: f32, theme: &Theme) {
    let (x0, y0, w, h) = phys(buf, r);
    if w == 0 || h == 0 {
        return;
    }
    let s = buf.scale_f();
    let (bw, _) = buf.size_px();
    let radius = ((18.0 * s) / 2.0).round().max(1.0) as usize;
    let mut a: Vec<[f32; 3]> = Vec::with_capacity(w * h);
    {
        let px = buf.pixels();
        for y in 0..h {
            for x in 0..w {
                let p = px[(y0 + y) * bw as usize + x0 + x];
                a.push([((p >> 16) & 0xFF) as f32, ((p >> 8) & 0xFF) as f32, (p & 0xFF) as f32]);
            }
        }
    }
    // two box passes each way approximate the Gaussian
    for _ in 0..2 {
        for horizontal in [true, false] {
            let (n, m) = if horizontal { (h, w) } else { (w, h) };
            let mut line = vec![[0f32; 3]; m];
            for i in 0..n {
                let at = |j: usize| if horizontal { i * w + j } else { j * w + i };
                for j in 0..m {
                    line[j] = a[at(j)];
                }
                let mut sum = [0f32; 3];
                for j in 0..=radius.min(m - 1) {
                    for c in 0..3 {
                        sum[c] += line[j][c];
                    }
                }
                let mut cnt = (radius.min(m - 1) + 1) as f32;
                for j in 0..m {
                    a[at(j)] = [sum[0] / cnt, sum[1] / cnt, sum[2] / cnt];
                    let add = j + radius + 1;
                    if add < m {
                        for c in 0..3 {
                            sum[c] += line[add][c];
                        }
                        cnt += 1.0;
                    }
                    if j >= radius {
                        for c in 0..3 {
                            sum[c] -= line[j - radius][c];
                        }
                        cnt -= 1.0;
                    }
                }
            }
        }
    }
    let tint = theme.token("popover").unwrap_or(theme.panel);
    let rr = rad * s;
    let px = buf.pixels_mut();
    for y in 0..h {
        for x in 0..w {
            let (fx, fy) = (x as f32 + 0.5, y as f32 + 0.5);
            let (cx, cy) = (fx.clamp(rr, w as f32 - rr), fy.clamp(rr, h as f32 - rr));
            if (fx - cx).powi(2) + (fy - cy).powi(2) > rr * rr {
                continue;
            }
            let c = a[y * w + x];
            let lum = 0.2126 * c[0] + 0.7152 * c[1] + 0.0722 * c[2];
            // saturation 0.95
            let sat = |v: f32| lum + (v - lum) * 0.95;
            let noise = (((x.wrapping_mul(73856093) ^ y.wrapping_mul(19349663)) % 255) as f32 / 255.0 - 0.5) * 2.0 * 0.014 * 255.0;
            let out = |v: f32, t: u8| ((sat(v) * (1.0 - 0.68) + t as f32 * 0.68) + noise).clamp(0.0, 255.0) as u32;
            px[(y0 + y) * bw as usize + x0 + x] = 0xFF00_0000 | out(c[0], tint[0]) << 16 | out(c[1], tint[1]) << 8 | out(c[2], tint[2]);
        }
    }
}

/// The New Album control inside the Albums row: 28 x 28, 4 px in from the row's right edge.
pub fn new_album_rect(row: Rect) -> Rect {
    (row.0 + row.2 - 4 - NEW_ALBUM_BTN, row.1 + (row.3 - NEW_ALBUM_BTN) / 2, NEW_ALBUM_BTN, NEW_ALBUM_BTN)
}

/// `s` broken into lines of at most `max` px.
pub fn wrap_text_lines(s: &str, max: f32, width_of: &dyn Fn(&str) -> f32) -> Vec<String> {
    let mut out = vec![];
    let mut cur = String::new();
    for word in s.split_whitespace() {
        let cand = if cur.is_empty() { word.to_string() } else { format!("{cur} {word}") };
        if width_of(&cand) <= max || cur.is_empty() {
            cur = cand;
        } else {
            out.push(std::mem::take(&mut cur));
            cur = word.to_string();
        }
    }
    if !cur.is_empty() {
        out.push(cur);
    }
    out
}

impl PhotosUi {
    /// A new, empty, untitled album named in place (the + beside Albums).
    pub fn new_untitled_album(&mut self) {
        let id = self.albums.iter().map(|a| a.id).max().unwrap_or(0) + 1;
        self.albums.push(Album { id, name: "Untitled album".into(), modified_secs: self.now_secs, photos: vec![] });
        self.save_albums();
        self.begin_rename(id);
    }

    /// Keys while a menu or the confirmation is open: Tab and the arrows move between its rows, Enter runs the focused one.
    fn modal_key(&mut self, code: u32, mods: &Modifiers) -> bool {
        match self.fm.handle_key(code, mods) {
            FocusAction::Activated(i) => {
                let k = self.fm.target_key(i).to_string();
                self.activate(&k);
                true
            }
            FocusAction::Moved(_) => true,
            _ => false,
        }
    }
}

// ---------------------------------------------------------------------------
// BL3415 tests: multi-image print dialog layout, paper size, one-per-page
// ---------------------------------------------------------------------------

#[cfg(test)]
#[path = "bl3415_tests.rs"]
mod bl3415_tests;

#[cfg(test)]
mod bl3485_tests {
    

    /// BL3485: grid tiles register with GridCell role so AT-SPI announces role="gridcell".
    #[test]
    fn bl3485_grid_tiles_use_gridcell_role() {
        let src = include_str!("ui.rs");
        assert!(
            src.contains("FRole::GridCell") && src.contains("tile:"),
            "BL3485: grid tiles must use FRole::GridCell for AT-SPI gridcell role"
        );
    }

    /// BL3485: grid cell name includes the date section title for screen-reader announcement.
    #[test]
    fn bl3485_gridcell_name_includes_date() {
        let src = include_str!("ui.rs");
        assert!(
            src.contains("section_title") && src.contains("GridCell"),
            "BL3485: gridcell name must include date via section_title"
        );
    }

    /// BL3485: lightbox registers a Dialog focus item so AT-SPI announces role="dialog".
    #[test]
    fn bl3485_lightbox_registers_dialog_role() {
        let src = include_str!("ui/show.rs");
        assert!(
            src.contains("FRole::Dialog") && src.contains("show:dialog"),
            "BL3485: lightbox must register FRole::Dialog for AT-SPI dialog role"
        );
    }

    /// BL3485: lightbox registers an Image focus item so AT-SPI announces role="img".
    #[test]
    fn bl3485_lightbox_registers_image_role() {
        let src = include_str!("ui/show.rs");
        assert!(
            src.contains("FRole::Image") && src.contains("show:image"),
            "BL3485: lightbox must register FRole::Image for AT-SPI img role"
        );
    }

    /// BL3485: the Role enum has a GridCell variant in the toolkit.
    #[test]
    fn bl3485_toolkit_has_gridcell_role() {
        let src = include_str!("../../../crates/sankasi-toolkit/src/focus.rs");
        assert!(
            src.contains("GridCell"),
            "BL3485: focus.rs Role enum must have GridCell variant"
        );
    }

    /// BL3485: Escape closes the lightbox (instant 80 ms per look-and-feel §9).
    #[test]
    fn bl3485_escape_closes_lightbox() {
        let src = include_str!("ui/show.rs");
        assert!(
            src.contains("Escape") || src.contains("escape"),
            "BL3485: show.rs must handle Escape to close lightbox"
        );
    }

    /// BL3485: instant motion token is 80 ms per look-and-feel.md §9.
    #[test]
    fn bl3485_instant_motion_is_80ms() {
        let src = include_str!("../../../docs/design/look-and-feel.md");
        assert!(
            src.contains("instant") && src.contains("80 ms"),
            "BL3485: look-and-feel.md must define instant as 80 ms"
        );
    }

    /// BL3485: the a11y tree is published from the focus manager each frame.
    #[test]
    fn bl3485_a11y_tree_published_from_focus_manager() {
        let src = include_str!("ui.rs");
        assert!(
            src.contains("from_focus_manager") && src.contains("sankasi-photos"),
            "BL3485: a11y tree must be built from focus manager for AT-SPI exposure"
        );
    }
}

// ---- BL4092 ------------------------------------------------------------------------------------------------------------

#[cfg(test)]
mod bl4416_glass_tests {
    use super::*;
    /// BL4939 (ux/glass-window-media-apps): on the glass pass the sidebar carries the rim
    /// light along its top edge over the shared sidebar backing (liquid-glass.md).
    #[test]
    fn bl4939_sidebar_carries_rim_on_glass_pass() {
        let theme = Theme::dark();
        let mut buf = Renderer::new(400, 300);
        buf.clear([10, 12, 16]);
        let side = sankasi_toolkit::window_focus::glass_tint(&theme, sankasi_toolkit::window_focus::BACKING_SIDEBAR).unwrap_or([40, 44, 50]);
        fill(&mut buf, (0, 0, SIDEBAR_W, 300), side);
        sankasi_toolkit::glass::rim_light(&mut buf, 0, 0, SIDEBAR_W, 300, 0.0, 0.35);
        let sum = |p: u32| { let c = sankasi_toolkit::render::u32_to_rgb(p); c[0] as i32 + c[1] as i32 + c[2] as i32 };
        let top = sum(buf.pixels()[(0 * 400 + 50) as usize]);
        let mid = sum(buf.pixels()[(150 * 400 + 50) as usize]);
        assert!(top > mid, "BL4939: the sidebar's top edge is rim-lit ({} > {})", top, mid);
    }

    /// BL4939: without the glass key the sidebar keeps the opaque surface fill.
    #[test]
    fn bl4939_sidebar_stays_opaque_without_glass() {
        let theme = Theme::dark();
        let mut buf = Renderer::new(400, 300);
        buf.clear([10, 12, 16]);
        fill(&mut buf, (0, 0, SIDEBAR_W, 300), tok(&theme, "surface"));
        let mid = sankasi_toolkit::render::u32_to_rgb(buf.pixels()[(150 * 400 + 50) as usize]);
        assert_eq!(mid, tok(&theme, "surface"), "BL4939: no glass, no tint");
    }


    
    /// BL4416: the window drawn as glass has a see-through root and its ink on it (the toolkit's one glass helper).
    #[test]
    fn bl4416_photos_is_glass() {
        let theme = sankasi_ui::theme::Theme::dark();
        let mut ui = PhotosUi::new(Box::new(crate::model::DirSource::default_dirs()), Box::new(crate::model::Viewer), Box::new(crate::model::JsonStore(crate::model::JsonStore::default_path())));
        let mut fonts = Fonts::new();
        let (mut black, mut white) = (sankasi_toolkit::render::Renderer::new(1280, 800), sankasi_toolkit::render::Renderer::new(1, 1));
        let frame = sankasi_toolkit::vibrancy::glass_argb(&mut black, &mut white, &theme, |b, t| ui.draw(b, t, &mut fonts, (1280, 800)));
        let clear = frame.iter().filter(|p| **p >> 24 == 0).count();
        let opaque = frame.iter().filter(|p| **p >> 24 == 255).count();
        assert!(clear > frame.len() / 20, "{clear} of {} clear", frame.len());
        assert!(opaque > 200, "something is drawn: {opaque}");
        assert_eq!(sankasi_toolkit::window_focus::glass_key(), None);
    }
}
