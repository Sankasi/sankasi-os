//! BL2641 to BL2645: the drawing of the shortcut overlay, to docs/design/shortcut-overlay.md (design): a flat backdrop, a 548 x 320 popover-material
//! container centred on the output with a 4 x 3 grid of 120 x 80 cards (a cluster of 32 x 32 keycaps over the action), the Customise link at its
//! bottom right, and the focused app's own shortcuts in a row below when it declares some (the container then grows, to 440 at most).
use super::sysui::{glass_panel_r, token};
use crate::shortcut_overlay::{app_shortcuts, universal, Shortcut};
use crate::state::CompositorState;
use std::time::Instant;

type PxRect = (u32, u32, u32, u32);

pub const CONTAINER_W: u32 = 548;
pub const CONTAINER_H: u32 = 320;
/// One row of app cards makes the container 440 px; BL3410: up to six app shortcuts wrap at four columns (shortcut-overlay.md 5.2), so two rows make 532.
pub const MAX_H: u32 = 532;
pub const PAD: u32 = 16;
pub const CARD: (u32, u32) = (120, 80);
pub const GAP: u32 = 12;
pub const KEYCAP: u32 = 32;
pub const RADIUS: u32 = 10;
pub const KEY_RADIUS: u32 = 6;
pub const LINK_TEXT: &str = "Customise\u{2026}";

/// Where everything is, output px.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Layout {
    pub container: PxRect,
    pub cards: Vec<PxRect>,
    /// The app section's header row (icon and name), when there is one.
    pub app_header: Option<PxRect>,
    pub app_cards: Vec<PxRect>,
    pub link: PxRect,
}

fn dark(state: &CompositorState) -> bool {
    state.windows_dark
}

fn weight_font(weight: f32) -> ab_glyph::FontRef<'static> {
    super::inter_font_weight(weight)
}

fn text_w(font: &ab_glyph::FontRef<'static>, text: &str, px: f32) -> f32 {
    use ab_glyph::{Font, ScaleFont};
    let sc = font.as_scaled(px);
    text.chars().map(|c| sc.h_advance(sc.glyph_id(c))).sum()
}

/// The layout for an output `w` x `h` px at `scale` with `app` shortcut cards (0 for none, 6 at most, four to a row).
pub fn layout(w: u32, h: u32, scale: u32, app: usize) -> Layout {
    let s = scale.max(1);
    let app = app.min(crate::shortcut_overlay::MAX_APP);
    // rows of app cards (four to a row): a 12 px gap, a 24 px header and 4 px, then the 80 px cards, 12 px between rows: 320 + 120 = 440 with one
    // row, 532 with two
    let rows = (app as u32).div_ceil(4);
    let extra = if app > 0 { GAP + 24 + 4 + rows * CARD.1 + (rows - 1) * GAP } else { 0 };
    let (cw, ch) = (CONTAINER_W * s, (CONTAINER_H + extra) * s);
    let (cx, cy) = (w.saturating_sub(cw) / 2, h.saturating_sub(ch) / 2);
    let grid_x = cx + PAD * s;
    let grid_y = cy + PAD * s;
    let cards = (0..12u32).map(|i| (grid_x + (i % 4) * (CARD.0 + GAP) * s, grid_y + (i / 4) * (CARD.1 + GAP) * s, CARD.0 * s, CARD.1 * s)).collect();
    let (mut app_header, mut app_cards) = (None, vec![]);
    if app > 0 {
        let top = grid_y + (3 * CARD.1 + 2 * GAP) * s + GAP * s;
        app_header = Some((grid_x, top, 516 * s, 24 * s));
        let row_y = top + (24 + 4) * s;
        app_cards = (0..app as u32).map(|i| (grid_x + (i % 4) * (CARD.0 + GAP) * s, row_y + (i / 4) * (CARD.1 + GAP) * s, CARD.0 * s, CARD.1 * s)).collect();
    }
    // the link: 12 px from the inner right edge and the inner bottom edge (the 16 px padding box, 12 px at the bottom), 11 px text
    let font = weight_font(400.0);
    let lw = text_w(&font, LINK_TEXT, 11.0 * s as f32).ceil() as u32;
    let lh = 14 * s;
    let link = ((cx + cw).saturating_sub((PAD + 12) * s + lw), (cy + ch).saturating_sub((12 + 12) * s + lh), lw, lh);
    Layout { container: (cx, cy, cw, ch), cards, app_header, app_cards, link }
}

/// The layout for the desktop as it is: the focused app's shortcut cards count.
pub fn layout_for_state(state: &CompositorState, w: u32, h: u32, scale: u32) -> Layout {
    let n = state.focused_window.and_then(|id| state.windows.get(&id)).map_or(0, |ws| app_shortcuts(&ws.app_id).1.len());
    layout(w, h, scale, n)
}

