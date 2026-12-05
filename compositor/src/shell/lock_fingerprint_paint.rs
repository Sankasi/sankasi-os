//! BL3507: the fingerprint glyph on the lock card's password field and its tooltip, drawn to docs/design/fingerprint-biometrics.md section 1
//! (design): the glyph is `design/icons/shell/fingerprint.svg` (24 x 24 viewBox, 1.5 px round outline, `currentColor`) rendered at 20 px,
//! 9 px inside the field's left edge and centred in its height (the 8 px of space.2 from the inner edge, the 1 px border), in the colour of
//! its state (muted, secondary on glass, accent, danger, accent), cross-fading over `fast` between states; the tooltip shows 400 ms after the
//! pointer rests on the glyph (28 x 28 hit target) and fades in over `fast` and out over `instant`. It is hidden while a smart card owns
//! the credential area. The same `layout` serves the drawing and the pointer, so what is drawn is what is clicked.
use super::{inter_font_weight, osd, ssd_paint};
use crate::session::fingerprint::FpState;
use crate::state::CompositorState;
use std::time::Instant;

pub type Rect = (f32, f32, f32, f32);

const SVG: &str = include_str!("../../../design/icons/shell/fingerprint.svg");

// the lock card's palette (lock-screen.md section 2.3, the tokens section 1.3 names)
const MUTED: [u8; 3] = [0x9A, 0xA3, 0xAD];
const SECONDARY: [u8; 3] = [0xC8, 0xCC, 0xD2];
const ACCENT: [u8; 3] = [0x35, 0x69, 0xBD];
const DANGER: [u8; 3] = [0xD9, 0x4F, 0x4F];
const TEXT_PRIMARY: [u8; 3] = [0xF1, 0xF3, 0xF4];
const LINK: [u8; 3] = [0x7E, 0xB8, 0xFF];
const LINK_HOVER: [u8; 3] = [0xA3, 0xD1, 0xFF];

/// The token colour of a state (spec 1.3).
pub fn colour(s: FpState) -> [u8; 3] {
    match s {
        FpState::NoReader => MUTED,
        FpState::NotEnrolled => SECONDARY,
        FpState::Listening | FpState::Accepted => ACCENT,
        FpState::Failed => DANGER,
    }
}

/// Where the glyph, its hit target and the tooltip fall at frame size `w` x `h`, scale `k`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Layout {
    pub field: Rect,
    pub glyph: Rect,
    /// 28 x 28 centred on the glyph
    pub hit: Rect,
    pub tooltip: Rect,
    /// the tooltip's words (the link when the state is "not enrolled")
    pub text: (f32, f32),
}

fn text_w(text: &str, size: f32, weight: f32) -> f32 {
    use ab_glyph::{Font, ScaleFont};
    let font = inter_font_weight(weight);
    let sc = font.as_scaled(ab_glyph::PxScale::from(size));
    text.chars().map(|c| sc.h_advance(sc.glyph_id(c))).sum()
}

/// The password field of the lock card (the one `lock_frame` draws), in frame px.
pub fn field_rect(w: u32, h: u32, k: f32) -> Rect {
    let cx = w as f32 / 2.0;
    let (k, cy) = crate::session::lock_switch::geometry(h, k);
    use crate::session::lock_switch::{FIELD_H, FIELD_TOP, FIELD_W};
    // BL4387: the 48 px field, 32 px in from the 360 px card's sides
    (cx - FIELD_W * k / 2.0, cy - 40.0 * k + FIELD_TOP * k, FIELD_W * k, FIELD_H * k)
}

pub fn layout(state: &CompositorState, w: u32, h: u32, k: f32) -> Layout {
    let field = field_rect(w, h, k);
    let (k, _) = crate::session::lock_switch::geometry(h, k);
    let gx = field.0 + 9.0 * k;
    let gy = field.1 + (field.3 - 20.0 * k) / 2.0;
    let glyph = (gx, gy, 20.0 * k, 20.0 * k);
    let hit = (gx + 10.0 * k - 14.0 * k, gy + 10.0 * k - 14.0 * k, 28.0 * k, 28.0 * k);
    let words = state.lock_prompt.fp.state.tooltip();
    let tw = text_w(words, 12.0 * k, 400.0);
    let (pad_x, pad_y) = (10.0 * k, 6.0 * k);
    let (bw, bh) = (tw + 2.0 * pad_x, 16.0 * k + 2.0 * pad_y);
    let tooltip = (gx - 4.0 * k, field.1 - 8.0 * k - bh, bw, bh);
    Layout { field, glyph, hit, tooltip, text: (tooltip.0 + pad_x, tooltip.1 + pad_y) }
}

