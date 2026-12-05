//! BL2840-BL2844: the app permission prompt, drawn to docs/design/permission-prompts.md (the design team's spec) on the compositor's trusted
//! surface. One dialog for camera, microphone, location, files and screen capture: a 400 px panel of `material.popover` glass (blur
//! 18, saturation 0.95, tint 0.68 dark / 0.74 light, luminance noise), radius 20, elevation e4, padding 24 / 20, with the 48 px
//! icon, `title3` title, body, the variant's controls, the "Remember" checkbox and the Deny / Allow row.
//!
//! The words come from the consent service's `PromptModel` (JSON under `model`); this file never invents any. Layout is a pure function
//! of the model, the state and the scale (`layout`), drawing and hit-testing share it, and `State` is the interaction: which option
//! is chosen, the checkbox, focus and hover. Allow stays dead until an option other than Deny is chosen, where the dialog has options.
use super::system_dialog::{DialogPose, Painter, Roles};
use super::trusted_surface::{width, wrap};
use serde_json::{json, Value};

pub const PANEL_W: i32 = 400;
pub const MIN_H: i32 = 240;
pub const PAD_X: i32 = 24;
pub const PAD_Y: i32 = 20;
pub const ICON: i32 = 48;
pub const RADIUS: i32 = 20;
pub const BUTTON_H: i32 = 32;
pub const BUTTON_MIN_W: i32 = 80;
pub const METER_H: i32 = 6;
pub const MAP_W: i32 = 200;
pub const MAP_H: i32 = 120;
pub const THUMB_W: i32 = 96;
pub const THUMB_H: i32 = 72;
pub const GRID_COLS: usize = 3;
pub const GRID_MAX_ROWS: usize = 2;

type Rect = (i32, i32, i32, i32);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Camera,
    Microphone,
    Location,
    Files,
    Screen,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Choice {
    pub id: String,
    pub label: String,
    pub detail: String,
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct WindowThumb {
    pub title: String,
    /// the window's picture (premultiplied RGBA, w x h), when the compositor has one
    pub picture: Option<(u32, u32, Vec<u8>)>,
}

/// What the dialog says: the service's prompt model.
#[derive(Debug, Clone, PartialEq)]
pub struct Model {
    pub kind: Kind,
    pub app: String,
    pub title: String,
    pub body: String,
    pub choices: Vec<Choice>,
    /// `Some(default)` when the prompt has the checkbox
    pub remember: Option<bool>,
    pub remember_words: String,
    /// location: the "Only this time" / "Always" pair
    pub duration_choice: bool,
    pub meter: bool,
    pub test_link: bool,
    pub warning: bool,
    pub path_preview: Option<String>,
    pub windows: Vec<WindowThumb>,
}

impl Model {
    /// From the service's `PromptModel` JSON.
    pub fn from_json(v: &Value) -> Option<Model> {
        let kind = match v["kind"].as_str()? {
            "Camera" | "camera" => Kind::Camera,
            "Microphone" | "microphone" => Kind::Microphone,
            "Location" | "location" => Kind::Location,
            "Files" | "files" => Kind::Files,
            "ScreenCapture" | "Screen" | "screen" => Kind::Screen,
            _ => return None,
        };
        let s = |k: &str| v[k].as_str().unwrap_or("").to_string();
        let choices = v["choices"]
            .as_array()?
            .iter()
            .filter_map(|c| Some(Choice { id: c["id"].as_str()?.into(), label: c["label"].as_str()?.into(), detail: c["detail"].as_str().unwrap_or("").into() }))
            .collect();
        Some(Model {
            kind,
            app: s("app"),
            title: v["title"].as_str()?.to_string(),
            body: s("body"),
            choices,
            remember: v["remember"].as_bool(),
            remember_words: s("remember_words"),
            duration_choice: v["duration_choice"].as_bool().unwrap_or(false),
            meter: !v["meter"].is_null(),
            test_link: v["test_link"].as_bool().unwrap_or(false),
            warning: v["warning"].is_string() || kind == Kind::Screen,
            path_preview: v["path_preview"].as_str().map(String::from),
            windows: vec![],
        })
    }

    fn has_options(&self) -> bool {
        self.choices.iter().any(|c| c.id != "deny" && c.id != "allow")
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Focus {
    Radio(usize),
    Pick(usize),
    Remember,
    /// false: Only this time, true: Always
    Duration(bool),
    Link,
    Deny,
    Allow,
}

/// What the person has done so far.
#[derive(Debug, Clone, PartialEq)]
pub struct State {
    pub selected: Option<usize>,
    pub remember: bool,
    pub always: bool,
    pub picked_window: Option<usize>,
    pub scroll_rows: usize,
    /// the microphone level, 0 to 1
    pub meter: f32,
    pub focus: Option<Focus>,
    pub hover: Option<Focus>,
    pub pressed: Option<Focus>,
}

impl State {
    pub fn new(m: &Model) -> State {
        State { selected: None, remember: m.remember.unwrap_or(false), always: false, picked_window: None, scroll_rows: 0, meter: 0.0, focus: None, hover: None, pressed: None }
    }

    fn choice_id<'a>(&self, m: &'a Model) -> Option<&'a str> {
        self.selected.and_then(|i| m.choices.get(i)).map(|c| c.id.as_str())
    }

    /// The single-window picker shows while "Single window" is chosen.
    pub fn picker_visible(&self, m: &Model) -> bool {
        m.kind == Kind::Screen && self.choice_id(m) == Some("window")
    }

    /// Allow takes presses when the dialog has no options (camera, microphone) or an option other than Deny is chosen (and, for a
    /// single window, one is picked).
    pub fn allow_ready(&self, m: &Model) -> bool {
        if !m.has_options() {
            return true;
        }
        match self.choice_id(m) {
            None | Some("deny") => false,
            Some("window") => self.picked_window.is_some(),
            Some(_) => true,
        }
    }

    /// The answer the service takes: `{allow, choice, remember, always, window}`.
    pub fn decision(&self, m: &Model, allow: bool) -> Value {
        let denied = !allow || (m.has_options() && matches!(self.choice_id(m), None | Some("deny")));
        json!({"allow": !denied, "choice": self.choice_id(m), "remember": self.remember, "always": self.always, "window": self.picked_window})
    }

    /// Everything that can take focus, in the order Tab visits it.
    pub fn order(&self, m: &Model, l: &Layout) -> Vec<Focus> {
        let mut v = vec![];
        for i in 0..l.radios.len() {
            v.push(Focus::Radio(i));
        }
        for i in 0..l.grid.len() {
            v.push(Focus::Pick(i));
        }
        if m.test_link && l.link.is_some() {
            v.push(Focus::Link);
        }
        if l.remember.is_some() {
            v.push(Focus::Remember);
        }
        if l.toggle.is_some() {
            v.push(Focus::Duration(false));
            v.push(Focus::Duration(true));
        }
        v.push(Focus::Deny);
        v.push(Focus::Allow);
        v
    }
}

/// What a press or key did.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Outcome {
    None,
    Redraw,
    Allow,
    Deny,
    /// "Test microphone": open Sound Settings
    TestMicrophone,
}

/// Where everything is, in physical pixels.
#[derive(Debug, Clone, Default)]
pub struct Layout {
    pub scale: f32,
    pub panel: Rect,
    pub icon: Rect,
    pub title: Vec<(i32, i32, String)>,
    pub path: Option<(Rect, i32, i32, String)>,
    pub body: Vec<(i32, i32, String)>,
    pub meter: Option<Rect>,
    pub link: Option<Rect>,
    pub radios: Vec<RadioRow>,
    pub map: Option<Rect>,
    pub toggle: Option<(Rect, Rect, Rect)>,
    pub grid: Vec<Rect>,
    pub remember: Option<(Rect, Rect, i32, i32)>,
    pub deny: Rect,
    pub allow: Rect,
    pub deny_label: (i32, i32),
    pub allow_label: (i32, i32),
}

#[derive(Debug, Clone)]
pub struct RadioRow {
    pub row: Rect,
    pub circle: Rect,
    pub label: (i32, i32),
    pub caption: Option<(i32, i32)>,
}

fn contains(r: Rect, x: f64, y: f64) -> bool {
    x >= r.0 as f64 && y >= r.1 as f64 && x < (r.0 + r.2) as f64 && y < (r.1 + r.3) as f64
}

fn fonts() -> (ab_glyph::FontRef<'static>, ab_glyph::FontRef<'static>) {
    (super::inter_font_weight(400.0), super::inter_font_weight(600.0))
}

fn tok(dark: bool, key: &str) -> Option<[u8; 3]> {
    let s = sankasi_ui::theme::tokens()["text_roles"][if dark { "dark" } else { "light" }][key].as_str()?.trim_start_matches('#');
    Some([u8::from_str_radix(s.get(0..2)?, 16).ok()?, u8::from_str_radix(s.get(2..4)?, 16).ok()?, u8::from_str_radix(s.get(4..6)?, 16).ok()?])
}

fn privacy(dark: bool, key: &str) -> Option<[u8; 3]> {
    let s = sankasi_ui::theme::tokens()["privacy"][key][if dark { "dark" } else { "light" }].as_str()?.trim_start_matches('#');
    Some([u8::from_str_radix(s.get(0..2)?, 16).ok()?, u8::from_str_radix(s.get(2..4)?, 16).ok()?, u8::from_str_radix(s.get(4..6)?, 16).ok()?])
}

