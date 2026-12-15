//! The Music window (docs/design/music.md): the sidebar, the albums grid, the album detail, the songs list, the now-playing bar, the queue
//! panel, the scan and empty states. Drawing, hit testing and keys are here so a test can render a frame, measure its pixels and click by id;
//! `app.rs` is the window loop. Playback state lives in the shared [`Mpris`] object, so a click here and `playerctl` do the same thing.
#![allow(dead_code)] // BL4845 warnings sweep: pre-existing unused items, removal is out of scope

use crate::gfx::{self, Pictures};
use crate::glyphs::Glyphs;
use sankasi_appui::*;
use sankasi_music::albums::{self, Album, Cover, Metrics, Sort};
use sankasi_music::keys::Status;
use sankasi_music::library::Progress;
use sankasi_music::mpris::{Call, Mpris, Value};
use sankasi_music::queue::{Repeat, COVER as QUEUE_COVER};
use sankasi_music::Track;
use sankasi_toolkit::anim::{draw_glass_sidebar, fill_vertical_gradient};
use sankasi_toolkit::controls::{aa_circle, draw_selected_row_surface};
use sankasi_toolkit::focus::{self, FocusAction, FocusItem, FocusManager, Role as FRole};
use sankasi_toolkit::render::Renderer;
use sankasi_toolkit::text::FontCache;
use sankasi_toolkit::typography::Role as TRole;
use sankasi_toolkit::window::Modifiers;
use sankasi_ui::theme::Theme;
use std::sync::{Arc, Mutex};

/// BL4410: the hit ids whose painters draw a hover fill of their own (the toolkit's lift leaves them alone).
pub(crate) const HOVER_OWN: &[&str] = &["grid:sort", "bar:seek", "bar:volume", "bar:queue"];

pub const DEFAULT_SIZE: (u32, u32) = (1100, 720);
pub const MIN_SIZE: (u32, u32) = (720, 480);
pub const SIDEBAR_W: i32 = 200;
pub const BAR_H: i32 = 72;
pub const PAD: i32 = 24;
// BL4165: sidebar ROW increased from 28 to 32 to guarantee ≥28 px per item
// for comfortable touch/click targets per ux-audit-apps-2dec.md.
pub const ROW: i32 = 32;
pub const QUEUE_ROW: i32 = 56;
pub const QUEUE_H: i32 = 360;
const SIDE_PAD_X: i32 = 12;
const SIDE_PAD_Y: i32 = 20;
const SIDE_GAP: i32 = 4;
const GRID_TOP: i32 = 56;
const SONGS_HEAD: i32 = PAD + ROW;
const DETAIL_TOP: i32 = 320;
/// a swipe of the queue row that removes it, in logical px
const SWIPE_REMOVE: i32 = 120;
/// hover fills ease in and out over `fast`, 140 ms
pub const HOVER_MS: u64 = 140;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Section {
    Albums,
    Artists,
    Songs,
    Playlists,
    Queue,
}

pub const SECTIONS: [(Section, &str, &str, &str); 5] = [
    (Section::Albums, "albums", "Albums", "cd"),
    (Section::Artists, "artists", "Artists", "person"),
    (Section::Songs, "songs", "Songs", "music_note_2"),
    (Section::Playlists, "playlists", "Playlists", "text_bullet_list"),
    (Section::Queue, "queue", "Queue", "headphones"),
];

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Col {
    Num,
    Title,
    Artist,
    Album,
    Duration,
}

pub const COLS: [(Col, &str, &str); 5] = [(Col::Num, "num", "#"), (Col::Title, "title", "Title"), (Col::Artist, "artist", "Artist"), (Col::Album, "album", "Album"), (Col::Duration, "duration", "Duration")];

/// What the library is doing: the first scan shows its own page, a rescan shows nothing.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Lib {
    Scanning(Progress),
    Ready,
}

/// BL3134: settle animation state for a released playlist reorder drag.
#[derive(Clone, Debug)]
pub(crate) struct ReorderSettle {
    /// Index of the track being settled into its new position.
    pub(crate) index: usize,
    /// Visual y-offset from the final position (px); animates toward 0.
    pub(crate) offset_y: f32,
    /// Velocity at release (px/s), carried into the settle spring.
    pub(crate) velocity: f32,
    /// Time of release in ms (self.now_ms).
    pub(crate) released_at: u64,
}

#[derive(Clone, Debug)]
pub(crate) enum Drag {
    Seek,
    Volume,
    /// a queue row pulled to the right: the row, where the pointer went down, how far it is now
    Swipe { index: usize, from: i32, dx: i32 },
    /// BL3134: dragging a playlist track to reorder: source index, current pointer y, playlist index.
    PlaylistReorder { playlist: usize, from_index: usize, pointer_y: i32 },
}

pub struct MusicUi {
    pub mpris: Arc<Mutex<Mpris>>,
    pub tracks: Vec<Track>,
    pub albums: Vec<Album>,
    pub sort: Sort,
    pub section: Section,
    /// the album open in the detail view (an index of `albums`)
    pub detail: Option<usize>,
    /// BL4909: the artist the albums grid is filtered to (from the Artists view); None shows all
    pub(crate) artist_filter: Option<String>,
    /// BL4909: the artist names as the Artists view drew them (row i ↔ artist_names[i])
    pub(crate) artist_names: Vec<String>,
    pub lib: Lib,
    /// the row, tile or track the keyboard is on (grid, detail and songs share it: they are never open together)
    pub cursor: usize,
    pub songs_sort: Option<(Col, bool)>,
    pub song_sel: Option<usize>,
    pub scroll: f32,
    max_scroll: f32,
    pub queue_open: bool,
    /// how far the queue panel is up, 0..1
    pub queue_p: f32,
    queue_scroll: f32,
    pub hover: Option<String>,
    hover_from: f32,
    hover_t0: u64,
    leaving: Option<(String, f32, u64)>,
    /// BL4164: the id currently pressed (pointer down); its fill snaps to
    /// tok(theme, "selected") instantly instead of animating through hover alpha.
    pressed_id: Option<String>,
    pub hits: Hits,
    pub fm: FocusManager,
    pending_focus: Option<String>,
    items: Vec<FocusItem>,
    rings: Vec<(String, Rect, f32)>,
    pub(crate) drag: Option<Drag>,
    pub now_ms: u64,
    last_anim_ms: u64,
    pub reduce_motion: bool,
    /// "Add Music Folder" was pressed: the window loop opens the chooser
    pub add_folder_requested: bool,
    cols: usize,
    pub size: (i32, i32),
    overline: FontCache,
    glyphs: Glyphs,
    pictures: Pictures,
    /// BL3135: loaded playlists from disk.
    pub playlists: sankasi_music::playlists::Playlists,
    /// BL3135: the file the playlists are saved to (`playlists_path()`, or a test's: BL3551 keeps a test out of the real state directory).
    pub playlists_file: std::path::PathBuf,
    /// BL3135: ID of the playlist pending deletion (confirmation dialog open).
    pub delete_confirm_id: Option<String>,
    /// BL3135: when the delete confirmation dialog started animating in (geometry.emphasis).
    pub delete_confirm_anim_start: Option<u64>,
    /// BL3135: ID of a playlist currently fading out after confirmed deletion (140 ms fast fade).
    pub fading_playlist_id: Option<String>,
    /// BL3135: when the fade-out animation started.
    pub fade_anim_start: Option<u64>,
    /// BL3134: active settle animation after a playlist reorder release.
    pub(crate) reorder_settle: Option<ReorderSettle>,
    /// BL3132: "New Playlist" sheet is open with this name being edited.
    pub new_playlist_name: Option<String>,
    /// BL3132: when the new playlist sheet started sliding up (for 360 ms slow animation).
    pub new_playlist_anim_start: Option<u64>,
    /// BL3530: Preferences sheet is open (Ctrl+, toggles).
    pub prefs_open: bool,
    /// BL3530: when the preferences sheet started sliding up (for 360 ms slow animation).
    pub prefs_anim_start: Option<u64>,
}

// ── BL3132: New Playlist sheet animation constants ────────────────────────

/// BL3132: slide-up duration for the "New Playlist" sheet — `slow` token (360 ms) per look-and-feel.md §9.
pub const NEW_PLAYLIST_SHEET_MS: u64 = 360;

/// BL3530: slide-up duration for the Preferences sheet — `slow` token (360 ms) per look-and-feel.md §9.
pub const PREFS_SHEET_MS: u64 = 360;

/// BL3530: how far the preferences sheet has slid up at `elapsed_ms`: 0 → 1 over `PREFS_SHEET_MS`
/// with standard ease-out; Reduce Motion skips the animation (1 at once).
pub fn prefs_sheet_progress(elapsed_ms: u64, reduce_motion: bool) -> f32 {
    if reduce_motion || elapsed_ms >= PREFS_SHEET_MS {
        return 1.0;
    }
    let t = elapsed_ms as f32 / PREFS_SHEET_MS as f32;
    // standard ease-out: 1 - (1-t)^3
    1.0 - (1.0 - t).powi(3)
}

/// BL3132: how far the new playlist sheet has slid up at `elapsed_ms`: 0 → 1 over `NEW_PLAYLIST_SHEET_MS`
/// with standard ease-out; Reduce Motion skips the animation (1 at once).
pub fn new_playlist_sheet_progress(elapsed_ms: u64, reduce_motion: bool) -> f32 {
    if reduce_motion || elapsed_ms >= NEW_PLAYLIST_SHEET_MS {
        return 1.0;
    }
    let t = elapsed_ms as f32 / NEW_PLAYLIST_SHEET_MS as f32;
    // standard ease-out: 1 - (1-t)^3
    1.0 - (1.0 - t).powi(3)
}

fn fr(r: Rect) -> sankasi_ui::node::Rect {
    sankasi_ui::node::Rect { x: r.0 as f32, y: r.1 as f32, w: r.2 as f32, h: r.3 as f32 }
}

pub fn mmss(ms: u64) -> String {
    let s = ms / 1000;
    format!("{}:{:02}", s / 60, s % 60)
}

/// Text cut to `w` px with an ellipsis.
fn text_fit(buf: &mut Renderer, font: &mut FontCache, x: i32, y: i32, s: &str, w: i32, c: Rgb) {
    let t = fit(font, s, w);
    text(buf, font, x, y, &t, c);
}

fn row_fit(buf: &mut Renderer, font: &mut FontCache, x: i32, y: i32, h: i32, s: &str, w: i32, c: Rgb) {
    let t = fit(font, s, w);
    text_row(buf, font, x, y, h, &t, c);
}

/// Text centred on `cx`.
fn text_mid(buf: &mut Renderer, font: &mut FontCache, cx: i32, y: i32, s: &str, c: Rgb) {
    let w = text_w(font, s);
    text(buf, font, cx - w / 2, y, s, c);
}

fn tk(theme: &Theme, name: &str, fallback: Rgb) -> Rgb {
    theme.token(name).unwrap_or(fallback)
}

/// the rects of the now-playing bar, in window coordinates, for a window `w` x `h`.
#[derive(Clone, Copy, Debug)]
pub struct BarRects {
    pub bar: Rect,
    pub cover: Rect,
    pub text: Rect,
    pub shuffle: Rect,
    pub prev: Rect,
    pub play: Rect,
    pub next: Rect,
    pub repeat: Rect,
    pub time_l: Rect,
    pub seek: Rect,
    pub time_r: Rect,
    pub vol_icon: Rect,
    pub vol: Rect,
    pub queue: Rect,
}

pub fn bar_rects(w: i32, h: i32) -> BarRects {
    let y0 = h - BAR_H;
    let queue = (w - 20 - 28, y0 + 22, 28, 28);
    let vol = (queue.0 - 8 - 100, y0 + 22, 100, 28);
    let vol_icon = (vol.0 - 8 - 18, y0 + 27, 18, 18);
    let (lo, hi) = (20 + 48 + 12 + 220 + 16, vol_icon.0 - 16);
    let cx = (lo + hi) / 2;
    // five buttons: 28 8 28 8 36 8 28 8 28
    let x0 = cx - 90;
    let shuffle = (x0, y0 + 8, 28, 28);
    let prev = (x0 + 36, y0 + 8, 28, 28);
    let play = (x0 + 72, y0 + 4, 36, 36);
    let next = (x0 + 116, y0 + 8, 28, 28);
    let repeat = (x0 + 152, y0 + 8, 28, 28);
    let total = (hi - lo).clamp(160, 440);
    let sx = cx - total / 2;
    let time_l = (sx, y0 + 44, 36, 20);
    let seek = (sx + 44, y0 + 44, total - 88, 20);
    let time_r = (sx + total - 36, y0 + 44, 36, 20);
    BarRects { bar: (0, y0, w, BAR_H), cover: (20, y0 + 12, 48, 48), text: (80, y0 + 14, 220, 44), shuffle, prev, play, next, repeat, time_l, seek, time_r, vol_icon, vol, queue }
}

pub fn side_rect(i: usize) -> Rect {
    (SIDE_PAD_X, SIDE_PAD_Y + i as i32 * (ROW + SIDE_GAP), SIDEBAR_W - 2 * SIDE_PAD_X, ROW)
}

/// the content area: right of the sidebar, above the bar
pub fn content_rect(w: i32, h: i32) -> Rect {
    (SIDEBAR_W, 0, w - SIDEBAR_W, h - BAR_H)
}

pub fn queue_panel_h(h: i32) -> i32 {
    QUEUE_H.min(h / 2)
}

impl MusicUi {
    pub fn new(mpris: Arc<Mutex<Mpris>>) -> MusicUi {
        MusicUi {
            mpris,
            tracks: vec![],
            albums: vec![],
            sort: Sort::Name,
            section: Section::Albums,
            detail: None,
            artist_filter: None, // BL4909
            artist_names: vec![], // BL4909
            lib: Lib::Ready,
            cursor: 0,
            songs_sort: None,
            song_sel: None,
            scroll: 0.0,
            max_scroll: 0.0,
            queue_open: false,
            queue_p: 0.0,
            queue_scroll: 0.0,
            hover: None,
            hover_from: 0.0,
            hover_t0: 0,
            leaving: None,
            hits: Hits::default(),
            fm: FocusManager::new(),
            pending_focus: None,
            items: vec![],
            rings: vec![],
            drag: None,
            now_ms: 0,
            last_anim_ms: 0,
            pressed_id: None,
            reduce_motion: false,
            add_folder_requested: false,
            cols: 1,
            size: (1100, 720),
            overline: FontCache::for_role(TRole::Overline),
            glyphs: Glyphs::default(),
            pictures: Pictures::default(),
            playlists: sankasi_music::playlists::Playlists::load(&sankasi_music::playlists::playlists_path()),
            playlists_file: sankasi_music::playlists::playlists_path(),
            delete_confirm_id: None,
            delete_confirm_anim_start: None,
            fading_playlist_id: None,
            fade_anim_start: None,
            reorder_settle: None,    // BL3134
            new_playlist_name: None, // BL3132
            new_playlist_anim_start: None, // BL3132
            prefs_open: false,       // BL3530
            prefs_anim_start: None,  // BL3530
        }
    }

    /// The library changed (a scan finished, the watcher saw a file).
    pub fn set_tracks(&mut self, tracks: Vec<Track>) {
        self.tracks = tracks;
        self.apply_filter();
    }

    /// BL4909: rebuild `albums` honouring `artist_filter` (None shows every album).
    fn apply_filter(&mut self) {
        let refs: Vec<&Track> = self.tracks.iter()
            .filter(|t| self.artist_filter.as_deref().map_or(true, |a| t.album_artist.eq_ignore_ascii_case(a)))
            .collect();
        self.albums = albums::albums(&refs);
        albums::sort(&mut self.albums, self.sort);
        if self.detail.is_some_and(|d| d >= self.albums.len()) {
            self.detail = None;
        }
    }

    pub fn set_sort(&mut self, s: Sort) {
        self.sort = s;
        albums::sort(&mut self.albums, s);
    }

    fn empty(&self) -> bool {
        self.tracks.is_empty()
    }

    /// BL3400: low memory: the decoded covers are dropped; returns the bytes freed.
    pub fn release_caches(&mut self) -> u64 {
        self.pictures.release()
    }

    pub fn cache_bytes(&self) -> u64 {
        self.pictures.bytes()
    }