/// Which part a point on the overlay is: the link, or nothing the overlay handles.
pub fn link_at(l: &Layout, x: f64, y: f64) -> bool {
    let r = l.link;
    x >= r.0 as f64 && x < (r.0 + r.2) as f64 && y >= r.1 as f64 && y < (r.1 + r.3) as f64
}

fn blend(pixels: &mut [u8], w: u32, h: u32, x: i32, y: i32, c: [u8; 3], a: f32) {
    if x < 0 || y < 0 || x as u32 >= w || y as u32 >= h || a <= 0.0 {
        return;
    }
    let i = ((y as u32 * w + x as u32) * 4) as usize;
    let a = a.clamp(0.0, 1.0);
    for k in 0..3 {
        pixels[i + k] = (c[k] as f32 * a + pixels[i + k] as f32 * (1.0 - a)).round() as u8;
    }
    pixels[i + 3] = 255;
}

fn text(pixels: &mut [u8], w: u32, h: u32, x: u32, y: u32, s: &str, c: [u8; 3], a: f32, weight: f32, px: f32) {
    let font = weight_font(weight);
    super::draw_aa_text(pixels, w, h, x, y, s, [c[0], c[1], c[2], (a.clamp(0.0, 1.0) * 255.0).round() as u8], &font, px);
}

/// `s` centred in `r` (the line box is the font's ascent to descent).
fn centred(pixels: &mut [u8], w: u32, h: u32, r: PxRect, s: &str, c: [u8; 3], a: f32, weight: f32, px: f32) {
    use ab_glyph::{Font, ScaleFont};
    let font = weight_font(weight);
    let sc = font.as_scaled(px);
    let (tw, th) = (text_w(&font, s, px), sc.ascent() - sc.descent());
    let x = r.0 as f32 + (r.2 as f32 - tw) / 2.0;
    let y = r.1 as f32 + (r.3 as f32 - th) / 2.0;
    text(pixels, w, h, x.max(0.0) as u32, y.max(0.0) as u32, s, c, a, weight, px);
}

fn truncate(s: &str, max: f32, px: f32) -> String {
    let font = weight_font(400.0);
    if text_w(&font, s, px) <= max {
        return s.to_string();
    }
    let mut t: String = s.to_string();
    while !t.is_empty() {
        t.pop();
        let c = format!("{}\u{2026}", t.trim_end());
        if text_w(&font, &c, px) <= max {
            return c;
        }
    }
    String::new()
}

/// One keycap at (`x`, `y`) (32 x 32, or 32 x 20 for the spacebar): `surface` fill, a 1 px `border` at 40 % (100 % in high contrast), the glyph in
/// `text_primary` at weight 600 (the heaviest Inter face the compositor embeds; the spec asks for 700).
#[allow(clippy::too_many_arguments)]
fn keycap(pixels: &mut [u8], w: u32, h: u32, s: u32, x: u32, y: u32, cap: &crate::shortcut_overlay::Cap, state: &CompositorState, a: f32, ink: [u8; 3]) {
    let hc = state.display_modes.increased_contrast;
    let (cw, ch) = (KEYCAP * s, if cap.space { 20 * s } else { KEYCAP * s });
    let y = if cap.space { y + (KEYCAP * s - ch) / 2 } else { y };
    let r = (x, y, cw, ch);
    super::capture_ui::round(pixels, w, h, r, KEY_RADIUS * s, token(state, "surface"), a);
    super::capture_ui::ring(pixels, w, h, r, KEY_RADIUS * s, s, token(state, "border"), if hc { a } else { 0.40 * a });
    if !cap.glyph.is_empty() {
        centred(pixels, w, h, r, &cap.glyph, ink, a, 600.0, cap.px as f32 * s as f32);
    }
}

fn card(pixels: &mut [u8], w: u32, h: u32, s: u32, r: PxRect, sc: &Shortcut, state: &CompositorState, a: f32, ink: [u8; 3]) {
    // the cluster: caps left to right with 4 px between, centred in the card, in the upper region; the label 6 px under it
    let n = sc.caps.len() as u32;
    let total = n * KEYCAP * s + n.saturating_sub(1) * 4 * s;
    let mut x = r.0 + (r.2.saturating_sub(total)) / 2;
    let y = r.1 + 14 * s;
    for c in &sc.caps {
        keycap(pixels, w, h, s, x, y, c, state, a, ink);
        x += (KEYCAP + 4) * s;
    }
    let px = 11.0 * s as f32;
    let label = truncate(&sc.label, 104.0 * s as f32, px);
    centred(pixels, w, h, (r.0, r.1 + 52 * s, r.2, 14 * s), &label, ink, a, 400.0, px);
}