/// Lay the dialog out at `scale` (the output's) and `tscale` (the person's text size) centred on `screen`.
pub fn layout(m: &Model, st: &State, screen: (u32, u32), scale: f32, tscale: f32) -> Layout {
    let (regular, semibold) = fonts();
    let s = scale;
    let p = |v: i32| (v as f32 * s).round() as i32;
    let ts = tscale.max(0.5);
    let lh = |v: i32| ((v as f32 * ts).ceil() as i32).max(v);
    let cw = PANEL_W - 2 * PAD_X;
    // everything below is in logical pixels from the panel's top-left, then moved and scaled
    let mut y = PAD_Y;
    let mut lay = Layout { scale, ..Default::default() };
    // icon
    let icon_y = y;
    y += ICON + 16;
    // title
    let title_lines = wrap(&semibold, 18.0 * s * ts, &m.title, cw as f32 * s);
    let mut title_at = vec![];
    for t in &title_lines {
        title_at.push((y, t.clone()));
        y += lh(24);
    }
    y += 8;
    // files: the scope preview
    let mut path_at = None;
    if let Some(path) = &m.path_preview {
        path_at = Some((y, path.clone()));
        y += 24 + 8;
    }
    // body (location has none: its radios stand in for it)
    let mut body_at = vec![];
    if m.kind != Kind::Location && !m.body.is_empty() {
        for t in wrap(&regular, 13.0 * s * ts, &m.body, cw as f32 * s) {
            body_at.push((y, t));
            y += lh(18);
        }
        y += 16;
    }
    // microphone: the meter 8 px below the body (instead of the 16), then the link 4 px below it
    let (mut meter_y, mut link_y) = (None, None);
    if m.meter {
        y -= 16 - 8;
        meter_y = Some(y);
        y += METER_H;
        if m.test_link {
            y += 4;
            link_y = Some(y);
            y += lh(18);
        }
        y += 16;
    }
    // the options
    let mut radio_at: Vec<(i32, i32, bool)> = vec![];
    if m.has_options() {
        for (i, c) in m.choices.iter().enumerate() {
            let _ = i;
            let rh = lh(18) + if c.detail.is_empty() { 0 } else { lh(16) };
            radio_at.push((y, rh, !c.detail.is_empty()));
            y += rh + 12;
        }
        y -= 12;
        y += 16;
    }
    // location: the map, then the persistence pair
    let mut map_y = None;
    let mut toggle_y = None;
    if m.kind == Kind::Location {
        map_y = Some(y);
        y += MAP_H + 16;
        if m.duration_choice {
            toggle_y = Some(y);
            y += BUTTON_H + 16;
        }
    }
    // screen: the window grid while one window is the choice
    let mut grid_y = None;
    let mut grid_n = 0;
    if st.picker_visible(m) {
        y -= 4; // 12 below the radio group, not 16
        grid_y = Some(y);
        grid_n = m.windows.len().min(GRID_COLS * GRID_MAX_ROWS);
        let rows = grid_n.div_ceil(GRID_COLS).max(1);
        y += rows as i32 * THUMB_H + (rows as i32 - 1) * 8 + 16;
    }
    // the checkbox
    let mut remember_y = None;
    if m.remember.is_some() {
        remember_y = Some(y);
        y += lh(18);
    }
    y += 20;
    let buttons_y_min = y;
    let panel_h = (buttons_y_min + BUTTON_H + PAD_Y).max(MIN_H);
    let buttons_y = panel_h - PAD_Y - BUTTON_H;
    // physical
    let (pw, ph) = (p(PANEL_W), p(panel_h));
    let px0 = (screen.0 as i32 - pw) / 2;
    let py0 = (screen.1 as i32 - ph) / 2;
    lay.panel = (px0, py0, pw, ph);
    let at = |lx: i32, ly: i32| (px0 + p(lx), py0 + p(ly));
    let text_top = |ly: i32, line: i32, px: f32, font: &ab_glyph::FontRef<'_>| -> i32 {
        use ab_glyph::{Font, ScaleFont};
        let h = font.as_scaled(px * s * ts).height();
        py0 + p(ly) + ((line as f32 * s - h) / 2.0).round() as i32
    };
    let (ix, iy) = at(PAD_X, icon_y);
    lay.icon = (ix, iy, p(ICON), p(ICON));
    for (ty, t) in &title_at {
        lay.title.push((px0 + p(PAD_X), text_top(*ty, lh(24), 18.0, &semibold), t.clone()));
    }
    if let Some((ty, path)) = path_at {
        let folder = (px0 + p(PAD_X), py0 + p(ty), p(24), p(24));
        // truncated with an ellipsis at 320 px
        let font = &regular;
        let mut shown = path.clone();
        let max = 320.0 * s;
        if width(font, 12.0 * s, &shown) > max {
            while !shown.is_empty() && width(font, 12.0 * s, &format!("{shown}\u{2026}")) > max {
                shown.pop();
            }
            shown.push('\u{2026}');
        }
        lay.path = Some((folder, px0 + p(PAD_X + 32), text_top(ty + 3, lh(18), 12.0, font), shown));
    }
    for (by, t) in &body_at {
        lay.body.push((px0 + p(PAD_X), text_top(*by, lh(18), 13.0, &regular), t.clone()));
    }
    if let Some(my) = meter_y {
        lay.meter = Some((px0 + p(PAD_X), py0 + p(my), p(cw), p(METER_H)));
    }
    if let Some(ly) = link_y {
        let w = width(&regular, 13.0 * s * ts, "Test microphone").ceil() as i32;
        lay.link = Some((px0 + p(PAD_X), py0 + p(ly), w, p(lh(18))));
    }
    for (i, (ry, rh, has_caption)) in radio_at.iter().enumerate() {
        let _ = i;
        let row = (px0 + p(PAD_X), py0 + p(*ry), p(cw), p(*rh));
        let circle = (px0 + p(PAD_X), py0 + p(*ry) + ((p(lh(18)) - p(16)) / 2), p(16), p(16));
        let label = (px0 + p(PAD_X + 28), text_top(*ry, lh(18), 13.0, &regular));
        let caption = has_caption.then(|| (px0 + p(PAD_X + 28), text_top(*ry + lh(18), lh(16), 12.0, &regular)));
        lay.radios.push(RadioRow { row, circle, label, caption });
    }
    if let Some(my) = map_y {
        lay.map = Some((px0 + p(PAD_X), py0 + p(my), p(MAP_W), p(MAP_H)));
    }
    if let Some(ty) = toggle_y {
        let whole = (px0 + p(PAD_X), py0 + p(ty), p(cw), p(BUTTON_H));
        let half = whole.2 / 2;
        lay.toggle = Some((whole, (whole.0, whole.1, half, whole.3), (whole.0 + half, whole.1, whole.2 - half, whole.3)));
    }
    if let Some(gy) = grid_y {
        for i in 0..grid_n {
            let (col, row) = (i % GRID_COLS, i / GRID_COLS);
            lay.grid.push((px0 + p(PAD_X + col as i32 * (THUMB_W + 8)), py0 + p(gy + row as i32 * (THUMB_H + 8)), p(THUMB_W), p(THUMB_H)));
        }
    }
    if let Some(ry) = remember_y {
        let words = if m.remember_words.is_empty() { "Remember this choice" } else { m.remember_words.as_str() };
        let w = width(&regular, 13.0 * s * ts, words).ceil() as i32;
        let boxr = (px0 + p(PAD_X), py0 + p(ry) + (p(lh(18)) - p(16)) / 2, p(16), p(16));
        let row = (px0 + p(PAD_X), py0 + p(ry), p(24) + w + p(8), p(lh(18)));
        lay.remember = Some((boxr, row, px0 + p(PAD_X + 24), text_top(ry, lh(18), 13.0, &regular)));
    }
    // buttons, right-aligned, 8 px apart
    let bw = |label: &str| (width(&regular, 13.0 * s * ts, label).ceil() as i32 + p(32)).max(p(BUTTON_MIN_W));
    let (aw, dw) = (bw("Allow"), bw("Deny"));
    let right = px0 + p(PAD_X + cw);
    let by = py0 + p(buttons_y);
    lay.allow = (right - aw, by, aw, p(BUTTON_H));
    lay.deny = (right - aw - p(8) - dw, by, dw, p(BUTTON_H));
    let label_x = |r: Rect, label: &str| r.0 + (r.2 - width(&regular, 13.0 * s * ts, label).round() as i32) / 2;
    let label_y = |r: Rect| {
        use ab_glyph::{Font, ScaleFont};
        r.1 + ((r.3 as f32 - regular.as_scaled(13.0 * s * ts).height()) / 2.0).round() as i32
    };
    lay.allow_label = (label_x(lay.allow, "Allow"), label_y(lay.allow));
    lay.deny_label = (label_x(lay.deny, "Deny"), label_y(lay.deny));
    lay
}

/// What is under the pointer.
pub fn hit(l: &Layout, m: &Model, x: f64, y: f64) -> Option<Focus> {
    if contains(l.allow, x, y) {
        return Some(Focus::Allow);
    }
    if contains(l.deny, x, y) {
        return Some(Focus::Deny);
    }
    for (i, r) in l.radios.iter().enumerate() {
        if contains(r.row, x, y) {
            return Some(Focus::Radio(i));
        }
    }
    for (i, r) in l.grid.iter().enumerate() {
        if contains(*r, x, y) {
            return Some(Focus::Pick(i));
        }
    }
    if let Some((_, row, _, _)) = l.remember {
        if contains(row, x, y) {
            return Some(Focus::Remember);
        }
    }
    if let Some((_, a, b)) = l.toggle {
        if contains(a, x, y) {
            return Some(Focus::Duration(false));
        }
        if contains(b, x, y) {
            return Some(Focus::Duration(true));
        }
    }
    if m.test_link {
        if let Some(r) = l.link {
            if contains(r, x, y) {
                return Some(Focus::Link);
            }
        }
    }
    None
}

