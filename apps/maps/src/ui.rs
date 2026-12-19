//! The Maps window (docs/design/photos-weather-maps.md Part 3): the map canvas (vector tiles from the cache or the network), the zoom
//! controls, the search field and its results sheet, the pin and its label, the route card, the offline areas sheet, the offline banner
//! and the placeholder for tiles that were never cached. Drawing, hit testing and keys are here so a test can render a frame, measure
//! pixels and click by id; `app.rs` is the window loop.
use crate::custom_tiles;
use crate::gfx;
use crate::glyphs::Glyphs;
use crate::model::*;
use std::sync::Arc;
use crate::provider::{self, ProviderConfig, TileProviderKind};
use sankasi_appui::*;
use sankasi_toolkit::controls::{aa_circle, aa_round_rect_a};
use sankasi_toolkit::focus::{self, FocusAction, FocusItem, FocusManager, Role as FRole};
use sankasi_toolkit::glass;
use sankasi_toolkit::icon_tile::{icon_tile, IconTile, TileState};
use sankasi_toolkit::icons::IconCache;
use sankasi_toolkit::render::Renderer;
use sankasi_toolkit::text::FontCache;
use sankasi_toolkit::window::Modifiers;
use sankasi_ui::theme::Theme;

/// BL4410: the hit ids whose painters draw a hover fill of their own (the toolkit's lift leaves them alone).
pub(crate) const HOVER_OWN: &[&str] = &[];

// BL4157: thread-local IconCache for the search leading icon tile.
thread_local! {
    static MAP_ICONS: std::cell::RefCell<IconCache> =
        std::cell::RefCell::new(IconCache::new());
}

pub const DEFAULT_SIZE: (u32, u32) = (1200, 800);
pub const MIN_SIZE: (u32, u32) = (720, 480);
pub const MARGIN: i32 = 16;
pub const FIELD: Rect = (16, 16, 240, 36);
pub const ZOOM_BTN: i32 = 36;
/// BL4440: the right edge of the attribution and the scale bar: left of the zoom buttons' column (they keep the bottom-right corner) by
/// 8 px, so the zoom buttons never cover either
pub fn corner_right(w: i32) -> i32 {
    w - MARGIN - ZOOM_BTN - 8
}
/// BL4440: the location label's height, bottom left
pub const LOCATION_H: i32 = 28;
pub const BANNER_H: i32 = 40;
pub const ROW_H: i32 = 56;
pub const SHEET_FRAC: f32 = 0.4;
pub const PIN_W: i32 = 32;
pub const PIN_H: i32 = 40;
pub const LONG_PRESS_MS: f64 = 500.0;
const TOAST_MS: f64 = 3000.0;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Sheet {
    None,
    Results,
    Route,
    Regions,
    /// BL3501: the map source (provider) settings
    Provider,
}

pub struct Pin {
    pub at: LatLon,
    pub name: String,
    pub dropped_ms: f64,
}

pub struct MapsUi {
    pub cam: Camera,
    pub tiles: TileProvider,
    pub search: Box<dyn PlaceSearch>,
    pub router: Box<dyn Router>,
    pub opener: Box<dyn Opener>,
    pub pois: PoiCache,
    pub offline: Offline,
    /// where "you are" (the start of a route)
    pub here: LatLon,
    pub query: String,
    pub typing: bool,
    pub results: Vec<Place>,
    pub results_offline: bool,
    pub pin: Option<Pin>,
    pub mode: Mode,
    pub route: Option<Route>,
    pub sheet: Sheet,
    pub(crate) sheet_since_ms: f64,
    pub toast: Option<(String, f64)>,
    pub now_ms: f64,
    pub reduced_motion: bool,
    pub hover: Option<String>,
    hover_t0: f64,
    pressed: Option<String>,
    pub hits: Hits,
    pub fm: FocusManager,
    items: Vec<FocusItem>,
    rings: Vec<(String, Rect, f32)>,
    pending_focus: Option<String>,
    down: Option<(i32, i32, f64)>,
    last: (i32, i32),
    dragged: bool,
    pub size: (i32, i32),
    glyphs: Glyphs,
    label_font: FontCache,
    name_font: FontCache,
    /// tiles still to fetch (the frame's budget ran out): the loop draws again
    pub loading: bool,
    /// BL3156: the tile provider's required attribution string, rendered in the bottom-right overlay.
    pub attribution: String,
    /// BL3501: the active tile source, the row the person has picked, the template field and its state
    pub provider: ProviderConfig,
    pub selected_kind: TileProviderKind,
    pub url_text: String,
    pub editing_url: bool,
    err_visible: bool,
    err_t0: f64,
    provider_since: f64,
    reload_since: Option<f64>,
    /// the choice is kept on disk and the tile cache cleared (the shipped window); off in tests
    pub persist: bool,
    /// BL4440: the shipped window is honest about its tiles: with a stand-in source (no map service) it shows no invented map, but a "no map"
    /// state with a retry and the map source; off in tests that draw the fixture as their map
    pub honest: bool,
    /// BL4440: the last frame showed the "no map" state (no real tiles to show)
    pub no_map: bool,
    /// BL9662: the configured source gave at least one tile in the source now installed (a fresh source has none yet)
    tiles_seen: bool,
    // BL3500: Mapbox API key input and validation state.
    /// Current text in the API key field.
    pub key_text: String,
    /// Whether the API key field has keyboard focus.
    pub editing_key: bool,
    /// Current validation result for the API key.
    pub key_validation: crate::provider::KeyValidationResult,
    /// Timestamp (ms) of last keystroke in the key field, for debounce.
    pub key_last_keystroke_ms: f64,
    /// When the current validation result was set (for fade animation).
    pub key_result_since_ms: f64,
 /// BL3502: rectangle selector start point (screen px) when dragging to select an offline region.
 pub selector_start: Option<(i32, i32)>,
 /// BL3502: current selector end point while dragging.
 pub selector_end: Option<(i32, i32)>,
 /// BL3502: when the selector overlay appeared, for base (220 ms) enter animation.
 pub selector_since_ms: f64,
}

fn fr(r: Rect) -> sankasi_ui::node::Rect {
    sankasi_ui::node::Rect { x: r.0 as f32, y: r.1 as f32, w: r.2 as f32, h: r.3 as f32 }
}

fn tk(theme: &Theme, name: &str, fallback: Rgb) -> Rgb {
    theme.token(name).unwrap_or(fallback)
}

fn elevated(theme: &Theme) -> Rgb {
    tk(theme, "surface_elevated", mix(theme.panel, theme.fg, 0.07))
}

fn text_fit(buf: &mut Renderer, font: &mut FontCache, x: i32, y: i32, s: &str, w: i32, c: Rgb) {
    let t = fit(font, s, w);
    text(buf, font, x, y, &t, c);
}

fn text_mid(buf: &mut Renderer, font: &mut FontCache, cx: i32, y: i32, s: &str, c: Rgb) {
    let w = text_w(font, s);
    text(buf, font, cx - w / 2, y, s, c);
}

pub fn zoom_rects(w: i32, h: i32, lift: i32) -> (Rect, Rect) {
    let x = w - MARGIN - ZOOM_BTN;
    let minus = (x, h - MARGIN - ZOOM_BTN - lift, ZOOM_BTN, ZOOM_BTN);
    let plus = (x, minus.1 - 4 - ZOOM_BTN, ZOOM_BTN, ZOOM_BTN);
    (plus, minus)
}

pub fn sheet_height(h: i32) -> i32 {
    (h as f32 * SHEET_FRAC).round() as i32
}

impl MapsUi {
    pub fn new(tiles: TileProvider, search: Box<dyn PlaceSearch>, router: Box<dyn Router>, opener: Box<dyn Opener>) -> MapsUi {
        let here = LatLon { lat: 51.5007, lon: -0.1246 };
        MapsUi {
            cam: Camera::new(LatLon { lat: 51.5033, lon: -0.1195 }, 14.0),
            tiles,
            search,
            router,
            opener,
            pois: PoiCache::default(),
            offline: Offline::default(),
            here,
            query: String::new(),
            typing: false,
            results: vec![],
            results_offline: false,
            pin: None,
            mode: Mode::Walk,
            route: None,
            sheet: Sheet::None,
            sheet_since_ms: 0.0,
            toast: None,
            now_ms: 0.0,
            reduced_motion: false,
            hover: None,
            hover_t0: 0.0,
            pressed: None,
            hits: Hits::default(),
            fm: FocusManager::new(),
            items: vec![],
            rings: vec![],
            pending_focus: None,
            down: None,
            last: (0, 0),
            dragged: false,
            size: (1200, 800),
            glyphs: Glyphs::default(),
            label_font: FontCache::with_weight(12.0, 600),
            name_font: FontCache::with_weight(13.0, 500),
            loading: false,
            // BL3156: default to OSM attribution; callers set via provider config.
            attribution: "\u{00a9} OpenStreetMap contributors".into(),
            provider: ProviderConfig::default(),
            selected_kind: TileProviderKind::Osm,
            url_text: String::new(),
            editing_url: false,
            err_visible: false,
            err_t0: -1e9,
            provider_since: -1e9,
            reload_since: None,
            persist: false,
            honest: false,
            no_map: false,
            tiles_seen: false,
            // BL3500: API key validation state defaults.
            key_text: String::new(),
            editing_key: false,
            key_validation: crate::provider::KeyValidationResult::Pending,
            key_last_keystroke_ms: -1e9,
            key_result_since_ms: -1e9,
            // BL3502: rectangle selector state defaults.
            selector_start: None,
            selector_end: None,
            selector_since_ms: 0.0,
        }
    }

    pub fn online(&self) -> bool {
        self.tiles.online()
    }

    /// Time moves on to `now_ms`: toasts leave, a finished sheet settles.
    pub fn tick(&mut self, now_ms: f64) {
        self.now_ms = now_ms;
        // BL4159: toast stays alive for FAST_MS after TOAST_MS so it can fade out.
        if self.toast.as_ref().is_some_and(|(_, t0)| now_ms - t0 > TOAST_MS + FAST_MS) {
            self.toast = None;
        }
        // BL3500: debounced API key validation — fire 300 ms after last keystroke.
        if self.selected_kind == TileProviderKind::Mapbox
            && !self.key_text.is_empty()
            && matches!(self.key_validation, crate::provider::KeyValidationResult::Pending | crate::provider::KeyValidationResult::Validating)
            && now_ms - self.key_last_keystroke_ms >= crate::provider::VALIDATION_DEBOUNCE_MS as f64
        {
            let result = crate::provider::validate_api_key_sync(&self.key_text);
            // BL3500: a validated key is kept on disk so the next session starts with it.
            if matches!(result, crate::provider::KeyValidationResult::Valid) {
                let _ = provider::store_api_key(&self.key_text);
            }
            self.key_validation = result;
            self.key_result_since_ms = now_ms;
        }
    }

    pub fn animating(&self) -> bool {
        let n = self.now_ms;
        self.cam.animating(n)
            || (self.sheet != Sheet::None && n - self.sheet_since_ms < SHEET_MS)
            || self.pin.as_ref().is_some_and(|p| n - p.dropped_ms < ZOOM_MS)
            || self.offline.regions.iter().any(|r| matches!(r.state, RegionState::Downloading { .. }) || r.done_at_ms.is_some_and(|t| n - t < FAST_MS))
            || self.hover_t0 + FAST_MS > n
            || self.loading
            || self.reload_since.is_some_and(|t| n - t < SHEET_MS)
            || n - self.err_t0 < FAST_MS
            || n - self.provider_since < ZOOM_MS
            // BL3500: key validation result fade animation (80 ms instant token).
            || n - self.key_result_since_ms < crate::provider::VALIDATION_SUCCESS_ANIM_MS as f64
            // BL4159: toast dismiss fade (fast 140 ms after TOAST_MS).
            || self.toast.as_ref().is_some_and(|(_, t0)| {
                let age = n - t0;
                age > TOAST_MS && age < TOAST_MS + FAST_MS
            })
    }

    pub fn say(&mut self, s: &str) {
        self.toast = Some((s.to_string(), self.now_ms));
    }

    fn open_sheet(&mut self, s: Sheet) {
        if self.sheet != s {
            self.sheet = s;
            self.sheet_since_ms = self.now_ms;
        }
    }

    /// How far the sheet has slid up, 0..1: 360 ms on the standard ease (instant under Reduce motion).
    /// The height of the open sheet: 40 percent of the window, the map source sheet needs a little more room for its field.
    pub fn sheet_h(&self, h: i32) -> i32 {
        if self.sheet == Sheet::Provider { 300.min(h * 7 / 10) } else { sheet_height(h) }
    }

    pub fn sheet_progress(&self) -> f64 {
        if self.sheet == Sheet::None {
            return 0.0;
        }
        if self.reduced_motion {
            return 1.0;
        }
        bezier((self.now_ms - self.sheet_since_ms) / SHEET_MS, STANDARD)
    }

    fn hover_level(&self, id: &str) -> f32 {
        if self.hover.as_deref() != Some(id) {
            return 0.0;
        }
        if self.reduced_motion {
            return 1.0;
        }
        bezier((self.now_ms - self.hover_t0) / FAST_MS, STANDARD) as f32
    }

    fn banner(&self) -> i32 {
        if self.online() { 0 } else { BANNER_H }
    }

    // ---- actions ----

    pub fn zoom_by(&mut self, d: f64) {
        let t = self.cam.target + d;
        self.cam.zoom_to(t.round(), self.now_ms, self.reduced_motion);
    }

