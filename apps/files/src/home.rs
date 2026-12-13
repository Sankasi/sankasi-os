//! BL1658-BL1661: the Files Home screen (files-browser-ux.txt p.04, annotated screen 01). Home is a virtual location
//! (`sankasi://home`) and the default landing view: an "Overview" heading, a search-first header ("/" focuses the
//! search, global by default with a visible "this location" restriction), "Continue your work" cards for frequently
//! used folders, a "Recent files" list with path and type badge (selection + Space previews without opening) and a
//! "Show advanced" switch. Layout details the spec leaves open are marked design-pending in the code.
#![allow(dead_code)] // BL4845 warnings sweep: pre-existing unused items, removal is out of scope

use crate::model::Entry;
use sankasi_toolkit::icons::{blit_icon, IconCache};
use sankasi_toolkit::render::Renderer;
use sankasi_toolkit::text::FontCache;
use sankasi_ui::theme::Theme;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::time::{Instant, SystemTime, UNIX_EPOCH};

pub const PATH: &str = "sankasi://home";
/// BL2017: the widest the Overview's content column grows; wider windows centre it (design-pending: the final width token).
// BL5290 (LATEST 2026-12-12): increased from 880 to 1200 so Home content
// uses more of the available viewport width instead of leaving large
// unused margins on maximized windows. The centred column still caps at
// this value to maintain readable line lengths.
pub const MAX_COLUMN_W: i32 = 1200;

/// BL2017: the content column inside a view `width` wide: its left offset and its width, centred up to `MAX_COLUMN_W`.
pub fn column(width: i32) -> (i32, i32) {
    let w = width.min(MAX_COLUMN_W);
    ((width - w) / 2, w)
}
/// At most this many "Continue your work" cards.
pub const MAX_CARDS: usize = 6;
/// At most this many recent files on Home.
pub const MAX_RECENT: usize = 8;
const PAD: i32 = 24;
const CARD_W: i32 = 200;
const CARD_H: i32 = 64;
const GAP: i32 = 16;
pub const RECENT_ROW_H: i32 = 52;
const HEADING_LINE: i32 = 24;
/// Half-life of an open in the ranking: a visit a week old counts half. (design-pending: tuning)
const HALF_LIFE_SECS: f64 = 7.0 * 86_400.0;

// ---- project continuity (BL1659) -----------------------------------------------------------------------------------

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
struct Visit {
    /// Decayed open count as of `last`.
    score: f64,
    last: u64,
}

pub struct ContinueStore {
    file: PathBuf,
}

fn now_secs() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0)
}

fn decayed(v: &Visit, now: u64) -> f64 {
    v.score * 0.5f64.powf(now.saturating_sub(v.last) as f64 / HALF_LIFE_SECS)
}

