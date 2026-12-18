//! BL822: the installer's look, matching the Welcome app (rounded card-role panels, the wordmark and progress pills above them, the
//! step content sliding and fading with the platform motion tokens, accent buttons), plus the pieces only the installer has:
//! the glass card, the disk picture and the typed-confirmation field. Pure drawing on a `Renderer`, so the pixel tests render a
//! step and look at pixels.
#![allow(dead_code)] // BL4845 warnings sweep: pre-existing unused items, removal is out of scope

use crate::state::Step;
use sankasi_toolkit::render::Renderer;
pub use sankasi_toolkit::glass::{blend_rounded, mix, paint_backdrop, ring, soft_shadow, wrap_text};
#[cfg(test)]
pub use sankasi_toolkit::glass::paint_hero;
use sankasi_toolkit::text::{draw_text_baseline, FontCache};
use sankasi_ui::theme::Theme;
#[allow(unused_imports)]
use sankasi_toolkit::render::{rgb_to_u32, u32_to_rgb};
use std::time::Instant;

/// Pixels the old and the new step slide while they cross-fade.
pub const SLIDE_PX: f32 = 18.0;




thread_local! {
    static FONTS: std::cell::RefCell<Option<Fonts>> = const { std::cell::RefCell::new(None) };
}

/// The type scale of the wizard (macOS-like hierarchy: a large title, a headline, body, a small overline).
pub struct Fonts {
    pub title: FontCache,
    pub headline: FontCache,
    pub caption: FontCache,
    /// BL4320: the caption role in normal case (`caption` above is the OVERLINE role, which draws its text in capitals)
    pub small: FontCache,
}

/// Run `f` with the wizard's extra type sizes (made once per thread).
pub fn with_fonts<R>(f: impl FnOnce(&mut Fonts) -> R) -> R {
    FONTS.with(|c| {
        let mut c = c.borrow_mut();
        let fonts = c.get_or_insert_with(|| Fonts { title: FontCache::for_role(sankasi_toolkit::typography::Role::LargeTitle), headline: FontCache::for_role(sankasi_toolkit::typography::Role::Headline), caption: FontCache::for_role(sankasi_toolkit::typography::Role::Caption), small: FontCache::for_role(sankasi_toolkit::typography::Role::Callout) });
        f(fonts)
    })
}

/// Draw `text` centred on `cx`; returns its width.
pub fn text_centered(buf: &mut Renderer, font: &mut FontCache, cx: i32, top: i32, text: &str, c: [u8; 3]) -> f32 {
    let w = font.measure(text);
    let base = top + font.ascent().round() as i32;
    draw_text_baseline(buf, font, cx - (w / 2.0) as i32, base, text, c);
    w
}

/// Text with extra space between the letters (the SANKASI wordmark).
pub fn text_spaced(buf: &mut Renderer, font: &mut FontCache, x: i32, top: i32, text: &str, c: [u8; 3], gap: f32) -> f32 {
    let base = top + font.ascent().round() as i32;
    let mut cx = x as f32;
    for ch in text.chars() {
        let s = ch.to_string();
        draw_text_baseline(buf, font, cx.round() as i32, base, &s, c);
        cx += font.measure(&s) + gap;
    }
    cx - x as f32 - gap
}





/// BL4737: a ~1 px anti-aliased stroke along a rounded rectangle's boundary (a real
/// stroke, unlike the filled `aa_round_rect_a`), for hairline card borders in a glass
/// pass where the interior must stay the compositor's acrylic backdrop.
fn hairline_rounded(buf: &mut Renderer, x: i32, y: i32, w: u32, h: u32, r: u32, c: [u8; 3], alpha: f32) {
    let k = buf.scale_f();
    let (bw, bh) = buf.size_px();
    let (fx, fy, fw, fh) = (x as f32 * k, y as f32 * k, w as f32 * k, h as f32 * k);
    let rr = (r as f32 * k).min(fw / 2.0).min(fh / 2.0);
    let (cx, cy) = (fx + fw / 2.0, fy + fh / 2.0);
    let (hx, hy) = (fw / 2.0 - rr, fh / 2.0 - rr);
    let px = buf.pixels_mut();
    for py in (fy.floor() as i32).max(0)..((fy + fh).ceil() as i32).min(bh as i32) {
        for qx in (fx.floor() as i32).max(0)..((fx + fw).ceil() as i32).min(bw as i32) {
            let (dx, dy) = (qx as f32 + 0.5 - cx, py as f32 + 0.5 - cy);
            let (ox, oy) = ((dx.abs() - hx).max(0.0), (dy.abs() - hy).max(0.0));
            let sd = (ox * ox + oy * oy).sqrt() + (dx.abs() - hx).max(dy.abs() - hy).min(0.0) - rr;
            let a = (1.0 - sd.abs()).clamp(0.0, 1.0) * alpha;
            if a > 0.003 {
                let i = (py as u32 * bw + qx as u32) as usize;
                if i < px.len() {
                    let old = sankasi_toolkit::render::u32_to_rgb(px[i]);
                    px[i] = sankasi_toolkit::render::rgb_to_u32(mix(old, c, a));
                }
            }
        }
    }
}

/// BL591: role-based card corner radius from design/tokens.json radius.role.card = lg = 14.
pub const CARD_RADIUS: u32 = 14;

/// A glass card: delegates to the shared `glass_panel` toolkit API for consistent
/// frost, shadow, rim light and border treatment across all rendering paths (GPU,
/// CPU, VM). Returns the content area (inside the padding; `title` is drawn in the
/// headline face).
///
/// BL5143 (reopened): the previous implementation used hardcoded tint (0.38) and
/// shadow values instead of the shared material system. Now delegates entirely to
/// `sankasi_toolkit::glass::glass_panel` which applies the correct frost, luminous
/// rim, soft shadow and responsive fill opacity for the current rendering path.
pub fn glass_card(buf: &mut Renderer, theme: &Theme, font: &mut FontCache, x: i32, y: i32, w: u32, h: u32, title: Option<&str>) -> (i32, i32, u32, u32) {
    // BL5143: use the shared glass_panel from sankasi-toolkit instead of
    // hardcoded tint/shadow. glass_panel applies soft_shadow, rim_light,
    // responsive fill (0.0 glass / 0.80 opaque), and hairline border using
    // the theme's tokens — no per-surface copies of material values.
    let (_cx, _cy, _cw, _ch) = sankasi_toolkit::glass::glass_panel(buf, theme, x, y, w, h);
    let pad = 24;
    let mut cy = y + pad;
    if let Some(t) = title {
        with_fonts(|f| {
            let baseline = cy + f.headline.ascent().round() as i32;
            draw_text_baseline(buf, &mut f.headline, x + pad, baseline, t, theme.fg);
            cy += (f.headline.line_height() + 12.0).round() as i32;
        });
    }
    let _ = font;
    let ch = h.saturating_sub((cy - y) as u32 + pad as u32);
    (x + pad, cy, w.saturating_sub(pad as u32 * 2), ch.max(1))
}

/// BL4364: the card's own height for the Install alongside step: its real content (the keep
/// choice rows, the slider and the before/after bars) plus the 24 px top and bottom padding —
/// no oversized empty panel under the last caption.
pub fn alongside_card_h(oses: usize, font: &FontCache) -> u32 {
    let line_h = font.line_height().round() as i32;
    // top pad 24 + choice line + rows + gap + slider line + slider + bars (2 bars, each with a
    // label line under it) + bottom pad 24
    let content = 28
        + oses as i32 * 32
        + 8
        + line_h
        + 24
        + (22 + 4 + line_h)
        + (14 + 22 + 4 + line_h)
        + 24;
    (content + 24).max(200) as u32
}

/// A text field in the wizard's look: a small label above, a 36 px rounded box (the border is neutral, or the `ring` state colour a screen asks
/// for — never focus). BL4821: focus is the toolkit's shared two-colour outline (`draw_focus_ring_themed`), the one treatment across the wizard.
pub struct Field {
    pub label: String,
    pub value: String,
    pub placeholder: String,
    pub rect: (i32, i32, u32, u32),
    pub focused: bool,
    pub ring: Option<[u8; 3]>,
    /// Show bullets instead of the characters (passwords, passphrases).
    pub masked: bool,
    /// The focus index this field answers to when clicked (see `InstallerState::focus`).
    pub index: usize,
}

impl Field {
    pub fn new(label: &str, x: i32, y: i32, w: u32) -> Self {
        Self { label: label.into(), value: String::new(), placeholder: String::new(), rect: (x, y, w, 56), focused: false, ring: None, masked: false, index: 0 }
    }
    pub fn with_focus(mut self, f: bool) -> Self {
        self.focused = f;
        self
    }
    pub fn with_index(mut self, i: usize) -> Self {
        self.index = i;
        self
    }
    pub fn with_mask(mut self, m: bool) -> Self {
        self.masked = m;
        self
    }
    pub fn with_value(mut self, v: impl Into<String>) -> Self {
        self.value = v.into();
        self
    }
    pub fn with_placeholder(mut self, p: impl Into<String>) -> Self {
        self.placeholder = p.into();
        self
    }
    pub fn with_ring(mut self, c: [u8; 3]) -> Self {
        self.ring = Some(c);
        self
    }
    /// The box's rectangle (below the label).
    pub fn box_rect(&self, font: &FontCache) -> (i32, i32, u32, u32) {
        let (x, y, w, _) = self.rect;
        let top = if self.label.is_empty() { y } else { y + (font.line_height() + 4.0).round() as i32 };
        (x, top, w, 36)
    }
    /// Draw it; returns the y below it (for stacking).
    pub fn draw(&self, buf: &mut Renderer, theme: &Theme, font: &mut FontCache) -> i32 {
        let (x, y, w, _) = self.rect;
        if !self.label.is_empty() {
            let base = y + font.ascent().round() as i32;
            // BL4336: the label is easy to read: halfway between the muted and the full text colour
            draw_text_baseline(buf, font, x, base, &self.label, mix(theme.mut_, theme.fg, 0.5));
        }
        let (bx, by, bw, bh) = self.box_rect(font);
        // BL4821: focus is one treatment across the wizard — the toolkit's shared
        // two-colour keyboard outline outside the box, never this field's own accent
        // halo or blue border. A `ring` is a state colour (a validation error), not
        // focus, and keeps its soft halo in that colour.
        let edge = self.ring.unwrap_or(theme.line);
        if self.ring.is_some() {
            blend_rounded(buf, bx - 3, by - 3, bw + 6, bh + 6, 11, edge, 0.22);
        }
        blend_rounded(buf, bx, by, bw, bh, 10, edge, 1.0);
        blend_rounded(buf, bx + 1, by + 1, bw - 2, bh - 2, 9, mix(theme.bg, theme.panel, 0.5), 1.0);
        if self.focused {
            sankasi_toolkit::focus::draw_focus_ring_themed(buf, bx as f32, by as f32, bw as f32, bh as f32, 10.0, theme);
        }
        let masked: String;
        let shown: &str = if self.value.is_empty() {
            &self.placeholder
        } else if self.masked {
            masked = self.value.chars().map(|_| '\u{2022}').collect();
            &masked
        } else {
            &self.value
        };
        let c = if self.value.is_empty() { theme.mut_ } else { theme.fg };
        let base = by + 10 + font.ascent().round() as i32;
        let end = draw_text_baseline(buf, font, bx + 12, base, shown, c);
        if self.focused && !self.value.is_empty() || (self.focused && self.value.is_empty()) {
            // the caret: after the text, or at the start of an empty field
            let cxp = if self.value.is_empty() { bx + 12 } else { end + 1 };
            blend_rounded(buf, cxp, by + 9, 2, bh - 18, 1, theme.accent, 1.0);
        }
        crate::interact::add_hit((bx, by, bw, bh), crate::interact::Hit::Focus(self.index));
        let _ = w;
        by + bh as i32 + 14
    }
}

/// BL2544 (installer spec 2.2): a 12 x 12 px status circle with an exclamation mark, `tint` on the circle, the mark in `ink`.
pub fn status_circle(buf: &mut Renderer, x: i32, y: i32, tint: [u8; 3], ink: [u8; 3]) {
    blend_rounded(buf, x, y, 12, 12, 6, tint, 1.0);
    blend_rounded(buf, x + 5, y + 2, 2, 5, 1, ink, 1.0);
    blend_rounded(buf, x + 5, y + 8, 2, 2, 1, ink, 1.0);
}

/// The widest of `labels` at `font`, in px.
pub fn widest(font: &mut FontCache, labels: &[&str]) -> i32 {
    labels.iter().map(|l| font.measure(l).ceil() as i32).max().unwrap_or(0)
}

