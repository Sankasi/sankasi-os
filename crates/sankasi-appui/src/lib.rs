//! The drawing helpers the Calendar and Clock windows share. Every colour is a theme token (no literals); sizes are the design team's
//! (docs/design/calendar-clock.md). Windows draw into a [`Renderer`] and register what can be clicked in [`Hits`], so a test can render a
//! frame, look at its pixels and click by id.

use sankasi_toolkit::controls::{aa_circle, aa_round_rect, aa_round_rect_a};
use sankasi_toolkit::render::Renderer;
use sankasi_toolkit::text::{draw_text_top, FontCache};
use sankasi_toolkit::typography::Role;
use sankasi_ui::theme::Theme;

pub mod datepicker;
pub mod dropdown;
pub mod frost;
/// BL3202: shared Help menu and About dialog for all Sankasi OS apps.
pub mod help_menu;
/// BL3204: contextual help pane — F1-toggled sidebar with focus-indexed sections.
pub mod contextual_help;
pub use dropdown::Dropdown;

pub type Rect = (i32, i32, i32, i32);
pub type Rgb = [u8; 3];

pub fn inside(r: Rect, x: i32, y: i32) -> bool {
    x >= r.0 && y >= r.1 && x < r.0 + r.2 && y < r.1 + r.3
}

/// The type roles of the spec (section 0).
pub struct Fonts {
    pub body: FontCache,
    pub headline: FontCache,
    pub caption: FontCache,
    /// BL9752: secondary body (14 px) — the calendar sidebar's readable compact type.
    pub callout: FontCache,
    pub mono: FontCache,
    pub figure: FontCache,
    pub display: FontCache,
    pub title3: FontCache,
    pub title2: FontCache,
}

impl Fonts {
    pub fn new() -> Fonts {
        Fonts {
            body: FontCache::for_role(Role::Body),
            headline: FontCache::for_role(Role::Headline),
            caption: FontCache::for_role(Role::Caption),
            callout: FontCache::for_role(Role::Callout),
            mono: FontCache::for_role(Role::Mono),
            figure: FontCache::for_role(Role::Figure),
            display: FontCache::for_role(Role::Display),
            title3: FontCache::for_role(Role::Title3),
            title2: FontCache::for_role(Role::Title2),
        }
    }
}

impl Default for Fonts {
    fn default() -> Self {
        Fonts::new()
    }
}

/// What can be clicked: the last thing drawn at a point wins (popovers over the page).
#[derive(Default, Debug, Clone)]
pub struct Hits(pub Vec<(Rect, String)>);

impl Hits {
    pub fn add(&mut self, r: Rect, id: impl Into<String>) {
        self.0.push((r, id.into()));
    }
    pub fn at(&self, x: i32, y: i32) -> Option<&str> {
        self.0.iter().rev().find(|(r, _)| inside(*r, x, y)).map(|(_, id)| id.as_str())
    }
    pub fn rect_of(&self, id: &str) -> Option<Rect> {
        self.0.iter().rev().find(|(_, i)| i == id).map(|(r, _)| *r)
    }
    pub fn clear(&mut self) {
        self.0.clear();
    }
    /// BL4410: the hits that are controls (what the pointer hovers): not a surface (larger than [`HOVER_MAX_AREA`]: a map, a canvas, a
    /// modal's dismiss area) and not a container of other hits (a card whose buttons hover on their own).
    pub fn hover_controls(&self) -> Vec<(Rect, String)> {
        let holds = |o: &Rect, i: &Rect| o != i && i.0 >= o.0 && i.1 >= o.1 && i.0 + i.2 <= o.0 + o.2 && i.1 + i.3 <= o.1 + o.3;
        self.0
            .iter()
            .filter(|(r, _)| r.2 > 0 && r.3 > 0 && (r.2 as i64) * (r.3 as i64) <= HOVER_MAX_AREA && !self.0.iter().any(|(i, _)| holds(r, i)))
            .cloned()
            .collect()
    }
    /// BL4410 (owner on the test laptop: "hover over effect is not defined yet?"): the toolkit's hover lift (the design team's `surface_glass_hover`, the
    /// `shell.hover` fade) over each control under the pointer whose painter shows no hover of its own. `own`: the id prefixes the app's
    /// painters already give a hover fill (they are left alone, never lifted twice). Called once the frame's controls are drawn.
    pub fn hover_overlay(&self, buf: &mut Renderer, theme: &Theme, own: &[&str]) {
        let rects: Vec<Rect> = self.hover_controls().into_iter().filter(|(_, id)| !own.iter().any(|p| id.starts_with(p))).map(|(r, _)| r).collect();
        sankasi_toolkit::hover::overlay_unhandled(buf, theme, &rects, 8.0);
    }
    /// A modal layer was drawn: what lay under `r` cannot be hit any more.
    pub fn shadow(&mut self, r: Rect) {
        self.0.retain(|(h, _)| !(h.0 >= r.0 && h.1 >= r.1 && h.0 + h.2 <= r.0 + r.2 && h.1 + h.3 <= r.1 + r.3));
    }
}