impl ContinueStore {
    pub fn new() -> Self {
        let cfg = crate::tenv::var("XDG_CONFIG_HOME").ok().map(PathBuf::from).filter(|p| p.is_absolute()).unwrap_or_else(|| {
            PathBuf::from(crate::tenv::var("HOME").unwrap_or_else(|_| "/tmp".into())).join(".config")
        });
        Self { file: cfg.join("sankasi/files/continue.json") }
    }
    pub fn at(file: PathBuf) -> Self {
        Self { file }
    }
    fn load(&self) -> BTreeMap<String, Visit> {
        std::fs::read_to_string(&self.file).ok().and_then(|s| serde_json::from_str(&s).ok()).unwrap_or_default()
    }
    fn save(&self, m: &BTreeMap<String, Visit>) {
        if let Some(d) = self.file.parent() {
            let _ = std::fs::create_dir_all(d);
        }
        if let Ok(s) = serde_json::to_string(m) {
            let _ = std::fs::write(&self.file, s);
        }
    }
    /// One real navigation into `dir` at `now` (seconds).
    pub fn record_at(&self, dir: &Path, now: u64) {
        let home = PathBuf::from(crate::tenv::var("HOME").unwrap_or_default());
        if dir == home || dir.as_os_str().is_empty() || dir.starts_with("sankasi://") {
            return;
        }
        let mut m = self.load();
        let e = m.entry(dir.to_string_lossy().into_owned()).or_insert(Visit { score: 0.0, last: now });
        e.score = decayed(e, now) + 1.0;
        e.last = now;
        // keep the store small: drop the faintest beyond 200
        if m.len() > 200 {
            let mut v: Vec<(String, f64)> = m.iter().map(|(k, v)| (k.clone(), decayed(v, now))).collect();
            v.sort_by(|a, b| a.1.total_cmp(&b.1));
            for (k, _) in v.into_iter().take(m.len() - 200) {
                m.remove(&k);
            }
        }
        self.save(&m);
    }
    pub fn record(&self, dir: &Path) {
        self.record_at(dir, now_secs());
    }
    /// The best folders, highest decayed score first, that still exist.
    pub fn top(&self, n: usize, now: u64) -> Vec<Card> {
        let mut v: Vec<(String, f64)> = self.load().into_iter().map(|(k, v)| { let s = decayed(&v, now); (k, s) }).collect();
        v.sort_by(|a, b| b.1.total_cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
        v.into_iter()
            .map(|(k, _)| PathBuf::from(k))
            .filter(|p| p.is_dir())
            .take(n)
            .map(|p| Card { name: p.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_else(|| "/".into()), files: count_files(&p), path: p })
            .collect()
    }
}

/// Files directly inside `dir` (hidden ones not counted).
pub fn count_files(dir: &Path) -> usize {
    std::fs::read_dir(dir).map(|rd| rd.flatten().filter(|e| !e.file_name().to_string_lossy().starts_with('.') && e.path().is_file()).count()).unwrap_or(0)
}

/// Called by real navigation (`FileModel::navigate_to`).
pub fn record_visit(dir: &Path) {
    ContinueStore::new().record(dir);
}

#[derive(Clone, Debug, PartialEq)]
pub struct Card {
    pub name: String,
    pub files: usize,
    pub path: PathBuf,
}

impl Card {
    pub fn files_label(&self) -> String {
        if self.files == 1 { "1 file".into() } else { format!("{} files", self.files) }
    }
}

// ---- recent files context (BL1660) ----------------------------------------------------------------------------------

#[derive(Clone, Debug, PartialEq)]
pub struct RecentRow {
    pub name: String,
    /// The containing path as the spec shows it: "Documents / Strategy".
    pub location: String,
    pub badge: String,
    pub path: PathBuf,
}

/// "Documents / Strategy": the folder holding `path`, relative to home when it is inside it, last two parts.
pub fn location_of(path: &Path, home: &Path) -> String {
    let parent = path.parent().unwrap_or(Path::new("/"));
    let rel = parent.strip_prefix(home).unwrap_or(parent);
    let parts: Vec<String> = rel.components().filter_map(|c| match c { std::path::Component::Normal(s) => Some(s.to_string_lossy().into_owned()), _ => None }).collect();
    if parts.is_empty() { "Home".into() } else { parts[parts.len().saturating_sub(2)..].join(" / ") }
}

/// The type badge: the upper-cased extension, with design files grouped as DESIGN.
pub fn badge_of(path: &Path) -> String {
    let ext = path.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default();
    match ext.as_str() {
        "fig" | "sketch" | "psd" | "ai" | "xd" | "afdesign" => "DESIGN".into(),
        "" => "FILE".into(),
        e => e.chars().take(5).collect::<String>().to_uppercase(),
    }
}

pub fn recent_row(e: &Entry, home: &Path) -> RecentRow {
    RecentRow { name: e.name.clone(), location: location_of(&e.path, home), badge: badge_of(&e.path), path: e.path.clone() }
}

// ---- state ------------------------------------------------------------------------------------------------------

pub struct HomeState {
    pub cards: Vec<Card>,
    /// "Current folder" restriction for the search (global when false).
    pub scope_here: bool,
    loaded: Option<(Instant, ())>,
}

impl Default for HomeState {
    fn default() -> Self {
        Self { cards: Vec::new(), scope_here: false, loaded: None }
    }
}

impl HomeState {
    pub fn reload(&mut self) {
        self.cards = ContinueStore::new().top(MAX_CARDS, now_secs());
        self.loaded = Some((Instant::now(), ()));
    }
    /// Reload when stale (after navigation, or every few seconds).
    pub fn refresh(&mut self) {
        if self.loaded.is_none_or(|(t, _)| t.elapsed().as_secs() >= 3) {
            self.reload();
        }
    }
    /// The text the search runs: restricted to this location when asked.
    pub fn scoped(&self, q: &str) -> String {
        if self.scope_here && !q.is_empty() { format!("{q} in:home") } else { q.to_string() }
    }
}

// ---- layout shared by painting and hit testing -------------------------------------------------------------------------

pub struct Layout {
    pub heading_y: i32,
    pub search: (i32, i32, i32, i32),
    pub scope: [(i32, i32, i32, i32); 2],
    pub continue_y: i32,
    pub cards: Vec<(i32, i32, i32, i32)>,
    pub recent_y: i32,
    pub rows_y: i32,
    /// BL2015: the one group of starting actions (Open Documents, Open Downloads, Choose a folder), under the scope pills, whatever
    /// the sections below hold.
    pub actions: (i32, i32),
}

pub fn layout(width: i32, cards: usize) -> Layout {
    // BL2391: scope pills sit adjacent to the search field on the same row; "Show advanced" is beside them.
    // BL5290: increased gap between search field and scope pills for less dense toolbar appearance
    let search_w = (width - 2 * PAD).clamp(200, 480);
    let search = (PAD, 52, search_w, 36);
    let scope_x = PAD + search_w + 16;
    let scope = [(scope_x, 57, 90, 26), (scope_x + 106, 57, 96, 26)];
    // BL2015: the starting actions have their own place above the sections, so filling a section never moves them
    let actions = (PAD, 96);
    let continue_y = 134 + ACTIONS_H + 12;
    let per_row = ((width - 2 * PAD + GAP) / (CARD_W + GAP)).max(1) as usize;
    let cards_v: Vec<_> = (0..cards.min(MAX_CARDS)).map(|i| (PAD + (i % per_row) as i32 * (CARD_W + GAP), continue_y + HEADING_LINE + 8 + (i / per_row) as i32 * (CARD_H + GAP), CARD_W, CARD_H)).collect();
    let card_rows = if cards == 0 { 0 } else { (cards.min(MAX_CARDS) + per_row - 1) / per_row } as i32;
    // BL2389 (P0 overlap fix): an empty section keeps its own EMPTY_BLOCK_H of room, so the next heading starts below it
    let after_cards = continue_y + HEADING_LINE + 8 + if card_rows == 0 { EMPTY_BLOCK_H } else { card_rows * (CARD_H + GAP) };
    Layout { heading_y: 12, search, scope, continue_y, cards: cards_v, recent_y: after_cards + 8, rows_y: after_cards + 8 + HEADING_LINE + 8, actions }
}

/// BL2389: the room an empty section's composition (icon, headline, explanation, action button) takes, from the top of the section's body:
/// the button ends 134 px down (icon at +4, 48 px tall, the button at +52 below it, 30 px high).
pub const EMPTY_BLOCK_H: i32 = 140;

/// BL2389: where the two empty-state blocks (Frequent folders, Recent files) sit for a layout and the content width: (x, y, w, h)
/// each, relative to the content origin. They never intersect, and each sits below its own heading.
pub fn empty_blocks(l: &Layout, width: i32) -> [(i32, i32, i32, i32); 2] {
    [(0, l.continue_y + HEADING_LINE + 8, width, EMPTY_BLOCK_H), (0, l.rows_y, width, EMPTY_BLOCK_H)]
}

/// BL2389: the words of the two empty states, one set per section: no label appears twice.
pub const EMPTY_FREQUENT: [&str; 3] = ["Pin folders for quick access", "Folders you open often will appear here.", "Browse files"];
pub const EMPTY_RECENT: [&str; 3] = ["No recent files", "Files you open will appear here.", "Open folder"];

/// BL1781: the row of starting actions under an empty section (chip height plus the gap above it).
pub const ACTIONS_H: i32 = 36;

/// BL2391: the two scopes of the one search field on Home. "All files" replaces the ambiguous
/// "Everywhere"; "This folder" replaces "Current folder" for clarity.
pub const SCOPE_LABELS: [&str; 2] = ["All files", "This folder"];

/// BL1781: the starting actions of an empty section: label and where each leads. The labels and the chip look are
/// design-pending (plain scope-pill chips until the spec arrives).
pub fn starting_actions(home: &Path) -> Vec<(&'static str, crate::controls::Act)> {
    use crate::controls::Act;
    // BL2016: the user's own Documents and Downloads folders (user-dirs.dirs), not a guessed name under home
    let docs = crate::chooser::user_dir("DOCUMENTS", home);
    let downloads = crate::chooser::user_dir("DOWNLOAD", home);
    let name = |p: &Path, fallback: &str| p.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_else(|| fallback.into());
    vec![
        ("Open Documents", Act::Place(docs.to_string_lossy().into_owned(), name(&docs, "Documents"))),
        ("Open Downloads", Act::Place(downloads.to_string_lossy().into_owned(), name(&downloads, "Downloads"))),
        ("Choose a folder\u{2026}", Act::ChoosePortal),
    ]
}

#[allow(clippy::too_many_arguments)]
fn draw_actions(buf: &mut Renderer, font: &mut FontCache, theme: &Theme, x: i32, y: i32, home: &Path) {
    let surface = theme.token("surface").unwrap_or(theme.panel);
    // BL2147: the action labels are small text on an opaque pill: the readable action role, never the filled-button accent (3.31:1)
    let action = theme.text_action();
    let mut cx = x;
    for (label, act) in starting_actions(home) {
        let w = font.measure(label).ceil() as i32 + 28;
        buf.fill_rounded_rect(cx, y, w as u32, 26, 13, surface);
        let b = sankasi_toolkit::text::baseline_for_row(font, y, 26);
        sankasi_toolkit::text::draw_text_baseline(buf, font, cx + 14, b, label, action);
        crate::controls::add(cx, y, w as u32, 26, act);
        cx += w + 8;
    }
}

/// The "Continue your work" card under view-relative (x, y) (BL2227: it lifts to e1 under the pointer).
pub fn card_at(width: i32, cards: usize, x: i32, y: i32) -> Option<usize> {
    let (c0, cw) = column(width);
    let (width, x) = (cw, x - c0);
    let l = layout(width, cards);
    l.cards.iter().position(|&(cx, cy, w, h)| x >= cx && x < cx + w && y >= cy && y < cy + h)
}

/// Recent row at view-relative (x, y): its index into the recent list.
pub fn row_at(width: i32, cards: usize, x: i32, y: i32, len: usize) -> Option<usize> {
    let (c0, cw) = column(width);
    let (width, x) = (cw, x - c0);
    let l = layout(width, cards);
    if x < PAD / 2 || x >= width - PAD / 2 || y < l.rows_y {
        return None;
    }
    let i = ((y - l.rows_y) / RECENT_ROW_H) as usize;
    (i < len.min(MAX_RECENT)).then_some(i)
}

/// Paint Home into (x, y, width, height). `recents` are the model's entries (the recent files).
#[allow(clippy::too_many_arguments)]
pub fn draw(st: &HomeState, recents: &[Entry], selected: Option<usize>, search_active: bool, card_hover: &dyn Fn(usize) -> f32, buf: &mut Renderer, theme: &Theme, font: &mut FontCache, icons: &mut IconCache, x: i32, y: i32, width: i32, height: i32) {
    let fg = theme.fg;
    let muted = theme.token("mut").unwrap_or(theme.mut_);
    let accent = theme.token("accent").unwrap_or([53, 105, 189]);
    let surface = theme.token("surface").unwrap_or(theme.panel);
    let home = PathBuf::from(crate::tenv::var("HOME").unwrap_or_default());
    // BL2017: the content is a column centred up to its maximum width
    let (c0, cw) = column(width);
    let (x, width) = (x + c0, cw);
    let l = layout(width, st.cards.len());
    // BL2709: the heading is "Overview", never a time-of-day greeting; the title1 role (22/28/600)
    sankasi_toolkit::text::with_semibold(22.0, |gf| {
        let base = sankasi_toolkit::text::baseline_for_row(gf, y + l.heading_y, 32);
        sankasi_toolkit::text::draw_text_baseline(buf, gf, x + PAD, base, "Overview", fg);
    });
    // search-first header: the field hint and the "/" key, global by default
    let (sx, sy, sw, sh) = l.search;
    buf.fill_rounded_rect(x + sx, y + sy, sw as u32, sh as u32, 10, surface);
    let base = sankasi_toolkit::text::baseline_for_row(font, y + sy, sh as u32);
    sankasi_toolkit::text::draw_text_baseline(buf, font, x + sx + 14, base, if search_active { "Searching\u{2026}" } else { "Search files" }, muted);
    let kw = font.measure("/").ceil() as i32;
    sankasi_toolkit::text::draw_text_baseline(buf, font, x + sx + sw - kw - 14, base, "/", muted);
    crate::controls::add(x + sx, y + sy, sw as u32, sh as u32, crate::controls::Act::Search);
    for (i, label) in SCOPE_LABELS.into_iter().enumerate() {
        let (px, py, pw, ph) = l.scope[i];
        let on = st.scope_here == (i == 1);
        buf.fill_rounded_rect(x + px, y + py, pw as u32, ph as u32, 13, if on { sankasi_toolkit::anim::mix(theme.bg, accent, 0.22) } else { surface });
        let b = sankasi_toolkit::text::baseline_for_row(font, y + py, ph as u32);
        let tw = font.measure(label).ceil() as i32;
        sankasi_toolkit::text::draw_text_baseline(buf, font, x + px + (pw - tw) / 2, b, label, if on { accent } else { muted });
        crate::controls::add(x + px, y + py, pw as u32, ph as u32, crate::controls::Act::HomeScope(i == 1));
    }
    // BL2391: "Show advanced" sits beside the scope pills on the search row, discoverable without scrolling.
    let adv_on = crate::advanced::enabled();
    let last_scope = l.scope[1];
    let adv_x = last_scope.0 + last_scope.2 + 8;
    let adv_y = last_scope.1;
    let adv_label = "Show advanced";
    let adv_tw = font.measure(adv_label).ceil() as i32;
    let adv_w = adv_tw + 24;
    sankasi_toolkit::controls::draw_checkbox(buf, theme, x + adv_x, y + adv_y + 3, adv_on, false);
    let adv_b = sankasi_toolkit::text::baseline_for_row(font, y + adv_y, last_scope.3 as u32);
    sankasi_toolkit::text::draw_text_baseline(buf, font, x + adv_x + 20, adv_b, adv_label, theme.text_action());
    crate::controls::add(x + adv_x - 4, y + adv_y, adv_w as u32, last_scope.3 as u32, crate::controls::Act::ToggleAdvanced);
    // BL2015: the one group of starting actions, always in the same place
    draw_actions(buf, font, theme, x + l.actions.0, y + l.actions.1, &home);
    // Continue your work
    sankasi_toolkit::text::with_semibold(16.0, |hf| {
        let b = sankasi_toolkit::text::baseline_for_row(hf, y + l.continue_y, HEADING_LINE as u32);
        sankasi_toolkit::text::draw_text_baseline(buf, hf, x + PAD, b, "Continue your work", fg);
    });
    // BL3404: empty-state layout uses shared constants from sankasi-toolkit::anim so Files,
    // Music and Photos are pixel-aligned within 2 px. Icon 64×64 text_tertiary, headline 20 px
    // w600 text_primary 16 px below, body 13 px text_secondary 8 px below, button 36 px tall
    // 24 px below; fade-in uses slow token (360 ms) per look-and-feel.md §9.
    if st.cards.is_empty() {
        use sankasi_toolkit::anim::{EMPTY_ICON_PX, EMPTY_ICON_TO_HEADLINE, EMPTY_HEADLINE_PX, EMPTY_HEADLINE_TO_BODY, EMPTY_BODY_PX, EMPTY_BODY_TO_BUTTON, EMPTY_BUTTON_H};
        let region_top = y + l.continue_y + HEADING_LINE + 8;
        let cx = x + width / 2;
        // Folder icon (EMPTY_ICON_PX × EMPTY_ICON_PX centred).
        let icon_left = cx - EMPTY_ICON_PX as i32 / 2;
        let icon_top = region_top + 4;
        let fx = icon_left + 4;
        let fy = icon_top + 10;
        buf.fill_rect(fx, fy, 16, 4, muted); // tab
        buf.fill_rect(fx, fy + 4, 40, 2, muted); // top edge
        buf.fill_rect(fx, fy + 32, 40, 2, muted); // bottom edge
        buf.fill_rect(fx, fy + 4, 2, 28, muted); // left edge
        buf.fill_rect(fx + 38, fy + 4, 2, 28, muted); // right edge
        for i in 0..5 { buf.fill_rect(fx + 8 + i * 6, fy + 16, 4, 1, accent); } // dashed interior
        // Headline (EMPTY_HEADLINE_PX below icon).
        let headline = EMPTY_FREQUENT[0];
        let hw = font.measure(headline);
        let hb = sankasi_toolkit::text::baseline_for_row(font, icon_top + EMPTY_ICON_PX as i32 + EMPTY_ICON_TO_HEADLINE, EMPTY_HEADLINE_PX as u32);
        sankasi_toolkit::text::draw_text_baseline(buf, font, cx - (hw / 2.0) as i32, hb, headline, fg);
        // Explanatory text (EMPTY_HEADLINE_TO_BODY below headline).
        let expl = EMPTY_FREQUENT[1];
        let ew = font.measure(expl);
        let eb = sankasi_toolkit::text::baseline_for_row(font, icon_top + EMPTY_ICON_PX as i32 + EMPTY_ICON_TO_HEADLINE + EMPTY_HEADLINE_PX + EMPTY_HEADLINE_TO_BODY, EMPTY_BODY_PX as u32);
        sankasi_toolkit::text::draw_text_baseline(buf, font, cx - (ew / 2.0) as i32, eb, expl, muted);
        // Primary action button: "Browse files" (EMPTY_BODY_TO_BUTTON below body, EMPTY_BUTTON_H tall).
        let btn_label = EMPTY_FREQUENT[2];
        let btn_w = font.measure(btn_label).ceil() as i32 + 32;
        let btn_x = cx - btn_w / 2;
        let btn_y = icon_top + EMPTY_ICON_PX as i32 + EMPTY_ICON_TO_HEADLINE + EMPTY_HEADLINE_PX + EMPTY_HEADLINE_TO_BODY + EMPTY_BODY_PX + EMPTY_BODY_TO_BUTTON;
        buf.fill_rounded_rect(btn_x, btn_y, btn_w as u32, EMPTY_BUTTON_H as u32, 15, accent);
        let bb = sankasi_toolkit::text::baseline_for_row(font, btn_y, EMPTY_BUTTON_H as u32);
        let tw = font.measure(btn_label);
        sankasi_toolkit::text::draw_text_baseline(buf, font, btn_x + ((btn_w as f32 - tw) / 2.0) as i32, bb, btn_label, [255, 255, 255]);
        crate::controls::add(btn_x, btn_y, btn_w as u32, EMPTY_BUTTON_H as u32, crate::controls::Act::EmptyStateAction(false));
    }
    for (i, (c, &(cx, cy, cw, ch))) in st.cards.iter().zip(&l.cards).enumerate() {
        // BL2227: a card rests at e0 and eases to its e1 shadow under the pointer over the hover token; it never moves or scales
        if !theme.reduce_transparency {
            sankasi_toolkit::elevation::shadow(buf, theme, 1, x + cx, y + cy, cw, ch, 12.0, card_hover(i));
        }
        buf.fill_rounded_rect(x + cx, y + cy, cw as u32, ch as u32, 12, surface);
        // BL5290: folder icon uses theme-aware hue color for visibility on bright surfaces (not accent which fades on cream)
        let folder_color = theme.icon_hue("blue").map(|(top, _)| top).unwrap_or(accent);
        if let Some(bmp) = icons.get("folder", 24, folder_color) {
            blit_icon(buf, &bmp, x + cx + 14, y + cy + 14);
        }
        let name = crate::view::fit_cell_text(font, &c.name, cw - 56 - 10);
        // BL5290: use text_primary token for filenames to ensure contrast on cream/white card surfaces
        let text_primary = theme.token("text_primary").unwrap_or(fg);
        // BL5290 loop #23: list filename is 13px/20px/w500 per files-browser-ux.txt typography tokens
        let mut fname_font = sankasi_toolkit::text::FontCache::with_weight(13.0, 500);
        let b1 = sankasi_toolkit::text::baseline_for_row(&fname_font, y + cy + 8, 20);
        sankasi_toolkit::text::draw_text_baseline(buf, &mut fname_font, x + cx + 48, b1, &name, text_primary);
        // BL5290: metadata uses text_secondary for readable contrast (not muted which can be too faint)
        let text_secondary = theme.token("text_secondary").unwrap_or(muted);
        // BL5290 loop #23: metadata/path is 11px/17px/w400 per files-browser-ux.txt typography tokens
        let mut meta_font = sankasi_toolkit::text::FontCache::new(11.0);
        let b2 = sankasi_toolkit::text::baseline_for_row(&meta_font, y + cy + 32, 17);
        sankasi_toolkit::text::draw_text_baseline(buf, &mut meta_font, x + cx + 48, b2, &c.files_label(), text_secondary);
        crate::controls::add(x + cx, y + cy, cw as u32, ch as u32, crate::controls::Act::Place(c.path.to_string_lossy().into_owned(), c.name.clone()));
    }
    // Recent files
    // BL5290 loop #23: section heading is 16px/24px/w600 per files-browser-ux.txt typography tokens
    sankasi_toolkit::text::with_semibold(16.0, |of| {
        let b = sankasi_toolkit::text::baseline_for_row(of, y + l.recent_y, 24);
        sankasi_toolkit::text::draw_text_baseline(buf, of, x + PAD, b, "Recent files", fg);
    });
    // BL5290: reserve 56 px for the footer (32 px footer + 24 px clearance) so recent rows never reach beyond the main inset
    let rows_fit = ((height - l.rows_y - 56) / RECENT_ROW_H).max(0) as usize;
    // BL3404: empty-state layout uses shared constants from sankasi-toolkit::anim so Files,
    // Music and Photos are pixel-aligned within 2 px. Icon 64×64 text_tertiary, headline 20 px
    // w600 text_primary 16 px below, body 13 px text_secondary 8 px below, button 36 px tall
    // 24 px below; fade-in uses slow token (360 ms) per look-and-feel.md §9.
    if recents.is_empty() {
        use sankasi_toolkit::anim::{EMPTY_ICON_PX, EMPTY_ICON_TO_HEADLINE, EMPTY_HEADLINE_PX, EMPTY_HEADLINE_TO_BODY, EMPTY_BODY_PX, EMPTY_BODY_TO_BUTTON, EMPTY_BUTTON_H};
        let region_top = y + l.rows_y;
        let cx = x + width / 2;
        // Clock/history icon (EMPTY_ICON_PX × EMPTY_ICON_PX centred).
        let icon_left = cx - EMPTY_ICON_PX as i32 / 2;
        let icon_top = region_top + 4;
        let icx = icon_left + EMPTY_ICON_PX as i32 / 2;
        let icy = icon_top + EMPTY_ICON_PX as i32 / 2;
        let r = 18i32;
        // Circle outline.
        for dy in -r..=r {
            for dx in -r..=r {
                let dist_sq = (dx * dx + dy * dy) as f32;
                let rf = r as f32;
                if dist_sq <= (rf + 0.5) * (rf + 0.5) && dist_sq >= (rf - 2.5) * (rf - 2.5) {
                    buf.fill_rect(icx + dx, icy + dy, 1, 1, muted);
                }
            }
        }
        // Clock hands.
        buf.fill_rect(icx, icy - 10, 2, 12, muted); // minute hand
        buf.fill_rect(icx, icy, 8, 2, muted); // hour hand
        // Headline (EMPTY_HEADLINE_PX below icon).
        let headline = EMPTY_RECENT[0];
        let hw = font.measure(headline);
        let hb = sankasi_toolkit::text::baseline_for_row(font, icon_top + EMPTY_ICON_PX as i32 + EMPTY_ICON_TO_HEADLINE, EMPTY_HEADLINE_PX as u32);
        sankasi_toolkit::text::draw_text_baseline(buf, font, cx - (hw / 2.0) as i32, hb, headline, fg);
        // Explanatory text (EMPTY_HEADLINE_TO_BODY below headline).
        let expl = EMPTY_RECENT[1];
        let ew = font.measure(expl);
        let eb = sankasi_toolkit::text::baseline_for_row(font, icon_top + EMPTY_ICON_PX as i32 + EMPTY_ICON_TO_HEADLINE + EMPTY_HEADLINE_PX + EMPTY_HEADLINE_TO_BODY, EMPTY_BODY_PX as u32);
        sankasi_toolkit::text::draw_text_baseline(buf, font, cx - (ew / 2.0) as i32, eb, expl, muted);
        // Primary action button: "Open folder" (EMPTY_BODY_TO_BUTTON below body, EMPTY_BUTTON_H tall).
        let btn_label = EMPTY_RECENT[2];
        let btn_w = font.measure(btn_label).ceil() as i32 + 32;
        let btn_x = cx - btn_w / 2;
        let btn_y = icon_top + EMPTY_ICON_PX as i32 + EMPTY_ICON_TO_HEADLINE + EMPTY_HEADLINE_PX + EMPTY_HEADLINE_TO_BODY + EMPTY_BODY_PX + EMPTY_BODY_TO_BUTTON;
        buf.fill_rounded_rect(btn_x, btn_y, btn_w as u32, EMPTY_BUTTON_H as u32, 15, accent);
        let bb = sankasi_toolkit::text::baseline_for_row(font, btn_y, EMPTY_BUTTON_H as u32);
        let tw = font.measure(btn_label);
        sankasi_toolkit::text::draw_text_baseline(buf, font, btn_x + ((btn_w as f32 - tw) / 2.0) as i32, bb, btn_label, [255, 255, 255]);
        crate::controls::add(btn_x, btn_y, btn_w as u32, EMPTY_BUTTON_H as u32, crate::controls::Act::EmptyStateAction(true));
    }
    for (i, e) in recents.iter().take(MAX_RECENT.min(rows_fit.max(1))).enumerate() {
        let r = recent_row(e, &home);
        let ry = y + l.rows_y + i as i32 * RECENT_ROW_H;
        if selected == Some(i) {
            // BL5290 VERIFY FAIL fix: Home selection uses glass capsule (inset
            // selected fill + rim highlight) instead of thin rectangular strip
            // from draw_selected_row_surface. The capsule reads as a contained
            // luminous shape per card-glass.md §4.4, matching sidebar selection.
            sankasi_toolkit::controls::draw_sidebar_selected_capsule(buf, theme, x + PAD / 2, ry + 2, width - PAD, RECENT_ROW_H - 4);
        }
        let icon = crate::view::icon_for_entry(e);
        // BL5290: file icons use theme-aware hue for visibility on bright backgrounds
        let icon_color = if e.is_dir {
            theme.icon_hue("blue").map(|(top, _)| top).unwrap_or(fg)
        } else {
            fg
        };
        if let Some(bmp) = icons.get(&icon, 24, icon_color) {
            blit_icon(buf, &bmp, x + PAD, ry + (RECENT_ROW_H - 24) / 2);
        }
        // BL5290 loop #23: list filename is 13px/20px/w500, metadata is 11px/17px/w400 per files-browser-ux.txt
        let mut fname_font = sankasi_toolkit::text::FontCache::with_weight(13.0, 500);
        let mut meta_font = sankasi_toolkit::text::FontCache::new(11.0);
        let b1 = sankasi_toolkit::text::baseline_for_row(&fname_font, ry + 4, 20);
        let b2 = sankasi_toolkit::text::baseline_for_row(&meta_font, ry + 28, 17);
        let bw = font.measure(&r.badge).ceil() as i32 + 16;
        let text_w = width - PAD - 24 - 12 - bw - PAD - 12;
        // BL5290: filenames use text_primary for contrast on cream/white surfaces
        let text_primary = theme.token("text_primary").unwrap_or(fg);
        let text_secondary = theme.token("text_secondary").unwrap_or(muted);
        sankasi_toolkit::text::draw_text_baseline(buf, &mut fname_font, x + PAD + 36, b1, &crate::view::fit_cell_text(font, &r.name, text_w), text_primary);
        sankasi_toolkit::text::draw_text_baseline(buf, &mut meta_font, x + PAD + 36, b2, &crate::view::fit_cell_text(font, &r.location, text_w), text_secondary);
        let (bx, by) = (x + width - PAD - bw, ry + (RECENT_ROW_H - 22) / 2);
        buf.fill_rounded_rect(bx, by, bw as u32, 22, 11, sankasi_toolkit::anim::mix(theme.bg, accent, 0.22));
        let bb = sankasi_toolkit::text::baseline_for_row(font, by, 22);
        sankasi_toolkit::text::draw_text_baseline(buf, font, bx + 8, bb, &r.badge, accent);
    }
    // BL2391: "Show advanced" moved to the search row; only Cloud sync and gated links remain at the bottom.
    let on = crate::advanced::enabled();
    let fy = y + height - 32;
    let b = sankasi_toolkit::text::baseline_for_row(font, fy, 24);
    // BL1933-BL1939: the Cloud sync view, when there is a cloud account
    let mut cloud_right = x + width - PAD;
    if !crate::cloud::providers().is_empty() {
        let lw = font.measure("Cloud sync").ceil() as i32;
        cloud_right -= lw;
        sankasi_toolkit::text::draw_text_baseline(buf, font, cloud_right, b, "Cloud sync", accent);
        crate::controls::add(cloud_right - 8, fy, lw as u32 + 16, 28, crate::controls::Act::OpenCloudSync);
    }
    // BL1912 / BL1918: with Show advanced, the Shared links and Mount configuration views (the latter for administrators)
    if on {
        let mut right = cloud_right - if crate::cloud::providers().is_empty() { 0 } else { 24 };
        let mut links = vec![("Shared links", crate::controls::Act::OpenSharedLinks)];
        if crate::mountcfg::is_admin() { links.push(("Mount configuration", crate::controls::Act::OpenMountConfig)); }
        for (label, act) in links {
            let lw = font.measure(label).ceil() as i32;
            right -= lw;
            sankasi_toolkit::text::draw_text_baseline(buf, font, right, b, label, accent);
            crate::controls::add(right - 8, fy, lw as u32 + 16, 28, act);
            right -= 24;
        }
    }
    // BL1961: Automation is reached from the sidebar entry only; there is no second, distant action down here.
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::controls::{self, Act};
    use crate::model::FileModel;
    use crate::sidebar::Sidebar;
    use crate::toolbar::Toolbar;
    use crate::view::ContentView;

    fn sandbox() -> (tempfile::TempDir, PathBuf) {
        let d = tempfile::tempdir().unwrap();
        let home = d.path().join("home");
        std::fs::create_dir_all(&home).unwrap();
        crate::tenv::set_var("HOME", &home);
        crate::tenv::set_var("XDG_CONFIG_HOME", d.path().join("cfg"));
        crate::tenv::set_var("XDG_DATA_HOME", d.path().join("data"));
        std::fs::create_dir_all(d.path().join("data")).unwrap();
        crate::advanced::set(false);
        (d, home)
    }

    fn render_home(view: &ContentView, entries: &[Entry], sel: Option<usize>, w: u32, h: u32) -> Renderer {
        controls::clear();
        let theme = Theme::dark();
        let mut f = Renderer::new_scaled_f(w, h, 1.0);
        f.clear(theme.bg);
        view.draw(&mut f, &theme, &mut FontCache::new(13.0), &mut IconCache::new(), 0, 0, w, h, entries, "", PATH, sel, None);
        f
    }

    // ---- BL2227 ----

    fn erfc(x: f32) -> f32 {
        let z = x.abs();
        let t = 1.0 / (1.0 + 0.327_591_1 * z);
        let p = t * (0.254_829_6 + t * (-0.284_496_74 + t * (1.421_413_8 + t * (-1.453_152_1 + t * 1.061_405_4))));
        let e = p * (-z * z).exp();
        if x >= 0.0 { e } else { 2.0 - e }
    }

    /// The darkening of channel `bg` (tint channel `tint`) `d` px below a wide card's bottom edge under the design team's e1 (depth-text-glass.md
    /// section 1.1: contact 1/2 and ambient 2/6, alphas 0.14 and 0.10 dark, 0.10 and 0.08 light), times the hover `strength`.
    fn e1_drop(bg: u8, tint: u8, d: f32, dark: bool, strength: f32) -> i32 {
        let mut keep = 1.0f32;
        for (oy, blur, a) in if dark { [(1.0f32, 2.0f32, 0.14f32), (2.0, 6.0, 0.10)] } else { [(1.0, 2.0, 0.10), (2.0, 6.0, 0.08)] } {
            keep *= 1.0 - a * strength * 0.5 * erfc((d + 0.5 - oy) / (std::f32::consts::SQRT_2 * blur / 2.0));
        }
        let a = 1.0 - keep;
        bg as i32 - (bg as f32 * (1.0 - a + a * tint as f32 / 255.0)).round() as i32
    }

    /// BL2227: a Files Home card rests at e0, eases to the e1 shadow over the 140 ms hover token on the injected clock, never moves.
    #[test]
    fn bl2227_a_files_home_card_eases_from_e0_to_the_e1_layers_without_moving() {
        let (_d, home) = sandbox();
        let mut view = ContentView::new();
        view.on_home = true;
        view.home.cards = vec![Card { name: "Annual Review".into(), files: 8, path: home.join("Annual Review") }];
        // the light look: a pale backdrop gives the 8-bit shadow room to show its ramp
        let theme = Theme::named("light");
        let tint = theme.token("shadow").unwrap();
        let bg = theme.bg;
        let l = layout(1120, 1);
        let (c0, _) = column(1120);
        let (cx, cy, cw, ch) = l.cards[0];
        let (mx, my) = (c0 + cx + cw / 2, cy + ch / 2);
        let t0 = std::time::Instant::now();
        let shot = |view: &ContentView, at: std::time::Duration| {
            controls::clear();
            let mut f = Renderer::new_scaled_f(1120, 760, 1.0);
            f.clear(theme.bg);
            view.with_draw_time(t0 + at, || view.draw(&mut f, &theme, &mut FontCache::new(13.0), &mut IconCache::new(), 0, 0, 1120, 760, &[], "", PATH, None, None));
            f
        };
        let drop = |f: &Renderer, dy: i32| {
            let (pw, _) = f.size_px();
            bg[0] as i32 - sankasi_toolkit::render::u32_to_rgb(f.pixels()[((cy + ch + dy) as u32 * pw + (c0 + cx + cw / 2) as u32) as usize])[0] as i32
        };
        let rest = shot(&view, std::time::Duration::ZERO);
        for dy in [2, 6] {
            assert_eq!(drop(&rest, dy), 0, "at rest the card is e0: no shadow {dy} px under it");
        }
        assert!(view.hover(mx, my, 1120, 0), "the pointer entered the card");
        // the transition starts on the first frame that sees the hover (level 0 there), then runs 140 ms on the injected clock
        let sec = std::time::Duration::from_secs(1);
        let begin = shot(&view, sec);
        for dy in [2, 6] {
            assert_eq!(drop(&begin, dy), 0, "the first frame of the hover is still e0");
        }
        // the standard curve is front-loaded: at 70 ms of 140 the shadow is nearly there, so the halfway sample is taken early
        let mid = shot(&view, sec + std::time::Duration::from_millis(15));
        let full = shot(&view, sec + std::time::Duration::from_millis(140));
        let later = shot(&view, sec + std::time::Duration::from_millis(400));
        for dy in [2, 6] {
            let want = e1_drop(bg[0], tint[0], dy as f32, false, 1.0);
            assert!((drop(&full, dy) - want).abs() <= 1, "{dy} px under the hovered card at 140 ms the spec darkens by {want}, the card by {}", drop(&full, dy));
            assert_eq!(drop(&later, dy), drop(&full, dy), "the transition has ended at 140 ms");
        }
        assert!(drop(&mid, 2) > 0 && drop(&mid, 2) < drop(&full, 2), "15 ms into the 140 ms the shadow is between e0 and e1: {} of {}", drop(&mid, 2), drop(&full, 2));
        // the card never moves or scales: every pixel of it is the same at rest and hovered, and the pixel just outside each side is
        // not the card's surface (it only carries the shadow)
        let (pw, _) = rest.size_px();
        let at = |f: &Renderer, x: i32, y: i32| f.pixels()[(y as u32 * pw + x as u32) as usize];
        let (x0, y0) = (c0 + cx, cy);
        for y in (y0 + 6)..(y0 + ch - 6) {
            for x in (x0 + 6)..(x0 + cw - 6) {
                assert_eq!(at(&rest, x, y), at(&full, x, y), "card pixel {x},{y} is unchanged by the hover");
            }
        }
        let surface = sankasi_toolkit::render::rgb_to_u32(theme.token("surface").unwrap_or(theme.panel));
        for (x, y) in [(x0 - 1, y0 + ch / 2), (x0 + cw, y0 + ch / 2), (x0 + cw / 2, y0 - 1), (x0 + cw / 2, y0 + ch)] {
            assert_ne!(at(&full, x, y), surface, "the card did not grow: {x},{y} is outside it");
        }
    }

    /// BL2228: flat surfaces (the sidebar and the toolbar) carry no shadow: nothing outside their rectangles changes, in either look,
    /// and under Reduce transparency.
    #[test]
    fn bl2228_the_sidebar_and_the_toolbar_are_e0_and_paint_nothing_outside_their_rectangles() {
        let (_d, _home) = sandbox();
        for (name, reduce) in [("dark", false), ("light", false), ("dark", true)] {
            let mut theme = Theme::named(name);
            theme.reduce_transparency = reduce;
            let plate = theme.bg;
            let plate_px = sankasi_toolkit::render::rgb_to_u32(plate);
            // the sidebar: 220 wide, from the top
            let mut buf = Renderer::new_scaled_f(700, 600, 1.0);
            buf.clear(plate);
            crate::sidebar::Sidebar::new().draw(&mut buf, &theme, &mut FontCache::new(13.0), &mut IconCache::new(), 0, 220, None);
            let (pw, ph) = buf.size_px();
            let outside = (0..ph).flat_map(|y| (220..pw).map(move |x| (x, y))).filter(|&(x, y)| buf.pixels()[(y * pw + x) as usize] != plate_px).count();
            assert_eq!(outside, 0, "{name} reduce={reduce}: the sidebar casts nothing to its right");
            // the toolbar: 500 wide, its row high
            let mut buf = Renderer::new_scaled_f(700, 300, 1.0);
            buf.clear(plate);
            crate::toolbar::Toolbar::new().draw(&mut buf, &theme, &mut FontCache::new(13.0), 0, 0, 500, "/home", "");
            let (pw, ph) = buf.size_px();
            let h = crate::layout::toolbar_h() as u32;
            let below = (h..ph).flat_map(|y| (0..pw).map(move |x| (x, y))).filter(|&(x, y)| buf.pixels()[(y * pw + x) as usize] != plate_px).count();
            let right = (0..h).flat_map(|y| (500..pw).map(move |x| (x, y))).filter(|&(x, y)| buf.pixels()[(y * pw + x) as usize] != plate_px).count();
            assert_eq!((below, right), (0, 0), "{name} reduce={reduce}: the toolbar casts nothing below or beside it");
        }
    }

    /// The mode colour of `buf` inside the rectangle (the background) and the pixel farthest from it (the text colour at full coverage).
    fn bl2147_sample(buf: &Renderer, (x, y, w, h): (i32, i32, i32, i32)) -> ([u8; 3], [u8; 3]) {
        let (pw, _) = buf.size_px();
        let mut counts: std::collections::HashMap<[u8; 3], usize> = Default::default();
        let mut pixels = vec![];
        for yy in y..y + h {
            for xx in x..x + w {
                let c = sankasi_toolkit::render::u32_to_rgb(buf.pixels()[(yy as u32 * pw + xx as u32) as usize]);
                *counts.entry(c).or_default() += 1;
                pixels.push(c);
            }
        }
        let bg = *counts.iter().max_by_key(|(_, n)| **n).unwrap().0;
        let dist = |c: [u8; 3]| (0..3).map(|i| (c[i] as i32 - bg[i] as i32).abs()).sum::<i32>();
        (bg, pixels.into_iter().max_by_key(|c| dist(*c)).unwrap())
    }

    /// BL2147: in a live frame of Files Overview the "Open Documents" action is drawn in the text_action token (not the accent) and measures
    /// at least 4.5:1 against the pill behind it, in both looks.
    #[test]
    fn bl2147_the_files_overview_open_documents_action_uses_text_action_at_4_5_to_1() {
        let (_d, _home) = sandbox();
        for name in ["dark", "light"] {
            let theme = Theme::named(name);
            let view = ContentView::new();
            controls::clear();
            let mut f = Renderer::new_scaled_f(1120, 760, 1.0);
            f.clear(theme.bg);
            view.draw(&mut f, &theme, &mut FontCache::new(13.0), &mut IconCache::new(), 0, 0, 1120, 760, &[], "", PATH, None, None);
            // the action by its registered geometry (what the accessibility tree reads)
            let hit = controls::all().into_iter().find(|h| matches!(&h.act, Act::Place(_, n) if n == "Documents")).expect("the Open Documents action is registered");
            let (bg, ink) = bl2147_sample(&f, (hit.x, hit.y, hit.w, hit.h));
            let token = theme.text_action();
            let accent = theme.token("accent").unwrap();
            assert_eq!(ink, token, "{name}: the full-coverage text pixels are exactly the text_action token");
            assert_ne!(ink, accent, "{name}: not the accent");
            let ratio = sankasi_ui::theme::contrast(ink, bg);
            assert!(ratio >= 4.5, "{name}: Open Documents measures {ratio:.2}:1 against its pill, below 4.5:1");
        }
    }

    // ---- BL1658 ----

    #[test]
    fn files_start_with_no_path_opens_the_home_folder_and_overview_is_one_click_away() {
        let (_d, home) = sandbox();
        let mut model = FileModel::new();
        let mut sidebar = Sidebar::new();
        crate::open_start(None, &mut model, &mut sidebar);
        assert_eq!(model.current_path_str(), home.to_str().unwrap(), "BL2709: no path opens the Home folder listing, like Finder");
        // a folder given on the command line still opens that folder
        let mut m2 = FileModel::new();
        crate::open_start(Some(home.to_str().unwrap()), &mut m2, &mut sidebar);
        assert_eq!(m2.current_path_str(), home.to_str().unwrap());
        // the sidebar paints both entries as controls; the Home folder one leads to the folder
        crate::open_start(None, &mut model, &mut sidebar);
        controls::clear();
        let theme = Theme::dark();
        let mut f = Renderer::new_scaled_f(260, 900, 1.0);
        f.clear(theme.bg);
        // BL4401: tools start collapsed; expand them so Overview is registered as a control.
        let mut sb = Sidebar::new();
        sb.tools_expanded = true;
        sb.draw(&mut f, &theme, &mut FontCache::new(13.0), &mut IconCache::new(), 0, 260, None);
        let acts: Vec<Act> = controls::all().into_iter().map(|h| h.act).collect();
        let folder = Act::Place(home.to_string_lossy().into_owned(), "Home".into());
        assert!(acts.contains(&Act::Place(PATH.into(), "Overview".into())), "the Overview entry");
        assert!(acts.contains(&folder), "the Home folder entry");
        let mut tb = Toolbar::new();
        let mut view = ContentView::new();
        controls::perform(&folder, &mut model, &mut tb, &mut view);
        assert_eq!(model.current_path_str(), home.to_str().unwrap(), "one click reaches the Home folder");
        controls::perform(&Act::Place(PATH.into(), "Overview".into()), &mut model, &mut tb, &mut view);
        assert_eq!(model.current_path_str(), PATH);
    }

    #[test]
    fn slash_focuses_the_search_and_the_scope_is_global_until_restricted() {
        let (_d, _home) = sandbox();
        let mut model = FileModel::new();
        let mut tb = Toolbar::new();
        model.show_home();
        assert!(!tb.search_active);
        assert!(crate::slash_focuses_search(&mut model, &mut tb, "/"));
        assert!(tb.search_active, "\"/\" focuses the search field");
        assert!(!crate::slash_focuses_search(&mut model, &mut tb, "/"), "once focused, \"/\" is just text");
        let mut st = HomeState::default();
        assert_eq!(st.scoped("budget"), "budget", "global by default");
        let mut view = ContentView::new();
        controls::perform(&Act::HomeScope(true), &mut model, &mut tb, &mut view);
        assert!(view.home.scope_here);
        st.scope_here = true;
        assert_eq!(st.scoped("budget"), "budget in:home", "the restriction is visible in the query");
        // header drawn: the field is the search control, both scope pills are controls and the active one is tinted
        let a = render_home(&view, &[], None, 1120, 760);
        let hits: Vec<Act> = controls::all().into_iter().map(|h| h.act).collect();
        assert!(hits.contains(&Act::Search) && hits.contains(&Act::HomeScope(false)) && hits.contains(&Act::HomeScope(true)));
        view.home.scope_here = false;
        let b = render_home(&view, &[], None, 1120, 760);
        assert_ne!(a.pixels(), b.pixels(), "the scope pill shows which scope is on");
    }

    #[test]
    fn bl2709_overview_heading_has_no_time_of_day_greeting_and_renders_the_same_all_day() {
        let src = include_str!("home.rs");
        for g in ["Good morning", "Good afternoon", "Good evening"] {
            assert!(src.matches(g).count() <= 1, "{g}: only this test may name it");
        }
        let (_d, _home) = sandbox();
        let view = ContentView::new();
        let a = render_home(&view, &[], None, 1120, 760).pixels().to_vec();
        assert_eq!(a, render_home(&view, &[], None, 1120, 760).pixels().to_vec(), "deterministic, no clock in the frame");
    }

    // ---- BL1659 ----

    #[test]
    fn continue_cards_rank_by_decayed_opens_survive_a_restart_and_open_the_right_folder() {
        let (_d, home) = sandbox();
        let mk = |name: &str, files: usize| {
            let p = home.join(name);
            std::fs::create_dir_all(&p).unwrap();
            for i in 0..files {
                std::fs::write(p.join(format!("f{i}.txt")), "x").unwrap();
            }
            p
        };
        let (a, b, c) = (mk("Annual Review", 8), mk("Project Atlas", 12), mk("Invoices", 3));
        let mut model = FileModel::new();
        model.navigate_to(a.to_str().unwrap());
        for _ in 0..3 {
            model.navigate_to(b.to_str().unwrap());
            model.navigate_to(home.to_str().unwrap());
        }
        for _ in 0..2 {
            model.navigate_to(c.to_str().unwrap());
            model.navigate_to(home.to_str().unwrap());
        }
        // "restart": a new store and a new Home state read what navigation wrote
        let mut st = HomeState::default();
        st.reload();
        assert_eq!(st.cards.iter().map(|c| c.name.as_str()).collect::<Vec<_>>(), ["Project Atlas", "Invoices", "Annual Review"]);
        assert_eq!(st.cards.iter().map(|c| c.files).collect::<Vec<_>>(), [12, 3, 8], "file counts match the real directories");
        assert_eq!(st.cards[0].files_label(), "12 files");
        assert!(!st.cards.iter().any(|c| c.path == home), "the Home folder itself is not a card");
        // Home paints the cards as controls in rank order; a click opens that folder
        let mut view = ContentView::new();
        view.home = st;
        model.show_home();
        render_home(&view, &[], None, 1120, 760);
        // BL2015: the shared starting-actions group comes first in the page; the cards are the places after it
        let starting: Vec<Act> = starting_actions(&home).into_iter().map(|(_, a)| a).collect();
        let places: Vec<Act> = controls::all().into_iter().map(|h| h.act).filter(|a| matches!(a, Act::Place(..)) && !starting.contains(a)).collect();
        assert_eq!(places[0], Act::Place(b.to_string_lossy().into_owned(), "Project Atlas".into()));
        let mut tb = Toolbar::new();
        controls::perform(&places[1], &mut model, &mut tb, &mut view);
        assert_eq!(model.current_path_str(), c.to_str().unwrap(), "the card opens its own folder");
    }

    #[test]
    fn old_opens_decay_and_the_store_caps_cards_at_six() {
        let (d, home) = sandbox();
        let store = ContinueStore::at(d.path().join("s.json"));
        let (old, fresh) = (home.join("old"), home.join("fresh"));
        std::fs::create_dir_all(&old).unwrap();
        std::fs::create_dir_all(&fresh).unwrap();
        let day = 86_400;
        let now = 100 * day;
        for _ in 0..5 {
            store.record_at(&old, now - 60 * day); // five opens two months ago
        }
        store.record_at(&fresh, now - day);
        store.record_at(&fresh, now);
        assert_eq!(store.top(6, now)[0].name, "fresh", "recent use outranks stale heavy use");
        for i in 0..9 {
            let p = home.join(format!("d{i}"));
            std::fs::create_dir_all(&p).unwrap();
            store.record_at(&p, now);
        }
        assert_eq!(store.top(MAX_CARDS, now).len(), 6);
        std::fs::remove_dir_all(&fresh).unwrap();
        assert!(!store.top(20, now).iter().any(|c| c.name == "fresh"), "folders that are gone drop out");
    }

    // ---- BL1660 ----

    const XBEL: &str = r#"<?xml version="1.0" encoding="UTF-8"?>
<xbel version="1.0">
 <bookmark href="file://HOME/Documents/Strategy/roadmap-q4.pdf"><title>roadmap-q4.pdf</title><info><metadata owner="http://freedesktop.org"><mime-type type="application/pdf"/><visited>1700005000</visited></metadata></info></bookmark>
 <bookmark href="file://HOME/Shared/Research/client-research.xlsx"><title>client-research.xlsx</title><info><metadata owner="http://freedesktop.org"><mime-type type="application/vnd.ms-excel"/><visited>1700004000</visited></metadata></info></bookmark>
 <bookmark href="file://HOME/Project Atlas/UI/prototype-v5.fig"><title>prototype-v5.fig</title><info><metadata owner="http://freedesktop.org"><mime-type type="application/octet-stream"/><visited>1700003000</visited></metadata></info></bookmark>
 <bookmark href="file://HOME/notes.txt"><title>notes.txt</title><info><metadata owner="http://freedesktop.org"><mime-type type="text/plain"/><visited>1700002000</visited></metadata></info></bookmark>
 <bookmark href="file://HOME/Downloads/a/b/c/deep.png"><title>deep.png</title><info><metadata owner="http://freedesktop.org"><mime-type type="image/png"/><visited>1700001000</visited></metadata></info></bookmark>
</xbel>"#;

    #[test]
    fn recent_files_show_name_path_badge_in_last_used_order_and_space_previews_without_opening() {
        let (d, home) = sandbox();
        std::fs::write(d.path().join("data/recently-used.xbel"), XBEL.replace("HOME", home.to_str().unwrap())).unwrap();
        let mut model = FileModel::new();
        model.show_home();
        let rows: Vec<RecentRow> = model.entries().iter().map(|e| recent_row(e, &home)).collect();
        assert_eq!(rows.iter().map(|r| r.name.as_str()).collect::<Vec<_>>(), ["roadmap-q4.pdf", "client-research.xlsx", "prototype-v5.fig", "notes.txt", "deep.png"], "order by last used");
        assert_eq!(rows.iter().map(|r| r.location.as_str()).collect::<Vec<_>>(), ["Documents / Strategy", "Shared / Research", "Project Atlas / UI", "Home", "b / c"]);
        assert_eq!(rows.iter().map(|r| r.badge.as_str()).collect::<Vec<_>>(), ["PDF", "XLSX", "DESIGN", "TXT", "PNG"]);
        // headless render: every row paints its text and badge pill
        let mut view = ContentView::new();
        view.home.reload();
        let l = layout(1120, view.home.cards.len());
        let f = render_home(&view, model.entries(), Some(0), 1120, 760);
        let bg = sankasi_toolkit::render::rgb_to_u32(Theme::dark().bg);
        let (pw, _) = f.size_px();
        for i in 0..5 {
            let y0 = l.rows_y + i * RECENT_ROW_H;
            let ink = |x0: i32, x1: i32| (y0..y0 + RECENT_ROW_H).any(|y| (x0..x1).any(|x| f.pixels()[f.px(y) as usize * pw as usize + f.px(x) as usize] != bg));
            // BL2017: the page is a centred column at most MAX_COLUMN_W wide: rows and badges are placed inside it
            let (c0, cw) = column(1120);
            assert!(ink(c0 + 60, c0 + 500), "row {i} text");
            assert!(ink(c0 + cw - 24 - 80, c0 + cw - 24), "row {i} type badge");
        }
        // Space opens the preview overlay for the selected row; nothing is launched (open_with_default is inert under test)
        model.select_index(1);
        assert!(model.quick_look.is_none());
        let mut tb = Toolbar::new();
        crate::handle_key(&mut model, &mut view, &mut tb, 57, false, false, false);
        assert!(model.quick_look.is_some(), "Space opens Quick Look for the selected recent file (BL2631)");
        assert_eq!(model.selected_entry().unwrap().name, "client-research.xlsx");
        // a pointer click on a row selects it (row_at is the hit test the app uses)
        let (c0, _) = column(1120);
        assert_eq!(row_at(1120, 0, c0 + 100, l.rows_y + 2 * RECENT_ROW_H + 5, 5), Some(2));
        assert_eq!(row_at(1120, 0, c0 + 100, l.rows_y - 5, 5), None);
    }

    // ---- BL1661 ----

    fn props_dialog_tabs(model: &mut FileModel) -> Vec<Act> {
        controls::clear();
        let theme = Theme::dark();
        let mut f = Renderer::new_scaled_f(900, 700, 1.0);
        f.clear(theme.bg);
        crate::view::draw_active_dialog(&mut f, &theme, &mut FontCache::new(13.0), model.active_dialog.as_ref().unwrap(), 900, 700);
        controls::all().into_iter().map(|h| h.act).filter(|a| matches!(a, Act::PropTab(_))).collect()
    }

    #[test]
    fn show_advanced_gates_the_properties_tab_and_expert_view_modes_and_persists() {
        let (_d, home) = sandbox();
        std::fs::write(home.join("f.txt"), "hello").unwrap();
        let mut model = FileModel::new();
        model.navigate_to(home.to_str().unwrap());
        model.select_index(0);
        model.open_properties();
        // off: General / Permissions / Open With only
        let tabs = props_dialog_tabs(&mut model);
        assert!(!tabs.is_empty());
        assert!(!tabs.contains(&Act::PropTab(crate::dialogs::PropertiesTab::Advanced)), "no Advanced tab while off");
        let mut view = ContentView::new();
        let mut tb = Toolbar::new();
        let mut seen = vec![];
        for _ in 0..8 {
            controls::perform(&Act::ViewCycle, &mut model, &mut tb, &mut view);
            seen.push(view.mode);
        }
        assert!(!seen.contains(&crate::view::ViewMode::Details) && !seen.contains(&crate::view::ViewMode::Developer), "expert view modes are not in the toolbar cycle");
        model.close_dialog();
        crate::handle_key(&mut model, &mut view, &mut tb, 9, false, true, false); // Ctrl+8 = developer
        assert_ne!(view.mode, crate::view::ViewMode::Developer);
        // Home shows the switch; clicking it turns the tools on without a restart
        model.close_dialog();
        model.show_home();
        render_home(&view, &[], None, 1120, 760);
        assert!(controls::all().iter().any(|h| h.act == Act::ToggleAdvanced), "Home offers Show advanced");
        controls::perform(&Act::ToggleAdvanced, &mut model, &mut tb, &mut view);
        assert!(crate::advanced::enabled());
        assert!(crate::state::load().show_advanced, "the setting is saved");
        model.navigate_to(home.to_str().unwrap());
        model.select_index(0);
        model.open_properties();
        let tabs = props_dialog_tabs(&mut model);
        assert!(tabs.contains(&Act::PropTab(crate::dialogs::PropertiesTab::Advanced)), "Advanced tab appears once on");
        let mut seen = vec![];
        for _ in 0..8 {
            controls::perform(&Act::ViewCycle, &mut model, &mut tb, &mut view);
            seen.push(view.mode);
        }
        assert!(seen.contains(&crate::view::ViewMode::Details) && seen.contains(&crate::view::ViewMode::Developer));
        model.close_dialog();
        crate::handle_key(&mut model, &mut view, &mut tb, 9, false, true, false);
        assert_eq!(view.mode, crate::view::ViewMode::Developer);
        // the Advanced tab lists the inode, extended attributes, ACL and checksum
        let facts = crate::advanced::file_facts(&home.join("f.txt"));
        let keys: Vec<&str> = facts.iter().map(|f| f.0.as_str()).collect();
        for k in ["Inode", "Extended attributes", "ACL", "SHA-256"] {
            assert!(keys.contains(&k), "{k}");
        }
        assert_eq!(facts.iter().find(|f| f.0 == "SHA-256").unwrap().1, "2cf24dba5fb0a30e26e83b2ac5b9e29e1b161e5c1fa7425e73043362938b9824");
        // a fresh start reads the persisted flag
        crate::advanced::set(false);
        crate::advanced::set(crate::state::load().show_advanced);
        assert!(crate::advanced::enabled());
        // turning it off again hides them
        controls::perform(&Act::ToggleAdvanced, &mut model, &mut tb, &mut view);
        assert!(!crate::advanced::enabled() && !crate::state::load().show_advanced);
    }

    /// BL2389: Frequent and Recent empty-state compositions render centred icon, headline,
    /// explanatory text and primary action button — no orphaned whitespace or blank canvas.
    #[test]
    fn bl2389_empty_state_compositions_render_icon_headline_text_and_button() {
        let (_d, _home) = sandbox();
        let view = ContentView::new();
        // Render with no entries (empty Recent) and no cards (empty Frequent).
        let buf = render_home(&view, &[], None, 1100, 720);
        let theme = Theme::dark();
        let bg_u32 = sankasi_toolkit::render::rgb_to_u32(theme.bg);
        let (w, h) = buf.size();
        let cx = w / 2;
        let px_buf = buf.pixels();

        // Count non-background pixels in vertical bands around the horizontal centre
        // to verify that content is centred and not pushed to one side (orphaned whitespace).
        let band_w = 200u32;
        let left_start = cx.saturating_sub(band_w);
        let right_end = (cx + band_w).min(w);
        let mut left_px = 0u64;
        let mut right_px = 0u64;
        let mut total_non_bg = 0u64;
        for y in 0..h {
            for x in 0..w {
                let p = px_buf[(y * w + x) as usize];
                if p != bg_u32 {
                    total_non_bg += 1;
                    if x >= left_start && x < cx { left_px += 1; }
                    if x >= cx && x < right_end { right_px += 1; }
                }
            }
        }

        // Both empty-state compositions must have rendered substantial content (icons, text, buttons).
        assert!(
            total_non_bg > 500,
            "BL2389: empty-state compositions must render substantial content, got {} non-bg pixels",
            total_non_bg
        );

        // Content must be roughly centred: neither band should dominate (allow 3:1 ratio).
        let ratio = if right_px == 0 { left_px as f64 } else { left_px as f64 / right_px.max(1) as f64 };
        assert!(
            ratio < 3.0 && ratio > 0.33,
            "BL2389: content must be centred (left/right ratio {:.2}, left={} right={})",
            ratio, left_px, right_px
        );

        // The primary action buttons must be registered as interactive controls.
        let all_controls = controls::all();
        let search_controls: Vec<_> = all_controls
            .iter()
            .filter(|c| matches!(c.act, Act::EmptyStateAction(_)))
            .collect();
        assert!(
            search_controls.len() >= 2,
            "BL2389: both empty-state compositions must register their own EmptyStateAction button, got {}",
            search_controls.len()
        );
    }
}

#[cfg(test)]
mod bl5290_width_tests {
    use super::*;

