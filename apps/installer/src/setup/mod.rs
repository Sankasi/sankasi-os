//! BL10045: the installer's look, in the manner of a Mac's Setup Assistant: the Sankasi ribbon, dimmed and blurred, behind one solid card of
//! 820 x 580 pt. At the top of the card a 56 pt glyph, a title and one sentence; one task under them; at the bottom Back, the eight dots and the one
//! accent button. Every control is the shared toolkit's. Solid surfaces only: no glass.
use crate::interact::{self, Hit};
use crate::state::{InstallerState, Step};
use sankasi_toolkit::controls::{aa_circle, aa_round_rect};
use sankasi_toolkit::interaction::{self, ButtonRole};
use sankasi_toolkit::render::Renderer;
use sankasi_toolkit::text::{draw_text_baseline, FontCache};
use sankasi_ui::theme::{Rgb, Theme};
use std::cell::RefCell;
use std::collections::HashMap;

/// An icon of the Sankasi set, by folder and name.
macro_rules! icon_svg {
    ($p:literal) => {
        include_str!(concat!("../../../../design/icon-theme/Sankasi/scalable/", $p, "-symbolic.svg"))
    };
}

mod access;
mod avatar;
mod avatar_sheet;
mod flow;
mod look;
mod manual;
mod pages;
mod sheets;
pub use access::{activate, tree};
pub use avatar::{picture as account_picture, Choice as AvatarChoice};
pub use avatar_sheet::{busy as avatar_busy, Sheet as AvatarSheet};
pub use flow::{files_need, Pointer};
pub use pages::size_words;
pub mod render_all;
#[cfg(test)]
mod flow_tests;
#[cfg(test)]
mod tests;

pub type Rect = (i32, i32, i32, i32);

pub const CARD_W: i32 = 820;
pub const CARD_H: i32 = 580;
pub const CARD_R: f32 = 16.0;
pub const MARGIN: i32 = 32;
pub const GLYPH: i32 = 56;
/// The least a finger needs: every row and button answers on this much.
pub const TOUCH: i32 = 44;
pub const BUTTON_H: i32 = 32;
pub const FIELD_H: i32 = 36;
/// The pages; the last one, Done, is after the steps.
pub const PAGES: usize = 9;

/// The pages, in the order a person sees them.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Page {
    Welcome,
    Region,
    Network,
    Disk,
    Account,
    Look,
    Review,
    Installing,
    Done,
}

impl Page {
    pub const ALL: [Page; PAGES] = [Page::Welcome, Page::Region, Page::Network, Page::Disk, Page::Account, Page::Look, Page::Review, Page::Installing, Page::Done];

    pub fn index(self) -> usize {
        Self::ALL.iter().position(|p| *p == self).unwrap_or(0)
    }

    /// The page that shows `step`; the sheets and the advanced screens belong to the page they open from.
    pub fn of(step: Step) -> Page {
        match step {
            Step::Intro | Step::Welcome => Page::Welcome,
            Step::KeyboardLayout | Step::Timezone => Page::Region,
            Step::Network => Page::Network,
            Step::DiskSelect | Step::PartitionMode | Step::InstallAlongside | Step::ManualPartition | Step::ConfirmManual => Page::Disk,
            Step::UserSetup | Step::Privacy => Page::Account,
            Step::Look => Page::Look,
            Step::Summary | Step::LuksPassphrase | Step::ConfirmErase => Page::Review,
            Step::Progress => Page::Installing,
            Step::Done => Page::Done,
        }
    }