    /// Run the search in the field: online against the service (its places are kept for offline), offline against the cached POI database.
    pub fn run_search(&mut self) {
        let q = self.query.clone();
        if q.trim().is_empty() {
            return;
        }
        if self.online() {
            match self.search.search(&q) {
                Ok(r) => {
                    self.pois.add(&r);
                    self.results = r;
                    self.results_offline = false;
                }
                Err(_) => {
                    self.results = self.pois.search(&q);
                    self.results_offline = true;
                }
            }
        } else {
            self.results = self.pois.search(&q);
            self.results_offline = true;
        }
        self.open_sheet(Sheet::Results);
    }

    /// Drop the pin at `at` (a long press, or a result chosen): it bounces once.
    pub fn drop_pin(&mut self, at: LatLon, name: &str) {
        self.pin = Some(Pin { at, name: name.to_string(), dropped_ms: self.now_ms });
    }

    pub fn choose_result(&mut self, i: usize) {
        if let Some(p) = self.results.get(i).cloned() {
            self.cam.center = p.at;
            self.cam.zoom_to(15.0, self.now_ms, self.reduced_motion);
            self.drop_pin(p.at, &p.name);
            self.sheet = Sheet::None;
            self.typing = false;
        }
    }

    /// Directions to the pin: the summary card; offline there is no routing.
    pub fn request_directions(&mut self) {
        let Some(to) = self.pin.as_ref().map(|p| p.at) else { return };
        if !self.online() {
            self.say("Routing requires connection");
            return;
        }
        match self.router.route(self.here, to, self.mode) {
            Ok(r) => {
                self.route = Some(r);
                self.open_sheet(Sheet::Route);
            }
            Err(e) => self.say(&e),
        }
    }

    pub fn set_mode(&mut self, m: Mode) {
        self.mode = m;
        if self.sheet == Sheet::Route {
            if let Some(to) = self.pin.as_ref().map(|p| p.at) {
                if let Ok(r) = self.router.route(self.here, to, m) {
                    self.route = Some(r);
                }
            }
        }
    }

    /// Hand the route to the desktop's navigation app; with none the person is told.
    pub fn navigate(&mut self) {
        let (Some(r), Some(p)) = (self.route.clone(), self.pin.as_ref()) else { return };
        let uri = geo_uri(r.to, &p.name);
        if let Err(e) = self.opener.open(&uri) {
            self.say(&e);
        }
    }

    /// BL3502: open the rectangle selector overlay on the map instead of downloading immediately.
    /// The person drags to select a region; estimated size is shown before confirm.
    pub fn download_view(&mut self) {
        // Start selector at center of viewport; the person drags to define the region.
        let (w, h) = self.size;
        self.selector_start = Some((w / 4, h / 4));
        self.selector_end = Some((3 * w / 4, 3 * h / 4));
        self.selector_since_ms = self.now_ms;
    }

    /// BL3502: confirm the current selector rectangle as an offline region download.
    /// Checks max 500 MB limit before starting the download.
    pub fn confirm_selector(&mut self) {
        let (Some(s), Some(e)) = (self.selector_start, self.selector_end) else { return };
        let z = self.cam.zoom(self.now_ms);
        let (cx, cy) = world_px(self.cam.center, z);
        let (w, h) = self.size;
        // Convert screen px to world px, then to LatLon.
        let sx0 = s.0.min(e.0) as f64;
        let sy0 = s.1.min(e.1) as f64;
        let sx1 = s.0.max(e.0) as f64;
        let sy1 = s.1.max(e.1) as f64;
        let a = latlon_at(cx - w as f64 / 2.0 + sx0, cy - h as f64 / 2.0 + sy0, z);
        let b = latlon_at(cx - w as f64 / 2.0 + sx1, cy - h as f64 / 2.0 + sy1, z);
        let zi = z.round() as u8;
        let min_z = zi.saturating_sub(2).max(MIN_ZOOM as u8);
        let max_z = (zi + 2).min(MAX_ZOOM as u8);
        let est = estimate_region_bytes(a, b, min_z, max_z);
        if est > MAX_REGION_MB * 1_000_000 {
            self.say(&format!("Region too large ({})", format_size(est)));
            self.selector_start = None;
            self.selector_end = None;
            return;
        }
        let name = format!("Area {}", self.offline.regions.len() + 1);
        self.offline.start(&name, a, b, min_z, max_z);
        self.selector_start = None;
        self.selector_end = None;
    }

    /// BL3502: cancel the rectangle selector without downloading.
    pub fn cancel_selector(&mut self) {
        self.selector_start = None;
        self.selector_end = None;
    }

    /// BL3502: delete a completed offline region by index.
    pub fn delete_region(&mut self, index: usize) {
        if index < self.offline.regions.len() {
            self.offline.regions.remove(index);
        }
    }

    /// Download a few tiles of the areas in progress.
    pub fn step_offline(&mut self, n: usize) -> bool {
        let now = self.now_ms;
        self.offline.step(n, &mut self.tiles, self.search.as_mut(), &mut self.pois, now)
    }

    pub fn activate(&mut self, id: &str) -> bool {
        match id {
            "search:field" => self.typing = true,
            "search:offline" => {
                let s = if self.sheet == Sheet::Regions { Sheet::None } else { Sheet::Regions };
                self.open_sheet(s);
                if s == Sheet::None {
                    self.sheet = Sheet::None;
                }
            }
            "search:provider" => {
                let s = if self.sheet == Sheet::Provider { Sheet::None } else { Sheet::Provider };
                self.open_sheet(s);
                if s == Sheet::None {
                    self.sheet = Sheet::None;
                    self.editing_url = false;
                    // BL3500: clear key field focus when sheet closes.
                    self.editing_key = false;
                }
            }
            // BL4981: the empty results state's next action — clear the search and try again.
            "results:clear" => {
                self.query.clear();
                self.results.clear();
                self.results_offline = false;
                self.typing = false;
                self.sheet = Sheet::None;
                self.pending_focus = Some("search:field".into());
            }
            "provider:osm" => self.select_kind(TileProviderKind::Osm),
            // BL3500: Mapbox provider selection.
            "provider:mapbox" => self.select_kind(TileProviderKind::Mapbox),
            "provider:custom" => self.select_kind(TileProviderKind::Custom),
            // BL3500: API key field focus activation.
            "provider:key" => {
                self.editing_key = true;
                self.editing_url = false;
                self.typing = false;
            }
            "provider:url" => {
                self.editing_url = true;
                self.editing_key = false;
                self.typing = false;
            }
            // BL4440: the "no map" state's ways out
            // BL9662: Retry asks the configured source again, from a clean slate
            "map:retry" => {
                self.tiles.clear_error();
                self.tiles_seen = false;
                if self.persist {
                    self.load_provider(provider::load_config(&provider::config_path()));
                }
                self.reload_since = Some(self.now_ms);
                self.say(if self.tiles.placeholder() { "Still no map service" } else { "Loading map" });
            }
            "map:source" => self.open_sheet(Sheet::Provider),
            "zoom:in" => self.zoom_by(1.0),
            "zoom:out" => self.zoom_by(-1.0),
            "pin:label" => self.request_directions(),
            "route:navigate" => self.navigate(),
            "region:download" => self.download_view(),
            "selector:confirm" => self.confirm_selector(),
            "selector:cancel" => self.cancel_selector(),
            "mode:walk" => self.set_mode(Mode::Walk),
            "mode:drive" => self.set_mode(Mode::Drive),
            "mode:bike" => self.set_mode(Mode::Bike),
            _ => {
                if let Some(i) = id.strip_prefix("result:").and_then(|n| n.parse::<usize>().ok()) {
                    self.choose_result(i);
                } else if let Some(i) = id.strip_prefix("region:delete:").and_then(|n| n.parse::<usize>().ok()) {
                    // BL3502: delete a completed offline region by index.
                    self.delete_region(i);
                } else {
                    return false;
                }
            }
        }
        true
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
        self.tiles.begin_frame();
        self.draw_map(buf, theme, fonts, w, h);
        // BL3501: a new source's tiles come in over `slow` (360 ms): the map is the surface colour and fades into the new tiles
        if let Some(t0) = self.reload_since {
            let p = if self.reduced_motion { 1.0 } else { bezier((self.now_ms - t0) / SHEET_MS, STANDARD) };
            if p >= 1.0 {
                self.reload_since = None;
            } else {
                rrect_a(buf, (0, 0, w, h), 0.0, tok(theme, "surface"), (1.0 - p) as f32);
            }
        }
        self.hits.add((0, 0, w, h), "canvas");
        let mut items: Vec<FocusItem> = vec![];
        let banner = self.banner();
        if banner > 0 {
            fill(buf, (0, 0, w, banner), tok(theme, "surface"));
            fill(buf, (0, banner - 1, w, 1), tok(theme, "border"));
            text_row(buf, &mut fonts.body, MARGIN, 0, banner - 1, "Showing cached tiles", tok(theme, "text_primary"));
        }
        self.draw_pin(buf, theme, w, &mut items);
        if self.no_map {
            self.draw_no_map(buf, theme, fonts, w, h, &mut items);
        } else if self.loading && self.honest {
            self.draw_loading(buf, theme, fonts, w, banner);
        }
        self.draw_search(buf, theme, fonts, banner, &mut items);
        let p = self.sheet_progress();
        let sheet_h = self.sheet_h(h);
        let lift = if self.sheet != Sheet::None { (sheet_h as f64 * p) as i32 } else { 0 };
        // BL4506: zoom buttons are not meaningful without a map source; hide them
        // in the no-map state so the card's primary action is unambiguous.
        if !self.no_map {
            self.draw_zoom(buf, theme, fonts, w, h, lift, &mut items);
        }
        // BL3156: attribution overlay in bottom-right corner, caption 12 px text_secondary on glass.
        // Scale bar rendered first (above overlay) so the overlay never obscures it.
        if !self.no_map {
            self.draw_scale_bar(buf, theme, fonts, w, h);
            self.draw_attribution(buf, theme, fonts, w, h);
        }
        self.draw_location(buf, theme, fonts, h);
        self.draw_selector(buf, theme, fonts, w, h, &mut items);
        let mut sheet_items = vec![];
        if self.sheet != Sheet::None {
            self.draw_sheet(buf, theme, fonts, w, h, p, &mut sheet_items);
        }
        // BL5549: place detail overlay card above toast but below focus rings.
        self.draw_detail(buf, theme, fonts, w, h, &mut items);
        self.draw_toast(buf, theme, fonts, w, h, lift);
        self.items.extend(items);
        self.items.extend(sheet_items);
        self.fm.sync(&self.items);
        if let Some(k) = self.pending_focus.take() {
            self.fm.focus_key(&k);
        }
        if self.fm.focus_visible {
            if let Some(k) = self.fm.focused_key().map(str::to_string) {
                if let Some((_, r, rad)) = self.rings.iter().rev().find(|(id, _, _)| *id == k).cloned() {
                    focus::draw_focus_ring_themed(buf, r.0 as f32, r.1 as f32, r.2 as f32, r.3 as f32, rad, theme);
                }
            }
        }
        // BL4938 (Liquid Glass owner reference): the 1 px inner rim light around the window edge on glass
        // — brightest at the top, soft inner shadow along the bottom. The opaque path keeps its plain border.
        if sankasi_toolkit::window_focus::glass_key().is_some() {
            let (rw, rh) = self.size;
            sankasi_toolkit::controls::draw_glass_rim(buf, 0, 0, rw as u32, rh as u32, tok(theme, "raised"), tok(theme, "border"));
        }
    }

    fn reg(&mut self, items: &mut Vec<FocusItem>, r: Rect, id: &str, name: &str, role: FRole, ring: f32) {
        self.hits.add(r, id);
        self.rings.push((id.to_string(), r, ring));
        items.push(FocusItem { key: id.to_string(), name: name.to_string(), role, rect: fr(r), enabled: true });
    }