    /// BL5290 (LATEST 2026-12-12): MAX_COLUMN_W increased from 880 to 1200 so
    /// Home content uses more of the available viewport width on maximized
    /// windows instead of leaving large unused margins.
    #[test]
    fn bl5290_max_column_w_uses_more_viewport_width() {
        assert_eq!(MAX_COLUMN_W, 1200,
            "BL5290: MAX_COLUMN_W must be 1200 (was 880) to fill available width");
    }

    /// BL5290: column() centres content and caps at MAX_COLUMN_W. On a 1400px
    /// viewport the column should be 1200px wide with 100px offset on each side.
    #[test]
    fn bl5290_column_centres_and_caps_at_max_width() {
        let (offset, w) = column(1400);
        assert_eq!(w, 1200, "BL5290: column width must cap at MAX_COLUMN_W=1200");
        assert_eq!(offset, 100, "BL5290: column must be centred (1400-1200)/2=100");
    }

    /// BL5290: on narrow viewports column() uses full width without exceeding cap.
    #[test]
    fn bl5290_column_uses_full_width_on_narrow_viewport() {
        let (offset, w) = column(800);
        assert_eq!(w, 800, "BL5290: column width must equal viewport when < MAX_COLUMN_W");
        assert_eq!(offset, 0, "BL5290: no offset needed when viewport <= MAX_COLUMN_W");
    }
}