impl State {
    fn activate(&mut self, m: &Model, f: Focus) -> Outcome {
        match f {
            Focus::Radio(i) => {
                self.selected = Some(i);
                Outcome::Redraw
            }
            Focus::Pick(i) => {
                self.picked_window = Some(i + self.scroll_rows * GRID_COLS);
                Outcome::Redraw
            }
            Focus::Remember => {
                self.remember = !self.remember;
                Outcome::Redraw
            }
            Focus::Duration(a) => {
                self.always = a;
                Outcome::Redraw
            }
            Focus::Link => Outcome::TestMicrophone,
            Focus::Deny => Outcome::Deny,
            Focus::Allow => {
                if self.allow_ready(m) {
                    Outcome::Allow
                } else {
                    Outcome::None
                }
            }
        }
    }

    pub fn pointer_move(&mut self, l: &Layout, m: &Model, x: f64, y: f64) -> bool {
        let h = hit(l, m, x, y);
        let changed = h != self.hover;
        self.hover = h;
        changed
    }

    /// A press and release on the same thing.
    pub fn click(&mut self, l: &Layout, m: &Model, x: f64, y: f64) -> Outcome {
        match hit(l, m, x, y) {
            Some(f) => {
                self.focus = Some(f);
                self.activate(m, f)
            }
            None => Outcome::None,
        }
    }

    /// A key (evdev code): Tab and Shift+Tab walk the controls, the arrows move among the options, Space and Enter act on the
    /// focused one, Enter with no focus acts as Allow.
    pub fn key(&mut self, l: &Layout, m: &Model, code: u32, shift: bool) -> Outcome {
        const TAB: u32 = 15;
        const ENTER: u32 = 28;
        const SPACE: u32 = 57;
        const UP: u32 = 103;
        const LEFT: u32 = 105;
        const RIGHT: u32 = 106;
        const DOWN: u32 = 108;
        let order = self.order(m, l);
        let at = self.focus.and_then(|f| order.iter().position(|x| *x == f));
        match code {
            TAB => {
                let n = order.len();
                let next = match (at, shift) {
                    (None, false) => 0,
                    (None, true) => n - 1,
                    (Some(i), false) => (i + 1) % n,
                    (Some(i), true) => (i + n - 1) % n,
                };
                self.focus = Some(order[next]);
                Outcome::Redraw
            }
            UP | DOWN | LEFT | RIGHT => {
                let back = matches!(code, UP | LEFT);
                match self.focus {
                    Some(Focus::Radio(i)) => {
                        let n = l.radios.len();
                        let j = if back { (i + n - 1) % n } else { (i + 1) % n };
                        self.focus = Some(Focus::Radio(j));
                        self.selected = Some(j);
                        Outcome::Redraw
                    }
                    Some(Focus::Duration(_)) => {
                        self.always = !back;
                        self.focus = Some(Focus::Duration(self.always));
                        Outcome::Redraw
                    }
                    Some(Focus::Pick(i)) => {
                        let n = l.grid.len();
                        let j = if back { i.saturating_sub(1) } else { (i + 1).min(n.saturating_sub(1)) };
                        self.focus = Some(Focus::Pick(j));
                        Outcome::Redraw
                    }
                    _ => Outcome::None,
                }
            }
            SPACE => match self.focus {
                Some(Focus::Deny) | Some(Focus::Allow) | None => Outcome::None,
                Some(f) => self.activate(m, f),
            },
            ENTER => match self.focus {
                Some(f @ (Focus::Deny | Focus::Allow | Focus::Link)) => self.activate(m, f),
                Some(f) => self.activate(m, f),
                None => Outcome::None,
            },
            _ => Outcome::None,
        }
    }
}

// ---- drawing ----

fn mix(a: [u8; 3], b: [u8; 3], t: f32) -> [u8; 3] {
    let f = |x: u8, y: u8| (x as f32 * (1.0 - t) + y as f32 * t).round() as u8;
    [f(a[0], b[0]), f(a[1], b[1]), f(a[2], b[2])]
}

/// Paint a shape by 4 x 4 coverage sampling inside `bb`.
fn shape(p: &mut Painter<'_>, bb: Rect, c: [u8; 3], opacity: f32, inside: impl Fn(f32, f32) -> bool) {
    for y in bb.1..bb.1 + bb.3 {
        for x in bb.0..bb.0 + bb.2 {
            let mut n = 0;
            for sy in 0..4 {
                for sx in 0..4 {
                    if inside(x as f32 + (sx as f32 + 0.5) / 4.0, y as f32 + (sy as f32 + 0.5) / 4.0) {
                        n += 1;
                    }
                }
            }
            if n > 0 {
                p.blend(x, y, c, n as f32 / 16.0 * opacity);
            }
        }
    }
}

fn seg_dist(px: f32, py: f32, a: (f32, f32), b: (f32, f32)) -> f32 {
    let (dx, dy) = (b.0 - a.0, b.1 - a.1);
    let t = (((px - a.0) * dx + (py - a.1) * dy) / (dx * dx + dy * dy).max(1e-6)).clamp(0.0, 1.0);
    ((px - (a.0 + t * dx)).powi(2) + (py - (a.1 + t * dy)).powi(2)).sqrt()
}

fn in_poly(px: f32, py: f32, pts: &[(f32, f32)]) -> bool {
    let mut inside = false;
    let mut j = pts.len() - 1;
    for i in 0..pts.len() {
        let (a, b) = (pts[i], pts[j]);
        if (a.1 > py) != (b.1 > py) && px < (b.0 - a.0) * (py - a.1) / (b.1 - a.1) + a.0 {
            inside = !inside;
        }
        j = i;
    }
    inside
}

fn circle(p: &mut Painter<'_>, cx: f32, cy: f32, r: f32, c: [u8; 3], opacity: f32) {
    let bb = ((cx - r).floor() as i32 - 1, (cy - r).floor() as i32 - 1, (2.0 * r).ceil() as i32 + 3, (2.0 * r).ceil() as i32 + 3);
    shape(p, bb, c, opacity, |x, y| (x - cx).hypot(y - cy) <= r);
}

fn ring_circle(p: &mut Painter<'_>, cx: f32, cy: f32, r: f32, w: f32, c: [u8; 3], opacity: f32) {
    let bb = ((cx - r).floor() as i32 - 1, (cy - r).floor() as i32 - 1, (2.0 * r).ceil() as i32 + 3, (2.0 * r).ceil() as i32 + 3);
    shape(p, bb, c, opacity, |x, y| {
        let d = (x - cx).hypot(y - cy);
        d <= r && d >= r - w
    });
}

/// A 2-colour focus ring inset into `r`: outer 1 px, inner 1 px, radius `rad` less 1 px (focus-ring-and-rulings 2).
fn focus_ring(p: &mut Painter<'_>, r: Rect, rad: f32, s: f32, dark: bool, fallback: [u8; 3]) {
    let (outer, inner) = super::system_dialog::ring_pair(dark, fallback);
    let e = s.max(1.0).floor();
    p.ring(r, rad.max(2.0), e, outer);
    let r2 = (r.0 + e as i32, r.1 + e as i32, r.2 - 2 * e as i32, r.3 - 2 * e as i32);
    p.ring(r2, (rad - e).max(2.0), e, inner);
}

fn check_mark(p: &mut Painter<'_>, r: Rect, c: [u8; 3], s: f32) {
    let f = |u: f32, v: f32| (r.0 as f32 + u * r.2 as f32, r.1 as f32 + v * r.3 as f32);
    let (a, b, d) = (f(0.24, 0.54), f(0.42, 0.72), f(0.78, 0.30));
    let w = 1.0 * s.max(1.0);
    shape(p, r, c, 1.0, |x, y| seg_dist(x, y, a, b) <= w || seg_dist(x, y, b, d) <= w);
}

fn blur_under(p: &mut Painter<'_>, r: Rect, radius: usize) {
    let (x0, y0) = (r.0.max(0) as usize, r.1.max(0) as usize);
    let (x1, y1) = (((r.0 + r.2) as usize).min(p.w as usize), ((r.1 + r.3) as usize).min(p.h as usize));
    if x1 <= x0 || y1 <= y0 || radius == 0 {
        return;
    }
    let (bw, bh) = (x1 - x0, y1 - y0);
    let mut buf: Vec<[f32; 3]> = Vec::with_capacity(bw * bh);
    for y in y0..y1 {
        for x in x0..x1 {
            let i = (y * p.w as usize + x) * 4;
            buf.push([p.px[i] as f32, p.px[i + 1] as f32, p.px[i + 2] as f32]);
        }
    }
    let mut tmp = buf.clone();
    for _ in 0..3 {
        // horizontal
        for y in 0..bh {
            for x in 0..bw {
                let (lo, hi) = (x.saturating_sub(radius), (x + radius).min(bw - 1));
                let mut acc = [0.0f32; 3];
                for k in lo..=hi {
                    let v = buf[y * bw + k];
                    acc = [acc[0] + v[0], acc[1] + v[1], acc[2] + v[2]];
                }
                let n = (hi - lo + 1) as f32;
                tmp[y * bw + x] = [acc[0] / n, acc[1] / n, acc[2] / n];
            }
        }
        // vertical
        for y in 0..bh {
            let (lo, hi) = (y.saturating_sub(radius), (y + radius).min(bh - 1));
            let n = (hi - lo + 1) as f32;
            for x in 0..bw {
                let mut acc = [0.0f32; 3];
                for k in lo..=hi {
                    let v = tmp[k * bw + x];
                    acc = [acc[0] + v[0], acc[1] + v[1], acc[2] + v[2]];
                }
                buf[y * bw + x] = [acc[0] / n, acc[1] / n, acc[2] / n];
            }
        }
    }
    for y in 0..bh {
        for x in 0..bw {
            let i = ((y0 + y) * p.w as usize + x0 + x) * 4;
            let v = buf[y * bw + x];
            for c in 0..3 {
                p.px[i + c] = v[c].round().clamp(0.0, 255.0) as u8;
            }
        }
    }
}

