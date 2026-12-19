//! BL10042 (owner/topbar-battery-like-mac): the one battery glyph of the desktop, drawn the way SF Symbols'
//! `battery.*` draws the macOS menu-bar battery — a rounded-rect OUTLINE stroked [`STROKE`], [`GAP`] of empty space inside
//! it, a fill bar whose width follows the charge, the terminal on the right, and the charging bolt over the fill (or, on
//! power and not charging, a small plug in its place). The top bar, the Control Centre's Battery tile and the Settings
//! Battery pane all call [`layer`] (or [`draw_into`]), so the glyph cannot drift apart between them; BL9873's solid pill
//! with its plug knocked out and BL10088's bar-only copy of it are both replaced by this.
//!
//! Low Power Mode (Settings > Battery > Low Power Mode) turns the fill bar macOS's yellow ([`LPM_YELLOW`]) at any charge,
//! as macOS does; at or below [`LOW`] % the fill is the caller's `red`.

use crate::controls_skia::{fill_round_rect, round_rect_path};
use crate::render::{unpack, Renderer};
use crate::theme::Rgb;
use tiny_skia::{Color, FillRule, LineCap, LineJoin, Paint, PathBuilder, Pixmap, Stroke, Transform};

/// The body (w, h) in logical px.
pub const BODY: (f32, f32) = (22.0, 11.0);
/// The body's corner radius, 3 pt as in SF Symbols.
pub const RADIUS: f32 = 3.0;
/// The outline's stroke, 1 pt.
pub const STROKE: f32 = 1.0;
/// Between the outline's inner edge and the fill bar, 1 pt.
pub const GAP: f32 = 1.0;
/// The terminal right of the body: the gap before it, its width and its height — 1.5 x 4.5 pt, rounded.
pub const NUB: (f32, f32, f32) = (1.0, 1.5, 4.5);
/// Stroke and fill are drawn at ~90 % of the ink's alpha.
pub const ALPHA: f32 = 0.9;
/// At or below this charge the fill bar is red.
pub const LOW: u8 = 10;
/// The fill bar's radius — concentric with the outline's (RADIUS less the stroke and the gap).
pub const FILL_RADIUS: f32 = (RADIUS - STROKE - GAP).max(1.0);
/// The narrowest fill bar drawn for a charge above zero, so 1 % still reads as a bar and not as nothing.
pub const FILL_MIN_W: f32 = 2.0;
/// The bolt's height inside the body and the width of the dark outline that separates it from the fill.
pub const BOLT_H: f32 = 9.0;
pub const MARK_EDGE: f32 = 1.0;
/// macOS's Low Power Mode yellow.
pub const LPM_YELLOW: Rgb = [0xFF, 0xD6, 0x0A];

/// The glyph's ink width: the body, the gap and the terminal. The bolt and the plug are drawn OVER the fill, inside
/// the body, so they add no width.
pub const INK_W: f32 = BODY.0 + NUB.0 + NUB.1;

/// BL10042: Low Power Mode (`low_power_mode` of the desktop config: 0 Never, 1 Only on Battery, 2 Always) is in effect
/// — the fill turns yellow — when it is not "Never" and, for "Only on Battery", the machine runs on its battery.
pub fn low_power_active(mode: u8, ac_online: bool) -> bool {
    matches!(mode, 1 | 2) && (mode == 2 || !ac_online)
}

/// The fill bar's colour: yellow in Low Power Mode, the caller's red at or below [`LOW`] %, the ink otherwise.
pub fn fill_color(percent: u8, low_power: bool, red: Rgb, ink: Rgb) -> Rgb {
    if low_power {
        LPM_YELLOW
    } else if percent <= LOW {
        red
    } else {
        ink
    }
}

/// The fill bar's rectangle inside the body: inset by the stroke and the gap, (x, y, w, h).
pub fn inner() -> (f32, f32, f32, f32) {
    let i = STROKE + GAP;
    (i, i, BODY.0 - 2.0 * i, BODY.1 - 2.0 * i)
}

