//! BL4084 (docs/design/icons/colourful-everywhere.md, design 2 Dec): the shared colour-tile primitive for every "colourful icon" surface.
//!
//! * [`icon_tile`]: a TILE: a rounded square of `slot` x `slot` logical px filled with the named hue's strictly vertical gradient (top stop lighter than bottom; the theme's dark or
//!   light stops from `icon_palette`), and a white glyph of `slot - 4` px centred in it by its visual centroid (so an asymmetric glyph does not drift).
//! * [`icon_glyph`]: the GLYPH treatment, for dense surfaces where tiles add noise: the glyph alone in the hue's colour (the top stop), no tile.
//!
//! Design rule, enforced by construction (there is no code path for any of these): no gloss, no glare, no specular band, no inner white border, no outer glow, no perimeter stroke,
//! no horizontal gradient component, and the tile never brightens on hover (a brighter tile would be a gloss cue): the hover fill is a plate BEHIND it, the pressed fill likewise.
//! Disabled is the same tile at 40 % opacity with no plate and no focus ring. First-party APP logos do not use this (they are the Fluid style, no tile).
//!
//! ```ignore
//! // a 24 px Wi-Fi tile in the status popover, radius role sm (6), at (x, y):
//! icon_tile(buf, theme, &mut icons, &IconTile::new("sky", "wifi", 24, 6.0), x, y, TileState::Rest);
//! ```
use crate::controls::aa_round_rect_a;
use crate::focus::draw_focus_ring_themed;
use crate::icons::{blit_icon, IconCache};
use crate::render::{rgb_to_u32, u32_to_rgb, Renderer};
use sankasi_ui::theme::Theme;

/// What a tile looks like right now.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TileState {
    /// at rest: the tile alone
    Rest,
    /// under the pointer: the theme's `hover` plate behind the tile (the tile itself does not change)
    Hover,
    /// pressed: the theme's `selected` plate behind the tile
    Pressed,
    /// keyboard focus: the 2 px `focus_ring` at the tile's edge, radius = tile radius - 2 (at least 2)
    Focused,
    /// disabled: the tile at 40 % opacity, no plate, no ring
    Disabled,
}

/// One tile: which hue, which glyph, how big.
#[derive(Clone, Copy, Debug)]
pub struct IconTile<'a> {
    /// a name of `design/tokens.json` `icon_palette.hues` (sky, indigo, violet, magenta, coral, amber, lime, teal, cyan, blue, emerald, rose, tangerine, slate)
    pub hue: &'a str,
    /// an icon name of the Sankasi icon theme
    pub glyph: &'a str,
    /// the tile's slot: N x N logical px (24 in menus and sidebars, 32 on launcher and Store tiles, 48 in empty states)
    pub slot: i32,
    /// the corner radius in logical px (the radius role of the surface: 6 sm, 8, 12)
    pub radius: f32,
}

impl<'a> IconTile<'a> {
    pub fn new(hue: &'a str, glyph: &'a str, slot: i32, radius: f32) -> Self {
        Self { hue, glyph, slot, radius }
    }
    /// The glyph's optical size: the slot less 2 px on every side.
    pub fn glyph_px(&self) -> i32 {
        self.slot - 4
    }
}

/// The opacity of a disabled tile.
pub const DISABLED_ALPHA: f32 = 0.40;

/// Where the visual centroid of a glyph bitmap lies relative to its box centre, in logical px (alpha-weighted), clamped to +-1.5 px so a lopsided glyph shifts but never leaves its tile.
fn centroid_shift(bmp: &crate::icons::IconBitmap) -> (f32, f32) {
    let (w, h) = (bmp.width * bmp.scale, bmp.height * bmp.scale);
    let (mut sx, mut sy, mut sa) = (0.0f64, 0.0f64, 0.0f64);
    for y in 0..h {
        for x in 0..w {
            let a = bmp.pixels[((y * w + x) * 4 + 3) as usize] as f64;
            sx += a * (x as f64 + 0.5);
            sy += a * (y as f64 + 0.5);
            sa += a;
        }
    }
    if sa <= 0.0 {
        return (0.0, 0.0);
    }
    let k = bmp.scale as f64;
    let (dx, dy) = ((w as f64 / 2.0 - sx / sa) / k, (h as f64 / 2.0 - sy / sa) / k);
    ((dx as f32).clamp(-1.5, 1.5), (dy as f32).clamp(-1.5, 1.5))
}

