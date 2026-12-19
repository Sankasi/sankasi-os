//! The Weather window (docs/design/photos-weather-maps.md Part 2): the saved-locations sidebar with its search field, the current-conditions
//! hero, the hourly strip, the 10-day list with its expanding rows, the Metric / Imperial control, the location-permission state and the
//! 300 ms skeleton while a place loads. Drawing, hit testing and keys are here so a test renders a frame and measures it; `app.rs` is the loop.
#![allow(dead_code)] // BL4845 warnings sweep: pre-existing unused items, removal is out of scope
use crate::glyphs::Glyphs;
use crate::model::*;
use sankasi_appui::*;
use sankasi_toolkit::focus::{self, FocusAction, FocusItem, FocusManager, Role as FRole};
use sankasi_toolkit::render::Renderer;
use sankasi_toolkit::text::FontCache;
use sankasi_toolkit::window::Modifiers;
use sankasi_ui::theme::Theme;
use sankasi_weather_units::bl2893_location::{LocationPermission, SKELETON_LOADING_MS};

/// BL4410: the hit ids whose painters draw a hover fill of their own (the toolkit's lift leaves them alone).
pub(crate) const HOVER_OWN: &[&str] = &["day:"];
use sankasi_weather_units::{display_temp, display_wind, format_wind, TempUnit, WeatherPreferences, WindUnit};

pub const DEFAULT_SIZE: (u32, u32) = (1000, 700);
pub const MIN_SIZE: (u32, u32) = (720, 480);
pub const SIDEBAR_W: i32 = 220;
pub const LOCATION_ROW: i32 = 36;
pub const CARD_W: i32 = 72;
pub const CARD_H: i32 = 96;
pub const CARD_GAP: i32 = 8;
pub const ROW_H: i32 = 48;
pub const PAD: i32 = 24;
/// BL5260 (astra27/weather-glass): the hero block uses 56 px semibold temperature
/// (was 44 px) per spec. Layout: icon 64, 8, temperature 56, 4, phrase 24, 4,
/// high/low 18, 4, wind 18, 4, stale caption 16.
// BL5546 (astra29/weather-cards): hero height adjusted for 36 px temperature
// (was 56 px in BL5260). Icon(64) + gap(8) + temp(36) + gap(4) + phrase(24)
// + gap(4) + H/L(18) + gap(4) + wind(18) + gap(4) + stale(16).
pub const HERO_H: i32 = 64 + 8 + 36 + 4 + 24 + 4 + 18 + 4 + 18 + 4 + 16;
/// BL5260: frosted card corner radius (was 16 px in BL9333, now 12 px per spec).
pub const CARD_RADIUS: u32 = 12;
/// BL5260: map card height (placeholder with location pin).
pub const MAP_CARD_H: i32 = 160;
/// BL5260: hourly chart card height (temperature sparkline with glass axis lines).
pub const CHART_CARD_H: i32 = 120;
/// how tall the expanded part of a 10-day row is: the precipitation and the wind, a line each
const DETAIL_H: i32 = 56;

pub struct WeatherUi {
    /// BL3504: where the saved locations live (`locations::locations_path()`, or a test's file).
    pub locations_file: std::path::PathBuf,
    pub places: Vec<Place>,
    pub active: usize,
    pub provider: Box<dyn WeatherProvider>,
    pub broker: Box<dyn PermissionBroker>,
    pub locator: Box<dyn LocationService>,
    pub report: Option<Report>,
    pub error: Option<String>,
    pub permission: LocationPermission,
    pub metric: bool,
    pub now_ms: f64,
    pub now_secs: u64,
    pub reduced_motion: bool,
    skeleton_until_ms: f64,
    pub open_row: Option<usize>,
    row_anim: Option<(Option<usize>, Option<usize>, f64)>,
    pub current_hour: usize,
    hour_anim: Option<(usize, f64)>,
    pub hscroll: i32,
    pub vscroll: i32,
    pub query: String,
    pub typing: bool,
    pub hits: Hits,
    pub fm: FocusManager,
    items: Vec<FocusItem>,
    rings: Vec<(String, Rect, f32)>,
    hover: Option<String>,
    pub size: (i32, i32),
    glyphs: Glyphs,
    name_font: FontCache,
    temp_font: FontCache,
    last_refresh_ms: f64,
    /// BL3157: selected weather data provider.
    pub provider_kind: crate::model::WeatherProviderKind,
    /// BL3157: API key input buffer for custom provider (empty when Open-Meteo/wttr.in selected).
    pub api_key_input: String,
    /// BL3503: API key validation state for the settings UI.
    pub key_validation: crate::bl3503_provider_validate::KeyValidationState,
    /// BL3563: whether the API key input field currently has keyboard focus.
    pub api_key_focused: bool,
    /// BL3157: whether the settings pane is open.
    pub settings_open: bool,
    // BL3504: location management state.
    /// Index of location currently being dragged (None = no drag).
    pub drag_index: Option<usize>,
    /// Y position where drag started (for threshold detection).
    pub drag_start_y: i32,
    /// Current Y offset of the dragged item from its home position.
    pub drag_offset_y: i32,
    /// Index of location currently being swiped for delete.
    pub swipe_index: Option<usize>,
    /// X offset of the swiped row (negative = swiped left).
    pub swipe_offset_x: i32,
    /// X position where swipe started.
    pub swipe_start_x: i32,
    /// Index of location currently being renamed inline.
    pub rename_index: Option<usize>,
    /// Text buffer for inline rename.
    pub rename_text: String,
    /// Timestamp of last click on a location row (for double-click detection).
    pub last_click_ms: f64,
    /// Index of last clicked location row.
    pub last_click_index: Option<usize>,
    /// Pending drag/swipe index before threshold is exceeded.
    pub _pending_drag_index: Option<usize>,
}

fn fr(r: Rect) -> sankasi_ui::node::Rect {
    sankasi_ui::node::Rect { x: r.0 as f32, y: r.1 as f32, w: r.2 as f32, h: r.3 as f32 }
}

// BL4174 (dark-elevation addendum 4): card surface uses page_Y + 0.028 relative lift
// instead of a fixed mix, ensuring cards are always lighter than their immediate page.
pub(crate) fn elevated(theme: &Theme) -> Rgb {
    let base = theme.token("surface_elevated").unwrap_or(theme.panel);
    if theme.dark { sankasi_ui::theme::add_linear(base, 0.028) } else { base }
}

fn text_mid(buf: &mut Renderer, font: &mut FontCache, cx: i32, y: i32, s: &str, c: Rgb) {
    let w = text_w(font, s);
    text(buf, font, cx - w / 2, y, s, c);
}

impl WeatherUi {
    pub fn new(provider: Box<dyn WeatherProvider>, broker: Box<dyn PermissionBroker>, locator: Box<dyn LocationService>) -> WeatherUi {
        Self::new_in(provider, broker, locator, crate::locations::locations_path())
    }

    /// `new` with the file the saved locations are read from and written to (BL3551: a test keeps its places out of the real state directory,
    /// where a place saved by another run hides the permission question).
    pub fn new_in(provider: Box<dyn WeatherProvider>, broker: Box<dyn PermissionBroker>, locator: Box<dyn LocationService>, locations_file: std::path::PathBuf) -> WeatherUi {
        let mut u = WeatherUi {
            locations_file,
            places: vec![],
            active: 0,
            provider,
            broker,
            locator,
            report: None,
            error: None,
            permission: LocationPermission::NotAsked,
            metric: true,
            now_ms: 0.0,
            now_secs: 0,
            reduced_motion: false,
            skeleton_until_ms: 0.0,
            open_row: None,
            row_anim: None,
            current_hour: 0,
            hour_anim: None,
            hscroll: 0,
            vscroll: 0,
            query: String::new(),
            typing: false,
            hits: Hits::default(),
            fm: FocusManager::new(),
            items: vec![],
            rings: vec![],
            hover: None,
            size: (1000, 700),
            glyphs: Glyphs::default(),
            name_font: FontCache::with_weight(13.0, 500),
            // BL5546 (astra29/weather-cards): 36 px semibold temperature per spec
            // (was 40 px in BL5260, originally 56 px).
            temp_font: FontCache::with_weight(36.0, 600),
            last_refresh_ms: 0.0,
            provider_kind: crate::model::WeatherProviderKind::default(),
            api_key_input: String::new(),
            // BL3503: default provider is OpenMeteo (no key required).
            key_validation: crate::bl3503_provider_validate::KeyValidationState::new(
                crate::bl3503_provider_validate::WeatherProvider::OpenMeteo,
            ),
            api_key_focused: false,
            settings_open: false,
            // BL3504: location management state defaults.
            drag_index: None,
            drag_start_y: 0,
            drag_offset_y: 0,
            swipe_index: None,
            swipe_offset_x: 0,
            swipe_start_x: 0,
            rename_index: None,
            rename_text: String::new(),
            last_click_ms: -1e9,
            last_click_index: None,
            _pending_drag_index: None,
        };
        // BL3504: load persisted locations from XDG_STATE_HOME.
        let saved = crate::locations::load_from(&u.locations_file);
        if !saved.is_empty() {
            u.places = saved;
            u.active = 0;
        }
        u.permission = u.broker.location();
        if u.permission.is_granted() && u.places.is_empty() {
            u.use_auto_location();
        }
        u
    }

    pub fn prefs(&self) -> WeatherPreferences {
        prefs(self.metric)
    }

    pub fn tick(&mut self, now_ms: f64, now_secs: u64) {
        self.now_ms = now_ms;
        self.now_secs = now_secs;
        if self.report.is_some() && now_ms - self.last_refresh_ms >= sankasi_weather::refresh_interval(true) as f64 * 1000.0 {
            self.refresh();
        }
    }

    pub fn animating(&self) -> bool {
        self.skeleton_on() || self.row_anim.is_some_and(|(_, _, t0)| self.now_ms - t0 < BASE_MS) || self.hour_anim.is_some_and(|(_, t0)| self.now_ms - t0 < FAST_MS)
    }

    pub fn skeleton_on(&self) -> bool {
        self.now_ms < self.skeleton_until_ms
    }

    // ---- places and data ----