/// BL4410: the largest hit (px²) that still counts as a control for the hover lift (a 250 px square); larger hits are surfaces.
pub const HOVER_MAX_AREA: i64 = 64_000;

/// BL4410: the hover audit of an app's controls. `draw(at, lift)` paints a frame after the app's own hover handler (`hover_at`) saw the
/// pointer at `at` (None: away from every control); with `lift` the renderer's pointer is there too, so the toolkit's lift can show. Returns
/// the number of controls probed, the ids that show no hover with the pointer over them (`dead`), and the ids whose painter gives them a
/// hover fill of its own (`own`: the app's hover handler alone changes them).
pub fn audit_hover(controls: &[(Rect, String)], width: u32, height: u32, mut draw: impl FnMut(Option<(i32, i32)>, bool) -> Renderer) -> (usize, Vec<String>, Vec<String>) {
    let rest = draw(None, false);
    let differs = |a: &Renderer, b: &Renderer, (x, y, w, h): Rect| {
        (y.max(0)..(y + h).min(height as i32)).any(|yy| (x.max(0)..(x + w).min(width as i32)).any(|xx| {
            let i = (yy as u32 * width + xx as u32) as usize;
            a.pixels()[i] != b.pixels()[i]
        }))
    };
    let (mut total, mut dead, mut own) = (0, Vec::new(), Vec::new());
    for (r, id) in controls {
        if r.0 < 0 || r.1 < 0 || r.0 + r.2 > width as i32 || r.1 + r.3 > height as i32 {
            continue;
        }
        total += 1;
        let c = (r.0 + r.2 / 2, r.1 + r.3 / 2);
        if differs(&draw(Some(c), false), &rest, *r) {
            own.push(id.clone());
        }
        if !differs(&draw(Some(c), true), &rest, *r) {
            dead.push(id.clone());
        }
    }
    (total, dead, own)
}

pub fn mix(a: Rgb, b: Rgb, t: f32) -> Rgb {
    let m = |x: u8, y: u8| (x as f32 + (y as f32 - x as f32) * t).round() as u8;
    [m(a[0], b[0]), m(a[1], b[1]), m(a[2], b[2])]
}

/// A token of the theme, with the fallbacks the spec names.
pub fn tok(theme: &Theme, name: &str) -> Rgb {
    if let Some(c) = theme.token(name) {
        return c;
    }
    match name {
        "text_primary" => theme.fg,
        "text_secondary" => mix(theme.fg, theme.panel, 0.25),
        "text_muted" => theme.mut_,
        "text_action" => theme.accent,
        "border" => theme.line,
        "surface" => theme.panel,
        "selected" => mix(theme.panel, theme.accent, 0.25),
        "success" => theme.ok,
        "accent_hover" => mix(theme.accent, [255, 255, 255], 0.12),
        "warning" => theme.warn,
        "text_error" => theme.warn,
        "title_bar" => theme.side,
        _ => theme.fg,
    }
}

pub fn text(buf: &mut Renderer, font: &mut FontCache, x: i32, y: i32, s: &str, c: Rgb) {
    draw_text_top(buf, font, x, y, s, c);
}