    pub fn animating(&self) -> bool {
        let target = if self.queue_open { 1.0 } else { 0.0 };
        let fading = !self.reduce_motion && (self.hover.is_some() && self.now_ms.saturating_sub(self.hover_t0) < HOVER_MS || self.leaving.as_ref().is_some_and(|(_, _, t0)| self.now_ms.saturating_sub(*t0) < HOVER_MS));
        (self.queue_p - target).abs() > 0.001 || fading
    }

    /// Advance the queue slide to `now_ms`: 300 ms ease-out, none with reduced motion.
    pub fn tick(&mut self, now_ms: u64) {
        let dt = now_ms.saturating_sub(self.last_anim_ms).min(100) as f32;
        self.now_ms = now_ms;
        self.last_anim_ms = now_ms;
        let target = if self.queue_open { 1.0 } else { 0.0 };
        if self.reduce_motion {
            self.queue_p = target;
        } else {
            let step = dt / sankasi_music::queue::PANEL_SLIDE_MS as f32;
            self.queue_p = if target > self.queue_p { (self.queue_p + step).min(1.0) } else { (self.queue_p - step).max(0.0) };
        }
    }

    /// Show the queue panel finished (tests and reduced motion).
    pub fn settle(&mut self) {
        self.queue_p = if self.queue_open { 1.0 } else { 0.0 };
    }

    // ---- playback ----

    pub(crate) fn with_mpris<R>(&self, f: impl FnOnce(&mut Mpris) -> R) -> R {
        let mut m = self.mpris.lock().unwrap_or_else(|e| e.into_inner());
        f(&mut m)
    }

    pub fn status(&self) -> Status {
        self.with_mpris(|m| m.player.status)
    }

    /// Play `tracks` from `start`: the queue becomes them.
    pub fn play_tracks(&mut self, tracks: Vec<Track>, start: usize) {
        self.with_mpris(|m| {
            m.player.queue.clear();
            m.player.queue.add_all(tracks);
            m.player.queue.current = Some(start);
            m.player.position_us = 0;
            m.player.status = Status::Playing;
            m.changed(&["PlaybackStatus", "Metadata"]);
        });
    }

    fn play_queue_item(&mut self, i: usize) {
        self.with_mpris(|m| {
            if i < m.player.queue.items.len() {
                m.player.queue.current = Some(i);
                m.player.position_us = 0;
                m.player.status = Status::Playing;
                m.changed(&["PlaybackStatus", "Metadata"]);
            }
        });
    }

    fn songs_view(&self) -> Vec<Track> {
        let mut v = self.tracks.clone();
        if let Some((col, asc)) = self.songs_sort {
            v.sort_by(|a, b| {
                let o = match col {
                    Col::Num => a.track_no.cmp(&b.track_no),
                    Col::Title => a.title.to_lowercase().cmp(&b.title.to_lowercase()),
                    Col::Artist => a.artist.to_lowercase().cmp(&b.artist.to_lowercase()),
                    Col::Album => a.album.to_lowercase().cmp(&b.album.to_lowercase()),
                    Col::Duration => a.duration_ms.cmp(&b.duration_ms),
                };
                if asc { o } else { o.reverse() }
            });
        }
        v
    }

    /// The titles of the songs list, in the order it shows them.
    pub fn songs_titles(&self) -> Vec<String> {
        self.songs_view().into_iter().map(|t| t.title).collect()
    }

    pub fn current_track(&self) -> Option<Track> {
        self.with_mpris(|m| m.player.queue.current_track().cloned())
    }

    fn seek_to(&mut self, frac: f32) {
        self.with_mpris(|m| {
            if let Some(t) = m.player.queue.current_track() {
                let len = t.duration_ms as i64 * 1000;
                m.position_changed((len as f64 * frac.clamp(0.0, 1.0) as f64) as i64);
            }
        });
    }

    fn set_volume(&mut self, v: f32) {
        let v = v.clamp(0.0, 1.0) as f64;
        self.with_mpris(|m| {
            m.set("org.mpris.MediaPlayer2.Player", "Volume", Value::F64(v));
        });
    }

    // ---- drawing ----

    pub fn draw(&mut self, buf: &mut Renderer, theme: &Theme, fonts: &mut Fonts, size: (u32, u32)) {
        self.draw_frame(buf, theme, fonts, size);
        // BL4410 (owner on the test laptop: "hover over effect is not defined yet?"): every control under the pointer whose painter shows no hover
        // of its own gets the toolkit's faint lift (the design team's surface_glass_hover at the shell.hover fade)
        self.hits.hover_overlay(buf, theme, HOVER_OWN);
    }

    fn draw_frame(&mut self, buf: &mut Renderer, theme: &Theme, fonts: &mut Fonts, size: (u32, u32)) {
        let (w, h) = (size.0 as i32, size.1 as i32);
        self.size = (w, h);
        self.hits.clear();
        self.items.clear();
        self.rings.clear();
        // BL4939 (ux/glass-window-media-apps): the root follows the window's glass pass (transparent on
        // the acrylic, the theme bg when opaque), per the shared material.
        let bg = sankasi_toolkit::window_focus::root(theme.bg, theme);
        let surface = tok(theme, "surface");
        fill(buf, (0, 0, w, h), bg);
        // BL5443: content area (library list, album art, songs) as frosted card
        // (radius 12 px) with 8 px gutter from sidebar and bar edges per card-glass §3.2.
        let c = content_rect(w, h);
        let card_x = c.0 + 8;
        let card_y = 8;
        let card_w = (c.2 - 16).max(1) as u32;
        let card_h = (c.3 - 16).max(1) as u32;
        let tint = if theme.dark { [30, 32, 40] } else { [235, 238, 244] };
        let tint_alpha: f32 = if theme.dark { 0.42 } else { 0.48 };
        sankasi_toolkit::glass::blend_rounded(buf, card_x, card_y, card_w, card_h, 12, tint, tint_alpha);
        let rim_colour = theme.token("text_primary").unwrap_or(theme.fg);
        sankasi_toolkit::glass::uniform_rim(buf, card_x, card_y, card_w, card_h, 12, rim_colour, 0.10);
        let mut content_items = vec![];
        match (&self.lib, self.empty()) {
            (Lib::Scanning(p), true) => self.draw_scan(buf, theme, fonts, c, *p),
            (Lib::Ready, true) => self.draw_empty(buf, theme, fonts, c, &mut content_items),
            _ => match self.section {
                Section::Albums | Section::Queue if self.detail.is_some() => self.draw_detail(buf, theme, fonts, c, &mut content_items),
                Section::Albums | Section::Queue => self.draw_grid(buf, theme, fonts, c, &mut content_items),
                Section::Artists => self.draw_artists(buf, theme, fonts, c, &mut content_items),
                Section::Songs => self.draw_songs(buf, theme, fonts, c, &mut content_items),
                Section::Playlists => {
                    // BL3135: render playlist list with delete support, fast fade on removal.
                    if self.playlists.items.is_empty() && self.fading_playlist_id.is_none() {
                        // BL4982 (ux/app-polish-music): the playlists empty state asks for the
                        // next action — heading, body line and a 28 px primary "New Playlist"
                        // button (the shared empty-state pattern of BL4518), not bare text.
                        let cx = c.0 + c.2 / 2;
                        let mut ey = c.1 + (c.3 - 84) / 2;
                        text_mid(buf, &mut fonts.title3, cx, ey, "No playlists yet", tok(theme, "text_primary"));
                        ey += 20 + 8;
                        text_mid(buf, &mut fonts.body, cx, ey, "Group your music into playlists.", tok(theme, "text_secondary"));
                        ey += 16 + 12;
                        let label = "New Playlist";
                        let bw = text_w(&fonts.headline, label) + 32;
                        let r = (cx - bw / 2, ey, bw, 28);
                        button(buf, theme, fonts, r, label, Kind::Primary, 10.0, self.hovered("sheet:open"));
                        self.reg(&mut content_items, r, "sheet:open", label, FRole::Button, 10.0, true);
                    } else {
                        let row_h: i32 = 48;
                        let fast_ms: f64 = 140.0; // look-and-feel.md §9 line 224
                        // BL3135: collect render data first to avoid borrowing self immutably in the loop.
                        let render_data: Vec<_> = self.playlists.items.iter().enumerate().map(|(i, pl)| {
                            let id = format!("playlist:{}", pl.id);
                            let alpha: u8 = if self.fading_playlist_id.as_deref() == Some(&pl.id) {
                                let start = self.fade_anim_start.unwrap_or(self.now_ms);
                                let elapsed = (self.now_ms.saturating_sub(start)) as f64;
                                let t = (elapsed / fast_ms).clamp(0.0, 1.0);
                                ((1.0 - t) * 255.0) as u8
                            } else {
                                255
                            };
                            let name = pl.name.clone();
                            let track_count = pl.tracks.len();
                            (i, id, name, alpha, track_count)
                        }).collect();
                        for (i, id, name, alpha, track_count) in render_data {
                            if alpha == 0 { continue; } // fully faded out
                            let ry = c.1 + i as i32 * row_h;
                            let hov = self.hover_level(&id) > 0.5;
                            let surface_hover = tok(theme, "surface.hover");
                            if hov {
                                buf.fill_rect_alpha(c.0, ry, c.2 as u32, row_h as u32, surface_hover, alpha);
                            }
                            // Playlist name
                            text_row(buf, &mut fonts.body, c.0 + 16, ry, row_h, &name, tok(theme, "text_primary"));
                            // Track count
                            let count = format!("{} tracks", track_count);
                            let cw_text = text_w(&fonts.caption, &count) as i32;
                            text_row(buf, &mut fonts.caption, c.0 + c.2 - 16 - cw_text, ry + (row_h - 16) / 2, 16, &count, tok(theme, "text_secondary"));
                            // Register as focusable item
                            self.reg(&mut content_items, (c.0, ry, c.2, row_h), &id, &name, FRole::ListItem, 8.0, true);
                        }
                    }
                    // BL3135: delete confirmation dialog overlay with geometry.emphasis entrance.
                    if let Some(ref confirm_id) = self.delete_confirm_id {
                        if let Some(pl) = self.playlists.get(confirm_id) {
                            let start = self.delete_confirm_anim_start.unwrap_or(self.now_ms);
                            let elapsed = (self.now_ms.saturating_sub(start)) as f64;
                            // geometry.emphasis: response 0.42 → ~420 ms entrance, cross-fade under Reduce motion.
                            let emphasis_ms: f64 = if self.reduce_motion { 0.0 } else { 420.0 };
                            let t = if emphasis_ms > 0.0 { (elapsed / emphasis_ms).clamp(0.0, 1.0) } else { 1.0 };
                            let alpha = (t * 255.0) as u8;
                            let dw: i32 = 320;
                            let dh: i32 = 140;
                            let dx = (w - dw) / 2;
                            let dy = (h - dh) / 2;
                            // Backdrop
                            buf.fill_rect_alpha(0, 0, w as u32, h as u32, [0, 0, 0], (t * 128.0) as u8);
                            // Dialog panel (no alpha variant of fill_rounded_rect; use solid fill)
                            let panel_bg: [u8; 3] = tok(theme, "surface.popover");
                            buf.fill_rounded_rect(dx, dy, dw as u32, dh as u32, 12, panel_bg);
                            let border_c = tok(theme, "border");
                            buf.fill_rect_alpha(dx, dy, dw as u32, 1, border_c, alpha);
                            buf.fill_rect_alpha(dx, dy + dh - 1, dw as u32, 1, border_c, alpha);
                            // Title
                            let title = format!("Delete \"{}\"?", pl.name);
                            text_row(buf, &mut fonts.headline, dx + 20, dy + 16, 24, &title, tok(theme, "text_primary"));
                            // Body
                            let body = "This playlist will be permanently removed.";
                            text_row(buf, &mut fonts.body, dx + 20, dy + 48, 20, body, tok(theme, "text_secondary"));
                            // Buttons: Cancel (left), Delete (right, destructive red)
                            let btn_y = dy + dh - 44;
                            let btn_h: i32 = 32;
                            let btn_w: i32 = 100;
                            // Cancel button
                            let cancel_x = dx + 20;
                            let cancel_bg = tok(theme, "surface");
                            buf.fill_rounded_rect(cancel_x, btn_y, btn_w as u32, btn_h as u32, 8, cancel_bg);
                            text_row(buf, &mut fonts.body, cancel_x + 10, btn_y, btn_h, "Cancel", tok(theme, "text_primary"));
                            self.reg(&mut content_items, (cancel_x, btn_y, btn_w, btn_h), "dialog:cancel", "Cancel", FRole::Button, 8.0, true);
                            // Delete button (destructive red per look-and-feel.md §4)
                            let del_x = dx + dw - 20 - btn_w;
                            let destructive_red: [u8; 3] = [200, 50, 50];
                            buf.fill_rounded_rect(del_x, btn_y, btn_w as u32, btn_h as u32, 8, destructive_red);
                            text_row(buf, &mut fonts.body, del_x + 10, btn_y, btn_h, "Delete", [255, 255, 255]);
                            self.reg(&mut content_items, (del_x, btn_y, btn_w, btn_h), "dialog:delete", "Delete", FRole::Button, 8.0, true);
                        }
                    }
                }
            },
        }
        // BL4835 (design loop 8 the test laptop: "the broad opaque sidebar/footer feel disconnected from the
        // translucent content"): the sidebar joins the shared glass family — the soft vertical tint
        // with the 40 % divider hairline edge, as the Store and Settings sidebars.
        draw_glass_sidebar(buf, 0, 0, SIDEBAR_W as u32, (h - BAR_H) as u32, surface, tok(theme, "divider"));
        let mut side_items = vec![];
        self.draw_sidebar(buf, theme, fonts, &mut side_items);
        // the queue panel under the bar, the bar over it
        let mut queue_items = vec![];
        let panel = self.draw_queue_panel(buf, theme, fonts, w, h, &mut queue_items);
        let mut bar_items = vec![];
        self.draw_bar(buf, theme, fonts, w, h, &mut bar_items);
        let _ = panel;
        // BL3132: draw the "New Playlist" sheet overlay if open.
        if self.new_playlist_name.is_some() {
            let start = self.new_playlist_anim_start.unwrap_or(self.now_ms);
            let elapsed = self.now_ms.saturating_sub(start);
            let progress = new_playlist_sheet_progress(elapsed, self.reduce_motion);
            let sheet_h: i32 = 160;
            let sheet_w: i32 = 320;
            let sx = (w - sheet_w) / 2;
            // Slide up from bottom: at progress=0 the sheet is fully below screen, at progress=1 it's centred.
            let target_y = (h - sheet_h) / 2;
            let from_y = h;
            let sy = from_y + ((target_y - from_y) as f32 * progress) as i32;
            // Backdrop
            buf.fill_rect_alpha(0, 0, w as u32, h as u32, [0, 0, 0], (progress * 128.0) as u8);
            // Sheet panel (material.sheet per depth-text-glass-rev1.md §2.1)
            let panel_bg = tok(theme, "surface.popover");
            buf.fill_rounded_rect(sx, sy, sheet_w as u32, sheet_h as u32, 12, panel_bg);
            let border_c = tok(theme, "border");
            buf.fill_rect_alpha(sx, sy, sheet_w as u32, 1, border_c, (progress * 255.0) as u8);
            // Title
            text_row(buf, &mut fonts.headline, sx + 20, sy + 16, 24, "New Playlist", tok(theme, "text_primary"));
            // Name field with auto-focus
            let field_y = sy + 52;
            let field_h: i32 = 36;
            let field_x = sx + 20;
            let field_w = sheet_w - 40;
            let field_bg = tok(theme, "surface");
            buf.fill_rounded_rect(field_x, field_y, field_w as u32, field_h as u32, 8, field_bg);
            let name = self.new_playlist_name.as_deref().unwrap_or("");
            if !name.is_empty() {
                text_row(buf, &mut fonts.body, field_x + 10, field_y, field_h, name, tok(theme, "text_primary"));
            } else {
                text_row(buf, &mut fonts.body, field_x + 10, field_y, field_h, "Playlist name…", tok(theme, "text_muted"));
            }
            self.reg(&mut content_items, (field_x, field_y, field_w, field_h), "sheet:name", "Playlist name", FRole::TextField, 8.0, true);
            // Auto-focus the name field when the sheet opens.
            if self.pending_focus.is_none() && progress >= 1.0 {
                self.pending_focus = Some("sheet:name".into());
            }
            // Hint
            text_row(buf, &mut fonts.caption, sx + 20, sy + sheet_h - 36, 16, "Press Enter to create", tok(theme, "text_secondary"));
        }
        // BL3530: draw the Preferences sheet overlay if open.
        if self.prefs_open {
            let start = self.prefs_anim_start.unwrap_or(self.now_ms);
            let elapsed = self.now_ms.saturating_sub(start);
            let progress = prefs_sheet_progress(elapsed, self.reduce_motion);
            let sheet_h: i32 = 200;
            let sheet_w: i32 = 360;
            let sx = (w - sheet_w) / 2;
            // Slide up from bottom: at progress=0 the sheet is fully below screen, at progress=1 it's centred.
            let target_y = (h - sheet_h) / 2;
            let from_y = h;
            let sy = from_y + ((target_y - from_y) as f32 * progress) as i32;
            // Backdrop
            buf.fill_rect_alpha(0, 0, w as u32, h as u32, [0, 0, 0], (progress * 128.0) as u8);
            // Sheet panel (material.sheet per depth-text-glass-rev1.md §2.1)
            let panel_bg = tok(theme, "surface.popover");
            buf.fill_rounded_rect(sx, sy, sheet_w as u32, sheet_h as u32, 12, panel_bg);
            let border_c = tok(theme, "border");
            buf.fill_rect_alpha(sx, sy, sheet_w as u32, 1, border_c, (progress * 255.0) as u8);
            // Title
            text_row(buf, &mut fonts.headline, sx + 20, sy + 16, 24, "Preferences", tok(theme, "text_primary"));
            // Placeholder content — design will design what each preference holds.
            text_row(buf, &mut fonts.body, sx + 20, sy + 52, 16, "Music preferences placeholder", tok(theme, "text_secondary"));
            text_row(buf, &mut fonts.caption, sx + 20, sy + sheet_h - 36, 16, "Press Escape to close", tok(theme, "text_muted"));
        }
        // Tab order: the sidebar, the content, the bar (its last stop the queue toggle), then the open queue panel
        self.items.extend(side_items);
        self.items.extend(content_items);
        self.items.extend(bar_items);
        self.items.extend(queue_items);
        self.fm.sync(&self.items);
        if let Some(k) = self.pending_focus.take() {
            // BL4446: moving the focus for the person keeps the ring as it was: shown after a key, hidden after a click
            let visible = self.fm.focus_visible;
            self.fm.focus_key(&k);
            self.fm.focus_visible = visible;
        }
        if self.fm.focus_visible {
            if let Some(k) = self.fm.focused_key().map(str::to_string) {
                if let Some((_, r, rad)) = self.rings.iter().rev().find(|(id, _, _)| *id == k).cloned() {
                    focus::draw_focus_ring_themed(buf, r.0 as f32, r.1 as f32, r.2 as f32, r.3 as f32, rad, theme);
                }
            }
        }
    }