/// Paint the tile's gradient: every pixel of the rounded square takes its row's colour (a pure function of the row: the gradient is strictly vertical), blended at `alpha` with
/// the edge anti-aliased.
fn paint_gradient(buf: &mut Renderer, x: i32, y: i32, slot: i32, radius: f32, top: [u8; 3], bottom: [u8; 3], alpha: f32) {
    let k = buf.scale_f();
    let (bw, bh) = buf.size_px();
    let (px0, py0, size) = (x as f32 * k, y as f32 * k, slot as f32 * k);
    let r = (radius * k).min(size / 2.0);
    let (cx, cy, half) = (px0 + size / 2.0, py0 + size / 2.0, size / 2.0 - r);
    let pixels = buf.pixels_mut();
    for py in (py0.floor() as i32).max(0)..((py0 + size).ceil() as i32).min(bh as i32) {
        // the row's colour: t from the tile's first physical row (0) to its last (1)
        let t = ((py as f32 + 0.5 - py0) / size).clamp(0.0, 1.0);
        let c = [0, 1, 2].map(|i| (top[i] as f32 + (bottom[i] as f32 - top[i] as f32) * t).round() as u8);
        for qx in (px0.floor() as i32).max(0)..((px0 + size).ceil() as i32).min(bw as i32) {
            let (fx, fy) = ((qx as f32 + 0.5 - cx).abs(), (py as f32 + 0.5 - cy).abs());
            let (ox, oy) = ((fx - half).max(0.0), (fy - half).max(0.0));
            let sd = (ox * ox + oy * oy).sqrt() + (fx - half).max(fy - half).min(0.0) - r;
            let a = (0.5 - sd).clamp(0.0, 1.0) * alpha;
            if a > 0.0 {
                let i = py as usize * bw as usize + qx as usize;
                let d = u32_to_rgb(pixels[i]);
                pixels[i] = rgb_to_u32([0, 1, 2].map(|j| (d[j] as f32 + (c[j] as f32 - d[j] as f32) * a).round() as u8));
            }
        }
    }
}

/// Draw `tile` at (x, y) (its top-left, logical px) in `state`. Returns false (and draws nothing) when the hue or the glyph is unknown.
pub fn icon_tile(buf: &mut Renderer, theme: &Theme, icons: &mut IconCache, tile: &IconTile, x: i32, y: i32, state: TileState) -> bool {
    icon_tile_faded(buf, theme, icons, tile, x, y, state, 1.0)
}

/// [`icon_tile`] shown at `fade` (0..=1) of its opacity: the tile and its glyph together, as one piece (BL4444: an app fading its empty-state tile in
/// drew the gradient as two stacked halves, which read as two capsules; this is the one tile, faded).
pub fn icon_tile_faded(buf: &mut Renderer, theme: &Theme, icons: &mut IconCache, tile: &IconTile, x: i32, y: i32, state: TileState, fade: f32) -> bool {
    let fade = fade.clamp(0.0, 1.0);
    let Some((top, bottom)) = theme.icon_hue(tile.hue) else { return false };
    let Some(bmp) = icons.get(tile.glyph, tile.glyph_px() as u32, [255, 255, 255]) else { return false };
    // hover and pressed: a plate BEHIND the tile (2 px larger on every side so it shows; the tile does not brighten)
    let plate = match state {
        TileState::Hover => theme.token("hover"),
        TileState::Pressed => theme.token("selected"),
        _ => None,
    };
    if let Some(p) = plate {
        aa_round_rect_a(buf, (x - 2) as f32, (y - 2) as f32, (tile.slot + 4) as f32, (tile.slot + 4) as f32, tile.radius + 2.0, p, 1.0);
    }
    let alpha = if state == TileState::Disabled { DISABLED_ALPHA } else { 1.0 } * fade;
    paint_gradient(buf, x, y, tile.slot, tile.radius, top, bottom, alpha);
    // the white glyph, centred by its visual centroid; at 40 % with the tile when disabled
    let (dx, dy) = centroid_shift(&bmp);
    let inset = (tile.slot - tile.glyph_px()) as f32 / 2.0;
    let (gx, gy) = ((x as f32 + inset + dx).round() as i32, (y as f32 + inset + dy).round() as i32);
    if alpha < 1.0 {
        let mut faded = bmp.clone();
        for p in faded.pixels.as_chunks_mut::<4>().0 {
            p[3] = (p[3] as f32 * alpha).round() as u8;
        }
        blit_icon(buf, &faded, gx, gy);
    } else {
        blit_icon(buf, &bmp, gx, gy);
    }
    if state == TileState::Focused {
        draw_focus_ring_themed(buf, x as f32, y as f32, tile.slot as f32, tile.slot as f32, (tile.radius - 2.0).max(2.0), theme);
    }
    true
}