fn inside(r: Rect, x: f32, y: f32) -> bool {
    x >= r.0 && x < r.0 + r.2 && y >= r.1 && y < r.1 + r.3
}

fn reduced(state: &CompositorState) -> bool {
    crate::windows::motion::reduced(state)
}

/// BL4387 (desktop-review-4dec.md, 34-lock-switch-user: "the fingerprint symbol inside Password does not explain its state"): the words that
/// name the fingerprint's state, always shown under Unlock while the glyph is on the card, and their colour (secondary on glass; danger for a
/// failed touch, the link blue once it is accepted).
pub fn status_text(s: FpState) -> &'static str {
    match s {
        FpState::NoReader => "Fingerprint unavailable: no reader",
        FpState::NotEnrolled => "Fingerprint not set up",
        FpState::Listening => "Fingerprint: touch the sensor to unlock",
        FpState::Failed => "Fingerprint not recognized. Try again.",
        FpState::Accepted => "Fingerprint recognized",
    }
}

pub fn status_label(state: &CompositorState) -> Option<(&'static str, [u8; 3])> {
    if !shown(state) {
        return None;
    }
    let s = state.lock_prompt.fp.state;
    let c = match s {
        FpState::Failed => DANGER,
        FpState::Accepted => LINK,
        _ => SECONDARY,
    };
    Some((status_text(s), c))
}

/// The glyph is on the card now: a reader state is known, and no smart card owns the credential area.
/// BL4426 (design 17:39, 34-lock-switch-user: "Fingerprint unavailable: no reader adds unnecessary prominence to absent hardware"; coordinator):
/// without a reader nothing of the fingerprint is on the card, neither the glyph nor the line under Unlock, as macOS shows nothing. Every state
/// with a reader keeps its glyph and its words (BL4387).
pub fn shown(state: &CompositorState) -> bool {
    state.lock_prompt.fp.visible() && !state.lock_prompt.card.visible() && state.lock_prompt.fp.state != FpState::NoReader
}

/// Whether the pointer (frame px) is on the glyph's hit target, or on the tooltip once it shows.
fn over(state: &CompositorState, w: u32, h: u32, k: f32, px: f32, py: f32, now: Instant) -> bool {
    let l = layout(state, w, h, k);
    inside(l.hit, px, py) || (state.lock_prompt.fp.tooltip_visible(now, reduced(state)) && inside(l.tooltip, px, py))
}

/// Move the hover with the pointer; true when something on the card changed (the glyph's hover, the link's).
pub fn hover(state: &mut CompositorState) -> bool {
    if !shown(state) {
        return false;
    }
    let k = state.output.buffer_scale() as f32;
    let (w, h) = state.output.render_size();
    let (px, py) = (state.cursor_position.0 as f32 * k, state.cursor_position.1 as f32 * k);
    let now = Instant::now();
    let on = over(state, w, h, k, px, py, now);
    let rd = reduced(state);
    let mut changed = state.lock_prompt.fp.set_hover(on, now, rd);
    let link = on && state.lock_prompt.fp.state == FpState::NotEnrolled && state.lock_prompt.fp.tooltip_visible(now, rd) && inside(layout(state, w, h, k).tooltip, px, py);
    if link != state.lock_prompt.fp.link_hover {
        state.lock_prompt.fp.link_hover = link;
        changed = true;
    }
    if changed {
        state.lock_prompt.rev += 1;
    }
    changed
}

/// What the "Enroll fingerprint in Settings" link opens.
pub const SETTINGS_URL: &str = "settings://pane/biometrics";

/// A click at the cursor: true when it was on the tooltip's link (it opens Settings > Biometrics).
pub fn click(state: &mut CompositorState) -> bool {
    if !shown(state) || state.lock_prompt.fp.state != FpState::NotEnrolled {
        return false;
    }
    let k = state.output.buffer_scale() as f32;
    let (w, h) = state.output.render_size();
    let (px, py) = (state.cursor_position.0 as f32 * k, state.cursor_position.1 as f32 * k);
    let now = Instant::now();
    if !state.lock_prompt.fp.tooltip_visible(now, reduced(state)) || !inside(layout(state, w, h, k).tooltip, px, py) {
        return false;
    }
    open_settings();
    true
}