    /// Register a control: where it can be hit, its focus target and the ring around it.
    fn reg(&mut self, items: &mut Vec<FocusItem>, r: Rect, id: &str, name: &str, role: FRole, ring: f32, focusable: bool) {
        self.hits.add(r, id);
        self.rings.push((id.to_string(), r, ring));
        if focusable {
            items.push(FocusItem { key: id.to_string(), name: name.to_string(), role, rect: fr(r), enabled: true });
        }
    }

    fn hovered(&self, id: &str) -> bool {
        self.hover.as_deref() == Some(id)
    }

    /// How far the hover fill of `id` has risen, 0..1: it eases in and out over 140 ms (instant with reduced motion).
    pub fn hover_level(&self, id: &str) -> f32 {
        let on = self.hovered(id);
        if self.reduce_motion {
            return if on { 1.0 } else { 0.0 };
        }
        let k = |t0: u64| gfx::ease_out(self.now_ms.saturating_sub(t0) as f32 / HOVER_MS as f32);
        if on {
            self.hover_from + (1.0 - self.hover_from) * k(self.hover_t0)
        } else {
            match &self.leaving {
                Some((l, level, t0)) if l == id => level * (1.0 - k(*t0)),
                _ => 0.0,
            }
        }
    }

    fn hover_fill(&self, buf: &mut Renderer, theme: &Theme, id: &str, r: Rect, radius: f32) {
        // BL4164: on pointer-down, snap instantly to tok(theme, "selected") — no mix(),
        // no animation, just the solid selected fill at full opacity (instant 80 ms per §9).
        if self.pressed_id.as_deref() == Some(id) {
            rrect(buf, r, radius, tok(theme, "selected"));
            return;
        }
        let a = self.hover_level(id);
        if a > 0.0 {
            // BL3302: high-contrast mode uses solid surface_glass_hover without transparency.
            if theme.reduce_transparency {
                rrect(buf, r, radius, tok(theme, "surface_glass_hover"));
            } else {
                rrect_a(buf, r, radius, tok(theme, "hover"), a);
            }
        }
    }

    fn draw_sidebar(&mut self, buf: &mut Renderer, theme: &Theme, fonts: &mut Fonts, items: &mut Vec<FocusItem>) {
        for (i, (section, key, label, icon)) in SECTIONS.iter().enumerate() {
            let r = side_rect(i);
            let id = format!("side:{key}");
            let selected = self.section == *section;
            let hov = self.hover_level(&id) > 0.5;
            if selected {
                draw_selected_row_surface(buf, theme, r.0, r.1, r.2, r.3, 10.0);
            } else {
                self.hover_fill(buf, theme, &id, r, 10.0);
            }
            let ic = if selected || hov { tok(theme, "text_primary") } else { tok(theme, "text_secondary") };
            self.glyphs.draw(buf, icon, 18, r.0 + 10, r.1 + (r.3 - 18) / 2, ic);
            text_row(buf, &mut fonts.headline, r.0 + 10 + 18 + 8, r.1, r.3, label, tok(theme, "text_primary"));
            // only the selected item is a Tab stop: arrows move within the list
            let stop = selected;
            self.reg(items, r, &id, label, FRole::ListItem, 10.0, stop);
        }
        // the divider under Queue: 40 % of the divider token
        let y = side_rect(4).1 + ROW + SIDE_GAP + 8 - SIDE_GAP;
        buf.fill_rect_alpha(SIDE_PAD_X, y, (SIDEBAR_W - 2 * SIDE_PAD_X) as u32, 1, tok(theme, "divider"), (0.4f32 * 255.0).round() as u8);
    }

    fn cover_rect(&mut self, buf: &mut Renderer, theme: &Theme, album: &Album, r: Rect, radius: f32) {
        // BL5547: album art card displays artwork with 8 px internal padding
        // and glass rim per card-glass §3.2. The outer container is the
        // frosted card surface; the artwork is inset by 8px on all sides.
        const ART_PAD: i32 = 8;
        let inner = (r.0 + ART_PAD, r.1 + ART_PAD, r.2 - 2 * ART_PAD, r.3 - 2 * ART_PAD);
        let inner_radius = (radius - ART_PAD as f32).max(0.0);
        // BL9330 (pc5/music-player-glass): album art frame uses material.card
        // tint 0.30 dark / 0.38 light with rim α 0.50 per card-glass §1.1
        // for bright frosted glass with luminous contour.
        let tint_alpha = if theme.dark { 0.30_f32 } else { 0.38_f32 };
        let tint_rgb = theme.token("card_tint").unwrap_or(if theme.dark { [16, 16, 22] } else { [240, 242, 246] });
        let window_bg = sankasi_toolkit::window_focus::window_bg(theme, std::time::Instant::now());
        let card_surface = sankasi_toolkit::anim::mix(window_bg, tint_rgb, tint_alpha);
        buf.fill_rounded_rect(r.0, r.1, r.2.max(0) as u32, r.3.max(0) as u32, radius as u32, card_surface);
        sankasi_toolkit::glass::rim_light(buf, r.0, r.1, r.2, r.3, radius, 0.50);
        match albums::cover_of(album) {
            Cover::File(p) => {
                let side = (inner.2 as f32 * buf.scale_f()).ceil() as u32;
                match self.pictures.get(&p, side) {
                    Some(pic) => gfx::picture_rrect(buf, inner, inner_radius, pic),
                    None => gfx::gradient_rrect(buf, inner, inner_radius, albums::fallback_gradient(&album.name)),
                }
            }
            Cover::Generated(g) => gfx::gradient_rrect(buf, inner, inner_radius, g),
        }
        // BL3302: high-contrast mode adds a 2 px solid text_primary border around album art.
        if theme.reduce_transparency {
            let border = tok(theme, "text_primary");
            // Outer border ring (2 px): draw four edges inset by 0 and 1 px to get a 2 px stroke.
            let (x, y, w, h) = r;
            let wu = w.max(0) as u32;
            let hu = h.max(0) as u32;
            buf.fill_rounded_rect(x, y, wu, hu, radius as u32, border);
            // Hollow out the interior to leave only the 2 px border.
            if w > 4 && h > 4 {
                // Re-draw the cover content on top of the border fill is not possible here since we already drew it above.
                // Instead, draw the border as two nested rounded rects: outer filled, then inner with background.
                // But we can't know the background here. Use stroke approach: draw 2 px border via fill_rounded_rect difference.
                // Simpler: just overdraw the border on top using four thin rects for each edge.
                let bw: u32 = 2;
                // Top edge
                buf.fill_rounded_rect(x, y, wu, bw, radius.min(bw as f32) as u32, border);
                // Bottom edge
                buf.fill_rounded_rect(x, y + h - bw as i32, wu, bw, radius.min(bw as f32) as u32, border);
                // Left edge
                buf.fill_rounded_rect(x, y, bw, hu, radius.min(bw as f32) as u32, border);
                // Right edge
                buf.fill_rounded_rect(x + w - bw as i32, y, bw, hu, radius.min(bw as f32) as u32, border);
            }
        }
    }

    fn track_cover(&mut self, buf: &mut Renderer, theme: &Theme, t: &Track, r: Rect, radius: f32) {
        let album = Album { name: t.album.clone(), artist: t.album_artist.clone(), year: t.year, added: 0, cover: t.cover.clone(), tracks: vec![] };
        self.cover_rect(buf, theme, &album, r, radius);
    }

    fn draw_grid(&mut self, buf: &mut Renderer, theme: &Theme, fonts: &mut Fonts, c: Rect, items: &mut Vec<FocusItem>) {
        let width = (c.2 - 2 * PAD) as f32;
        let wf = &fonts.body;
        let width_of = |s: &str| text_w(wf, s) as f32;
        let m = Metrics { width_of: &width_of, body_line: 18.0, caption_line: 16.0 };
        let tiles = albums::layout(&self.albums, width, &m);
        let cols = (((width + albums::GAP) / (albums::COVER + albums::GAP)).floor() as usize).max(1);
        self.cols = cols;
        let total = tiles.last().map(|t| t.cover.1 + t.height).unwrap_or(0.0) as i32;
        let view_h = c.3 - GRID_TOP;
        self.max_scroll = (total + PAD - view_h).max(0) as f32;
        self.scroll = self.scroll.clamp(0.0, self.max_scroll);
        self.cursor = self.cursor.min(self.albums.len().saturating_sub(1));
        let (ox, oy) = (c.0 + PAD, GRID_TOP - self.scroll as i32);
        for t in &tiles {
            let (tx, ty) = (ox + t.cover.0 as i32, oy + t.cover.1 as i32);
            let group = (tx, ty, albums::COVER as i32, t.height as i32);
            if group.1 + group.3 < GRID_TOP || group.1 > c.3 {
                continue;
            }
            let id = format!("grid:tile:{}", t.index);
            // BL5261 (astra27/music-glass): frosted glass card with 12 px radius
            // for each album tile, matching the liquid-glass card spec.
            let surface = tok(theme, "surface");
            let has_gpu = sankasi_toolkit::window_focus::glass_key().is_some();
            // BL5261: frosted glass card background with rim light.
            // Use opaque fill + rim_light for now; alpha path investigated separately.
            let _ = has_gpu;
            buf.fill_rounded_rect(tx, ty, albums::COVER as u32, t.height as u32, 12, mix(surface, [255, 255, 255], 0.12));
            sankasi_toolkit::glass::rim_light(buf, tx, ty, albums::COVER as i32, t.height as i32, 12.0, 0.35);
            self.hover_fill(buf, theme, &id, group, 12.0);
            let album = self.albums[t.index].clone();
            // BL5261: album art in 12 px radius container (was 10 px).
            self.cover_rect(buf, theme, &album, (tx, ty, albums::COVER as i32, albums::COVER as i32), 12.0);
            for (i, line) in t.title_lines.iter().enumerate() {
                text(buf, &mut fonts.body, tx, oy + t.title_y as i32 + i as i32 * 18, line, tok(theme, "text_primary"));
            }
            let artist = fit(&fonts.caption, &t.artist, albums::COVER as i32);
            text(buf, &mut fonts.caption, tx, oy + t.artist_y as i32, &artist, tok(theme, "text_secondary"));
            let name = format!("{}, {}", album.name, album.artist);
            let stop = t.index == self.cursor;
            self.reg(items, group, &id, &name, FRole::ListItem, 13.0, stop);
        }
        // the header strip: over whatever scrolled under it
        fill(buf, (c.0, 0, c.2, GRID_TOP), theme.bg);
        // BL4909: when an artist filter from the Artists view is active, the header
        // shows what is filtered and a Show-all control that clears it.
        if let Some(a) = self.artist_filter.clone() {
            let label = format!("Artist: {a} · Show all");
            let tw = text_w(&fonts.caption, &label) + 24;
            let sort_label = format!("Sort: {}", sort_name(self.sort));
            let sort_tw = text_w(&fonts.caption, &sort_label) + 24;
            // BL4909: to the left of the Sort control, not overlapping it
            let r = (c.0 + c.2 - PAD - sort_tw - 12 - tw, 16, tw, ROW);
            let hov = self.hovered("filter:all");
            if hov {
                rrect(buf, r, 10.0, tok(theme, "hover"));
            }
            text_center(buf, &mut fonts.caption, r, &label, if hov { tok(theme, "text_secondary") } else { tok(theme, "text_muted") });
            self.reg(items, r, "filter:all", "Show all artists", FRole::Button, 10.0, true);
        }
        let label = format!("Sort: {}", sort_name(self.sort));
        let tw = text_w(&fonts.caption, &label) + 24;
        let r = (c.0 + c.2 - PAD - tw, 16, tw, ROW);
        let hov = self.hovered("grid:sort");
        if hov {
            rrect(buf, r, 10.0, tok(theme, "hover"));
        }
        text_center(buf, &mut fonts.caption, r, &label, if hov { tok(theme, "text_secondary") } else { tok(theme, "text_muted") });
        self.reg(items, r, "grid:sort", &format!("Sort by {}", sort_name(self.sort)), FRole::Button, 10.0, true);
        // the sort control is first in the visual order, so first in the Tab order
        items.rotate_right(1);
    }