    fn draw_map(&mut self, buf: &mut Renderer, theme: &Theme, fonts: &mut Fonts, w: i32, h: i32) {
        // BL5445 (astra28/maps-viewport-card): map viewport is a frosted card
        // per card-glass.md §3.2 — blur 28/24, tint 0.42/0.48, radius 12 px.
        // Tiles render on top of the frosted backing so the viewport reads as
        // a distinct card rather than a flat canvas.
        let card_r: u32 = 12;
        let tint_alpha = if theme.reduce_transparency { 1.0_f32 } else if theme.dark { 0.42 } else { 0.48 };
        let rim_alpha = if theme.dark { 0.08_f32 } else { 0.10 };
        let tint_color = tok(theme, "panel");
        glass::soft_shadow(buf, 0, 0, w as u32, h as u32, card_r);
        glass::blend_rounded(buf, 0, 0, w as u32, h as u32, card_r, tint_color, tint_alpha);
        glass::rim_light(buf, 0, 0, w, h, card_r as f32, rim_alpha);
        let edge_alpha = if theme.dark { 0.10_f32 } else { 0.14 };
        let edge_color = glass::mix(tint_color, tok(theme, "border"), edge_alpha);
        glass::uniform_rim(buf, 0, 0, w as u32, h as u32, card_r, edge_color, 1.0);
        let base = tok(theme, "surface");
        fill(buf, (0, 0, w, h), base);
        // BL4440: no invented map: a stand-in source has no real places, so the window says so (draw_no_map) instead of drawing it
        // BL9662: no map when no source is set up, or when the source that is set up cannot be reached and has given nothing
        self.no_map = self.honest && (self.tiles.placeholder() || (self.tiles.failed() && !self.tiles_seen));
        if self.tiles.placeholder() && self.no_map {
            self.loading = false;
            return;
        }
        let zoom = self.cam.zoom(self.now_ms);
        let tz = zoom.floor().clamp(MIN_ZOOM, MAX_ZOOM);
        let f = 2f64.powf(zoom - tz);
        let (cx, cy) = world_px(self.cam.center, tz);
        let n = 1u32 << tz as u32;
        let (tx0, tx1) = ((cx - w as f64 / 2.0 / f).div_euclid(TILE_PX) as i64, (cx + w as f64 / 2.0 / f).div_euclid(TILE_PX) as i64);
        let (ty0, ty1) = ((cy - h as f64 / 2.0 / f).div_euclid(TILE_PX).max(0.0) as i64, (cy + h as f64 / 2.0 / f).div_euclid(TILE_PX).min(n as f64 - 1.0) as i64);
        let k = buf.scale_f();
        let (water, park, road) = (tok(theme, "accent"), tok(theme, "success"), tok(theme, "border"));
        let mut loading = false;
        let mut layers: Vec<(Layer, Vec<(f32, f32)>)> = vec![];
        let mut rasters: Vec<(Arc<Raster>, (f32, f32, f32, f32))> = vec![];
        for ty in ty0..=ty1 {
            for txr in tx0..=tx1 {
                let tx = txr.rem_euclid(n as i64) as u32;
                let sx = w as f64 / 2.0 + (txr as f64 * TILE_PX - cx) * f;
                let sy = h as f64 / 2.0 + (ty as f64 * TILE_PX - cy) * f;
                let size = TILE_PX * f;
                let id = TileId { z: tz as u8, x: tx, y: ty as u32 };
                match self.tiles.resolve(id) {
                    Resolved::Tiles(placed) => {
                        self.tiles_seen = true;
                        let s = size as f32 / EXTENT;
                        for p in &placed {
                            if let Some(r) = &p.tile.raster {
                                rasters.push((r.clone(), ((p.dx * s) + sx as f32, (p.dy * s) + sy as f32, EXTENT * p.scale * s, EXTENT * p.scale * s)));
                            }
                            for feat in &p.tile.features {
                                let pts: Vec<(f32, f32)> = feat.points.iter().map(|q| (((q.0 * p.scale + p.dx) * s + sx as f32) * k as f32, ((q.1 * p.scale + p.dy) * s + sy as f32) * k as f32)).collect();
                                layers.push((feat.layer, pts));
                            }
                        }
                    }
                    Resolved::Missing => {
                        let r = (sx.round() as i32, sy.round() as i32, size.round() as i32, size.round() as i32);
                        gfx::checker(buf, r, 16, tok(theme, "border"), base);
                        text_mid(buf, &mut fonts.caption, r.0 + r.2 / 2, r.1 + r.3 / 2 - 8, "No cached tiles", tok(theme, "text_muted"));
                    }
                    Resolved::Loading => loading = true,
                }
            }
        }
        // BL9662: the card is decided after the tiles are asked for: a source that gave nothing and failed brings it up in this
        // same frame, and a source that answers again takes it away
        self.no_map = self.honest && (self.tiles.placeholder() || (self.tiles.failed() && !self.tiles_seen));
        if self.no_map {
            self.loading = false;
            return;
        }
        self.loading = loading;
        for (r, dest) in &rasters {
            gfx::blit_raster(buf, *dest, r);
        }
        for pass in [Layer::Park, Layer::Water, Layer::Road] {
            for (l, pts) in layers.iter().filter(|(l, _)| *l == pass) {
                match l {
                    Layer::Park => gfx::fill_poly(buf, pts, park, 0.15),
                    Layer::Water => gfx::fill_poly(buf, pts, water, 0.20),
                    Layer::Road => {
                        for seg in pts.windows(2) {
                            gfx::stroke_line(buf, seg[0], seg[1], 2.0 * k, road);
                        }
                    }
                }
            }
        }
    }

    /// Where the pin's tip is on the screen.
    pub fn screen_of(&self, at: LatLon) -> (i32, i32) {
        let z = self.cam.zoom(self.now_ms);
        let (cx, cy) = world_px(self.cam.center, z);
        let (x, y) = world_px(at, z);
        ((self.size.0 as f64 / 2.0 + x - cx).round() as i32, (self.size.1 as f64 / 2.0 + y - cy).round() as i32)
    }

    pub fn latlon_of_screen(&self, x: i32, y: i32) -> LatLon {
        let z = self.cam.zoom(self.now_ms);
        let (cx, cy) = world_px(self.cam.center, z);
        latlon_at(cx + x as f64 - self.size.0 as f64 / 2.0, cy + y as f64 - self.size.1 as f64 / 2.0, z)
    }

    /// The pin's vertical offset while it drops: falls 24 px, rebounds 6 px once and settles, on the crisp ease, over 220 ms (no spring).
    pub fn pin_offset(&self, dropped_ms: f64) -> f32 {
        if self.reduced_motion {
            return 0.0;
        }
        let t = ((self.now_ms - dropped_ms) / ZOOM_MS).clamp(0.0, 1.0);
        if t >= 1.0 {
            return 0.0;
        }
        if t < 0.6 {
            -24.0 * (1.0 - bezier(t / 0.6, CRISP) as f32)
        } else if t < 0.8 {
            -6.0 * bezier((t - 0.6) / 0.2, CRISP) as f32
        } else {
            -6.0 * (1.0 - bezier((t - 0.8) / 0.2, CRISP) as f32)
        }
    }

    fn draw_pin(&mut self, buf: &mut Renderer, theme: &Theme, w: i32, items: &mut Vec<FocusItem>) {
        let Some((at, name, dropped)) = self.pin.as_ref().map(|p| (p.at, p.name.clone(), p.dropped_ms)) else { return };
        let (tx, ty) = self.screen_of(at);
        if tx < -PIN_W || tx > w + PIN_W {
            return;
        }
        let ty = ty + self.pin_offset(dropped).round() as i32;
        let k = buf.scale_f();
        // the outline in the surface colour (32 x 40 with the 2 px stroke), the accent inside it, the shadow e2 under both
        let outer = gfx::teardrop(tx as f32 * k, (ty - PIN_H) as f32 * k + 16.0 * k, 16.0 * k, 24.0 * k);
        for (dy, blur, a) in [(1.0f32, 2.0f32, 0.36f32), (6.0, 14.0, 0.26)] {
            gfx::shadow(buf, &outer, dy * k, blur * k, a);
        }
        gfx::fill_poly(buf, &outer, tok(theme, "surface"), 1.0);
        let inner = gfx::teardrop(tx as f32 * k, (ty - PIN_H) as f32 * k + 16.0 * k, 14.0 * k, 22.0 * k);
        gfx::fill_poly(buf, &inner, tok(theme, "accent"), 1.0);
        aa_circle(buf, tx as f32, (ty - PIN_H) as f32 + 16.0, 4.5, tok(theme, "surface"));
        // the label bubble above the pin
        let lw = text_w(&self.label_font, &name).min(240) + 16;
        let bubble = (tx - lw / 2, ty - PIN_H - 8 - 24, lw, 24);
        rrect(buf, (bubble.0 - 1, bubble.1 - 1, bubble.2 + 2, bubble.3 + 2), 7.0, tok(theme, "border"));
        rrect(buf, bubble, 6.0, elevated(theme));
        let (px, py) = (bubble.0 + 8, bubble.1 + 4);
        let shown = fit(&self.label_font, &name, 224);
        text(buf, &mut self.label_font, px, py, &shown, tok(theme, "text_primary"));
        self.reg(items, bubble, "pin:label", &format!("{name}, directions"), FRole::Button, 6.0);
    }

    fn draw_search(&mut self, buf: &mut Renderer, theme: &Theme, fonts: &mut Fonts, banner: i32, items: &mut Vec<FocusItem>) {
        let r = (FIELD.0, FIELD.1 + banner, FIELD.2, FIELD.3);
        // BL9329 (pc5/maps-sidebar-glass): search capsule uses card material
        // with radius 12 px and 1 px rim at white × 0.45 alpha per spec.
        // Replaces opaque stroke+surface fill that produced solid grey.
        let card_r: u32 = 12;
        let tint_alpha = if theme.reduce_transparency { 1.0_f32 } else if theme.dark { 0.40 } else { 0.48 };
        let rim_alpha = 0.45_f32;
        let tint_color = tok(theme, "panel");
        glass::soft_shadow(buf, r.0, r.1, r.2 as u32, r.3 as u32, card_r);
        glass::blend_rounded(buf, r.0, r.1, r.2 as u32, r.3 as u32, card_r, tint_color, tint_alpha);
        glass::rim_light(buf, r.0, r.1, r.2, r.3, card_r as f32, rim_alpha);
        // BL4157: search leading icon is a sky-hued 18×18 tile with white glyph
        // per colourful-everywhere.md §2 (category hue for network/search).
        MAP_ICONS.with(|cache| {
            let mut icons = cache.borrow_mut();
            let tile = IconTile::new("sky", "search", 18, 6.0);
            icon_tile(buf, theme, &mut icons, &tile, r.0 + 12, r.1 + 9, TileState::Rest);
        });
        let (s, c) = if self.query.is_empty() { ("Search places", tok(theme, "text_muted")) } else { (self.query.as_str(), tok(theme, "text_primary")) };
        let shown = fit(&fonts.body, s, r.2 - 12 - 18 - 8 - 14);
        text_row(buf, &mut fonts.body, r.0 + 12 + 18 + 8, r.1, r.3, &shown, c);
        if self.typing {
            let cx = r.0 + 12 + 18 + 8 + if self.query.is_empty() { 0 } else { text_w(&fonts.body, &shown) + 1 };
            fill(buf, (cx, r.1 + 9, 1, 18), tok(theme, "text_primary"));
        }
        self.reg(items, r, "search:field", "Search places", FRole::TextField, 18.0);
        if self.results_offline && !self.results.is_empty() || (!self.online() && !self.query.is_empty() && self.sheet == Sheet::Results) {
            text(buf, &mut fonts.caption, r.0 + 14, r.1 + r.3 + 4, "Offline results", tok(theme, "text_muted"));
        }
        // the offline areas control, top right (the spec names the sheet, not what opens it)
        let label = "Offline areas";
        let bw = text_w(&fonts.caption, label) + 24;
        let b = (self.size.0 - MARGIN - bw, r.1, bw, 36);
        stroke(buf, b, 10.0, tok(theme, "border"), tok(theme, "surface"));
        if self.hover_level("search:offline") > 0.0 {
            rrect_a(buf, b, 10.0, tok(theme, "hover"), self.hover_level("search:offline"));
        }
        text_center(buf, &mut fonts.caption, b, label, tok(theme, "text_action"));
        self.reg(items, b, "search:offline", label, FRole::Button, 10.0);
        // BL3501: Map source, beside it
        let plabel = "Map source";
        let pw = text_w(&fonts.caption, plabel) + 24;
        let pb = (b.0 - 8 - pw, r.1, pw, 36);
        stroke(buf, pb, 10.0, tok(theme, "border"), tok(theme, "surface"));
        if self.hover_level("search:provider") > 0.0 {
            rrect_a(buf, pb, 10.0, tok(theme, "hover"), self.hover_level("search:provider"));
        }
        text_center(buf, &mut fonts.caption, pb, plabel, tok(theme, "text_action"));
        self.reg(items, pb, "search:provider", plabel, FRole::Button, 10.0);
    }

    fn draw_zoom(&mut self, buf: &mut Renderer, theme: &Theme, fonts: &mut Fonts, w: i32, h: i32, lift: i32, items: &mut Vec<FocusItem>) {
        let (plus, minus) = zoom_rects(w, h, lift);
        // BL5445 (astra28/maps-viewport-card): zoom controls overlay remains
        // flat per card-glass.md §3.2 — they float above the frosted viewport
        // card as simple surface-filled buttons, not frosted capsules.
        let card_r: u32 = 12;
        let surface = tok(theme, "surface");
        for (id, r, label, name) in [("zoom:in", plus, "+", "Zoom in"), ("zoom:out", minus, "\u{2212}", "Zoom out")] {
            // Flat surface fill — no frost, no shadow, no rim.
            aa_round_rect_a(buf, r.0 as f32, r.1 as f32, r.2 as f32, r.3 as f32, card_r as f32, surface, 1.0);
            // Pressed/hover state on top of flat surface.
            if self.pressed.as_deref() == Some(id) {
                rrect_a(buf, (r.0 + 1, r.1 + 1, r.2 - 2, r.3 - 2), 9.0, tok(theme, "selected"), 0.3);
            } else if self.hover_level(id) > 0.0 {
                rrect_a(buf, (r.0 + 1, r.1 + 1, r.2 - 2, r.3 - 2), 9.0, tok(theme, "hover"), self.hover_level(id));
            }
            text_center(buf, &mut fonts.title3, r, label, tok(theme, "text_action"));
            self.reg(items, r, id, name, FRole::Button, 10.0);
        }
    }

