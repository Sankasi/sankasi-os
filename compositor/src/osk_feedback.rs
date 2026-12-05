//! BL2694: what a key press of the on-screen keyboard shows. A press shows a preview of the key 1.5 times its size above the key (it goes
//! when the finger lifts); a long press (500 ms) on a letter with accented forms opens a menu of them above the key; lifting inside the menu
//! picks the form under the finger and inserts it, lifting outside it picks nothing. The geometry and the sequence are plain code over
//! rectangles (x, y, w, h in output pixels) and `Instant`s, so a test plays a touch against it; the keyboard window draws what it says.
use std::time::{Duration, Instant};

pub type Rect = (f32, f32, f32, f32);

/// How long a finger rests on a letter before its accent menu opens.
pub const LONG_PRESS: Duration = Duration::from_millis(500);
/// The preview is this many times the key's size.
pub const PREVIEW_SCALE: f32 = 1.5;
/// Between the key's top edge and the preview's (and the menu's) bottom edge.
pub const GAP: f32 = 4.0;

/// The accented forms of a letter, most common first (empty when it has none).
pub fn accents(letter: char) -> Vec<String> {
    let lower: &[&str] = match letter.to_lowercase().next().unwrap_or(letter) {
        'a' => &["\u{e0}", "\u{e1}", "\u{e2}", "\u{e4}", "\u{e3}", "\u{e5}", "\u{e6}"],
        'e' => &["\u{e9}", "\u{e8}", "\u{ea}", "\u{eb}", "\u{113}"],
        'i' => &["\u{ed}", "\u{ec}", "\u{ee}", "\u{ef}"],
        'o' => &["\u{f3}", "\u{f2}", "\u{f4}", "\u{f6}", "\u{f5}", "\u{f8}"],
        'u' => &["\u{fa}", "\u{f9}", "\u{fb}", "\u{fc}"],
        'c' => &["\u{e7}", "\u{107}", "\u{10d}"],
        'n' => &["\u{f1}", "\u{144}"],
        's' => &["\u{15b}", "\u{161}", "\u{df}"],
        'y' => &["\u{fd}", "\u{ff}"],
        'z' => &["\u{17e}", "\u{17a}", "\u{17c}"],
        'l' => &["\u{142}"],
        _ => &[],
    };
    lower.iter().map(|s| if letter.is_uppercase() { s.to_uppercase() } else { s.to_string() }).collect()
}

/// BL2692: the on-screen keyboard key size for a given accessibility text
/// scale. 100 % (scale 1.0) → 44 px, 120 % → 52 px, 150 % → 64 px; the
/// touch target is always at least 44 px regardless of visual size.
pub fn scaled_key_size(text_scale: f32) -> u32 {
    let s = text_scale.clamp(0.8, 1.8);
    // Linear interpolation between spec points: 1.0→44, 1.2→52, 1.5→64.
    let size = if s <= 1.0 {
        44.0
    } else if s <= 1.2 {
        44.0 + (s - 1.0) / 0.2 * 8.0
    } else if s <= 1.5 {
        52.0 + (s - 1.2) / 0.3 * 12.0
    } else {
        64.0 + (s - 1.5) / 0.3 * 8.0 // extrapolate gently above 1.5
    };
    (size.round() as u32).max(44) // touch target minimum
}

/// The preview of `key`: 1.5 times its size, centred over it, its bottom `GAP` above the key, kept inside the viewport.
pub fn preview_rect(key: Rect, viewport: (f32, f32)) -> Rect {
    let (w, h) = (key.2 * PREVIEW_SCALE, key.3 * PREVIEW_SCALE);
    let x = (key.0 + key.2 / 2.0 - w / 2.0).clamp(0.0, (viewport.0 - w).max(0.0));
    let y = (key.1 - GAP - h).max(0.0);
    (x, y, w, h)
}

/// The accent menu of `n` forms: one cell of the key's size each, in a row centred over the key, its bottom `GAP` above the key, inside the viewport.
pub fn menu_rect(key: Rect, n: usize, viewport: (f32, f32)) -> Rect {
    let w = key.2 * n as f32;
    let x = (key.0 + key.2 / 2.0 - w / 2.0).clamp(0.0, (viewport.0 - w).max(0.0));
    (x, (key.1 - GAP - key.3).max(0.0), w, key.3)
}

fn inside(r: Rect, x: f32, y: f32) -> bool {
    x >= r.0 && x < r.0 + r.2 && y >= r.1 && y < r.1 + r.3
}