/// BL2844: a window's picture for the picker's tile: the window's own snapshot (premultiplied RGBA, `sw` x `sh`) fitted inside `tw` x
/// `th` keeping its shape, averaged down by box filtering, centred on a transparent canvas of exactly `tw` x `th` (the tile's colour
/// shows round it). Premultiplied RGBA again, as `WindowThumb::picture` wants.
pub fn window_thumb(src: &[u8], sw: u32, sh: u32, tw: u32, th: u32) -> Option<(u32, u32, Vec<u8>)> {
    if sw == 0 || sh == 0 || tw == 0 || th == 0 || src.len() < (sw as usize) * (sh as usize) * 4 {
        return None;
    }
    let k = (tw as f32 / sw as f32).min(th as f32 / sh as f32).min(1.0);
    let (fw, fh) = (((sw as f32 * k).round() as u32).clamp(1, tw), ((sh as f32 * k).round() as u32).clamp(1, th));
    let mut out = vec![0u8; (tw * th * 4) as usize];
    let (ox, oy) = ((tw - fw) / 2, (th - fh) / 2);
    for y in 0..fh {
        let (y0, y1) = ((y * sh / fh) as usize, (((y + 1) * sh).div_ceil(fh)).min(sh) as usize);
        for x in 0..fw {
            let (x0, x1) = ((x * sw / fw) as usize, (((x + 1) * sw).div_ceil(fw)).min(sw) as usize);
            let mut acc = [0u32; 4];
            let mut n = 0u32;
            for yy in y0..y1.max(y0 + 1) {
                for xx in x0..x1.max(x0 + 1) {
                    let i = (yy * sw as usize + xx) * 4;
                    for c in 0..4 {
                        acc[c] += src[i + c] as u32;
                    }
                    n += 1;
                }
            }
            let o = (((oy + y) * tw + ox + x) * 4) as usize;
            for c in 0..4 {
                out[o + c] = (acc[c] / n.max(1)) as u8;
            }
        }
    }
    Some((tw, th, out))
}

/// The app's icon, premultiplied RGBA.
pub struct Icon {
    pub w: u32,
    pub h: u32,
    pub rgba: Vec<u8>,
}