    fn slug(self) -> &'static str {
        match self {
            Page::Welcome => "01-welcome",
            Page::Region => "02-keyboard-region",
            Page::Network => "03-wifi",
            Page::Disk => "04-where-to-install",
            Page::Review => "05-review",
            Page::Account => "06-create-account",
            Page::Look => "06b-choose-look",
            Page::Installing => "07-installing",
            Page::Done => "08-done",
        }
    }

    /// The title and the one sentence under it.
    pub fn copy(self) -> (&'static str, &'static str) {
        match self {
            Page::Welcome => ("Welcome to Sankasi", "Choose your language to get started."),
            Page::Region => ("Keyboard & Region", "These were set from your language. Change them if they are not right."),
            Page::Network => ("Connect to Wi-Fi", "Choose your network. Sankasi remembers it after it is installed."),
            Page::Disk => ("Choose an installation disk", "Nothing on it changes until you review your choices and install."),
            Page::Review => ("Review your installation", "This is what happens when you choose Install."),
            Page::Look => ("Choose your look", "You can change it at any time in Settings."),
            Page::Account => ("Create your account", "Use this account to log in and approve changes on this computer."),
            Page::Installing => ("Installing Sankasi", "Keep the computer plugged in. It restarts when you are ready."),
            Page::Done => ("Sankasi is installed", "Remove the USB drive, then restart to start using your computer."),
        }
    }

    /// The glyph (an icon of the Sankasi set) and the colour of its tile; Welcome shows the logo and Done a check.
    fn glyph(self) -> Option<(&'static str, Rgb)> {
        macro_rules! icon {
            ($p:literal) => {
                include_str!(concat!("../../../../design/icon-theme/Sankasi/scalable/", $p, "-symbolic.svg"))
            };
        }
        Some(match self {
            Page::Region => (icon!("devices/input-keyboard"), [0x6E, 0x6E, 0x73]),
            Page::Network => (icon!("status/wifi"), [0x1F, 0x8A, 0xC0]),
            Page::Disk => (icon!("devices/drive-harddisk"), [0x5B, 0x62, 0x70]),
            Page::Review => (icon!("actions/clipboard"), [0x5E, 0x5C, 0xC9]),
            Page::Account => (icon!("categories/user"), [0x2E, 0x8B, 0x57]),
            Page::Look => (icon!("categories/appearance"), [0xB0, 0x52, 0x9A]),
            Page::Installing => (icon!("places/download"), [0x2F, 0x6F, 0xD0]),
            _ => return None,
        })
    }
}

/// BL10045: the appearance of the new account, and of the installer once it is picked.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Look {
    Light,
    Dark,
    /// Light from 7 in the morning to 7 in the evening.
    Auto,
}

impl Look {
    pub const ALL: [Look; 3] = [Look::Light, Look::Dark, Look::Auto];
    pub fn label(self) -> &'static str {
        match self {
            Look::Light => "Light",
            Look::Dark => "Dark",
            Look::Auto => "Auto",
        }
    }
    /// Whether the installer is dark at `hour` (0 to 23).
    pub fn dark(self, hour: u32) -> bool {
        match self {
            Look::Light => false,
            Look::Dark => true,
            Look::Auto => !(7..19).contains(&hour),
        }
    }
}

/// The hour now in the time zone that was chosen: the live system's own clock is in UTC.
pub fn hour(s: &InstallerState) -> u32 {
    use chrono::Timelike;
    let now = chrono::Utc::now();
    s.user.timezone.parse::<chrono_tz::Tz>().map_or_else(|_| chrono::Local::now().hour(), |z| now.with_timezone(&z).hour())
}

/// Where the parts of the card are, for a window `w` x `h`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Geometry {
    pub card: Rect,
    pub glyph: Rect,
    /// The title's and the subtitle's lines (their top and height).
    pub title: (i32, i32),
    pub subtitle: (i32, i32),
    /// The room for the page's task: between the subtitle and the bottom bar, inside the margins.
    pub body: Rect,
    pub back: Rect,
    pub primary: Rect,
    /// The middle of the bar, where "Step n of 8" stands.
    pub step_y: i32,
}

/// The geometry of `page`: the last one has a big check, and stands lower on the card.
pub fn geometry_of(page: Page, w: i32, h: i32) -> Geometry {
    let mut g = geometry(w, h);
    if page == Page::Done {
        const BIG: i32 = 96;
        let down = 32;
        g.glyph = (g.card.0 + (g.card.2 - BIG) / 2, g.card.1 + 24 + down, BIG, BIG);
        let by = down + BIG - GLYPH + 8;
        g.title.0 += by;
        g.subtitle.0 += by;
        g.body.1 += by;
        g.body.3 -= by;
    }
    g
}