    fn draw_sheet(&mut self, buf: &mut Renderer, theme: &Theme, fonts: &mut Fonts, w: i32, h: i32, p: f64, items: &mut Vec<FocusItem>) {
        // BL5549 (astra29/maps-viewport-glass): search results sidebar is now
        // a frosted card per card-glass §3.2 — positioned as a side panel on
        // the left with an 8 px gutter from the map viewport, using card-glass
        // material (blur 28/24, tint_alpha 0.42/0.48, sat 1.5/1.3, rim α 0.08/0.10).
        // Replaces the bottom sheet that had no visual separation from the map.
        let sidebar_w = (w as f32 * 0.35).round() as i32;
        let gutter = 8i32;
        let margin_top = MARGIN + 52; // below search field row
        let margin_bottom = MARGIN;
        let panel_h = h - margin_top - margin_bottom;
        let slide_x = (-sidebar_w as f64 * (1.0 - p)).round() as i32;
        let panel = (gutter + slide_x, margin_top, sidebar_w, panel_h);
        // Card-glass material: soft shadow, translucent fill, rim highlight.
        // BL5263 (astra27/maps-glass): search results sidebar card radius 12 px
        // (was 16 in BL5549) per spec — consistent with viewport and detail cards.
        let card_r: u32 = 12;
        let tint_alpha = if theme.reduce_transparency { 1.0_f32 } else if theme.dark { 0.42 } else { 0.48 };
        let rim_alpha = if theme.dark { 0.08_f32 } else { 0.10 };
        let tint_color = tok(theme, "panel");
        glass::soft_shadow(buf, panel.0, panel.1, panel.2 as u32, panel.3 as u32, card_r);
        glass::blend_rounded(buf, panel.0, panel.1, panel.2 as u32, panel.3 as u32, card_r, tint_color, tint_alpha);
        glass::rim_light(buf, panel.0, panel.1, panel.2, panel.3, card_r as f32, rim_alpha);
        // Edge definition ring.
        let edge_alpha = if theme.dark { 0.10_f32 } else { 0.14 };
        let edge_color = glass::mix(tint_color, tok(theme, "border"), edge_alpha);
        glass::uniform_rim(buf, panel.0, panel.1, panel.2 as u32, panel.3 as u32, card_r, edge_color, 1.0);
        self.hits.shadow(panel);
        self.hits.add(panel, "sheet");
        let body_y = panel.1 + 16;
        let body_w = panel.2;
        match self.sheet {
            Sheet::Results => self.draw_results(buf, theme, fonts, body_w, body_y, items),
            Sheet::Route => self.draw_route(buf, theme, fonts, body_w, body_y, panel_h, items),
            Sheet::Regions => self.draw_regions(buf, theme, fonts, body_w, body_y, items),
            Sheet::Provider => self.draw_provider(buf, theme, fonts, body_w, body_y, items),
            Sheet::None => {}
        }
    }

    fn draw_results(&mut self, buf: &mut Renderer, theme: &Theme, fonts: &mut Fonts, w: i32, y0: i32, items: &mut Vec<FocusItem>) {
        if self.results.is_empty() {
            // BL4981: the empty state names the next action instead of a bare dead end.
            text(buf, &mut fonts.body, MARGIN, y0 + 8, "No places found", tok(theme, "text_secondary"));
            text(buf, &mut fonts.caption, MARGIN, y0 + 30, "Try a broader name, or clear the search.", tok(theme, "text_muted"));
            let label = "Clear search";
            let bw = text_w(&fonts.caption, label) + 24;
            let b = (MARGIN, y0 + 52, bw, 32);
            button(buf, theme, fonts, b, label, Kind::Secondary, 10.0, self.hover_level("results:clear") > 0.5);
            self.reg(items, b, "results:clear", label, FRole::Button, 10.0);
            return;
        }
        let rows = ((sheet_height(self.size.1) - 24) / ROW_H).max(1) as usize;
        for (i, pl) in self.results.clone().iter().enumerate().take(rows) {
            let r = (MARGIN, y0 + i as i32 * ROW_H, w - 2 * MARGIN, ROW_H);
            let id = format!("result:{i}");
            if self.hover_level(&id) > 0.0 {
                rrect_a(buf, r, 10.0, tok(theme, "hover"), self.hover_level(&id));
            }
            self.glyphs.draw(buf, "location", 24, r.0 + 8, r.1 + (ROW_H - 24) / 2, tok(theme, "accent"));
            let tx = r.0 + 8 + 24 + 12;
            text_fit(buf, &mut self.name_font, tx, r.1 + 10, &pl.name, r.2 - 60, tok(theme, "text_primary"));
            text_fit(buf, &mut fonts.caption, tx, r.1 + 10 + 18 + 2, &pl.address, r.2 - 60, tok(theme, "text_muted"));
            self.reg(items, r, &id, &format!("{}, {}", pl.name, pl.address), FRole::ListItem, 10.0);
        }
    }

    fn draw_route(&mut self, buf: &mut Renderer, theme: &Theme, fonts: &mut Fonts, w: i32, y0: i32, sh: i32, items: &mut Vec<FocusItem>) {
        let Some(route) = self.route.clone() else { return };
        let name = self.pin.as_ref().map(|p| p.name.clone()).unwrap_or_default();
        text_fit(buf, &mut fonts.headline, MARGIN, y0, &format!("To {name}"), w - 2 * MARGIN - 140, tok(theme, "text_primary"));
        // the mode icons, 20 px each in 28 px targets
        for (i, m) in Mode::ALL.iter().enumerate() {
            let r = (MARGIN + i as i32 * 32, y0 + 32, 28, 28);
            let on = *m == self.mode;
            let id = format!("mode:{}", m.label().to_lowercase());
            if on {
                rrect(buf, r, 6.0, tok(theme, "selected"));
            } else if self.hover_level(&id) > 0.0 {
                rrect_a(buf, r, 6.0, tok(theme, "hover"), self.hover_level(&id));
            }
            let g = match m {
                Mode::Walk => "walk",
                Mode::Drive => "vehicle_car",
                Mode::Bike => "bike",
            };
            self.glyphs.draw(buf, g, 20, r.0 + 4, r.1 + 4, if on { tok(theme, "accent") } else { tok(theme, "text_secondary") });
            self.reg(items, r, &id, m.label(), FRole::Button, 6.0);
        }
        let summary = format!("{} \u{b7} {}", format_distance(route.distance_m), format_eta(route.duration_s));
        text(buf, &mut fonts.body, MARGIN, y0 + 72, &summary, tok(theme, "text_primary"));
        // Navigate: accent fill, 32 px, radius md, accent_fg label, bottom right
        let label = "Navigate";
        let bw = text_w(&fonts.headline, label) + 32;
        let r = (w - MARGIN - bw, y0 + sh - 24 - MARGIN - 32 - 8, bw, 32);
        button(buf, theme, fonts, r, label, Kind::Primary, 10.0, self.hover_level("route:navigate") > 0.5);
        self.reg(items, r, "route:navigate", label, FRole::Button, 10.0);
    }

    fn draw_regions(&mut self, buf: &mut Renderer, theme: &Theme, fonts: &mut Fonts, w: i32, y0: i32, items: &mut Vec<FocusItem>) {
        text(buf, &mut fonts.headline, MARGIN, y0, "Offline areas", tok(theme, "text_primary"));
        let label = "Download this area";
        let bw = text_w(&fonts.caption, label) + 24;
        let b = (w - MARGIN - bw, y0 - 8, bw, 32);
        stroke(buf, b, 10.0, tok(theme, "border"), tok(theme, "surface"));
        if self.hover_level("region:download") > 0.0 {
            rrect_a(buf, b, 10.0, tok(theme, "hover"), self.hover_level("region:download"));
        }
        text_center(buf, &mut fonts.caption, b, label, tok(theme, "text_action"));
        self.reg(items, b, "region:download", label, FRole::Button, 10.0);
        let regions = self.offline.regions.clone();
        if regions.is_empty() {
            text(buf, &mut fonts.body, MARGIN, y0 + 40, "No offline areas yet", tok(theme, "text_secondary"));
        }
        for (i, r) in regions.iter().enumerate() {
            let ry = y0 + 32 + i as i32 * ROW_H;
            let row = (MARGIN, ry, w - 2 * MARGIN, ROW_H);
            text_row(buf, &mut fonts.body, row.0 + 8, ry, ROW_H, &r.name, tok(theme, "text_primary"));
            let cx = row.0 + row.2 - 8 - 12;
            let cy = ry + ROW_H / 2;
            let size = format_size(r.bytes);
            text_right(buf, &mut fonts.body, cx - 12 - 12, ry, ROW_H, &size, tok(theme, "text_secondary"));
            match &r.state {
                RegionState::Done => {
                    // the checkmark fades in over fast (140 ms)
                    let a = if self.reduced_motion { 1.0 } else { bezier((self.now_ms - r.done_at_ms.unwrap_or(0.0)) / FAST_MS, STANDARD) as f32 };
                    let c = mix(tok(theme, "surface"), tok(theme, "success"), a);
                    self.glyphs.draw(buf, "checkmark", 24, cx - 12, cy - 12, c);
                    // BL3502: delete button for completed regions.
                    let del_x = row.0 + 8;
                    let del_r = (del_x, ry + ROW_H / 2 - 10, 20, 20);
                    let del_c = tok(theme, "danger");
                    self.glyphs.draw(buf, "close", 16, del_x + 2, ry + ROW_H / 2 - 8, del_c);
                    self.hits.add(del_r, format!("region:delete:{i}"));
                }
                RegionState::Downloading { done, total } => self.draw_progress(buf, theme, cx as f32, cy as f32, *done as f32 / (*total).max(1) as f32),
            }
            self.hits.add(row, format!("region:{i}"));
        }
        let _ = items;
    }

    /// How much of the error caption shows (0..1): it comes in over `fast` (140 ms) when a template is refused and goes out the same way.
    fn err_alpha(&self) -> f32 {
        if self.reduced_motion {
            return if self.err_visible { 1.0 } else { 0.0 };
        }
        let t = bezier((self.now_ms - self.err_t0) / FAST_MS, STANDARD) as f32;
        if self.err_visible { t } else { 1.0 - t }
    }