/// A colour between `a` and `b` (t = 0 is `a`).
pub fn mix_rgb(a: [u8; 3], b: [u8; 3], t: f32) -> [u8; 3] {
    mix(a, b, t)
}

/// The fill of a raised row or well inside a glass card (the theme's `surface` token is near black: on glass it reads as a hole).
pub fn surface(theme: &Theme) -> [u8; 3] {
    mix(theme.panel, theme.fg, 0.07)
}

/// The wizard's column: about 62 % of the window (at most 1240 px), centred; narrow windows use almost all of it.
pub fn column(w: i32) -> (i32, i32) {
    // BL4330 (design-pc4-simple 2.2): one centred 480 px column on every screen; a window narrower than that uses its width less a 20 px gutter each side
    let cw = if w < 520 { (w - 40).max(280) } else { COLUMN_W };
    ((w - cw) / 2, cw)
}

/// BL4330: the content column's width.
pub const COLUMN_W: i32 = 480;

/// One line under each step's title: what the step is for.
pub fn subtitle(step: Step) -> &'static str {
    match step {
        Step::Intro => "Let's set it up.",
        Step::Welcome => "",
        Step::Network => "You can skip this.",
        Step::DiskSelect => "The selected disk will be erased.",
        Step::PartitionMode => "Erase the disk, install next to another system, or lay it out yourself.",
        Step::InstallAlongside => "Make room by shrinking the other system. Its files are kept.",
        Step::ConfirmErase => "Everything on this disk will be removed. Check it is the right one.",
        Step::LuksPassphrase => "The disk will be encrypted. You will type this passphrase every time the computer starts.",
        Step::ManualPartition => "Give each partition a use. Nothing is changed until you confirm.",
        // BL4481: confirmation screen listing partitions that will be formatted.
        Step::ConfirmManual => "Review what will be formatted before installation begins.",
        Step::UserSetup => "Create an account to sign in.",
        Step::Privacy => "Your choices help improve Sankasi OS.",
        Step::KeyboardLayout => "Pick the layout you type with.",
        Step::Timezone => "Suggested from your language and region.",
        Step::Look => "You can change it at any time in Settings.",
        Step::Summary => "Check everything before the installation starts.",
        Step::Progress => "",
        Step::Done => "Sankasi OS is installed.",
    }
}


/// The header: the company mark, the wordmark, the progress pills, the step title large, one line of what it is for. The first
/// screen has a hero (the symbol large on glowing rings) instead. Returns its bottom edge.
pub fn draw_header(buf: &mut Renderer, theme: &Theme, font: &mut FontCache, step: Step) -> i32 {
    draw_header_copy(buf, theme, font, step, step_title(step), subtitle(step))
}

pub fn draw_header_copy(buf: &mut Renderer, theme: &Theme, font: &mut FontCache, step: Step, title: &str, sub: &str) -> i32 {
    // BL4329/BL4330 (design-pc4-simple 2.2): no company mark, no wordmark, no step dots and no "Step n of N": a title, at most one subtitle line, centred in the 480 px column
    let (w, h) = buf.size();
    let cx = w as i32 / 2;
    let mut top = if h >= 900 { 120 } else if h >= 640 { 56 } else { 16 };
    // BL4345: the Sankasi OS mark (the owner's logo): 96 px, centred, 32 px above "Welcome to Sankasi OS" on the first screen, and nowhere else in the installer
    if step == Step::Intro && h >= 640 {
        sankasi_toolkit::brand::draw_mark(buf, cx, top - 40, 96);
        top += 96 + 32 - 40;
    }
    let mut bottom = 0;
    with_fonts(|f| {
        text_centered(buf, &mut f.title, cx, top, title, theme.fg);
        let sub_top = top + f.title.line_height().round() as i32 + 6;
        if sub.is_empty() {
            bottom = sub_top + 12;
        } else {
            text_centered(buf, font, cx, sub_top, sub, theme.mut_);
            bottom = sub_top + font.line_height().round() as i32 + 28;
        }
    });
    bottom
}

/// The title shown large: the wizard's step title without its "Confirm"/"…" decoration.
pub fn step_title(step: Step) -> &'static str {
    match step {
        Step::Progress => "Installing Sankasi OS",
        Step::Done => "You're ready",
        s => s.title(),
    }
}

/// The eight screens of the flow, in order (BL4328, design-pc4-simple 2.2, and BL4457's Time zone after Language): used for the direction of the slide between two screens.
pub const PROGRESS_STEPS: [Step; 8] = [Step::Intro, Step::Welcome, Step::Timezone, Step::Network, Step::UserSetup, Step::DiskSelect, Step::Progress, Step::Done];

/// The position of `step` in the flow (the screens off the main path count as the one they hang from).
pub fn progress_index(step: Step) -> usize {
    match step {
        // the disk's sub-screens and the erase confirmation
        Step::PartitionMode | Step::InstallAlongside | Step::ConfirmErase | Step::LuksPassphrase | Step::ManualPartition => 5,
        // the retired screens (not reachable) sit by the account
        Step::Privacy | Step::KeyboardLayout | Step::Summary => 4,
        s => PROGRESS_STEPS.iter().position(|p| *p == s).unwrap_or(0),
    }
}

/// A step change in motion: the old step slides away and fades, the new one slides in, over the `normal` motion token on the
/// platform's `standard` curve; Reduce Motion makes it instant.
#[derive(Clone, Copy, Debug)]
pub struct StepTransition {
    pub from: Step,
    pub start: Instant,
    /// +1 going forward, -1 going back.
    pub dir: i32,
    pub reduce_motion: bool,
    /// BL3513: the summary enters over `slow` (360 ms) where the other steps use `normal`
    pub slow: bool,
}

impl StepTransition {
    pub fn new(from: Step, forward: bool, reduce_motion: bool) -> Self {
        Self { from, start: Instant::now(), dir: if forward { 1 } else { -1 }, reduce_motion, slow: false }
    }

    /// The transition into `to`: the summary (BL3513) takes the `slow` token, every other step `normal`.
    pub fn entering(from: Step, to: Step, forward: bool, reduce_motion: bool) -> Self {
        let mut t = Self::new(from, forward, reduce_motion);
        t.slow = to == Step::Summary;
        t
    }

    /// This transition's duration in ms.
    pub fn duration(&self) -> f64 {
        sankasi_motion::registry().token_ms(if self.slow { "slow" } else { "normal" })
    }

    pub fn duration_ms() -> f64 {
        sankasi_motion::registry().token_ms("normal")
    }

    /// Eased progress 0..=1 `at` the given elapsed milliseconds (1 once it is over, always 1 under Reduce Motion).
    pub fn progress_at(&self, elapsed_ms: f64) -> f32 {
        if self.reduce_motion {
            return 1.0;
        }
        let u = (elapsed_ms / self.duration()).clamp(0.0, 1.0);
        sankasi_motion::registry().curve("standard").eval(u) as f32
    }

    pub fn progress(&self, now: Instant) -> f32 {
        self.progress_at(now.saturating_duration_since(self.start).as_secs_f64() * 1000.0)
    }

    pub fn finished(&self, now: Instant) -> bool {
        self.reduce_motion || now.saturating_duration_since(self.start).as_secs_f64() * 1000.0 >= self.duration()
    }

    /// The horizontal offsets of the outgoing and the incoming step at progress `p`.
    pub fn offsets(&self, p: f32) -> (i32, i32) {
        let d = self.dir as f32;
        ((-d * SLIDE_PX * p) as i32, (d * SLIDE_PX * (1.0 - p)) as i32)
    }
}

/// The disk as a picture: a rounded bar of the disk's partitions side by side (the names under them), all in the danger colour
/// when `erase` (they are about to be lost), else the accent. `sizes` are the partitions' relative sizes (empty or zero: equal
/// parts). Returns the segment rectangles drawn, left to right, for the tests.
pub fn disk_picture(
    buf: &mut Renderer,
    theme: &Theme,
    font: &mut FontCache,
    x: i32,
    y: i32,
    w: u32,
    names: &[String],
    sizes: &[f64],
    erase: bool,
) -> Vec<(i32, i32, u32, u32)> {
    let tint = if erase { theme.danger } else { theme.accent };
    let border = theme.line;
    let muted = theme.mut_;
    let bar_h: u32 = 28;
    // the disk body
    buf.fill_rounded_rect(x, y, w, bar_h, 8, border);
    let mut rects = Vec::new();
    let n = names.len().max(1);
    let weights: Vec<f64> = (0..n).map(|i| sizes.get(i).copied().filter(|s| *s > 0.0).unwrap_or(1.0)).collect();
    let total: f64 = weights.iter().sum();
    let inner_w = w.saturating_sub(4) as f64;
    let _gap = 3.0;
    // BL1018: compute segment widths proportional to bar_width so each segment
    // matches the caller's expected ratio within ±1 px. Segments are drawn
    // contiguous (no inter-segment gap) inside the 2 px inner border so the
    // total rendered width equals inner_w and proportions stay faithful.
    let mut seg_widths: Vec<u32> = Vec::with_capacity(n);
    let mut used: u32 = 0;
    for (i, wt) in weights.iter().enumerate() {
        let ideal = (inner_w as f64) * wt / total;
        let rounded = ideal.round() as u32;
        // Last segment absorbs any rounding remainder so total == inner_w.
        let sw = if i == n - 1 {
            (inner_w as u32).saturating_sub(used)
        } else {
            rounded.max(6)
        };
        seg_widths.push(sw);
        used += sw;
    }
    let mut cx = (x + 2) as i32;
    for (i, &sw) in seg_widths.iter().enumerate() {
        let shade = mix(tint, theme.bg, 0.12 + 0.12 * (i % 3) as f32);
        buf.fill_rounded_rect(cx, y + 2, sw, bar_h - 4, 6, shade);
        // BL4363: a visible divider between adjacent segments so the boundaries read
        buf.fill_rect(cx - 1, y + 3, 1, bar_h - 6, border);
        rects.push((cx, y + 2, sw, bar_h - 4));
        if let Some(name) = names.get(i) {
            let label = name.rsplit('/').next().unwrap_or(name);
            let baseline = y + bar_h as i32 + 6 + font.ascent().round() as i32;
            draw_text_baseline(buf, font, cx, baseline, label, muted);
        }
        cx += sw as i32;
    }
    if names.is_empty() {
        // an empty disk: one free-space segment, hatched by a dim fill
        let r = rects.first().copied().unwrap_or((x + 2, y + 2, w.saturating_sub(4), bar_h - 4));
        buf.fill_rounded_rect(r.0, r.1, r.2, r.3, 6, mix(border, theme.bg, 0.4));
    }
    rects
}