pub fn geometry(w: i32, h: i32) -> Geometry {
    let (cw, ch) = (CARD_W.min(w - 32), CARD_H.min(h - 32));
    let (x, y) = ((w - cw) / 2, (h - ch) / 2);
    let bar = y + ch - 24 - BUTTON_H;
    let (title, subtitle) = ((y + 24 + GLYPH + 6, 36), (y + 24 + GLYPH + 6 + 36, 22));
    let top = subtitle.0 + subtitle.1 + 16;
    Geometry {
        card: (x, y, cw, ch),
        glyph: (x + (cw - GLYPH) / 2, y + 24, GLYPH, GLYPH),
        title,
        subtitle,
        body: (x + MARGIN, top, cw - 2 * MARGIN, bar - 24 - top),
        back: (x + MARGIN, bar, 96, BUTTON_H),
        primary: (x + cw - MARGIN - 128, bar, 128, BUTTON_H),
        step_y: bar + BUTTON_H / 2,
    }
}

/// The card's theme: the session's accent on the card's own neutral surfaces (white, or #1E1E1E), so that every shared control sits on it.
pub fn card_theme(theme: &Theme) -> Theme {
    let mut t = theme.clone();
    let set = |t: &mut Theme, name: &str, c: Rgb| {
        t.x.insert(name.to_string(), c);
    };
    let (card, raised, line, hover, selected, fg, quiet, faint, field) = if t.dark {
        ([0x1E, 0x1E, 0x1E], [0x2A, 0x2A, 0x2C], [0x3D, 0x3D, 0x40], [0x34, 0x34, 0x37], [0x2B, 0x3A, 0x52], [0xF5, 0xF5, 0xF7], [0xB2, 0xB2, 0xB8], [0x8E, 0x8E, 0x93], [0x2C, 0x2C, 0x2E])
    } else {
        ([0xFF, 0xFF, 0xFF], [0xF6, 0xF6, 0xF8], [0xDA, 0xDA, 0xDF], [0xEE, 0xEE, 0xF1], [0xE3, 0xED, 0xFB], [0x1D, 0x1D, 0x1F], [0x5F, 0x5F, 0x66], [0x73, 0x73, 0x7A], [0xFE, 0xFE, 0xFE])
    };
    if !t.hc {
        (t.bg, t.panel, t.fg, t.mut_, t.line, t.hover) = (card, card, fg, quiet, line, hover);
        for (n, c) in [("raised", raised), ("border", line), ("selected", selected), ("text_secondary", quiet), ("text_tertiary", faint), ("input", field)] {
            set(&mut t, n, c);
        }
    }
    t
}

/// The card's theme for a text field: its boundary shows at 3:1 on the card, as a control's must.
pub fn field_theme(t: &Theme) -> Theme {
    let mut f = t.clone();
    if !f.hc {
        f.x.insert("border".into(), if t.dark { [0x80, 0x80, 0x8A] } else { [0x85, 0x85, 0x8C] });
    }
    f
}

pub fn secondary(t: &Theme) -> Rgb {
    t.token("text_secondary").unwrap_or(t.mut_)
}

pub fn tertiary(t: &Theme) -> Rgb {
    t.token("text_tertiary").unwrap_or(t.mut_)
}

/// Red words on the card: what cannot be undone.
pub fn red(t: &Theme) -> Rgb {
    if t.dark { [0xFF, 0x69, 0x61] } else { [0xC7, 0x2A, 0x22] }
}

pub fn green(t: &Theme) -> Rgb {
    if t.dark { [0x32, 0xD0, 0x5A] } else { [0x1E, 0x8E, 0x3E] }
}