pub fn text_w(font: &FontCache, s: &str) -> i32 {
    font.measure(s).ceil() as i32
}

/// `s` cut to `w` px with an ellipsis.
pub fn fit(font: &FontCache, s: &str, w: i32) -> String {
    if text_w(font, s) <= w {
        return s.to_string();
    }
    let mut out: String = s.to_string();
    while !out.is_empty() && text_w(font, &format!("{out}\u{2026}")) > w {
        out.pop();
    }
    format!("{out}\u{2026}")
}

/// Text centred in `r` (both ways).
pub fn text_center(buf: &mut Renderer, font: &mut FontCache, r: Rect, s: &str, c: Rgb) {
    let (w, h) = (text_w(font, s), font.line_height().round() as i32);
    text(buf, font, r.0 + (r.2 - w) / 2, r.1 + (r.3 - h) / 2, s, c);
}

/// Text starting at `x`, centred up and down in a row at `y` of height `h`.
pub fn text_row(buf: &mut Renderer, font: &mut FontCache, x: i32, y: i32, h: i32, s: &str, c: Rgb) {
    let lh = font.line_height().round() as i32;
    text(buf, font, x, y + (h - lh) / 2, s, c);
}

pub fn text_right(buf: &mut Renderer, font: &mut FontCache, right: i32, y: i32, h: i32, s: &str, c: Rgb) {
    let w = text_w(font, s);
    text_row(buf, font, right - w, y, h, s, c);
}

pub fn fill(buf: &mut Renderer, r: Rect, c: Rgb) {
    buf.fill_rect(r.0, r.1, r.2.max(0) as u32, r.3.max(0) as u32, c);
}

pub fn rrect(buf: &mut Renderer, r: Rect, radius: f32, c: Rgb) {
    aa_round_rect(buf, r.0 as f32, r.1 as f32, r.2 as f32, r.3 as f32, radius, c);
}

pub fn rrect_a(buf: &mut Renderer, r: Rect, radius: f32, c: Rgb, alpha: f32) {
    aa_round_rect_a(buf, r.0 as f32, r.1 as f32, r.2 as f32, r.3 as f32, radius, c, alpha);
}

/// A 1 px stroke around a rounded rectangle.
pub fn stroke(buf: &mut Renderer, r: Rect, radius: f32, c: Rgb, inner: Rgb) {
    rrect(buf, r, radius, c);
    rrect(buf, (r.0 + 1, r.1 + 1, r.2 - 2, r.3 - 2), (radius - 1.0).max(0.0), inner);
}