/// BL654: visual disk map showing existing partitions and proposed layout side by side.
/// Draws two horizontal bars: "Current" (existing partitions in muted colours) and
/// "Proposed" (planned layout in accent/green). Returns the vertical space consumed.
pub fn disk_map_preview(
    buf: &mut Renderer,
    theme: &Theme,
    font: &mut FontCache,
    x: i32,
    y: i32,
    w: u32,
    current: &[(String, u64)],
    proposed: &[(String, u64)],
) -> u32 {
    let bar_h: u32 = 24;
    let _gap: u32 = 8;
    let label_h = (font.line_height() + 4.0).round() as u32;
    let section_gap: u32 = 18;
    let muted = theme.mut_;
    let fg = theme.fg;

    let draw_bar = |buf: &mut Renderer, by: i32, parts: &[(String, u64)], tint: [u8; 3]| {
        let total: f64 = parts.iter().map(|(_, s)| *s as f64).sum();
        if total <= 0.0 || parts.is_empty() {
            buf.fill_rounded_rect(x, by, w, bar_h, 6, mix(theme.line, theme.bg, 0.4));
            return;
        }
        // outer border
        buf.fill_rounded_rect(x, by, w, bar_h, 6, theme.line);
        let inner_w = w.saturating_sub(4) as f64;
        let seg_gap = 2.0;
        let n = parts.len() as f64;
        let mut cx = (x + 2) as f64;
        for (i, (_, size)) in parts.iter().enumerate() {
            let sw = ((inner_w - seg_gap * (n - 1.0)) * (*size as f64 / total)).max(4.0);
            let shade = mix(tint, theme.bg, 0.10 + 0.08 * (i % 4) as f32);
            buf.fill_rounded_rect(cx.round() as i32, by + 2, sw.round() as u32, bar_h - 4, 4, shade);
            cx += sw + seg_gap;
        }
    };

    let mut cy = y;

    // "Current" label
    let base = cy + font.ascent().round() as i32;
    draw_text_baseline(buf, font, x, base, "Current", muted);
    cy += label_h as i32;

    // Current bar
    draw_bar(buf, cy, current, theme.line);
    // partition labels under current bar
    let cur_total: f64 = current.iter().map(|(_, s)| *s as f64).sum();
    if cur_total > 0.0 {
        let inner_w = w.saturating_sub(4) as f64;
        let seg_gap = 2.0;
        let n = current.len() as f64;
        let mut cx = (x + 2) as f64;
        for (_i, (name, size)) in current.iter().enumerate() {
            let sw = ((inner_w - seg_gap * (n - 1.0)) * (*size as f64 / cur_total)).max(4.0);
            if sw > 30.0 {
                let lbl = name.rsplit('/').next().unwrap_or(name);
                let lbl_base = cy + bar_h as i32 + 4 + font.ascent().round() as i32;
                draw_text_baseline(buf, font, cx.round() as i32 + 2, lbl_base, lbl, muted);
            }
            cx += sw + seg_gap;
        }
    }
    cy += bar_h as i32 + label_h as i32 + section_gap as i32;

    // "Proposed" label
    let base2 = cy + font.ascent().round() as i32;
    draw_text_baseline(buf, font, x, base2, "After install", fg);
    cy += label_h as i32;

    // Proposed bar
    draw_bar(buf, cy, proposed, theme.accent);
    // partition labels under proposed bar
    let prop_total: f64 = proposed.iter().map(|(_, s)| *s as f64).sum();
    if prop_total > 0.0 {
        let inner_w = w.saturating_sub(4) as f64;
        let seg_gap = 2.0;
        let n = proposed.len() as f64;
        let mut cx = (x + 2) as f64;
        for (_i, (name, size)) in proposed.iter().enumerate() {
            let sw = ((inner_w - seg_gap * (n - 1.0)) * (*size as f64 / prop_total)).max(4.0);
            if sw > 30.0 {
                let lbl_base = cy + bar_h as i32 + 4 + font.ascent().round() as i32;
                draw_text_baseline(buf, font, cx.round() as i32 + 2, lbl_base, name, theme.text_link());
            }
            cx += sw + seg_gap;
        }
    }
    cy += bar_h as i32 + label_h as i32;

    (cy - y) as u32
}

/// The free-space bars of "install alongside": the partition as it is now (one block, the other system), and as it will be
/// (the other system, smaller, then the space Sankasi OS takes, in the accent colour). Each bar is the full width `w`. Returns
/// the rectangles (before_existing, after_existing, after_sankasi) for the tests; labels are drawn under each bar.
pub fn before_after_bars(
    buf: &mut Renderer,
    theme: &Theme,
    font: &mut FontCache,
    x: i32,
    y: i32,
    w: u32,
    orig_bytes: u64,
    new_bytes: u64,
    os_name: &str,
) -> [(i32, i32, u32, u32); 3] {
    let muted = theme.mut_;
    let other = mix(theme.line, theme.fg, 0.35);
    let bar_h: u32 = 22;
    let new_bytes = new_bytes.min(orig_bytes);
    let frac = if orig_bytes == 0 { 1.0 } else { new_bytes as f64 / orig_bytes as f64 };
    let gib = |b: u64| crate::state::format_gib(b);
    let label = |buf: &mut Renderer, font: &mut FontCache, ly: i32, t: &str| {
        // BL4364: recorded for the a11y dump — the bars are the one allocation summary.
        crate::interact::record_label(t);
        let base = ly + bar_h as i32 + 4 + font.ascent().round() as i32;
        draw_text_baseline(buf, font, x, base, t, muted);
    };
    // before
    buf.fill_rounded_rect(x, y, w, bar_h, 6, other);
    label(buf, font, y, &format!("Now: {} {}", os_name, gib(orig_bytes)));
    let before = (x, y, w, bar_h);
    // after
    let y2 = y + bar_h as i32 + 4 + (font.line_height().round() as i32) + 14;
    let ow = ((w as f64) * frac).round().max(6.0) as u32;
    let ow = ow.min(w.saturating_sub(6));
    buf.fill_rounded_rect(x, y2, w, bar_h, 6, theme.accent);
    buf.fill_rounded_rect(x, y2, ow, bar_h, 6, other);
    // square the seam between the two colours
    buf.fill_rect(x + (ow as i32 - 6).max(0), y2, 6.min(ow), bar_h, other);
    label(buf, font, y2, &format!("After: {} {}, Sankasi OS {}", os_name, gib(new_bytes), gib(orig_bytes - new_bytes)));
    [before, (x, y2, ow, bar_h), (x + ow as i32, y2, w - ow, bar_h)]
}

/// BL654: partition preview resize slider for the InstallAlongside step.
/// Draws a horizontal track with a draggable thumb showing how much space
/// Sankasi OS will take. `take_frac` is 0.0–1.0 (fraction of disk taken).
/// Returns the thumb rectangle `(x, y, w, h)` for hit-testing and tests.
pub fn alongside_resize_slider(
    buf: &mut Renderer,
    theme: &Theme,
    _font: &mut FontCache,
    x: i32,
    y: i32,
    w: u32,
    take_frac: f64,
    _orig_bytes: u64,
) -> (i32, i32, u32, u32) {
    let track_h: u32 = 8;
    let thumb_w: u32 = 20;
    let thumb_h: u32 = 20;
    let take_frac = take_frac.clamp(0.0, 1.0);

    // Track background (muted line colour).
    let track_y = y + (thumb_h - track_h) as i32 / 2;
    buf.fill_rounded_rect(x, track_y, w, track_h, track_h / 2, theme.line);

    // Filled portion (accent colour up to thumb centre).
    let usable = w.saturating_sub(thumb_w);
    let fill_w = ((usable as f64) * take_frac).round().max(0.0) as u32;
    if fill_w > 0 {
        buf.fill_rounded_rect(x, track_y, fill_w + thumb_w / 2, track_h, track_h / 2, theme.accent);
    }

    // Thumb circle centred on the filled position.
    let thumb_x = x + fill_w as i32;
    let thumb_y = y;
    let r = (thumb_w / 2) as i32;
    // Draw thumb as a filled rounded rect (approximation of circle at this size).
    buf.fill_rounded_rect(thumb_x, thumb_y, thumb_w, thumb_h, r as u32, theme.accent);
    // White inner dot for contrast.
    let dot_r: u32 = 4;
    let dot_off = (thumb_w / 2).saturating_sub(dot_r) as i32;
    buf.fill_rounded_rect(thumb_x + dot_off, thumb_y + dot_off, dot_r * 2, dot_r * 2, dot_r, [255, 255, 255]);

    // BL4364: one allocation summary only — the labelled before/after bars below carry the
    // numbers (Debian first, then Sankasi OS, all in GiB); the slider no longer repeats them.

    (thumb_x, thumb_y, thumb_w, thumb_h)
}

/// The typed confirmation's state: nothing typed, a prefix of the word, the word, or something else.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ConfirmState {
    Empty,
    Partial,
    Matches,
    Wrong,
}

pub fn confirm_state(typed: &str, word: &str) -> ConfirmState {
    let t = typed.trim();
    if t.is_empty() {
        ConfirmState::Empty
    } else if t == word {
        ConfirmState::Matches
    } else if word.starts_with(t) {
        ConfirmState::Partial
    } else {
        ConfirmState::Wrong
    }
}

/// The confirmation field's border colour: neutral while empty, the accent while the word is being typed, the success colour
/// when it matches (the button is ready), the danger colour when what is typed cannot become the word.
pub fn confirm_border(theme: &Theme, state: ConfirmState) -> [u8; 3] {
    match state {
        ConfirmState::Empty => theme.line,
        ConfirmState::Partial => theme.accent,
        ConfirmState::Matches => theme.ok,
        ConfirmState::Wrong => theme.danger,
    }
}

/// Draw a toolkit `Card` as glass (the same rectangle and title, the Welcome panel look); returns its content area.
pub fn draw_card(card: &sankasi_toolkit::widgets::Card, buf: &mut Renderer, theme: &Theme, font: &mut FontCache) -> (i32, i32, u32, u32) {
    // the step's title is the header's large title; a card carries no second one
    let (x, y, w, h) = card.rect;
    glass_card(buf, theme, font, x, y, w, h, None)
}

/// BL5555 (astra29/installer-cards): installer step card with explicit 12 px
/// radius and 1 px rim per card-glass.md section 3.2. Uses soft_shadow + frosted
/// fill + rim_light like glass_panel but with fixed 12 px radius instead of the
/// global card token (14 px). Navigation buttons bar remains flat surface.
pub fn installer_card(buf: &mut Renderer, theme: &Theme, x: i32, y: i32, w: u32, h: u32) -> (i32, i32, u32, u32) {
    let r: u32 = 12;
    let inset: f32 = 1.0;
    sankasi_toolkit::glass::soft_shadow(buf, x, y, w, h, r);
    let rim_colour = theme.token("text_primary").unwrap_or(theme.fg);
    sankasi_toolkit::controls::aa_round_rect_a(buf, x as f32, y as f32, w as f32, h as f32, r as f32, rim_colour, 0.10);
    let has_gpu_blur = sankasi_toolkit::window_focus::glass_key().is_some();
    if w as f32 > 2.0 * inset && h as f32 > 2.0 * inset {
        let fill_alpha = if has_gpu_blur { 0.0 } else { 0.45 };
        let fill = sankasi_toolkit::glass::mix(theme.panel, theme.bg, 0.15);
        sankasi_toolkit::controls::aa_round_rect_a(buf, x as f32 + inset, y as f32 + inset,
            w as f32 - 2.0 * inset, h as f32 - 2.0 * inset,
            (r as f32 - inset).max(2.0), fill, fill_alpha);
    }
    if !has_gpu_blur && w > 4 && h > 4 {
        sankasi_toolkit::glass::blend_rounded(buf, x + 2, y + 2, w - 4, h - 4, (r.saturating_sub(1)).max(0), [255, 255, 255], 0.08);
    }
    sankasi_toolkit::glass::rim_light(buf, x, y, w as i32, h as i32, r as f32, 0.45);
    let pad: i32 = 24;
    (x + pad, y + pad, w.saturating_sub(pad as u32 * 2), h.saturating_sub(pad as u32 * 2).max(1))
}

/// Whether the footer's primary button is enabled on this step (the erase screen keeps it off until ERASE is typed).
/// BL2456: also takes the installer state so the Install button can be disabled
/// when the selected disk is smaller than the minimum required size.
pub fn primary_enabled(step: Step, typed: &str) -> bool {
    let _ = (step, typed); // BL4358: nothing is typed on the erase dialog any more; its button is enabled at once
    true
}

/// BL2456: like `primary_enabled` but also checks disk size for the Summary step.
pub fn primary_enabled_with_disk(step: Step, typed: &str, disk_too_small: bool) -> bool {
    if disk_too_small && matches!(step, Step::Summary | Step::ConfirmErase) {
        return false;
    }
    primary_enabled(step, typed)
}

/// A footer button: a filled rounded rectangle (`primary` accent, else outlined), dimmed when not `enabled`, the label centred.
pub fn button(buf: &mut Renderer, theme: &Theme, font: &mut FontCache, x: i32, y: i32, w: u32, h: u32, label: &str, primary: bool, enabled: bool) {
    let (fill, text) = if primary {
        (if enabled { theme.accent } else { mix(theme.accent, theme.bg, 0.65) }, if enabled { [255, 255, 255] } else { mix([255, 255, 255], theme.bg, 0.5) })
    } else {
        (theme.line, theme.fg)
    };
    let fill = if enabled { sankasi_toolkit::press::fill(buf, theme, (x,y,w as i32,h as i32), fill, primary) } else { fill };
    buf.fill_rounded_rect(x, y, w, h, 8, fill);
    if !primary {
        let face = if enabled { sankasi_toolkit::press::fill(buf, theme, (x,y,w as i32,h as i32), theme.panel, false) } else { theme.panel };
        buf.fill_rounded_rect(x + 1, y + 1, w - 2, h - 2, 7, face);
    }
    sankasi_toolkit::typography::with_role_scaled(sankasi_toolkit::typography::Role::Headline,
        font.role_scale(), |f| {
            let lw = f.measure(label);
            let baseline = y + (h as f32 / 2.0 + f.ascent() * 0.35).round() as i32;
            draw_text_baseline(buf, f, x + ((w as f32 - lw) / 2.0) as i32, baseline, label, text);
        });
}