pub fn amber(t: &Theme) -> Rgb {
    if t.dark { [0xFF, 0xB3, 0x40] } else { [0xB2, 0x5F, 0x00] }
}

thread_local! {
    static FONTS: RefCell<HashMap<(u32, u16), FontCache>> = RefCell::new(HashMap::new());
    static ICONS: RefCell<HashMap<(usize, i32, u32, Rgb), sankasi_toolkit::icons::IconBitmap>> = RefCell::new(HashMap::new());
    static BACKDROP: RefCell<Option<((bool, u32, u32, Rect), Vec<u32>)>> = const { RefCell::new(None) };
}

/// Run `f` with the UI font at `size` pt and `weight`.
pub fn with_font<R>(size: f32, weight: u16, f: impl FnOnce(&mut FontCache) -> R) -> R {
    FONTS.with(|c| f(c.borrow_mut().entry((size.to_bits(), weight)).or_insert_with(|| FontCache::with_weight(size, weight))))
}

pub fn measure(text: &str, size: f32, weight: u16) -> i32 {
    with_font(size, weight, |f| f.measure(text).ceil() as i32)
}

/// `text`, cut with an ellipsis where it is wider than `w`.
pub fn fit(text: &str, size: f32, weight: u16, w: i32) -> String {
    if measure(text, size, weight) <= w {
        return text.to_string();
    }
    let mut cut: Vec<char> = text.chars().collect();
    while cut.pop().is_some() {
        let shown = format!("{}\u{2026}", cut.iter().collect::<String>().trim_end());
        if measure(&shown, size, weight) <= w {
            return shown;
        }
    }
    String::new()
}

/// One line of text centred in the height of `r`: at its left, centre (0) or right, cut to its width.
pub fn line_in(buf: &mut Renderer, r: Rect, text: &str, size: f32, weight: u16, ink: Rgb, align: i32) {
    let shown = fit(text, size, weight, r.2);
    let w = measure(&shown, size, weight);
    let x = match align {
        0 => r.0 + (r.2 - w) / 2,
        1 => r.0 + r.2 - w,
        _ => r.0,
    };
    with_font(size, weight, |f| {
        let base = r.1 + (r.3 - f.line_height().round() as i32) / 2 + f.ascent().round() as i32;
        draw_text_baseline(buf, f, x, base, &shown, ink);
    });
    interact::record_label(text);
}

pub fn left(buf: &mut Renderer, r: Rect, text: &str, size: f32, weight: u16, ink: Rgb) {
    line_in(buf, r, text, size, weight, ink, -1);
}

pub fn centred(buf: &mut Renderer, r: Rect, text: &str, size: f32, weight: u16, ink: Rgb) {
    line_in(buf, r, text, size, weight, ink, 0);
}

/// `text` wrapped to the width of `r`, `line` px to the line; returns the height used.
pub fn paragraph(buf: &mut Renderer, r: Rect, text: &str, size: f32, weight: u16, ink: Rgb, line: i32, align: i32) -> i32 {
    let lines = with_font(size, weight, |f| crate::look::wrap_text(f, text, r.2 as f32));
    for (i, l) in lines.iter().enumerate() {
        line_in(buf, (r.0, r.1 + i as i32 * line, r.2, line), l, size, weight, ink, align);
    }
    lines.len() as i32 * line
}

/// An icon of the Sankasi set (its SVG) `px` pt wide, in `ink`.
pub fn icon(buf: &mut Renderer, svg: &'static str, x: i32, y: i32, px: i32, ink: Rgb) {
    let k = buf.scale_f().ceil().max(1.0) as u32;
    ICONS.with(|c| {
        let mut c = c.borrow_mut();
        let key = (svg.as_ptr() as usize, px, k, ink);
        if !c.contains_key(&key) {
            let Some(b) = sankasi_toolkit::icon_theme::render_svg_data(svg.as_bytes(), px as u32, k, ink) else { return };
            c.insert(key, b);
        }
        sankasi_toolkit::icons::blit_icon(buf, &c[&key], x, y);
    });
}