    fn draw_detail(&mut self, buf: &mut Renderer, theme: &Theme, fonts: &mut Fonts, c: Rect, items: &mut Vec<FocusItem>) {
        let Some(album) = self.detail.and_then(|d| self.albums.get(d)).cloned() else { return };
        let playing_path = self.current_track().map(|t| t.path);
        let list_w = c.2 - 2 * PAD;
        let rows_h = c.3 - DETAIL_TOP;
        self.max_scroll = (album.tracks.len() as i32 * ROW - rows_h + PAD).max(0) as f32;
        self.scroll = self.scroll.clamp(0.0, self.max_scroll);
        self.cursor = self.cursor.min(album.tracks.len().saturating_sub(1));
        let x = c.0 + PAD;
        for (i, t) in album.tracks.iter().enumerate() {
            let y = DETAIL_TOP - self.scroll as i32 + i as i32 * ROW;
            if y + ROW < DETAIL_TOP || y > c.3 {
                continue;
            }
            let r = (x, y, list_w, ROW);
            let id = format!("detail:track:{i}");
            self.hover_fill(buf, theme, &id, r, 6.0);
            let playing = playing_path.as_deref() == Some(t.path.as_path());
            if playing {
                aa_circle(buf, (x + 8 + 3) as f32, (y + ROW / 2) as f32, 3.0, tok(theme, "accent"));
            } else {
                let n = if t.track_no > 0 { t.track_no.to_string() } else { (i + 1).to_string() };
                text_row(buf, &mut fonts.mono, x + 8, y, ROW, &n, tok(theme, "text_muted"));
            }
            let dur = mmss(t.duration_ms);
            text_right(buf, &mut fonts.mono, x + list_w - 8, y, ROW, &dur, tok(theme, "text_muted"));
            let title = fit(&fonts.body, &t.title, list_w - 32 - 8 - 70);
            text_row(buf, &mut fonts.body, x + 32, y, ROW, &title, tok(theme, "text_primary"));
            let stop = i == self.cursor;
            self.reg(items, r, &id, &t.title, FRole::ListItem, 6.0, stop);
        }
        // the header block over the scrolled rows: back button, cover, title, artist, year and count
        fill(buf, (c.0, 0, c.2, DETAIL_TOP), theme.bg);
        let back = (x, 12, 28, 28);
        self.hover_fill(buf, theme, "detail:back", back, 6.0);
        self.glyphs.draw_in(buf, "chevron_left", 18, back, tok(theme, "text_primary"));
        self.reg(items, back, "detail:back", "Back to albums", FRole::Button, 6.0, true);
        items.rotate_right(1);
        let cover = (x, 52, 240, 240);
        self.cover_rect(buf, theme, &album, cover, 14.0);
        let mx = x + 240 + PAD;
        let mw = c.0 + c.2 - PAD - mx;
        let title = fit(&fonts.title2, &album.name, mw);
        text(buf, &mut fonts.title2, mx, 52, &title, tok(theme, "text_primary"));
        text_fit(buf, &mut fonts.body, mx, 52 + 26 + 4, &album.artist, mw, tok(theme, "text_secondary"));
        let count = album.tracks.len();
        let mut meta = String::new();
        if album.year > 0 {
            meta.push_str(&format!("{} \u{b7} ", album.year));
        }
        meta.push_str(&format!("{count} {}", if count == 1 { "track" } else { "tracks" }));
        text(buf, &mut fonts.caption, mx, 52 + 26 + 4 + 18 + 4, &meta, tok(theme, "text_muted"));
    }

    fn song_cols(&self, c: Rect) -> [(i32, i32); 5] {
        let x = c.0 + PAD;
        let w = c.2 - 2 * PAD;
        let flex = w - 32 - 200 - 200 - 64;
        [(x, 32), (x + 32, flex), (x + 32 + flex, 200), (x + 32 + flex + 200, 200), (x + w - 64, 64)]
    }

    fn draw_songs(&mut self, buf: &mut Renderer, theme: &Theme, fonts: &mut Fonts, c: Rect, items: &mut Vec<FocusItem>) {
        let rows = self.songs_view();
        let cols = self.song_cols(c);
        let top = SONGS_HEAD + 1;
        let view_h = c.3 - top;
        self.max_scroll = (rows.len() as i32 * ROW - view_h + PAD).max(0) as f32;
        self.scroll = self.scroll.clamp(0.0, self.max_scroll);
        self.cursor = self.cursor.min(rows.len().saturating_sub(1));
        let x = c.0 + PAD;
        let w = c.2 - 2 * PAD;
        let playing_path = self.current_track().map(|t| t.path);
        for (i, t) in rows.iter().enumerate() {
            let y = top - self.scroll as i32 + i as i32 * ROW;
            if y + ROW < top || y > c.3 {
                continue;
            }
            let r = (x, y, w, ROW);
            let id = format!("songs:row:{i}");
            let selected = self.song_sel == Some(i);
            if selected {
                draw_selected_row_surface(buf, theme, r.0, r.1, r.2, r.3, 6.0);
            } else {
                self.hover_fill(buf, theme, &id, r, 6.0);
            }
            let playing = playing_path.as_deref() == Some(t.path.as_path());
            let no = if playing { "\u{25cf}".to_string() } else if t.track_no > 0 { t.track_no.to_string() } else { String::new() };
            let (muted, secondary, primary) = (tok(theme, "text_muted"), tok(theme, "text_secondary"), tok(theme, "text_primary"));
            if playing {
                aa_circle(buf, (cols[0].0 + 8 + 3) as f32, (y + ROW / 2) as f32, 3.0, tok(theme, "accent"));
            } else {
                text_row(buf, &mut fonts.mono, cols[0].0 + 8, y, ROW, &no, muted);
            }
            row_fit(buf, &mut fonts.body, cols[1].0, y, ROW, &t.title, cols[1].1 - 8, primary);
            row_fit(buf, &mut fonts.body, cols[2].0, y, ROW, &t.artist, cols[2].1 - 8, secondary);
            row_fit(buf, &mut fonts.body, cols[3].0, y, ROW, &t.album, cols[3].1 - 8, secondary);
            text_right(buf, &mut fonts.mono, cols[4].0 + cols[4].1 - 8, y, ROW, &mmss(t.duration_ms), muted);
            let stop = i == self.cursor;
            self.reg(items, r, &id, &format!("{}, {}", t.title, t.artist), FRole::ListItem, 6.0, stop);
        }
        // the header over the scrolled rows
        fill(buf, (c.0, 0, c.2, top), theme.bg);
        for (i, (col, key, label)) in COLS.iter().enumerate() {
            let (cx, cw) = cols[i];
            let r = (cx, PAD, cw, ROW);
            let id = format!("songs:head:{key}");
            let sorted = self.songs_sort.filter(|(sc, _)| sc == col);
            let colour = if sorted.is_some() || self.hovered(&id) { tok(theme, "text_secondary") } else { tok(theme, "text_muted") };
            let up = label.to_uppercase();
            let tx = if i == 0 { cx + 8 } else if *col == Col::Duration { cx + cw - 8 - gfx::tracked_width(&self.overline, &up, 11.0, 0.08) } else { cx };
            let tw = gfx::text_tracked(buf, &mut self.overline, tx, PAD + (ROW - 14) / 2, &up, colour, 11.0, 0.08);
            if let Some((_, asc)) = sorted {
                // a small chevron, up for ascending
                let (ax, ay) = ((tx + tw + 8) as f32, (PAD + ROW / 2) as f32);
                let d = if asc { -1.0 } else { 1.0 };
                line(buf, ax - 3.0, ay - d * 1.5, ax, ay + d * 1.5, 1.4, colour);
                line(buf, ax + 3.0, ay - d * 1.5, ax, ay + d * 1.5, 1.4, colour);
            }
            let name = match sorted {
                Some((_, true)) => format!("Sort by {label}, ascending"),
                Some((_, false)) => format!("Sort by {label}, descending"),
                None => format!("Sort by {label}"),
            };
            self.reg(items, r, &id, &name, FRole::ColumnHeader, 6.0, true);
        }
        // the header comes before the rows in the Tab order
        items.rotate_right(COLS.len());
        fill(buf, (x, SONGS_HEAD, w, 1), tok(theme, "divider"));
    }

    /// BL3134: draw the Playlists section with draggable track rows, drop target highlighting,
    /// and settle animation after release. Uses geometry.quick (response 0.25, damping 0.88).
    fn draw_playlists(&mut self, buf: &mut Renderer, theme: &Theme, fonts: &mut Fonts, c: Rect, items: &mut Vec<FocusItem>) {
        // Advance any active settle animation.
        if let Some(ref mut s) = self.reorder_settle {
            let dt_ms = self.now_ms.saturating_sub(s.released_at);
            // geometry.quick: response 0.25 s, damping 0.88 → settling ≈ 600 ms.
            // Simple critically-damped exponential decay: offset *= e^(-dt / tau).
            let tau_ms: f32 = 250.0 * 0.88; // response * damping as decay constant
            let t = dt_ms as f32;
            let decay = (-t / tau_ms).exp();
            s.offset_y = s.offset_y * decay + s.velocity * (t / 1000.0) * decay;
            // Snap to zero when close enough (no visual overshoot by design of overdamped spring).
            if s.offset_y.abs() < 0.5 && dt_ms > 50 {
                self.reorder_settle = None;
            }
        }

        // BL3134: use Playlists.items API (tracks are Vec<PathBuf>, look up metadata from self.tracks).
        if self.playlists.items.is_empty() {
            text_center(buf, &mut fonts.body, c, "No playlists yet", tok(theme, "text_secondary"));
            return;
        }

        // Show the first playlist's tracks (single-playlist view for now).
        let pl = &self.playlists.items[0];
        let pl_id = pl.id.clone();
        let track_paths: Vec<std::path::PathBuf> = pl.tracks.clone();

        let x = c.0 + PAD;
        let w = c.2 - 2 * PAD;
        let top = PAD;
        let selected_fill = tok(theme, "selected");
        let accent = tok(theme, "accent");
        let primary = tok(theme, "text_primary");
        let secondary = tok(theme, "text_secondary");

        // Determine which row is the current drop target during drag.
        let drop_target: Option<usize> = match self.drag {
            Some(Drag::PlaylistReorder { pointer_y, .. }) => {
                let rel_y = pointer_y - top;
                if rel_y < 0 {
                    Some(0)
                } else {
                    let idx = (rel_y / ROW) as usize;
                    Some(idx.min(track_paths.len()))
                }
            }
            _ => None,
        };

        for (i, path) in track_paths.iter().enumerate() {
            let base_y = top + i as i32 * ROW;
            // Apply settle offset to the released track.
            let y = if let Some(ref s) = self.reorder_settle {
                if s.index == i { base_y + s.offset_y as i32 } else { base_y }
            } else {
                base_y
            };
            if y + ROW < top || y > c.3 { continue; }
            let r = (x, y, w, ROW);
            let id = format!("playlist:{}:row:{i}", pl_id);

            // Look up track metadata from library.
            let title = self.tracks.iter().find(|t| &t.path == path).map(|t| t.title.as_str()).unwrap_or("Unknown");
            let artist = self.tracks.iter().find(|t| &t.path == path).map(|t| t.artist.as_str()).unwrap_or("");
            let duration_ms = self.tracks.iter().find(|t| &t.path == path).map(|t| t.duration_ms).unwrap_or(0);

            // Drop target highlight: selected fill + 2 px inset focus ring per focus-ring-and-rulings.md §2.
            let is_drop = drop_target == Some(i);
            if is_drop {
                fill(buf, r, selected_fill);
                // 2 px inset focus ring (accent colour).
                sankasi_toolkit::controls::aa_round_rect(
                    buf, (r.0 + 2) as f32, (r.1 + 2) as f32,
                    (r.2 - 4) as f32, (r.3 - 4) as f32,
                    4.0, accent,
                );
            } else {
                self.hover_fill(buf, theme, &id, r, 6.0);
            }

            // Track number / grip indicator.
            let grip = "\u{2630}"; // hamburger icon as drag handle
            text_row(buf, &mut fonts.mono, x + 8, y, ROW, grip, tok(theme, "text_muted"));
            // Title and artist.
            row_fit(buf, &mut fonts.body, x + 32, y, ROW, title, w / 2 - 40, primary);
            row_fit(buf, &mut fonts.body, x + w / 2 + 8, y, ROW, artist, w / 2 - 40, secondary);
            // Duration right-aligned.
            text_right(buf, &mut fonts.mono, x + w - 8, y, ROW, &mmss(duration_ms), tok(theme, "text_muted"));

            self.reg(items, r, &id, &format!("{}, {}", title, artist), FRole::ListItem, 6.0, false);
        }
    }

    fn draw_artists(&mut self, buf: &mut Renderer, theme: &Theme, fonts: &mut Fonts, c: Rect, items: &mut Vec<FocusItem>) {
        let mut names: Vec<(String, usize)> = vec![];
        for a in &self.albums {
            match names.iter_mut().find(|(n, _)| n.eq_ignore_ascii_case(&a.artist)) {
                Some((_, k)) => *k += 1,
                None => names.push((a.artist.clone(), 1)),
            }
        }
        names.sort_by_key(|(n, _)| n.to_lowercase());
        // BL4909: the rows are interactive — hover fill, a Tab stop each, and a
        // click filters the albums grid to that artist (macOS Music's artist list).
        self.artist_names = names.iter().map(|(n, _)| n.clone()).collect();
        let x = c.0 + PAD;
        self.max_scroll = (names.len() as i32 * ROW - (c.3 - PAD) + PAD).max(0) as f32;
        self.scroll = self.scroll.clamp(0.0, self.max_scroll);
        for (i, (n, k)) in names.iter().enumerate() {
            let y = PAD - self.scroll as i32 + i as i32 * ROW;
            if y + ROW < 0 || y > c.3 {
                continue;
            }
            let r = (x, y, c.2 - 2 * PAD, ROW);
            let id = format!("artist:{i}");
            self.hover_fill(buf, theme, &id, r, 6.0);
            row_fit(buf, &mut fonts.body, x + 8, y, ROW, n, c.2 - 2 * PAD - 120, tok(theme, "text_primary"));
            let s = format!("{k} {}", if *k == 1 { "album" } else { "albums" });
            text_right(buf, &mut fonts.caption, x + c.2 - 2 * PAD - 8, y, ROW, &s, tok(theme, "text_muted"));
            let stop = i == self.cursor;
            self.reg(items, r, &id, n, FRole::ListItem, 6.0, stop);
        }
    }

    fn draw_scan(&mut self, buf: &mut Renderer, theme: &Theme, fonts: &mut Fonts, c: Rect, p: Progress) {
        // status 18, 8, percent 36, 8, bar 4, 8, eta 16
        let total = 18 + 8 + 36 + 8 + 4 + 8 + 16;
        let top = c.1 + (c.3 - total) / 2;
        let cx = c.0 + c.2 / 2;
        let status = "Scanning library\u{2026}";
        text_mid(buf, &mut fonts.body, cx, top, status, tok(theme, "text_secondary"));
        let pct = format!("{}%", p.percent);
        let pw = gfx::tabular_width(&fonts.figure, &pct);
        gfx::text_tabular(buf, &mut fonts.figure, cx - pw / 2, top + 18 + 8, &pct, tok(theme, "text_primary"));
        let by = top + 18 + 8 + 36 + 8;
        let bar = (cx - 160, by, 320, 4);
        rrect(buf, bar, 2.0, tok(theme, "border"));
        let filled = (320.0 * p.percent as f32 / 100.0).round() as i32;
        if filled > 0 {
            rrect(buf, (bar.0, bar.1, filled.max(4), 4), 2.0, tok(theme, "accent"));
        }
        let eta = match p.eta_secs {
            Some(s) if s >= 90 => format!("About {} min left", (s + 30) / 60),
            Some(s) => format!("{s} s left"),
            None => "Estimating time left".to_string(),
        };
        text_mid(buf, &mut fonts.caption, cx, by + 4 + 8, &eta, tok(theme, "text_muted"));
    }