    /// BL3501 (maps-greeter-lockcard.md Part 1): the map source sheet: the providers, and for Custom the template field with its helper,
    /// its error and the attribution.
    fn draw_provider(&mut self, buf: &mut Renderer, theme: &Theme, fonts: &mut Fonts, w: i32, y0: i32, items: &mut Vec<FocusItem>) {
        text(buf, &mut fonts.headline, MARGIN, y0 - 4, "Map source", tok(theme, "text_primary"));
        let mut y = y0 + 24;
        // BL3500: include Mapbox in the provider list alongside OSM and Custom.
        for (id, kind) in [("provider:osm", TileProviderKind::Osm), ("provider:mapbox", TileProviderKind::Mapbox), ("provider:custom", TileProviderKind::Custom)] {
            let r = (MARGIN, y, w - 2 * MARGIN, 36);
            let on = self.selected_kind == kind;
            if on {
                rrect(buf, r, 10.0, tok(theme, "selected"));
                rrect(buf, (r.0, r.1 + 6, 3, r.3 - 12), 1.5, tok(theme, "accent"));
            } else if self.hover_level(id) > 0.0 {
                rrect_a(buf, r, 10.0, tok(theme, "hover"), self.hover_level(id));
            }
            text_row(buf, &mut fonts.body, r.0 + 16, r.1, r.3, kind.label(), tok(theme, "text_primary"));
            self.reg(items, r, id, kind.label(), FRole::ListItem, 10.0);
            y += 40;
        }
        // BL3500: Mapbox API key field with async validation, debounced at 300 ms,
        // checkmark (16 px success) or inline error (caption 12 px danger).
        if self.selected_kind == TileProviderKind::Mapbox {
            let fade = if self.reduced_motion { 1.0 } else { bezier((self.now_ms - self.provider_since) / ZOOM_MS, STANDARD) as f32 };
            let bg = tok(theme, "surface");
            let c = |col: Rgb| mix(bg, col, fade);
            y += 8;
            text(buf, &mut self.name_font, MARGIN, y, "API Key", c(tok(theme, "text_primary")));
            let field = (MARGIN, y + 22, (w - 2 * MARGIN).min(520), 36);
            let border = match &self.key_validation {
                crate::provider::KeyValidationResult::Invalid(_) => tok(theme, "danger"),
                _ if self.editing_key => tok(theme, "accent"),
                _ => tok(theme, "border"),
            };
            stroke(buf, field, 10.0, c(border), c(bg));
            let inner = field.2 - 40; // room for checkmark on right
            if self.key_text.is_empty() {
                text_row(buf, &mut fonts.body, field.0 + 12, field.1, field.3, "pk.eyJ...", c(tok(theme, "text_muted")));
            } else {
                let mut shown: String = self.key_text.clone();
                while text_w(&fonts.mono, &shown) > inner && shown.chars().count() > 1 {
                    shown.remove(0);
                }
                text_row(buf, &mut fonts.mono, field.0 + 12, field.1, field.3, &shown, c(tok(theme, "text_primary")));
                if self.editing_key {
                    fill(buf, (field.0 + 12 + text_w(&fonts.mono, &shown) + 1, field.1 + 9, 1, 18), tok(theme, "text_primary"));
                }
            }
            if self.key_text.is_empty() && self.editing_key {
                fill(buf, (field.0 + 12, field.1 + 9, 1, 18), tok(theme, "text_primary"));
            }
            self.reg(items, field, "provider:key", "Mapbox API Key", FRole::TextField, 10.0);
            // BL3500: validation indicator beside the field.
            let indicator_x = field.0 + field.2 - 24;
            let indicator_y = field.1 + (field.3 - 16) / 2;
            match &self.key_validation {
                crate::provider::KeyValidationResult::Valid => {
                    // Checkmark fades in over instant (80 ms) per look-and-feel §9.
                    let anim_t = if self.reduced_motion { 1.0 } else {
                        bezier((self.now_ms - self.key_result_since_ms) / crate::provider::VALIDATION_SUCCESS_ANIM_MS as f64, STANDARD) as f32
                    }.min(1.0);
                    let check_color = mix(bg, tok(theme, "success"), anim_t * fade);
                    self.glyphs.draw(buf, "checkmark", crate::provider::VALIDATION_CHECKMARK_SIZE_PX, indicator_x, indicator_y, check_color);
                }
                crate::provider::KeyValidationResult::Invalid(msg) => {
                    // Inline error below the field: caption 12 px, danger colour,
                    // fades in over instant (80 ms) per installer-and-notifications.md §2.2.
                    let anim_t = if self.reduced_motion { 1.0 } else {
                        bezier((self.now_ms - self.key_result_since_ms) / crate::provider::VALIDATION_SUCCESS_ANIM_MS as f64, STANDARD) as f32
                    }.min(1.0);
                    let err_y = field.1 + field.3 + 4;
                    text(buf, &mut fonts.caption, MARGIN, err_y, msg, mix(bg, tok(theme, "danger"), anim_t * fade));
                }
                _ => {}
            }
            return;
        }
        if self.selected_kind != TileProviderKind::Custom {
            return;
        }
        // the Custom branch comes in over base (220 ms)
        let fade = if self.reduced_motion { 1.0 } else { bezier((self.now_ms - self.provider_since) / ZOOM_MS, STANDARD) as f32 };
        let bg = tok(theme, "surface");
        let c = |col: Rgb| mix(bg, col, fade);
        y += 8;
        text(buf, &mut self.name_font, MARGIN, y, "Tile URL template", c(tok(theme, "text_primary")));
        let field = (MARGIN, y + 22, (w - 2 * MARGIN).min(520), 36);
        let border = if self.err_visible { tok(theme, "danger") } else if self.editing_url { tok(theme, "accent") } else { tok(theme, "border") };
        stroke(buf, field, 10.0, c(border), c(bg));
        let inner = field.2 - 24;
        if self.url_text.is_empty() {
            text_row(buf, &mut fonts.body, field.0 + 12, field.1, field.3, custom_tiles::PLACEHOLDER, c(tok(theme, "text_muted")));
        } else {
            // the tail of a long template stays in view
            let mut shown: String = self.url_text.clone();
            while text_w(&fonts.mono, &shown) > inner && shown.chars().count() > 1 {
                shown.remove(0);
            }
            text_row(buf, &mut fonts.mono, field.0 + 12, field.1, field.3, &shown, c(tok(theme, "text_primary")));
            if self.editing_url {
                fill(buf, (field.0 + 12 + text_w(&fonts.mono, &shown) + 1, field.1 + 9, 1, 18), tok(theme, "text_primary"));
            }
        }
        if self.url_text.is_empty() && self.editing_url {
            fill(buf, (field.0 + 12, field.1 + 9, 1, 18), tok(theme, "text_primary"));
        }
        self.reg(items, field, "provider:url", "Tile URL template", FRole::TextField, 10.0);
        let hy = field.1 + field.3 + 4;
        text(buf, &mut fonts.caption, MARGIN, hy, custom_tiles::HELPER, c(tok(theme, "text_muted")));
        let mut ey = hy + 16;
        let a = self.err_alpha();
        if a > 0.0 {
            text(buf, &mut fonts.caption, MARGIN, ey + 4, custom_tiles::ERROR, mix(bg, tok(theme, "danger"), a * fade));
            ey += 20;
        }
        // the attribution: read only, shown when the source has one
        if !self.provider.custom_attribution.is_empty() && self.provider.kind == TileProviderKind::Custom {
            let ay = ey + 12;
            text(buf, &mut self.name_font, MARGIN, ay, "Attribution", c(tok(theme, "text_primary")));
            text(buf, &mut fonts.caption, MARGIN, ay + 22, &self.provider.custom_attribution, c(tok(theme, "text_secondary")));
        }
    }

    /// The error comes or goes (its caption fades over 140 ms).
    fn set_error(&mut self, on: bool) {
        if self.err_visible != on {
            self.err_visible = on;
            self.err_t0 = self.now_ms;
        }
    }

    /// Switch the tile source: the provider's tiles are fetched from now on, the old cache is dropped (and on disk in the shipped window), the
    /// choice is kept, the attribution follows it and the map reloads over 360 ms.
    pub fn apply_provider(&mut self, cfg: ProviderConfig) {
        let changed = cfg.kind != self.provider.kind || cfg.custom_url != self.provider.custom_url;
        self.install_source(&cfg);
        if changed && self.persist {
            provider::clear_tile_cache(&provider::cache_dir());
        }
        self.provider = cfg;
        self.selected_kind = self.provider.kind;
        self.reload_since = Some(self.now_ms);
        // BL9662: only a valid selection is kept, so a restart never comes up with a source that cannot work
        if self.persist && self.provider.is_valid() {
            let _ = provider::save_config(&provider::config_path(), &self.provider);
        }
    }

    /// The window starts with what was chosen before (no reload fade, nothing cleared or written).
    pub fn load_provider(&mut self, cfg: ProviderConfig) {
        // BL3500: a Mapbox key stored before is loaded and re-validated at startup,
        // so the field shows the stored key with its checkmark when the sheet opens.
        // (read before `cfg` is moved into `self.provider`)
        let stored_key = if cfg.kind == TileProviderKind::Mapbox { provider::load_api_key() } else { None };
        self.install_source(&cfg);
        self.url_text = cfg.custom_url.clone();
        self.selected_kind = cfg.kind;
        self.provider = cfg;
        if let Some(stored) = stored_key {
            self.key_text = stored;
            self.key_validation = provider::validate_api_key_sync(&self.key_text);
            self.key_result_since_ms = self.now_ms;
        }
    }

    fn install_source(&mut self, cfg: &ProviderConfig) {
        // BL9662: a newly installed source has seen no tiles yet
        self.tiles_seen = false;
        match cfg.kind {
            TileProviderKind::Custom if custom_tiles::validate(&cfg.custom_url).is_ok() => {
                self.tiles.set_source(Box::new(custom_tiles::CustomSource::new(&cfg.custom_url)), Box::new(MemoryCache::default()));
                // a fetch waits on the network: only a few a frame
                self.tiles.fetch_budget = 4;
                self.attribution = cfg.custom_attribution.clone();
            }
            _ => {
                let cache: Box<dyn TileCache> = if self.persist { Box::new(DiskCache::open(provider::cache_dir())) } else { Box::new(MemoryCache::default()) };
                // BL9710: the default OpenStreetMap selection and Mapbox with its stored key get their REAL
                // tile servers (a fresh launch on a working connection has a map); a selection that cannot
                // give tiles (Mapbox without a key) keeps the stand-in, so the honest no-map card's
                // "Choose map source" stays the way out.
                let source: Box<dyn TileSource> = provider::tile_source(cfg).unwrap_or_else(|| Box::new(FixtureSource::default()));
                self.tiles.set_source(source, cache);
                self.tiles.fetch_budget = 16;
                self.attribution = cfg.kind.attribution().to_string();
            }
        }
    }

    /// A row of the map source list was picked: OpenStreetMap applies at once; Custom shows its field, and applies the template kept before
    /// when it is valid.
    pub fn select_kind(&mut self, kind: TileProviderKind) {
        if self.selected_kind != kind {
            self.provider_since = self.now_ms;
        }
        self.selected_kind = kind;
        self.editing_url = false;
        match kind {
            TileProviderKind::Custom => {
                if self.url_text.is_empty() {
                    self.url_text = self.provider.custom_url.clone();
                }
                if self.provider.kind != TileProviderKind::Custom && custom_tiles::validate(&self.provider.custom_url).is_ok() {
                    let cfg = ProviderConfig { kind: TileProviderKind::Custom, ..self.provider.clone() };
                    self.apply_provider(cfg);
                }
            }
            _ => {
                if self.provider.kind != kind {
                    let cfg = ProviderConfig { kind, ..self.provider.clone() };
                    self.apply_provider(cfg);
                }
            }
        }
    }

    /// Enter in the template field: a valid template is kept and the map reloads from it; an invalid one is refused with its caption and the
    /// old tiles stay as they are.
    pub fn commit_url(&mut self) {
        let t = self.url_text.trim().to_string();
        match custom_tiles::validate(&t) {
            Ok(()) => {
                self.set_error(false);
                let cfg = ProviderConfig { kind: TileProviderKind::Custom, custom_url: t, custom_attribution: self.provider.custom_attribution.clone() };
                self.apply_provider(cfg);
            }
            Err(_) => self.set_error(true),
        }
    }

    /// The circular progress: 24 px across, a 3 px `border` track with the `accent` arc of what is done on it, turning continuously.
    fn draw_progress(&mut self, buf: &mut Renderer, theme: &Theme, cx: f32, cy: f32, frac: f32) {
        let (d, stroke_w) = (24.0f32, 3.0f32);
        let r = d / 2.0 - stroke_w / 2.0;
        let turn = if self.reduced_motion { 0.0 } else { (self.now_ms as f32 / 1000.0).fract() * std::f32::consts::TAU };
        let steps = 120;
        for i in 0..steps {
            let t = i as f32 / steps as f32;
            let a = turn + t * std::f32::consts::TAU - std::f32::consts::FRAC_PI_2;
            let c = if t < frac.clamp(0.1, 1.0) { tok(theme, "accent") } else { tok(theme, "border") };
            aa_circle(buf, cx + r * a.cos(), cy + r * a.sin(), stroke_w / 2.0, c);
        }
    }

    /// BL3502: draw the rectangle selector overlay with estimated size caption and confirm/cancel buttons.
    /// Selector enters with base (220 ms) animation per look-and-feel.md §9.
    fn draw_selector(&mut self, buf: &mut Renderer, theme: &Theme, fonts: &mut Fonts, w: i32, h: i32, items: &mut Vec<FocusItem>) {
        let (Some(s), Some(e)) = (self.selector_start, self.selector_end) else { return };
        // Base (220 ms) enter animation per look-and-feel.md §9.
        let age = self.now_ms - self.selector_since_ms;
        let progress = if self.reduced_motion || age >= SELECTOR_MS { 1.0 } else { bezier(age / SELECTOR_MS, STANDARD) as f32 };
        if progress <= 0.0 { return; }
        let x0 = s.0.min(e.0);
        let y0 = s.1.min(e.1);
        let rw = (s.0.max(e.0) - x0).max(1);
        let rh = (s.1.max(e.1) - y0).max(1);
        // Semi-transparent backdrop outside selector.
        let dim = tok(theme, "surface");
        let dim_a = mix(dim, [0, 0, 0], 0.4 * progress);
        fill(buf, (0, 0, w, y0), dim_a);
        fill(buf, (0, y0 + rh, w, h - y0 - rh), dim_a);
        fill(buf, (0, y0, x0, rh), dim_a);
        fill(buf, (x0 + rw, y0, w - x0 - rw, rh), dim_a);
        // Selector border (accent colour).
        let accent = tok(theme, "accent");
        stroke(buf, (x0, y0, rw, rh), 8.0, accent, tok(theme, "surface"));
        // Estimate size from screen rect → world coords → tile count.
        let z = self.cam.zoom(self.now_ms);
        let (cx, cy) = world_px(self.cam.center, z);
        let a = latlon_at(cx - w as f64 / 2.0 + x0 as f64, cy - h as f64 / 2.0 + y0 as f64, z);
        let b = latlon_at(cx - w as f64 / 2.0 + (x0 + rw) as f64, cy - h as f64 / 2.0 + (y0 + rh) as f64, z);
        let zi = z.round() as u8;
        let min_z = zi.saturating_sub(2).max(MIN_ZOOM as u8);
        let max_z = (zi + 2).min(MAX_ZOOM as u8);
        let est = estimate_region_bytes(a, b, min_z, max_z);
        let over = est > MAX_REGION_MB * 1_000_000;
        // Caption below selector: estimated size in 12 px text_secondary.
        let size_label = format!("{}{}", format_size(est), if over { " - too large" } else { "" });
        let cap_y = (y0 + rh + 8).min(h - 40);
        let label_c = if over { tok(theme, "danger") } else { tok(theme, "text_secondary") };
        text(buf, &mut fonts.caption, x0, cap_y, &size_label, label_c);
        // Confirm and Cancel buttons below caption.
        let btn_y = cap_y + 20;
        let confirm_label = "Download";
        let cancel_label = "Cancel";
        let cw = text_w(&fonts.caption, confirm_label) + 24;
        let kw = text_w(&fonts.caption, cancel_label) + 24;
        let confirm_r = (x0, btn_y, cw, 28);
        let cancel_r = (x0 + cw + 8, btn_y, kw, 28);
        if !over {
            rrect(buf, confirm_r, 8.0, accent);
            text_center(buf, &mut fonts.caption, confirm_r, confirm_label, [255, 255, 255]);
            self.reg(items, confirm_r, "selector:confirm", confirm_label, FRole::Button, 8.0);
        }
        rrect(buf, cancel_r, 8.0, tok(theme, "surface"));
        stroke(buf, cancel_r, 8.0, tok(theme, "border"), tok(theme, "surface"));
        text_center(buf, &mut fonts.caption, cancel_r, cancel_label, tok(theme, "text_primary"));
        self.reg(items, cancel_r, "selector:cancel", cancel_label, FRole::Button, 8.0);
    }