/// A solid box with a hairline edge; `edge` is the edge's colour and width.
pub fn boxed(buf: &mut Renderer, r: Rect, radius: f32, fill: Rgb, edge: (Rgb, f32)) {
    let (x, y, w, h) = (r.0 as f32, r.1 as f32, r.2 as f32, r.3 as f32);
    aa_round_rect(buf, x, y, w, h, radius, edge.0);
    aa_round_rect(buf, x + edge.1, y + edge.1, w - 2.0 * edge.1, h - 2.0 * edge.1, (radius - edge.1).max(0.0), fill);
}

/// Make a drawn rectangle answer, on at least 44 pt in each direction.
pub fn touch(r: Rect, hit: Hit) {
    interact::add_face((r.0, r.1, r.2 as u32, r.3 as u32), hit.clone());
    let (gx, gy) = (((TOUCH - r.2).max(0) + 1) / 2, ((TOUCH - r.3).max(0) + 1) / 2);
    interact::add_hit((r.0 - gx, r.1 - gy, (r.2 + 2 * gx) as u32, (r.3 + 2 * gy) as u32), hit);
}

/// A push button of the toolkit with its label; answers with `hit` when it is enabled.
pub fn push(buf: &mut Renderer, t: &Theme, r: Rect, role: ButtonRole, label: &str, enabled: bool, focused: bool, hit: Hit) {
    if cfg!(test) && matches!(role, ButtonRole::Primary) {
        interact::record_label("accent-button");
    }
    let ink = interaction::draw_button(buf, t, r, role, interaction::State { disabled: !enabled, focus_visible: focused, ..Default::default() });
    centred(buf, r, label, 14.0, 500, ink);
    if enabled {
        touch(r, hit);
    }
}

/// A slider with a 24 pt knob: `r` is its track's left, top and width.
pub fn slider(buf: &mut Renderer, t: &Theme, (x, y, w): (i32, i32, i32), value: f32) {
    let rail = sankasi_toolkit::anim::mix(pages::raised(t), t.fg, 0.22);
    sankasi_toolkit::controls::draw_slider_mac_sized(buf, t, x, y, w, rail, value, 0, 24.0);
}

/// A quiet text link, centred in `r`.
pub fn link(buf: &mut Renderer, t: &Theme, r: Rect, label: &str, hit: Hit) {
    let ink = t.token("link").unwrap_or(t.accent);
    centred(buf, r, label, 14.0, 400, ink);
    let w = measure(label, 14.0, 400) + 24;
    touch((r.0 + (r.2 - w) / 2, r.1, w, r.3), hit);
}

/// BL10054: whether a page fades in over the one before. Not Installing: the install starts as it appears, and in the VM the
/// first, mostly-Review frame of the fade stayed on screen while the work began (a ghost of Review at 8 %).
pub fn fades_into(step: Step) -> bool {
    !matches!(Page::of(step), Page::Installing | Page::Done)
}

/// Which step this is, of the ones this installation has: Wi-Fi is left out when the computer was connected already.
pub fn step_number(page: Page, s: &InstallerState) -> Option<(usize, usize)> {
    let path: Vec<Page> = Page::ALL.into_iter().filter(|p| *p != Page::Done && !(*p == Page::Network && s.wifi_skipped)).collect();
    // BL10054: a skipped Network step opened from Review has no number of its own; the count stays what it was
    path.iter().position(|p| *p == page).map(|i| (i + 1, path.len()))
}

/// The ribbon, blurred when it was made (assets/setup), filling the window and dimmed 35 %, with the shadow of `card` on it. Both are kept: they are
/// the same from frame to frame.
fn backdrop(buf: &mut Renderer, dark: bool, card: Rect) {
    static DARK: &[u8] = include_bytes!("../../assets/setup/backdrop-dark.png");
    static LIGHT: &[u8] = include_bytes!("../../assets/setup/backdrop-light.png");
    let (w, h) = buf.size_px();
    let key = (dark, w, h, card);
    BACKDROP.with(|b| {
        let mut b = b.borrow_mut();
        match b.as_ref() {
            Some((k, px)) if *k == key => return buf.pixels_mut().copy_from_slice(px),
            _ => {}
        }
        match cover(if dark { DARK } else { LIGHT }, w, h, 0.65) {
            Some(px) => buf.pixels_mut().copy_from_slice(&px),
            None => buf.clear(if dark { [16, 20, 30] } else { [150, 160, 175] }),
        }
        shadow(buf, card);
        *b = Some((key, buf.pixels().to_vec()));
    });
}