/// What the finger lifting does.
#[derive(Debug, PartialEq, Eq)]
pub enum Out {
    /// the plain key (a tap): the keyboard types it as it does
    Key(char),
    /// an accented form was picked: insert exactly this text
    Insert(String),
    /// the menu was open and the finger lifted outside it: nothing
    Nothing,
}

#[derive(Debug)]
pub struct Menu {
    pub rect: Rect,
    pub forms: Vec<String>,
    /// the form under the finger (the one a lift would pick)
    pub hot: Option<usize>,
}

#[derive(Debug)]
pub struct Press {
    pub letter: char,
    pub key: Rect,
    pub at: Instant,
    pub menu: Option<Menu>,
}

#[derive(Debug, Default)]
pub struct Feedback {
    pub press: Option<Press>,
    viewport: (f32, f32),
}

impl Feedback {
    pub fn new(viewport: (f32, f32)) -> Feedback {
        Feedback { press: None, viewport }
    }

    /// BL3561: the output's logical size, set when the keyboard shows so the
    /// preview and the accent menu stay inside the screen.
    pub fn set_viewport(&mut self, viewport: (f32, f32)) {
        self.viewport = viewport;
    }

    /// A finger went down on `key` (a letter): the preview shows at once.
    pub fn down(&mut self, letter: char, key: Rect, now: Instant) {
        self.press = Some(Press { letter, key, at: now, menu: None });
    }

    /// The preview now, when a key is down and no menu replaces it.
    pub fn preview(&self) -> Option<Rect> {
        self.press.as_ref().filter(|p| p.menu.is_none()).map(|p| preview_rect(p.key, self.viewport))
    }

    /// Time passes: a finger that has rested on a letter with accents opens the menu. Returns whether it did.
    pub fn tick(&mut self, now: Instant) -> bool {
        let Some(p) = self.press.as_mut() else { return false };
        if p.menu.is_some() || now.duration_since(p.at) < LONG_PRESS {
            return false;
        }
        let forms = accents(p.letter);
        if forms.is_empty() {
            return false;
        }
        p.menu = Some(Menu { rect: menu_rect(p.key, forms.len(), self.viewport), forms, hot: None });
        true
    }

    /// The finger moved to (x, y): the form under it is the hot one.
    pub fn moved(&mut self, x: f32, y: f32) {
        let Some(m) = self.press.as_mut().and_then(|p| p.menu.as_mut()) else { return };
        m.hot = inside(m.rect, x, y).then(|| (((x - m.rect.0) / (m.rect.2 / m.forms.len() as f32)) as usize).min(m.forms.len() - 1));
    }

    /// The finger lifted at (x, y): the preview and the menu go; a lift inside the menu picks that form.
    pub fn up(&mut self, x: f32, y: f32) -> Option<Out> {
        let p = self.press.take()?;
        Some(match p.menu {
            None => Out::Key(p.letter),
            Some(m) if inside(m.rect, x, y) => {
                let i = (((x - m.rect.0) / (m.rect.2 / m.forms.len() as f32)) as usize).min(m.forms.len() - 1);
                Out::Insert(m.forms[i].clone())
            }
            Some(_) => Out::Nothing,
        })
    }
}

// ---------------------------------------------------------------------------
// BL3561: draw the key press preview and accent menu overlay onto the
// compositor's pixel buffer during frame composition.
// ---------------------------------------------------------------------------