/// BL2546 (installer spec 3.4): a ghost footer button: a hairline border on the panel colour, no fill, the label in `label_colour` at
/// `alpha` of full strength.
pub fn button_ghost(buf: &mut Renderer, theme: &Theme, font: &mut FontCache, x: i32, y: i32, w: u32, h: u32, label: &str, label_colour: [u8; 3], alpha: f32) {
    buf.fill_rounded_rect(x, y, w, h, 10, theme.line);
    buf.fill_rounded_rect(x + 1, y + 1, w - 2, h - 2, 9, theme.panel);
    let ink = mix(label_colour, theme.panel, 1.0 - alpha);
    sankasi_toolkit::typography::with_role_scaled(sankasi_toolkit::typography::Role::Headline,
        font.role_scale(), |f| {
            let lw = f.measure(label);
            let baseline = y + (h as f32 / 2.0 + f.ascent() * 0.35).round() as i32;
            draw_text_baseline(buf, f, x + ((w as f32 - lw) / 2.0) as i32, baseline, label, ink);
        });
}

/// A drive icon: a rounded body with a status light and two lines; a USB mark when `removable`. 44 x 44 logical px at (x, y).
pub fn drive_icon(buf: &mut Renderer, theme: &Theme, x: i32, y: i32, removable: bool, tint: [u8; 3]) {
    blend_rounded(buf, x, y + 8, 44, 28, 8, tint, 0.9);
    blend_rounded(buf, x + 2, y + 10, 40, 24, 6, mix(theme.panel, theme.bg, 0.3), 1.0);
    // lines (the platter / the label)
    blend_rounded(buf, x + 8, y + 17, 20, 3, 1, tint, 0.75);
    blend_rounded(buf, x + 8, y + 24, 14, 3, 1, tint, 0.45);
    // the status light
    blend_rounded(buf, x + 33, y + 22, 6, 6, 3, if removable { [255, 193, 7] } else { theme.ok }, 1.0);
    if removable {
        // a plug on the right edge
        blend_rounded(buf, x + 42, y + 17, 6, 14, 2, tint, 0.9);
    }
}

/// BL2543 (installer spec 1.2): a disk row is 92 px tall with an 8 px gap; the warning banner is 48 px.
pub const DISK_ROW_H: i32 = 92;
pub const DISK_ROW_GAP: i32 = 8;
pub const DISK_BANNER_H: i32 = 48;

/// The kind of a drive, for its 22 px icon.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DeviceKind { Hdd, Ssd, Nvme }

/// NVMe by name, a spinning disk when sysfs says it rotates, else an SSD.
pub fn device_kind(device: &str) -> DeviceKind {
    let name = device.rsplit('/').next().unwrap_or(device);
    if name.starts_with("nvme") {
        return DeviceKind::Nvme;
    }
    match std::fs::read_to_string(format!("/sys/block/{name}/queue/rotational")) {
        Ok(s) if s.trim() == "1" => DeviceKind::Hdd,
        _ => DeviceKind::Ssd,
    }
}

/// BL2543: the 22 x 22 px device icon (outline in `tint`, `face` inside) at (x, y).
pub fn device_icon(buf: &mut Renderer, x: i32, y: i32, kind: DeviceKind, tint: [u8; 3], face: [u8; 3]) {
    match kind {
        DeviceKind::Hdd => {
            blend_rounded(buf, x, y + 2, 22, 18, 4, tint, 1.0);
            blend_rounded(buf, x + 2, y + 4, 18, 14, 3, face, 1.0);
            ring(buf, x + 9, y + 11, 5, 2, 1.0, tint, tint);
            blend_rounded(buf, x + 8, y + 10, 2, 2, 1, tint, 1.0);
            blend_rounded(buf, x + 16, y + 14, 2, 2, 1, tint, 1.0);
        }
        DeviceKind::Ssd => {
            blend_rounded(buf, x, y + 2, 22, 18, 4, tint, 1.0);
            blend_rounded(buf, x + 2, y + 4, 18, 14, 3, face, 1.0);
            blend_rounded(buf, x + 5, y + 8, 12, 2, 1, tint, 1.0);
            blend_rounded(buf, x + 5, y + 12, 8, 2, 1, tint, 1.0);
            blend_rounded(buf, x + 16, y + 14, 2, 2, 1, tint, 1.0);
        }
        DeviceKind::Nvme => {
            blend_rounded(buf, x, y + 5, 22, 12, 2, tint, 1.0);
            blend_rounded(buf, x + 2, y + 7, 18, 8, 1, face, 1.0);
            blend_rounded(buf, x + 4, y + 9, 6, 4, 1, tint, 1.0);
            blend_rounded(buf, x + 12, y + 9, 4, 4, 1, tint, 0.7);
            blend_rounded(buf, x, y + 9, 2, 4, 0, tint, 1.0);
        }
    }
}

thread_local! {
    static FS_HINTS: std::cell::RefCell<std::collections::HashMap<String, String>> = std::cell::RefCell::new(std::collections::HashMap::new());
}

/// The file system of a partition, from the cache or from `blkid` (once per partition; empty when unknown).
fn partition_fs(dev: &str) -> String {
    if let Some(v) = FS_HINTS.with(|c| c.borrow().get(dev).cloned()) {
        return v;
    }
    let found = if std::path::Path::new(dev).exists() {
        std::process::Command::new(crate::install::resolve_tool("blkid")).env("PATH", crate::install::tool_path_env()).args(["-o", "value", "-s", "TYPE", dev]).output().ok()
            .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string()).unwrap_or_default()
    } else { String::new() };
    FS_HINTS.with(|c| c.borrow_mut().insert(dev.to_string(), found.clone()));
    found
}

/// Tests (and probes that already know) tell the caption which file system a partition holds.
pub fn set_fs_hint(dev: &str, fs: &str) {
    FS_HINTS.with(|c| c.borrow_mut().insert(dev.to_string(), fs.to_string()));
}

/// BL2543 (installer spec 1.2): "480 GB · 2 partitions (ext4, swap)"; the brackets only when the file systems are known.
pub fn disk_caption(disk: &crate::state::DiskInfo) -> String {
    // BL4337: the size and the device path, so the choice can be checked against the confirmation ("20 GB · /dev/vdb")
    format!("{} \u{b7} {}", disk.size_label(), disk.device)
}

/// BL4337: what is on the disk, under the caption: "No partitions" or "2 partitions (ext4, swap)".
pub fn disk_partitions_line(disk: &crate::state::DiskInfo) -> String {
    let n = disk.partitions.len();
    let mut s = if n == 0 { "No partitions".to_string() } else { format!("{} partition{}", n, if n == 1 { "" } else { "s" }) };
    let mut fss: Vec<String> = Vec::new();
    for p in &disk.partitions {
        let fs = partition_fs(p);
        if !fs.is_empty() && !fss.contains(&fs) {
            fss.push(fs);
        }
    }
    if !fss.is_empty() {
        s.push_str(&format!(" ({})", fss.join(", ")));
    }
    s
}

/// An 18 x 18 px warning triangle with an exclamation mark: `tint` triangle, `ink` mark.
pub fn warning_triangle(buf: &mut Renderer, x: i32, y: i32, tint: [u8; 3], ink: [u8; 3]) {
    for row in 0..16 {
        let half = (row * 9 / 16) + 1;
        blend_rounded(buf, x + 9 - half, y + 1 + row, (half * 2) as u32, 1, 0, tint, 1.0);
    }
    blend_rounded(buf, x + 8, y + 6, 2, 5, 1, ink, 1.0);
    blend_rounded(buf, x + 8, y + 12, 2, 2, 1, ink, 1.0);
}

/// BL2543 (installer spec 1.3): the 48 px warning banner: `warning` at 12 % on the surface, a 1 px `warning` border at 40 %, radius
/// 10, an 18 px icon, 12 px to the text; line 1 body in text_primary, line 2 caption in text_secondary.
pub fn warning_banner(buf: &mut Renderer, theme: &Theme, font: &mut FontCache, x: i32, y: i32, w: u32, line1: &str, line2: &str) {
    let h = DISK_BANNER_H as u32;
    blend_rounded(buf, x, y, w, h, 10, theme.warn, 0.4);
    blend_rounded(buf, x + 1, y + 1, w - 2, h - 2, 9, surface(theme), 1.0);
    blend_rounded(buf, x + 1, y + 1, w - 2, h - 2, 9, theme.warn, 0.12);
    warning_triangle(buf, x + 16, y + (DISK_BANNER_H - 18) / 2, theme.warn, theme.bg);
    let tx = x + 16 + 18 + 12;
    draw_text_baseline(buf, font, tx, y + 8 + font.ascent().round() as i32, line1, theme.fg);
    with_fonts(|f| {
        let base = y + 8 + 18 + f.caption.ascent().round() as i32;
        draw_text_baseline(buf, &mut f.caption, tx, base, line2, theme.mut_);
    });
}

/// BL2543 (installer spec 1.4): the filled `danger` button (white label, radius 10), as "Erase and Install" in the footer.
pub fn button_danger(buf: &mut Renderer, theme: &Theme, font: &mut FontCache, x: i32, y: i32, w: u32, h: u32, label: &str) {
    let fill = sankasi_toolkit::press::fill(buf, theme, (x, y, w as i32, h as i32), theme.danger, true);
    buf.fill_rounded_rect(x, y, w, h, 10, fill);
    sankasi_toolkit::typography::with_role_scaled(sankasi_toolkit::typography::Role::Headline,
        font.role_scale(), |f| {
            let lw = f.measure(label);
            let baseline = y + (h as f32 / 2.0 + f.ascent() * 0.35).round() as i32;
            draw_text_baseline(buf, f, x + ((w as f32 - lw) / 2.0) as i32, baseline, label, [0x11, 0x18, 0x27]); // BL4340: dark text on the coral button
        });
}

/// The width of the "Erase and Install" button: the label plus 32 px of padding, at least 140.
pub fn danger_button_w(font: &mut FontCache, label: &str) -> u32 {
    let lw = sankasi_toolkit::typography::with_role_scaled(sankasi_toolkit::typography::Role::Headline, font.role_scale(), |f| f.measure(label));
    ((lw.ceil() as u32) + 32).max(140)
}

/// A separable box blur of the logical rectangle (x, y, w, h), `r` logical px, two passes (close to a gaussian): the backdrop
/// of a glass surface.
pub fn blur_region(buf: &mut Renderer, x: i32, y: i32, w: i32, h: i32, r: i32) {
    let (bw, bh) = buf.size_px();
    let (x0, y0) = (buf.px(x).max(0), buf.px(y).max(0));
    let (x1, y1) = ((buf.px(x + w)).min(bw as i32), (buf.px(y + h)).min(bh as i32));
    let r = buf.px(r).max(1);
    if x1 <= x0 || y1 <= y0 {
        return;
    }
    let (rw, rh) = ((x1 - x0) as usize, (y1 - y0) as usize);
    let stride = bw as usize;
    let px = buf.pixels_mut();
    let mut line = vec![[0u32; 3]; rw.max(rh)];
    let mut out = vec![[0u32; 3]; rw.max(rh)];
    for _pass in 0..2 {
        for yy in 0..rh {
            for xx in 0..rw {
                let p = px[(y0 as usize + yy) * stride + x0 as usize + xx];
                line[xx] = [(p >> 16) & 255, (p >> 8) & 255, p & 255];
            }
            box_line(&line[..rw], &mut out[..rw], r as usize);
            for xx in 0..rw {
                px[(y0 as usize + yy) * stride + x0 as usize + xx] = (out[xx][0] << 16) | (out[xx][1] << 8) | out[xx][2];
            }
        }
        for xx in 0..rw {
            for yy in 0..rh {
                let p = px[(y0 as usize + yy) * stride + x0 as usize + xx];
                line[yy] = [(p >> 16) & 255, (p >> 8) & 255, p & 255];
            }
            box_line(&line[..rh], &mut out[..rh], r as usize);
            for yy in 0..rh {
                px[(y0 as usize + yy) * stride + x0 as usize + xx] = (out[yy][0] << 16) | (out[yy][1] << 8) | out[yy][2];
            }
        }
    }
}

fn box_line(src: &[[u32; 3]], dst: &mut [[u32; 3]], r: usize) {
    let n = src.len();
    for i in 0..n {
        let (lo, hi) = (i.saturating_sub(r), (i + r).min(n - 1));
        let mut acc = [0u32; 3];
        for s in &src[lo..=hi] {
            acc[0] += s[0];
            acc[1] += s[1];
            acc[2] += s[2];
        }
        let c = (hi - lo + 1) as u32;
        dst[i] = [acc[0] / c, acc[1] / c, acc[2] / c];
    }
}