/// A picture scaled (smoothly) to cover `w` x `h`, at `light` of its light. The noise of one level breaks the bands of a wide, soft gradient.
fn cover(png_bytes: &[u8], w: u32, h: u32, light: f32) -> Option<Vec<u32>> {
    let (sw, sh, src) = pages::decode_rgb(png_bytes)?;
    let k = (sw as f32 / w as f32).min(sh as f32 / h as f32);
    let (ox, oy) = ((sw as f32 - w as f32 * k) / 2.0, (sh as f32 - h as f32 * k) / 2.0);
    let at = |x: usize, y: usize, c: usize| src[(y * sw as usize + x) * 3 + c] as f32;
    let mut out = Vec::with_capacity((w * h) as usize);
    let mut seed = 0x2545_F491u32;
    for y in 0..h {
        let fy = (oy + (y as f32 + 0.5) * k - 0.5).clamp(0.0, sh as f32 - 1.001);
        let (y0, ty) = (fy as usize, fy.fract());
        for x in 0..w {
            let fx = (ox + (x as f32 + 0.5) * k - 0.5).clamp(0.0, sw as f32 - 1.001);
            let (x0, tx) = (fx as usize, fx.fract());
            seed ^= seed << 13;
            seed ^= seed >> 17;
            seed ^= seed << 5;
            let noise = (seed & 0xFF) as f32 / 255.0;
            let c: [u32; 3] = std::array::from_fn(|c| {
                let top = at(x0, y0, c) * (1.0 - tx) + at(x0 + 1, y0, c) * tx;
                let low = at(x0, y0 + 1, c) * (1.0 - tx) + at(x0 + 1, y0 + 1, c) * tx;
                ((top * (1.0 - ty) + low * ty) * light + noise).min(255.0) as u32
            });
            out.push(c[0] << 16 | c[1] << 8 | c[2]);
        }
    }
    Some(out)
}

/// The card's shadow: 0 20 60, black at 35 %.
fn shadow(buf: &mut Renderer, (x, y, w, h): Rect) {
    let k = buf.scale_f();
    let (bw, bh) = buf.size_px();
    let sigma = 30.0 * k;
    let (x0, y0, x1, y1) = (x as f32 * k, (y + 20) as f32 * k, (x + w) as f32 * k, (y + 20 + h) as f32 * k);
    // the blurred box is the product of two blurred edges in each direction
    let edge = |v: f32, a: f32, b: f32| {
        let s = |d: f32| 1.0 / (1.0 + (-1.7 * d / sigma).exp());
        s(v - a) * s(b - v)
    };
    let cols: Vec<f32> = (0..bw).map(|v| edge(v as f32 + 0.5, x0, x1)).collect();
    for py in 0..bh {
        let row = edge(py as f32 + 0.5, y0, y1) * 0.35;
        if row < 0.002 {
            continue;
        }
        let start = (py * bw) as usize;
        for (p, c) in buf.pixels_mut()[start..start + bw as usize].iter_mut().zip(&cols) {
            let keep = 1.0 - row * c;
            let ch = |s: u32| (((*p >> s) & 0xFF) as f32 * keep).round() as u32;
            *p = ch(16) << 16 | ch(8) << 8 | ch(0);
        }
    }
}