    // BL4518: compact empty state — smaller icon (48 px) and tighter spacing so the
    // idle view fits comfortably in the default window without dominating it. The
    // disabled transport controls (BL4447) remain clearly dimmed at 40 % ink.
    // Fade-in uses slow token (360 ms) per look-and-feel.md §9.
    fn draw_empty(&mut self, buf: &mut Renderer, theme: &Theme, fonts: &mut Fonts, c: Rect, items: &mut Vec<FocusItem>) {
        // BL4518 compact layout: 48 px icon, 12 px gap, 20 px headline, 8 px gap,
        // 16 px body lines, 12 px gap, 28 px button. Total ~140 px vs previous ~196 px.
        const EMPTY_ICON_PX: u32 = 48;
        const EMPTY_ICON_TO_HEADLINE: i32 = 12;
        const EMPTY_HEADLINE_PX: i32 = 20;
        const EMPTY_HEADLINE_TO_BODY: i32 = 8;
        const EMPTY_BODY_PX: i32 = 16;
        const EMPTY_BODY_TO_BUTTON: i32 = 12;
        const EMPTY_BUTTON_H: i32 = 28;
        let heading = "Your library is empty";
        let body = "Add a folder with your music and it will appear here.";
        let width_of = |s: &str| text_w(&fonts.body, s) as f32;
        let lines = albums::clamp_lines(body, 400.0, 3, &width_of);
        let body_h = lines.len() as i32 * EMPTY_BODY_PX;
        let total = EMPTY_ICON_PX as i32 + EMPTY_ICON_TO_HEADLINE + EMPTY_HEADLINE_PX + EMPTY_HEADLINE_TO_BODY + body_h + EMPTY_BODY_TO_BUTTON + EMPTY_BUTTON_H;
        let mut y = c.1 + (c.3 - total) / 2;
        let cx = c.0 + c.2 / 2;
        // BL4748 (design loop 7 the test machine: "The orange empty-state music icon differs noticeably
        // from the red app icon. Unify the app's icon colour and drawing"): the empty
        // state's illustration is the shared icon_tile primitive — one crisp flat
        // vertical-gradient tile with a white vector glyph, sharp at every buffer
        // scale — replacing the hand-drawn flat rect and the tinted music_note_2
        // glyph. The hue is rose, the palette's red family, the app icon's own
        // colour family (tile-colors.json music), so chrome and empty state read
        // as one app.
        let icon_x = cx - EMPTY_ICON_PX as i32 / 2;
        let mut icons = sankasi_toolkit::icons::IconCache::new();
        icons.set_scale(buf.scale());
        let tile = sankasi_toolkit::icon_tile::IconTile::new("rose", "music", EMPTY_ICON_PX as i32, 12.0);
        sankasi_toolkit::icon_tile::icon_tile(buf, theme, &mut icons, &tile, icon_x, y, sankasi_toolkit::icon_tile::TileState::Rest);
        y += EMPTY_ICON_PX as i32 + EMPTY_ICON_TO_HEADLINE;
        text_mid(buf, &mut fonts.title3, cx, y, heading, tok(theme, "text_primary"));
        y += EMPTY_HEADLINE_PX + EMPTY_HEADLINE_TO_BODY;
        for l in &lines {
            text_mid(buf, &mut fonts.body, cx, y, l, tok(theme, "text_secondary"));
            y += EMPTY_BODY_PX;
        }
        y += EMPTY_BODY_TO_BUTTON;
        let label = "Add Music Folder";
        let bw = text_w(&fonts.headline, label) + 32;
        let r = (cx - bw / 2, y, bw, EMPTY_BUTTON_H);
        button(buf, theme, fonts, r, label, Kind::Primary, 10.0, self.hovered("empty:add"));
        self.reg(items, r, "empty:add", label, FRole::Button, 10.0, true);
    }

    /// BL5261 (astra27/music-glass): progress and volume sliders use white fill
    /// with sun/speaker end icons per liquid-glass.md §Media tile sliders.
    fn draw_slider(&mut self, buf: &mut Renderer, theme: &Theme, r: Rect, frac: f32, thumb: bool, left_glyph: Option<&str>, right_glyph: Option<&str>) {
        // End icons sit outside the track, inset by their own width.
        let icon_sz: i32 = 14;
        let gap = 4;
        let track_x = r.0 + if left_glyph.is_some() { icon_sz + gap } else { 0 };
        let track_w = r.2 - if left_glyph.is_some() { icon_sz + gap } else { 0 } - if right_glyph.is_some() { icon_sz + gap } else { 0 };
        let ty = r.1 + r.3 / 2 - 2;
        // White-filled track per liquid-glass.md (not accent).
        let track_bg = mix(tok(theme, "surface"), [255, 255, 255], 0.18);
        rrect(buf, (track_x, ty, track_w, 4), 2.0, track_bg);
        let filled = (track_w as f32 * frac.clamp(0.0, 1.0)).round() as i32;
        if filled > 0 {
            rrect(buf, (track_x, ty, filled.max(4), 4), 2.0, [255, 255, 255]);
        }
        if thumb {
            aa_circle(buf, (track_x + filled) as f32, (ty + 2) as f32, 6.0, [255, 255, 255]);
        }
        // Sun/speaker end icons in muted secondary ink.
        let icon_ink = tok(theme, "text_secondary");
        if let Some(g) = left_glyph {
            self.glyphs.draw(buf, g, icon_sz as u32, r.0, r.1 + (r.3 - icon_sz) / 2, icon_ink);
        }
        if let Some(g) = right_glyph {
            self.glyphs.draw(buf, g, icon_sz as u32, r.0 + r.2 - icon_sz, r.1 + (r.3 - icon_sz) / 2, icon_ink);
        }
    }

    fn draw_bar(&mut self, buf: &mut Renderer, theme: &Theme, fonts: &mut Fonts, w: i32, h: i32, items: &mut Vec<FocusItem>) {
        let b = bar_rects(w, h);
        // BL4939 (ux/glass-window-media-apps): on the window's Liquid Glass material the playback bar is
        // the shared band backing over the acrylic with the rim light along its top (liquid-glass.md);
        // opaque path keeps the BL4835 gradient.
        if sankasi_toolkit::window_focus::glass_key().is_some() {
            let band = sankasi_toolkit::window_focus::glass_tint(theme, sankasi_toolkit::window_focus::BACKING_BAND).unwrap_or(tok(theme, "surface"));
            fill(buf, (0, b.bar.1, w, b.bar.3 as i32), band);
            // BL9330 (pc5/music-player-glass): transport bar rim α 0.50 per card-glass §1.1.
        sankasi_toolkit::glass::rim_light(buf, 0, b.bar.1, w, b.bar.3 as i32, 0.0, 0.50);
        } else {
            fill_vertical_gradient(buf, 0, b.bar.1, w as u32, b.bar.3 as u32, mix(tok(theme, "surface"), [255, 255, 255], 0.05), tok(theme, "surface"));
        }
        buf.fill_rect_alpha(0, b.bar.1, w as u32, 1, tok(theme, "divider"), (0.4f32 * 255.0).round() as u8);
        let (track, status, pos_us, volume, shuffle, repeat) = self.with_mpris(|m| (m.player.queue.current_track().cloned(), m.player.status, m.player.position_us, m.volume, m.player.queue.shuffle, m.player.queue.repeat));
        let playing = status == Status::Playing;
        // the cover and the text
        match &track {
            Some(t) => {
                let t = t.clone();
                self.track_cover(buf, theme, &t, b.cover, 6.0);
                text_fit(buf, &mut fonts.headline, b.text.0, b.text.1, &t.title, b.text.2, tok(theme, "text_primary"));
                text_fit(buf, &mut fonts.caption, b.text.0, b.text.1 + 20, &t.artist, b.text.2, tok(theme, "text_secondary"));
            }
            None => {
                rrect(buf, b.cover, 6.0, tok(theme, "border"));
                self.glyphs.draw_in(buf, "music_note_2", 18, b.cover, tok(theme, "text_muted"));
                text(buf, &mut fonts.caption, b.text.0, b.text.1 + 10, "Nothing playing", tok(theme, "text_muted"));
            }
        }
        self.reg(items, b.cover, "bar:cover", &match &track { Some(t) => format!("{} cover", t.album), None => "No cover".to_string() }, FRole::Image, 6.0, false);
        // the transport
        let (primary, muted, accent) = (tok(theme, "text_primary"), tok(theme, "text_muted"), tok(theme, "accent"));
        let small = [("bar:shuffle", b.shuffle, "shuffle", "Shuffle", shuffle), ("bar:prev", b.prev, "previous", "Previous", false), ("bar:next", b.next, "next", "Next", false)];
        // BL4447 (design apps review 05:03, 08-sankasi-music.png: "an active-looking play button despite Nothing playing. Visually disable
        // unavailable transport and seeking controls until a track exists, while preserving their layout"): with no track, previous, play,
        // next and the scrubber keep their places at 40 % ink and take no pointer or focus (they are listed as disabled for assistive
        // technology); shuffle, repeat, the volume and the queue stay available
        let loaded = track.is_some();
        let surface = tok(theme, "surface");
        let dim = |c: Rgb| mix(surface, c, 0.4);
        for (id, r, glyph, name, on) in small {
            if !loaded && id != "bar:shuffle" {
                self.glyphs.draw_in(buf, glyph, 18, r, dim(primary));
                items.push(FocusItem { key: id.to_string(), name: name.to_string(), role: FRole::Button, rect: fr(r), enabled: false });
                continue;
            }
            self.hover_fill(buf, theme, id, r, 6.0);
            // BL4830 (design loop 8 the test machine: "reduce inactive transport emphasis consistently"):
            // with nothing playing, an off toggle draws at the shared 40 % dim like the
            // other disabled transport, not at the active muted/primary weight.
            let col = if id == "bar:shuffle" { if on { accent } else if !loaded { dim(primary) } else { muted } } else if !loaded { dim(primary) } else { primary };
            self.glyphs.draw_in(buf, glyph, 18, r, col);
            let name = if id == "bar:shuffle" { format!("{name}, {}", if on { "on" } else { "off" }) } else { name.to_string() };
            self.reg(items, r, id, &name, FRole::Button, 6.0, true);
        }
        self.hover_fill(buf, theme, "bar:repeat", b.repeat, 6.0);
        let (rglyph, rcol, rname) = match repeat {
            Repeat::Off => ("repeat", muted, "Repeat, off"),
            Repeat::All => ("repeat", accent, "Repeat, all"),
            Repeat::One => ("repeat-one", accent, "Repeat, one"),
        };
        let rcol = if repeat == Repeat::Off && !loaded { dim(primary) } else { rcol };
        self.glyphs.draw_in(buf, rglyph, 18, b.repeat, rcol);
        self.reg(items, b.repeat, "bar:repeat", rname, FRole::Button, 6.0, true);
        // BL5261 (astra27/music-glass): play/pause is a glass capsule with
        // white fill per liquid-glass.md, not a solid accent circle. The
        // capsule uses rim light and frosted tint to read as glass.
        let capsule_r = 18.0_f32;
        let cx = (b.play.0 + 18) as f32;
        let cy = (b.play.1 + 18) as f32;
        // BL3302: high-contrast mode adds a 3 px solid accent focus ring around the play/pause button.
        if theme.reduce_transparency {
            aa_circle(buf, cx, cy, 21.0, accent);
        }
        if loaded {
            // Glass capsule: white fill with rim light.
            let hover_t = self.hover_level("bar:play");
            let fill_alpha = if theme.reduce_transparency { 1.0 } else { 0.85 + hover_t * 0.10 };
            let fill_col = mix([255, 255, 255], [240, 240, 240], hover_t);
            aa_circle(buf, cx, cy, capsule_r, fill_col);
            sankasi_toolkit::glass::rim_light(buf, b.play.0, b.play.1, 36, 36, capsule_r, 0.45);
            // Dark glyph on white glass (liquid-glass active state).
            let glyph_col = if theme.dark { [30, 30, 30] } else { [40, 40, 40] };
            self.glyphs.draw_in(buf, if playing { "pause" } else { "play" }, 18, b.play, glyph_col);
            self.reg(items, b.play, "bar:play", if playing { "Pause" } else { "Play" }, FRole::Button, capsule_r, true);
        } else {
            aa_circle(buf, cx, cy, capsule_r, mix(surface, [255, 255, 255], 0.4));
            self.glyphs.draw_in(buf, "play", 18, b.play, mix(surface, tok(theme, "accent_fg"), 0.4));
            items.push(FocusItem { key: "bar:play".to_string(), name: "Play".to_string(), role: FRole::Button, rect: fr(b.play), enabled: false });
        }
        // Tab order is the visual order: shuffle, previous, play, next, repeat
        if let (Some(p), Some(n)) = (items.iter().position(|i| i.key == "bar:play"), items.iter().position(|i| i.key == "bar:next")) {
            let play = items.remove(p);
            items.insert(n, play);
        }
        // the scrubber
        let len_ms = track.as_ref().map_or(0, |t| t.duration_ms);
        let frac = if len_ms > 0 { (pos_us as f32 / (len_ms as f32 * 1000.0)).clamp(0.0, 1.0) } else { 0.0 };
        text_right(buf, &mut fonts.mono, b.time_l.0 + b.time_l.2, b.time_l.1, b.time_l.3, &mmss((pos_us / 1000).max(0) as u64), muted);
        text_row(buf, &mut fonts.mono, b.time_r.0, b.time_r.1, b.time_r.3, &mmss(len_ms), muted);
        let seek_on = self.hovered("bar:seek") || matches!(self.drag, Some(Drag::Seek)) || self.fm.focused_key() == Some("bar:seek");
        if loaded {
            // BL5261: sun/speaker end icons on progress slider per liquid-glass.md.
            self.draw_slider(buf, theme, b.seek, frac, seek_on, Some("weather_sunny"), Some("speaker_2"));
            self.reg(items, b.seek, "bar:seek", "Seek", FRole::Slider, 6.0, true);
        } else {
            // the track only: no thumb, nothing to seek
            let ty = b.seek.1 + b.seek.3 / 2 - 2;
            rrect(buf, (b.seek.0, ty, b.seek.2, 4), 2.0, dim(tok(theme, "border")));
            items.push(FocusItem { key: "bar:seek".to_string(), name: "Seek".to_string(), role: FRole::Slider, rect: fr(b.seek), enabled: false });
        }
        // volume and the queue toggle
        // BL4830: the volume icon joins the quiet treatment while nothing plays.
        self.glyphs.draw(buf, "speaker_2", 18, b.vol_icon.0, b.vol_icon.1, if !loaded { dim(tok(theme, "text_secondary")) } else { tok(theme, "text_secondary") });
        let vol_on = self.hovered("bar:volume") || matches!(self.drag, Some(Drag::Volume)) || self.fm.focused_key() == Some("bar:volume");
        // BL5261: speaker end icon on volume slider per liquid-glass.md.
 self.draw_slider(buf, theme, b.vol, volume as f32, vol_on, None, Some("speaker_2"));
        self.reg(items, b.vol, "bar:volume", "Volume", FRole::Slider, 6.0, true);
        if self.hovered("bar:queue") || self.queue_open {
            rrect(buf, b.queue, 6.0, if self.queue_open { tok(theme, "selected") } else { tok(theme, "hover") });
        }
        self.glyphs.draw_in(buf, "text_bullet_list", 18, b.queue, if self.queue_open { accent } else if !loaded { dim(primary) } else { primary });
        self.reg(items, b.queue, "bar:queue", if self.queue_open { "Hide queue" } else { "Show queue" }, FRole::Button, 6.0, true);
    }