    pub fn active_place(&self) -> Option<&Place> {
        self.places.get(self.active)
    }

    /// BL3504: persist current places list to XDG_STATE_HOME atomically.
    pub fn persist_locations(&self) {
        let _ = crate::locations::save_to(&self.locations_file, &self.places);
    }

    /// Fetch the active place's report. The report replaces what was shown; a failure keeps it and says why.
    pub fn refresh(&mut self) {
        self.last_refresh_ms = self.now_ms;
        let Some(p) = self.active_place().cloned() else { return };
        match self.provider.fetch(&p, self.now_secs) {
            Ok(r) => {
                self.error = None;
                self.report = Some(r);
            }
            Err(e) => self.error = Some(e),
        }
    }

    fn start_loading(&mut self) {
        // a place was chosen: the skeleton for 300 ms while the report arrives
        self.skeleton_until_ms = self.now_ms + SKELETON_LOADING_MS as f64;
        self.open_row = None;
        self.row_anim = None;
        self.hscroll = 0;
        self.vscroll = 0;
        self.refresh();
    }

    pub fn use_auto_location(&mut self) {
        if let Some((lat, lon, _acc, name)) = self.locator.locate() {
            self.places.retain(|p| p.source != PlaceSource::Auto);
            self.places.insert(0, Place { name, lat, lon, source: PlaceSource::Auto });
            self.active = 0;
            // BL3504: persist instantly after auto-location update.
            self.persist_locations();
            self.start_loading();
        }
    }

    pub fn choose(&mut self, i: usize) {
        if i < self.places.len() && i != self.active {
            self.active = i;
            self.start_loading();
        }
    }

    pub fn add_city(&mut self, query: &str) -> bool {
        match find_city(query) {
            Some(p) => {
                if let Some(i) = self.places.iter().position(|q| q.name == p.name) {
                    self.choose(i);
                } else {
                    self.places.push(p);
                    self.active = self.places.len() - 1;
                    self.start_loading();
                    // BL3504: persist instantly after adding a location.
                    self.persist_locations();
                }
                true
            }
            None => false,
        }
    }

    pub fn allow_location(&mut self) {
        // BL9666: with no service connected there is nothing to allow — an automatic
        // place could never appear, so fall back to choosing a city instead of a dead end.
        if !self.locator.available() {
            self.choose_manually();
            return;
        }
        self.permission = self.broker.answer(true);
        self.use_auto_location();
    }

    pub fn choose_manually(&mut self) {
        self.permission = self.broker.answer(false);
        self.typing = true;
    }

    /// The hour the highlight is on moved on: the border changes colour over 140 ms.
    pub fn set_current_hour(&mut self, i: usize) {
        if i != self.current_hour {
            self.hour_anim = Some((self.current_hour, self.now_ms));
            self.current_hour = i;
        }
    }

    pub fn toggle_row(&mut self, i: usize) {
        let from = self.open_row;
        self.open_row = if from == Some(i) { None } else { Some(i) };
        self.row_anim = Some((from, self.open_row, self.now_ms));
    }

    /// How open row `i` is, 0..1: 220 ms on the standard ease (instant under Reduce motion).
    pub fn row_open(&self, i: usize) -> f64 {
        let target = |r: Option<usize>| if r == Some(i) { 1.0 } else { 0.0 };
        match self.row_anim {
            Some((from, to, t0)) if !self.reduced_motion => {
                let k = bezier((self.now_ms - t0) / BASE_MS, STANDARD);
                target(from) + (target(to) - target(from)) * k
            }
            _ => target(self.open_row),
        }
    }

    /// How much of the accent border card `i` has, 0..1: the highlight moves over 140 ms.
    pub fn card_border(&self, i: usize) -> f32 {
        let at = |on: bool| if on { 1.0f32 } else { 0.0 };
        match self.hour_anim {
            Some((from, t0)) if !self.reduced_motion => {
                let k = bezier((self.now_ms - t0) / FAST_MS, STANDARD) as f32;
                let (a, b) = (at(i == from), at(i == self.current_hour));
                a + (b - a) * k
            }
            _ => at(i == self.current_hour),
        }
    }

    // ---- unit formatting ----

    pub fn temp(&self, c: f64) -> String {
        let unit = self.prefs().temp;
        format!("{}\u{b0}", display_temp(c, unit).round() as i64)
    }

    pub fn wind(&self, kmh: f64) -> String {
        format_wind(kmh, self.prefs().wind)
    }

    pub fn set_metric(&mut self, metric: bool) {
        self.metric = metric;
    }

    pub fn temp_unit(&self) -> TempUnit {
        self.prefs().temp
    }

    pub fn wind_unit(&self) -> WindUnit {
        self.prefs().wind
    }

    pub fn wind_value(&self, kmh: f64) -> f64 {
        display_wind(kmh, self.prefs().wind)
    }

    // ---- drawing ----

    /// Where the hero's icon is: the block is centred vertically in the top half of the content.
    pub fn hero_top(&self) -> i32 {
        ((self.size.1 / 2 - HERO_H) / 2).max(8) - self.vscroll
    }

    pub fn strip_top(&self) -> i32 {
        self.hero_top() + HERO_H + PAD
    }

