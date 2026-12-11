//! BL4010 (docs/design/display-monitor-tile.md, design; mock design-review/design-monitor-tile/mock.png): the monitor tile of Settings > Display >
//! Monitor Arrangement. A flat display at its true aspect ratio: a 3 px bezel (radius sm 6, inner 3), the current wallpaper thumbnail on the
//! screen, a number badge, the primary's 4 px accent strip, a stand (none on a laptop panel) and a caption of the model name and the effective
//! resolution under it. States: idle e0, hover e1 (bezel `text_secondary`, thumbnail +4 %), selected by pointer (bezel `text_primary`, caption name
//! in the accent), the 2-colour focus ring on the keyboard, drag (e2, 80 % opacity, snap guides, edge proximity highlight) and the Identify flash.
//! Everything is in logical pixels; colours are theme tokens.
#![allow(dead_code)] // BL4845 warnings sweep: pre-existing unused items, removal is out of scope
use super::*;
use sankasi_toolkit::controls::{aa_round_rect, aa_round_rect_a};

/// Bezel width around the screen, the bezel's outer radius (`sm`) and the screen's inner radius.
pub(crate) const BEZEL: i32 = 3;
pub(crate) const BEZEL_RADIUS: f32 = 6.0;
pub(crate) const SCREEN_RADIUS: f32 = 3.0;
/// Stand: neck 12 x 6, base 32 x 4, so 10 px under the bezel; the caption starts 6 px under the stand.
pub(crate) const NECK: (i32, i32) = (12, 6);
pub(crate) const BASE: (i32, i32) = (32, 4);
pub(crate) const STAND_H: i32 = NECK.1 + BASE.1;
pub(crate) const CAPTION_GAP: i32 = 6;
pub(crate) const CAPTION_LINE: i32 = 16;
pub(crate) const CAPTION_LINE_GAP: i32 = 2;
/// Everything under the bezel: the stand, the gap and the two caption lines.
pub(crate) const FOOT_H: i32 = STAND_H + CAPTION_GAP + 2 * CAPTION_LINE + CAPTION_LINE_GAP;
/// The number badge: a 20 px circle 6 px inside the screen's top left corner; the primary's strip is 4 px.
pub(crate) const BADGE_D: i32 = 20;
pub(crate) const BADGE_INSET: i32 = 6;
pub(crate) const STRIP_H: i32 = 4;
/// Identify flash: fade in 80 ms, hold 400 ms, fade out 140 ms (620 ms); reduced motion: one 200 ms border tint.
pub(crate) const FLASH_IN_MS: u64 = 80;
pub(crate) const FLASH_HOLD_MS: u64 = 400;
pub(crate) const FLASH_OUT_MS: u64 = 140;
pub(crate) const FLASH_REDUCED_MS: u64 = 200;
/// A dragged tile's edge within this many px of another tile's edge lights that edge up.
pub(crate) const PROXIMITY: i32 = 8;

/// What one tile looks like right now.
pub(crate) struct TileSpec<'a> {
    /// The bezel's outer rectangle.
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
    /// 1-based monitor number.
    pub number: usize,
    pub primary: bool,
    /// A laptop panel: no stand.
    pub builtin: bool,
    pub name: &'a str,
    pub resolution: &'a str,
    /// The current wallpaper, scaled to the screen; None paints the fallback field.
    pub thumb: Option<&'a crate::system_info::WallpaperThumbnail>,
    /// BL4890: the refresh rate and scale the caption shows with the resolution
    /// (vs-macOS review: "showing physical relationships, scale and refresh rate together").
    pub refresh_hz: u32,
    pub scale: f64,
    pub hover: bool,
    pub selected: bool,
    pub focus_ring: bool,
    pub dragging: bool,
    /// The Identify flash: 0 (none) to 1 (full), and whether it is the reduced-motion border tint.
    pub flash: f32,
    pub flash_reduced: bool,
    /// BL4423: the width the caption may use, centred under the stand: the tile's width, wider for a lone monitor (its 96 px tile would cut
    /// the model name; the card has room)
    pub caption_w: i32,
    /// BL4466: when true, draw the caption beside the tile (right-aligned) instead of below it,
    /// for the compact 88 px single-monitor card.
    pub caption_beside: bool,
}

/// Whether a connector is a laptop's own panel.
pub(crate) fn is_builtin(connector: &str) -> bool {
    let c = connector.to_ascii_lowercase();
    c.starts_with("edp") || c.starts_with("lvds") || c.starts_with("dsi")
}