/// Draw the OSK feedback overlay (key preview and/or accent menu) onto `pixels`.
/// `pw`/`ph` are the output dimensions in pixels; `scale` is the output scale factor.
/// The overlay is drawn in screen-space coordinates relative to `osk_origin` (the
/// top-left corner of the OSK popup surface in output pixels).
pub fn draw(
    pixels: &mut [u8],
    pw: u32,
    ph: u32,
    _scale: u32,
    feedback: &Feedback,
    osk_origin: (f32, f32),
    _now: Instant,
) {
    let Some(press) = &feedback.press else { return };
    // Accent menu takes priority over preview when open.
    if let Some(menu) = &press.menu {
        let cell_w = menu.rect.2 / menu.forms.len() as f32;
        for (i, _form) in menu.forms.iter().enumerate() {
            let cx = osk_origin.0 + menu.rect.0 + i as f32 * cell_w;
            let cy = osk_origin.1 + menu.rect.1;
            let cw = cell_w;
            let ch = menu.rect.3;
            fill_rect(pixels, pw, ph, cx, cy, cw, ch, [255, 255, 255], 0.85);
            fill_rect(pixels, pw, ph, cx, cy, cw, 1.0, [200, 200, 200], 1.0);
            fill_rect(pixels, pw, ph, cx, cy + ch - 1.0, cw, 1.0, [200, 200, 200], 1.0);
            fill_rect(pixels, pw, ph, cx, cy, 1.0, ch, [200, 200, 200], 1.0);
            fill_rect(pixels, pw, ph, cx + cw - 1.0, cy, 1.0, ch, [200, 200, 200], 1.0);
        }
    } else {
        let preview = preview_rect(press.key, feedback.viewport);
        let px = osk_origin.0 + preview.0;
        let py = osk_origin.1 + preview.1;
        fill_rect(pixels, pw, ph, px, py, preview.2, preview.3, [255, 255, 255], 0.9);
        fill_rect(pixels, pw, ph, px, py, preview.2, 1.0, [180, 180, 180], 1.0);
        fill_rect(pixels, pw, ph, px, py + preview.3 - 1.0, preview.2, 1.0, [180, 180, 180], 1.0);
        fill_rect(pixels, pw, ph, px, py, 1.0, preview.3, [180, 180, 180], 1.0);
        fill_rect(pixels, pw, ph, px + preview.2 - 1.0, py, 1.0, preview.3, [180, 180, 180], 1.0);
    }
}