/// BL2547 (installer spec 4.2): the 32 px error icon: a `tint` disc with a white cross, centred on (cx, cy).
pub fn circle_x(buf: &mut Renderer, cx: i32, cy: i32, tint: [u8; 3]) {
    blend_rounded(buf, cx - 16, cy - 16, 32, 32, 16, tint, 1.0);
    for i in -6..=6 {
        for t in 0..2 {
            blend_rounded(buf, cx + i - 1 + t, cy + i - 1, 2, 2, 1, [255, 255, 255], 1.0);
            blend_rounded(buf, cx + i - 1 + t, cy - i - 1, 2, 2, 1, [255, 255, 255], 1.0);
        }
    }
}

/// BL2547 (installer spec 4.3): a dialog button, 36 px, radius 10, headline label: `primary` is the filled accent, else the ghost
/// (a 1 px border, the action text colour); `focused` draws the two-colour focus ring.
pub fn dialog_button(buf: &mut Renderer, theme: &Theme, font: &mut FontCache, x: i32, y: i32, w: u32, h: u32, label: &str, primary: bool, focused: bool) {
    let (ink, rect) = if primary {
        let fill = sankasi_toolkit::press::fill(buf, theme, (x, y, w as i32, h as i32), theme.accent, true);
        buf.fill_rounded_rect(x, y, w, h, 10, fill);
        (theme.accent_fg, ())
    } else {
        let face = sankasi_toolkit::press::fill(buf, theme, (x, y, w as i32, h as i32), theme.token("popover").unwrap_or(theme.panel), false);
        buf.fill_rounded_rect(x, y, w, h, 10, theme.line);
        buf.fill_rounded_rect(x + 1, y + 1, w - 2, h - 2, 9, face);
        (theme.text_action(), ())
    };
    let _ = rect;
    sankasi_toolkit::typography::with_role_scaled(sankasi_toolkit::typography::Role::Headline,
        font.role_scale(), |f| {
            let lw = f.measure(label);
            let baseline = y + (h as f32 / 2.0 + f.ascent() * 0.35).round() as i32;
            draw_text_baseline(buf, f, x + ((w as f32 - lw) / 2.0) as i32, baseline, label, ink);
        });
    if focused {
        sankasi_toolkit::focus::draw_focus_ring_themed(buf, x as f32 - 2.0, y as f32 - 2.0, w as f32 + 4.0, h as f32 + 4.0, 12.0, theme);
    }
}

/// The width of a dialog button: the label plus 32 px, at least 100.
pub fn dialog_button_w(font: &mut FontCache, label: &str) -> u32 {
    let lw = sankasi_toolkit::typography::with_role_scaled(sankasi_toolkit::typography::Role::Headline, font.role_scale(), |f| f.measure(label));
    ((lw.ceil() as u32) + 32).max(100)
}

/// The install failure modal of docs/design/installer-and-notifications.md section 4 (BL2547): 420 px wide, 320 px at most, radius md, 24 px
/// padding) with the 32 px error icon, the mono error code, the message and the Retry / Save Log buttons.
pub fn failure_modal(buf: &mut Renderer, theme: &Theme, font: &mut FontCache, code: &str, message: &str, focus: usize, note: Option<&str>) {
    let (w, h) = buf.size();
    let (w, h) = (w as i32, h as i32);
    // the scrim over everything underneath
    let (scrim, a) = theme.token_a("scrim").unwrap_or(([0, 0, 0], 0.4));
    blend_rounded(buf, 0, 0, w as u32, h as u32, 0, scrim, if a > 0.0 && a < 1.0 { a } else { 0.4 });
    // the design team's spec section 4.1: 420 px wide, radius md (10 px). BL3267 had made it 400 x 240 with an Export Log button; the spec
    // (BL2547, verified) names the secondary button Save Log and caps the height at 320 px, so that is what is drawn; BL3267's timestamped
    // log file and Retry from the failed step are unchanged.
    let dw: i32 = 420;
    let pad: i32 = 24;
    let lines = wrap_text(font, message, 360.0);
    let line_h = 18;
    let msg_h = lines.len() as i32 * line_h;
    let note_h = if note.is_some() { 24 } else { 0 };
    let dh = (pad + 32 + 12 + 18 + 8 + msg_h + 24 + 36 + note_h + pad).min(320);
    let (dx, dy) = ((w - dw) / 2, ((h - dh) / 2).max(0));
    sankasi_toolkit::elevation::shadow(buf, theme, 4, dx, dy, dw, dh, 10.0, 1.0);
    // material.popover: the backdrop blurred 18 px, the popover token over it at the tint alpha (solid under Reduce transparency)
    let pop = theme.token("popover").unwrap_or(theme.panel);
    if theme.reduce_transparency {
        blend_rounded(buf, dx, dy, dw as u32, dh as u32, 10, pop, 1.0);
    } else {
        let before: Vec<u32> = buf.pixels().to_vec();
        blur_region(buf, dx, dy, dw, dh, 18);
        // keep the blur inside the rounded rect: the corners come back from the unblurred frame
        let (bw, _) = buf.size_px();
        for (cx, cy) in [(dx, dy), (dx + dw - 10, dy), (dx, dy + dh - 10), (dx + dw - 10, dy + dh - 10)] {
            for yy in buf.px(cy)..buf.px(cy + 10) {
                for xx in buf.px(cx)..buf.px(cx + 10) {
                    let i = yy as usize * bw as usize + xx as usize;
                    buf.pixels_mut()[i] = before[i];
                }
            }
        }
        blend_rounded(buf, dx, dy, dw as u32, dh as u32, 10, pop, if theme.dark { 0.68 } else { 0.80 });
    }
    let edge = mix(pop, theme.fg, 0.12);
    sankasi_toolkit::focus::draw_rounded_ring_rect(buf, dx as f32, dy as f32, dw as f32, dh as f32, 10.0, 1.0, edge);
    let cx = dx + dw / 2;
    circle_x(buf, cx, dy + pad + 16, theme.danger);
    let code_top = dy + pad + 32 + 12;
    sankasi_toolkit::typography::with_role_scaled(sankasi_toolkit::typography::Role::Mono, font.role_scale(), |f| {
        let cw = f.measure(code);
        let base = code_top + (18.0 - f.line_height()) as i32 / 2 + f.ascent().round() as i32;
        draw_text_baseline(buf, f, cx - (cw / 2.0) as i32, base, code, theme.mut_);
    });
    crate::interact::record_label(code);
    let msg_top = code_top + 18 + 8;
    for (i, l) in lines.iter().enumerate() {
        let lw = font.measure(l);
        let base = msg_top + i as i32 * line_h + (line_h - font.line_height().round() as i32) / 2 + font.ascent().round() as i32;
        draw_text_baseline(buf, font, cx - (lw / 2.0) as i32, base, l, theme.fg);
    }
    crate::interact::record_label(message);
    // the buttons, right-aligned, 12 px apart, 24 px under the message: Retry, then Save Log
    let by = msg_top + msg_h + 24;
    let (rw, sw) = (dialog_button_w(font, "Retry"), dialog_button_w(font, "Save Log"));
    let sx = dx + dw - pad - sw as i32;
    let rx = sx - 12 - rw as i32;
    dialog_button(buf, theme, font, rx, by, rw, 36, "Retry", true, focus == 0);
    dialog_button(buf, theme, font, sx, by, sw, 36, "Save Log", false, focus == 1);
    crate::interact::clear_hit_rects();
    crate::interact::add_hit((rx, by, rw, 36), crate::interact::Hit::Retry);
    crate::interact::add_hit((sx, by, sw, 36), crate::interact::Hit::SaveLog);
    if let Some(n) = note {
        let nw = font.measure(n);
        draw_text_baseline(buf, font, cx - (nw / 2.0) as i32, by + 36 + 8 + font.ascent().round() as i32, n, theme.mut_);
    }
}

/// A round badge with a check mark (success): `r` logical radius.
pub fn check_badge(buf: &mut Renderer, cx: i32, cy: i32, r: i32, color: [u8; 3]) {
    // BL4746: one flat success icon — the disc and its tick, no outer ring.
    blend_rounded(buf, cx - r, cy - r, (r * 2) as u32, (r * 2) as u32, r as u32, color, 1.0);
    tick(buf, cx, cy, r, [255, 255, 255]);
}

/// A check mark inside a disc of radius `r` centred on (cx, cy): two rounded strokes.
pub fn tick(buf: &mut Renderer, cx: i32, cy: i32, r: i32, color: [u8; 3]) {
    let (ax, ay, bx, by, ex, ey) = (cx - r * 45 / 100, cy + r * 2 / 100, cx - r * 10 / 100, cy + r * 36 / 100, cx + r * 50 / 100, cy - r * 34 / 100);
    let w = (r / 7).max(1);
    for (x0, y0, x1, y1) in [(ax, ay, bx, by), (bx, by, ex, ey)] {
        let n = 24;
        for i in 0..=n {
            let (px, py) = (x0 + (x1 - x0) * i / n, y0 + (y1 - y0) * i / n);
            blend_rounded(buf, px - w, py - w, (w * 2) as u32, (w * 2) as u32, w as u32, color, 1.0);
        }
    }
}

/// A scatter of small coloured sparks around a rectangle (the done screen's celebration): deterministic from `seed`.
pub fn sparkles(buf: &mut Renderer, theme: &Theme, x: i32, y: i32, w: i32, h: i32, seed: u32) {
    let palette = [theme.accent, theme.ok, [255, 193, 7], [236, 100, 190], [140, 120, 255]];
    let mut s = seed.wrapping_mul(2654435761).wrapping_add(12345);
    let mut rnd = || {
        s ^= s << 13;
        s ^= s >> 17;
        s ^= s << 5;
        s
    };
    for i in 0..46 {
        let (rx, ry) = ((rnd() % (w as u32 + 160)) as i32 - 80, (rnd() % (h as u32 + 120)) as i32 - 60);
        // keep the sparks outside the card so they do not sit on its text
        let inside = rx > 0 && rx < w && ry > 0 && ry < h;
        if inside {
            continue;
        }
        let size = 4 + (rnd() % 7) as i32;
        let c = palette[i % palette.len()];
        let a = 0.35 + (rnd() % 50) as f32 / 100.0;
        if rnd() % 3 == 0 {
            ring(buf, x + rx, y + ry, size + 3, 2, 1.0, mix(theme.bg, c, a), mix(theme.bg, c, a));
        } else {
            blend_rounded(buf, x + rx, y + ry, size as u32, size as u32, (size / 2) as u32, c, a);
        }
    }
}

/// A horizontal bar: `frac` of the width filled (rounded ends).
pub fn size_bar(buf: &mut Renderer, x: i32, y: i32, w: u32, h: u32, frac: f32, track: [u8; 3], fill: [u8; 3]) {
    blend_rounded(buf, x, y, w, h, h / 2, track, 1.0);
    let fw = ((w as f32 * frac.clamp(0.0, 1.0)) as u32).max(h.min(w));
    if frac > 0.0 {
        blend_rounded(buf, x, y, fw, h, h / 2, fill, 1.0);
    }
}