/// The Identify flash level `ms` after it started: 0..1 (the accent overlay's strength before its 30 % cap), None once it is over.
pub(crate) fn flash_level(ms: u64, reduced: bool) -> Option<f32> {
    if reduced {
        return (ms < FLASH_REDUCED_MS).then_some(1.0);
    }
    if ms < FLASH_IN_MS {
        Some(ms as f32 / FLASH_IN_MS as f32)
    } else if ms < FLASH_IN_MS + FLASH_HOLD_MS {
        Some(1.0)
    } else if ms < FLASH_IN_MS + FLASH_HOLD_MS + FLASH_OUT_MS {
        Some(1.0 - (ms - FLASH_IN_MS - FLASH_HOLD_MS) as f32 / FLASH_OUT_MS as f32)
    } else {
        None
    }
}

/// BL4890: the caption's detail line — resolution, scale and refresh rate together
/// (vs-macOS review: "showing physical relationships, scale and refresh rate together").
pub(crate) fn bl4890_caption(resolution: &str, scale: f64, refresh_hz: u32) -> String {
    let scale = if scale.is_finite() && scale > 0.0 { scale } else { 1.0 };
    let scale_txt = if (scale - scale.round()).abs() < 0.01 {
        format!("{}x", scale.round() as i64)
    } else {
        format!("{scale:.2}x")
    };
    if refresh_hz > 0 {
        format!("{resolution} · {scale_txt} · {refresh_hz} Hz")
    } else {
        format!("{resolution} · {scale_txt}")
    }
}

/// e1 and e2 as soft layers under the bezel: (y offset, blur, alpha) of look-and-feel section 8 (dark values; the light look draws them lighter).
fn shadow(buf: &mut Renderer, theme: &Theme, x: i32, y: i32, w: i32, h: i32, layers: &[(f32, f32, f32)]) {
    let tint = theme.token("shadow").unwrap_or([0, 0, 0]);
    for &(dy, blur, a) in layers {
        let a = if theme.dark { a } else { a * 0.7 };
        // two passes, not four: each pass is rounded to 8 bits, and at a quarter of an e1 alpha (0.02 to 0.03) a pass moved no pixel of the dark look at all
        let steps = 2;
        for s in 0..steps {
            let grow = blur * (s as f32 + 1.0) / steps as f32 / 2.0;
            aa_round_rect_a(buf, x as f32 - grow, y as f32 + dy - grow, w as f32 + 2.0 * grow, h as f32 + 2.0 * grow, BEZEL_RADIUS + grow, tint, a * 0.6);
        }
    }
}