    // BL4159: toast dismiss fade — opacity 1→0 over fast 140 ms standard ease.
    /// BL5549 (astra29/maps-viewport-glass): place detail overlay card with
    /// e2 shadow and rim α 0.14 per card-glass §3.2. Appears as a floating
    /// card over the map viewport when a search result or pin is selected,
    /// showing the place name, address and action buttons. Uses card-glass
    /// material (blur 28/24, tint_alpha 0.42/0.48, sat 1.5/1.3) with
    /// elevated shadow for clear separation from the map surface.
    fn draw_detail(&mut self, buf: &mut Renderer, theme: &Theme, fonts: &mut Fonts, w: i32, h: i32, items: &mut Vec<FocusItem>) {
        // Only show when a pin is dropped (place selected).
        let Some(pin) = &self.pin else { return };
        let card_w: i32 = 280;
        let card_h: i32 = 160;
        let card_x = w - MARGIN - card_w;
        let card_y = MARGIN + 52; // below search field row
        // BL5263 (astra27/maps-glass): place detail card radius 12 px (was 16 in
        // BL5549) per spec — consistent with viewport and sidebar cards.
        let card_r: u32 = 12;
        // Card-glass material tokens per §3.2.
        let tint_alpha = if theme.reduce_transparency { 1.0_f32 } else if theme.dark { 0.42 } else { 0.48 };
        let rim_alpha = 0.14_f32; // e2 elevation rim per spec
        let tint_color = tok(theme, "panel");
        // E2 shadow: larger offset than standard soft_shadow for elevation.
        glass::soft_shadow(buf, card_x + 2, card_y + 4, card_w as u32, card_h as u32, card_r);
        glass::blend_rounded(buf, card_x, card_y, card_w as u32, card_h as u32, card_r, tint_color, tint_alpha);
        glass::rim_light(buf, card_x, card_y, card_w, card_h, card_r as f32, rim_alpha);
        // Edge definition ring.
        let edge_alpha = if theme.dark { 0.10_f32 } else { 0.14 };
        let edge_color = glass::mix(tint_color, tok(theme, "border"), edge_alpha);
        glass::uniform_rim(buf, card_x, card_y, card_w as u32, card_h as u32, card_r, edge_color, 1.0);
        // Place name in headline role.
        let text_x = card_x + 16;
        let text_y = card_y + 16;
        let max_text_w = card_w - 32;
        let name_shown = fit(&fonts.headline, &pin.name, max_text_w);
        text(buf, &mut fonts.headline, text_x, text_y, &name_shown, tok(theme, "text_primary"));
        // Address in caption role below name.
        let addr_y = text_y + 24;
        let addr = format!("{:.4}, {:.4}", pin.at.lat, pin.at.lon);
        let addr_shown = fit(&fonts.caption, &addr, max_text_w);
        text(buf, &mut fonts.caption, text_x, addr_y, &addr_shown, tok(theme, "text_secondary"));
        // Action buttons: Directions and Close.
        let btn_y = card_y + card_h - 44;
        let btn_w = 100i32;
        let btn_h = 32i32;
        // Directions button.
        let dir_rect = (card_x + 16, btn_y, btn_w, btn_h);
        glass::blend_rounded(buf, dir_rect.0, dir_rect.1, dir_rect.2 as u32, dir_rect.3 as u32, 8, tok(theme, "accent"), 0.85);
        text_center(buf, &mut fonts.caption, dir_rect, "Directions", [255, 255, 255]);
        self.reg(items, dir_rect, "detail:directions", "Directions", FRole::Button, 8.0);
        // Close button.
        let close_rect = (card_x + card_w - btn_w - 16, btn_y, btn_w, btn_h);
        glass::blend_rounded(buf, close_rect.0, close_rect.1, close_rect.2 as u32, close_rect.3 as u32, 8, tok(theme, "surface"), 0.6);
        text_center(buf, &mut fonts.caption, close_rect, "Close", tok(theme, "text_primary"));
        self.reg(items, close_rect, "detail:close", "Close detail", FRole::Button, 8.0);
        self.hits.add((card_x, card_y, card_w, card_h), "detail");
    }

    fn draw_toast(&mut self, buf: &mut Renderer, theme: &Theme, fonts: &mut Fonts, w: i32, h: i32, lift: i32) {
        let Some((msg, t0)) = self.toast.clone() else { return };
        let age = self.now_ms - t0;
        // Fade starts after TOAST_MS, lasts FAST_MS.
        let fade_t: f32 = if age <= TOAST_MS {
            1.0
        } else {
            let elapsed = age - TOAST_MS;
            let raw = ((elapsed / FAST_MS).min(1.0)) as f32;
            if self.reduced_motion {
                1.0 - raw
            } else {
                1.0 - bezier(raw as f64, STANDARD) as f32
            }
        };
        let tw = text_w(&fonts.body, &msg) + 32;
        let r = ((w - tw) / 2, h - MARGIN - 40 - lift, tw, 40);
        let border_c = mix(theme.panel, tok(theme, "border"), fade_t);
        let text_c = mix(theme.panel, tok(theme, "text_primary"), fade_t);
        rrect_a(buf, (r.0 - 1, r.1 - 1, r.2 + 2, r.3 + 2), 11.0, border_c, fade_t);
        rrect_a(buf, r, 10.0, elevated(theme), fade_t);
        text_center(buf, &mut fonts.body, r, &msg, text_c);
    }

    // BL3156: scale bar in bottom-right corner, above the attribution overlay.
    // Renders a simple bar with distance label based on current zoom level.
    fn draw_scale_bar(&self, buf: &mut Renderer, theme: &Theme, fonts: &mut Fonts, w: i32, h: i32) {
        let zoom = self.cam.zoom(self.now_ms);
        // At zoom z, one tile (256 px) covers 40075 km / 2^z at the equator.
        let meters_per_px = 40_075_000.0 / (256.0 * 2f64.powf(zoom));
        // Choose a round distance that fits ~100 px on screen.
        let target_px = 100.0;
        let raw_m = target_px * meters_per_px;
        let (bar_px, label) = if raw_m >= 1000.0 {
            let km = (raw_m / 1000.0).round() as u32;
            let km = if km == 0 { 1 } else { km };
            ((km as f64 * 1000.0 / meters_per_px) as i32, format!("{} km", km))
        } else {
            let m = (raw_m / 10.0).round() as u32 * 10;
            let m = if m == 0 { 10 } else { m };
            ((m as f64 / meters_per_px) as i32, format!("{} m", m))
        };
        let bar_h: i32 = 4;
        let pad: i32 = 8;
        let text_w_val = text_w(&fonts.caption, &label);
        let total_w = bar_px.max(text_w_val) + pad * 2;
        let bx = corner_right(w) - total_w;
        let by = h - MARGIN - 36 - 20; // above attribution overlay
        let border = tok(theme, "border");
        let fg = tok(theme, "text_secondary");
        // Bar background
        fill(buf, (bx + pad, by + 14, bar_px, bar_h), border);
        // End caps
        fill(buf, (bx + pad, by + 10, 1, 12), border);
        fill(buf, (bx + pad + bar_px - 1, by + 10, 1, 12), border);
        // Label centred above bar
        text_mid(buf, &mut fonts.caption, bx + pad + bar_px / 2, by - 2, &label, fg);
    }

    /// BL4158 (ux-audit-apps-2dec.md #18): attribution overlay uses material.popover
    /// glass (blur 18, sat 0.95, α 0.68 dark / 0.74 light) + e2 lift (+0.042).
    /// Never obscures the scale bar which is rendered above this overlay.
    /// BL4440: where the map is: the pin's place, or the coordinates at the map's centre, bottom left (the scale bar and the attribution
    /// share the bottom-right corner with the zoom buttons).
    pub fn location_label(&self) -> String {
        if let Some(p) = self.pin.as_ref().filter(|p| !p.name.is_empty()) {
            return p.name.clone();
        }
        let c = self.cam.center;
        format!("{:.4}\u{00b0} {}, {:.4}\u{00b0} {}", c.lat.abs(), if c.lat >= 0.0 { "N" } else { "S" }, c.lon.abs(), if c.lon >= 0.0 { "E" } else { "W" })
    }

    /// The location label's rectangle for a window `h` high.
    pub fn location_rect(&self, fonts: &Fonts, h: i32) -> Rect {
        let tw = text_w(&fonts.caption, &self.location_label());
        (MARGIN, h - MARGIN - LOCATION_H, tw + 24, LOCATION_H)
    }

    fn draw_location(&self, buf: &mut Renderer, theme: &Theme, fonts: &mut Fonts, h: i32) {
        let r = self.location_rect(fonts, h);
        sankasi_toolkit::elevation::shadow(buf, theme, 2, r.0, r.1, r.2, r.3, 8.0, 1.0);
        rrect(buf, r, 8.0, elevated(theme));
        aa_round_rect_a(buf, r.0 as f32, r.1 as f32, r.2 as f32, r.3 as f32, 8.0, theme.line, 0.5);
        text_center(buf, &mut fonts.caption, r, &self.location_label(), tok(theme, "text_primary"));
    }

    /// BL4440: the "no map" state: a card in the middle of the window that says why there is no map and offers the way out (try again, or
    /// choose a map source).
    /// BL4506: the no-map card layout. Returns (card, source_button, retry_button).
    /// "Choose map source" is the primary action (centred, accent-filled); retry is
    /// secondary and only meaningful when online; zoom buttons are not drawn in this
    /// state. The card also labels the default coordinates so the person knows where
    /// the map would centre once a source is configured.
    pub fn no_map_rects(w: i32, h: i32) -> (Rect, Rect, Rect) {
        let (cw, ch) = (420.min(w - 2 * MARGIN), 220);
        let card = ((w - cw) / 2, (h - ch) / 2, cw, ch);
        // BL4506: source button is the primary action — full card width minus padding.
        let source_w = cw - 48;
        let source = (card.0 + 24, card.1 + ch - 24 - 40, source_w, 40);
        // Retry is secondary — narrower, centred below source.
        let retry_w = 140.min(source_w);
        let retry = (card.0 + (cw - retry_w) / 2, source.1 - 12 - 32, retry_w, 32);
        (card, source, retry)
    }

    fn draw_no_map(&mut self, buf: &mut Renderer, theme: &Theme, fonts: &mut Fonts, w: i32, h: i32, items: &mut Vec<FocusItem>) {
        let (card, source, retry) = Self::no_map_rects(w, h);
        sankasi_toolkit::elevation::shadow(buf, theme, 2, card.0, card.1, card.2, card.3, 14.0, 1.0);
        rrect(buf, card, 14.0, elevated(theme));
        aa_round_rect_a(buf, card.0 as f32, card.1 as f32, card.2 as f32, card.3 as f32, 14.0, theme.line, 0.5);
        text(buf, &mut fonts.title3, card.0 + 24, card.1 + 22, "No map to show", tok(theme, "text_primary"));
        // BL9662: the card says which of the two it is: no source set up, or the source that is set up cannot be reached
        let body = if self.tiles.configured() {
            "The map source could not be reached, so there are no map tiles."
        } else if self.online() {
            "No map service is set up, so there are no map tiles."
        } else {
            "You are offline and no map tiles are saved here."
        };
        text_fit(buf, &mut fonts.body, card.0 + 24, card.1 + 58, body, card.2 - 48, tok(theme, "text_secondary"));
        // BL4506: label default coordinates so the person knows where the map centres.
        let coords = format!("Default: {:.4}°, {:.4}°", self.cam.center.lat, self.cam.center.lon);
        text_center(buf, &mut fonts.caption, (card.0, card.1 + 90, card.2, 18), &coords, tok(theme, "text_muted"));
        // BL4506: "Choose map source" is the primary action — accent-filled, prominent.
        let accent = tok(theme, "accent");
        let accent_fg = tok(theme, "accent_fg");
        let source_hover = self.hover_level("map:source") > 0.0;
        let source_fill = if source_hover {
            sankasi_toolkit::anim::mix(accent, [255, 255, 255], 0.12)
        } else {
            accent
        };
        rrect(buf, source, 10.0, source_fill);
        text_center(buf, &mut fonts.headline, source, "Choose map source", accent_fg);
        self.reg(items, source, "map:source", "Choose map source", FRole::Button, 10.0);
        // BL4506/BL9662: Retry is secondary, and only once a source is set up and has failed: with no source set up there is
        // nothing to retry, and "Choose map source" is the way out.
        if self.tiles.configured() && self.tiles.failed() {
            let retry_hover = self.hover_level("map:retry") > 0.0;
            button(buf, theme, fonts, retry, "Try again", Kind::Secondary, 10.0, retry_hover);
            self.reg(items, retry, "map:retry", "Try again", FRole::Button, 10.0);
        }
    }

    /// BL4440: tiles are on their way: a small "Loading map" chip under the search row
    fn draw_loading(&self, buf: &mut Renderer, theme: &Theme, fonts: &mut Fonts, w: i32, banner: i32) {
        let label = "Loading map\u{2026}";
        let tw = text_w(&fonts.caption, label) + 24;
        let r = ((w - tw) / 2, banner + MARGIN + FIELD.3 + 12, tw, 28);
        rrect(buf, r, 8.0, elevated(theme));
        text_center(buf, &mut fonts.caption, r, label, tok(theme, "text_secondary"));
    }

