//! BL10025 (owner/login-still-not-mac): the ONE layout and painter of the login window (the greeter) and the lock screen (the compositor), after the
//! macOS login window: the date over a large time at the top; the avatar, the plain name and one password capsule low on the screen; Sleep,
//! Restart, Shut Down and Switch User in a row at the bottom. Both screens take every rectangle from [`geometry`], so nothing can be drawn in one
//! place and hit in another, and the two look the same.
//!
//! Rectangles are in the units of the `w` x `h` given: the lock screen passes device px and the output scale, the greeter logical px and 1.0. The
//! painters work on a straight RGBA8 canvas in device px.

use crate::login_glass::{blend, brightness_under, cov_rr, draw_text, fill, filter_mask, font, text_mask, text_w, Rect};

pub const AVATAR: f32 = 96.0;
/// The avatar's centre, as a fraction of the height (it goes higher only where the group would run into the bottom row).
pub const AVATAR_CENTRE: f32 = 0.72;
pub const NAME_GAP: f32 = 12.0;
pub const NAME_PX: f32 = 15.0;
pub const NAME_LINE: f32 = 18.0;
pub const FIELD_GAP: f32 = 14.0;
pub const FIELD_W: f32 = 220.0;
pub const FIELD_H: f32 = 28.0;
/// The capsule's inner left padding: where the caret stands.
pub const FIELD_PAD: f32 = 12.0;
pub const FIELD_ALPHA: f32 = 0.18;
pub const FIELD_PX: f32 = 13.0;
pub const ARROW: f32 = 20.0;
pub const ARROW_MARGIN: f32 = 4.0;
/// The line under the field: "Incorrect password", the fingerprint's state, Caps Lock.
pub const STATUS_GAP: f32 = 8.0;
pub const STATUS_LINE: f32 = 18.0;
/// The bottom row: its centre above the screen's bottom edge, the icon disc, and the label under it.
pub const ROW_CENTRE: f32 = 48.0;
pub const DISC: f32 = 30.0;
pub const LABEL_PX: f32 = 13.0;
pub const LABEL_GAP: f32 = 4.0;
pub const LABEL_LINE: f32 = 16.0;
pub const ITEM_W: f32 = 84.0;
pub const ITEM_GAP: f32 = 12.0;
/// The free space kept between the status line and the bottom row, and between the clock and the avatar.
pub const CLEARANCE: f32 = 8.0;
/// How much black lies over the wallpaper.
pub const DIM: f32 = 0.32;
/// An error in the line under the field: a light red, which reads on a vivid wallpaper where the theme's danger colour does not.
pub const ERROR: [u8; 3] = [255, 205, 205];
pub const PLACEHOLDER: &str = "Enter Password";

/// One control of the bottom row.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BottomAction {
    Sleep,
    Restart,
    ShutDown,
    SwitchUser,
}

impl BottomAction {
    pub const ALL: [BottomAction; 4] = [BottomAction::Sleep, BottomAction::Restart, BottomAction::ShutDown, BottomAction::SwitchUser];

    pub fn label(self) -> &'static str {
        match self {
            BottomAction::Sleep => "Sleep",
            BottomAction::Restart => "Restart",
            BottomAction::ShutDown => "Shut Down",
            BottomAction::SwitchUser => "Switch User",
        }
    }
}