/// Draw one tile and its caption.
pub(crate) fn draw_tile(buf: &mut Renderer, theme: &Theme, font: &mut FontCache, t: &TileSpec) {
    let accent = theme.token("accent").unwrap_or([53, 105, 189]);
    let border = theme.token("border").unwrap_or([41, 46, 54]);
    let muted = theme.token("text_secondary").or_else(|| theme.token("muted")).unwrap_or([146, 156, 168]);
    let secondary = theme.token("text_secondary").unwrap_or(muted);
    // text_muted: the screen's wash and the stand (the spec's colour; `muted` above is the caption's, raised by BL4229)
    let wash = theme.token("text_muted").or_else(|| theme.token("muted")).unwrap_or(muted);
    let primary_ink = theme.token("text_primary").unwrap_or(theme.fg);
    let surface = theme.token("surface").unwrap_or_else(|| sankasi_toolkit::controls::raised(theme));
    // elevation: e0 idle, e1 hover, e2 drag
    if t.dragging {
        shadow(buf, theme, t.x, t.y, t.w, t.h, &[(1.0, 2.0, 0.36), (6.0, 14.0, 0.26)]);
    } else if t.hover {
        shadow(buf, theme, t.x, t.y, t.w, t.h, &[(1.0, 1.0, 0.12), (2.0, 6.0, 0.08)]);
    }
    // a dragged tile is drawn in a scratch copy of what is under it and laid back at 80 %
    let under: Option<Vec<u32>> = t.dragging.then(|| buf.pixels().to_vec());
    // BL5296: the bezel uses `border` when keyboard focus is active so the blue
    // focus_ring token colour is clearly distinguishable from selection. A white
    // bezel (primary_ink) on a selected tile produced a "heavy white perimeter"
    // that visually competed with the focus ring. Selection is still signalled
    // by the accent badge and caption colour; the bezel stays neutral under focus.
    let mut bezel = if t.focus_ring {
        border
    } else if t.selected {
        primary_ink
    } else if t.hover {
        secondary
    } else {
        border
    };
    if t.flash > 0.0 {
        bezel = sankasi_toolkit::anim::mix(bezel, accent, t.flash.clamp(0.0, 1.0));
    }
    aa_round_rect(buf, t.x as f32, t.y as f32, t.w as f32, t.h as f32, BEZEL_RADIUS, bezel);
    let (sx, sy, sw, sh) = (t.x + BEZEL, t.y + BEZEL, t.w - 2 * BEZEL, t.h - 2 * BEZEL);
    // the screen: the wallpaper thumbnail, else the surface under a 12 % wash of text_muted
    match t.thumb {
        Some(th) => blit_thumbnail(buf, th, sx, sy),
        None => {
            buf.fill_rect(sx, sy, sw as u32, sh as u32, surface);
            // BL4295: the wash is text_muted (the spec), not the caption colour: BL4229 raised `muted` above to text_secondary for contrast, which made the fallback
            // screen [40, 44, 50] against the bezel's [41, 46, 54] on the dark look: no bezel to see
            sankasi_toolkit::anim::blend_rect(buf, sx, sy, sw as u32, sh as u32, wash, 0.12);
        }
    }
    if t.hover {
        // +4 % luminance, the one signal of life on a hovered screen
        sankasi_toolkit::anim::blend_rect(buf, sx, sy, sw as u32, sh as u32, [255, 255, 255], 0.04);
    }
    if t.flash > 0.0 && !t.flash_reduced {
        sankasi_toolkit::anim::blend_rect(buf, sx, sy, sw as u32, sh as u32, accent, 0.30 * t.flash.clamp(0.0, 1.0));
    }
    // the primary's menu-bar strip, flush to the screen's top edge
    if t.primary {
        buf.fill_rect(sx, sy, sw as u32, STRIP_H as u32, accent);
    }
    // the number badge, below the strip when there is one
    let by = sy + BADGE_INSET + if t.primary { STRIP_H } else { 0 };
    let bx = sx + BADGE_INSET;
    aa_round_rect_a(buf, bx as f32, by as f32, BADGE_D as f32, BADGE_D as f32, BADGE_D as f32 / 2.0, accent, 0.9);
    let label = t.number.to_string();
    let lw = font.measure(&label).ceil() as i32;
    let lh = font.line_height().ceil() as i32;
    draw_text(buf, font, bx + (BADGE_D - lw) / 2, by + (BADGE_D - lh) / 2, &label, theme.token("accent_fg").unwrap_or([255, 255, 255]));
    // the ring of the bezel's own band re-covers the screen's square corners: the screen is round at 3 px inside the 6 px bezel
    sankasi_toolkit::focus::draw_rounded_ring_rect(buf, t.x as f32, t.y as f32, t.w as f32, t.h as f32, BEZEL_RADIUS, BEZEL as f32, bezel);
    if let Some(under) = under {
        // 80 %: what the tile painted mixed with what was there before
        let (bw, bh) = buf.size_px();
        let k = buf.scale_f();
        let (x0, y0) = (((t.x - 20) as f32 * k).max(0.0) as u32, ((t.y - 20) as f32 * k).max(0.0) as u32);
        let (x1, y1) = ((((t.x + t.w + 20) as f32 * k) as u32).min(bw), (((t.y + t.h + 20) as f32 * k) as u32).min(bh));
        let px = buf.pixels_mut();
        for yy in y0..y1 {
            for xx in x0..x1 {
                let i = (yy * bw + xx) as usize;
                let (a, b) = (sankasi_toolkit::render::u32_to_rgb(under[i]), sankasi_toolkit::render::u32_to_rgb(px[i]));
                px[i] = sankasi_toolkit::render::rgb_to_u32(sankasi_toolkit::anim::mix(a, b, 0.8));
            }
        }
    }
    // the stand: a flat neck and base, text_muted at 40 %; none on a laptop panel
    // BL4466: single-monitor compact card draws caption beside the tile, so the stand
    // (which sits below the tile) would push pixels past the 88 px card boundary.
    // Suppress it when caption_beside is set.
    if !t.builtin && !t.caption_beside {
        let cx = t.x + t.w / 2;
        sankasi_toolkit::anim::blend_rect(buf, cx - NECK.0 / 2, t.y + t.h, NECK.0 as u32, NECK.1 as u32, wash, 0.4);
        aa_round_rect_a(buf, (cx - BASE.0 / 2) as f32, (t.y + t.h + NECK.1) as f32, BASE.0 as f32, BASE.1 as f32, 2.0, wash, 0.4);
    }
    // BL4466: single-monitor compact card draws the caption beside the tile (right-aligned,
    // vertically centred) instead of below it. Multi-monitor keeps the centred-below layout.
    // BL4890: the caption's second line carries resolution, scale and refresh rate together
    // (vs-macOS review: "showing physical relationships, scale and refresh rate together").
    let detail = bl4890_caption(t.resolution, t.scale, t.refresh_hz);
    if t.caption_beside {
        let cap_x = t.x + t.w + 8;
        let cap_cy = t.y + t.h / 2;
        let name = fit_row_text(font, t.name, (t.caption_w - 8).max(16) as u32);
        draw_text(buf, font, cap_x, cap_cy - CAPTION_LINE, &name, if t.selected { accent } else { primary_ink });
        let dw = font.measure(&detail).ceil() as i32;
        let dx = (cap_x + (t.caption_w - 8).max(16)).max(cap_x) - dw;
        draw_text(buf, font, dx, cap_cy + CAPTION_LINE_GAP, &detail, muted);
    } else {
        // the caption: the model name (the connector when no model is known) and the effective resolution, centred under the stand
        let cap_y = t.y + t.h + STAND_H + CAPTION_GAP;
        let cx = t.x + t.w / 2;
        let name = fit_row_text(font, t.name, (t.caption_w.max(t.w) - 16).max(16) as u32);
        let nw = font.measure(&name).ceil() as i32;
        draw_text(buf, font, cx - nw / 2, cap_y, &name, if t.selected { accent } else { primary_ink });
        let rw = font.measure(&detail).ceil() as i32;
        draw_text(buf, font, cx - rw / 2, cap_y + CAPTION_LINE + CAPTION_LINE_GAP, &detail, muted);
    }
    // keyboard focus: the shared 2-colour ring on the bezel's outer boundary (never a thick blue box)
    if t.focus_ring {
        sankasi_toolkit::controls::draw_tile_focus_ring(buf, theme, t.x, t.y, t.w, t.h);
    }
}