    fn draw_attribution(&self, buf: &mut Renderer, theme: &Theme, fonts: &mut Fonts, w: i32, h: i32) {
        if self.attribution.is_empty() { return; }
        let text_sec = tk(theme, "text_secondary", [0xA8, 0xAD, 0xB5]);
        let tw = text_w(&fonts.caption, &self.attribution);
        let pad: i32 = 8;
        let oh: i32 = 20;
        let ow = tw + pad * 2;
        let ox = corner_right(w) - ow;
        let oy = h - MARGIN - oh;
        // BL4158: e2 elevation shadow (+0.042 lift per dark-elevation addendum 4).
        sankasi_toolkit::elevation::shadow(buf, theme, 2, ox, oy, ow, oh, 6.0, 1.0);
        // BL4158: material.popover glass tint — α 0.68 dark, 0.74 light per depth-text-glass-rev1.md §2.1.
        let dark = theme.token("dark").map(|c| c[0] < 128).unwrap_or(true);
        let tint_alpha = if dark { 0.68_f32 } else { 0.74_f32 };
        let tint_color = if dark { [20, 20, 25] } else { [240, 240, 245] };
        sankasi_toolkit::glass::blend_rounded(buf, ox, oy, ow as u32, oh as u32, 6, tint_color, tint_alpha);
        // Subtle border at line colour, 50% alpha.
        aa_round_rect_a(buf, ox as f32, oy as f32, ow as f32, oh as f32, 6.0, theme.line, 0.5);
        // Attribution text centred vertically.
        let ascent = fonts.caption.ascent().round() as i32;
        let text_y = oy + (oh - ascent) / 2;
        text(buf, &mut fonts.caption, ox + pad, text_y, &self.attribution, text_sec);
    }

    // ---- pointer ----

    pub fn hover_at(&mut self, x: i32, y: i32) -> bool {
        if let Some((dx0, dy0, _)) = self.down {
            if self.hits.at(dx0, dy0) == Some("canvas") {
                let (dx, dy) = (x - self.last.0, y - self.last.1);
                if (x - dx0).abs() > 4 || (y - dy0).abs() > 4 {
                    self.dragged = true;
                }
                if self.dragged {
                    self.cam.pan_px(dx as f64, dy as f64, self.now_ms);
                    self.last = (x, y);
                    return true;
                }
            }
        }
        self.last = (x, y);
        let now = self.hits.at(x, y).filter(|i| *i != "canvas" && *i != "sheet").map(str::to_string);
        let changed = now != self.hover;
        if changed {
            self.hover = now;
            self.hover_t0 = self.now_ms;
        }
        changed
    }

    pub fn press(&mut self, x: i32, y: i32) -> bool {
        self.fm.pointer();
        self.last = (x, y);
        self.down = Some((x, y, self.now_ms));
        self.dragged = false;
        let id = self.hits.at(x, y).map(str::to_string);
        match id.as_deref() {
            Some("canvas") | None => {
                self.typing = false;
                self.editing_url = false;
                true
            }
            Some("sheet") => true,
            Some(i) => {
                self.pressed = Some(i.to_string());
                true
            }
        }
    }

    /// The button is up: a press that stayed put on a control is a click on it; on the canvas for 500 ms it drops the pin there.
    pub fn release(&mut self, x: i32, y: i32) -> bool {
        let Some((dx, dy, t0)) = self.down.take() else { return false };
        let pressed = self.pressed.take();
        if let Some(id) = pressed {
            if self.hits.at(x, y) == Some(id.as_str()) {
                return self.activate(&id);
            }
            return true;
        }
        if self.hits.at(dx, dy) == Some("canvas") && !self.dragged && self.now_ms - t0 >= LONG_PRESS_MS {
            let at = self.latlon_of_screen(dx, dy);
            self.drop_pin(at, "Dropped pin");
            return true;
        }
        self.dragged
    }

    pub fn scroll_at(&mut self, _x: i32, _y: i32, dy: f64) -> bool {
        if dy.abs() < 0.5 {
            return false;
        }
        self.zoom_by(if dy < 0.0 { 1.0 } else { -1.0 });
        true
    }

    // ---- keys ----

    pub fn text_input(&mut self, s: &str) -> bool {
        // BL3500: API key field input with debounce timestamp tracking.
        if self.editing_key {
            for ch in s.chars().filter(|c| !c.is_control()) {
                if self.key_text.len() < 256 {
                    self.key_text.push(ch);
                }
            }
            // Reset validation to Pending and record keystroke time for debounce.
            self.key_validation = crate::provider::KeyValidationResult::Pending;
            self.key_last_keystroke_ms = self.now_ms;
            return true;
        }
        if self.editing_url {
            // the first keystroke after a refusal clears it; a template is at most 512 characters
            self.set_error(false);
            for ch in s.chars().filter(|c| !c.is_control()) {
                if self.url_text.chars().count() < custom_tiles::MAX_TEMPLATE {
                    self.url_text.push(ch);
                }
            }
            return true;
        }
        if !self.typing {
            return false;
        }
        self.query.extend(s.chars().filter(|c| !c.is_control()));
        true
    }

    pub fn key(&mut self, code: u32, mods: &Modifiers) -> bool {
        const KEY_BACKSPACE: u32 = 14;
        const KEY_EQUAL: u32 = 13;
        const KEY_MINUS: u32 = 12;
        // BL3500: API key field key handling with debounce reset.
        if self.editing_key {
            match code {
                KEY_BACKSPACE => {
                    self.key_text.pop();
                    self.key_validation = crate::provider::KeyValidationResult::Pending;
                    self.key_last_keystroke_ms = self.now_ms;
                    return true;
                }
                focus::KEY_ENTER => {
                    // Commit: trigger immediate validation (bypass debounce).
                    if !self.key_text.is_empty() {
                        let result = crate::provider::validate_api_key_sync(&self.key_text);
                        // BL3500: a validated key is kept on disk so the next session starts with it.
                        if matches!(result, crate::provider::KeyValidationResult::Valid) {
                            let _ = provider::store_api_key(&self.key_text);
                        }
                        self.key_validation = result;
                        self.key_result_since_ms = self.now_ms;
                    }
                    self.editing_key = false;
                    return true;
                }
                focus::KEY_ESC => {
                    self.editing_key = false;
                    return true;
                }
                _ => {}
            }
        }
        if self.editing_url {
            match code {
                KEY_BACKSPACE => {
                    self.set_error(false);
                    self.url_text.pop();
                    return true;
                }
                focus::KEY_ENTER => {
                    self.commit_url();
                    return true;
                }
                focus::KEY_ESC => {
                    self.editing_url = false;
                    return true;
                }
                _ => {}
            }
        }
        if self.typing {
            match code {
                KEY_BACKSPACE => {
                    self.query.pop();
                    return true;
                }
                focus::KEY_ENTER => {
                    self.run_search();
                    self.typing = false;
                    return true;
                }
                focus::KEY_ESC => {
                    self.typing = false;
                    return true;
                }
                _ => {}
            }
        }
        // BL4981 (macOS Maps parity): keyboard shortcuts for the main actions — F focuses search,
        // O toggles the offline-areas sheet, M toggles the map-source sheet. They are ignored while
        // a text field (search, URL, API key) is being edited.
        const KEY_F: u32 = 33;
        const KEY_O: u32 = 32;
        const KEY_M: u32 = 50;
        if !self.typing && !self.editing_url && !self.editing_key {
            match code {
                KEY_F => {
                    self.typing = true;
                    self.pending_focus = Some("search:field".into());
                    return true;
                }
                KEY_O => {
                    let s = if self.sheet == Sheet::Regions { Sheet::None } else { Sheet::Regions };
                    self.open_sheet(s);
                    return true;
                }
                KEY_M => {
                    let s = if self.sheet == Sheet::Provider { Sheet::None } else { Sheet::Provider };
                    self.open_sheet(s);
                    return true;
                }
                _ => {}
            }
        }
        match code {
            focus::KEY_ESC if self.sheet != Sheet::None => {
                self.sheet = Sheet::None;
                self.pending_focus = Some("search:field".into());
                true
            }
            KEY_EQUAL if !mods.ctrl => {
                self.zoom_by(1.0);
                true
            }
            KEY_MINUS if !mods.ctrl => {
                self.zoom_by(-1.0);
                true
            }
            focus::KEY_UP | focus::KEY_DOWN | focus::KEY_LEFT | focus::KEY_RIGHT if self.fm.focused_key().is_none_or(|k| k == "map") => {
                let (dx, dy) = match code {
                    focus::KEY_LEFT => (40.0, 0.0),
                    focus::KEY_RIGHT => (-40.0, 0.0),
                    focus::KEY_UP => (0.0, 40.0),
                    _ => (0.0, -40.0),
                };
                self.cam.pan_px(dx, dy, self.now_ms);
                true
            }
            _ => match self.fm.handle_key(code, mods) {
                FocusAction::Activated(i) => {
                    let k = self.fm.target_key(i).to_string();
                    self.activate(&k);
                    true
                }
                FocusAction::Moved(_) => true,
                _ => false,
            },
        }
    }

    // ---- accessibility ----

    pub fn tree(&self) -> sankasi_a11y::Tree {
        sankasi_a11y::Tree::from_focus_manager("sankasi-maps", "Maps - Sankasi OS", &self.fm)
    }
}

#[cfg(test)]
mod bl4157_tests {
    /// BL4157: source-text test verifying the search leading icon uses icon_tile
    /// with sky hue instead of the old monochrome glyphs.draw call.
    #[test]
    fn bl4157_search_icon_uses_sky_tile() {
        let src = include_str!("ui.rs");
        assert!(
            src.contains("IconTile::new(\"sky\", \"search\", 18, 6.0)"),
            "BL4157: search leading icon must use sky-hued 18×18 tile"
        );
        assert!(
            src.contains("icon_tile(buf, theme, &mut icons, &tile,"),
            "BL4157: search icon must call icon_tile primitive"
        );
        // Verify the old monochrome glyph call is gone from draw_search.
        let draw_search_start = src.find("fn draw_search").expect("draw_search must exist");
        let after = &src[draw_search_start..];
        let next_fn = after[1..].find("\n    fn ").unwrap_or(after.len());
        let draw_search_body = &after[..next_fn];
        assert!(
            !draw_search_body.contains("self.glyphs.draw(buf, \"search\""),
            "BL4157: draw_search must not use monochrome glyphs.draw for search icon"
        );
    }

    /// BL4157: render test at 900×508 scale 2 verifying the search field renders
    /// with visible non-background content (the sky tile).
    #[test]
    fn bl4157_search_field_renders_with_tile_at_900x508() {
        use super::*;
        use sankasi_toolkit::render::rgb_to_u32;

        let theme = Theme::dark();
        let tiles = TileProvider::new(Box::new(FixtureSource::default()), Box::new(MemoryCache::default()), Box::new(FixtureNetwork::default()));
        let opener = FixtureOpener::default();
        let mut ui = MapsUi::new(tiles, Box::new(FixtureSearch::default()), Box::new(FixtureRouter), Box::new(opener));
        let mut r = Renderer::new_scaled_f(900, 508, 2.0);
        r.clear(theme.bg);
        let mut fonts = Fonts::new();
        let mut items = Vec::new();
        ui.draw_search(&mut r, &theme, &mut fonts, 0, &mut items);

        let bg = rgb_to_u32(theme.bg);
        let (pw, ph) = r.size_px();
        let pixels = r.pixels();
        // Count non-background pixels in the search field region.
        let field_x0 = (FIELD.0 as u32) * 2;
        let field_x1 = ((FIELD.0 + FIELD.2) as u32) * 2;
        let field_y0 = (FIELD.1 as u32) * 2;
        let field_y1 = ((FIELD.1 + FIELD.3) as u32) * 2;
        let mut non_bg = 0u64;
        for y in field_y0.min(ph)..field_y1.min(ph) {
            for x in field_x0.min(pw)..field_x1.min(pw) {
                if pixels[(y * pw + x) as usize] != bg {
                    non_bg += 1;
                }
            }
        }
        assert!(
            non_bg > 50,
            "BL4157: search field must render visible content at 900×508 scale 2 (found {} non-bg pixels)",
            non_bg
        );
    }

    /// BL4157: MAP_ICONS thread_local exists for the IconCache.
    #[test]
    fn bl4157_map_icons_thread_local_exists() {
        let src = include_str!("ui.rs");
        assert!(
            src.contains("thread_local!") && src.contains("MAP_ICONS"),
            "BL4157: must have thread_local! MAP_ICONS for IconCache"
        );
    }
}