/// The GLYPH treatment: the glyph alone at `size` logical px in the hue's colour (its top stop), no tile. Disabled is 40 % opacity. Returns false when the hue or glyph is unknown.
pub fn icon_glyph(buf: &mut Renderer, theme: &Theme, icons: &mut IconCache, hue: &str, glyph: &str, x: i32, y: i32, size: i32, disabled: bool) -> bool {
    let Some((top, _)) = theme.icon_hue(hue) else { return false };
    let Some(mut bmp) = icons.get(glyph, size as u32, top) else { return false };
    if disabled {
        for p in bmp.pixels.as_chunks_mut::<4>().0 {
            p[3] = (p[3] as f32 * DISABLED_ALPHA).round() as u8;
        }
    }
    blit_icon(buf, &bmp, x, y);
    true
}

/// BL4087: Pixmap-compatible variant of [`icon_tile`] for surfaces that draw on
/// `tiny_skia::Pixmap` directly (e.g. the top-bar-native shell's status popovers).
/// Paints the gradient tile at `(x, y)` logical px with corner `radius`, then
/// blits the white glyph centred by its visual centroid. Returns false when the
/// hue or glyph is unknown (nothing drawn). No hover/pressed/focus plates —
/// those are compositor concerns; this is the static rest-state tile.
pub fn icon_tile_pixmap(
    pm: &mut tiny_skia::Pixmap,
    theme: &Theme,
    hue: &str,
    glyph: &str,
    x: i32,
    y: i32,
    slot: i32,
    radius: f32,
    scale: f32,
) -> bool {
    let Some((top, bottom)) = theme.icon_hue(hue) else { return false };
    let glyph_px = (slot - 4).max(4);
    let bmp = match crate::icon_theme::render(glyph, glyph_px as u32, [255, 255, 255]) {
        Some(b) => b,
        None => return false,
    };
    // Paint gradient tile onto the Pixmap via raw data_mut() byte access
    let k = scale;
    let (pw, ph) = (pm.width(), pm.height());
    let (px0, py0, size) = (x as f32 * k, y as f32 * k, slot as f32 * k);
    let r = (radius * k).min(size / 2.0);
    let (cx, cy, half) = (px0 + size / 2.0, py0 + size / 2.0, size / 2.0 - r);
    let data = pm.data_mut();
    for py in (py0.floor() as u32).min(ph)..((py0 + size).ceil() as u32).min(ph) {
        let t = ((py as f32 + 0.5 - py0) / size).clamp(0.0, 1.0);
        let c = [0, 1, 2].map(|i| (top[i] as f32 + (bottom[i] as f32 - top[i] as f32) * t).round() as u8);
        for qx in (px0.floor() as u32).min(pw)..((px0 + size).ceil() as u32).min(pw) {
            let (fx, fy) = ((qx as f32 + 0.5 - cx).abs(), (py as f32 + 0.5 - cy).abs());
            let (ox, oy) = ((fx - half).max(0.0), (fy - half).max(0.0));
            let sd = (ox * ox + oy * oy).sqrt() + (fx - half).max(fy - half).min(0.0) - r;
            let a = (0.5 - sd).clamp(0.0, 1.0);
            if a > 0.0 {
                let i = (py * pw + qx) as usize * 4;
                // BL4935: the tile carries its own coverage, not just colour, so a tile rendered
                // onto a transparent pixmap (a cache entry later drawn with draw_pixmap) shows.
                let d = [data[i], data[i + 1], data[i + 2]];
                data[i]     = (d[0] as f32 + (c[0] as f32 - d[0] as f32) * a).round() as u8;
                data[i + 1] = (d[1] as f32 + (c[1] as f32 - d[1] as f32) * a).round() as u8;
                data[i + 2] = (d[2] as f32 + (c[2] as f32 - d[2] as f32) * a).round() as u8;
                let old_a = data[i + 3] as f32;
                let new_a = old_a + (255.0 - old_a) * a;
                data[i + 3] = new_a.round() as u8;
            }
        }
    }
    // BL9670 (pc5audit/global-app-icons): glass highlight — a soft white
    // specular band across the top third of the tile gives every icon a
    // consistent glassy sheen and equal visual weight regardless of hue.
    // The highlight fades from α 0.22 at the top edge to 0 at one-third
    // height, clamped to the rounded-rect SDF so it never bleeds outside.
    {
        let hl_h = size / 3.0;
        for py in (py0.floor() as u32).min(ph)..((py0 + hl_h).ceil() as u32).min(ph) {
            let t = ((py as f32 + 0.5 - py0) / hl_h).clamp(0.0, 1.0);
            let hl_a = (1.0 - t) * 0.22;
            if hl_a <= 0.0 { continue; }
            for qx in (px0.floor() as u32).min(pw)..((px0 + size).ceil() as u32).min(pw) {
                let (fx, fy) = ((qx as f32 + 0.5 - cx).abs(), (py as f32 + 0.5 - cy).abs());
                let (ox, oy) = ((fx - half).max(0.0), (fy - half).max(0.0));
                let sd = (ox * ox + oy * oy).sqrt() + (fx - half).max(fy - half).min(0.0) - r;
                let cover = (0.5 - sd).clamp(0.0, 1.0);
                if cover <= 0.0 { continue; }
                let a = hl_a * cover;
                let i = (py * pw + qx) as usize * 4;
                let pa = data[i + 3] as f32;
                if pa <= 0.0 { continue; }
                for k in 0..3 {
                    data[i + k] = (data[i + k] as f32 + (255.0 - data[i + k] as f32) * a).round().min(255.0) as u8;
                }
            }
        }
    }
    // Blit white glyph centred by visual centroid
    let (dx, dy) = centroid_shift(&bmp);
    let inset = (slot - glyph_px) as f32 / 2.0;
    let (gx, gy) = ((x as f32 + inset + dx) * k, (y as f32 + inset + dy) * k);
    let bw = bmp.width * bmp.scale;
    let bh = bmp.height * bmp.scale;
    for by in 0..bh {
        for bx in 0..bw {
            let si = ((by * bw + bx) * 4) as usize;
            let a = bmp.pixels[si + 3];
            if a == 0 { continue; }
            let tx = gx.round() as i32 + bx as i32;
            let ty = gy.round() as i32 + by as i32;
            if tx < 0 || ty < 0 || tx >= pw as i32 || ty >= ph as i32 { continue; }
            let pi = (ty as u32 * pw + tx as u32) as usize * 4;
            let af = a as f32 / 255.0;
            let d = [data[pi], data[pi + 1], data[pi + 2]];
            data[pi]     = (d[0] as f32 + (255.0 - d[0] as f32) * af).round() as u8;
            data[pi + 1] = (d[1] as f32 + (255.0 - d[1] as f32) * af).round() as u8;
            data[pi + 2] = (d[2] as f32 + (255.0 - d[2] as f32) * af).round() as u8;
            data[pi + 3] = 255;
        }
    }
    true
}

/// BL4206: render a flat coloured icon tile and return its raw straight-alpha RGBA bytes.
/// Returns `(width, height, pixels)` or `None` when the hue or glyph cannot be resolved.
/// Callers that do not depend on `tiny_skia` directly use this instead of `icon_tile_pixmap`.
pub fn icon_tile_rgba(
    theme: &Theme,
    hue: &str,
    glyph: &str,
    slot: i32,
    radius: f32,
    scale: f32,
) -> Option<(u32, u32, Vec<u8>)> {
    let k = scale;
    let size_px = (slot as f32 * k).round() as u32;
    if size_px == 0 {
        return None;
    }
    let mut pm = tiny_skia::Pixmap::new(size_px, size_px)?;
    if !icon_tile_pixmap(&mut pm, theme, hue, glyph, 0, 0, slot, radius, k) {
        return None;
    }
    Some((size_px, size_px, pm.take()))
}

#[cfg(test)]
#[path = "icon_tile_tests.rs"]
mod tests;