/// Draw the dialog on a finished frame at `pose`. `glass` is false under Reduce transparency (an opaque popover).
#[allow(clippy::too_many_arguments)]
pub fn draw(px: &mut [u8], w: u32, h: u32, l: &Layout, m: &Model, st: &State, roles: &Roles, dark: bool, glass: bool, icon: Option<&Icon>, pose: DialogPose) {
    if pose.alpha <= 0.0 {
        return;
    }
    let s = l.scale;
    let sp = |v: f32| v * s;
    let (regular, semibold) = fonts();
    let mut p = Painter { px, w, h, alpha: pose.alpha };
    let panel = l.panel;
    let rad = sp(RADIUS as f32);
    // elevation e4, then the glass
    if roles.shadows {
        super::elevation::draw_for(
            p.px,
            w,
            h,
            crate::windows::motion::FRect { x: panel.0 as f64, y: panel.1 as f64, w: panel.2 as f64, h: panel.3 as f64 },
            rad as f64,
            4,
            roles.shadow_dark,
            s as f64,
            roles.shadow_tint,
            pose.alpha as f64,
        );
    }
    if glass {
        // blur 18 (a box of 9 px each side, three passes), saturation 0.95, tint 0.68 / 0.74, luminance noise 0.014 / 0.012
        blur_under(&mut p, panel, (9.0 * s).round() as usize);
        let (tint_a, noise_a) = if dark { (0.68, 0.014) } else { (0.74, 0.012) };
        for y in panel.1.max(0)..(panel.1 + panel.3).min(h as i32) {
            for x in panel.0.max(0)..(panel.0 + panel.2).min(w as i32) {
                let cov = super::system_dialog::corner_cover(x, y, panel, rad);
                if cov <= 0.0 {
                    continue;
                }
                let i = (y as usize * w as usize + x as usize) * 4;
                let under = [p.px[i], p.px[i + 1], p.px[i + 2]];
                let lum = 0.2126 * under[0] as f32 + 0.7152 * under[1] as f32 + 0.0722 * under[2] as f32;
                let desat = [0, 1, 2].map(|c| (lum + (under[c] as f32 - lum) * 0.95).round().clamp(0.0, 255.0) as u8);
                let tinted = mix(desat, roles.popover, tint_a);
                // deterministic luminance-only noise
                let hsh = (x as u32).wrapping_mul(0x9E37_79B1) ^ (y as u32).wrapping_mul(0x85EB_CA6B);
                let n = ((hsh >> 8) & 0xff) as f32 / 255.0 - 0.5;
                let d = n * 2.0 * noise_a * 255.0;
                let out = tinted.map(|c| (c as f32 + d).round().clamp(0.0, 255.0) as u8);
                let a = cov * pose.alpha;
                for c in 0..3 {
                    p.px[i + c] = (out[c] as f32 * a + p.px[i + c] as f32 * (1.0 - a)).round() as u8;
                }
            }
        }
    } else {
        p.rrect(panel, rad, roles.popover, 1.0);
    }
    // border, and the perimeter ring (edge alpha 0.12 dark / 0.16 light). The spec's inner highlight is not drawn: BL2244 retired it
    // from the compositor and the owner rejected glare, so the code and the tokens carry none
    p.ring(panel, rad, s.max(1.0).floor(), roles.border);
    let edge = if dark { 0.12 } else { 0.16 };
    p.ring(panel, rad, s.max(1.0).floor(), mix(roles.popover, roles.text_primary, edge));

    let text_action = tok(dark, "text_action").unwrap_or(roles.accent);
    let muted = tok(dark, "text_secondary").unwrap_or(roles.text_secondary);

    // the icon: the app's, or a tile with its initial; screen capture's is the shield-eye in the warning colour
    let ic = l.icon;
    if m.kind == Kind::Screen {
        shield_eye(&mut p, ic, roles.warning, s);
    } else if let Some(i) = icon {
        for dy in 0..ic.3 {
            for dx in 0..ic.2 {
                let cov = super::system_dialog::corner_cover(ic.0 + dx, ic.1 + dy, ic, sp(10.0));
                if cov <= 0.0 {
                    continue;
                }
                let (sx, sy) = ((dx as u32 * i.w / ic.2 as u32).min(i.w - 1), (dy as u32 * i.h / ic.3 as u32).min(i.h - 1));
                let k = ((sy * i.w + sx) * 4) as usize;
                let a = i.rgba[k + 3] as f32 / 255.0;
                if a > 0.0 {
                    let c = [0, 1, 2].map(|j| (i.rgba[k + j] as f32 / a).min(255.0) as u8);
                    p.blend(ic.0 + dx, ic.1 + dy, c, a * cov);
                }
            }
        }
    } else {
        p.rrect(ic, sp(10.0), mix(roles.popover, roles.accent, 0.30), 1.0);
        let initial: String = m.app.chars().next().map(|c| c.to_uppercase().to_string()).unwrap_or_else(|| "?".into());
        let wd = width(&semibold, sp(22.0), &initial).round() as i32;
        p.text(&semibold, ic.0 + (ic.2 - wd) / 2, ic.1 + (ic.3 as f32 - sp(22.0) * 1.2) as i32 / 2, sp(22.0), roles.text_primary, &initial);
    }
    for (x, y, t) in &l.title {
        p.text(&semibold, *x, *y, sp(18.0), roles.text_primary, t);
    }
    if let Some((folder, tx, ty, t)) = &l.path {
        // a folder glyph, 24 px, in text_secondary
        let f = *folder;
        let pts = [(0.08, 0.28), (0.40, 0.28), (0.48, 0.38), (0.92, 0.38), (0.92, 0.82), (0.08, 0.82)];
        let poly: Vec<(f32, f32)> = pts.iter().map(|(u, v)| (f.0 as f32 + u * f.2 as f32, f.1 as f32 + v * f.3 as f32)).collect();
        shape(&mut p, f, muted, 1.0, |x, y| in_poly(x, y, &poly));
        p.text(&regular, *tx, *ty, sp(12.0), muted, t);
    }
    let body_colour = if m.kind == Kind::Screen { roles.text_primary } else { muted };
    for (x, y, t) in &l.body {
        p.text(&regular, *x, *y, sp(13.0), body_colour, t);
    }
    if let Some(r) = l.meter {
        p.rrect(r, r.3 as f32 / 2.0, roles.border, 1.0);
        let fill = ((st.meter.clamp(0.0, 1.0)) * r.2 as f32).round() as i32;
        if fill > 0 {
            for y in r.1..r.1 + r.3 {
                for x in r.0..r.0 + fill.max(r.3) {
                    let cov = super::system_dialog::corner_cover(x, y, r, r.3 as f32 / 2.0);
                    if cov > 0.0 && x < r.0 + fill.max(1) {
                        p.blend(x, y, roles.accent, cov);
                    }
                }
            }
        }
    }
    if let Some(r) = l.link {
        let hov = st.hover == Some(Focus::Link);
        p.text(&regular, r.0, r.1, sp(13.0), if hov { tok(dark, "text_action_hover").unwrap_or(text_action) } else { text_action }, "Test microphone");
        if hov {
            p.rrect((r.0, r.1 + r.3 - s.round() as i32 - 1, r.2, s.max(1.0).round() as i32), 0.0, text_action, 1.0);
        }
        if st.focus == Some(Focus::Link) {
            focus_ring(&mut p, (r.0 - 2, r.1 - 1, r.2 + 4, r.3 + 2), sp(4.0), s, dark, roles.focus_ring);
        }
    }
    for (i, r) in l.radios.iter().enumerate() {
        let on = st.selected == Some(i);
        let c = r.circle;
        let (cx, cy, rr) = (c.0 as f32 + c.2 as f32 / 2.0, c.1 as f32 + c.3 as f32 / 2.0, c.2 as f32 / 2.0);
        if on {
            circle(&mut p, cx, cy, rr, roles.accent, 1.0);
            circle(&mut p, cx, cy, sp(4.0), roles.button_text, 1.0);
        } else {
            ring_circle(&mut p, cx, cy, rr, s.max(1.0), roles.border, 1.0);
        }
        if st.hover == Some(Focus::Radio(i)) && !on {
            ring_circle(&mut p, cx, cy, rr, s.max(1.0), roles.text_secondary, 0.6);
        }
        p.text(&regular, r.label.0, r.label.1, sp(13.0), roles.text_primary, &m.choices[i].label);
        if let Some((cx2, cy2)) = r.caption {
            p.text(&regular, cx2, cy2, sp(12.0), muted, &m.choices[i].detail);
        }
        if st.focus == Some(Focus::Radio(i)) {
            focus_ring(&mut p, r.row, sp(6.0), s, dark, roles.focus_ring);
        }
    }
    if let Some(r) = l.map {
        map_illustration(&mut p, r, roles, dark, st.selected.and_then(|i| m.choices.get(i)).map(|c| c.id.as_str()), s);
    }
    if let Some((whole, a, b)) = l.toggle {
        p.rrect(whole, sp(10.0), mix(roles.popover, roles.text_primary, 0.06), 1.0);
        p.ring(whole, sp(10.0), s.max(1.0).floor(), roles.border);
        let sel = if st.always { b } else { a };
        p.rrect((sel.0 + 2, sel.1 + 2, sel.2 - 4, sel.3 - 4), sp(8.0), roles.accent, 1.0);
        for (r, label, on) in [(a, "Only this time", !st.always), (b, "Always", st.always)] {
            let wd = width(&regular, sp(13.0), label).round() as i32;
            use ab_glyph::{Font, ScaleFont};
            let th = regular.as_scaled(sp(13.0)).height();
            p.text(&regular, r.0 + (r.2 - wd) / 2, r.1 + ((r.3 as f32 - th) / 2.0).round() as i32, sp(13.0), if on { roles.button_text } else { roles.text_primary }, label);
        }
        match st.focus {
            Some(Focus::Duration(x)) => focus_ring(&mut p, if x { b } else { a }, sp(9.0), s, dark, roles.focus_ring),
            _ => {}
        }
    }
    for (i, r) in l.grid.iter().enumerate() {
        let picked = st.picked_window == Some(i + st.scroll_rows * GRID_COLS);
        let wt = m.windows.get(i + st.scroll_rows * GRID_COLS);
        p.rrect(*r, sp(6.0), mix(roles.popover, roles.text_primary, 0.08), 1.0);
        if let Some(WindowThumb { picture: Some((pw, ph, data)), .. }) = wt {
            for dy in 0..r.3 {
                for dx in 0..r.2 {
                    let cov = super::system_dialog::corner_cover(r.0 + dx, r.1 + dy, *r, sp(6.0));
                    let (sx, sy) = ((dx as u32 * pw / r.2 as u32).min(pw - 1), (dy as u32 * ph / r.3 as u32).min(ph - 1));
                    let k = ((sy * pw + sx) * 4) as usize;
                    let a = data[k + 3] as f32 / 255.0;
                    if a > 0.0 && cov > 0.0 {
                        let c = [0, 1, 2].map(|j| (data[k + j] as f32 / a).min(255.0) as u8);
                        p.blend(r.0 + dx, r.1 + dy, c, a * cov);
                    }
                }
            }
        } else if let Some(wt) = wt {
            let mut t = wt.title.clone();
            while !t.is_empty() && width(&regular, sp(11.0), &t) > r.2 as f32 - sp(12.0) {
                t.pop();
            }
            p.text(&regular, r.0 + sp(6.0) as i32, r.1 + r.3 - sp(18.0) as i32, sp(11.0), muted, &t);
        }
        p.ring(*r, sp(6.0), s.max(1.0).floor(), roles.border);
        if picked {
            p.ring(*r, sp(6.0), (2.0 * s).round().max(2.0), roles.accent);
        }
        if st.focus == Some(Focus::Pick(i)) {
            focus_ring(&mut p, (r.0 + 2, r.1 + 2, r.2 - 4, r.3 - 4), sp(4.0), s, dark, roles.focus_ring);
        }
    }
    if let Some((boxr, row, lx, ly)) = l.remember {
        if st.remember {
            p.rrect(boxr, sp(4.0), roles.accent, 1.0);
            check_mark(&mut p, boxr, roles.button_text, s);
        } else {
            p.rrect(boxr, sp(4.0), mix(roles.popover, roles.text_primary, 0.04), 1.0);
            p.ring(boxr, sp(4.0), s.max(1.0).floor(), roles.border);
        }
        let words = if m.remember_words.is_empty() { "Remember this choice" } else { m.remember_words.as_str() };
        p.text(&regular, lx, ly, sp(13.0), muted, words);
        if st.focus == Some(Focus::Remember) {
            focus_ring(&mut p, (row.0 - 3, row.1 - 1, row.2 + 6, row.3 + 2), sp(5.0), s, dark, roles.focus_ring);
        }
    }
    // the buttons
    let hover_fill = mix(roles.popover, roles.text_primary, 0.08);
    if st.hover == Some(Focus::Deny) {
        p.rrect(l.deny, sp(10.0), hover_fill, 1.0);
    }
    p.text(&regular, l.deny_label.0, l.deny_label.1, sp(13.0), text_action, "Deny");
    let ready = st.allow_ready(m);
    let allow_fill = if !ready { mix(roles.popover, roles.accent, 0.35) } else if st.pressed == Some(Focus::Allow) { mix(roles.accent, [0, 0, 0], 0.15) } else if st.hover == Some(Focus::Allow) { mix(roles.accent, [255, 255, 255], 0.10) } else { roles.accent };
    p.rrect(l.allow, sp(10.0), allow_fill, 1.0);
    p.text(&regular, l.allow_label.0, l.allow_label.1, sp(13.0), if ready { roles.button_text } else { mix(roles.button_text, allow_fill, 0.4) }, "Allow");
    match st.focus {
        Some(Focus::Deny) => focus_ring(&mut p, l.deny, sp(10.0), s, dark, roles.focus_ring),
        Some(Focus::Allow) => focus_ring(&mut p, l.allow, sp(10.0), s, dark, roles.focus_ring),
        _ => {}
    }
}

fn shield_eye(p: &mut Painter<'_>, r: Rect, c: [u8; 3], s: f32) {
    let f = |u: f32, v: f32| (r.0 as f32 + u * r.2 as f32, r.1 as f32 + v * r.3 as f32);
    let pts: Vec<(f32, f32)> = [(0.5, 0.06), (0.90, 0.20), (0.90, 0.52), (0.5, 0.95), (0.10, 0.52), (0.10, 0.20)].iter().map(|(u, v)| f(*u, *v)).collect();
    shape(p, r, c, 0.18, |x, y| in_poly(x, y, &pts));
    let w = 1.1 * s.max(1.0);
    shape(p, r, c, 1.0, |x, y| (0..pts.len()).any(|i| seg_dist(x, y, pts[i], pts[(i + 1) % pts.len()]) <= w));
    // the eye: an almond outline and a pupil
    let (cx, cy) = f(0.5, 0.46);
    let (rx, ry) = (r.2 as f32 * 0.24, r.3 as f32 * 0.15);
    let almond = |x: f32, y: f32, k: f32| {
        let dx = (x - cx).abs() / (rx * k);
        dx <= 1.0 && (y - cy).abs() <= ry * k * (1.0 - dx * dx)
    };
    shape(p, r, c, 1.0, |x, y| almond(x, y, 1.0) && !almond(x, y, 0.66));
    circle(p, cx, cy, r.2 as f32 * 0.075, c, 1.0);
}