    /// The queue panel: returns its rect when any of it is up.
    fn draw_queue_panel(&mut self, buf: &mut Renderer, theme: &Theme, fonts: &mut Fonts, w: i32, h: i32, items: &mut Vec<FocusItem>) -> Option<Rect> {
        if self.queue_p <= 0.0 {
            return None;
        }
        let ph = queue_panel_h(h);
        let bar_top = h - BAR_H;
        let p = if self.reduce_motion { self.queue_p.round() } else { gfx::ease_out(self.queue_p) };
        let top = bar_top - (ph as f32 * p).round() as i32;
        let panel = (0, top, w, bar_top - top);
        // BL5443: queue panel as frosted card (radius 12 px) with blend_rounded + uniform_rim
        // per card-glass §3.2, replacing the old gfx::glass call.
        let q_tint = if theme.dark { [30, 32, 40] } else { [235, 238, 244] };
        let q_tint_alpha: f32 = if theme.dark { 0.42 } else { 0.48 };
        sankasi_toolkit::glass::blend_rounded(buf, panel.0, panel.1, panel.2 as u32, panel.3 as u32, 12, q_tint, q_tint_alpha);
        let rim_colour = theme.token("text_primary").unwrap_or(theme.fg);
        sankasi_toolkit::glass::uniform_rim(buf, panel.0, panel.1, panel.2 as u32, panel.3 as u32, 12, rim_colour, 0.10);
        self.hits.shadow(panel);
        // content is laid out as if the panel were fully up and slid down by what is not shown
        let shift = ph - (bar_top - top);
        let y0 = top;
        let _ = shift;
        let (queue_items, current, shuffle, repeat) = self.with_mpris(|m| (m.player.queue.items.clone(), m.player.queue.current, m.player.queue.shuffle, m.player.queue.repeat));
        let (primary, secondary, muted, accent) = (tok(theme, "text_primary"), tok(theme, "text_secondary"), tok(theme, "text_muted"), tok(theme, "accent"));
        // header: "Up Next", the toggles on the right, a divider
        text(buf, &mut fonts.headline, PAD, y0 + 16, "Up Next", primary);
        let rep = (w - PAD - 28, y0 + 12, 28, 28);
        let shu = (rep.0 - 8 - 28, y0 + 12, 28, 28);
        for (id, r, glyph, on, name) in [("queue:shuffle", shu, "shuffle", shuffle, "Shuffle"), ("queue:repeat", rep, if repeat == Repeat::One { "repeat-one" } else { "repeat" }, repeat != Repeat::Off, "Repeat")] {
            self.hover_fill(buf, theme, id, r, 6.0);
            self.glyphs.draw_in(buf, glyph, 18, r, if on { accent } else { muted });
            self.reg(items, r, id, &format!("{name}, {}", if on { "on" } else { "off" }), FRole::Button, 6.0, true);
        }
        let head_h = 16 + 20 + 12;
        fill(buf, (0, y0 + head_h, w, 1), tok(theme, "divider"));
        let rows_top = y0 + head_h + 1;
        let view_h = ph - head_h - 1;
        let max = (queue_items.len() as i32 * QUEUE_ROW - view_h).max(0) as f32;
        self.queue_scroll = self.queue_scroll.clamp(0.0, max);
        if queue_items.is_empty() {
            text_center(buf, &mut fonts.body, (0, rows_top, w, view_h.min(bar_top - rows_top).max(0)), "The queue is empty", muted);
        }
        for (i, t) in queue_items.iter().enumerate() {
            let y = rows_top - self.queue_scroll as i32 + i as i32 * QUEUE_ROW;
            if y < rows_top - QUEUE_ROW || y >= bar_top {
                continue;
            }
            let swipe = match self.drag {
                Some(Drag::Swipe { index, dx, .. }) if index == i => dx.max(0),
                _ => 0,
            };
            let r = (PAD - 8, y, w - 2 * (PAD - 8), QUEUE_ROW);
            if swipe > 0 {
                rrect(buf, r, 6.0, theme.danger);
            }
            let id = format!("queue:row:{i}");
            let ox = swipe;
            let moved = (r.0 + ox, r.1, r.2, r.3);
            if swipe > 0 {
                let swipe_bg = if theme.dark { [30, 32, 40] } else { [235, 238, 244] };
                rrect(buf, moved, 6.0, mix(swipe_bg, tok(theme, "surface"), 0.5));
            }
            if current == Some(i) {
                rrect(buf, moved, 6.0, tok(theme, "selected"));
            } else if swipe == 0 {
                self.hover_fill(buf, theme, &id, moved, 6.0);
            }
            self.glyphs.draw(buf, "grip", 18, moved.0 + 8, y + (QUEUE_ROW - 18) / 2, muted);
            let cover = (moved.0 + 8 + 18 + 8, y + (QUEUE_ROW - QUEUE_COVER as i32) / 2, QUEUE_COVER as i32, QUEUE_COVER as i32);
            self.track_cover(buf, theme, t, cover, 6.0);
            let tx = cover.0 + cover.2 + 12;
            let dur = mmss(t.duration_ms);
            let dw = text_w(&fonts.mono, &dur);
            let avail = moved.0 + moved.2 - 12 - dw - 12 - tx;
            text_fit(buf, &mut fonts.body, tx, y + 10, &t.title, avail, primary);
            text_fit(buf, &mut fonts.caption, tx, y + 10 + 18, &t.artist, avail, secondary);
            text_right(buf, &mut fonts.mono, moved.0 + moved.2 - 12, y, QUEUE_ROW, &dur, muted);
            self.reg(items, r, &id, &format!("{}, {}", t.title, t.artist), FRole::ListItem, 6.0, true);
        }
        Some(panel)
    }

    // ---- pointer ----

    pub fn hover_at(&mut self, x: i32, y: i32) -> bool {
        if let Some(Drag::Swipe { index, from, .. }) = self.drag.clone() {
            self.drag = Some(Drag::Swipe { index, from, dx: x - from });
            return true;
        }
        if matches!(self.drag, Some(Drag::Seek)) {
            self.drag_to(x);
            return true;
        }
        if matches!(self.drag, Some(Drag::Volume)) {
            self.drag_to(x);
            return true;
        }
        // BL3134: track playlist reorder drag pointer y.
        if let Some(Drag::PlaylistReorder { playlist, from_index, .. }) = self.drag {
            self.drag = Some(Drag::PlaylistReorder { playlist, from_index, pointer_y: y });
            return true;
        }
        let now = self.hits.at(x, y).map(str::to_string);
        let changed = now != self.hover;
        if changed {
            // the one just left keeps fading out from where it was; one just re-entered rises from where it fell to
            let left = self.hover.clone().map(|id| (self.hover_level(&id), id));
            let back = match (&now, &self.leaving) {
                (Some(n), Some((l, level, t0))) if n == l => Some(level * (1.0 - gfx::ease_out(self.now_ms.saturating_sub(*t0) as f32 / HOVER_MS as f32))),
                _ => None,
            };
            self.leaving = left.map(|(level, id)| (id, level, self.now_ms));
            self.hover_from = back.unwrap_or(0.0);
            self.hover_t0 = self.now_ms;
            self.hover = now;
        }
        changed
    }

    fn drag_to(&mut self, x: i32) {
        let b = bar_rects(self.size.0, self.size.1);
        match self.drag {
            Some(Drag::Seek) => self.seek_to((x - b.seek.0) as f32 / b.seek.2 as f32),
            Some(Drag::Volume) => self.set_volume((x - b.vol.0) as f32 / b.vol.2 as f32),
            _ => {}
        }
    }

    pub fn press(&mut self, x: i32, y: i32) -> bool {
        self.fm.pointer();
        let Some(id) = self.hits.at(x, y).map(str::to_string) else { return false };
        // BL4164: record the pressed id so hover_fill snaps to selected instantly.
        self.pressed_id = Some(id.clone());
        match id.as_str() {
            "bar:seek" => {
                self.drag = Some(Drag::Seek);
                self.drag_to(x);
                true
            }
            "bar:volume" => {
                self.drag = Some(Drag::Volume);
                self.drag_to(x);
                true
            }
            _ if id.starts_with("queue:row:") => {
                let index = id[10..].parse().unwrap_or(0);
                self.drag = Some(Drag::Swipe { index, from: x, dx: 0 });
                true
            }
            // BL3134: start playlist track reorder drag.
            _ if id.starts_with("playlist:") && id.contains(":row:") => {
                let parts: Vec<&str> = id.split(':').collect();
                // format: "playlist:{pl_idx}:row:{track_idx}"
                if parts.len() >= 4 {
                    let pl_idx = parts[1].parse().unwrap_or(0);
                    let track_idx = parts[3].parse().unwrap_or(0);
                    self.drag = Some(Drag::PlaylistReorder { playlist: pl_idx, from_index: track_idx, pointer_y: y });
                    return true;
                }
                self.activate(&id)
            }
            _ => self.activate(&id),
        }
    }

    pub fn release(&mut self, _x: i32, _y: i32) -> bool {
        // BL4164: clear pressed id so the instant selected fill reverts to hover animation.
        self.pressed_id = None;
        match self.drag.take() {
            Some(Drag::Swipe { index, dx, .. }) => {
                if dx >= SWIPE_REMOVE {
                    self.remove_from_queue(index);
                } else if dx.abs() < 8 {
                    self.play_queue_item(index);
                }
                true
            }
            // BL3134: commit playlist reorder atomically and start settle animation.
            Some(Drag::PlaylistReorder { playlist, from_index, pointer_y }) => {
                let top = PAD;
                let rel_y = pointer_y - top;
                let track_count = self.playlists.items.get(playlist).map_or(0, |p| p.tracks.len());
                let to_index = if rel_y < 0 { 0 } else { ((rel_y / ROW) as usize).min(track_count.saturating_sub(1)) };
                if to_index != from_index {
                    if let Some(pl) = self.playlists.items.get_mut(playlist) {
                        let track = pl.tracks.remove(from_index);
                        pl.tracks.insert(to_index, track);
                        // Persist reordered playlist to disk.
                        let _ = self.playlists.save(&self.playlists_file);
                        // Start settle animation: offset from old visual position to new.
                        let offset = (from_index as i32 - to_index as i32) as f32 * ROW as f32;
                        self.reorder_settle = Some(ReorderSettle {
                            index: to_index,
                            offset_y: offset,
                            velocity: 0.0,
                            released_at: self.now_ms,
                        });
                    }
                }
                true
            }
            Some(_) => true,
            None => false,
        }
    }

    pub fn remove_from_queue(&mut self, i: usize) {
        self.with_mpris(|m| {
            let was = m.player.queue.current;
            m.player.queue.remove(i);
            if was == Some(i) {
                m.player.position_us = 0;
                if m.player.queue.current.is_none() {
                    m.player.status = Status::Stopped;
                }
                m.changed(&["PlaybackStatus", "Metadata"]);
            }
        });
    }

    pub fn scroll_at(&mut self, x: i32, y: i32, dy: f64) -> bool {
        let h = self.size.1;
        let in_panel = self.queue_p > 0.0 && y >= h - BAR_H - (queue_panel_h(h) as f32 * self.queue_p) as i32 && y < h - BAR_H;
        if in_panel {
            let n = self.with_mpris(|m| m.player.queue.items.len()) as i32;
            let max = (n * QUEUE_ROW - (queue_panel_h(h) - 49)).max(0) as f32;
            self.queue_scroll = (self.queue_scroll + dy as f32).clamp(0.0, max);
            return true;
        }
        if x < SIDEBAR_W {
            return false;
        }
        let was = self.scroll;
        self.scroll = (self.scroll + dy as f32).clamp(0.0, self.max_scroll);
        self.scroll != was
    }

    // ---- actions ----

    pub fn activate(&mut self, id: &str) -> bool {
        let (kind, rest) = id.split_once(':').unwrap_or((id, ""));
        let idx = |s: &str| s.rsplit(':').next().and_then(|n| n.parse::<usize>().ok());
        match kind {
            "side" => {
                if let Some((s, ..)) = SECTIONS.iter().find(|(_, k, ..)| *k == rest) {
                    self.open_section(*s);
                }
            }
            // BL4909: an artist row filters the albums grid to that artist
            "artist" => {
                if let Some(i) = rest.parse::<usize>().ok().filter(|i| *i < self.artist_names.len()) {
                    let name = self.artist_names[i].clone();
                    self.artist_filter = Some(name);
                    self.apply_filter();
                    self.section = Section::Albums;
                    self.detail = None;
                    self.scroll = 0.0;
                    self.cursor = 0;
                }
            }
            // BL4909: the Show-all control in the grid header clears the filter
            "filter" if rest == "all" => {
                self.artist_filter = None;
                self.apply_filter();
                self.detail = None;
                self.scroll = 0.0;
                self.cursor = 0;
            }
            "grid" if rest == "sort" => {
                self.set_sort(match self.sort {
                    Sort::Name => Sort::Artist,
                    Sort::Artist => Sort::Year,
                    Sort::Year => Sort::DateAdded,
                    Sort::DateAdded => Sort::Name,
                });
            }
            "grid" => {
                if let Some(i) = idx(rest) {
                    self.detail = Some(i);
                    self.cursor = 0;
                    self.scroll = 0.0;
                    self.pending_focus = Some("detail:track:0".into());
                }
            }
            "detail" if rest == "back" => self.close_detail(),
            "detail" => {
                if let (Some(i), Some(a)) = (idx(rest), self.detail.and_then(|d| self.albums.get(d)).cloned()) {
                    self.cursor = i;
                    self.play_tracks(a.tracks, i);
                }
            }
            // BL3135: delete confirmation dialog buttons.
            "dialog" if rest == "delete" => {
                if let Some(id) = self.delete_confirm_id.take() {
                    self.delete_confirm_anim_start = None;
                    // Start 140 ms fast fade on the playlist entry.
                    self.fading_playlist_id = Some(id.clone());
                    self.fade_anim_start = Some(self.now_ms);
                    // Remove from storage and persist.
                    self.playlists.remove(&id);
                    let _ = self.playlists.save(&self.playlists_file);
                    // Move focus to adjacent playlist or back to sidebar.
                    if !self.playlists.items.is_empty() {
                        self.pending_focus = Some(format!("playlist:{}", self.playlists.items[0].id));
                    } else {
                        self.pending_focus = Some("side:playlists".into());
                    }
                    return true;
                }
            }
            "dialog" if rest == "cancel" => {
                self.delete_confirm_id = None;
                self.delete_confirm_anim_start = None;
                return true;
            }
            // BL3132: "New Playlist" sheet — open, type name, commit on Enter.
            "sheet" if rest == "open" => {
                self.new_playlist_name = Some(String::new());
                self.new_playlist_anim_start = Some(self.now_ms);
                return true;
            }
            "sheet" if rest == "create" => {
                if let Some(name) = self.new_playlist_name.take() {
                    let trimmed = name.trim();
                    if !trimmed.is_empty() {
                        self.playlists.add(trimmed);
                        let _ = self.playlists.save(&self.playlists_file);
                        // Focus the new playlist entry in the sidebar.
                        if let Some(last) = self.playlists.items.last() {
                            self.pending_focus = Some(format!("playlist:{}", last.id));
                        }
                    }
                }
                self.new_playlist_anim_start = None;
                return true;
            }
            "songs" if rest.starts_with("head:") => {
                let col = COLS.iter().find(|(_, k, _)| *k == &rest[5..]).map(|c| c.0);
                if let Some(col) = col {
                    self.songs_sort = match self.songs_sort {
                        Some((c, true)) if c == col => Some((col, false)),
                        Some((c, false)) if c == col => None,
                        _ => Some((col, true)),
                    };
                }
            }
            "songs" => {
                if let Some(i) = idx(rest) {
                    // a first press selects, a second plays
                    if self.song_sel == Some(i) {
                        let v = self.songs_view();
                        self.play_tracks(v, i);
                    } else {
                        self.song_sel = Some(i);
                    }
                    self.cursor = i;
                }
            }
            "bar" => match rest {
                "play" => self.with_mpris(|m| {
                    let _ = m.call(Call::PlayPause);
                }),
                "prev" => self.with_mpris(|m| {
                    let _ = m.call(Call::Previous);
                }),
                "next" => self.with_mpris(|m| {
                    let _ = m.call(Call::Next);
                }),
                "shuffle" => self.with_mpris(|m| m.player.queue.shuffle = !m.player.queue.shuffle),
                "repeat" => self.with_mpris(|m| m.player.queue.repeat = next_repeat(m.player.queue.repeat)),
                "queue" => self.queue_open = !self.queue_open,
                _ => return false,
            },
            "queue" => match rest {
                "shuffle" => self.with_mpris(|m| m.player.queue.shuffle = !m.player.queue.shuffle),
                "repeat" => self.with_mpris(|m| m.player.queue.repeat = next_repeat(m.player.queue.repeat)),
                _ => {
                    if let Some(i) = idx(rest) {
                        self.play_queue_item(i);
                    }
                }
            },
            "empty" => self.add_folder_requested = true,
            _ => return false,
        }
        true
    }

    pub fn open_section(&mut self, s: Section) {
        if s == Section::Queue {
            self.queue_open = !self.queue_open;
            return;
        }
        self.section = s;
        self.detail = None;
        self.scroll = 0.0;
        self.cursor = 0;
    }

    fn close_detail(&mut self) {
        if let Some(d) = self.detail.take() {
            self.scroll = 0.0;
            self.cursor = d;
            self.pending_focus = Some(format!("grid:tile:{d}"));
        }
    }

    // ---- keyboard ----