/// Open the Biometrics pane: Settings is asked for the link (a running Settings takes it, else a new one starts).
pub fn open_settings() {
    match std::process::Command::new("sankasi-settings").arg(SETTINGS_URL).stdin(std::process::Stdio::null()).stdout(std::process::Stdio::null()).stderr(std::process::Stdio::null()).spawn() {
        Ok(mut child) => {
            tracing::info!(url = SETTINGS_URL, "lock: the fingerprint link opened Settings");
            // do not leave a zombie: reap it from a thread
            std::thread::spawn(move || {
                let _ = child.wait();
            });
        }
        Err(e) => tracing::warn!(error = %e, "lock: could not open Settings for the fingerprint link"),
    }
}

// ---- the glyph ------------------------------------------------------------------------------------------------------------------

/// The `d` attributes of the SVG, each an outline path.
fn path_data() -> Vec<&'static str> {
    SVG.split(" d=\"").skip(1).filter_map(|s| s.split('"').next()).collect()
}

fn numbers(s: &str) -> Vec<f32> {
    let mut v = Vec::new();
    let mut cur = String::new();
    let flush = |cur: &mut String, v: &mut Vec<f32>| {
        if !cur.is_empty() {
            if let Ok(n) = cur.parse::<f32>() {
                v.push(n);
            }
            cur.clear();
        }
    };
    for c in s.chars() {
        match c {
            '-' => {
                flush(&mut cur, &mut v);
                cur.push(c);
            }
            '.' => {
                if cur.contains('.') {
                    flush(&mut cur, &mut v);
                }
                cur.push(c);
            }
            c if c.is_ascii_digit() => cur.push(c),
            _ => flush(&mut cur, &mut v),
        }
    }
    flush(&mut cur, &mut v);
    v
}

/// A path of the SVG subset the glyph uses (M m C c S s V v H h L l), in its 24 unit grid.
fn build(d: &str) -> Option<tiny_skia::Path> {
    let mut pb = tiny_skia::PathBuilder::new();
    let (mut x, mut y) = (0.0f32, 0.0f32);
    let mut last_c2: Option<(f32, f32)> = None;
    let mut i = 0;
    let b: Vec<char> = d.chars().collect();
    while i < b.len() {
        let cmd = b[i];
        if !cmd.is_ascii_alphabetic() {
            i += 1;
            continue;
        }
        let mut j = i + 1;
        while j < b.len() && !b[j].is_ascii_alphabetic() {
            j += 1;
        }
        let n = numbers(&b[i + 1..j].iter().collect::<String>());
        let rel = cmd.is_ascii_lowercase();
        let (ox, oy) = if rel { (x, y) } else { (0.0, 0.0) };
        match cmd.to_ascii_uppercase() {
            'M' => {
                for (n_i, p) in n.chunks(2).enumerate() {
                    if p.len() < 2 {
                        break;
                    }
                    let (nx, ny) = (ox + p[0], oy + p[1]);
                    if n_i == 0 {
                        pb.move_to(nx, ny);
                    } else {
                        pb.line_to(nx, ny);
                    }
                    (x, y) = (nx, ny);
                }
                last_c2 = None;
            }
            'C' => {
                for p in n.chunks(6) {
                    if p.len() < 6 {
                        break;
                    }
                    let (ox, oy) = if rel { (x, y) } else { (0.0, 0.0) };
                    pb.cubic_to(ox + p[0], oy + p[1], ox + p[2], oy + p[3], ox + p[4], oy + p[5]);
                    last_c2 = Some((ox + p[2], oy + p[3]));
                    (x, y) = (ox + p[4], oy + p[5]);
                }
            }
            'S' => {
                for p in n.chunks(4) {
                    if p.len() < 4 {
                        break;
                    }
                    let (ox, oy) = if rel { (x, y) } else { (0.0, 0.0) };
                    let (c1x, c1y) = last_c2.map_or((x, y), |(cx, cy)| (2.0 * x - cx, 2.0 * y - cy));
                    pb.cubic_to(c1x, c1y, ox + p[0], oy + p[1], ox + p[2], oy + p[3]);
                    last_c2 = Some((ox + p[0], oy + p[1]));
                    (x, y) = (ox + p[2], oy + p[3]);
                }
            }
            'V' => {
                for v in &n {
                    y = if rel { y + v } else { *v };
                    pb.line_to(x, y);
                }
                last_c2 = None;
            }
            'H' => {
                for v in &n {
                    x = if rel { x + v } else { *v };
                    pb.line_to(x, y);
                }
                last_c2 = None;
            }
            'L' => {
                for p in n.chunks(2) {
                    if p.len() < 2 {
                        break;
                    }
                    let (ox, oy) = if rel { (x, y) } else { (0.0, 0.0) };
                    (x, y) = (ox + p[0], oy + p[1]);
                    pb.line_to(x, y);
                }
                last_c2 = None;
            }
            _ => {}
        }
        i = j;
    }
    pb.finish()
}