pub fn divider_h(buf: &mut Renderer, theme: &Theme, x: i32, y: i32, w: i32) {
    fill(buf, (x, y, w, 1), tok(theme, "divider"));
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Kind {
    /// filled accent, accent_fg label
    Primary,
    /// ghost: text_action label (supplementary links only: an empty state's completion action is a Primary or Secondary button, BL4446)
    Ghost,
    /// BL4446 (design B2): an outlined neutral button for an alternative path
    Secondary,
    /// BL4446 (design B2): a destructive action
    Destructive,
}

/// A button: `md` radius (or `radius`), label in the headline face.
pub fn button(buf: &mut Renderer, theme: &Theme, fonts: &mut Fonts, r: Rect, label: &str, kind: Kind, radius: f32, hover: bool) {
    match kind {
        Kind::Primary => {
            let a = tok(theme, "accent");
            rrect(buf, r, radius, if hover { tok(theme, "accent_hover") } else { a });
            // BL4446 (design B2): every enabled button keeps a 1 px opaque boundary
            if !theme.hc {
                sankasi_toolkit::focus::draw_rounded_ring_rect(buf, r.0 as f32, r.1 as f32, r.2 as f32, r.3 as f32, radius, 1.0, sankasi_toolkit::standard::boundary(theme.dark));
            }
            text_center(buf, &mut fonts.headline, r, label, tok(theme, "accent_fg"));
        }
        Kind::Ghost => {
            if hover {
                rrect_a(buf, r, radius, tok(theme, "hover"), 1.0);
            }
            text_center(buf, &mut fonts.headline, r, label, tok(theme, "text_action"));
        }
        Kind::Secondary | Kind::Destructive => {
            // BL4446 (design B2): the ruled face (rest or hover) inside its 1 px opaque boundary, and its label
            use sankasi_toolkit::standard::{boundary, button_face, button_label, ButtonKind, Phase};
            let k = if kind == Kind::Secondary { ButtonKind::Secondary } else { ButtonKind::Destructive };
            let phase = if hover { Phase::Hover } else { Phase::Rest };
            stroke(buf, r, radius, boundary(theme.dark), button_face(k, phase, theme.dark));
            text_center(buf, &mut fonts.headline, r, label, button_label(k, theme.dark));
        }
    }
}

/// BL4446 (design B4): a button that cannot be used, whatever its kind: the neutral disabled face and label, no hover. Register no click for it.
pub fn button_disabled(buf: &mut Renderer, theme: &Theme, fonts: &mut Fonts, r: Rect, label: &str, radius: f32) {
    let face = sankasi_toolkit::standard::disabled_face(theme.dark);
    rrect(buf, r, radius, face);
    text_center(buf, &mut fonts.headline, r, label, sankasi_toolkit::controls::disabled_label(theme));
}

/// The 40 x 22 switch.
pub fn switch(buf: &mut Renderer, theme: &Theme, x: i32, y: i32, on: bool) {
    sankasi_toolkit::controls::draw_switch(buf, theme, x, y, if on { 1.0 } else { 0.0 }, false);
}

/// A text field: `md` radius, `border` stroke, `surface` fill; the text or the placeholder inside.
pub fn field(buf: &mut Renderer, theme: &Theme, fonts: &mut Fonts, r: Rect, value: &str, placeholder: &str, radius: f32, active: bool) {
    let border = if active { tok(theme, "accent") } else { tok(theme, "border") };
    stroke(buf, r, radius, border, tok(theme, "surface"));
    let (s, c) = if value.is_empty() { (placeholder, tok(theme, "text_muted")) } else { (value, tok(theme, "text_primary")) };
    let shown = fit(&fonts.body, s, r.2 - 24);
    text_row(buf, &mut fonts.body, r.0 + 12, r.1, r.3, &shown, c);
    if active && !value.is_empty() {
        let cx = r.0 + 12 + text_w(&fonts.body, &shown) + 1;
        fill(buf, (cx, r.1 + 8, 1, r.3 - 16), tok(theme, "text_primary"));
    }
}

/// BL4446 (design B1): the standard search field on the window material: the field fill at 80 % (88 % hovered or focused), the 1 px boundary
/// (white / ink when hovered, the accent when focused), the entered text or the placeholder in their ruled colours, at the field radius.
pub fn search_field(buf: &mut Renderer, theme: &Theme, fonts: &mut Fonts, r: Rect, value: &str, placeholder: &str, hover: bool, focused: bool) {
    let t = sankasi_toolkit::standard::field(theme.dark);
    let alpha = if hover || focused { t.fill_alpha_active } else { t.fill_alpha_rest };
    rrect_a(buf, r, 10.0, t.fill, alpha);
    let border = if focused { tok(theme, "accent") } else if hover { t.border_hover } else { t.border };
    sankasi_toolkit::focus::draw_rounded_ring_rect(buf, r.0 as f32, r.1 as f32, r.2 as f32, r.3 as f32, 10.0, 1.0, border);
    let (s, c) = if value.is_empty() { (placeholder, t.placeholder) } else { (value, t.text) };
    let shown = fit(&fonts.body, s, r.2 - 20);
    text_row(buf, &mut fonts.body, r.0 + 10, r.1, r.3, &shown, c);
}

/// A dropdown trigger: label and a chevron.
pub fn dropdown(buf: &mut Renderer, theme: &Theme, fonts: &mut Fonts, r: Rect, value: &str) {
    stroke(buf, r, 10.0, tok(theme, "border"), tok(theme, "surface"));
    text_row(buf, &mut fonts.body, r.0 + 12, r.1, r.3, value, tok(theme, "text_primary"));
    let (cx, cy) = (r.0 + r.2 - 18, r.1 + r.3 / 2);
    let c = tok(theme, "text_secondary");
    for i in 0..4 {
        fill(buf, (cx - 4 + i, cy - 1 + i, 1, 2), c);
        fill(buf, (cx + 4 - i, cy - 1 + i, 1, 2), c);
    }
}

pub fn radio(buf: &mut Renderer, theme: &Theme, cx: i32, cy: i32, on: bool) {
    aa_circle(buf, cx as f32, cy as f32, 9.0, tok(theme, "border"));
    aa_circle(buf, cx as f32, cy as f32, 8.0, tok(theme, "surface"));
    if on {
        aa_circle(buf, cx as f32, cy as f32, 5.0, tok(theme, "accent"));
    }
}

/// A line of `thick` px between two points.
pub fn line(buf: &mut Renderer, x0: f32, y0: f32, x1: f32, y1: f32, thick: f32, c: Rgb) {
    let len = ((x1 - x0).powi(2) + (y1 - y0).powi(2)).sqrt();
    let n = (len * 2.0).ceil().max(1.0) as i32;
    for i in 0..=n {
        let t = i as f32 / n as f32;
        aa_circle(buf, x0 + (x1 - x0) * t, y0 + (y1 - y0) * t, thick / 2.0, c);
    }
}

/// A ring of outer diameter `d` and stroke `stroke_w`: the `frac` (0..1) from 12 o'clock clockwise in `c`, the rest in `track`.
pub fn ring(buf: &mut Renderer, cx: f32, cy: f32, d: f32, stroke_w: f32, frac: f32, c: Rgb, track: Rgb) {
    let r = d / 2.0 - stroke_w / 2.0;
    let n = ((std::f32::consts::TAU * r) * 2.0).ceil() as i32;
    for i in 0..n {
        let t = i as f32 / n as f32;
        let a = t * std::f32::consts::TAU - std::f32::consts::FRAC_PI_2;
        let col = if t < frac { c } else { track };
        aa_circle(buf, cx + r * a.cos(), cy + r * a.sin(), stroke_w / 2.0, col);
    }
}

/// The window frame of the spec section 0: a 28 px title bar, traffic lights 12 px with 16 px gaps and 8 px left padding.
pub fn title_bar(buf: &mut Renderer, theme: &Theme, fonts: &mut Fonts, w: i32, title: &str) {
    fill(buf, (0, 0, w, 28), tok(theme, "title_bar"));
    for (i, c) in [theme.danger, theme.warn, theme.ok].iter().enumerate() {
        aa_circle(buf, (8 + 6 + i as i32 * 28) as f32, 14.0, 6.0, *c);
    }
    text_center(buf, &mut fonts.headline, (0, 0, w, 28), title, tok(theme, "text_secondary"));
}

/// The pixel at (x, y) of a frame (tests). Probes outside the frame clamp to
/// its edge so a test that walks a rect into the border fails its colour
/// assertion instead of panicking on the index (BL4659).
pub fn pixel(b: &Renderer, x: i32, y: i32) -> Rgb {
    let (w, h) = b.size_px();
    let x = x.clamp(0, w as i32 - 1) as u32;
    let y = y.clamp(0, h as i32 - 1) as u32;
    let p = b.pixels()[(y * w + x) as usize];
    [(p >> 16) as u8, (p >> 8) as u8, p as u8]
}

/// The dropdown that is open in a window: which trigger (by id) opened it, the list, and where the trigger is.
pub struct ActiveDropdown {
    pub id: String,
    pub dd: Dropdown,
    pub trigger: Rect,
}

impl ActiveDropdown {
    pub fn open(id: &str, options: Vec<String>, selected: usize, trigger: Rect, now_ms: u64) -> ActiveDropdown {
        let mut dd = Dropdown::from_strings(options, selected);
        dd.open_at(now_ms);
        ActiveDropdown { id: id.to_string(), dd, trigger }
    }
}