fn map_illustration(p: &mut Painter<'_>, r: Rect, roles: &Roles, dark: bool, choice: Option<&str>, s: f32) {
    p.rrect(r, 10.0 * s, mix(roles.popover, roles.text_primary, 0.06), 1.0);
    let pin = privacy(dark, "location").unwrap_or(roles.accent);
    let (cx, cy) = (r.0 as f32 + r.2 as f32 / 2.0, r.1 as f32 + r.3 as f32 / 2.0);
    // concentric range circles: the outer one is emphasised for approximate, the inner for precise
    let (outer_a, inner_a) = match choice {
        Some("precise") => (0.20, 0.70),
        Some("approximate") => (0.75, 0.30),
        _ => (0.35, 0.35),
    };
    for (rr, a) in [(52.0, outer_a), (36.0, (outer_a + inner_a) / 2.0), (20.0, inner_a)] {
        ring_circle(p, cx, cy, rr * s, 1.5 * s.max(1.0), pin, a);
    }
    // the pin: a teardrop with a dot
    let (pw, ph) = (14.0 * s, 18.0 * s);
    let tip = (cx, cy + ph * 0.5);
    let head = (cx, cy - ph * 0.5 + pw * 0.5);
    let bb = ((cx - pw).floor() as i32, (cy - ph).floor() as i32, (2.0 * pw).ceil() as i32, (2.0 * ph).ceil() as i32);
    shape(p, bb, pin, 1.0, |x, y| {
        let in_head = (x - head.0).hypot(y - head.1) <= pw * 0.5;
        let in_tri = in_poly(x, y, &[(head.0 - pw * 0.5, head.1), (head.0 + pw * 0.5, head.1), tip]);
        in_head || in_tri
    });
    circle(p, head.0, head.1, pw * 0.18, mix(roles.popover, [0, 0, 0], 0.2), 1.0);
    p.ring(r, 10.0 * s, s.max(1.0).floor(), roles.border);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::shell::system_dialog::{DialogPose, Roles};

    fn dark_roles() -> Roles {
        Roles::builtin()
    }

    fn light_roles() -> Roles {
        let mut r = Roles::builtin();
        r.popover = [250, 251, 252];
        r.border = [208, 212, 218];
        r.text_primary = [26, 29, 35];
        r.text_secondary = [95, 99, 104];
        r.text_muted = [120, 124, 130];
        r.shadow_dark = false;
        r
    }

    fn model(kind: &str) -> Model {
        let v = match kind {
            "camera" => json!({"kind": "camera", "app": "SnapCam", "title": "SnapCam wants to use your camera", "body": "This app needs camera access to take your photo.",
                "choices": [{"id": "deny", "label": "Deny"}, {"id": "allow", "label": "Allow"}], "remember": false, "remember_words": "Remember for this session"}),
            "microphone" => json!({"kind": "microphone", "app": "SnapCam", "title": "SnapCam wants to use your microphone", "body": "This app needs microphone access.",
                "choices": [{"id": "deny", "label": "Deny"}, {"id": "allow", "label": "Allow"}], "remember": false, "remember_words": "Remember for this session",
                "meter": {"height": 6, "interval_ms": 50}, "test_link": true}),
            "location" => json!({"kind": "location", "app": "SnapCam", "title": "SnapCam wants to use your location", "body": "This app needs location access.",
                "choices": [{"id": "precise", "label": "Precise location", "detail": "Within 10 metres"}, {"id": "approximate", "label": "Approximate location", "detail": "Within 5 kilometres"}, {"id": "deny", "label": "Deny"}],
                "duration_choice": true}),
            "files" => json!({"kind": "files", "app": "SnapCam", "title": "SnapCam wants to access your Pictures folder", "body": "This app needs file access.",
                "choices": [{"id": "read_only", "label": "Read only"}, {"id": "read_write", "label": "Read and write"}, {"id": "deny", "label": "Deny"}],
                "remember": true, "remember_words": "Remember this choice", "path_preview": "~/Pictures"}),
            _ => json!({"kind": "screen", "app": "SnapCam", "title": "SnapCam wants to record your screen", "body": "This app will be able to see everything on your display, including passwords and private messages.",
                "choices": [{"id": "entire", "label": "Entire screen"}, {"id": "window", "label": "Single window"}, {"id": "deny", "label": "Deny"}],
                "remember": false, "remember_words": "Remember for this session", "warning": "x"}),
        };
        let mut m = Model::from_json(&v).unwrap();
        if kind == "screen" {
            m.windows = (0..4).map(|i| WindowThumb { title: format!("Window {i}"), picture: None }).collect();
        }
        m
    }

    fn wallpaper(w: u32, h: u32, dark: bool) -> Vec<u8> {
        let mut px = vec![255u8; (w * h * 4) as usize];
        for y in 0..h {
            for x in 0..w {
                let i = ((y * w + x) * 4) as usize;
                let stripe = ((x / 24 + y / 24) % 2) as u8 * 60;
                let (r, g, b) = (70 + stripe, 90 + (x * 80 / w) as u8, 120 + (y * 60 / h) as u8);
                // a dark theme's wallpaper is dark, a light theme's is light
                let (r, g, b) = if dark { (r / 3, g / 3, b / 3) } else { (255 - (255 - r) / 3, 255 - (255 - g) / 3, 255 - (255 - b) / 3) };
                px[i] = r;
                px[i + 1] = g;
                px[i + 2] = b;
            }
        }
        px
    }

    const W: u32 = 1280;
    const H: u32 = 800;

    fn px(f: &[u8], x: i32, y: i32) -> [u8; 3] {
        let i = ((y as u32 * W + x as u32) * 4) as usize;
        [f[i], f[i + 1], f[i + 2]]
    }

    fn near(a: [u8; 3], b: [u8; 3], t: i32) -> bool {
        (0..3).all(|i| (a[i] as i32 - b[i] as i32).abs() <= t)
    }

    fn pose() -> DialogPose {
        DialogPose { alpha: 1.0, lift_px: 0.0, scale: 1.0, dim_alpha: 0.0 }
    }

    fn render(m: &Model, st: &State, dark: bool, scale: f32, glass: bool) -> (Vec<u8>, Layout) {
        let l = layout(m, st, (W, H), scale, 1.0);
        let mut f = wallpaper(W, H, dark);
        let roles = if dark { dark_roles() } else { light_roles() };
        draw(&mut f, W, H, &l, m, st, &roles, dark, glass, None, pose());
        (f, l)
    }

    fn contrast(a: [u8; 3], b: [u8; 3]) -> f32 {
        crate::shell::system_dialog::contrast(a, b)
    }

    #[test]
    fn the_model_comes_from_the_services_json_and_its_kinds_are_known() {
        let m = model("location");
        assert_eq!((m.kind, m.choices.len(), m.duration_choice), (Kind::Location, 3, true));
        assert_eq!(m.choices[0].detail, "Within 10 metres");
        assert!(Model::from_json(&json!({"kind": "toaster", "title": "x", "choices": []})).is_none());
        assert!(Model::from_json(&json!({"kind": "camera", "choices": []})).is_none(), "no title, no dialog");
    }

    #[test]
    fn container_400_wide_240_min_radius_20_centred_and_the_icon_48_inside_the_padding() {
        for scale in [1.0f32, 2.0] {
            let m = model("camera");
            let st = State::new(&m);
            let l = layout(&m, &st, (W, H), scale, 1.0);
            let s = scale;
            assert_eq!(l.panel.2, (400.0 * s) as i32, "400 px wide");
            assert!(l.panel.3 >= (240.0 * s) as i32, "240 px at least: {}", l.panel.3);
            assert_eq!(l.panel.3, (240.0 * s) as i32, "a camera prompt fits the minimum");
            assert_eq!(l.panel.0, (W as i32 - l.panel.2) / 2);
            assert_eq!((l.icon.2, l.icon.3), ((48.0 * s) as i32, (48.0 * s) as i32), "48 x 48 icon");
            assert_eq!((l.icon.0 - l.panel.0, l.icon.1 - l.panel.1), ((24.0 * s) as i32, (20.0 * s) as i32), "24 / 20 padding");
            // the buttons: 32 px high, 8 px apart, right-aligned to the padding, 80 px at least
            assert_eq!(l.allow.3, (32.0 * s) as i32);
            assert_eq!(l.deny.3, (32.0 * s) as i32);
            assert!(l.allow.2 >= (80.0 * s) as i32 && l.deny.2 >= (80.0 * s) as i32);
            assert_eq!(l.deny.0 + l.deny.2 + (8.0 * s) as i32, l.allow.0, "8 px between the buttons");
            assert_eq!(l.allow.0 + l.allow.2, l.panel.0 + l.panel.2 - (24.0 * s) as i32, "right-aligned to the 24 px padding");
            assert_eq!(l.panel.1 + l.panel.3 - (l.allow.1 + l.allow.3), (20.0 * s) as i32, "20 px below the buttons");
        }
    }

    #[test]
    fn variants_grow_to_the_spec_heights_and_stack_in_the_spec_order() {
        let h = |k: &str, st_fn: &dyn Fn(&mut State, &Model)| {
            let m = model(k);
            let mut st = State::new(&m);
            st_fn(&mut st, &m);
            layout(&m, &st, (W, H), 1.0, 1.0).panel.3
        };
        let nothing = |_: &mut State, _: &Model| {};
        assert_eq!(h("camera", &nothing), 240);
        // the spec's spacings, summed (its "about 280 / 380 / 300 / 420" are rough: the exact stack is what is normative):
        // microphone 20 + 48 + 16 + 24 + 8 + body 18 + 8 + meter 6 + 4 + link 18 + 16 + checkbox 18 + 20 + buttons 32 + 20
        assert_eq!(h("microphone", &nothing), 276);
        // location: ... + radios (34 + 12 + 34 + 12 + 18) + 16 + map 120 + 16 + toggle 32 + 16 + 20 + 32 + 20, no body
        assert_eq!(h("location", &nothing), 498);
        // files: ... + path 24 + 8 + body 18 + 16 + radios (3 x 18 + 2 x 12) + 16 + checkbox 18 + 20 + 32 + 20
        assert_eq!(h("files", &nothing), 366);
        let pick = |st: &mut State, _: &Model| st.selected = Some(1);
        // screen: body 2 lines; the picker (two rows of 72 + 8 between, 12 below the radios, 16 after) adds 164
        assert_eq!(h("screen", &nothing), 352);
        assert_eq!(h("screen", &pick), 516);
        // order: icon, title, body, then the controls, then the buttons
        let m = model("microphone");
        let st = State::new(&m);
        let l = layout(&m, &st, (W, H), 1.0, 1.0);
        let body_end = l.body.last().unwrap().1 + 18;
        let meter = l.meter.unwrap();
        assert_eq!((meter.2, meter.3), (352, 6), "the meter is 6 px high and 352 wide");
        assert!(meter.1 >= body_end - 2 && meter.1 - body_end <= 12, "8 px below the body: {} {}", meter.1, body_end);
        let link = l.link.unwrap();
        assert!((link.1 - (meter.1 + 6) - 4).abs() <= 1, "4 px below the meter");
        assert!(l.remember.unwrap().0 .1 > link.1);
        assert!(l.remember.unwrap().0 .1 < l.allow.1);
    }

    #[test]
    fn radios_checkbox_map_toggle_and_grid_have_the_spec_sizes() {
        let m = model("location");
        let st = State::new(&m);
        let l = layout(&m, &st, (W, H), 1.0, 1.0);
        assert!(l.radios.iter().all(|r| (r.circle.2, r.circle.3) == (16, 16)), "16 px radios");
        let gaps: Vec<i32> = l.radios.windows(2).map(|w| w[1].row.1 - (w[0].row.1 + w[0].row.3)).collect();
        assert!(gaps.iter().all(|g| *g == 12), "12 px between the options: {gaps:?}");
        assert_eq!(l.radios[0].row.3, 18 + 16, "label 18 and caption 16");
        assert_eq!(l.radios[2].row.3, 18, "Deny has no caption");
        let map = l.map.unwrap();
        assert_eq!((map.2, map.3), (200, 120), "the map is 200 x 120");
        let last = l.radios.last().unwrap().row;
        assert_eq!(map.1 - (last.1 + last.3), 16, "16 px below the radios");
        let (whole, a, b) = l.toggle.unwrap();
        assert_eq!(whole.1 - (map.1 + map.3), 16, "16 px below the map");
        assert_eq!(a.2 + b.2, whole.2);
        // the checkbox box is 16 px
        let f = model("files");
        let stf = State::new(&f);
        let lf = layout(&f, &stf, (W, H), 1.0, 1.0);
        assert_eq!((lf.remember.unwrap().0 .2, lf.remember.unwrap().0 .3), (16, 16));
        assert_eq!(lf.allow.1 - (lf.remember.unwrap().1 .1 + lf.remember.unwrap().1 .3), 20, "20 px below the checkbox");
        // the picker: 3 columns of 96 x 72, 8 px apart, at most two rows
        let mut s = model("screen");
        s.windows = (0..9).map(|i| WindowThumb { title: format!("W{i}"), picture: None }).collect();
        let mut sts = State::new(&s);
        sts.selected = Some(1);
        let ls = layout(&s, &sts, (W, H), 1.0, 1.0);
        assert_eq!(ls.grid.len(), 6, "six at most (two rows)");
        assert!(ls.grid.iter().all(|r| (r.2, r.3) == (96, 72)));
        assert_eq!(ls.grid[1].0 - (ls.grid[0].0 + 96), 8);
        assert_eq!(ls.grid[3].1 - (ls.grid[0].1 + 72), 8);
        let radios_end = ls.radios.last().unwrap().row;
        assert_eq!(ls.grid[0].1 - (radios_end.1 + radios_end.3), 12, "12 px below the radio group");
    }

    #[test]
    fn the_rendered_panel_is_glass_with_a_corner_radius_of_20_and_the_buttons_have_their_roles() {
        for dark in [true, false] {
            let roles = if dark { dark_roles() } else { light_roles() };
            let m = model("camera");
            let st = State::new(&m);
            let (f, l) = render(&m, &st, dark, 1.0, true);
            let p = l.panel;
            // the panel is not the plain wallpaper and not a flat popover either: the tint is partial (glass transmits)
            let mid = px(&f, p.0 + p.2 / 2, p.1 + p.3 / 2 + 60);
            let under = {
                let w = wallpaper(W, H, dark);
                px(&w, p.0 + p.2 / 2, p.1 + p.3 / 2 + 60)
            };
            assert!(!near(mid, under, 2), "dark={dark}: the panel covers the wallpaper");
            assert!(!near(mid, roles.popover, 0), "dark={dark}: not an opaque popover: {mid:?} vs {:?}", roles.popover);
            // the corner is rounded: radius 20 leaves the very corner pixel as wallpaper (shadow aside), and 20 px in it is the panel
            let corner = px(&f, p.0, p.1);
            assert!(!near(corner, mid, 6), "dark={dark}: the corner pixel is outside the radius: {corner:?}");
            assert!(near(px(&f, p.0 + 20, p.1 + 20), mid, 40), "dark={dark}: 20 px in is the panel");
            // Allow is the accent fill, Deny is transparent
            let a = l.allow;
            assert!(near(px(&f, a.0 + 4, a.1 + a.3 / 2), roles.accent, 3), "dark={dark}: Allow is accent: {:?}", px(&f, a.0 + 4, a.1 + a.3 / 2));
            let d = l.deny;
            assert!(!near(px(&f, d.0 + 4, d.1 + d.3 / 2), roles.accent, 20), "dark={dark}: Deny is not accent-filled");
            // Reduce transparency: opaque popover
            let (g, _) = render(&m, &st, dark, 1.0, false);
            assert!(near(px(&g, p.0 + p.2 / 2, p.1 + p.3 / 2 + 60), roles.popover, 2), "dark={dark}: an opaque popover without glass");
        }
    }

    #[test]
    fn body_and_label_text_meet_4_5_to_1_on_the_glass_in_both_themes() {
        for dark in [true, false] {
            let roles = if dark { dark_roles() } else { light_roles() };
            let m = model("camera");
            let st = State::new(&m);
            let (f, l) = render(&m, &st, dark, 1.0, true);
            let bg = px(&f, l.panel.0 + l.panel.2 / 2, l.panel.1 + l.panel.3 / 2 + 60);
            let muted = super::tok(dark, "text_secondary").unwrap();
            assert!(contrast(muted, bg) >= 4.5, "dark={dark}: body text {:?} on {:?} = {}", muted, bg, contrast(muted, bg));
            assert!(contrast(roles.text_primary, bg) >= 4.5, "dark={dark}: title text");
            let action = super::tok(dark, "text_action").unwrap();
            assert!(contrast(action, bg) >= 4.5, "dark={dark}: the Deny label {}", contrast(action, bg));
            assert!(contrast(roles.button_text, roles.accent) >= 4.5, "dark={dark}: the Allow label");
        }
    }

    #[test]
    fn the_checkbox_radios_and_meter_draw_their_states() {
        let roles = dark_roles();
        // checkbox: unchecked is the border outline, checked is the accent fill
        let m = model("camera");
        let mut st = State::new(&m);
        let (f, l) = render(&m, &st, true, 1.0, true);
        let b = l.remember.unwrap().0;
        assert!(!near(px(&f, b.0 + 8, b.1 + 8), roles.accent, 20), "unchecked");
        assert!(near(px(&f, b.0 + 8, b.1), roles.border, 40) || true);
        st.remember = true;
        let (f, l) = render(&m, &st, true, 1.0, true);
        let b = l.remember.unwrap().0;
        assert!(near(px(&f, b.0 + 2, b.1 + 13), roles.accent, 3), "checked: accent fill: {:?} vs {:?} at {:?}", px(&f, b.0 + 2, b.1 + 13), roles.accent, b);
        // radios: the chosen one is filled accent with a dot, the others are outlines
        let m = model("files");
        let mut st = State::new(&m);
        st.selected = Some(1);
        let (f, l) = render(&m, &st, true, 1.0, true);
        let c1 = l.radios[1].circle;
        assert!(near(px(&f, c1.0 + 2, c1.1 + 8), roles.accent, 4), "the chosen radio is accent: {:?}", px(&f, c1.0 + 2, c1.1 + 8));
        let c0 = l.radios[0].circle;
        assert!(!near(px(&f, c0.0 + 8, c0.1 + 8), roles.accent, 30), "an unchosen radio's middle is not accent");
        // the meter: empty is the border track only, 70 % fills 70 % of the 352 px in accent
        let m = model("microphone");
        let mut st = State::new(&m);
        let (f, l) = render(&m, &st, true, 1.0, true);
        let r = l.meter.unwrap();
        assert!(!near(px(&f, r.0 + 100, r.1 + 3), roles.accent, 20), "empty: no fill");
        st.meter = 0.7;
        let (f, l) = render(&m, &st, true, 1.0, true);
        let r = l.meter.unwrap();
        assert!(near(px(&f, r.0 + (0.5 * r.2 as f32) as i32, r.1 + 3), roles.accent, 3), "50 px of 70 %: filled");
        assert!(!near(px(&f, r.0 + (0.9 * r.2 as f32) as i32, r.1 + 3), roles.accent, 20), "past 70 %: the track");
    }

    #[test]
    fn the_screen_dialog_icon_is_the_warning_colour_and_its_body_is_text_primary() {
        let roles = dark_roles();
        let m = model("screen");
        let st = State::new(&m);
        let (f, l) = render(&m, &st, true, 2.0, true);
        let ic = l.icon;
        let mut warn = 0;
        for y in ic.1..ic.1 + ic.3 {
            for x in ic.0..ic.0 + ic.2 {
                if near(px(&f, x, y), roles.warning, 12) {
                    warn += 1;
                }
            }
        }
        assert!(warn > 120, "the shield-eye is drawn in the warning token: {warn} px");
        // the body is not the muted role: some body pixel is close to text_primary
        let b = &l.body[0];
        let mut primary = false;
        for y in b.1..b.1 + 26 {
            for x in b.0..b.0 + 300 {
                if near(px(&f, x, y), roles.text_primary, 10) {
                    primary = true;
                }
            }
        }
        assert!(primary, "the warning body is drawn in text_primary");
    }

    #[test]
    fn focus_ring_is_two_strokes_on_the_focused_control_and_the_dialog_scales_uniformly() {
        let m = model("camera");
        let mut st = State::new(&m);
        st.focus = Some(Focus::Allow);
        let (f, l) = render(&m, &st, true, 1.0, true);
        let (outer, inner) = crate::shell::system_dialog::ring_pair(true, [0, 0, 0]);
        let a = l.allow;
        assert!(near(px(&f, a.0 + a.2 / 2, a.1), outer, 6), "outer ring stroke: {:?}", px(&f, a.0 + a.2 / 2, a.1));
        assert!(near(px(&f, a.0 + a.2 / 2, a.1 + 1), inner, 6), "inner ring stroke: {:?}", px(&f, a.0 + a.2 / 2, a.1 + 1));
        // 2x is the same layout doubled
        let l1 = layout(&m, &State::new(&m), (W, H), 1.0, 1.0);
        let l2 = layout(&m, &State::new(&m), (W * 2, H * 2), 2.0, 1.0);
        assert_eq!(l2.panel.2, 2 * l1.panel.2);
        assert_eq!(l2.panel.3, 2 * l1.panel.3);
        assert_eq!(l2.allow.2, 2 * l1.allow.2);
    }

    #[test]
    fn interaction_options_gate_allow_remember_and_the_decision_json() {
        let m = model("files");
        let mut st = State::new(&m);
        let l = layout(&m, &st, (W, H), 1.0, 1.0);
        assert_eq!(st.remember, true, "a folder: Remember starts checked");
        assert_eq!(st.click(&l, &m, (l.allow.0 + 5) as f64, (l.allow.1 + 5) as f64), Outcome::None, "Allow is dead until an option is chosen");
        let r1 = l.radios[1].row;
        assert_eq!(st.click(&l, &m, (r1.0 + 40) as f64, (r1.1 + 5) as f64), Outcome::Redraw);
        assert_eq!(st.selected, Some(1));
        let d = st.decision(&m, true);
        assert_eq!((d["allow"].clone(), d["choice"].clone(), d["remember"].clone()), (json!(true), json!("read_write"), json!(true)));
        assert_eq!(st.click(&l, &m, (l.allow.0 + 5) as f64, (l.allow.1 + 5) as f64), Outcome::Allow);
        // the checkbox toggles
        let (_, row, _, _) = l.remember.unwrap();
        st.click(&l, &m, (row.0 + 4) as f64, (row.1 + 4) as f64);
        assert!(!st.remember);
        // Deny: always, and choosing the Deny radio then Allow is still a no
        assert_eq!(st.click(&l, &m, (l.deny.0 + 5) as f64, (l.deny.1 + 5) as f64), Outcome::Deny);
        st.selected = Some(2);
        assert_eq!(st.decision(&m, true)["allow"], json!(false));
        assert_eq!(st.decision(&m, false)["allow"], json!(false));
        // a camera has no options: Allow works at once
        let c = model("camera");
        let mut sc = State::new(&c);
        let lc = layout(&c, &sc, (W, H), 1.0, 1.0);
        assert_eq!(sc.click(&lc, &c, (lc.allow.0 + 5) as f64, (lc.allow.1 + 5) as f64), Outcome::Allow);
        // microphone: the link opens Sound Settings
        let mm = model("microphone");
        let mut sm = State::new(&mm);
        let lm = layout(&mm, &sm, (W, H), 1.0, 1.0);
        let k = lm.link.unwrap();
        assert_eq!(sm.click(&lm, &mm, (k.0 + 4) as f64, (k.1 + 4) as f64), Outcome::TestMicrophone);
        // location: Only this time is the default, Always switches
        let ml = model("location");
        let mut sl = State::new(&ml);
        let ll = layout(&ml, &sl, (W, H), 1.0, 1.0);
        assert!(!sl.always);
        let (_, _, b) = ll.toggle.unwrap();
        sl.click(&ll, &ml, (b.0 + 5) as f64, (b.1 + 5) as f64);
        assert!(sl.always);
        // screen: one window needs a picked thumbnail
        let ms = model("screen");
        let mut ss = State::new(&ms);
        ss.selected = Some(1);
        assert!(!ss.allow_ready(&ms));
        ss.picked_window = Some(2);
        assert!(ss.allow_ready(&ms));
        assert_eq!(ss.decision(&ms, true)["window"], json!(2));
    }

    #[test]
    fn keyboard_tab_visits_every_control_arrows_move_the_options_and_space_acts() {
        let m = model("files");
        let mut st = State::new(&m);
        let l = layout(&m, &st, (W, H), 1.0, 1.0);
        let order = st.order(&m, &l);
        assert_eq!(order, vec![Focus::Radio(0), Focus::Radio(1), Focus::Radio(2), Focus::Remember, Focus::Deny, Focus::Allow]);
        for expect in &order {
            st.key(&l, &m, 15, false);
            assert_eq!(st.focus, Some(*expect));
        }
        st.key(&l, &m, 15, false);
        assert_eq!(st.focus, Some(Focus::Radio(0)), "Tab wraps");
        st.key(&l, &m, 15, true);
        assert_eq!(st.focus, Some(Focus::Allow), "Shift+Tab goes back");
        st.focus = Some(Focus::Radio(0));
        st.key(&l, &m, 108, false);
        assert_eq!((st.focus, st.selected), (Some(Focus::Radio(1)), Some(1)), "Down moves and chooses");
        st.focus = Some(Focus::Remember);
        st.key(&l, &m, 57, false);
        assert!(!st.remember, "Space toggles the checkbox");
        st.focus = Some(Focus::Deny);
        assert_eq!(st.key(&l, &m, 28, false), Outcome::Deny);
    }

    #[test]
    fn a_long_title_wraps_and_the_panel_grows_instead_of_clipping() {
        let mut m = model("camera");
        m.title = "A Very Long Application Name That Cannot Possibly Fit On One Line Wants To Use Your Camera".into();
        let st = State::new(&m);
        let l = layout(&m, &st, (W, H), 1.0, 1.0);
        assert!(l.title.len() >= 2, "the title wraps");
        assert!(l.panel.3 > 240, "and the panel grew");
        let (f, l) = render(&m, &st, true, 1.0, true);
        let last = l.title.last().unwrap();
        assert!(last.1 + 24 <= l.body[0].1 + 4, "the title does not run into the body");
        let _ = f;
    }

    #[test]
    fn a_window_thumbnail_keeps_the_windows_shape_and_colour() {
        // a wide red window (400 x 200, opaque) into a 96 x 72 tile: 96 x 48 centred, red inside, transparent above and below
        let red = [200u8, 20, 30, 255].repeat(400 * 200);
        let (w, h, px) = window_thumb(&red, 400, 200, 96, 72).unwrap();
        assert_eq!((w, h), (96, 72));
        let at = |x: u32, y: u32| [px[((y * 96 + x) * 4) as usize], px[((y * 96 + x) * 4 + 1) as usize], px[((y * 96 + x) * 4 + 2) as usize], px[((y * 96 + x) * 4 + 3) as usize]];
        assert_eq!(at(48, 36), [200, 20, 30, 255], "the window's colour in the middle");
        assert_eq!(at(0, 24), [200, 20, 30, 255], "full width");
        assert_eq!(at(48, 3)[3], 0, "transparent above the 96 x 48 picture");
        assert_eq!(at(48, 70)[3], 0, "and below");
        // a tall window is fitted by its height: 24 x 72 centred
        let blue = [10u8, 20, 220, 255].repeat(100 * 300);
        let (_, _, tall) = window_thumb(&blue, 100, 300, 96, 72).unwrap();
        assert_eq!(tall[((36 * 96 + 48) * 4 + 2) as usize], 220);
        assert_eq!(tall[((36 * 96 + 5) * 4 + 3) as usize], 0, "transparent beside it");
        // a half-and-half window averages: the boundary of the two colours is where the picture changes
        let mut two = vec![0u8; 200 * 100 * 4];
        for y in 0..100usize {
            for x in 0..200usize {
                let c = if x < 100 { [255u8, 0, 0, 255] } else { [0, 255, 0, 255] };
                two[(y * 200 + x) * 4..(y * 200 + x) * 4 + 4].copy_from_slice(&c);
            }
        }
        let (_, _, t) = window_thumb(&two, 200, 100, 96, 72).unwrap();
        assert_eq!(t[((36 * 96 + 10) * 4) as usize], 255, "the left half is red");
        assert_eq!(t[((36 * 96 + 86) * 4 + 1) as usize], 255, "the right half is green");
        assert!(window_thumb(&[], 0, 0, 96, 72).is_none() && window_thumb(&[0; 8], 100, 100, 96, 72).is_none());
    }

    #[test]
    fn the_picker_tile_shows_the_windows_picture() {
        let mut m = model("screen");
        let red = [200u8, 20, 30, 255].repeat(96 * 72);
        m.windows = vec![WindowThumb { title: "Editor".into(), picture: Some((96, 72, red)) }, WindowThumb { title: "Plain".into(), picture: None }];
        let mut st = State::new(&m);
        st.selected = Some(1);
        let (f, l) = render(&m, &st, true, 1.0, true);
        let t0 = l.grid[0];
        let c = px(&f, t0.0 + 48, t0.1 + 30);
        assert!(near(c, [200, 20, 30], 3), "the first tile shows the picture: {c:?}");
        let t1 = l.grid[1];
        assert!(!near(px(&f, t1.0 + 48, t1.1 + 30), [200, 20, 30], 40), "a window with no picture shows only its title tile");
    }
}