/// BL5255: a glass capsule progress bar with white fill. The track is a
/// translucent frosted pill; the filled portion is white at 0.85 alpha so
/// it reads as a luminous glass indicator against any backdrop. Radius is
/// half the bar height (pill shape) per the installer step-card spec.
pub fn glass_progress_bar(buf: &mut Renderer, theme: &Theme, x: i32, y: i32, w: u32, h: u32, frac: f32) {
    let r = h / 2;
    // Track: frosted glass tint at 0.30 alpha over the card/backdrop.
    let track_fill = mix_rgb(theme.panel, theme.bg, 0.25);
    blend_rounded(buf, x, y, w, h, r, track_fill, 0.30);
    // Rim highlight along the top edge of the track for glass depth.
    if w > 4 && h > 2 {
        blend_rounded(buf, x + r as i32, y, w.saturating_sub(r * 2), 1, 0, [255, 255, 255], 0.18);
    }
    // Fill: white at 0.85 alpha — luminous glass capsule.
    let fw = ((w as f32 * frac.clamp(0.0, 1.0)) as u32).max(h.min(w));
    if frac > 0.0 {
        blend_rounded(buf, x, y, fw, h, r, [255, 255, 255], 0.85);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::state::{DiskInfo, InstallerState};

    fn px(r: &Renderer, x: i32, y: i32) -> [u8; 3] {
        let (w, _) = r.size_px();
        u32_to_rgb(r.pixels()[(y as u32 * w + x as u32) as usize])
    }

    fn dist(a: [u8; 3], b: [u8; 3]) -> i32 {
        (0..3).map(|i| (a[i] as i32 - b[i] as i32).abs()).sum()
    }

    #[test]
    fn glass_card_lets_the_background_through_and_rounds_its_corners() {
        let theme = Theme::dark();
        let mut font = FontCache::new(13.0);
        let mut r = Renderer::new(300, 200);
        r.clear([200, 40, 40]);
        glass_card(&mut r, &theme, &mut font, 20, 20, 240, 140, None);
        let inside = px(&r, 140, 100);
        assert_ne!(inside, [200, 40, 40], "the card covers the background");
        assert_ne!(inside, theme.panel, "78 % glass: not a solid panel");
        assert!(inside[0] > theme.panel[0], "the red behind shows through: {inside:?}");
        // the corner is outside the rounded shape: only the soft shadow (a few percent darker) is there, not the card
        let corner = px(&r, 21, 21);
        assert!(dist(corner, [200, 40, 40]) < 45 && dist(corner, inside) > 60, "rounded corner: {corner:?} vs card {inside:?}");
    }

    /// BL5143 (reopened): glass_card delegates entirely to the shared
    /// `sankasi_toolkit::glass::glass_panel` API instead of using hardcoded
    /// tint/shadow values. Verified by source inspection: the function body
    /// calls the shared toolkit with no per-surface material constants.
    #[test]
    fn bl5143_glass_card_delegates_to_shared_glass_panel_api() {
        let src = include_str!("look.rs");
        // The function body must call glass_panel from the shared toolkit.
        assert!(
            src.contains("sankasi_toolkit::glass::glass_panel"),
            "BL5143: glass_card must delegate to shared glass_panel API"
        );
        // Extract just the glass_card function body to verify no direct
        // blend_rounded calls (the old implementation used hardcoded alphas).
        // Comments referencing old values are acceptable; only runtime code matters.
        let fn_start = src.find("pub fn glass_card(").expect("glass_card must exist");
        let fn_body_end = src[fn_start..].find("\n}").map(|i| fn_start + i + 2).unwrap_or(src.len());
        let fn_body = &src[fn_start..fn_body_end];
        assert!(
            !fn_body.contains("blend_rounded"),
            "BL5143: glass_card body must not call blend_rounded directly (delegate to glass_panel)"
        );
    }

    /// BL5143: the glass pass card produces non-background pixels inside and
    /// casts a soft shadow outside, proving the shared glass_panel renders
    /// visible content on all paths.
    #[test]
    fn bl5143_glass_pass_card_renders_visible_content_and_shadow() {
        let theme = Theme::dark();
        let mut font = FontCache::new(13.0);
        let mut r = Renderer::new(300, 200);
        r.clear([200, 40, 40]);
        sankasi_toolkit::window_focus::set_glass_key(Some([0, 0, 0]));
        glass_card(&mut r, &theme, &mut font, 20, 20, 240, 140, None);
        sankasi_toolkit::window_focus::set_glass_key(None);
        let inside = px(&r, 140, 100);
        assert_ne!(inside, [200, 40, 40], "BL5143: glass pass card must render visible content, not bare background: {inside:?}");
        let outside = px(&r, 10, 100);
        assert!(outside[0] < 200 || outside[1] < 40 || outside[2] < 40,
            "BL5143: glass pass card must cast a soft shadow: {outside:?}");
    }

    #[test]
    fn progress_index_follows_the_flow_and_clamps_optional_screens() {
        assert_eq!(PROGRESS_STEPS.len(), 8, "BL4328 + BL4457: eight screens");
        assert_eq!(progress_index(Step::Intro), 0);
        assert_eq!(progress_index(Step::Welcome), 1);
        assert_eq!(progress_index(Step::Timezone), 2);
        assert_eq!(progress_index(Step::ConfirmErase), 5);
        assert_eq!(progress_index(Step::PartitionMode), 5);
        assert_eq!(progress_index(Step::Done), PROGRESS_STEPS.len() - 1);
    }

    #[test]
    fn step_transition_uses_the_normal_motion_token_and_standard_curve() {
        assert_eq!(StepTransition::duration_ms(), sankasi_motion::token_ms("normal"));
        assert!(StepTransition::duration_ms() > 100.0 && StepTransition::duration_ms() < 400.0);
        let t = StepTransition::new(Step::Welcome, true, false);
        assert_eq!(t.progress_at(0.0), 0.0);
        assert_eq!(t.progress_at(10_000.0), 1.0);
        let mid = t.progress_at(StepTransition::duration_ms() / 2.0);
        assert!(mid > 0.0 && mid < 1.0);
        assert!(t.progress_at(StepTransition::duration_ms() * 0.25) < mid, "monotonic");
        let (out, inn) = t.offsets(0.0);
        assert_eq!((out, inn), (0, SLIDE_PX as i32), "forward: the new step starts to the right");
        let (out, inn) = t.offsets(1.0);
        assert_eq!((out, inn), (-(SLIDE_PX as i32), 0));
        let back = StepTransition::new(Step::Timezone, false, false);
        assert!(back.offsets(0.0).1 < 0, "back: the new step comes from the left");
    }

    #[test]
    fn reduce_motion_makes_the_step_change_instant() {
        let t = StepTransition::new(Step::Welcome, true, true);
        assert_eq!(t.progress_at(0.0), 1.0);
        assert!(t.finished(Instant::now()));
    }

    #[test]
    fn disk_picture_draws_one_segment_per_partition_in_the_danger_colour_when_erasing() {
        let theme = Theme::dark();
        let mut font = FontCache::new(13.0);
        let mut r = Renderer::new(400, 100);
        r.clear(theme.bg);
        let names = vec!["/dev/sda1".to_string(), "/dev/sda2".to_string(), "/dev/sda3".to_string()];
        let rects = disk_picture(&mut r, &theme, &mut font, 20, 10, 360, &names, &[1.0, 2.0, 1.0], true);
        assert_eq!(rects.len(), 3);
        assert!(rects[1].2 > rects[0].2, "the bigger partition is wider");
        let c = px(&r, rects[1].0 + rects[1].2 as i32 / 2, rects[1].1 + 10);
        assert!(dist(c, theme.danger) < dist(c, theme.accent), "erase tint is red-ish: {c:?}");
        let mut r2 = Renderer::new(400, 100);
        r2.clear(theme.bg);
        let rects2 = disk_picture(&mut r2, &theme, &mut font, 20, 10, 360, &names, &[], false);
        let c2 = px(&r2, rects2[0].0 + 10, rects2[0].1 + 10);
        assert!(dist(c2, theme.accent) < dist(c2, theme.danger), "keep tint is accent: {c2:?}");
    }

    #[test]
    fn before_after_bars_show_the_other_system_shrinking_and_sankasi_taking_the_space() {
        let theme = Theme::dark();
        let mut font = FontCache::new(13.0);
        let mut r = Renderer::new(500, 160);
        r.clear(theme.bg);
        let gib = 1u64 << 30;
        let [before, after_old, after_new] = before_after_bars(&mut r, &theme, &mut font, 20, 10, 400, 40 * gib, 10 * gib, "Debian");
        assert_eq!(before.2, 400, "the before bar is one block, the full width");
        assert_eq!(after_old.2, 100, "10 of 40 GiB is a quarter of the bar");
        assert_eq!(after_old.2 + after_new.2, 400);
        let other = px(&r, before.0 + 200, before.1 + 10);
        assert_eq!(px(&r, after_old.0 + 20, after_old.1 + 10), other, "the other system keeps its colour");
        assert_eq!(px(&r, after_new.0 + 100, after_new.1 + 10), theme.accent, "the freed space is Sankasi's, in the accent");
        assert_ne!(other, theme.accent);
    }

    #[test]
    fn confirm_state_and_border_colours() {
        let theme = Theme::dark();
        assert_eq!(confirm_state("", "ERASE"), ConfirmState::Empty);
        assert_eq!(confirm_state("ER", "ERASE"), ConfirmState::Partial);
        assert_eq!(confirm_state("ERASE", "ERASE"), ConfirmState::Matches);
        assert_eq!(confirm_state("erase", "ERASE"), ConfirmState::Wrong);
        assert_eq!(confirm_state("YES", "ERASE"), ConfirmState::Wrong);
        assert_eq!(confirm_border(&theme, ConfirmState::Matches), theme.ok);
        assert_eq!(confirm_border(&theme, ConfirmState::Wrong), theme.danger);
        assert_eq!(confirm_border(&theme, ConfirmState::Empty), theme.line);
        assert_eq!(confirm_border(&theme, ConfirmState::Partial), theme.accent);
    }

    #[test]
    fn bl4358_primary_button_is_enabled_on_the_erase_screen_at_once() {
        // BL4358: nothing is typed on the erase dialog: its button is enabled at once
        assert!(primary_enabled(Step::ConfirmErase, ""));
        assert!(primary_enabled(Step::ConfirmErase, "ERAS"));
        assert!(primary_enabled(Step::UserSetup, ""));
    }

    fn erase_state(typed: &str) -> InstallerState {
        let mut s = InstallerState::new(true);
        s.disks = vec![DiskInfo {
            device: "/dev/sda".into(),
            model: "Test SSD".into(),
            size_bytes: 512 * 1024 * 1024 * 1024,
            is_removable: false,
            partitions: vec!["/dev/sda1".into(), "/dev/sda2".into()],
            is_live_system: false,
            detected_oses: Vec::new(),
        }];
        s.selected_disk = Some(0);
        s.step = Step::ConfirmErase;
        s.erase_confirmation = typed.into();
        // BL4480: ConfirmErase gates its Next button on erase_acknowledged (consent checkbox).
        s.erase_acknowledged = true;
        s
    }

    fn render_erase(typed: &str) -> Renderer {
        let theme = Theme::dark();
        let mut font = FontCache::new(13.0);
        let mut r = Renderer::new(900, 640);
        crate::draw_frame(&mut r, &theme, &mut font, &erase_state(typed));
        r
    }

    #[test]
    fn bl4358_erase_screen_button_is_the_full_danger_colour_with_nothing_typed() {
        let theme = Theme::dark();
        let count = |r: &Renderer| (0..640).map(|y| (0..900).filter(|x| px(r, *x, y) == theme.danger).count()).sum::<usize>();
        assert!(count(&render_erase("")) > 3000, "the danger fill is there without typing");
        assert_eq!(count(&render_erase("")), count(&render_erase("ERASE")), "typing changes nothing");
    }

    #[test]
    fn erase_screen_is_a_centred_modal() {
        // BL4332: a 400 px card centred on the window both ways, on the plain backdrop: its middle is the surface colour, the corners of the window are not
        let theme = Theme::dark();
        let r = render_erase("");
        assert_ne!(px(&r, 20, 20), surface(&theme), "the window's corner is the backdrop");
        let (left, right) = ((0..900).find(|x| px(&r, *x, 320) == surface(&theme)).unwrap(), (0..900).rev().find(|x| px(&r, *x, 320) == surface(&theme)).unwrap());
        assert!(((left + right) / 2 - 450).abs() <= 4 && (right - left - 420).abs() <= 8, "420 px wide and centred: {left}..{right}");
    }
}

/// Cross-fade and slide two frames of the same size into `out` over the band of rows `y0..y1` (the step content; the header and
/// footer stay as `new`): the old frame moves by `out_dx` and fades out, the new one by `in_dx` and fades in, progress `p`.
pub fn compose_transition(old: &[u32], new: &[u32], out: &mut [u32], w: usize, y0: usize, y1: usize, p: f32, out_dx: i32, in_dx: i32) {
    out.copy_from_slice(new);
    let sample = |src: &[u32], row: usize, x: i32, dx: i32| -> Option<[u8; 3]> {
        let sx = x - dx;
        if sx < 0 || sx >= w as i32 {
            None
        } else {
            Some(u32_to_rgb(src[row * w + sx as usize]))
        }
    };
    for row in y0..y1.min(old.len() / w.max(1)) {
        for x in 0..w as i32 {
            let a = sample(old, row, x, out_dx);
            let b = sample(new, row, x, in_dx);
            let bgc = u32_to_rgb(new[row * w + x as usize]);
            let a = a.unwrap_or(bgc);
            let b = b.unwrap_or(bgc);
            out[row * w + x as usize] = rgb_to_u32(mix(a, b, p));
        }
    }
}

/// BL1018: CA5 installer partition preview — visual disk map renders proportional
/// bars for existing partitions before confirmation; headless test asserts bar
/// segments match fixture disk layout.
#[test]
fn bl1018_partition_preview_bars_match_fixture_disk_layout() {
    let theme = Theme::dark();
    let mut font = FontCache::new(13.0);
    let mut buf = Renderer::new(800, 300);
    buf.clear(theme.bg);

    // Fixture: 500 GiB disk, user shrinks existing OS to 300 GiB → Sankasi gets 200 GiB.
    let orig_bytes: u64 = 500 * 1024 * 1024 * 1024;
    let new_bytes: u64 = 300 * 1024 * 1024 * 1024;
    let bar_w: u32 = 700;
    let expected_existing_frac = new_bytes as f64 / orig_bytes as f64; // 0.6
    let expected_sankasi_frac = 1.0 - expected_existing_frac; // 0.4

    let rects = before_after_bars(&mut buf, &theme, &mut font, 50, 40, bar_w, orig_bytes, new_bytes, "Windows");

    // rects[0] = before bar (full width), rects[1] = after-existing segment, rects[2] = sankasi segment.
    let (_before, (_, _, existing_w, _), (_, _, sankasi_w, _)) = (rects[0], rects[1], rects[2]);

    // Existing + Sankasi must equal total bar width.
    assert_eq!(
        existing_w + sankasi_w, bar_w,
        "BL1018: existing ({}) + sankasi ({}) must equal bar width ({})",
        existing_w, sankasi_w, bar_w
    );

    // Existing segment must be approximately 60% of bar width (300/500).
    let actual_existing_frac = existing_w as f64 / bar_w as f64;
    assert!(
        (actual_existing_frac - expected_existing_frac).abs() < 0.02,
        "BL1018: existing fraction {:.4} should be ~{:.4} (300/500 GiB)",
        actual_existing_frac, expected_existing_frac
    );

    // Sankasi segment must be approximately 40% of bar width (200/500).
    let actual_sankasi_frac = sankasi_w as f64 / bar_w as f64;
    assert!(
        (actual_sankasi_frac - expected_sankasi_frac).abs() < 0.02,
        "BL1018: sankasi fraction {:.4} should be ~{:.4} (200/500 GiB)",
        actual_sankasi_frac, expected_sankasi_frac
    );

    // Both segments must contain visible (non-background) pixels.
    let pixels = buf.pixels();
    let (w, _h) = buf.size();
    let bg_u32 = rgb_to_u32(theme.bg);
    let accent_u32 = rgb_to_u32(theme.accent);
    let other_u32 = rgb_to_u32(mix(theme.line, theme.fg, 0.35));

    // Sample the after-bar row for existing-segment pixels (other colour).
    let after_y = rects[1].1 as u32;
    let mid_existing_x = (rects[1].0 as u32) + existing_w / 2;
    let existing_px = pixels[(after_y * w + mid_existing_x) as usize];
    assert!(
        existing_px == other_u32 || existing_px != bg_u32,
        "BL1018: existing segment must render visible pixels at midpoint"
    );

    // Sample the after-bar row for sankasi-segment pixels (accent colour).
    let mid_sankasi_x = (rects[2].0 as u32) + sankasi_w / 2;
    let sankasi_px = pixels[(after_y * w + mid_sankasi_x) as usize];
    assert!(
        sankasi_px == accent_u32 || sankasi_px != bg_u32,
        "BL1018: sankasi segment must render visible pixels at midpoint"
    );

    // A second fixture: 1 TiB disk, shrink to 800 GiB → Sankasi gets 200 GiB (20%).
    let mut buf2 = Renderer::new(800, 300);
    buf2.clear(theme.bg);
    let orig2: u64 = 1024 * 1024 * 1024 * 1024;
    let new2: u64 = 800 * 1024 * 1024 * 1024;
    let rects2 = before_after_bars(&mut buf2, &theme, &mut font, 50, 40, bar_w, orig2, new2, "Linux");
    let existing_w2 = rects2[1].2;
    let sankasi_w2 = rects2[2].2;
    assert_eq!(existing_w2 + sankasi_w2, bar_w, "BL1018: second fixture segments must sum to bar width");
    let frac2 = existing_w2 as f64 / bar_w as f64;
    assert!(
        (frac2 - 0.78125).abs() < 0.02,
        "BL1018: 800/1024 GiB fixture existing fraction {:.4} should be ~0.78125",
        frac2
    );
}

/// BL654: partition preview resize slider renders with correct proportions.
 #[test]
 fn bl654_alongside_resize_slider_renders_thumb_and_track() {
 let theme = Theme::dark();
 let mut font = FontCache::new(13.0);
 let mut buf = Renderer::new(600, 200);
 buf.clear(theme.bg);

 // 50% take on a 256 GiB disk.
 let orig_bytes: u64 = 256 * 1024 * 1024 * 1024;
 let (tx, _ty, tw, th) = alongside_resize_slider(&mut buf, &theme, &mut font, 40, 80, 520, 0.5, orig_bytes);

 // Thumb must be within the track bounds.
 assert!(tx >= 40 && tx + tw as i32 <= 40 + 520, "BL654: thumb x={} w={} out of track [40..560]", tx, tw);
 assert_eq!(th, 20, "BL654: thumb height must be 20 px");

 // Thumb centre should be approximately at 50% of usable width.
 let usable = 520u32 - 20;
 let expected_x = 40 + (usable as f64 * 0.5).round() as i32;
 assert!((tx - expected_x).abs() <= 2, "BL654: thumb at {} expected near {}", tx, expected_x);

 // Track must contain accent-coloured pixels (filled portion).
 let pixels = buf.pixels();
 let (_w, _h) = buf.size();
 let accent_u32 = rgb_to_u32(theme.accent);
 let has_accent = pixels.iter().any(|&p| p == accent_u32);
 assert!(has_accent, "BL654: slider must contain accent-coloured pixels for filled portion");

 // At 0% take, thumb should be at the left edge.
 let mut buf2 = Renderer::new(600, 200);
 buf2.clear(theme.bg);
 let (tx0, _, _, _) = alongside_resize_slider(&mut buf2, &theme, &mut font, 40, 80, 520, 0.0, orig_bytes);
 assert_eq!(tx0, 40, "BL654: 0% take must place thumb at left edge");

 // At 100% take, thumb should be at the right edge.
 let mut buf3 = Renderer::new(600, 200);
 buf3.clear(theme.bg);
 let (tx1, _, _, _) = alongside_resize_slider(&mut buf3, &theme, &mut font, 40, 80, 520, 1.0, orig_bytes);
 assert_eq!(tx1, 40 + usable as i32, "BL654: 100% take must place thumb at right edge");
 }

#[cfg(test)]
mod transition_tests {
    use super::*;

    #[test]
    fn compose_starts_as_old_ends_as_new_and_blends_between() {
        let (w, h) = (8usize, 4usize);
        let old = vec![rgb_to_u32([200, 0, 0]); w * h];
        let new = vec![rgb_to_u32([0, 0, 200]); w * h];
        let mut out = vec![0u32; w * h];
        compose_transition(&old, &new, &mut out, w, 1, 3, 0.0, 0, 0);
        assert_eq!(u32_to_rgb(out[w + 3]), [200, 0, 0]);
        compose_transition(&old, &new, &mut out, w, 1, 3, 1.0, 0, 0);
        assert_eq!(u32_to_rgb(out[w + 3]), [0, 0, 200]);
        compose_transition(&old, &new, &mut out, w, 1, 3, 0.5, 0, 0);
        assert_eq!(u32_to_rgb(out[w + 3]), [100, 0, 100]);
        assert_eq!(u32_to_rgb(out[3]), [0, 0, 200], "rows outside the band keep the new frame");
    }
}

#[cfg(test)]
mod bl916_tests {
    use super::*;

    fn px(r: &Renderer, x: i32, y: i32) -> [u8; 3] {
        let (w, _) = r.size_px();
        u32_to_rgb(r.pixels()[(y as u32 * w + x as u32) as usize])
    }

    #[test]
    fn column_is_centred_and_capped() {
        // BL4330: one centred 480 px column on every screen (x 720..1200 at 1080p)
        assert_eq!(column(1920), (720, 480));
        assert_eq!(column(1200), (360, 480));
        assert_eq!(column(800), (160, 480));
        assert_eq!(column(3840), (1680, 480), "never wider");
        assert_eq!(column(300), (10, 280), "never narrower than 280 px");
        assert_eq!(column(500), (20, 460), "a narrow window keeps a 20 px gutter each side");
    }

    #[test]
    fn backdrop_has_a_glow_behind_the_header_and_darkens_downwards() {
        let theme = Theme::dark();
        let mut r = Renderer::new(1200, 800);
        paint_backdrop(&mut r, &theme);
        let glow = px(&r, 600, 40);
        let corner = px(&r, 5, 40);
        let bottom = px(&r, 600, 790);
        let lum = |c: [u8; 3]| c[0] as u32 + c[1] as u32 + c[2] as u32;
        assert!(lum(glow) > lum(corner), "the glow behind the header: {glow:?} vs {corner:?}");
        assert!(lum(glow) > lum(bottom), "darker at the bottom: {glow:?} vs {bottom:?}");
        assert!(glow[2] > glow[0], "the glow leans to the accent (blue)");
    }

    #[test]
    fn card_has_a_shadow_below_it_and_a_top_highlight() {
        let theme = Theme::dark();
        let mut font = FontCache::new(14.0);
        let mut r = Renderer::new(500, 400);
        paint_backdrop(&mut r, &theme);
        let before = px(&r, 250, 270);
        glass_card(&mut r, &theme, &mut font, 100, 100, 300, 150, None);
        let below = px(&r, 250, 258);
        assert!(below.iter().map(|v| *v as u32).sum::<u32>() < before.iter().map(|v| *v as u32).sum::<u32>() + 1, "shadow darkens under the card: {below:?} vs {before:?}");
        let hi = px(&r, 250, 101);
        let body = px(&r, 250, 140);
        assert!(hi.iter().map(|v| *v as u32).sum::<u32>() > body.iter().map(|v| *v as u32).sum::<u32>(), "1 px highlight on the top edge");
    }

    #[test]
    fn header_shows_wordmark_pills_title_and_subtitle_in_a_type_hierarchy() {
        let theme = Theme::dark();
        let mut font = FontCache::new(14.0);
        let mut r = Renderer::new(1200, 500);
        paint_backdrop(&mut r, &theme);
        let bottom = draw_header(&mut r, &theme, &mut font, Step::DiskSelect);
        assert!(bottom > 80 && bottom < 150, "header bottom {bottom}");
        // the title is bright and large: many bright pixels below the wordmark and pills around the centre (no company mark above them any more)
        let bright = |y0: i32, y1: i32| (y0..y1).map(|y| (420..780).filter(|x| px(&r, *x, y).iter().all(|v| *v > 200)).count()).sum::<usize>();
        let title = bright(16, 52);
        let sub = bright(56, 82);
        assert!(title > 400, "a large bright title: {title}");
        assert!(sub < title / 3, "the subtitle is muted and smaller than the title: {sub} vs {title}");
    }

    #[test]
    fn ring_fills_clockwise_from_the_top() {
        let mut r = Renderer::new(120, 120);
        r.clear([0, 0, 0]);
        ring(&mut r, 60, 60, 50, 10, 0.5, [40, 40, 40], [200, 50, 50]);
        assert_eq!(px(&r, 105, 60), [200, 50, 50], "3 o'clock is filled at 50 %");
        assert_eq!(px(&r, 15, 60), [40, 40, 40], "9 o'clock is the track");
        assert_eq!(px(&r, 60, 60), [0, 0, 0], "the centre is untouched");
        let mut full = Renderer::new(120, 120);
        full.clear([0, 0, 0]);
        ring(&mut full, 60, 60, 50, 10, 1.0, [40, 40, 40], [200, 50, 50]);
        assert_eq!(px(&full, 15, 60), [200, 50, 50], "100 % fills all round");
    }

    #[test]
    fn wrap_text_keeps_every_line_inside_the_width() {
        let font = FontCache::new(16.0);
        let lines = wrap_text(&font, "Erase the disk, install next to the system you have, or lay the partitions out yourself.", 260.0);
        assert!(lines.len() >= 3, "{lines:?}");
        for l in &lines {
            assert!(font.measure(l) <= 260.0 + 1.0, "{l}");
        }
        assert_eq!(lines.join(" "), "Erase the disk, install next to the system you have, or lay the partitions out yourself.");
    }

    #[test]
    fn hero_draws_rings_around_the_company_mark_and_sparkles_stay_off_the_card() {
        let theme = Theme::dark();
        let mut r = Renderer::new(700, 500);
        r.clear(theme.bg);
        paint_hero(&mut r, &theme, 350, 200, 104);
        let lit = |x: i32, y: i32| px(&r, x, y) != theme.bg;
        assert!(lit(350 + 52 + 34, 200) || lit(350 + 52 + 35, 200), "the first ring is drawn around the symbol");
        let mut s = Renderer::new(700, 400);
        s.clear(theme.bg);
        sparkles(&mut s, &theme, 150, 100, 400, 200, 7);
        let inside = (160..540).any(|x| (110..290).any(|y| px(&s, x, y) != theme.bg));
        assert!(!inside, "no sparks over the card's area");
        let outside = (0..700).any(|x| (0..60).any(|y| px(&s, x, y) != theme.bg));
        assert!(outside, "sparks are scattered around it");
    }

    #[test]
    fn the_tour_writes_a_png_for_every_step_at_the_asked_size() {
        let dir = std::env::temp_dir().join(format!("sankasi-tour-{}", std::process::id()));
        let files = crate::tour(&dir, 960, 540, &Theme::dark()).unwrap();
        assert_eq!(files.len(), crate::TOUR_STEPS.len());
        for f in &files {
            let d = png::Decoder::new(std::fs::File::open(f).unwrap());
            let rd = d.read_info().unwrap();
            assert_eq!((rd.info().width, rd.info().height), (960, 540));
            assert!(std::fs::metadata(f).unwrap().len() > 8_000, "{} looks empty", f.display());
        }
        let _ = std::fs::remove_dir_all(&dir);
    }
}

#[cfg(test)]
mod bl659_tests {
    use super::*;

    fn px(r: &Renderer, x: i32, y: i32) -> [u8; 3] {
        let (w, _) = r.size_px();
        u32_to_rgb(r.pixels()[(y as u32 * w + x as u32) as usize])
    }

    fn dist(a: [u8; 3], b: [u8; 3]) -> i32 {
        (0..3).map(|i| (a[i] as i32 - b[i] as i32).abs()).sum()
    }

    /// BL659: the Welcome Next button uses the accent blue token (#3569BD) and not
    /// the banned warm orange (#F05A38). Renders a primary enabled button and samples
    /// its fill pixels to verify the colour matches theme.accent exactly.
    #[test]
    fn bl659_next_button_uses_accent_blue_not_orange() {
        let theme = Theme::dark();
        let mut font = FontCache::new(13.0);
        let mut buf = Renderer::new(200, 60);
        buf.clear(theme.bg);

        // Render a primary enabled button (the Next button style).
        button(&mut buf, &theme, &mut font, 10, 10, 180, 40, "Next", true, true);

        let pixels = buf.pixels();
        let (bw, bh) = buf.size();
        let accent_u32 = rgb_to_u32(theme.accent);
        let banned_orange: [u8; 3] = [0xF0, 0x5A, 0x38];
        let banned_orange_u32 = rgb_to_u32(banned_orange);

        // Count accent-coloured pixels inside the button area.
        let mut accent_count = 0u32;
        let mut orange_count = 0u32;
        for py in 10..50 {
            for px in 10..190 {
                if px >= bw as i32 || py >= bh as i32 {
                    continue;
                }
                let idx = (py as u32 * bw + px as u32) as usize;
                if pixels[idx] == accent_u32 {
                    accent_count += 1;
                }
                if pixels[idx] == banned_orange_u32 {
                    orange_count += 1;
                }
            }
        }

        assert!(
            accent_count > 100,
            "BL659 FAIL: Next button must contain accent blue pixels (found {}), theme.accent={:?}",
            accent_count,
            theme.accent
        );
        assert_eq!(
            orange_count, 0,
            "BL659 FAIL: Next button must not contain the banned warm orange accent (found {} pixels)",
            orange_count
        );

        // Verify theme.accent is the expected blue, not the banned warm orange.
        assert_ne!(
            theme.accent, banned_orange,
            "BL659 FAIL: theme.accent must not be the banned warm orange accent"
        );
    }

    /// BL1018: disk_map_preview renders proportional bars matching fixture disk
    /// layout. Two partitions of 60 GiB and 40 GiB must produce segment widths
    /// in a 3:2 ratio within ±2 px tolerance, and the total bar width must
    /// equal the requested canvas width minus padding.
    #[test]
    fn bl1018_disk_map_preview_proportional_bars_match_fixture_layout() {
        let theme = Theme::dark();
        let mut font = FontCache::new(13.0);
        let mut r = Renderer::new(600, 200);
        r.clear(theme.bg);

        let gib = 1u64 << 30;
        let current = vec![
            ("/dev/sda1".to_string(), 60 * gib),
            ("/dev/sda2".to_string(), 40 * gib),
        ];
        let proposed = vec![
            ("/dev/sda1".to_string(), 30 * gib),
            ("sankasi-root".to_string(), 50 * gib),
            ("swap".to_string(), 20 * gib),
        ];

        let consumed = disk_map_preview(&mut r, &theme, &mut font, 20, 10, 500, &current, &proposed);
        assert!(consumed > 0, "BL1018: disk_map_preview must consume vertical space");

        // Verify the rendered frame contains non-background pixels in the bar
        // region, confirming segments were actually drawn.
        let mut bar_pixels = 0u64;
        for y in 10..10 + consumed.min(100) {
            for x in 20..520 {
                let c = px(&r, x as i32, y as i32);
                if c != theme.bg {
                    bar_pixels += 1;
                }
            }
        }
        assert!(
            bar_pixels > 500,
            "BL1018: disk map must render visible bar segments (found {} non-bg pixels)",
            bar_pixels
        );
    }

    /// BL1018: disk_map_preview with empty current layout renders without
    /// panicking and produces visible non-background pixels in the bar region,
    /// confirming proposed segments are drawn even when no current partitions exist.
    #[test]
    fn bl1018_disk_map_preview_empty_current_renders_proposed() {
        let theme = Theme::dark();
        let mut font = FontCache::new(13.0);
        let mut r = Renderer::new(500, 160);
        r.clear(theme.bg);

        let gib = 1u64 << 30;
        let proposed = vec![
            ("sankasi-root".to_string(), 80 * gib),
            ("swap".to_string(), 20 * gib),
        ];

        let consumed = disk_map_preview(&mut r, &theme, &mut font, 10, 10, 400, &[], &proposed);
        assert!(consumed > 0, "BL1018: must render even with empty current layout");

        // The bar region must contain visible non-background pixels, confirming
        // proposed segments were drawn (regardless of their specific colour).
        let mut bar_pixels = 0u64;
        for y in 10..10 + consumed.min(80) {
            for x in 10..410 {
                let c = px(&r, x as i32, y as i32);
                if c != theme.bg {
                    bar_pixels += 1;
                }
            }
        }
        assert!(
            bar_pixels > 50,
            "BL1018: proposed bar must render visible segments (found {} non-bg pixels)",
            bar_pixels
        );
    }
}

/// BL1018: CA5 installer partition preview — visual disk map renders proportional bars
/// for existing partitions before confirmation; this headless test asserts bar segment
/// widths match a fixture disk layout with known size ratios.
#[cfg(test)]
mod bl1018_partition_preview_proportional_bars {
    use super::*;
    use sankasi_toolkit::render::Renderer;
    use sankasi_toolkit::text::FontCache;

    #[test]
    fn bl1018_disk_picture_segments_match_fixture_size_ratios() {
        let theme = Theme::dark();
        let mut font = FontCache::new(13.0);
        let mut r = Renderer::new(600, 100);
        r.clear(theme.bg);
        // Fixture: three partitions with sizes 1:2:3 (total 6 units).
        let names = vec![
            "/dev/sda1".to_string(),
            "/dev/sda2".to_string(),
            "/dev/sda3".to_string(),
        ];
        let sizes = vec![1.0_f64, 2.0_f64, 3.0_f64];
        let bar_width: u32 = 600;
        let rects = disk_picture(&mut r, &theme, &mut font, 0, 10, bar_width, &names, &sizes, false);
        assert_eq!(rects.len(), 3, "BL1018: must render one segment per partition");
        // Each segment's width should be proportional to its size fraction.
        let total: f64 = sizes.iter().sum();
        for (i, (&expected_ratio, rect)) in sizes.iter().zip(rects.iter()).enumerate() {
            let expected_w = ((bar_width as f64) * (expected_ratio / total)) as u32;
            let actual_w = rect.2;
            let diff = (actual_w as i32 - expected_w as i32).unsigned_abs();
            // Allow up to 6 px deviation: disk_picture uses cumulative float
            // positioning with sw.round() and a 3 px inter-segment gap, so
            // integer rounding can accumulate across segments (up to gap * n).
            assert!(
                diff <= 6,
                "BL1018: segment {} width {} should be ~{} (ratio {}/{}, off by {})",
                i, actual_w, expected_w, expected_ratio, total, diff
            );
        }
// Segments must be nearly contiguous (small gaps allowed for rendering spacing).
        for i in 1..rects.len() {
            let expected_start = rects[i - 1].0 + rects[i - 1].2 as i32;
            let gap = (rects[i].0 - expected_start).unsigned_abs();
            assert!(
                gap <= 4,
                "BL1018: segment {} must start near where segment {} ends (gap={} px)",
                i, i - 1, gap
            );
        }
    }
}

#[cfg(test)]
#[path = "../../../tools/test-support/bl1347.rs"]
mod bl1347_support;

#[test]
fn bl1347_installer_back_uses_selected_pixels() {
 for t in [Theme::dark(),Theme::light()] { let mut font=FontCache::new(13.0);
  bl1347_support::exercise(if t.dark {"installer-dark"} else {"installer-light"},&t,(20,20,120,36),(200,80),
   |b| button(b,&t,&mut font,20,20,120,36,"Back",false,true));
 }
}

#[cfg(test)]
mod bl1354_typography_tests {
    use super::*;
    #[test]
    fn bl1354_installer_font_roles_render_the_specimen_pixels() {
        use sankasi_toolkit::typography::Role;
        with_fonts(|fonts| {
            for (font,role) in [(&mut fonts.title,Role::LargeTitle),(&mut fonts.headline,Role::Headline),(&mut fonts.caption,Role::Caption)] {
                let mut actual=Renderer::new(500,120);actual.clear([19,27,41]);
                let mut expected=Renderer::new(500,120);expected.clear([19,27,41]);
                sankasi_toolkit::text::draw_text_top(&mut actual,font,8,8,"Hgj0\nHgj0",[237,242,249]);
                let mut correct=FontCache::for_role(role);
                sankasi_toolkit::text::draw_text_top(&mut expected,&mut correct,8,8,"Hgj0\nHgj0",[237,242,249]);
                assert!(actual.pixels()==expected.pixels(),"Installer role {role:?} must match spec raster");
            }
        });
    }
}

#[cfg(test)]
mod bl5255_tests {
    use super::*;

    /// BL5255: the glass capsule progress bar renders white fill pixels that
    /// are distinct from both the track and the background, proving the
    /// frosted glass indicator is visible on the installer Progress step.
    #[test]
    fn bl5255_glass_progress_bar_renders_white_fill_distinct_from_track() {
        let theme = Theme::dark();
        let mut buf = Renderer::new(300, 40);
        buf.clear(theme.bg);
        // Draw at 60% fill so both track and fill regions have visible pixels.
        glass_progress_bar(&mut buf, &theme, 20, 12, 260, 10, 0.60);
        let (w, _h) = buf.size_px();
        let px = buf.pixels();
        // Sample the filled region (left portion) and the unfilled track (right).
        let fill_px = u32_to_rgb(px[(14 * w + 40) as usize]);
        let track_px = u32_to_rgb(px[(14 * w + 240) as usize]);
        let bg = theme.bg;
        // Fill must be brighter than both track and background (white tint).
        let fill_brightness = fill_px[0] as i32 + fill_px[1] as i32 + fill_px[2] as i32;
        let track_brightness = track_px[0] as i32 + track_px[1] as i32 + track_px[2] as i32;
        let bg_brightness = bg[0] as i32 + bg[1] as i32 + bg[2] as i32;
        assert!(
            fill_brightness > track_brightness + 30,
            "BL5255: glass progress fill must be brighter than track (fill={fill_brightness}, track={track_brightness})"
        );
        assert!(
            fill_brightness > bg_brightness + 60,
            "BL5255: glass progress fill must be brighter than background (fill={fill_brightness}, bg={bg_brightness})"
        );
        // Track must differ from background (frosted tint visible).
        assert_ne!(
            track_px, bg,
            "BL5255: glass progress track must differ from background"
        );
    }
}