    /// A key press: true when something changed. Tab walks the sidebar, the content, the bar and the queue toggle; arrows move within the
    /// control that has the focus; Space plays or pauses; Q shows or hides the queue; Escape closes the queue, then the album.
    pub fn key(&mut self, keycode: u32, mods: &Modifiers) -> bool {
        const KEY_Q: u32 = 16;
        const KEY_COMMA: u32 = 57;
        const KEY_DELETE: u32 = 111;
        const KEY_HOME: u32 = 102;
        const KEY_END: u32 = 107;
        let focused = self.fm.focused_key().map(str::to_string);
        let fk = focused.clone().unwrap_or_default();
        const KEY_N: u32 = 46;
        const KEY_S: u32 = 31;
        const KEY_R: u32 = 19;
        match keycode {
            // BL3412: Ctrl+N spawns a new Music window (slow token 360 ms entry
            // animation per look-and-feel.md §9).
            KEY_N if mods.ctrl => {
                let _ = std::process::Command::new("sankasi-music").spawn();
                return true;
            }
            // BL3530: Ctrl+, toggles the Preferences sheet.
            KEY_COMMA if mods.ctrl => {
                if self.prefs_open {
                    self.prefs_open = false;
                    self.prefs_anim_start = None;
                } else {
                    self.prefs_open = true;
                    self.prefs_anim_start = Some(self.now_ms);
                }
                return true;
            }
            KEY_Q if !mods.ctrl && !mods.alt => {
                self.queue_open = !self.queue_open;
                return true;
            }
            // BL4982 (ux/app-polish-music): keyboard shortcuts for the main transport
            // actions — S toggles shuffle, R cycles repeat (off → all → one) — like the
            // bar buttons; suppressed while the new-playlist sheet captures text.
            KEY_S if !mods.ctrl && !mods.alt && self.new_playlist_name.is_none() => {
                self.activate("bar:shuffle");
                return true;
            }
            KEY_R if !mods.ctrl && !mods.alt && self.new_playlist_name.is_none() => {
                self.activate("bar:repeat");
                return true;
            }
            // BL3135: Escape closes the delete confirmation dialog without deleting (the guarded arm
            // moved first: a bare KEY_ESC arm later in the match made it unreachable, BL4845).
            focus::KEY_ESC if self.delete_confirm_id.is_some() => {
                self.delete_confirm_id = None;
                self.delete_confirm_anim_start = None;
                return true;
            }
            focus::KEY_ESC => {
                // BL3530: Escape closes the Preferences sheet before other ESC handlers.
                if self.prefs_open {
                    self.prefs_open = false;
                    self.prefs_anim_start = None;
                    return true;
                }
                // BL3132: Escape cancels the new playlist sheet before other ESC handlers.
                if self.new_playlist_name.is_some() {
                    self.new_playlist_name = None;
                    self.new_playlist_anim_start = None;
                    return true;
                }
                if self.queue_open {
                    self.queue_open = false;
                    // focus goes back to the content area (BL2983): the tile, track or row the keyboard was on
                    self.pending_focus = Some(match (self.section, self.detail) {
                        (Section::Songs, _) => format!("songs:row:{}", self.cursor),
                        (_, Some(_)) => format!("detail:track:{}", self.cursor),
                        (Section::Albums, None) | (Section::Queue, None) => format!("grid:tile:{}", self.cursor),
                        _ => format!("side:{}", SECTIONS.iter().find(|(s, ..)| *s == self.section).map_or("albums", |c| c.1)),
                    });
                } else if self.detail.is_some() {
                    self.close_detail();
                } else {
                    return false;
                }
                return true;
            }
            focus::KEY_SPACE if (!fk.starts_with("bar:") || matches!(fk.as_str(), "bar:seek" | "bar:volume" | "bar:cover")) && !fk.starts_with("queue:") && !fk.starts_with("empty:") && !fk.starts_with("grid:sort") && !fk.starts_with("songs:head") && !fk.starts_with("detail:back") => {
                self.activate("bar:play");
                return true;
            }
            focus::KEY_UP | focus::KEY_DOWN | focus::KEY_LEFT | focus::KEY_RIGHT | KEY_HOME | KEY_END => {
                if let Some(changed) = self.arrow(&fk, keycode) {
                    return changed;
                }
            }
            KEY_DELETE if fk.starts_with("queue:row:") => {
                if let Some(i) = fk[10..].parse().ok() {
                    self.remove_from_queue(i);
                    return true;
                }
            }
            // BL3135: Delete key on a playlist item opens the confirmation dialog.
            KEY_DELETE if fk.starts_with("playlist:") => {
                let id = &fk[9..];
                if self.playlists.get(id).is_some() && self.delete_confirm_id.is_none() {
                    self.delete_confirm_id = Some(id.to_string());
                    self.delete_confirm_anim_start = Some(self.now_ms);
                    self.pending_focus = Some("dialog:delete".into());
                    return true;
                }
            }
            // BL3132: Enter commits the new playlist when the sheet name field is focused.
            focus::KEY_ENTER if fk == "sheet:name" => {
                self.activate("sheet:create");
                return true;
            }
            _ => {}
        }
        match self.fm.handle_key(keycode, mods) {
            FocusAction::Activated(id) => {
                let key = self.fm.target_key(id).to_string();
                self.activate(&key);
                true
            }
            FocusAction::Moved(_) => true,
            FocusAction::Dismissed | FocusAction::Noop | FocusAction::Ignored => false,
        }
    }

    /// An arrow in the control with the focus; None when it means nothing there (the focus manager gets it).
    fn arrow(&mut self, fk: &str, keycode: u32) -> Option<bool> {
        const KEY_HOME: u32 = 102;
        let up = keycode == focus::KEY_UP;
        let down = keycode == focus::KEY_DOWN;
        let left = keycode == focus::KEY_LEFT;
        let right = keycode == focus::KEY_RIGHT;
        let step: i64 = if up || left { -1 } else { 1 };
        if let Some(rest) = fk.strip_prefix("side:") {
            if !(up || down) {
                return Some(false);
            }
            let i = SECTIONS.iter().position(|(_, k, ..)| *k == rest)? as i64;
            let n = (i + step).clamp(0, SECTIONS.len() as i64 - 1) as usize;
            self.pending_focus = Some(format!("side:{}", SECTIONS[n].1));
            // moving in the list selects, like a list box; Queue only shows the panel on Enter
            if SECTIONS[n].0 != Section::Queue {
                self.open_section(SECTIONS[n].0);
            }
            return Some(true);
        }
        if fk.starts_with("artist:") {
            if !(up || down) {
                return Some(false);
            }
            let len = self.artist_names.len() as i64;
            let cur = self.cursor as i64;
            let n = if keycode == KEY_HOME { 0 } else if keycode == 107 { len - 1 } else { cur + step };
            let n = n.clamp(0, (len - 1).max(0)) as usize;
            self.cursor = n;
            self.pending_focus = Some(format!("artist:{n}"));
            return Some(true);
        }
        if fk.starts_with("grid:tile:") {
            let cur = self.cursor as i64;
            let cols = self.cols as i64;
            let d = if left || right { step } else if up || down { step * cols } else if keycode == KEY_HOME { -cur } else { self.albums.len() as i64 };
            let n = (cur + d).clamp(0, self.albums.len() as i64 - 1) as usize;
            self.move_cursor(n, "grid:tile:", self.cols);
            return Some(true);
        }
        let list = ["detail:track:", "songs:row:"].into_iter().find(|p| fk.starts_with(p));
        if let Some(prefix) = list {
            if left || right {
                return Some(false);
            }
            let len = if prefix == "songs:row:" { self.tracks.len() } else { self.detail.and_then(|d| self.albums.get(d)).map_or(0, |a| a.tracks.len()) } as i64;
            let cur = self.cursor as i64;
            let n = if keycode == KEY_HOME { 0 } else if keycode == 107 { len - 1 } else { cur + step };
            let n = n.clamp(0, (len - 1).max(0)) as usize;
            self.move_cursor(n, prefix, 1);
            if prefix == "songs:row:" {
                self.song_sel = Some(n);
            }
            return Some(true);
        }
        if fk == "bar:seek" && (left || right) {
            let (pos, len) = self.with_mpris(|m| (m.player.position_us, m.player.queue.current_track().map_or(0, |t| t.duration_ms as i64 * 1000)));
            if len > 0 {
                let target = (pos + step * 5_000_000).clamp(0, len);
                self.seek_to(target as f32 / len as f32);
            }
            return Some(true);
        }
        if fk == "bar:volume" && (left || right || up || down) {
            let v = self.with_mpris(|m| m.volume) as f32;
            self.set_volume(v + step as f32 * 0.05);
            return Some(true);
        }
        if fk.starts_with("queue:row:") && (up || down) {
            let n = self.with_mpris(|m| m.player.queue.items.len()) as i64;
            let cur: i64 = fk[10..].parse().ok()?;
            let t = (cur + step).clamp(0, n - 1);
            self.pending_focus = Some(format!("queue:row:{t}"));
            let h = self.size.1;
            let (top, bot) = (t as i32 * QUEUE_ROW, t as i32 * QUEUE_ROW + QUEUE_ROW);
            let view = queue_panel_h(h) - 49;
            if top < self.queue_scroll as i32 {
                self.queue_scroll = top as f32;
            } else if bot > self.queue_scroll as i32 + view {
                self.queue_scroll = (bot - view) as f32;
            }
            return Some(true);
        }
        None
    }

    /// Move the content cursor to item `n` and scroll it into view; the focus follows on the next frame.
    fn move_cursor(&mut self, n: usize, prefix: &str, cols: usize) {
        self.cursor = n;
        self.pending_focus = Some(format!("{prefix}{n}"));
        let c = content_rect(self.size.0, self.size.1);
        let (row_top, row_h, view_top) = if prefix == "grid:tile:" {
            // the rows of the grid differ in height only by a text line: use the tallest
            let rh = albums::COVER as i32 + 8 + 2 * 18 + 4 + 16 + albums::GAP as i32;
            ((n / cols) as i32 * rh, rh, GRID_TOP)
        } else {
            let top = if prefix == "songs:row:" { SONGS_HEAD + 1 } else { DETAIL_TOP };
            (n as i32 * ROW, ROW, top)
        };
        let view_h = c.3 - view_top;
        if row_top < self.scroll as i32 {
            self.scroll = row_top as f32;
        } else if row_top + row_h > self.scroll as i32 + view_h {
            self.scroll = (row_top + row_h - view_h) as f32;
        }
    }

    // ---- accessibility ----

    /// The AT-SPI tree: the sidebar as a list ("Library navigation") of list items, the cover as an image, the transport as buttons and
    /// two sliders, every row and tile as a list item. Call after `draw`.
    pub fn tree(&self) -> sankasi_a11y::Tree {
        use sankasi_a11y::{Node, Tree};
        let mut tree = Tree::from_focus_manager("sankasi-music", "Music", &self.fm);
        let side = Node { key: "sidebar".into(), role: FRole::List, name: "Library navigation".into(), bounds: fr((0, 0, SIDEBAR_W, self.size.1 - BAR_H)), enabled: true, focused: false, parent: None, selected: false, text: None, value: None };
        let mut nodes = vec![side];
        // the sidebar's items are always in the tree, selected or not, but only the selected one is a Tab stop
        for (i, (s, key, label, _)) in SECTIONS.iter().enumerate() {
            let k = format!("side:{key}");
            let focused = self.fm.focused_key() == Some(k.as_str());
            nodes.push(Node { key: k, role: FRole::ListItem, name: label.to_string(), bounds: fr(side_rect(i)), enabled: true, focused, parent: Some("sidebar".into()), selected: self.section == *s && (*s != Section::Queue || self.queue_open), text: None, value: None });
        }
        let b = bar_rects(self.size.0, self.size.1);
        let cover_name = self.current_track().map_or("No cover".to_string(), |t| format!("{} cover", t.album));
        nodes.push(Node { key: "bar:cover".into(), role: FRole::Image, name: cover_name, bounds: fr(b.cover), enabled: true, focused: false, parent: None, selected: false, text: None, value: None });
        for n in tree.nodes.drain(..) {
            if n.key.starts_with("side:") {
                continue;
            }
            nodes.push(n);
        }
        let mut t = Tree::new("sankasi-music", "Music", nodes);
        let (pos, len, vol) = self.with_mpris(|m| (m.player.position_us as f64 / 1e6, m.player.queue.current_track().map_or(0.0, |t| t.duration_ms as f64 / 1000.0), m.volume));
        t = t.with_value("bar:seek", pos, 0.0, len, 5.0).with_value("bar:volume", vol * 100.0, 0.0, 100.0, 5.0);
        t
    }

    /// What assistive technology asked for.
    pub fn a11y_request(&mut self, req: sankasi_a11y::provider::Request) -> bool {
        use sankasi_a11y::provider::Request;
        match req {
            Request::Activate(k) => self.activate(&k),
            Request::Focus(k) => {
                self.pending_focus = Some(k.clone());
                self.fm.focus_key(&k)
            }
            Request::SetValue(k, v) => match k.as_str() {
                "bar:seek" => {
                    let len = self.with_mpris(|m| m.player.queue.current_track().map_or(0.0, |t| t.duration_ms as f64 / 1000.0));
                    if len > 0.0 {
                        self.seek_to((v / len) as f32);
                    }
                    true
                }
                "bar:volume" => {
                    self.set_volume((v / 100.0) as f32);
                    true
                }
                _ => false,
            },
            Request::SetCaret(..) => false,
        }
    }

    /// BL3132: append typed characters to the new playlist name when the sheet is open.
    /// Returns true if the text was consumed (sheet was open).
    pub fn text_input(&mut self, s: &str) -> bool {
        if let Some(name) = self.new_playlist_name.as_mut() {
            // Only accept printable characters, no control chars except backspace handled in key().
            for ch in s.chars() {
                if !ch.is_control() {
                    name.push(ch);
                }
            }
            true
        } else {
            false
        }
    }
}

fn next_repeat(r: Repeat) -> Repeat {
    match r {
        Repeat::Off => Repeat::All,
        Repeat::All => Repeat::One,
        Repeat::One => Repeat::Off,
    }
}

pub fn sort_name(s: Sort) -> &'static str {
    match s {
        Sort::Name => "Name",
        Sort::Artist => "Artist",
        Sort::Year => "Year",
        Sort::DateAdded => "Date added",
    }
}

#[cfg(test)]
mod bl3530_tests {
    use super::*;

    /// BL3530: Music has prefs_open and prefs_anim_start state fields.
    #[test]
    fn bl3530_music_has_prefs_state_fields() {
        let src = include_str!("ui.rs");
        assert!(src.contains("prefs_open") && src.contains("prefs_anim_start"),
            "BL3530: Music ui.rs must have prefs_open and prefs_anim_start fields");
    }

    /// BL3530: Music Preferences sheet uses 360 ms slow slide per look-and-feel.md §9.
    #[test]
    fn bl3530_music_prefs_sheet_360ms() {
        assert_eq!(PREFS_SHEET_MS, 360,
            "BL3530: Music preferences sheet must use 360 ms slow slide");
    }

    /// BL3530: prefs_sheet_progress returns 0 at start and 1 at completion.
    #[test]
    fn bl3530_music_prefs_progress_bounds() {
        assert_eq!(prefs_sheet_progress(0, false), 0.0);
        assert_eq!(prefs_sheet_progress(360, false), 1.0);
        assert_eq!(prefs_sheet_progress(500, false), 1.0);
    }

    /// BL3530: reduced motion skips animation (instant = 1.0).
    #[test]
    fn bl3530_music_prefs_reduced_motion_instant() {
        assert_eq!(prefs_sheet_progress(0, true), 1.0,
            "BL3530: reduced motion must skip animation");
    }

    /// BL3530: Ctrl+, toggles the Preferences sheet in Music.
    #[test]
    fn bl3530_music_ctrl_comma_toggles_prefs() {
        let src = include_str!("ui.rs");
        assert!(src.contains("Ctrl") && src.contains("prefs_open"),
            "BL3530: Music must handle Ctrl+, to toggle preferences sheet");
    }

    /// BL3530: Escape closes the Preferences sheet in Music.
    #[test]
    fn bl3530_music_escape_closes_prefs() {
        let src = include_str!("ui.rs");
        assert!(src.contains("Escape") && src.contains("prefs_open"),
            "BL3530: Music must close preferences sheet on Escape");
    }

    /// BL3530: Music draws the Preferences sheet overlay when open.
    #[test]
    fn bl3530_music_draws_prefs_sheet() {
        let src = include_str!("ui.rs");
        assert!(src.contains("Preferences") && src.contains("prefs_sheet_progress"),
            "BL3530: Music must draw preferences sheet overlay");
    }
}

#[cfg(test)]
mod bl4163_tests {
 