/// Draw the whole window for `state`.
pub fn draw(buf: &mut Renderer, theme: &Theme, state: &InstallerState) {
    interact::clear_hits();
    let (w, h) = buf.size();
    let page = Page::of(state.step);
    let g = geometry_of(page, w as i32, h as i32);
    let t = card_theme(theme);
    pages::forget_lists();
    backdrop(buf, t.dark, g.card);
    // a hairline of light on the dark card's edge, so it stands off the dark ribbon
    let edge = if t.dark { [0x3A, 0x3A, 0x3C] } else { [0xFF, 0xFF, 0xFF] };
    boxed(buf, g.card, CARD_R, t.panel, (edge, 1.0));
    let (title, subtitle) = pages::copy(page, state);
    match page {
        Page::Welcome => {
            sankasi_toolkit::brand::draw_mark(buf, g.glyph.0 + GLYPH / 2, g.glyph.1, GLYPH as u32);
        }
        Page::Done => pages::check(buf, &t, g.glyph),
        _ => {
            if let Some((svg, tile)) = page.glyph() {
                aa_round_rect(buf, g.glyph.0 as f32, g.glyph.1 as f32, GLYPH as f32, GLYPH as f32, 13.0, tile);
                icon(buf, svg, g.glyph.0 + 11, g.glyph.1 + 11, GLYPH - 22, [255, 255, 255]);
            }
        }
    }
    let across = (g.body.0, 0, g.body.2, 0);
    centred(buf, (across.0, g.title.0, across.2, g.title.1), &title, 28.0, 600, t.fg);
    centred(buf, (across.0, g.subtitle.0, across.2, g.subtitle.1), &subtitle, 15.0, 400, secondary(&t));
    pages::body(buf, &t, page, g.body, state);
    if let Some((n, of)) = step_number(page, state) {
        centred(buf, (g.card.0 + g.card.2 / 2 - 80, g.step_y - 10, 160, 20), &format!("Step {n} of {of}"), 13.0, 400, secondary(&t));
    }
    pages::bar(buf, &t, &g, page, state);
    sheets::draw(buf, &t, &g, state);
    focus_ring(buf, &t, state);
}

/// The ring of what the keyboard is on, when that is not a field or a button of the bar (they have their own).
fn focus_ring(buf: &mut Renderer, t: &Theme, s: &InstallerState) {
    if !s.focus_visible || s.focus_zone != interact::FocusZone::Content {
        return;
    }
    let Some(flow::Stop::Choice(hit) | flow::Stop::Press(hit)) = s.stops().get(s.focus).cloned() else { return };
    if matches!(hit, Hit::ToggleEncrypt | Hit::ToggleAutologin) {
        return; // the switch draws it
    }
    if let Some((x, y, w, h)) = interact::face_of(&hit) {
        sankasi_toolkit::focus::draw_focus_ring_themed(buf, x as f32 - 4.0, y as f32 - 4.0, w as f32 + 8.0, h as f32 + 8.0, 12.0, t);
    }
}

/// Whether a sheet is up (it fades in like a page).
pub fn sheet_open(s: &InstallerState) -> bool {
    sheets::open(s)
}

/// The frame between two: `part` (0 to 1) of the way from `old` to `new`.
pub fn mixed(old: &[u32], new: &[u32], part: f32) -> Vec<u32> {
    let k = (part.clamp(0.0, 1.0) * 256.0) as u32;
    let two = |a: u32, b: u32, mask: u32| (((a & mask) as u64 * (256 - k) as u64 + (b & mask) as u64 * k as u64) >> 8) as u32 & mask;
    old.iter().zip(new).map(|(a, b)| if a == b { *b } else { two(*a, *b, 0xFF00FF) | two(*a, *b, 0x00FF00) | (b & 0xFF00_0000) }).collect()
}

/// The theme of the window: the session's preferences (contrast, motion, accent) in the look that was chosen.
pub fn window_theme(base: &Theme, dark: bool) -> Theme {
    if base.dark == dark {
        return base.clone();
    }
    let mut t = if dark { Theme::dark() } else { Theme::light() };
    t.reduce_motion = base.reduce_motion;
    if base.hc { base.clone() } else { t }
}