fn paint(c: Rgb, a: f32) -> Paint<'static> {
    let mut p = Paint::default();
    p.set_color(Color::from_rgba8(c[0], c[1], c[2], (a.clamp(0.0, 1.0) * 255.0).round() as u8));
    p.anti_alias = true;
    p
}

fn edged(w: f32, scale: f32) -> Stroke {
    let mut s = Stroke { width: w * scale, ..Default::default() };
    s.line_cap = LineCap::Round;
    s.line_join = LineJoin::Round;
    s
}

/// The glyph on a layer of its own (the size a tray packs it in): `ink` is the surface's light colour, `bg` the colour
/// behind the mark (the bar's near-black) which outlines the bolt and the plug so they read on the white fill, `red` the
/// bar's red for a low charge.
pub fn layer(ink: Rgb, bg: Rgb, red: Rgb, percent: u8, charging: bool, ac_online: bool, low_power: bool, scale: f32) -> Option<Pixmap> {
    let (bw, bh) = BODY;
    let (gap, nw, nh) = NUB;
    let (lw, lh) = ((INK_W * scale).ceil() as u32, (bh * scale).ceil() as u32);
    let mut layer = Pixmap::new(lw, lh)?;
    // 1. the outline: the body's own rectangle, stroked with its outer edge on the body's edge
    if let Some(path) = round_rect_path(scale, STROKE / 2.0, STROKE / 2.0, bw - STROKE, bh - STROKE, RADIUS - STROKE / 2.0) {
        layer.stroke_path(&path, &paint(ink, ALPHA), &edged(STROKE, scale), Transform::identity(), None);
    }
    // 2. the terminal, right of the body with a gap of its own
    fill_round_rect(&mut layer, scale, bw + gap, (bh - nh) / 2.0, nw, nh, nw / 2.0, ink, ALPHA);
    // 3. the fill bar: the inner rectangle, as wide as the charge
    let (ix, iy, iw, ih) = inner();
    let p = percent.min(100) as f32 / 100.0;
    if p > 0.0 {
        let fw = (iw * p).max(FILL_MIN_W.min(iw));
        if let Some(path) = round_rect_path(scale, ix, iy, fw, ih, FILL_RADIUS) {
            layer.fill_path(&path, &paint(fill_color(percent, low_power, red, ink), ALPHA), FillRule::Winding, Transform::identity(), None);
        }
    }
    // 4. the bolt over the fill, or — on power and not charging — a small plug in its place. Each is drawn in its own box,
    // 9 px tall and centred in the body; the path is built already scaled, so the strokes below are device px.
    let k = BOLT_H / 10.0;
    let oy = (bh - BOLT_H) / 2.0;
    if charging {
        if let Some(path) = bolt_path(scale, (bw - 7.0 * k) / 2.0, oy) {
            layer.fill_path(&path, &paint(ink, ALPHA), FillRule::Winding, Transform::identity(), None);
            layer.stroke_path(&path, &paint(bg, 1.0), &edged(MARK_EDGE, scale), Transform::identity(), None);
        }
    } else if ac_online {
        if let Some(path) = plug_path(scale, (bw - 8.0 * k) / 2.0, oy) {
            // the dark under-stroke is the outline the white plug keeps on the white fill; the ink stroke is the plug itself
            layer.stroke_path(&path, &paint(bg, 1.0), &edged(MARK_EDGE * 2.6, scale), Transform::identity(), None);
            layer.stroke_path(&path, &paint(ink, ALPHA), &edged(MARK_EDGE * 1.1, scale), Transform::identity(), None);
        }
    }
    Some(layer)
}