/// How the controls are filled.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Style {
    /// Translucent white over the wallpaper.
    #[default]
    Clear,
    /// Reduce transparency: the same shapes, opaque.
    Opaque,
    /// High contrast: black with a 2 px white edge, yellow on the focused control.
    HighContrast,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Clock {
    pub date_top: f32,
    pub date_px: f32,
    pub time_top: f32,
    pub time_px: f32,
    /// Where the block, its shadow included, ends.
    pub bottom: f32,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Geometry {
    /// The scale everything is drawn at: the one asked for, less only on a screen too small for the group.
    pub k: f32,
    pub clock: Clock,
    pub avatar: Rect,
    /// The name's line box (the full width of the group; the text is centred in it).
    pub name: Rect,
    pub field: Rect,
    pub arrow: Rect,
    pub status: Rect,
    pub actions: Vec<Rect>,
}

impl Geometry {
    /// The same layout in a canvas whose top left is at (-dx, -dy) of the frame.
    pub fn shifted(&self, dx: f32, dy: f32) -> Geometry {
        let m = |r: Rect| (r.0 + dx, r.1 + dy, r.2, r.3);
        let clock = Clock { date_top: self.clock.date_top + dy, time_top: self.clock.time_top + dy, bottom: self.clock.bottom + dy, ..self.clock };
        Geometry { k: self.k, clock, avatar: m(self.avatar), name: m(self.name), field: m(self.field), arrow: m(self.arrow), status: m(self.status), actions: self.actions.iter().map(|r| m(*r)).collect() }
    }
}

/// The date and time of a `h` px high frame at scale `k`: 17 and 96 px, the time never over 12 % of the height.
pub fn clock(h: f32, k: f32) -> Clock {
    let time_px = (96.0 * k).min(h * 0.12);
    let date_px = (17.0 / 96.0 * time_px).max(13.0 * k);
    let date_top = h * 0.085;
    let time_top = date_top + 1.3 * date_px - 0.10 * time_px;
    Clock { date_top, date_px, time_top, time_px, bottom: time_top + 1.06 * time_px }
}

/// Where everything goes in a `w` x `h` frame at scale `k`, with text `text` times its size (large text: 1.5) and `n` controls in the bottom row.
pub fn geometry(w: f32, h: f32, k: f32, text: f32, n: usize) -> Geometry {
    let clock = clock(h, k);
    let group = AVATAR + NAME_GAP + FIELD_GAP + STATUS_GAP + (NAME_LINE + FIELD_H + STATUS_LINE) * text;
    let row_h = DISC + LABEL_GAP + LABEL_LINE * text;
    // a screen too low for the clock, the group and the row brings the scale down; nothing is ever clipped or overlapped
    let need = group + 2.0 * CLEARANCE + ROW_CENTRE + row_h / 2.0;
    let row_w = n as f32 * ITEM_W * text + n.saturating_sub(1) as f32 * ITEM_GAP;
    let k = k.min((h - clock.bottom).max(1.0) / need).min(w / row_w.max(FIELD_W * text + 16.0)).max(0.2);
    let cx = w / 2.0;
    let row_top = h - (ROW_CENTRE + row_h / 2.0) * k;
    let top = (h * AVATAR_CENTRE - AVATAR / 2.0 * k).min(row_top - (CLEARANCE + group) * k);
    let avatar = (cx - AVATAR / 2.0 * k, top, AVATAR * k, AVATAR * k);
    let fw = FIELD_W * text * k;
    let name = (cx - fw, top + (AVATAR + NAME_GAP) * k, 2.0 * fw, NAME_LINE * text * k);
    let field = (cx - fw / 2.0, name.1 + name.3 + FIELD_GAP * k, fw, FIELD_H * text * k);
    let (a, m) = (ARROW * text * k, ARROW_MARGIN * text * k);
    let arrow = (field.0 + field.2 - m - a, field.1 + (field.3 - a) / 2.0, a, a);
    let status = (name.0, field.1 + field.3 + STATUS_GAP * k, name.2, STATUS_LINE * text * k);
    let x0 = cx - row_w * k / 2.0;
    let actions = (0..n).map(|i| (x0 + i as f32 * (ITEM_W * text + ITEM_GAP) * k, row_top, ITEM_W * text * k, row_h * k)).collect();
    Geometry { k, clock, avatar, name, field, arrow, status, actions }
}

/// The slight black over the wallpaper of an RGBA8 frame, so white text reads on it.
pub fn dim(px: &mut [u8]) {
    let m = ((1.0 - DIM) * 256.0) as u32;
    for p in px.chunks_exact_mut(4) {
        for c in &mut p[..3] {
            *c = ((*c as u32 * m) >> 8) as u8;
        }
    }
}

/// [`dim`] over a `0x00RRGGBB` canvas.
pub fn dim_argb(pixels: &mut [u32]) {
    let m = ((1.0 - DIM) * 256.0) as u32;
    for p in pixels {
        let f = |s: u32| ((((*p >> s) & 0xff) * m) >> 8) << s;
        *p = f(16) | f(8) | f(0);
    }
}

const WHITE: [f32; 3] = [255.0; 3];
const YELLOW: [f32; 3] = [255.0, 255.0, 0.0];

/// How much a bright canvas needs darkening under white ink: 0 up to a mid brightness, 1 on a (dimmed) white wallpaper.
fn glare(px: &[u8], w: u32, h: u32, r: Rect) -> f32 {
    let luma = brightness_under(px, w, h, r) * 150.0 + 95.0;
    ((luma - 110.0) / 70.0).clamp(0.0, 1.0)
}

/// A line of text with a soft shadow and nothing behind it; the shadow is deeper over a bright wallpaper.
#[allow(clippy::too_many_arguments)]
pub fn shadow_text(px: &mut [u8], w: u32, h: u32, s: &str, size: f32, weight: u16, x: f32, top: f32, c: [f32; 3]) {
    if s.is_empty() {
        return;
    }
    let tw = text_w(size, weight, s);
    let strength = 0.35 + 0.40 * glare(px, w, h, (x, top, tw, size * 1.2));
    let r = (size * 0.10).clamp(1.0, 6.0);
    let mut m = text_mask(s, size, weight, x, top, (r * 4.0).ceil() as i32 + 1);
    filter_mask(&mut m, r.ceil() as usize, true);
    filter_mask(&mut m, r.ceil() as usize, false);
    filter_mask(&mut m, r.ceil() as usize, false);
    for my in 0..m.h {
        for mx in 0..m.w {
            let a = m.a[my * m.w + mx].min(1.0) * strength;
            let (tx, ty) = (m.x0 + mx as i32, m.y0 + my as i32);
            if a > 0.004 && tx >= 0 && ty >= 0 && (tx as u32) < w && (ty as u32) < h {
                blend(px, w, tx as u32, ty as u32, [0.0; 3], a);
            }
        }
    }
    draw_text(px, w, h, s, size, weight, x, top, c, 1.0);
}

/// `s` cut with an ellipsis to fit `max` px.
pub fn fit_text(s: &str, size: f32, weight: u16, max: f32) -> String {
    if text_w(size, weight, s) <= max {
        return s.to_string();
    }
    let mut cut: Vec<char> = s.chars().collect();
    while cut.pop().is_some() {
        let t: String = cut.iter().collect::<String>().trim_end().to_string() + "\u{2026}";
        if text_w(size, weight, &t) <= max {
            return t;
        }
    }
    String::new()
}

/// A shadowed line centred in the line box `r`.
#[allow(clippy::too_many_arguments)]
pub fn text_in(px: &mut [u8], w: u32, h: u32, r: Rect, s: &str, size: f32, weight: u16, c: [f32; 3]) {
    let s = fit_text(s, size, weight, r.2);
    let tw = text_w(size, weight, &s);
    shadow_text(px, w, h, &s, size, weight, r.0 + (r.2 - tw) / 2.0, box_top(r, size, weight), c);
}

/// The top that centres the capitals of a line in `r`.
fn box_top(r: Rect, size: f32, weight: u16) -> f32 {
    r.1 + r.3 / 2.0 + size * 0.727 / 2.0 - font(size, weight).ascent()
}

/// The date (semibold) over the time (bold), white, centred.
pub fn paint_clock(px: &mut [u8], w: u32, h: u32, c: &Clock, time: &str, date: &str) {
    let cx = w as f32 / 2.0;
    for (s, size, weight, top) in [(date, c.date_px, 600, c.date_top), (time, c.time_px, 700, c.time_top)] {
        shadow_text(px, w, h, s, size, weight, cx - text_w(size, weight, s) / 2.0, top, WHITE);
    }
}

/// The name: 15 px semibold white, a soft shadow, no plate.
pub fn paint_name(px: &mut [u8], w: u32, h: u32, g: &Geometry, text: f32, name: &str) {
    text_in(px, w, h, g.name, name, NAME_PX * text * g.k, 600, WHITE);
}

/// The line under the field.
#[allow(clippy::too_many_arguments)]
pub fn paint_status(px: &mut [u8], w: u32, h: u32, g: &Geometry, text: f32, s: &str, c: [f32; 3]) {
    text_in(px, w, h, g.status, s, LABEL_PX * text * g.k, 500, c);
}

/// What the line under the field says: `message`, and that Caps Lock is on (beside an error too: it is the likeliest reason for one).
pub fn status_line(message: &str, caps_lock: bool) -> String {
    match (message.is_empty(), caps_lock) {
        (true, true) => "Caps Lock is on".into(),
        (false, true) => format!("{} \u{b7} Caps Lock is on", message.trim_end_matches('.')),
        _ => message.into(),
    }
}

/// An account's picture (straight RGBA8, as many px square as `r` is wide) cut to the disc, its edge smooth.
pub fn paint_picture(px: &mut [u8], w: u32, h: u32, r: Rect, pic: &[u8]) {
    let n = r.2.round() as u32;
    if n == 0 || pic.len() != (n * n * 4) as usize {
        return;
    }
    let rad = n as f32 / 2.0;
    let (ox, oy) = (r.0.round() as i32, r.1.round() as i32);
    for y in 0..n {
        for x in 0..n {
            let cov = (rad - (x as f32 + 0.5 - rad).hypot(y as f32 + 0.5 - rad) + 0.5).clamp(0.0, 1.0);
            let (tx, ty) = (ox + x as i32, oy + y as i32);
            if cov > 0.003 && tx >= 0 && ty >= 0 && (tx as u32) < w && (ty as u32) < h {
                let i = ((y * n + x) * 4) as usize;
                blend(px, w, tx as u32, ty as u32, [pic[i] as f32, pic[i + 1] as f32, pic[i + 2] as f32], cov * pic[i + 3] as f32 / 255.0);
            }
        }
    }
}

/// The keyboard focus of a round control: a 2 px ring a 2 px gap outside it, so it reads on any wallpaper.
pub fn paint_focus(px: &mut [u8], w: u32, h: u32, k: f32, d: Rect, style: Style) {
    let edge = if style == Style::HighContrast { YELLOW } else { WHITE };
    let (cx, cy, rr) = (d.0 + d.2 / 2.0, d.1 + d.3 / 2.0, d.2 / 2.0 + 3.0 * k);
    for y in (cy - rr - 2.0 * k).max(0.0) as u32..((cy + rr + 2.0 * k).ceil().max(0.0) as u32).min(h) {
        for x in (cx - rr - 2.0 * k).max(0.0) as u32..((cx + rr + 2.0 * k).ceil().max(0.0) as u32).min(w) {
            let a = (0.5 - (((x as f32 + 0.5 - cx).hypot(y as f32 + 0.5 - cy) - rr).abs() - k)).clamp(0.0, 1.0);
            if a > 0.003 {
                blend(px, w, x, y, edge, a);
            }
        }
    }
}

/// The initials of a name: the first letter of its first and last word.
pub fn initials(name: &str) -> String {
    let mut words = name.split_whitespace().filter_map(|s| s.chars().find(|c| c.is_alphanumeric()));
    let first = words.next();
    first.into_iter().chain(words.next_back()).flat_map(char::to_uppercase).collect()
}

/// BL10045: the soft grey of the monogram, top and bottom (#A1A1A6 to #8E8E93): the installer, the login and lock screens and Settings draw the same.
pub const MONOGRAM: ([f32; 3], [f32; 3]) = ([161.0, 161.0, 166.0], [142.0, 142.0, 147.0]);

/// The avatar of someone with no picture: a neutral grey gradient disc with the white initials.
pub fn paint_initials(px: &mut [u8], w: u32, h: u32, r: Rect, name: &str, style: Style) {
    paint_disc(px, w, h, r, style);
    paint_letters(px, w, h, r, &initials(name));
}

/// BL10045: the monogram of `name` as an `n` x `n` opaque RGBA square, grey to its corners: whoever shows it cuts the disc, as with a picture.
/// None when the name has no letter or digit (a person is drawn then).
pub fn monogram(name: &str, n: u32) -> Option<Vec<u8>> {
    let letters = initials(name);
    if letters.is_empty() || n == 0 {
        return None;
    }
    let (top, bottom) = MONOGRAM;
    let mut px: Vec<u8> = (0..n * n)
        .flat_map(|i| {
            let v = ((i / n) as f32 + 0.5) / n as f32;
            let c: [u8; 3] = std::array::from_fn(|k| (top[k] + (bottom[k] - top[k]) * v).round() as u8);
            [c[0], c[1], c[2], 255]
        })
        .collect();
    paint_letters(&mut px, n, n, (0.0, 0.0, n as f32, n as f32), &letters);
    Some(px)
}

/// The white letters of a monogram in the disc (or square) `r`.
pub fn paint_letters(px: &mut [u8], w: u32, h: u32, r: Rect, s: &str) {
    let size = r.2 * if s.chars().count() > 1 { 0.40 } else { 0.46 };
    draw_text(px, w, h, s, size, 600, r.0 + (r.2 - text_w(size, 600, s)) / 2.0, box_top(r, size, 600), WHITE, 1.0);
}

/// The avatar of the Guest session: the same disc with a person.
pub fn paint_guest(px: &mut [u8], w: u32, h: u32, r: Rect, style: Style) {
    paint_disc(px, w, h, r, style);
    crate::login_glass::guest_glyph(px, w, h, r);
}

fn paint_disc(px: &mut [u8], w: u32, h: u32, r: Rect, style: Style) {
    if style == Style::HighContrast {
        fill(px, w, h, r, r.2 / 2.0, [40.0; 3], [40.0; 3], 1.0);
    } else {
        fill(px, w, h, r, r.2 / 2.0, MONOGRAM.0, MONOGRAM.1, 1.0);
    }
}

/// What the password field shows.
#[derive(Clone, Debug, PartialEq)]
pub enum FieldText<'a> {
    /// Empty: "Enter Password", centred.
    Placeholder,
    /// So many characters typed.
    Dots(usize),
    /// The characters themselves.
    Plain(&'a str),
    /// The field takes no input and says why, centred.
    Disabled(&'a str),
}

#[derive(Clone, Copy, Debug, Default)]
pub struct FieldLook {
    pub style: Style,
    pub focused: bool,
    /// The caret is in its visible half.
    pub caret: bool,
    /// The sideways offset of the shake after a wrong password.
    pub dx: f32,
    /// Extra room at the left (the fingerprint glyph).
    pub inset: f32,
    pub arrow_hover: bool,
    /// The keyboard focus is on the arrow: it shows, with its ring, even before anything is typed.
    pub arrow_focused: bool,
}

/// The x of the first character (and of the caret of an empty field).
pub fn text_x(field: Rect, k: f32, text: f32, look: &FieldLook) -> f32 {
    field.0 + look.dx + look.inset + FIELD_PAD * text * k
}

/// The password field: ONE capsule with no stroke, its text or placeholder, the caret inside the left padding, and the submit arrow inside the right
/// end once something is typed. Returns the caret's rectangle.
pub fn paint_field(px: &mut [u8], w: u32, h: u32, g: &Geometry, text: f32, what: &FieldText, look: &FieldLook) -> Rect {
    let (k, ku) = (g.k, g.k * text);
    let f = (g.field.0 + look.dx, g.field.1, g.field.2, g.field.3);
    let a = (g.arrow.0 + look.dx, g.arrow.1, g.arrow.2, g.arrow.3);
    let rad = f.3 / 2.0;
    match look.style {
        Style::Clear => {
            // over a bright wallpaper the same one shape is darkened first, or the white text would be lost in it
            let glare = glare(px, w, h, f);
            if glare > 0.0 {
                fill(px, w, h, f, rad, [0.0; 3], [0.0; 3], 0.62 * glare);
            }
            let alpha = if matches!(what, FieldText::Disabled(_)) { FIELD_ALPHA * 0.6 } else { FIELD_ALPHA };
            fill(px, w, h, f, rad, WHITE, WHITE, alpha);
        }
        Style::Opaque => fill(px, w, h, f, rad, [92.0, 95.0, 102.0], [92.0, 95.0, 102.0], 1.0),
        Style::HighContrast => {
            let edge = if look.focused { YELLOW } else { WHITE };
            let t = 2.0 * k;
            fill(px, w, h, f, rad, edge, edge, 1.0);
            fill(px, w, h, (f.0 + t, f.1 + t, f.2 - 2.0 * t, f.3 - 2.0 * t), rad - t, [0.0; 3], [0.0; 3], 1.0);
        }
    }
    let size = FIELD_PX * ku;
    let x0 = text_x(g.field, k, text, look);
    let end = a.0 - 4.0 * ku;
    let mut caret_x = x0;
    let centred = |px: &mut [u8], s: &str, alpha: f32| {
        let s = fit_text(s, size, 400, f.2 - 2.0 * (look.inset + FIELD_PAD * ku));
        draw_text(px, w, h, &s, size, 400, f.0 + (f.2 - text_w(size, 400, &s)) / 2.0, box_top(f, size, 400), WHITE, alpha);
    };
    match what {
        FieldText::Placeholder => centred(px, PLACEHOLDER, 0.90),
        FieldText::Disabled(s) => centred(px, s, 0.90),
        FieldText::Dots(n) => {
            let (d, pitch) = (7.0 * ku, 11.0 * ku);
            // a long password shows its last characters
            let shown = (*n).min((((end - x0 - 4.0 * ku) / pitch).floor() as usize).max(1));
            for i in 0..shown {
                fill(px, w, h, (x0 + i as f32 * pitch, f.1 + (f.3 - d) / 2.0, d, d), d / 2.0, WHITE, WHITE, 1.0);
            }
            caret_x = x0 + shown as f32 * pitch;
        }
        FieldText::Plain(s) => {
            let mut s = s.to_string();
            while text_w(size, 400, &s) > end - x0 - 4.0 * ku && !s.is_empty() {
                s.remove(0);
            }
            draw_text(px, w, h, &s, size, 400, x0, box_top(f, size, 400), WHITE, 1.0);
            caret_x = x0 + text_w(size, 400, &s) + 2.0 * ku;
        }
    }
    let caret = (caret_x, f.1 + (f.3 - 16.0 * ku) / 2.0, (1.5 * ku).max(1.0), 16.0 * ku);
    if look.focused && look.caret && !matches!(what, FieldText::Disabled(_)) {
        fill(px, w, h, caret, 0.0, WHITE, WHITE, 1.0);
    }
    if look.arrow_focused || matches!(what, FieldText::Dots(n) if *n > 0) || matches!(what, FieldText::Plain(s) if !s.is_empty()) {
        fill(px, w, h, a, a.2 / 2.0, WHITE, WHITE, if look.arrow_hover { 0.55 } else { 0.35 });
        let (cx, cy, s) = (a.0 + a.2 / 2.0, a.1 + a.3 / 2.0, a.2 * 0.22);
        stroke(px, w, h, 1.6 * ku, &[[(cx - s, cy), (cx + s, cy)], [(cx + s, cy), (cx + s * 0.1, cy - s * 0.9)], [(cx + s, cy), (cx + s * 0.1, cy + s * 0.9)]]);
    }
    if look.arrow_focused {
        paint_focus(px, w, h, k * 0.6, a, look.style);
    }
    caret
}

/// White line segments of width `t`, each pixel blended once (no bright joints).
fn stroke(px: &mut [u8], w: u32, h: u32, t: f32, segs: &[[(f32, f32); 2]]) {
    let m = t + 1.0;
    let xs = || segs.iter().flatten().map(|p| p.0);
    let ys = || segs.iter().flatten().map(|p| p.1);
    let b = (xs().fold(f32::MAX, f32::min) - m, ys().fold(f32::MAX, f32::min) - m, xs().fold(f32::MIN, f32::max) + m, ys().fold(f32::MIN, f32::max) + m);
    shape(px, w, h, b, &|x, y| segs.iter().map(|s| seg(x, y, s[0], s[1])).fold(f32::MAX, f32::min) - t / 2.0);
}

/// Fill in white where the signed distance `d` (px) is negative, inside the box `b` = (left, top, right, bottom).
fn shape(px: &mut [u8], w: u32, h: u32, b: Rect, d: &dyn Fn(f32, f32) -> f32) {
    for y in b.1.floor().max(0.0) as u32..(b.3.ceil().max(0.0) as u32).min(h) {
        for x in b.0.floor().max(0.0) as u32..(b.2.ceil().max(0.0) as u32).min(w) {
            let a = (0.5 - d(x as f32 + 0.5, y as f32 + 0.5)).clamp(0.0, 1.0);
            if a > 0.003 {
                blend(px, w, x, y, WHITE, a);
            }
        }
    }
}

fn seg(x: f32, y: f32, a: (f32, f32), b: (f32, f32)) -> f32 {
    let (dx, dy) = (b.0 - a.0, b.1 - a.1);
    let t = (((x - a.0) * dx + (y - a.1) * dy) / (dx * dx + dy * dy).max(1e-6)).clamp(0.0, 1.0);
    (x - a.0 - t * dx).hypot(y - a.1 - t * dy)
}

/// The icon of a bottom control, about 16 logical px across, centred at (cx, cy); `u` is one logical px.
fn glyph(px: &mut [u8], w: u32, h: u32, what: BottomAction, cx: f32, cy: f32, u: f32) {
    let b = (cx - 10.0 * u, cy - 10.0 * u, cx + 10.0 * u, cy + 10.0 * u);
    let (r, t) = (6.2 * u, 0.85 * u);
    match what {
        BottomAction::Sleep => shape(px, w, h, b, &|x, y| {
            let (x, y) = (x - cx, y - cy);
            (x.hypot(y) - 7.0 * u).max(5.9 * u - (x - 3.6 * u).hypot(y + 2.8 * u))
        }),
        BottomAction::Restart => shape(px, w, h, b, &|x, y| {
            let (x, y) = (x - cx, y - cy);
            // a ring open at the upper right, with an arrow head at the end of the stroke, pointing clockwise
            let ring = (x.hypot(y) - r).abs() - t;
            let open = x > 0.0 && y < 0.0 && x > -y * 0.30;
            let (hx, hy) = (x - 1.8 * u, y + r);
            let head = (-hx - 1.0 * u).max(hx * 0.64 + hy.abs() * 0.77 - 1.9 * u);
            if open { head } else { ring.min(head) }
        }),
        BottomAction::ShutDown => shape(px, w, h, b, &|x, y| {
            let (x, y) = (x - cx, y - cy);
            let ring = (x.hypot(y) - r).abs() - t;
            let ring = if y < 0.0 && x.abs() < -y * 0.62 { f32::MAX } else { ring };
            ring.min(seg(x, y, (0.0, -7.2 * u), (0.0, -0.8 * u)) - t)
        }),
        BottomAction::SwitchUser => shape(px, w, h, b, &|x, y| {
            let (x, y) = (x - cx, y - cy);
            let head = x.hypot(y + 3.2 * u) - 3.2 * u;
            let body = cov_rr(x, y, (-6.0 * u, 1.4 * u, 12.0 * u, 11.0 * u), 5.0 * u).max(y - 6.6 * u);
            head.min(body)
        }),
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ActionLook {
    pub style: Style,
    pub hover: bool,
    pub pressed: bool,
    /// The keyboard focus is on it.
    pub focused: bool,
}

/// One control of the bottom row in its rect `r`: a round icon and its label under it. `label` is the control's own, or "Click again" style words.
#[allow(clippy::too_many_arguments)]
pub fn paint_action(px: &mut [u8], w: u32, h: u32, g: &Geometry, text: f32, r: Rect, what: BottomAction, label: &str, look: &ActionLook) {
    let k = g.k;
    let d = (r.0 + (r.2 - DISC * k) / 2.0, r.1, DISC * k, DISC * k);
    if look.focused {
        paint_focus(px, w, h, k, d, look.style);
    }
    match look.style {
        Style::Clear => {
            let glare = glare(px, w, h, d);
            if glare > 0.0 {
                fill(px, w, h, d, d.2 / 2.0, [0.0; 3], [0.0; 3], 0.62 * glare);
            }
            fill(px, w, h, d, d.2 / 2.0, WHITE, WHITE, if look.pressed { 0.10 } else if look.hover { 0.36 } else { 0.20 });
        }
        Style::Opaque => {
            let c = [if look.pressed { 70.0 } else if look.hover { 122.0 } else { 92.0 }; 3];
            fill(px, w, h, d, d.2 / 2.0, c, c, 1.0);
        }
        Style::HighContrast => {
            fill(px, w, h, d, d.2 / 2.0, WHITE, WHITE, 1.0);
            let t = if look.hover { 3.0 * k } else { 2.0 * k };
            fill(px, w, h, (d.0 + t, d.1 + t, d.2 - 2.0 * t, d.3 - 2.0 * t), d.2 / 2.0 - t, [0.0; 3], [0.0; 3], 1.0);
        }
    }
    glyph(px, w, h, what, d.0 + d.2 / 2.0, d.1 + d.3 / 2.0, k);
    let line = (r.0 - ITEM_GAP / 2.0 * k, r.1 + (DISC + LABEL_GAP) * k, r.2 + ITEM_GAP * k, LABEL_LINE * text * k);
    text_in(px, w, h, line, label, LABEL_PX * text * k, 500, WHITE);
}

#[cfg(test)]
mod tests {
    use super::*;

    const SIZES: [(f32, f32, f32); 9] = [
        (2880.0, 1920.0, 2.0), (1920.0, 1080.0, 1.0), (1920.0, 1080.0, 2.0), (2560.0, 1600.0, 2.0), (2560.0, 1600.0, 1.5), (1280.0, 720.0, 1.0),
        (1366.0, 768.0, 1.0), (1280.0, 600.0, 1.0), (3840.0, 2160.0, 2.0),
    ];

    fn overlaps(a: Rect, b: Rect) -> bool {
        a.0 < b.0 + b.2 && b.0 < a.0 + a.2 && a.1 < b.1 + b.3 && b.1 < a.1 + a.3
    }

    #[test]
    fn bl10025_nothing_overlaps_at_any_size_and_everything_is_on_screen() {
        for (w, h, k) in SIZES {
            for text in [1.0, 1.5] {
                let g = geometry(w, h, k, text, 4);
                let clock = (0.0, g.clock.date_top, w, g.clock.bottom - g.clock.date_top);
                let mut all = vec![("clock", clock), ("avatar", g.avatar), ("name", g.name), ("field", g.field), ("status", g.status)];
                all.extend(g.actions.iter().map(|r| ("action", *r)));
                for (i, (an, a)) in all.iter().enumerate() {
                    assert!(a.0 >= 0.0 && a.1 >= 0.0 && a.0 + a.2 <= w + 0.5 && a.1 + a.3 <= h + 0.5, "{an} is on the {w}x{h}@{k} screen (text {text}): {a:?}");
                    for (bn, b) in &all[i + 1..] {
                        assert!(!overlaps(*a, *b), "{an} {a:?} and {bn} {b:?} overlap at {w}x{h}@{k} (text {text})");
                    }
                }
            }
        }
    }

    #[test]
    fn bl10025_the_layout_is_the_rows_numbers() {
        for (w, h, k) in [(2880.0f32, 1920.0f32, 2.0f32), (1920.0, 1080.0, 1.0)] {
            let g = geometry(w, h, k, 1.0, 4);
            assert_eq!(g.k, k);
            assert!((g.avatar.1 + g.avatar.3 / 2.0 - h * 0.72).abs() < 0.01, "the avatar's centre is at 72 % of the height");
            assert_eq!(g.avatar.2, 96.0 * k);
            assert!((g.name.1 - (g.avatar.1 + g.avatar.3) - 12.0 * k).abs() < 0.01, "the name is 12 px below the avatar");
            assert!((g.field.1 - (g.name.1 + g.name.3) - 14.0 * k).abs() < 0.01, "the field is 14 px below the name");
            assert_eq!((g.field.2, g.field.3), (220.0 * k, 28.0 * k));
            let row = g.actions[0];
            assert!((h - (row.1 + row.3 / 2.0) - 48.0 * k).abs() < 0.01, "the bottom row's centre is 48 px above the bottom");
            assert!((g.actions[0].0 + g.actions[3].0 + g.actions[3].2 - w).abs() < 0.01, "the row is centred");
        }
    }

    #[test]
    fn bl10025_initials_are_the_first_and_last_words() {
        assert_eq!(initials("ciyora"), "C");
        assert_eq!(initials("Ada King Lovelace"), "AL");
        assert_eq!(initials(""), "");
    }

    #[test]
    fn bl10025_the_field_is_one_capsule_with_no_border() {
        let (w, h) = (400u32, 200u32);
        let mut g = geometry(1920.0, 1080.0, 1.0, 1.0, 4);
        g.field = (90.0, 80.0, 220.0, 28.0);
        g.arrow = (286.0, 84.0, 20.0, 20.0);
        let mut px = [60u8, 80, 100, 255].repeat((w * h) as usize);
        paint_field(&mut px, w, h, &g, 1.0, &FieldText::Placeholder, &FieldLook { focused: true, caret: true, ..Default::default() });
        // down a column clear of the caret and the placeholder: the wallpaper, one step to the fill, one step back
        let at = |x: u32, y: u32| px[((y * w + x) * 4) as usize];
        let col: Vec<u8> = (60..130).map(|y| at(120, y)).collect();
        let steps = col.windows(2).filter(|p| p[0] != p[1]).count();
        assert_eq!(steps, 2, "two edges and no line inside or outside them: {col:?}");
        assert_eq!(at(120, 94), (60.0f32 * 0.78 + 255.0 * 0.22).round() as u8, "white at 0.22");
        assert_eq!(at(102, 94), 255, "the caret is inside the left padding");
    }
}