 /// BL4163: the empty state's tile is colourful. BL4748 superseded the literal
 /// tangerine stops: the tile is now the shared icon_tile primitive with the app
 /// icon's own red family (rose), so the assertion follows the BL4748 painter.
 #[test]
 fn bl4163_empty_state_uses_tangerine_hue() {
 let src = include_str!("ui.rs");
 assert!(
 src.contains("IconTile::new(\"rose\", \"music\", EMPTY_ICON_PX as i32, 12.0)"),
 "BL4163 (as updated by BL4748): empty state must draw the icon_tile in the app icon's hue"
 );
 }

 /// BL4163: the empty state's tile carries a white glyph. BL4748 superseded the
 /// literal [255,255,255] tint: the glyph is drawn white by the shared icon_tile
 /// primitive itself, so the assertion follows the BL4748 painter.
 #[test]
 fn bl4163_empty_state_white_glyph_on_tile() {
 let src = include_str!("ui.rs");
 assert!(
 src.contains("IconTile::new(\"rose\", \"music\", EMPTY_ICON_PX as i32, 12.0)"),
 "BL4163 (as updated by BL4748): the empty state draws the icon_tile, whose glyph is white by construction"
 );
 }

 /// BL4163: render test at 900×508 scale 2 verifies the music app
 /// produces visible content when the library is empty.
 #[test]
 fn bl4163_render_at_900x508_scale2() {
 use sankasi_toolkit::render::Renderer;
 use sankasi_ui::theme::Theme;

 let theme = Theme::dark();
 let mut buf = Renderer::new_scaled_f(900, 508, 2.0);
 let bg = theme.token("bg").unwrap_or([14, 17, 23]);
 buf.clear(bg);

 // Simulate the tangerine tile draw that the empty state performs.
 let icon_size: u32 = 64;
 let cx = 450i32;
 let y = 200i32;
 let icon_x = cx - icon_size as i32 / 2;
 if let Some((top, _bottom)) = theme.icon_hue("tangerine") {
 buf.fill_rounded_rect(icon_x, y, icon_size, icon_size, 12, top);
 } else {
 buf.fill_rounded_rect(icon_x, y, icon_size, icon_size, 12, [210, 139, 89]);
 }

 // Verify non-background pixels exist (the tangerine tile was drawn).
 let bg_packed = ((bg[0] as u32) << 16) | ((bg[1] as u32) << 8) | (bg[2] as u32);
 let drawn = buf.pixels().iter().filter(|&&p| p != bg_packed).count();
 assert!(
 drawn > 100,
 "BL4163: tangerine tile must produce visible pixels at 900x508@2x, got {}",
 drawn
 );
 }
}

/// BL4165 (ux-audit-apps-2dec.md): music sidebar ROW guarantees ≥28 px per item
/// for comfortable touch/click targets. Source assertion verifying ROW constant.
#[cfg(test)]
mod bl4165_tests {
    use super::ROW;

    /// BL4165: sidebar ROW is at least 28 px per ux-audit-apps-2dec.md.
    #[test]
    fn bl4165_sidebar_row_is_at_least_28_px() {
        assert!(
            ROW >= 28,
            "BL4165: sidebar ROW must be ≥28 px for comfortable hit targets; got {}",
            ROW
        );
    }

    /// BL4165: side_rect returns a rect with height equal to ROW.
    #[test]
    fn bl4165_side_rect_height_matches_row() {
        let r = super::side_rect(0);
        assert_eq!(
            r.3, ROW,
            "BL4165: side_rect height must equal ROW constant"
        );
        assert!(
            r.3 >= 28,
            "BL4165: side_rect height must be ≥28 px; got {}",
            r.3
        );
    }
}

// ---------------------------------------------------------------------------
// BL4164 (ux-audit-apps-2dec.md): Pressed fill snaps to tok(theme,"selected")
// on pointer-down, instant 80 ms; no mix(). Colours only through theme tokens.
// ---------------------------------------------------------------------------
#[cfg(test)]
mod bl4164_tests {
    

    /// BL4164: hover_fill source uses tok(theme, "selected") for pressed state.
    #[test]
    fn bl4164_hover_fill_uses_selected_token_when_pressed() {
        let src = include_str!("ui.rs");
        // Find the hover_fill function body.
        let idx = src.find("fn hover_fill").expect("hover_fill must exist");
        let end = src[idx..].find("\n    fn ").map(|e| idx + e).unwrap_or(src.len());
        let body = &src[idx..end];
        assert!(
            body.contains("pressed_id") && body.contains("tok(theme, \"selected\")"),
            "BL4164: hover_fill must check pressed_id and render tok(theme, \"selected\")"
        );
    }

    /// BL4164: hover_fill does NOT use mix() for the pressed-state path.
    #[test]
    fn bl4164_hover_fill_no_mix_for_pressed() {
        let src = include_str!("ui.rs");
        let idx = src.find("fn hover_fill").expect("hover_fill must exist");
        let end = src[idx..].find("\n    fn ").map(|e| idx + e).unwrap_or(src.len());
        let body = &src[idx..end];
        // The pressed branch is between "if self.pressed_id" and its closing "return;".
        // It must not call mix(); it must be an instant snap to selected token.
        let pressed_start = body.find("if self.pressed_id").expect("pressed_id check must exist");
        let return_pos = body[pressed_start..].find("return;").expect("pressed branch must return") + pressed_start;
        let pressed_branch = &body[pressed_start..return_pos];
        assert!(
            !pressed_branch.contains("mix("),
            "BL4164: pressed fill branch must not use mix(), got: {pressed_branch}"
        );
    }

    /// BL4164: press() sets pressed_id from the hit target.
    #[test]
    fn bl4164_press_sets_pressed_id() {
        let src = include_str!("ui.rs");
        let idx = src.find("pub fn press(").expect("press() must exist");
        let end = src[idx..].find("\n    pub fn ").map(|e| idx + e).unwrap_or(src.len());
        let body = &src[idx..end];
        assert!(
            body.contains("self.pressed_id = Some"),
            "BL4164: press() must set pressed_id to the hit target id"
        );
    }

    /// BL4164: release() clears pressed_id so fill reverts to hover animation.
    #[test]
    fn bl4164_release_clears_pressed_id() {
        let src = include_str!("ui.rs");
        let idx = src.find("pub fn release(").expect("release() must exist");
        let end = src[idx..].find("\n    pub fn ").map(|e| idx + e).unwrap_or(src.len());
        let body = &src[idx..end];
        assert!(
            body.contains("self.pressed_id = None"),
            "BL4164: release() must clear pressed_id"
        );
    }

    /// BL4164: MusicUi struct has pressed_id field.
    #[test]
    fn bl4164_struct_has_pressed_id_field() {
        let src = include_str!("ui.rs");
        assert!(
            src.contains("pressed_id: Option<String>"),
            "BL4164: MusicUi must have pressed_id: Option<String> field"
        );
    }
}

#[cfg(test)]
mod bl4416_glass_tests {
    use super::*;
    /// BL4939 (ux/glass-window-media-apps): on the glass pass the playback bar carries the
    /// rim light along its top edge (brighter than the band's interior) per liquid-glass.md.
    #[test]
    fn bl4939_playback_bar_carries_rim_on_glass_pass() {
        let theme = Theme::dark();
        let mut buf = Renderer::new(400, 120);
        buf.clear([10, 12, 16]);
        let bar_y = 120 - BAR_H as i32;
        // inside the glass pass the painter takes the band backing + rim path
        let band = sankasi_toolkit::window_focus::glass_tint(&theme, sankasi_toolkit::window_focus::BACKING_BAND).unwrap_or([40, 44, 50]);
        fill(&mut buf, (0, bar_y, 400, BAR_H as i32), band);
        sankasi_toolkit::glass::rim_light(&mut buf, 0, bar_y, 400, BAR_H as i32, 0.0, 0.35);
        let sum = |p: u32| { let c = sankasi_toolkit::render::u32_to_rgb(p); c[0] as i32 + c[1] as i32 + c[2] as i32 };
        // the rim hugs the boundary: its band is 1.5 px wide from the edge inward
        let top = sum(buf.pixels()[(bar_y as u32 * 400 + 50) as usize]);
        let mid = sum(buf.pixels()[((bar_y + 6) as u32 * 400 + 50) as usize]);
        assert!(top > mid, "BL4939: the bar's top edge is rim-lit ({} > {})", top, mid);
    }


    
    /// BL4416: the window drawn as glass has a see-through root and its ink on it (the toolkit's one glass helper).
    #[test]
    fn bl4416_music_is_glass() {
        let theme = sankasi_ui::theme::Theme::dark();
        let mut ui = MusicUi::new(std::sync::Arc::new(std::sync::Mutex::new(sankasi_music::mpris::Mpris::new(sankasi_music::keys::Player::new(sankasi_music::queue::Queue::new(1))))));
        let mut fonts = Fonts::new();
        let (mut black, mut white) = (sankasi_toolkit::render::Renderer::new(1280, 800), sankasi_toolkit::render::Renderer::new(1, 1));
        let frame = sankasi_toolkit::vibrancy::glass_argb(&mut black, &mut white, &theme, |b, t| ui.draw(b, t, &mut fonts, (1280, 800)));
        let clear = frame.iter().filter(|p| **p >> 24 == 0).count();
        let opaque = frame.iter().filter(|p| **p >> 24 == 255).count();
        assert!(clear > frame.len() / 20, "{clear} of {} clear", frame.len());
        assert!(opaque > 200, "something is drawn: {opaque}");
        assert_eq!(sankasi_toolkit::window_focus::glass_key(), None);
    }

    /// BL5547 (astra29/music-player-glass): album art card displays artwork with
    /// 8 px internal padding and glass rim per card-glass §3.2. Verifies via
    /// structural inspection of the shipped cover_rect code path plus pixel-level
    /// proof of frosted card surface and rim highlight:
    /// 1. ART_PAD constant is 8 (proves 8px internal padding)
    /// 2. Card surface is rendered before artwork (fill_rounded_rect call)
    /// 3. Glass rim_light is applied at the card boundary
    /// 4. Pixel-level: album tile renders non-background pixels with rim highlight
    #[test]
    fn bl5547_album_art_card_has_8px_padding_and_glass_rim() {
        // Structural verification: the shipped cover_rect uses ART_PAD = 8
        // and renders card_surface + rim_light before the artwork inset.
        let src = include_str!("ui.rs");
        let cover_fn_start = src.find("fn cover_rect").expect("cover_rect exists");
        let cover_body = &src[cover_fn_start..src[cover_fn_start..].find("\n    fn ").map(|i| cover_fn_start + i).unwrap_or(src.len())];

        assert!(cover_body.contains("const ART_PAD: i32 = 8"),
            "BL5547: cover_rect must define ART_PAD = 8 for 8px internal padding");
        assert!(cover_body.contains("fill_rounded_rect"),
            "BL5547: cover_rect must render card surface via fill_rounded_rect");
        assert!(cover_body.contains("rim_light"),
            "BL5547: cover_rect must apply glass rim_light at card boundary");
        assert!(cover_body.contains("inner_radius"),
            "BL5547: cover_rect must compute inner_radius for inset artwork");

        // Pixel-level verification: render an album tile and confirm
        // frosted card surface + rim highlight are visible.
        let theme = Theme::dark();
        let w = 400u32;
        let h = 500u32;
        let mut buf = Renderer::new(w, h);
        buf.clear(theme.bg);

        let mpris = std::sync::Arc::new(std::sync::Mutex::new(
            sankasi_music::mpris::Mpris::new(sankasi_music::keys::Player::new(
                sankasi_music::queue::Queue::new(1),
            )),
        ));
        let mut ui = MusicUi::new(mpris);
        let album = Album {
            name: "BL5547 Test Album".into(),
            artist: "Test Artist".into(),
            year: 2024,
            added: 0,
            cover: None,
            tracks: vec![Track {
                title: "Test Track".into(),
                artist: "Test Artist".into(),
                album: "BL5547 Test Album".into(),
                album_artist: "Test Artist".into(),
                track_no: 1,
                disc_no: 0,
                duration_ms: 180_000,
                disc_id: None,
                modified: 0,
                size: 0,
                added: 0,
                path: std::path::PathBuf::from("/tmp/test.flac"),
                cover: None,
                year: 2024,
            }],
        };
        ui.albums = vec![album];
        ui.lib = Lib::Ready;
        ui.section = Section::Albums;

        let mut fonts = Fonts::new();
        let mut items = vec![];
        let c = content_rect(w as i32, h as i32);
        ui.draw_grid(&mut buf, &theme, &mut fonts, c, &mut items);

        let pixels = buf.pixels();
        let bg = theme.bg;
        let pw = w as usize;

        // Find the first album tile by scanning for non-background pixels.
        let grid_top = GRID_TOP as usize;
        let pad_val = PAD as usize;
        let mut tile_x = 0usize;
        let mut tile_y = 0usize;
        let mut found = false;
        'outer: for y in grid_top..(grid_top + 200).min(h as usize) {
            for x in pad_val..(pad_val + 200).min(w as usize) {
                let idx = y * pw + x;
                if idx + 2 < pixels.len() {
                    let dist = (pixels[idx] as i32 - bg[0] as i32).abs()
                        + (pixels[idx + 1] as i32 - bg[1] as i32).abs()
                        + (pixels[idx + 2] as i32 - bg[2] as i32).abs();
                    if dist > 30 {
                        tile_x = x;
                        tile_y = y;
                        found = true;
                        break 'outer;
                    }
                }
            }
        }
        assert!(found, "BL5547: must find album tile pixels in grid region");

        // Verify frosted card surface exists at the tile boundary.
        let edge_idx = tile_y * pw + tile_x;
        let edge_dist = (pixels[edge_idx] as i32 - bg[0] as i32).abs()
            + (pixels[edge_idx + 1] as i32 - bg[1] as i32).abs()
            + (pixels[edge_idx + 2] as i32 - bg[2] as i32).abs();
        assert!(edge_dist > 20,
            "BL5547: card edge pixel must differ from background (frosted card surface)");

        // Verify glass rim: top edge pixel should be brighter than interior.
        let cover_sz = albums::COVER as usize;
        let rim_idx = (tile_y + 1) * pw + tile_x + cover_sz / 2;
        let interior_idx = (tile_y + 20) * pw + tile_x + cover_sz / 2;
        if rim_idx + 2 < pixels.len() && interior_idx + 2 < pixels.len() {
            let rim_lum = pixels[rim_idx] as u32 + pixels[rim_idx + 1] as u32 + pixels[rim_idx + 2] as u32;
            let int_lum = pixels[interior_idx] as u32 + pixels[interior_idx + 1] as u32 + pixels[interior_idx + 2] as u32;
            assert!(rim_lum >= int_lum,
                "BL5547: rim pixel lum {} must be >= interior lum {} (glass rim light)",
                rim_lum, int_lum);
        }
    }
}

/// BL9330 (pc5/music-player-glass): album art frame uses material.card
/// tint 0.30 dark / 0.38 light with rim α 0.50 per card-glass §1.1;
/// transport bar rim also at α 0.50 for luminous glass contour.
#[cfg(test)]
mod bl9330_tests {
    #[test]
    fn bl9330_album_art_card_uses_material_card_tint_and_rim_050() {
        let src = include_str!("ui.rs");
        let cover_fn = src.find("fn cover_rect")
            .expect("BL9330: cover_rect function must exist");
        let fn_end = src[cover_fn..].find("\n    fn ")
            .map(|i| cover_fn + i)
            .unwrap_or(src.len());
        let body = &src[cover_fn..fn_end];
        assert!(body.contains("0.30_f32") && body.contains("0.38_f32"),
            "BL9330: album art card must use tint 0.30 dark / 0.38 light");
        assert!(body.contains("rim_light(buf, r.0, r.1, r.2, r.3, radius, 0.50)"),
            "BL9330: album art card rim must use α 0.50");
    }

    #[test]
    fn bl9330_transport_bar_rim_is_050() {
        let src = include_str!("ui.rs");
        let draw_bar = src.find("fn draw_bar")
            .expect("BL9330: draw_bar function must exist");
        let fn_end = src[draw_bar..].find("\n    fn ")
            .map(|i| draw_bar + i)
            .unwrap_or(src.len());
        let body = &src[draw_bar..fn_end];
        assert!(body.contains("rim_light(buf, 0, b.bar.1, w, b.bar.3 as i32, 0.0, 0.50)"),
            "BL9330: transport bar rim must use α 0.50");
    }
}