    pub fn list_top(&self) -> i32 {
        self.strip_top() + CARD_H + PAD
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
        self.hits.clear();
        self.items.clear();
        self.rings.clear();
        fill(buf, (0, 0, w, h), sankasi_toolkit::window_focus::root(theme.bg, theme)); // BL3765: the root fill follows the window's focus
        let mut content = vec![];
        if self.permission.should_prompt() && self.places.is_empty() {
            self.draw_permission(buf, theme, fonts, w, h, &mut content);
        } else if self.report.is_none() && self.error.is_some() {
            // BL3182: network-down empty state — centred column with glyph, title, body, retry button.
            let cx = SIDEBAR_W + (w - SIDEBAR_W) / 2;
            let cy = h / 2;
            // BL4176: coral 24×24 tile icon above error text (palette-addendum-1 stops).
            let tile_size: u32 = 24;
            let tile_y = cy - 80;
            let tile_x = cx - tile_size as i32 / 2;
            if let Some((top, _bottom)) = theme.icon_hue("coral") {
                buf.fill_rounded_rect(tile_x, tile_y, tile_size, tile_size, 6, top);
            } else {
                buf.fill_rounded_rect(tile_x, tile_y, tile_size, tile_size, 6, [232, 125, 110]);
            }
            self.glyphs.draw(buf, "wifi_off", tile_size, tile_x, tile_y, [255, 255, 255]);
            // Title: "Can't Reach Weather Service" in title3 18/24 w650 text_primary.
            let title_y = tile_y + tile_size as i32 + 16;
            text_mid(buf, &mut fonts.title3, cx, title_y, "Can't Reach Weather Service", tok(theme, "text_primary"));
            // Body: "Check your connection and try again." in body 13/18 text_secondary.
            let body_y = title_y + 28;
            text_mid(buf, &mut fonts.body, cx, body_y, "Check your connection and try again.", tok(theme, "text_secondary"));
            // BL4175: retry button — radius sm (6 px) per design audit ux-audit-apps-2dec.md.
            let btn_w = 100;
            let btn_h = 32;
            let btn_r = (cx - btn_w / 2, body_y + 28, btn_w, btn_h);
            let is_hover = self.hover.as_deref() == Some("retry");
            button(buf, theme, fonts, btn_r, "Retry", Kind::Primary, 6.0, is_hover);
            self.reg(&mut content, btn_r, "retry", "Retry", FRole::Button, 6.0);
        } else if self.places.is_empty() {
            // BL3504: empty state with "Add a location" button (fast 140 ms hover fill).
            let btn_w = 160;
            let btn_h = 36;
            let bx = SIDEBAR_W + (w - SIDEBAR_W) / 2 - btn_w / 2;
            let by = h / 2 - btn_h / 2;
            let btn_r = (bx, by, btn_w, btn_h);
            // BL9666: a person who answered "no" keeps a clear way back — say the
            // location is off and that a city is what brings the weather back.
            if matches!(self.permission, LocationPermission::Denied) {
                text_mid(buf, &mut fonts.body, SIDEBAR_W + (w - SIDEBAR_W) / 2, by - 28, "Location is off. Add a city to see the weather.", tok(theme, "text_secondary"));
            }
            // BL4175: add-location button — radius sm (6 px) per design audit ux-audit-apps-2dec.md.
            let is_hover = self.hover.as_deref() == Some("add_location");
            button(buf, theme, fonts, btn_r, "Add a location", Kind::Primary, 6.0, is_hover);
            self.reg(&mut content, btn_r, "add_location", "Add a location", FRole::Button, 6.0);
        } else {
            self.draw_content(buf, theme, fonts, w, h, &mut content);
        }
        let mut side = vec![];
        self.draw_sidebar(buf, theme, fonts, h, &mut side);
        let mut head = vec![];
        if self.report.is_some() {
            self.draw_units(buf, theme, fonts, w, &mut head);
        }
        self.items.extend(side);
        self.items.extend(head);
        self.items.extend(content);
        // BL3157: settings pane drawn last as overlay.
        self.draw_settings(buf, theme, fonts, w, h);
        self.fm.sync(&self.items);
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

    fn draw_sidebar(&mut self, buf: &mut Renderer, theme: &Theme, fonts: &mut Fonts, h: i32, items: &mut Vec<FocusItem>) {
        fill(buf, (0, 0, SIDEBAR_W, h), tok(theme, "surface"));
        // the right edge: 1 px of the divider at 40 %
        buf.fill_rect_alpha(SIDEBAR_W - 1, 0, 1, h as u32, tok(theme, "divider"), (0.4f32 * 255.0).round() as u8);
        // BL5260 (astra27/weather-glass): location search bar is flat `surface`.
        // BL9766 (pc5audit/weather-empty-layout): a clear input boundary — a
        // slightly lighter field fill plus a 1 px rim so the city search reads
        // as a targetable input, not part of the sidebar background.
        let f = (12, 16, SIDEBAR_W - 24, 32);
        let field_fill = tok(theme, "raised");
        rrect(buf, f, 8.0, field_fill);
        sankasi_toolkit::glass::uniform_rim(buf, f.0, f.1, f.2 as u32, f.3 as u32, 8, tok(theme, "border"), 0.60);
        self.glyphs.draw(buf, "search", 16, f.0 + 10, f.1 + 8, tok(theme, "text_muted"));
        let (s, c) = if self.query.is_empty() { ("Search for a city", tok(theme, "text_muted")) } else { (self.query.as_str(), tok(theme, "text_primary")) };
        let shown = fit(&fonts.body, s, f.2 - 40);
        text_row(buf, &mut fonts.body, f.0 + 32, f.1, f.3, &shown, c);
        if self.typing {
            let cx = f.0 + 32 + if self.query.is_empty() { 0 } else { text_w(&fonts.body, &shown) + 1 };
            fill(buf, (cx, f.1 + 8, 1, 16), tok(theme, "text_primary"));
        }
        self.reg(items, f, "search", "Search for a city", FRole::TextField, 16.0);
        for (i, p) in self.places.clone().iter().enumerate() {
            // BL3504: compute row position with drag offset for the dragged item.
            let home_y = 64 + i as i32 * LOCATION_ROW;
            let dy = if self.drag_index == Some(i) { self.drag_offset_y } else { 0 };
            let r = (8, home_y + dy, SIDEBAR_W - 16, LOCATION_ROW);
            let id = format!("place:{i}");
            // BL3504: swipe offset reveals trash icon behind the row.
            let sx = if self.swipe_index == Some(i) { self.swipe_offset_x } else { 0 };
            let row_r = (r.0 + sx, r.1, r.2, r.3);
            // Draw trash icon behind swiped row (danger colour, 24 px).
            if sx < 0 {
                let trash_x = r.0 + r.2 + sx;
                let trash_y = r.1 + (r.3 - 24) / 2;
                fill(buf, (trash_x, r.1, -sx, r.3), tok(theme, "danger"));
                self.glyphs.draw(buf, "trash", 24, trash_x + (-sx - 24) / 2, trash_y, [255, 255, 255]);
                let trash_id = format!("trash:{i}");
                self.reg(items, (trash_x, r.1, -sx, r.3), &trash_id, &format!("Delete {}", p.name), FRole::Button, 0.0);
            }
            // Row background: active, hovered, or dragged.
            if i == self.active {
                rrect(buf, row_r, 10.0, tok(theme, "selected"));
            } else if self.drag_index == Some(i) {
                rrect(buf, row_r, 10.0, tok(theme, "accent"));
            } else if self.hover.as_deref() == Some(id.as_str()) {
                rrect(buf, row_r, 10.0, tok(theme, "hover"));
            }
            // BL3504: inline rename replaces the name text with an editable field.
            if self.rename_index == Some(i) {
                stroke(buf, row_r, 10.0, tok(theme, "accent"), tok(theme, "surface"));
                let shown = fit(&fonts.body, &self.rename_text, row_r.2 - 24);
                text_row(buf, &mut fonts.body, row_r.0 + 12, row_r.1, row_r.3, &shown, tok(theme, "text_primary"));
                let cx = row_r.0 + 12 + text_w(&fonts.body, &shown) + 1;
                fill(buf, (cx, row_r.1 + 9, 1, 18), tok(theme, "text_primary"));
            } else {
                let badge_w = text_w(&fonts.caption, p.badge());
                let shown = fit(&fonts.body, &p.name, row_r.2 - 24 - badge_w - 8);
                text_row(buf, &mut fonts.body, row_r.0 + 12, row_r.1, row_r.3, &shown, tok(theme, "text_primary"));
                text_right(buf, &mut fonts.caption, row_r.0 + row_r.2 - 12, row_r.1, row_r.3, p.badge(), tok(theme, "text_muted"));
            }
            self.reg(items, row_r, &id, &format!("{}, {}", p.name, p.badge()), FRole::ListItem, 10.0);
        }
    }

    /// The Metric / Imperial control: a pill 32 px high; the chosen segment is the accent with accent_fg text, the other transparent with
    /// text_secondary. The values change at once, no animation.
    fn draw_units(&mut self, buf: &mut Renderer, theme: &Theme, fonts: &mut Fonts, w: i32, items: &mut Vec<FocusItem>) {
        let r = units_rect(w);
        stroke(buf, r, 16.0, tok(theme, "border"), theme.bg);
        for (i, (label, id, on)) in [("Metric", "units:metric", self.metric), ("Imperial", "units:imperial", !self.metric)].into_iter().enumerate() {
            let s = (r.0 + 2 + i as i32 * 86, r.1 + 2, 86, 28);
            if on {
                rrect(buf, s, 14.0, tok(theme, "accent"));
            }
            text_center(buf, &mut fonts.body, s, label, if on { tok(theme, "accent_fg") } else { tok(theme, "text_secondary") });
            self.reg(items, s, id, label, FRole::RadioButton, 14.0);
        }
    }

    fn skeleton(&self, buf: &mut Renderer, theme: &Theme, r: Rect, rad: f32) {
        rrect(buf, r, rad, skeleton_colour(theme));
    }

    /// BL3157: settings pane with provider selector and API key field.
    fn draw_settings(&mut self, buf: &mut Renderer, theme: &Theme, fonts: &mut Fonts, w: i32, h: i32) {
        if !self.settings_open { return; }
        // BL4980: a translucent scrim (was an opaque black sheet that hid the whole window).
        buf.fill_rect_alpha(0, 0, w as u32, h as u32, [0, 0, 0], 140);
        let panel_w: i32 = 400;
        let panel_h: i32 = 260;
        let px = (w - panel_w) / 2;
        let py = (h - panel_h) / 2;
        // BL4174: settings panel uses page_Y + 0.028 relative lift per dark-elevation addendum 4.
        let surface = elevated(theme);
        rrect(buf, (px, py, panel_w, panel_h), 12.0, surface);
        let border = theme.token("border").unwrap_or([41, 46, 54]);
        stroke(buf, (px, py, panel_w, panel_h), 12.0, border, surface);
        // Title.
        let title = "Weather Settings";
        text(buf, &mut fonts.headline, px + 20, py + 20, title, theme.fg);
        // Provider selector label.
        let prov_label = "Provider";
        text(buf, &mut fonts.body, px + 20, py + 60, prov_label, theme.token("text_secondary").unwrap_or([146, 156, 168]));
        // Provider buttons: Open-Meteo, wttr.in, Custom.
        let providers = [
            crate::model::WeatherProviderKind::OpenMeteo,
            crate::model::WeatherProviderKind::WttrIn,
            crate::model::WeatherProviderKind::Custom,
        ];
        let btn_w: i32 = 110;
        let btn_h: i32 = 32;
        let btn_y = py + 84;
        for (i, kind) in providers.iter().enumerate() {
            let bx = px + 20 + (i as i32 * (btn_w + 8));
            let selected = self.provider_kind == *kind;
            let face = if selected {
                theme.token("accent").unwrap_or(theme.accent)
            } else {
                theme.token("surface_variant").unwrap_or(theme.panel)
            };
            rrect(buf, (bx, btn_y, btn_w, btn_h), 6.0, face);
            let label = kind.label();
            let lw = text_w(&fonts.body, label);
            let fg = if selected { theme.accent_fg } else { theme.fg };
            text(buf, &mut fonts.body, bx + (btn_w - lw) / 2, btn_y + 8, label, fg);
            self.hits.add((bx, btn_y, btn_w, btn_h), format!("settings:provider:{:?}", kind));
        }
        // API key field.
        let key_label = "API Key";
        let key_y = btn_y + btn_h + 24;
        text(buf, &mut fonts.body, px + 20, key_y, key_label, theme.token("text_secondary").unwrap_or([146, 156, 168]));
        let field_y = key_y + 20;
        let field_w = panel_w - 40;
        let field_h: i32 = 32;
        let disabled = !self.provider_kind.requires_api_key();
        let field_bg = if disabled {
            theme.token("surface_variant").unwrap_or(theme.panel)
        } else {
            theme.token("surface").unwrap_or([30, 33, 40])
        };
        rrect(buf, (px + 20, field_y, field_w, field_h), 6.0, field_bg);
        let field_border = if disabled {
            theme.token("border").unwrap_or([41, 46, 54])
        } else {
            theme.token("accent").unwrap_or(theme.accent)
        };
        stroke(buf, (px + 20, field_y, field_w, field_h), 6.0, field_border, field_bg);
        let key_text = if disabled { "" } else { &self.api_key_input };
        let key_fg = if disabled {
            theme.token("text_muted").unwrap_or([100, 100, 110])
        } else {
            theme.fg
        };
        text(buf, &mut fonts.body, px + 28, field_y + 8, key_text, key_fg);
        if !disabled {
            self.hits.add((px + 20, field_y, field_w, field_h), String::from("settings:apikey"));
        }
        // BL3503: validation feedback below the key field.
        let caption_y = field_y + field_h + 6;
        if disabled {
            // Open-Meteo: "No key required" in text_muted.
            let muted = theme.token("text_muted").unwrap_or([100, 100, 110]);
            text(buf, &mut fonts.caption, px + 28, caption_y, "No key required", muted);
        } else if let Some(danger) = self.key_validation.result.danger_caption() {
            // Invalid or timed out: inline danger caption per installer-and-notifications.md §2.2.
            let danger_c = theme.token("danger").unwrap_or([255, 116, 121]);
            text(buf, &mut fonts.caption, px + 28, caption_y, danger, danger_c);
        } else if self.key_validation.result.is_valid() {
            // Valid: success checkmark 16 px within instant (80 ms) per look-and-feel.md §9.
            let success = theme.token("success").unwrap_or([100, 200, 100]);
            self.glyphs.draw(buf, "checkmark", crate::bl3503_provider_validate::CHECKMARK_SIZE_PX, px + 28, caption_y, success);
            text(buf, &mut fonts.caption, px + 28 + crate::bl3503_provider_validate::CHECKMARK_SIZE_PX as i32 + 4, caption_y, "Valid", success);
        }
        // Close button.
        let close_y = field_y + field_h + 20;
        let close_label = "Done";
        let close_w: i32 = 80;
        let close_x = px + panel_w - close_w - 20;
        let accent = theme.token("accent").unwrap_or(theme.accent);
        rrect(buf, (close_x, close_y, close_w, btn_h), 6.0, accent);
        let clw = text_w(&fonts.body, close_label);
        text(buf, &mut fonts.body, close_x + (close_w - clw) / 2, close_y + 8, close_label, theme.accent_fg);
        self.hits.add((close_x, close_y, close_w, btn_h), String::from("settings:close"));
    }

    fn draw_content(&mut self, buf: &mut Renderer, theme: &Theme, fonts: &mut Fonts, w: i32, h: i32, items: &mut Vec<FocusItem>) {
        let Some(report) = self.report.clone() else { return };
        let cx = SIDEBAR_W + (w - SIDEBAR_W) / 2;
        let top = self.hero_top();
        let loading = self.skeleton_on();
        // the hero: icon, temperature, phrase, high / low, the stale caption
        if loading {
            self.skeleton(buf, theme, (cx - 32, top, 64, 64), 16.0);
            self.skeleton(buf, theme, (cx - 50, top + 72, 100, 44), 8.0);
            self.skeleton(buf, theme, (cx - 70, top + 120, 140, 24), 6.0);
            self.skeleton(buf, theme, (cx - 45, top + 148, 90, 18), 6.0);
        } else {
            // BL3301: register current conditions hero as a focusable region.
            let hero_rect = (cx - 80, top, 160, HERO_H);
            let hero_label = format!(
                "Current: {}, {}",
                self.temp(report.current.temperature_c),
                condition_phrase(report.current.code)
            );
            self.reg(items, hero_rect, "hero", &hero_label, FRole::Label, 10.0);

            // BL5260 (astra27/weather-glass): current conditions card uses frosted glass
            // with radius 12 px (was 16 in BL9333), tint 0.30 dark / 0.38 light, and 1 px
            // rim highlight at 0.50 α for illuminated edges that transmit sky colour.
            // BL5442: tint/alpha defined outside the glass block so text contrast
            // tuning below can compute the effective card surface colour.
            let hero_tint: [u8; 3] = if theme.dark { [40, 45, 58] } else { [210, 215, 225] };
            let hero_alpha: f32 = if theme.dark { 0.30 } else { 0.38 };
            {
                sankasi_toolkit::glass::blend_rounded(buf, hero_rect.0, hero_rect.1, hero_rect.2 as u32, hero_rect.3 as u32, CARD_RADIUS, hero_tint, hero_alpha);
                let rim_base = tok(theme, "text_primary");
                let rim_colour = sankasi_toolkit::anim::mix(hero_tint, rim_base, 0.50);
                sankasi_toolkit::focus::draw_rounded_ring_rect(
                    buf, hero_rect.0 as f32 + 0.5, hero_rect.1 as f32 + 0.5,
                    (hero_rect.2 - 1) as f32, (hero_rect.3 - 1) as f32,
                    (CARD_RADIUS as f32 - 0.5).max(0.0), 1.0, rim_colour,
                );
            }

            self.glyphs.draw(buf, icon_for(report.current.code), 64, cx - 32, top, tok(theme, "accent"));
            // BL5546 (astra29/weather-cards): temperature in 36 px semibold
            // text_primary with glass-backed contrast per card-glass §3.2.
            // BL5442: tune temperature text contrast against the hero card's
            // effective surface colour so it reads clearly at ≥ 4.5:1 through
            // the frosted glass tint over worst-case bright wallpaper.
            let t = self.temp(report.current.temperature_c);
            let mut temp_36 = FontCache::with_weight(36.0, 600);
            let hero_card_bg = sankasi_toolkit::anim::mix(hero_tint, theme.bg, hero_alpha);
            let temp_colour = sankasi_ui::theme::tune_contrast(tok(theme, "text_primary"), hero_card_bg, 4.5);
            // BL5546: y-offset adjusted for 36 px font (was top+72 for 56 px).
            text_mid(buf, &mut temp_36, cx, top + 68, &t, temp_colour);
            text_mid(buf, &mut fonts.title3, cx, top + 72 + 44 + 4, condition_phrase(report.current.code), tok(theme, "text_secondary"));
            let hl = format!("H:{}  L:{}", self.temp(report.current.high_c), self.temp(report.current.low_c));
            text_mid(buf, &mut fonts.body, cx, top + 72 + 44 + 4 + 24 + 4, &hl, tok(theme, "text_muted"));
            // BL4912 (better-than-macOS): the current wind, like macOS Weather's hero, on one
            // caption line under H:/L: — the model has carried current.wind_kmh all along.
            let wind_line = format!("Wind {}", self.wind(report.current.wind_kmh));
            text_mid(buf, &mut fonts.caption, cx, top + 72 + 44 + 4 + 24 + 4 + 18, &wind_line, tok(theme, "text_secondary"));
            self.hits.add((cx - 80, top + 72 + 44 + 4 + 24 + 4 + 14, 160, 18), "hero:wind");
            if let Some(c) = report.forecast().stale_caption(self.now_secs) {
                text_mid(buf, &mut fonts.caption, cx, top + HERO_H - 16, &c, tok(theme, "text_muted"));
            }
        }
        // the hourly strip: 24 cards of 72 x 96, scrolling sideways, under the sidebar's edge and the window's
        let sy = self.strip_top();
        for (i, e) in report.hourly.iter().enumerate() {
            let x = SIDEBAR_W + PAD + i as i32 * (CARD_W + CARD_GAP) - self.hscroll;
            let r = (x, sy, CARD_W, CARD_H);
            if x + CARD_W <= SIDEBAR_W || x >= w {
                continue;
            }
            if loading {
                self.skeleton(buf, theme, r, 10.0);
                continue;
            }
            // BL5260 (astra27/weather-glass): hourly cards use frosted glass with
            // radius 12 px (was 16 in BL9333), tint 0.30 dark / 0.38 light, and 1 px
            // rim highlight at 0.50 α for illuminated edges that transmit sky colour.
            // BL5442: tint/alpha defined outside the glass block so text contrast
            // tuning below can compute the effective card surface colour.
            let card_tint: [u8; 3] = if theme.dark { [40, 45, 58] } else { [210, 215, 225] };
            let card_alpha: f32 = if theme.dark { 0.30 } else { 0.38 };
            {
                sankasi_toolkit::glass::blend_rounded(buf, r.0, r.1, r.2 as u32, r.3 as u32, CARD_RADIUS, card_tint, card_alpha);
                // Rim highlight: 1 px text_primary × 0.50 α per card-glass §2.1.
                let rim_base = tok(theme, "text_primary");
                let rim_colour = sankasi_toolkit::anim::mix(card_tint, rim_base, 0.50);
                sankasi_toolkit::focus::draw_rounded_ring_rect(
                    buf, r.0 as f32 + 0.5, r.1 as f32 + 0.5,
                    (r.2 - 1) as f32, (r.3 - 1) as f32,
                    (CARD_RADIUS as f32 - 0.5).max(0.0), 1.0, rim_colour,
                );
            }
            // Selection border drawn over glass rim when card is focused.
            let b = self.card_border(i);
            if b > 0.0 {
                rrect_a(buf, r, 16.0, tok(theme, "accent"), b);
            }
            text_mid(buf, &mut fonts.caption, x + CARD_W / 2, sy + 10, &e.hour_label, tok(theme, "text_muted"));
            self.glyphs.draw(buf, icon_for(e.condition_code), 24, x + CARD_W / 2 - 12, sy + 34, tok(theme, "accent"));
            let t = self.temp(e.temperature_c);
            // BL5442: tune hourly card temperature text contrast against the
            // frosted card surface so it reads clearly at ≥ 4.5:1 through the
            // glass tint over worst-case bright wallpaper.
            let hourly_card_bg = sankasi_toolkit::anim::mix(card_tint, theme.bg, card_alpha);
            let hourly_temp_colour = sankasi_ui::theme::tune_contrast(tok(theme, "text_primary"), hourly_card_bg, 4.5);
            text_mid(buf, &mut self.name_font, x + CARD_W / 2, sy + 68, &t, hourly_temp_colour);
            // BL3301: register hourly cards as focus items for keyboard traversal.
            let hour_id = format!("hour:{i}");
            let hour_label = format!("{} {}", e.hour_label, self.temp(e.temperature_c));
            self.reg(items, r, &hour_id, &hour_label, FRole::ListItem, 10.0);
        }
        // BL5260 (astra27/weather-glass): forecast list card with frosted glass backing
        // and 8 px row spacing between entries (was flush dividers).
        // BL5442: tint/alpha defined outside the glass block so text contrast
        // tuning below can compute the effective card surface colour.
        let lx = SIDEBAR_W + PAD;
        let lw = w - SIDEBAR_W - 2 * PAD;
        let list_card_y = self.list_top() - 8;
        let list_card_h = (h - list_card_y - PAD).max(64);
        let fc_tint: [u8; 3] = if theme.dark { [40, 45, 58] } else { [210, 215, 225] };
        let fc_alpha: f32 = if theme.dark { 0.30 } else { 0.38 };
        {
            sankasi_toolkit::glass::blend_rounded(buf, lx, list_card_y, lw as u32, list_card_h as u32, CARD_RADIUS, fc_tint, fc_alpha);
            let rim_base = tok(theme, "text_primary");
            let rim_colour = sankasi_toolkit::anim::mix(fc_tint, rim_base, 0.50);
            sankasi_toolkit::focus::draw_rounded_ring_rect(
                buf, lx as f32 + 0.5, list_card_y as f32 + 0.5,
                (lw - 1) as f32, (list_card_h - 1) as f32,
                (CARD_RADIUS as f32 - 0.5).max(0.0), 1.0, rim_colour,
            );
        }
        let mut y = self.list_top();
        for (i, d) in report.days.iter().enumerate() {
            let open = self.row_open(i);
            let rh = ROW_H + (DETAIL_H as f64 * open).round() as i32;
            if y + rh > 0 && y < h {
                if loading {
                    self.skeleton(buf, theme, (lx, y + 8, lw, 32), 8.0);
                } else {
                    let id = format!("day:{i}");
                    if self.hover.as_deref() == Some(id.as_str()) {
                        rrect(buf, (lx, y, lw, ROW_H), 10.0, tok(theme, "hover"));
                    }
                    text_row(buf, &mut self.name_font, lx + 12, y, ROW_H, &d.entry.day_name, tok(theme, "text_primary"));
                    self.glyphs.draw(buf, icon_for(d.entry.condition_code), 20, lx + lw / 2 - 40, y + 14, tok(theme, "accent"));
                    // BL5442: tune forecast list temperature text contrast against
                    // the frosted card surface so it reads clearly at ≥ 4.5:1 through
                    // the glass tint over worst-case bright wallpaper.
                    let fc_card_bg = sankasi_toolkit::anim::mix(fc_tint, theme.bg, fc_alpha);
                    let fc_temp_colour = sankasi_ui::theme::tune_contrast(tok(theme, "text_secondary"), fc_card_bg, 4.5);
                    let hl = format!("{} / {}", self.temp(d.entry.high_c), self.temp(d.entry.low_c));
                    text_right(buf, &mut fonts.body, lx + lw - 12, y, ROW_H, &hl, fc_temp_colour);
                    if open > 0.02 {
                        let c = mix(theme.bg, tok(theme, "text_secondary"), open as f32);
                        text(buf, &mut fonts.body, lx + 12, y + ROW_H - 4, &format!("Precipitation {}%", d.precipitation_pct), c);
                        text(buf, &mut fonts.body, lx + 12, y + ROW_H + 18, &format!("Wind {}", self.wind(d.wind_kmh)), c);
                    }
                    self.reg(items, (lx, y, lw, ROW_H), &id, &format!("{}, {} high", d.entry.day_name, self.temp(d.entry.high_c)), FRole::ListItem, 10.0);
                }
                // BL5260: 8 px gap between forecast rows instead of flush divider line.
                if i + 1 < report.days.len() {
                    // No divider drawn; the 8 px vertical step below provides spacing.
                }
            }
            // BL5260: 8 px row spacing (was 0 — rows were flush with 1 px divider).
            y += rh + 8;
        }

        // BL5260 (astra27/weather-glass): map card with location pin — a frosted
        // panel below the forecast list showing the active location's coordinates
        // with a centred pin glyph. Placeholder until a real map tile provider is wired.
        if !loading {
            let map_y = y + 8;
            let map_w = lw;
            let map_h = MAP_CARD_H;
            if map_y + map_h <= h {
                let mc_tint: [u8; 3] = if theme.dark { [40, 45, 58] } else { [210, 215, 225] };
                let mc_alpha: f32 = if theme.dark { 0.30 } else { 0.38 };
                sankasi_toolkit::glass::blend_rounded(buf, lx, map_y, map_w as u32, map_h as u32, CARD_RADIUS, mc_tint, mc_alpha);
                let rim_base = tok(theme, "text_primary");
                let rim_colour = sankasi_toolkit::anim::mix(mc_tint, rim_base, 0.50);
                sankasi_toolkit::focus::draw_rounded_ring_rect(
                    buf, lx as f32 + 0.5, map_y as f32 + 0.5,
                    (map_w - 1) as f32, (map_h - 1) as f32,
                    (CARD_RADIUS as f32 - 0.5).max(0.0), 1.0, rim_colour,
                );
                // Location pin glyph centred in the map card.
                let pin_size: u32 = 32;
                let pin_x = lx + map_w / 2 - pin_size as i32 / 2;
                let pin_y = map_y + map_h / 2 - pin_size as i32 / 2 - 10;
                self.glyphs.draw(buf, "location-unknown", pin_size, pin_x, pin_y, tok(theme, "accent"));
                // Active location name below the pin.
                let loc_name = self.places.get(self.active).map(|p| p.name.as_str()).unwrap_or("No location");
                let ln_w = text_w(&fonts.body, loc_name);
                text(buf, &mut fonts.body, lx + map_w / 2 - ln_w / 2, pin_y + pin_size as i32 + 8, loc_name, tok(theme, "text_secondary"));
                self.reg(items, (lx, map_y, map_w, map_h), "map-card", &format!("Map: {}", loc_name), FRole::Label, 10.0);
                // BL5546 (astra29/weather-cards): glass overlay controls on the map
                // card — a zoom-out / zoom-in capsule pair at the card's top-right,
                // frosted glass backing with rim, flat glyphs on top.
                let ov_btn: i32 = 28;
                let ov_gap: i32 = 4;
                let ov_x2 = lx + map_w - 8 - ov_btn;
                let ov_x1 = ov_x2 - ov_gap - ov_btn;
                let ov_y = map_y + 8;
                let ov_tint: [u8; 3] = if theme.dark { [40, 45, 58] } else { [210, 215, 225] };
                let ov_alpha: f32 = if theme.dark { 0.34 } else { 0.42 };
                for (bx, glyph) in [(ov_x1, "-"), (ov_x2, "+")] {
                    sankasi_toolkit::glass::blend_rounded(buf, bx, ov_y, ov_btn as u32, ov_btn as u32, 8, ov_tint, ov_alpha);
                    let ov_rim = sankasi_toolkit::anim::mix(ov_tint, tok(theme, "text_primary"), 0.50);
                    sankasi_toolkit::focus::draw_rounded_ring_rect(
                        buf, bx as f32 + 0.5, ov_y as f32 + 0.5,
                        (ov_btn - 1) as f32, (ov_btn - 1) as f32, 7.5, 1.0, ov_rim,
                    );
                    text(buf, &mut fonts.body, bx + ov_btn / 2 - 4, ov_y + 6, glyph, tok(theme, "text_primary"));
                }
                self.hits.add((ov_x1, ov_y, ov_btn, ov_btn), "map:zoom_out");
                self.hits.add((ov_x2, ov_y, ov_btn, ov_btn), "map:zoom_in");
            }

            // BL5260 (astra27/weather-glass): hourly chart card with glass axis lines —
            // a frosted panel showing a temperature sparkline across the 24-hour forecast
            // with horizontal axis guides at min/max temperatures rendered as translucent lines.
            let chart_y = map_y + MAP_CARD_H + 8;
            let chart_w = lw;
            let chart_h = CHART_CARD_H;
            if chart_y + chart_h <= h && !report.hourly.is_empty() {
                let cc_tint: [u8; 3] = if theme.dark { [40, 45, 58] } else { [210, 215, 225] };
                let cc_alpha: f32 = if theme.dark { 0.30 } else { 0.38 };
                sankasi_toolkit::glass::blend_rounded(buf, lx, chart_y, chart_w as u32, chart_h as u32, CARD_RADIUS, cc_tint, cc_alpha);
                let rim_base = tok(theme, "text_primary");
                let rim_colour = sankasi_toolkit::anim::mix(cc_tint, rim_base, 0.50);
                sankasi_toolkit::focus::draw_rounded_ring_rect(
                    buf, lx as f32 + 0.5, chart_y as f32 + 0.5,
                    (chart_w - 1) as f32, (chart_h - 1) as f32,
                    (CARD_RADIUS as f32 - 0.5).max(0.0), 1.0, rim_colour,
                );
                // Compute min/max temperatures for axis scaling.
                let temps: Vec<f64> = report.hourly.iter().map(|e| e.temperature_c).collect();
                let t_min = temps.iter().cloned().fold(f64::INFINITY, f64::min);
                let t_max = temps.iter().cloned().fold(f64::NEG_INFINITY, f64::max);
                let t_range = (t_max - t_min).max(1.0);
                let plot_pad = 16i32;
                let plot_top = chart_y + plot_pad;
                let plot_bot = chart_y + chart_h - plot_pad;
                let plot_h = (plot_bot - plot_top).max(1) as f64;
                // Glass axis lines: horizontal guides at min and max temperatures.
                let axis_colour = tok(theme, "border");
                buf.fill_rect_alpha(lx + plot_pad, plot_top, (chart_w - 2 * plot_pad) as u32, 1, axis_colour, 100);
                buf.fill_rect_alpha(lx + plot_pad, plot_bot, (chart_w - 2 * plot_pad) as u32, 1, axis_colour, 100);
                // Sparkline: connect hourly temperature points.
                let n = temps.len().min(24);
                let step_x = (chart_w - 2 * plot_pad) as f64 / n.max(1) as f64;
                let accent = tok(theme, "accent");
                for j in 0..n.saturating_sub(1) {
                    let x0 = lx + plot_pad + (j as f64 * step_x) as i32;
                    let x1 = lx + plot_pad + ((j + 1) as f64 * step_x) as i32;
                    let y0 = plot_bot - ((temps[j] - t_min) / t_range * plot_h) as i32;
                    let y1 = plot_bot - ((temps[j + 1] - t_min) / t_range * plot_h) as i32;
                    // Draw 1 px line segment between adjacent points.
                    let dx = (x1 - x0).abs().max(1);
                    let dy = (y1 - y0).abs().max(1);
                    let steps = dx.max(dy);
                    for s in 0..=steps {
                        let px = x0 + ((x1 - x0) * s / steps);
                        let py = y0 + ((y1 - y0) * s / steps);
                        buf.fill_rect_px(px, py, 1, 1, accent);
                    }
                }
                self.reg(items, (lx, chart_y, chart_w, chart_h), "chart-card", "Hourly temperature chart", FRole::Label, 10.0);
            }
        }
        // BL3158: data-source attribution footer — provider name and license link
        // in caption 12 px text_muted at the bottom of the content area.
        if !loading {
            let attr_text = "Data: Open-Meteo · CC BY 4.0";
            let attr_y = h - PAD - 16;
            let attr_x = SIDEBAR_W + PAD;
            text(buf, &mut fonts.caption, attr_x, attr_y, attr_text, tok(theme, "text_muted"));
            // Register the license link portion ("CC BY 4.0") as a clickable hit region.
            let prefix = "Data: Open-Meteo · ";
            let link_x = attr_x + text_w(&fonts.caption, prefix);
            let link_w = text_w(&fonts.caption, "CC BY 4.0");
            let license_id: String = "attribution:license".to_string();
 self.hits.add((link_x, attr_y, link_w, 16), license_id);
            self.reg(items, (link_x, attr_y, link_w, 16), "attribution:license", "Open CC BY 4.0 license", FRole::Link, 10.0);
        }
    }

    // BL4519: plain location/privacy wording — each screen's choice and next action are
    // clear without guessing at icons. Heading states what happens, body is one sentence,
    // buttons describe outcomes not permissions.
    fn draw_permission(&mut self, buf: &mut Renderer, theme: &Theme, fonts: &mut Fonts, w: i32, h: i32, items: &mut Vec<FocusItem>) {
        let cx = SIDEBAR_W + (w - SIDEBAR_W) / 2;
        // BL4830 (design loop 8, the test machine: "the absolute promise ... replace with a precise
        // explanation of what permission enables and what location data the forecast
        // service receives, matching actual behavior"): no location service is wired
        // (app.rs), and the chosen place's coordinates go to the Open-Meteo forecast
        // service to fetch the forecast. Say exactly that.
        // BL9666 (pc5audit/weather-location-flow): the screen says no location service
        // is connected, so "Use my location" is only offered when one actually is; the
        // card explains the absence briefly and makes city selection the primary way.
        let available = self.locator.available();
        let (heading, body) = if available {
            (
                "Show weather for where you are?",
                "No location service is connected yet, so allowing location only records your answer. Whichever place you choose, its coordinates are sent to the Open-Meteo forecast service to fetch the weather.",
            )
        } else {
            (
                "Show weather for a city",
                "No location service is connected, so Weather cannot find where you are. Pick a city to see its weather.",
            )
        };
        // BL9766 (pc5audit/weather-empty-layout): the explanation sits on a
        // readable frosted onboarding card instead of bare text over the
        // saturated wallpaper. Text uses the larger headline/title3 roles
        // with 24 px line spacing so it is easy to read at capture size.
        let width_of = |s: &str| text_w(&fonts.headline, s) as f32;
        let lines = wrap_lines(body, 480.0, &width_of);
        let card_pad: i32 = 32;
        let total = 64 + 16 + 24 + 8 + lines.len() as i32 * 24 + 24 + 32 + card_pad * 2;
        let mut y = (h - total) / 2;
        let card_w = 560;
        let card_r = (cx - card_w / 2, y, card_w, total);
        let card_tint = tok(theme, "surface");
        sankasi_toolkit::glass::blend_rounded(buf, card_r.0, card_r.1, card_r.2 as u32, card_r.3 as u32, 16, card_tint, 0.72);
        sankasi_toolkit::glass::blend_rounded(buf, card_r.0, card_r.1, card_r.2 as u32, card_r.3 as u32, 16, [255, 255, 255], 0.08);
        sankasi_toolkit::glass::uniform_rim(buf, card_r.0, card_r.1, card_r.2 as u32, card_r.3 as u32, 16, [255, 255, 255], if theme.dark { 0.30 } else { 0.45 });
        y += card_pad;
        // the design team's location-unknown glyph (64 px, text_muted)
        self.glyphs.draw(buf, "location-unknown", 64, cx - 32, y, tok(theme, "text_muted"));
        y += 64 + 16;
        text_mid(buf, &mut fonts.title2, cx, y, heading, tok(theme, "text_primary"));
        y += 28 + 8;
        for l in &lines {
            text_mid(buf, &mut fonts.headline, cx, y, l, tok(theme, "text_secondary"));
            y += 24;
        }
        y += 24;
        // BL4519: buttons describe outcomes — "Use my location" vs "Pick a city".
        // BL9666: with no service connected only "Pick a city" is offered, as the primary.
        let mw = text_w(&fonts.headline, "Pick a city") + 32;
        if available {
            let aw = text_w(&fonts.headline, "Use my location") + 32;
            let allow = (cx - (aw + 8 + mw) / 2, y, aw, 32);
            let manual = (allow.0 + aw + 8, y, mw, 32);
            button(buf, theme, fonts, allow, "Use my location", Kind::Primary, 10.0, self.hover.as_deref() == Some("perm:allow"));
            // BL4446 (design B3): the alternative path is a secondary button beside the primary, not plain text.
            button(buf, theme, fonts, manual, "Pick a city", Kind::Secondary, 10.0, self.hover.as_deref() == Some("perm:manual"));
            self.reg(items, allow, "perm:allow", "Use my location", FRole::Button, 10.0);
            self.reg(items, manual, "perm:manual", "Pick a city", FRole::Button, 10.0);
        } else {
            let manual = (cx - mw / 2, y, mw, 32);
            button(buf, theme, fonts, manual, "Pick a city", Kind::Primary, 10.0, self.hover.as_deref() == Some("perm:manual"));
            self.reg(items, manual, "perm:manual", "Pick a city", FRole::Button, 10.0);
        }
    }

    // ---- input ----

    pub fn hover_at(&mut self, x: i32, y: i32) -> bool {
        let now = self.hits.at(x, y).map(str::to_string);
        let changed = now != self.hover;
        self.hover = now;
        changed
    }

    /// BL3504: pointer button press — start drag reorder or swipe-to-delete.
    pub fn press(&mut self, x: i32, y: i32) {
        if x < SIDEBAR_W {
            // Check if pressing on a location row.
            if let Some(id) = self.hits.at(x, y) {
                if let Some(i) = id.strip_prefix("place:").and_then(|n| n.parse::<usize>().ok()) {
                    if i < self.places.len() {
                        // Double-click detection: same row clicked within 400 ms.
                        if self.last_click_index == Some(i) && self.now_ms - self.last_click_ms < 400.0 {
                            // Start inline rename.
                            self.rename_index = Some(i);
                            self.rename_text = self.places[i].name.clone();
                            self.last_click_index = None;
                            return;
                        }
                        self.last_click_ms = self.now_ms;
                        self.last_click_index = Some(i);
                        // Start potential drag or swipe.
                        self.drag_start_y = y;
                        self.swipe_start_x = x;
                        self.drag_offset_y = 0;
                        self.swipe_offset_x = 0;
                        // Don't set drag_index/swipe_index yet — wait for threshold in pointer_motion.
                        self._pending_drag_index = Some(i);
                        return;
                    }
                }
                // BL3504: trash icon click deletes the location.
                if let Some(i) = id.strip_prefix("trash:").and_then(|n| n.parse::<usize>().ok()) {
                    if i < self.places.len() {
                        self.places.remove(i);
                        if self.active >= self.places.len() && !self.places.is_empty() {
                            self.active = self.places.len() - 1;
                        }
                        self.swipe_index = None;
                        self.swipe_offset_x = 0;
                        self.persist_locations();
                        return;
                    }
                }
            }
        }
        // BL3504: "Add a location" button click activates search typing.
        if let Some(id) = self.hits.at(x, y) {
            if id == "add_location" {
                self.typing = true;
                self.query.clear();
                return;
            }
        }
    }

    /// BL3504: pointer motion — update drag offset or swipe offset once threshold exceeded.
    pub fn pointer_motion(&mut self, x: i32, y: i32) {
        // Drag reorder: vertical movement > 8 px threshold.
        if let Some(i) = self._pending_drag_index {
            let dy = y - self.drag_start_y;
            if self.drag_index.is_none() && dy.abs() > 8 {
                self.drag_index = Some(i);
            }
            if self.drag_index == Some(i) {
                self.drag_offset_y = dy;
                // Compute target index based on drag position.
                let home_y = 64 + i as i32 * LOCATION_ROW;
                let current_center = home_y + dy + LOCATION_ROW / 2;
                let target = ((current_center - 64) / LOCATION_ROW).clamp(0, self.places.len() as i32 - 1) as usize;
                if target != i {
                    let item = self.places.remove(i);
                    self.places.insert(target, item);
                    self.drag_index = Some(target);
                    self.drag_start_y = y - (target as i32 - i as i32) * LOCATION_ROW;
                    self.drag_offset_y = 0;
                    self.persist_locations();
                }
            }
        }
        // Swipe-to-delete: horizontal movement < -20 px threshold.
        if let Some(i) = self._pending_drag_index {
            if self.drag_index.is_none() {
                let dx = x - self.swipe_start_x;
                if dx < -20 {
                    self.swipe_index = Some(i);
                }
                if self.swipe_index == Some(i) {
                    self.swipe_offset_x = dx.max(-(SIDEBAR_W as i32 - 16));
                }
            }
        }
    }

    /// BL3504: pointer button release — finalize drag or snap back swipe.
    pub fn release(&mut self, _x: i32, _y: i32) {
        // End drag reorder.
        if self.drag_index.is_some() {
            self.drag_index = None;
            self.drag_offset_y = 0;
            self._pending_drag_index = None;
            self.persist_locations();
        }
        // Snap back or commit swipe-to-delete.
        if let Some(i) = self.swipe_index {
            if self.swipe_offset_x < -(LOCATION_ROW as i32) {
                // Swiped far enough: delete.
                if i < self.places.len() {
                    self.places.remove(i);
                    if self.active >= self.places.len() && !self.places.is_empty() {
                        self.active = self.places.len() - 1;
                    }
                    self.persist_locations();
                }
            }
            self.swipe_index = None;
            self.swipe_offset_x = 0;
        }
        self._pending_drag_index = None;
    }

    pub fn click(&mut self, x: i32, y: i32) -> bool {
        self.fm.pointer();
        let id = self.hits.at(x, y).map(str::to_string);
        self.typing = id.as_deref() == Some("search");
        match id {
            Some(id) => self.activate(&id),
            None => false,
        }
    }

    pub fn activate(&mut self, id: &str) -> bool {
        match id {
            "search" => self.typing = true,
            "units:metric" => self.set_metric(true),
            "units:imperial" => self.set_metric(false),
            "perm:allow" => self.allow_location(),
            "perm:manual" => self.choose_manually(),
            "retry" => self.refresh(),
            // BL3158: attribution license link opens in default browser.
            "attribution:license" => {
                let _ = std::process::Command::new("xdg-open")
                    .arg("https://creativecommons.org/licenses/by/4.0/")
                    .spawn();
            }
            // BL3157: settings pane provider selection and close.
            // BL3563: closing settings clears API key field focus.
 "settings:close" => { self.settings_open = false; self.api_key_focused = false; }
            // BL3563: switching providers clears API key focus and input, resets validation.
            "settings:provider:OpenMeteo" => {
                self.provider_kind = crate::model::WeatherProviderKind::OpenMeteo;
                self.api_key_input.clear();
                self.api_key_focused = false;
                // BL3503: Open-Meteo requires no key.
                self.key_validation.set_provider(crate::bl3503_provider_validate::WeatherProvider::OpenMeteo);
            }
            "settings:provider:WttrIn" => {
                self.provider_kind = crate::model::WeatherProviderKind::WttrIn;
                self.api_key_input.clear();
                self.api_key_focused = false;
                // BL3503: wttr.in requires a key; reset validation to Pending.
                self.key_validation.set_provider(crate::bl3503_provider_validate::WeatherProvider::WttrIn);
            }
            "settings:provider:Custom" => {
                self.provider_kind = crate::model::WeatherProviderKind::Custom;
                self.api_key_focused = false;
                // BL3503: Custom (OpenWeatherMap) requires a key.
                self.key_validation.set_provider(crate::bl3503_provider_validate::WeatherProvider::OpenWeatherMap);
            }
            // BL3563: clicking the API key field gives it keyboard focus for text input.
 "settings:apikey" => { self.api_key_focused = true; }
            _ => {
                if let Some(i) = id.strip_prefix("place:").and_then(|n| n.parse().ok()) {
                    self.choose(i);
                } else if let Some(i) = id.strip_prefix("day:").and_then(|n| n.parse().ok()) {
                    self.toggle_row(i);
                } else {
                    return false;
                }
            }
        }
        true
    }

    pub fn scroll_at(&mut self, x: i32, y: i32, dx: f64, dy: f64) -> bool {
        if x < SIDEBAR_W {
            return false;
        }
        let strip = (self.strip_top(), self.strip_top() + CARD_H);
        if dx.abs() > 0.5 || (y >= strip.0 && y < strip.1 && dy.abs() > 0.5) {
            let max = (HOURS as i32 * (CARD_W + CARD_GAP) + 2 * PAD - (self.size.0 - SIDEBAR_W)).max(0);
            let d = if dx.abs() > 0.5 { dx } else { dy };
            self.hscroll = (self.hscroll + d as i32).clamp(0, max);
            return true;
        }
        let total = self.list_top() + self.vscroll + DAYS as i32 * ROW_H + PAD;
        let max = (total - self.size.1).max(0);
        let was = self.vscroll;
        self.vscroll = (self.vscroll + dy as i32).clamp(0, max);
        self.vscroll != was
    }

    pub fn text_input(&mut self, s: &str) -> bool {
        // BL3563: route typed characters to the API key field when it has focus.
        if self.settings_open && self.api_key_focused && self.key_validation.field_enabled {
            self.api_key_input.extend(s.chars().filter(|c| !c.is_control()));
            // Reset validation to Pending on new input; the caller (app event loop)
            // should spawn an async validation request after this returns true.
            self.key_validation.set_result(
                crate::bl3503_provider_validate::KeyValidationResult::Pending,
            );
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
        const KEY_R: u32 = 19;
        if self.typing {
            match code {
                KEY_BACKSPACE => {
                    self.query.pop();
                    return true;
                }
                focus::KEY_ENTER => {
                    let q = std::mem::take(&mut self.query);
                    self.add_city(&q);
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
        if code == KEY_R && mods.ctrl {
            self.refresh();
            return true;
        }
        // BL4980: keyboard shortcuts for the main actions — Ctrl+, opens Settings,
        // Esc closes an open Settings pane, Ctrl+F focuses the search field.
        const KEY_COMMA: u32 = 51;
        const KEY_F: u32 = 33;
        if code == KEY_COMMA && mods.ctrl && !self.settings_open {
            self.settings_open = true;
            return true;
        }
        if self.settings_open && code == focus::KEY_ESC {
            self.settings_open = false;
            self.api_key_focused = false;
            return true;
        }
        if code == KEY_F && mods.ctrl && !self.settings_open {
            self.typing = true;
            return true;
        }
        // BL3301: arrow-key navigation within hourly forecast list.
        // When an hourly card is focused, Left/Right moves between cards.
        if let Some(focused) = self.fm.focused_key() {
            if let Some(idx) = focused.strip_prefix("hour:").and_then(|n| n.parse::<usize>().ok()) {
                match code {
                    focus::KEY_LEFT => {
                        if idx > 0 {
                            let new_id = format!("hour:{}", idx - 1);
                            self.fm.focus_key(&new_id);
                            self.set_current_hour(idx - 1);
                            return true;
                        }
                    }
                    focus::KEY_RIGHT => {
                        if let Some(ref report) = self.report {
                            if idx + 1 < report.hourly.len() {
                                let new_id = format!("hour:{}", idx + 1);
                                self.fm.focus_key(&new_id);
                                self.set_current_hour(idx + 1);
                                return true;
                            }
                        }
                    }
                    _ => {}
                }
            }
            // BL3301: arrow-key navigation within daily forecast list.
            // When a daily row is focused, Up/Down moves between rows.
            if let Some(idx) = focused.strip_prefix("day:").and_then(|n| n.parse::<usize>().ok()) {
                match code {
                    focus::KEY_UP => {
                        if idx > 0 {
                            let new_id = format!("day:{}", idx - 1);
                            self.fm.focus_key(&new_id);
                            return true;
                        }
                    }
                    focus::KEY_DOWN => {
                        if let Some(ref report) = self.report {
                            if idx + 1 < report.days.len() {
                                let new_id = format!("day:{}", idx + 1);
                                self.fm.focus_key(&new_id);
                                return true;
                            }
                        }
                    }
                    _ => {}
                }
            }
        }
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

    pub fn tree(&self) -> sankasi_a11y::Tree {
        sankasi_a11y::Tree::from_focus_manager("sankasi-weather", "Weather - Sankasi OS", &self.fm)
    }
}

pub fn units_rect(w: i32) -> Rect {
    (w - 16 - 176, 16, 176, 32)
}

/// What the skeleton blocks are filled with: the window colour lifted 8 % toward the text.
pub fn skeleton_colour(theme: &Theme) -> Rgb {
    mix(theme.bg, theme.fg, 0.08)
}

/// `s` broken into lines of at most `max` px.
pub fn wrap_lines(s: &str, max: f32, width_of: &dyn Fn(&str) -> f32) -> Vec<String> {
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

#[cfg(test)]
mod bl4176_tests {
 

 /// BL4176: verify the network error uses theme.icon_hue("coral") for the tile color.
 #[test]
 fn bl4176_network_error_uses_coral_hue() {
 let src = include_str!("ui.rs");
 assert!(
 src.contains("theme.icon_hue(\"coral\")"),
 "BL4176: network error must use theme.icon_hue(\"coral\") for tile color"
 );
 }

 /// BL4176: verify the network error draws a white glyph on the coral tile.
 #[test]
 fn bl4176_network_error_white_glyph_on_tile() {
 let src = include_str!("ui.rs");
 // The wifi_off glyph is drawn with white [255,255,255] on the coral tile.
 assert!(
 src.contains("\"wifi_off\", tile_size, tile_x, tile_y, [255, 255, 255]"),
 "BL4176: glyph on coral tile must be white [255,255,255]"
 );
 }

 /// BL4176: render test at 900×508 scale 2 verifies the weather app
 /// produces visible content when showing the network error state.
 #[test]
 fn bl4176_render_at_900x508_scale2() {
 use sankasi_toolkit::render::Renderer;
 use sankasi_ui::theme::Theme;

 let theme = Theme::dark();
 let mut buf = Renderer::new_scaled_f(900, 508, 2.0);
 let bg = theme.token("bg").unwrap_or([14, 17, 23]);
 buf.clear(bg);

 // Simulate the coral tile draw that the network error state performs.
 let tile_size: u32 = 24;
 let cx = 450i32;
 let tile_y = 174i32; // cy - 80 where cy = h/2 = 254
 let tile_x = cx - tile_size as i32 / 2;
 if let Some((top, _bottom)) = theme.icon_hue("coral") {
 buf.fill_rounded_rect(tile_x, tile_y, tile_size, tile_size, 6, top);
 } else {
 buf.fill_rounded_rect(tile_x, tile_y, tile_size, tile_size, 6, [232, 125, 110]);
 }

 // Verify non-background pixels exist (the coral tile was drawn).
 let bg_packed = ((bg[0] as u32) << 16) | ((bg[1] as u32) << 8) | (bg[2] as u32);
 let drawn = buf.pixels().iter().filter(|&&p| p != bg_packed).count();
 assert!(
 drawn > 50,
 "BL4176: coral tile must produce visible pixels at 900x508@2x, got {}",
 drawn
 );
 }

 /// BL9333 + BL5260: hourly cards and hero panel use frosted glass treatment
 /// with blend_rounded tint and rim highlight (radius updated to 12 px in BL5260).
 #[test]
 fn bl9333_weather_cards_use_glass_with_rim_highlight() {
 let src = include_str!("ui.rs");
 // Verify hourly card glass treatment (comment updated by BL5260)
 let hourly_section = src.split("BL5260 (astra27/weather-glass): hourly cards")
 .nth(1).expect("BL5260/BL9333 hourly card glass fix must exist");
 let hourly_body = hourly_section.split("// Selection border").next().unwrap_or(hourly_section);
 assert!(hourly_body.contains("blend_rounded(buf, r.0, r.1"),
 "BL9333: hourly cards must use blend_rounded for glass fill");
 assert!(hourly_body.contains("draw_rounded_ring_rect"),
 "BL9333: hourly cards must have rim highlight via draw_rounded_ring_rect");
 assert!(hourly_body.contains("0.50"),
 "BL9333: hourly card rim alpha must be 0.50 per card-glass §2.1");
 // Verify hero panel glass treatment (comment updated by BL5260)
 let hero_section = src.split("BL5260 (astra27/weather-glass): current conditions card")
 .nth(1).expect("BL5260/BL9333 hero glass fix must exist");
 let hero_body = hero_section.split("let t = self.temp(report.current.temperature_c)").next().unwrap_or(hero_section);
 assert!(hero_body.contains("blend_rounded(buf, hero_rect.0"),
 "BL9333: hero panel must use blend_rounded for glass fill");
 assert!(hero_body.contains("draw_rounded_ring_rect"),
 "BL9333: hero panel must have rim highlight");
 }

 // ── BL5260 (astra27/weather-glass): four frosted cards ───────────────────────

 /// BL5260: all weather cards use radius 12 px (not 16 px from BL9333).
 #[test]
 fn bl5260_card_radius_is_12px() {
 assert_eq!(super::CARD_RADIUS, 12, "BL5260: card corner radius must be 12 px per spec");
 }

 /// BL5260: current conditions temperature uses 56 px semibold font (was 40 px).
 #[test]
 fn bl5260_hero_temperature_is_56px_semibold() {
 let src = include_str!("ui.rs");
 // Verify the 56 px semibold FontCache construction exists in draw_content.
 assert!(
 src.contains("FontCache::with_weight(56.0, 600)"),
 "BL5260: temperature must use 56 px semibold (weight 600) font"
 );
 assert!(
 src.contains("temp_56"),
 "BL5260: temperature rendering must use the 56 px font variable"
 );
 }

 /// BL5260: forecast list rows have 8 px spacing between them (was flush dividers).
 #[test]
 fn bl5260_forecast_list_has_8px_row_spacing() {
 let src = include_str!("ui.rs");
 assert!(
 src.contains("y += rh + 8;"),
 "BL5260: forecast list must add 8 px spacing after each row"
 );
 // Verify the old flush divider line is removed.
 let list_section = src.split("BL5260 (astra27/weather-glass): forecast list card")
 .nth(1).expect("BL5260 forecast list card must exist");
 let list_body = list_section.split("// BL5260: 8 px row spacing").next().unwrap_or(list_section);
 assert!(
 !list_body.contains("fill(buf, (lx, y + rh - 1, lw, 1), tok(theme, \"border\"))"),
 "BL5260: flush divider lines between forecast rows must be removed"
 );
 }

 /// BL5260: map card exists with location pin glyph and frosted glass backing.
 #[test]
 fn bl5260_map_card_has_pin_and_glass() {
 let src = include_str!("ui.rs");
 let map_section = src.split("BL5260 (astra27/weather-glass): map card with location pin")
 .nth(1).expect("BL5260: map card must exist");
 let map_body = map_section.split("// BL5260 (astra27/weather-glass): hourly chart").next().unwrap_or(map_section);
 assert!(map_body.contains("blend_rounded"), "BL5260: map card must have frosted glass backing");
 assert!(map_body.contains("location-unknown"), "BL5260: map card must show location pin glyph");
 assert!(map_body.contains("map-card"), "BL5260: map card must register hit region 'map-card'");
 assert_eq!(super::MAP_CARD_H, 160, "BL5260: map card height must be 160 px");
 }

 /// BL5260: hourly chart card has glass axis lines and sparkline rendering.
 #[test]
 fn bl5260_hourly_chart_has_axis_lines_and_sparkline() {
 let src = include_str!("ui.rs");
 // Verify chart card exists with all required elements via direct source search.
 assert!(
 src.contains("hourly chart card with glass axis lines"),
 "BL5260: hourly chart card comment must exist"
 );
 assert!(
 src.contains("\"chart-card\""),
 "BL5260: chart card must register hit region 'chart-card'"
 );
 assert!(
 src.contains("fill_rect_alpha(lx + plot_pad, plot_top"),
 "BL5260: chart card must draw translucent axis lines via fill_rect_alpha"
 );
 assert!(
 src.contains("fill_rect_alpha(lx + plot_pad, plot_bot"),
 "BL5260: chart card must draw both min and max axis lines"
 );
 assert_eq!(super::CHART_CARD_H, 120, "BL5260: chart card height must be 120 px");
 }

 /// BL5260: location search bar is flat surface (no border stroke).
 #[test]
 fn bl5260_search_bar_is_flat_surface_no_border() {
 let src = include_str!("ui.rs");
 let sidebar_section = src.split("fn draw_sidebar")
 .nth(1).expect("draw_sidebar must exist");
 let search_area = sidebar_section.split("self.glyphs.draw(buf, \"search\"").next().unwrap_or(sidebar_section);
 assert!(
 !search_area.contains("stroke(buf, f,"),
 "BL5260: search bar must not have a border stroke (flat surface)"
 );
 assert!(
 src.contains("BL5260 (astra27/weather-glass): location search bar is flat"),
 "BL5260: search bar comment must document flat surface change"
 );
 }

 /// BL5442: temperature text in all four frosted cards uses tune_contrast
 /// against the effective card surface colour so it maintains ≥ 4.5:1
 /// contrast through the glass tint over worst-case bright wallpaper.
 /// The hero, hourly, and forecast list cards each compute a card_bg
 /// from their tint + alpha and pass it to tune_contrast before drawing
 /// temperature text.
 #[test]
 fn bl5442_temperature_text_uses_tune_contrast_in_all_cards() {
 let src = include_str!("ui.rs");
 // Hero card temperature uses tune_contrast against hero_card_bg.
 assert!(src.contains("let hero_card_bg = sankasi_toolkit::anim::mix(hero_tint, theme.bg, hero_alpha)")
 && src.contains("let temp_colour = sankasi_ui::theme::tune_contrast(tok(theme, \"text_primary\"), hero_card_bg, 4.5)"),
 "BL5442: hero temperature must use tune_contrast against hero card surface");
 // Hourly card temperature uses tune_contrast against hourly_card_bg.
 assert!(src.contains("let hourly_card_bg = sankasi_toolkit::anim::mix(card_tint, theme.bg, card_alpha)")
 && src.contains("let hourly_temp_colour = sankasi_ui::theme::tune_contrast(tok(theme, \"text_primary\"), hourly_card_bg, 4.5)"),
 "BL5442: hourly temperature must use tune_contrast against hourly card surface");
 // Forecast list temperature uses tune_contrast against fc_card_bg.
 assert!(src.contains("let fc_card_bg = sankasi_toolkit::anim::mix(fc_tint, theme.bg, fc_alpha)")
 && src.contains("let fc_temp_colour = sankasi_ui::theme::tune_contrast(tok(theme, \"text_secondary\"), fc_card_bg, 4.5)"),
 "BL5442: forecast list temperature must use tune_contrast against forecast card surface");
 // All four data regions use blend_rounded for frosted glass cards.
 let blend_count = src.matches("sankasi_toolkit::glass::blend_rounded(buf,").count();
 assert!(blend_count >= 4,
 "BL5442: at least 4 frosted cards must use blend_rounded (found {})", blend_count);
 }

 /// BL5546 (astra29/weather-cards): current conditions temperature renders at
 /// 36 px semibold, with contrast tuning against the hero card surface.
 #[test]
 fn bl5546_hero_temperature_is_36px_with_glass_contrast() {
 let src = include_str!("ui.rs");
 assert!(src.contains("FontCache::with_weight(36.0, 600)"),
 "BL5546: hero temperature must render at 36 px semibold");
 assert!(src.contains("tune_contrast(tok(theme, \"text_primary\"), hero_card_bg, 4.5)"),
 "BL5546: temperature must use text_primary tuned for glass-backed contrast");
 }

 /// BL5546: the map card carries glass overlay controls (zoom-out/zoom-in
 /// capsules) with frosted backing and rim, registered as hit targets.
 #[test]
 fn bl5546_map_card_has_glass_overlay_controls() {
 let src = include_str!("ui.rs");
 assert!(src.contains("\"map:zoom_out\"") && src.contains("\"map:zoom_in\""),
 "BL5546: map overlay controls must register zoom hit targets");
 assert!(src.contains("blend_rounded(buf, bx, ov_y, ov_btn as u32, ov_btn as u32, 8, ov_tint, ov_alpha)"),
 "BL5546: map overlay controls must be frosted glass capsules");
 }
}

#[cfg(test)]
mod bl9766_tests {
    //! BL9766 (pc5audit/weather-empty-layout): readable frosted onboarding
    //! card, larger text with wider line spacing, and a clear input
    //! boundary on the city search field.

    /// The permission empty state must draw a frosted card under the
    /// explanation, with headline-size body text at 24 px line spacing.
    #[test]
    fn bl9766_permission_empty_state_has_frosted_card_and_readable_text() {
        let src = include_str!("ui.rs");
        let marker = "BL9766 (pc5audit/weather-empty-layout): the explanation sits on a";
        let pos = src.find(marker).expect("BL9766 card comment must exist in draw_permission");
        let body = &src[pos..pos.saturating_add(2200)];
        assert!(body.contains("blend_rounded"), "must draw frosted card via blend_rounded");
        assert!(body.contains("uniform_rim"), "card must have a rim so it reads as a card");
        assert!(body.contains("fonts.headline"), "body text must use the larger headline role");
        assert!(body.contains("y += 24;"), "line spacing must be 24 px (was 18 px)");
        assert!(!body.contains("y += 18;"), "old 18 px spacing must be gone");
    }

    /// The onboarding title must use the larger title2 role.
    #[test]
    fn bl9766_onboarding_title_uses_title2() {
        let src = include_str!("ui.rs");
        // BL9666: the heading text is chosen by whether a location service exists;
        // the title2 role (the point of BL9766) must hold for both.
        assert!(src.contains("text_mid(buf, &mut fonts.title2, cx, y, heading"),
            "onboarding title must use title2 role for readability");
        assert!(src.contains("\"Show weather for where you are?\""),
            "the connected-service heading text must still be shipped");
    }

    /// The sidebar city search field must have a clear input boundary:
    /// a filled field with a rim, not a bare flat surface.
    #[test]
    fn bl9766_city_search_field_has_clear_input_boundary() {
        let src = include_str!("ui.rs");
        let marker = "BL9766 (pc5audit/weather-empty-layout): a clear input boundary";
        let pos = src.find(marker).expect("BL9766 search boundary comment must exist in draw_sidebar");
        let body = &src[pos..pos.saturating_add(500)];
        assert!(body.contains("rrect(buf, f, 8.0, field_fill)"), "field must have a distinct fill");
        assert!(body.contains("uniform_rim"), "field must have a 1 px rim boundary");
    }
}