/// Fill a rectangle in the RGBA byte pixel buffer with a solid colour and alpha.
fn fill_rect(
    pixels: &mut [u8],
    pw: u32,
    ph: u32,
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    rgb: [u8; 3],
    alpha: f32,
) {
    let x0 = (x.round() as u32).min(pw);
    let y0 = (y.round() as u32).min(ph);
    let x1 = ((x + w).round() as u32).min(pw);
    let y1 = ((y + h).round() as u32).min(ph);
    let a = (alpha.clamp(0.0, 1.0) * 255.0) as u8;
    for row in y0..y1 {
        let offset = (row * pw * 4) as usize;
        for col in x0..x1 {
            let idx = offset + (col as usize) * 4;
            if idx + 3 < pixels.len() {
                pixels[idx] = rgb[0];
                pixels[idx + 1] = rgb[1];
                pixels[idx + 2] = rgb[2];
                pixels[idx + 3] = a;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const VP: (f32, f32) = (1280.0, 800.0);
    const E: Rect = (400.0, 700.0, 44.0, 44.0);

    #[test]
    fn the_preview_is_one_and_a_half_times_the_key_centred_above_it_and_kept_on_screen() {
        let p = preview_rect(E, VP);
        assert_eq!((p.2, p.3), (66.0, 66.0), "1.5 x 44");
        assert_eq!(p.0 + p.2 / 2.0, 400.0 + 22.0, "centred over the key");
        assert_eq!(p.1 + p.3 + GAP, 700.0, "its bottom edge sits above the key");
        let at_left = preview_rect((0.0, 700.0, 44.0, 44.0), VP);
        assert_eq!(at_left.0, 0.0, "kept inside the left edge");
        let at_right = preview_rect((1236.0, 700.0, 44.0, 44.0), VP);
        assert_eq!(at_right.0 + at_right.2, 1280.0);
        let at_top = preview_rect((400.0, 20.0, 44.0, 44.0), VP);
        assert_eq!(at_top.1, 0.0, "no room above: it stays on the screen");
    }

    #[test]
    fn a_press_shows_the_preview_and_lifting_removes_it_and_types_the_key() {
        let t0 = Instant::now();
        let mut f = Feedback::new(VP);
        f.down('t', E, t0);
        assert_eq!(f.preview(), Some(preview_rect(E, VP)));
        assert!(!f.tick(t0 + Duration::from_millis(600)), "t has no accents: no menu");
        assert_eq!(f.up(420.0, 720.0), Some(Out::Key('t')));
        assert_eq!(f.preview(), None, "gone on release");
    }

    #[test]
    fn a_long_press_on_e_opens_the_accent_menu_and_lifting_on_e_circumflex_inserts_it() {
        let t0 = Instant::now();
        let mut f = Feedback::new(VP);
        f.down('e', E, t0);
        assert!(!f.tick(t0 + Duration::from_millis(499)), "not before 500 ms");
        assert!(f.tick(t0 + Duration::from_millis(500)));
        assert_eq!(f.preview(), None, "the menu replaces the preview");
        let m = f.press.as_ref().unwrap().menu.as_ref().unwrap();
        assert_eq!(&m.forms[..3], ["\u{e9}", "\u{e8}", "\u{ea}"], "e, grave and circumflex lead");
        let rect = m.rect;
        assert_eq!((rect.2, rect.3), (44.0 * m.forms.len() as f32, 44.0), "a cell of the key's size each");
        // the finger slides to the third cell
        let x = rect.0 + 44.0 * 2.5;
        f.moved(x, rect.1 + 20.0);
        assert_eq!(f.press.as_ref().unwrap().menu.as_ref().unwrap().hot, Some(2));
        assert_eq!(f.up(x, rect.1 + 20.0), Some(Out::Insert("\u{ea}".into())), "the character inserted is e circumflex");
        assert!(f.press.is_none());
    }

    #[test]
    fn lifting_outside_the_menu_picks_nothing_and_capitals_have_capital_forms() {
        let t0 = Instant::now();
        let mut f = Feedback::new(VP);
        f.down('e', E, t0);
        f.tick(t0 + LONG_PRESS);
        assert_eq!(f.up(10.0, 10.0), Some(Out::Nothing));
        assert_eq!(&accents('E')[..3], ["\u{c9}", "\u{c8}", "\u{ca}"]);
        assert!(accents('t').is_empty() && accents('1').is_empty());
        // the menu is kept on the screen near an edge
        let r = menu_rect((1236.0, 700.0, 44.0, 44.0), 5, VP);
        assert_eq!(r.0 + r.2, 1280.0);
    }

    // ── BL2692: key size scales with accessibility large-text setting ──

    /// BL2692: at 100 % (scale 1.0) the key size is exactly 44 px.
    #[test]
    fn bl2692_key_size_at_100_percent_is_44px() {
        assert_eq!(scaled_key_size(1.0), 44);
    }

    /// BL2692: at 120 % (scale 1.2) the key size is exactly 52 px.
    #[test]
    fn bl2692_key_size_at_120_percent_is_52px() {
        assert_eq!(scaled_key_size(1.2), 52);
    }

    /// BL2692: at 150 % (scale 1.5) the key size is exactly 64 px.
    #[test]
    fn bl2692_key_size_at_150_percent_is_64px() {
        assert_eq!(scaled_key_size(1.5), 64);
    }

    /// BL2692: the touch target is always at least 44 px regardless of
    /// visual scale — even a sub-1.0 scale cannot shrink below 44 px.
    #[test]
    fn bl2692_touch_target_minimum_is_44px() {
        assert_eq!(scaled_key_size(0.8), 44, "below 1.0 must still be ≥44");
        assert_eq!(scaled_key_size(0.5), 44, "far below 1.0 must still be ≥44");
        assert!(scaled_key_size(1.0) >= 44);
        assert!(scaled_key_size(1.2) >= 44);
        assert!(scaled_key_size(1.5) >= 44);
        assert!(scaled_key_size(1.8) >= 44);
    }

    /// BL2692: preview and menu rects scale proportionally with the key
    /// size so the keyboard panel fits within the viewport without clipping.
    #[test]
    fn bl2692_preview_and_menu_scale_with_key_size() {
        for &scale in &[1.0f32, 1.2, 1.5] {
            let ks = scaled_key_size(scale) as f32;
            let key: Rect = (400.0, 700.0, ks, ks);
            let p = preview_rect(key, VP);
            // Preview is 1.5× the key size.
            assert!(
                (p.2 - ks * 1.5).abs() < 1.0 && (p.3 - ks * 1.5).abs() < 1.0,
                "BL2692: preview at scale {scale} must be 1.5×{ks}, got {}×{}",
                p.2, p.3
            );
            // Preview stays inside the viewport.
            assert!(p.0 >= 0.0 && p.0 + p.2 <= VP.0, "preview x in viewport at scale {scale}");
            assert!(p.1 >= 0.0 && p.1 + p.3 <= VP.1, "preview y in viewport at scale {scale}");

            let m = menu_rect(key, 5, VP);
            // Menu cell width equals key size; total width is n × key size.
            assert!(
                (m.2 - ks * 5.0).abs() < 1.0,
                "BL2692: menu width at scale {scale} must be 5×{ks}, got {}",
                m.2
            );
            assert!(
                (m.3 - ks).abs() < 1.0,
                "BL2692: menu height at scale {scale} must be {ks}, got {}",
                m.3
            );
            // Menu stays inside the viewport.
            assert!(m.0 >= 0.0 && m.0 + m.2 <= VP.0, "menu x in viewport at scale {scale}");
            assert!(m.1 >= 0.0, "menu y non-negative at scale {scale}");
        }
    }
}