/// The charging bolt, drawn in a 7 x 10 box 9 px tall at (`ox`, `oy`) in the body: the points are scaled by
/// `k * scale` and moved by `ox * scale`, `oy * scale`, so the caller strokes it at its own device width.
fn bolt_path(scale: f32, ox: f32, oy: f32) -> Option<tiny_skia::Path> {
    let k = BOLT_H / 10.0;
    let (ox, oy) = (ox * scale, oy * scale);
    let at = |(x, y): (f32, f32)| (x * k * scale + ox, y * k * scale + oy);
    let mut pb = PathBuilder::new();
    let a = at((4.9, 0.0));
    pb.move_to(a.0, a.1);
    for p in [(0.0, 5.7), (3.1, 5.7), (2.1, 10.0), (7.0, 4.2), (3.9, 4.2)] {
        let q = at(p);
        pb.line_to(q.0, q.1);
    }
    pb.close();
    pb.finish()
}

/// The plug (on AC, not charging), drawn in an 8 x 10 box at (`ox`, `oy`) in the body: two prongs, the head, the cord.
/// One path of subpaths, stroked — the same weight as the outline it sits in.
fn plug_path(scale: f32, ox: f32, oy: f32) -> Option<tiny_skia::Path> {
    let k = BOLT_H / 10.0;
    let at = |(x, y): (f32, f32)| (x * k * scale + ox * scale, y * k * scale + oy * scale);
    let mut pb = PathBuilder::new();
    let seg = |pb: &mut PathBuilder, a: (f32, f32), b: (f32, f32)| {
        let (p, q) = (at(a), at(b));
        pb.move_to(p.0, p.1);
        pb.line_to(q.0, q.1);
    };
    seg(&mut pb, (2.6, 0.4), (2.6, 3.0));
    seg(&mut pb, (5.4, 0.4), (5.4, 3.0));
    let (hx, hy) = at((1.2, 3.0));
    if let Some(head) = round_rect_path(scale, hx / scale, hy / scale, 5.6 * k, 3.6 * k, 1.0 * k) {
        pb.push_path(&head);
    }
    seg(&mut pb, (4.0, 6.6), (4.0, 9.6));
    pb.finish()
}