/// Draw the overlay at `now`: nothing when it is not up.
pub fn draw(pixels: &mut [u8], w: u32, h: u32, scale: u32, state: &CompositorState, now: Instant) {
    let reduce_motion = crate::windows::motion::reduced(state);
    let a = state.shortcut_overlay.opacity(now, reduce_motion);
    if a <= 0.0 {
        return;
    }
    let s = scale.max(1);
    let hc = state.display_modes.increased_contrast;
    // the focused app's own shortcuts, when it has them
    let (app_name, app) = state.focused_window.and_then(|id| state.windows.get(&id)).map(|ws| app_shortcuts(&ws.app_id)).unwrap_or_default();
    let l = layout(w, h, s, app.len());
    // the backdrop: flat, the whole output, above every window; solid `surface` under Reduce transparency
    if state.display_modes.reduced_transparency {
        let c = token(state, "surface");
        for y in 0..h as i32 {
            for x in 0..w as i32 {
                blend(pixels, w, h, x, y, c, a);
            }
        }
    } else {
        let alpha = if hc { 0.8 } else { 0.6 } * a;
        for p in pixels.chunks_exact_mut(4).take((w * h) as usize) {
            for k in 0..3 {
                p[k] = (p[k] as f32 * (1.0 - alpha)).round() as u8;
            }
        }
    }
    // e2 elevation, then the popover material
    if !state.display_modes.reduced_transparency {
        super::elevation::draw_for(pixels, w, h, crate::windows::motion::FRect { x: l.container.0 as f64, y: l.container.1 as f64, w: l.container.2 as f64, h: l.container.3 as f64 }, (RADIUS * s) as f64, 2, dark(state), s as f64, super::SsdLook::for_state(state).shadow_tint, a as f64);
    }
    glass_panel_r(pixels, w, h, s, l.container, RADIUS, state, a);
    let ink = token(state, if hc { "fg_strong" } else { "text_primary" });
    for (r, sc) in l.cards.iter().zip(universal().iter()) {
        card(pixels, w, h, s, *r, sc, state, a, ink);
    }
    if let Some(hd) = l.app_header {
        let look = super::SsdLook::for_state(state);
        if let Some(pm) = state.focused_window.and_then(|id| state.windows.get(&id)).and_then(|ws| super::ssd_paint::app_icon(ws, &look, 24 * s)) {
            for (i, p) in pm.pixels().iter().enumerate() {
                let (px, py) = ((i as u32 % pm.width()) as i32 + hd.0 as i32, (i as u32 / pm.width()) as i32 + hd.1 as i32);
                if p.alpha() > 0 {
                    let d = p.demultiply();
                    blend(pixels, w, h, px, py, [d.red(), d.green(), d.blue()], d.alpha() as f32 / 255.0 * a);
                }
            }
        }
        let secondary = token(state, "text_secondary");
        let font = weight_font(400.0);
        let px = 12.0 * s as f32;
        let ty = hd.1 + (hd.3 - (px * 1.25) as u32) / 2;
        let _ = &font;
        text(pixels, w, h, hd.0 + 32 * s, ty, &app_name, secondary, a, 400.0, px);
        for (r, sc) in l.app_cards.iter().zip(app.iter()) {
            card(pixels, w, h, s, *r, sc, state, a, ink);
        }
    }
    // the Customise link: text_link, text_link_hover with an underline on hover, the two-colour ring on keyboard focus
    let o = &state.shortcut_overlay;
    let colour = token(state, if o.link_hover { "text_link_hover" } else { "text_link" });
    text(pixels, w, h, l.link.0, l.link.1, LINK_TEXT, colour, a, 400.0, 11.0 * s as f32);
    if o.link_hover {
        for x in l.link.0..l.link.0 + l.link.2 {
            for t in 0..s {
                blend(pixels, w, h, x as i32, (l.link.1 + 13 * s + t) as i32, colour, a);
            }
        }
    }
    if o.link_focus {
        let grow = |r: PxRect, by: u32| (r.0.saturating_sub(by), r.1.saturating_sub(by), r.2 + 2 * by, r.3 + 2 * by);
        let rad = 3 * s;
        if hc {
            let c = sankasi_ui::theme::tokens()["color"][if dark(state) { "hc_dark" } else { "hc_light" }]["accent"].as_str().and_then(sankasi_ui::theme::hex).unwrap_or(colour);
            super::capture_ui::ring(pixels, w, h, grow(l.link, 2 * s), rad, 2 * s, c, a);
        } else {
            super::capture_ui::ring(pixels, w, h, grow(l.link, 2 * s), rad + s, s, token(state, "focus_ring_outer"), a);
            super::capture_ui::ring(pixels, w, h, grow(l.link, s), rad, s, token(state, "focus_ring_inner"), a);
        }
    }
}