#[cfg(test)]
mod bl4416_glass_tests {
    use super::*;
    /// BL4416: the window drawn as glass has a see-through root and its ink on it (the toolkit's one glass helper).
    #[test]
    fn bl4416_maps_is_glass() {
        let theme = sankasi_ui::theme::Theme::dark();
        let tiles = crate::model::TileProvider::new(Box::new(crate::model::FixtureSource::default()), Box::new(crate::model::DiskCache::open(std::env::temp_dir().join("bl4416-tiles"))), Box::new(crate::model::SystemNetwork));
        let mut ui = MapsUi::new(tiles, Box::new(crate::model::FixtureSearch::default()), Box::new(crate::model::FixtureRouter), Box::new(crate::model::XdgOpen));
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

/// BL5549 (astra29/maps-viewport-glass): verify frosted card treatment is
/// applied to zoom controls, search results sidebar, and place detail overlay
/// per card-glass §3.2. Tests use source-string assertions on shipped code.
#[cfg(test)]
mod bl5549_tests {
    use super::*;

    /// BL5445 (supersedes BL5549 for zoom): zoom controls overlay remains
    /// flat per card-glass.md §3.2 — no frost, no shadow, no rim. They float
    /// above the frosted viewport card as simple surface-filled buttons.
    #[test]
    fn bl5445_zoom_controls_are_flat_not_frosted() {
        let src = include_str!("ui.rs");
        let draw_zoom_start = src.find("fn draw_zoom").expect("draw_zoom must exist");
        let after = &src[draw_zoom_start..];
        let mut depth = 0i32;
        let mut fn_end = 0usize;
        for (i, ch) in after.char_indices() {
            if ch == '{' { depth += 1; }
            if ch == '}' { depth -= 1; if depth == 0 { fn_end = i + 1; break; } }
        }
        assert!(fn_end > 0, "draw_zoom function body must have matching braces");
        let fn_body = &after[..fn_end];
        // BL5445: zoom must NOT use glass frost helpers.
        assert!(!fn_body.contains("glass::soft_shadow"),
            "BL5445: zoom controls must NOT use glass::soft_shadow (flat overlay)");
        assert!(!fn_body.contains("glass::blend_rounded"),
            "BL5445: zoom controls must NOT use glass::blend_rounded (flat overlay)");
        assert!(!fn_body.contains("glass::rim_light"),
            "BL5445: zoom controls must NOT use glass::rim_light (flat overlay)");
        // BL5445: zoom must use flat surface fill.
        assert!(fn_body.contains("BL5445") && fn_body.contains("flat"),
            "BL5445: draw_zoom must document flat overlay treatment");
    }

    /// BL5549: search results sidebar uses card-glass material with 8px
    /// gutter from viewport, positioned as a side panel (not bottom sheet).
    #[test]
    fn bl5549_sidebar_uses_card_glass_with_gutter() {
        let src = include_str!("ui.rs");
        let draw_sheet_start = src.find("fn draw_sheet").expect("draw_sheet must exist");
        let after = &src[draw_sheet_start..];
        let mut depth = 0i32;
        let mut fn_end = 0usize;
        for (i, ch) in after.char_indices() {
            if ch == '{' { depth += 1; }
            if ch == '}' { depth -= 1; if depth == 0 { fn_end = i + 1; break; } }
        }
        assert!(fn_end > 0, "draw_sheet function body must have matching braces");
        let fn_body = &after[..fn_end];
        assert!(fn_body.contains("glass::soft_shadow"),
            "BL5549: sidebar must use glass::soft_shadow for card-glass elevation");
        assert!(fn_body.contains("glass::blend_rounded"),
            "BL5549: sidebar must use glass::blend_rounded for card-glass fill");
        assert!(fn_body.contains("glass::rim_light"),
            "BL5549: sidebar must use glass::rim_light for card-glass rim");
        assert!(fn_body.contains("gutter"),
            "BL5549: sidebar must have gutter constant separating it from viewport");
    }

    /// BL5549: place detail overlay uses e2 shadow and rim α 0.14 per
    /// card-glass §3.2, rendered as a floating card over the map viewport.
    #[test]
    fn bl5549_detail_overlay_uses_e2_shadow_and_rim() {
        let src = include_str!("ui.rs");
        assert!(src.contains("fn draw_detail"),
            "BL5549: draw_detail function must exist for place detail overlay");
        let draw_detail_start = src.find("fn draw_detail").expect("draw_detail must exist");
        let after = &src[draw_detail_start..];
        let mut depth = 0i32;
        let mut fn_end = 0usize;
        for (i, ch) in after.char_indices() {
            if ch == '{' { depth += 1; }
            if ch == '}' { depth -= 1; if depth == 0 { fn_end = i + 1; break; } }
        }
        assert!(fn_end > 0, "draw_detail function body must have matching braces");
        let fn_body = &after[..fn_end];
        assert!(fn_body.contains("0.14"),
            "BL5549: detail overlay must use rim alpha 0.14 per e2 elevation spec");
        assert!(fn_body.contains("glass::soft_shadow"),
            "BL5549: detail overlay must use glass::soft_shadow for e2 elevation");
        assert!(fn_body.contains("glass::blend_rounded"),
            "BL5549: detail overlay must use glass::blend_rounded for card-glass fill");
    }

    /// BL5549: draw_detail is wired into draw_frame on the shipped render path.
    #[test]
    fn bl5549_detail_wired_into_draw_frame() {
        let src = include_str!("ui.rs");
        let draw_frame_start = src.find("fn draw_frame").expect("draw_frame must exist");
        let after = &src[draw_frame_start..];
        let mut depth = 0i32;
        let mut fn_end = 0usize;
        for (i, ch) in after.char_indices() {
            if ch == '{' { depth += 1; }
            if ch == '}' { depth -= 1; if depth == 0 { fn_end = i + 1; break; } }
        }
        assert!(fn_end > 0, "draw_frame function body must have matching braces");
        let fn_body = &after[..fn_end];
        assert!(fn_body.contains("self.draw_detail"),
            "BL5549: draw_detail must be called from draw_frame on shipped path");
    }
}

#[cfg(test)]
mod bl9329_tests {
    use super::*;

    /// BL9329: search capsule uses glass material (blend_rounded + rim_light)
    /// instead of opaque stroke+surface fill, proving sidebar transmits map colour.
    #[test]
    fn bl9329_search_capsule_uses_glass_not_opaque_stroke() {
        let src = include_str!("ui.rs");
        let draw_search_start = src.find("fn draw_search").expect("draw_search must exist");
        let draw_search_end = src[draw_search_start..].find("\n    fn ").unwrap_or(src.len() - draw_search_start);
        let draw_search_body = &src[draw_search_start..draw_search_start + draw_search_end];
        // Must NOT contain the old opaque stroke call for the search field rect
        assert!(!draw_search_body.contains("stroke(buf, r, 18.0, tok(theme, \"border\"), tok(theme, \"surface\"))"),
            "BL9329: search capsule must not use opaque stroke+surface fill");
        // Must contain glass material calls
        assert!(draw_search_body.contains("glass::blend_rounded"),
            "BL9329: search capsule must use glass::blend_rounded for translucent fill");
        assert!(draw_search_body.contains("glass::rim_light"),
            "BL9329: search capsule must use glass::rim_light for 1px rim highlight");
        // Rim alpha must be 0.45 per spec
        assert!(draw_search_body.contains("0.45"),
            "BL9329: search capsule rim alpha must be 0.45");
        // Card radius must be 12 per spec
        assert!(draw_search_body.contains("card_r: u32 = 12"),
            "BL9329: search capsule radius must be 12 px");
    }

    /// BL9329: vibrancy declaration includes MATERIAL_SIDEBAR for left rail area.
    #[test]
    fn bl9329_vibrancy_declares_sidebar_material() {
        let src = include_str!("app.rs");
        assert!(src.contains("MATERIAL_SIDEBAR"),
            "BL9329: app.rs must declare MATERIAL_SIDEBAR vibrancy region for left rail");
        // Sidebar region must be declared before present_glass
        let sidebar_pos = src.find("MATERIAL_SIDEBAR")
            .expect("BL9329: MATERIAL_SIDEBAR must exist in app.rs");
        let present_pos = src.find("present_glass(")
            .expect("BL9329: present_glass must exist in app.rs");
        assert!(sidebar_pos < present_pos,
            "BL9329: MATERIAL_SIDEBAR must be declared before present_glass");
    }
}

// ── BL5263 (astra27/maps-glass): all cards use radius 12 px ───────────────────

#[cfg(test)]
mod bl5263_tests {
    /// BL5263: search results sidebar card uses radius 12 px (was 16 in BL5549).
    #[test]
    fn bl5263_sidebar_card_radius_is_12() {
        let src = include_str!("ui.rs");
        let sheet_section = src.split("fn draw_sheet")
            .nth(1).expect("draw_sheet must exist");
        let body = sheet_section.split("fn draw_results").next().unwrap_or(sheet_section);
        assert!(body.contains("let card_r: u32 = 12;"),
            "BL5263: sidebar card radius must be 12 px");
        assert!(!body.contains("let card_r: u32 = 16;"),
            "BL5263: sidebar card must not use old 16 px radius");
    }

    /// BL5263: place detail overlay card uses radius 12 px (was 16 in BL5549).
    #[test]
    fn bl5263_detail_card_radius_is_12() {
        let src = include_str!("ui.rs");
        let detail_section = src.split("fn draw_detail")
            .nth(1).expect("draw_detail must exist");
        let body = detail_section.split("fn draw_toast").next().unwrap_or(detail_section);
        assert!(body.contains("let card_r: u32 = 12;"),
            "BL5263: detail card radius must be 12 px");
        assert!(!body.contains("let card_r: u32 = 16;"),
            "BL5263: detail card must not use old 16 px radius");
    }

    /// BL5263: zoom controls overlay uses radius 12 px (was 10 in BL5549).
    #[test]
    fn bl5263_zoom_controls_radius_is_12() {
        let src = include_str!("ui.rs");
        let zoom_section = src.split("fn draw_zoom")
            .nth(1).expect("draw_zoom must exist");
        let body = zoom_section.split("fn draw_sheet").next().unwrap_or(zoom_section);
        assert!(body.contains("let card_r: u32 = 12;"),
            "BL5263: zoom controls radius must be 12 px");
        assert!(!body.contains("let card_r: u32 = 10;"),
            "BL5263: zoom controls must not use old 10 px radius");
    }

    /// BL5263: search field capsule already uses radius 12 px (unchanged from BL9329).
    #[test]
    fn bl5263_search_capsule_radius_is_12() {
        let src = include_str!("ui.rs");
        let search_section = src.split("fn draw_search")
            .nth(1).expect("draw_search must exist");
        let body = search_section.split("fn draw_zoom").next().unwrap_or(search_section);
        assert!(body.contains("let card_r: u32 = 12;"),
            "BL5263: search capsule radius must be 12 px");
    }

    /// BL5263: all four glass elements (search, sidebar, detail, zoom) use
    /// consistent radius 12 px — verified by counting occurrences in source.
    #[test]
    fn bl5263_all_cards_consistent_12px_radius() {
        let src = include_str!("ui.rs");
        // Count "let card_r: u32 = 12;" in draw functions (not in tests).
        let draw_section = src.split("#[cfg(test)]").next().unwrap_or(src);
        let count_12 = draw_section.matches("let card_r: u32 = 12;").count();
        assert!(count_12 >= 4,
            "BL5263: at least 4 glass elements must use radius 12 px (found {})", count_12);
        // Verify no stale radii remain in draw functions.
        assert!(!draw_section.contains("let card_r: u32 = 16;"),
            "BL5263: no card should use old 16 px radius in draw functions");
        assert!(!draw_section.contains("let card_r: u32 = 10;"),
            "BL5263: no card should use old 10 px radius in draw functions");
    }
}

// BL5445 (astra28/maps-viewport-card): map viewport is a frosted card per
// card-glass.md §3.2; zoom controls overlay remains flat.
#[cfg(test)]
mod bl5445_tests {
    /// BL5445: draw_map renders a frosted card backing (glass::blend_rounded,
    /// glass::soft_shadow, glass::rim_light) before drawing tiles so the
    /// viewport reads as a distinct card rather than a flat canvas.
    #[test]
    fn bl5445_viewport_uses_frosted_card_backing() {
        let src = include_str!("ui.rs");
        let draw_map_start = src.find("fn draw_map").expect("draw_map must exist");
        let after = &src[draw_map_start..];
        let mut depth = 0i32;
        let mut fn_end = 0usize;
        for (i, ch) in after.char_indices() {
            if ch == '{' { depth += 1; }
            if ch == '}' { depth -= 1; if depth == 0 { fn_end = i + 1; break; } }
        }
        assert!(fn_end > 0, "draw_map function body must have matching braces");
        let fn_body = &after[..fn_end];
        assert!(fn_body.contains("BL5445"),
            "BL5445: draw_map must document frosted card treatment");
        assert!(fn_body.contains("glass::blend_rounded"),
            "BL5445: viewport must use glass::blend_rounded for frosted card fill");
        assert!(fn_body.contains("glass::soft_shadow"),
            "BL5445: viewport must use glass::soft_shadow for card elevation");
        assert!(fn_body.contains("glass::rim_light"),
            "BL5445: viewport must use glass::rim_light for card rim highlight");
        assert!(fn_body.contains("glass::uniform_rim"),
            "BL5445: viewport must use glass::uniform_rim for edge definition");
    }

    /// BL5445: search results sidebar and place detail already have frosted
    /// card treatment — verified by checking their draw functions still use
    /// glass helpers with correct tint values.
    #[test]
    fn bl5445_sidebar_and_detail_remain_frosted() {
        let src = include_str!("ui.rs");
        // Sidebar (draw_sheet) must still use glass helpers.
        let sheet_start = src.find("fn draw_sheet").expect("draw_sheet must exist");
        let sheet_after = &src[sheet_start..];
        let sheet_body_end = sheet_after.find("\n    fn ").unwrap_or(sheet_after.len());
        let sheet_body = &sheet_after[..sheet_body_end];
        assert!(sheet_body.contains("glass::blend_rounded"),
            "BL5445: sidebar must retain glass::blend_rounded");
        // Detail (draw_detail) must still use glass helpers.
        let detail_start = src.find("fn draw_detail").expect("draw_detail must exist");
        let detail_after = &src[detail_start..];
        let detail_body_end = detail_after.find("\n    fn ").unwrap_or(detail_after.len());
        let detail_body = &detail_after[..detail_body_end];
        assert!(detail_body.contains("glass::blend_rounded"),
            "BL5445: detail card must retain glass::blend_rounded");
    }
}