/// BL10042: the glyph on a software [`Renderer`] (the Settings pages and the other CPU-rendered apps), at the renderer's
/// own scale and composited over its pixels with the layer's own alpha. `bg` is the colour behind the mark; `x`, `y` the
/// glyph's top left in logical px.
#[allow(clippy::too_many_arguments)]
pub fn draw_into(buf: &mut Renderer, ink: Rgb, bg: Rgb, red: Rgb, percent: u8, charging: bool, ac_online: bool, low_power: bool, x: i32, y: i32) {
    let Some(layer) = layer(ink, bg, red, percent, charging, ac_online, low_power, buf.scale_f()) else { return };
    let (lw, lh) = (layer.width() as usize, layer.height() as usize);
    let ox = (x as f32 * buf.scale_f()).round() as i32;
    let oy = (y as f32 * buf.scale_f()).round() as i32;
    let (bw, bh) = (buf.size_px().0 as i32, buf.size_px().1 as i32);
    let clip = buf.clip_rect();
    let ceiling = buf.clip_y_max();
    for ly in 0..lh {
        for lx in 0..lw {
            let (px, py) = (ox + lx as i32, oy + ly as i32);
            if px < 0 || py < 0 || px >= bw || py >= bh {
                continue;
            }
            if let Some((rx, ry, rw, rh)) = clip {
                if (px as u32) < rx || (px as u32) >= rx + rw || (py as u32) >= ry + rh {
                    continue;
                }
            }
            if let Some(c) = ceiling {
                if (py as u32) >= c {
                    continue;
                }
            }
            // the layer is premultiplied RGBA, 4 bytes a pixel
            let src = &layer.data()[(ly * lw + lx) * 4..][..4];
            let a = src[3] as u32;
            if a == 0 {
                continue;
            }
            let dst = unpack(buf.pixels_mut()[(py as u32 * bw as u32 + px as u32) as usize]);
            let mix = |s: u8, d: u8| (s as u32 * a + d as u32 * (255 - a)) / 255;
            buf.pixels_mut()[(py as u32 * bw as u32 + px as u32) as usize] = crate::render::pack([
                mix(src[0], dst[0]) as u8,
                mix(src[1], dst[1]) as u8,
                mix(src[2], dst[2]) as u8,
            ]);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The premultiplied pixel at (`x`, `y`) logical px of the layer.
    fn px(pm: &Pixmap, x: f32, y: f32, scale: f32) -> [u8; 4] {
        let c = pm.pixel((x * scale) as u32, (y * scale) as u32).unwrap();
        [c.red(), c.green(), c.blue(), c.alpha()]
    }

    /// The macOS Low Power yellow at [`ALPHA`]: a lot of red, some green, no blue.
    fn yellow(p: [u8; 4]) -> bool {
        p[0] > 200 && p[1] > 150 && p[2] < 120 && p[3] > 0
    }

    /// The number of dark (the bolt/plug outline) pixels inside the body's interior; the layer's own empty pixels
    /// (alpha 0) and an antialiased fill corner are not counted — they are the layer, not a mark.
    fn dark_inside_body(pm: &Pixmap, scale: f32) -> usize {
        let (x0, y0) = ((STROKE + GAP * 0.5) * scale, (STROKE + GAP * 0.5) * scale);
        let n = ((BODY.0 - 2.0 * (STROKE + GAP * 0.5)) * scale) as u32;
        let m = ((BODY.1 - 2.0 * (STROKE + GAP * 0.5)) * scale) as u32;
        let mut count = 0;
        for y in 0..m {
            for x in 0..n {
                let c = pm.pixel(x0 as u32 + x, y0 as u32 + y).unwrap();
                // the mark's outline is drawn at full alpha; a fill corner's antialiasing is not
                if c.alpha() > 200 && (c.red() as u32 + c.green() as u32 + c.blue() as u32) / 3 < 60 {
                    count += 1;
                }
            }
        }
        count
    }

    const INK: Rgb = [235, 235, 245];
    const BG: Rgb = [10, 10, 12];
    const RED: Rgb = [255, 69, 58];

    /// BL10042: the body is the macOS menu-bar box — 22 x 11 pt with its 1.5 x 4.5 terminal, 24.5 px of ink — and the
    /// glyph box a test measures is that, not a larger "battery" blob.
    #[test]
    fn the_glyph_box_is_the_macos_one() {
        assert_eq!(BODY, (22.0, 11.0));
        assert_eq!(NUB, (1.0, 1.5, 4.5));
        assert_eq!(INK_W, 24.5);
        let layer = layer(INK, BG, RED, 100, false, false, false, 1.0).unwrap();
        assert_eq!((layer.width() as i32, layer.height() as i32), (25, 11));
    }

    /// BL10042: the bolt stands in the glyph only while charging; on AC and not charging it is the small plug inside the
    /// body, and on battery neither — never a separate plug item beside the battery.
    #[test]
    fn the_mark_is_the_bolt_only_when_charging() {
        let layer = |charging: bool, ac: bool| layer(INK, BG, RED, 100, charging, ac, false, 2.0).unwrap();
        let (discharging, charging, plugged) = (layer(false, false), layer(true, false), layer(false, true));
        // the bolt's lower-left edge, mid-way along the segment from its notch to its foot: the dark outline there
        let k = BOLT_H / 10.0;
        let ox = (BODY.0 - 7.0 * k) / 2.0;
        let oy = (BODY.1 - BOLT_H) / 2.0;
        let edge = (2.6 * k + ox, 7.85 * k + oy);
        assert!(px(&charging, edge.0, edge.1, 2.0)[0] < 60, "the charging bolt is outlined dark along its edge: {edge:?}");
        // on battery the bolt's edge is not there: the fill shows through, not the dark outline
        let p = px(&discharging, edge.0, edge.1, 2.0);
        assert!(p[3] > 0 && p[0] > 60, "on battery: the bolt's edge is not there, got {p:?}");
        // on power and not charging the plug is: its prong, stroked in the ink over the dark outline, is light there
        let pk = BOLT_H / 10.0;
        let pox = (BODY.0 - 8.0 * pk) / 2.0;
        let oy = (BODY.1 - BOLT_H) / 2.0;
        let prong = (2.6 * pk + pox, 1.7 * pk + oy);
        let p = px(&plugged, prong.0, prong.1, 2.0);
        assert!(p[0] > 150 && p[1] > 150, "on power and not charging the plug's prong is drawn, got {p:?}");
        // the bolt is the mark of charging: its dark outline is there, on a battery and on power neither
        assert!(dark_inside_body(&charging, 2.0) > 0);
        assert_eq!(dark_inside_body(&discharging, 2.0), 0);
        // and on power and not charging the plug stands in the bolt's place — a different mark, inside the body
        assert!(dark_inside_body(&plugged, 2.0) > 0);
        assert_ne!(dark_inside_body(&plugged, 2.0), dark_inside_body(&charging, 2.0), "the plug is not the bolt");
    }

    /// BL10042: Low Power Mode fills the body yellow at any charge; the red of a low charge yields to it.
    #[test]
    fn low_power_fills_yellow() {
        assert_eq!(fill_color(100, false, RED, INK), INK);
        assert_eq!(fill_color(LOW, false, RED, INK), RED);
        assert_eq!(fill_color(50, true, RED, INK), LPM_YELLOW);
        assert_eq!(fill_color(5, true, RED, INK), LPM_YELLOW);
        let (ix, iy, _iw, ih) = inner();
        for mode in [0u8, 1, 2] {
            let on_ac = layer(INK, BG, RED, 50, false, true, low_power_active(mode, true), 2.0).unwrap();
            let on_batt = layer(INK, BG, RED, 50, false, false, low_power_active(mode, false), 2.0).unwrap();
            let fill = |pm: &Pixmap| px(pm, ix + 1.0, iy + ih / 2.0, 2.0);
            assert_eq!(yellow(fill(&on_ac)), mode == 2, "on AC: mode {mode} fill is yellow");
            assert_eq!(yellow(fill(&on_batt)), mode != 0, "on battery: mode {mode} fill is yellow");
            if mode != 2 {
                let p = fill(&on_ac);
                assert!(!yellow(p) && p[0] > 150, "the other fills stay the ink");
            }
        }
    }

    /// BL10042: the same glyph at 1x and 2x: the outline ring, the 1 px of air and the fill bar read at both scales.
    #[test]
    fn the_glyph_reads_at_one_and_two_x() {
        let (ix, iy, iw, ih) = inner();
        for scale in [1.0, 2.0] {
            let layer = layer(INK, BG, RED, 50, false, false, false, scale).unwrap();
            // the top edge of the outline: ink
            assert!(px(&layer, ix + iw / 2.0, STROKE / 2.0, scale)[0] > 200, "outline at {scale}x");
            // the air between the outline and the fill
            assert!(px(&layer, ix + iw / 2.0, STROKE + GAP / 2.0, scale)[3] < 128, "gap at {scale}x");
            // the fill bar at 50 %
            assert!(px(&layer, ix + iw / 4.0, iy + ih / 2.0, scale)[0] > 200, "fill at {scale}x");
            // past the fill: no bar
            assert_eq!(px(&layer, ix + iw - 1.0, iy + ih / 2.0, scale)[3], 0, "no fill past 50 % at {scale}x");
            // the terminal
            assert!(px(&layer, BODY.0 + NUB.0 + NUB.1 / 2.0, BODY.1 / 2.0, scale)[0] > 200, "terminal at {scale}x");
        }
    }
}