/// The glyph's coverage for a `size` px square at scale `k`: one alpha byte per pixel, `side` x `side` (pure, for the pixel tests).
pub fn glyph_coverage(size: f32) -> (u32, Vec<u8>) {
    let side = size.ceil() as u32 + 2;
    let Some(mut pm) = tiny_skia::Pixmap::new(side, side) else { return (side, vec![0; (side * side) as usize]) };
    let mut paint = tiny_skia::Paint::default();
    paint.set_color_rgba8(255, 255, 255, 255);
    paint.anti_alias = true;
    let scale = size / 24.0;
    let stroke = tiny_skia::Stroke { width: 1.5, line_cap: tiny_skia::LineCap::Round, line_join: tiny_skia::LineJoin::Round, ..Default::default() };
    for d in path_data() {
        if let Some(p) = build(d) {
            pm.stroke_path(&p, &paint, &stroke, tiny_skia::Transform::from_row(scale, 0.0, 0.0, scale, 1.0, 1.0), None);
        }
    }
    let cov = (0..side * side).map(|i| pm.pixels()[i as usize].alpha()).collect();
    (side, cov)
}

fn blend(px: &mut [u8], w: u32, h: u32, x: i32, y: i32, c: [u8; 3], a: f32) {
    if x < 0 || y < 0 || x as u32 >= w || y as u32 >= h || a <= 0.0 {
        return;
    }
    let i = ((y as u32 * w + x as u32) * 4) as usize;
    for (ch, v) in c.iter().enumerate() {
        px[i + ch] = (px[i + ch] as f32 * (1.0 - a) + *v as f32 * a).round() as u8;
    }
}

/// The glyph at `r` (a 20 x 20 box at scale k) in `c` at `alpha`.
pub fn draw_glyph(px: &mut [u8], w: u32, h: u32, r: Rect, c: [u8; 3], alpha: f32) {
    let (side, cov) = glyph_coverage(r.2);
    let (ox, oy) = (r.0.round() as i32 - 1, r.1.round() as i32 - 1);
    for yy in 0..side as i32 {
        for xx in 0..side as i32 {
            let a = cov[(yy as u32 * side + xx as u32) as usize] as f32 / 255.0;
            if a > 0.003 {
                blend(px, w, h, ox + xx, oy + yy, c, a * alpha);
            }
        }
    }
}

fn mix(a: [u8; 3], b: [u8; 3], t: f32) -> [u8; 3] {
    [0, 1, 2].map(|i| (a[i] as f32 + (b[i] as f32 - a[i] as f32) * t).round() as u8)
}

/// Draw the glyph in the field and, once it has been rested on, the tooltip over the card.
pub fn paint(px: &mut [u8], w: u32, h: u32, k: f32, state: &CompositorState, now: Instant) {
    if !shown(state) {
        return;
    }
    let fp = &state.lock_prompt.fp;
    let rd = reduced(state);
    let l = layout(state, w, h, k);
    let (k, _) = crate::session::lock_switch::geometry(h, k);
    let t = fp.crossfade(now, rd);
    draw_glyph(px, w, h, l.glyph, mix(colour(fp.prev), colour(fp.state), t), 1.0);
    let a = fp.tooltip_alpha(now, rd);
    if a > 0.0 {
        let r = l.tooltip;
        let bg = super::hex3(&state.active_theme.colours.surface_alt);
        // e2: a soft shadow under the opaque popover, radius sm (6 px)
        osd::fill_rr(px, w, h, (r.0, r.1 + 2.0 * k, r.2, r.3), 6.0 * k, [0, 0, 0], 0.28 * a);
        osd::fill_rr(px, w, h, r, 6.0 * k, bg, a);
        osd::stroke_rr(px, w, h, r, 6.0 * k, k, [255, 255, 255], 0.14 * a);
        let c = if fp.state == FpState::NotEnrolled { if fp.link_hover { LINK_HOVER } else { LINK } } else { TEXT_PRIMARY };
        ssd_paint::draw_line(px, w, h, fp.state.tooltip(), 12.0 * k, 400.0, l.text.0, r.2, l.text.1, 16.0 * k, mix(bg, c, a));
    }
}