/// The snap guides of a drag: a 1 px dashed line in the accent at 50 % from each edge of the dragged tile to the canvas bounds, and the edge of
/// another tile the dragged one comes within [`PROXIMITY`] of as a 2 px solid accent line.
pub(crate) fn draw_guides(buf: &mut Renderer, theme: &Theme, dragged: (i32, i32, i32, i32), others: &[(i32, i32, i32, i32)], canvas: (i32, i32, i32, i32)) {
    let accent = theme.token("accent").unwrap_or([53, 105, 189]);
    let (dx, dy, dw, dh) = dragged;
    let (cx, cy, cw, ch) = canvas;
    let dash = |buf: &mut Renderer, x: i32, y: i32, len: i32, vertical: bool| {
        let mut p = 0;
        while p < len {
            let seg = 4.min(len - p);
            if vertical {
                sankasi_toolkit::anim::blend_rect(buf, x, y + p, 1, seg as u32, accent, 0.5);
            } else {
                sankasi_toolkit::anim::blend_rect(buf, x + p, y, seg as u32, 1, accent, 0.5);
            }
            p += 8;
        }
    };
    for ex in [dx, dx + dw] {
        dash(buf, ex, cy, ch, true);
    }
    for ey in [dy, dy + dh] {
        dash(buf, cx, ey, cw, false);
    }
    // an edge of another tile within PROXIMITY of the matching edge of the dragged one lights up
    for &(ox, oy, ow, oh) in others {
        for (mine, theirs) in [(dx, ox + ow), (dx + dw, ox), (dx, ox), (dx + dw, ox + ow)] {
            if (mine - theirs).abs() <= PROXIMITY {
                buf.fill_rect(theirs - 1, oy, 2, oh as u32, accent);
            }
        }
        for (mine, theirs) in [(dy, oy + oh), (dy + dh, oy), (dy, oy), (dy + dh, oy + oh)] {
            if (mine - theirs).abs() <= PROXIMITY {
                buf.fill_rect(ox, theirs - 1, ow as u32, 2, accent);
            }
        }
    }
}
