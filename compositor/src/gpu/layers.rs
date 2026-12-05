//! The GPU frame in layers (owner PC, Vega 8 at 4K: a whole frame composed on the CPU took 25 ms, so a window drag or
//! the overview ran at 20 fps). Each layer is a texture the CPU makes only when that layer changes:
//! - the background: what lies under the windows (the wallpaper, Home), composed by the CPU;
//! - per window, its decoration (shadow and title bar) and its buffer;
//! - per layer client above the windows (top bar, dock, launcher), its buffer, frosted over a GPU blur of the frame
//!   under it, blurred again only when that changed.
//!
//! A decoration is drawn by the CPU's own code (draw_shadow, draw_ssd_at) twice, over black and over white, in a
//! buffer of its own. Both are affine per channel in what lies under them (the shadow multiplies by its tint, the
//! title bar blends over), so the two images give the offset P (over black) and the factor K (white minus black):
//! the GPU then makes `under * K + P`, exactly what the CPU makes over the real frame, wherever the window is.

use std::hash::{Hash, Hasher};

use crate::state::{CompositorState, Rect, WindowState};

/// A window's decoration: where its buffer's top-left goes (frame pixels), its size, and the offset and factor images
/// (RGBA, alpha 255).
pub struct Deco {
    pub at: (i32, i32),
    pub size: (u32, u32),
    pub p: Vec<u8>,
    pub k: Vec<u8>,
    /// Where the decoration is opaque to the last pixel (the title bar's rows below its rounded corners), in the images'
    /// own pixels: whatever lies under it, in the buffer or in a window below, does not show.
    pub solid: Option<Rect>,
    /// The smallest rectangle (the images' own pixels) holding every pixel where the offset image P is not black. Outside
    /// it the decoration is a pure multiply (the shadow's strips): one pass, not two.
    pub pbox: Option<Rect>,
}

/// What a window's decoration depends on, not where it is, in two parts: what the shadow and the border are made from
/// (the frame's size, focus, scale, the look), and what only the title bar shows (hover, press, tabs, toolbar).
/// A change in the second part redraws the title bar's rows only (`window_deco_band`).
pub fn deco_parts(ws: &WindowState, s: u32, look: &crate::shell::SsdLook) -> (u64, u64) {
    let mut h = std::collections::hash_map::DefaultHasher::new();
    let f = crate::windows::motion::frame_of(ws);
    (f.width, f.height, f.x - ws.geometry.x, f.y - ws.geometry.y).hash(&mut h);
    (ws.focused, ws.chrome, ws.fullscreen, ws.maximized, ws.tiled).hash(&mut h);
    // App ID selects fixed-size control rules; never look up the app catalogue per frame.
    // WN1: the raw window title has no pixels and is absent from the bar key.
    (ws.ssd_radius, s, &ws.app_id).hash(&mut h);
    // the focus fade's shadow and ring are in the images: a new image for each 1/32 of the fade (the GPU path draws them from the
    // numbers every frame and never needs it)
    crate::ssd::focus_progress(ws)
        .map(|p| (p * 32.0) as u32)
        .hash(&mut h);
    ws.focus_from.map(f64::to_bits).hash(&mut h);
    format!("{look:?}").hash(&mut h);
    let base = h.finish();
    let mut h = std::collections::hash_map::DefaultHasher::new();
    (
        ws.hovered_button,
        // BL1333: focused title-bar presence reveals glyphs without group hover.
        ws.titlebar_pointer,
        ws.pressed_button,
        ws.tab_group,
        ws.tab_index,
    )
        .hash(&mut h);
    ws.tabs.hash(&mut h);
    ws.toolbar.hash(&mut h);
    crate::ssd::hover_progress(ws).to_bits().hash(&mut h);
    crate::ssd::press_progress(ws).to_bits().hash(&mut h);
    crate::windows::motion::shadow_focus_mix(ws).to_bits().hash(&mut h);
    (base, h.finish())
}

/// What a window's decoration depends on, not where it is.
pub fn deco_key(ws: &WindowState, s: u32, look: &crate::shell::SsdLook) -> u64 {
    let (base, bar) = deco_parts(ws, s, look);
    let mut h = std::collections::hash_map::DefaultHasher::new();
    (base, bar).hash(&mut h);
    h.finish()
}

/// Where a decoration's images lie: the origin (logical), their size (frame pixels), the frame in them (logical), the shadow's style.
struct Geo {
    ox: i32,
    oy: i32,
    w: u32,
    h: u32,
    local: Rect,
    style: crate::windows::motion::ShadowStyle<'static>,
}

fn deco_geo(ws: &WindowState, s: u32, look: &crate::shell::SsdLook) -> Option<Geo> {
    use crate::windows::motion::{shadow_extent, ShadowStyle};
    // a window drawn inside a REAL host window (host_id) has the host's frame; one placed by Home's work area
    // (windows::HOME_HOST) draws its own title bar and controls like any other window (design review 22 Nov 03:50 MST)
    if ws.host_id.is_some_and(|h| h != crate::windows::HOME_HOST) {
        return None;
    }
    if (ws.fullscreen && !ws.chrome) || crate::ssd::frames_itself(ws) {
        return None;
    }
    let s = s.max(1);
    let si = s as i32;
    let f = crate::ssd::edge_rect(ws);
    let style = ShadowStyle::of(ws, look);
    let (fx, fy, fw, fh) = (f.x * si, f.y * si, f.width * s, f.height * s);
    let (mut x0, mut y0, mut x1, mut y1) = (fx, fy, fx + fw as i32, fy + fh as i32);
    if !ws.fullscreen {
        // During focus transfer the renderer paints both elevations. In
        // particular, losing focus still starts with the full e4 shadow;
        // allocating only the destination e3 extent cuts off its outer tail.
        let fading = crate::windows::motion::casts_window_shadow(ws) && crate::ssd::focus_progress(ws).is_some_and(|p| p < 1.0);
        let previous = ShadowStyle { layers: look.shadow_for(ws, !ws.focused), radius: style.radius };
        for shadow in std::iter::once(style).chain(fading.then_some(previous)) {
            let (mx, my, mw, mh) = shadow_extent(fw, fh, shadow, s);
            x0 = x0.min(fx + mx);
            y0 = y0.min(fy + my);
            x1 = x1.max(fx + mx + mw as i32);
            y1 = y1.max(fy + my + mh as i32);
        }
    }
    // the buffer's origin on a whole logical pixel, so the CPU draws it exactly as in the frame
    let (ox, oy) = (x0.div_euclid(si), y0.div_euclid(si));
    let (w, h) = ((x1 - ox * si) as u32, (y1 - oy * si) as u32);
    if w == 0 || h == 0 {
        return None;
    }
    let local = Rect {
        x: f.x - ox,
        y: f.y - oy,
        width: f.width,
        height: f.height,
    };
    Some(Geo {
        ox,
        oy,
        w,
        h,
        local,
        style,
    })
}

/// The decoration of `ws` at scale `s`, None for a window with neither shadow nor title bar.
pub fn window_deco(ws: &WindowState, s: u32, look: &crate::shell::SsdLook) -> Option<Deco> {

    let s = s.max(1);
    let si = s as i32;
    let Geo {
        ox,
        oy,
        w,
        h,
        local,
        style,
    } = deco_geo(ws, s, look)?;
    let mut images = [0u8, 255u8].map(|v| {
        let mut b = vec![v; (w * h * 4) as usize];
        for px in b.as_chunks_mut::<4>().0 {
            px[3] = 255;
        }
        b
    });
    let state_look = look;
    // both images at one instant of a focus fade (see `with_clock_held`)
    crate::windows::motion::with_clock_held(|| {
        for b in images.iter_mut() {
            if !ws.fullscreen {
                crate::windows::motion::draw_window_shadow(b, w, h, ws, local.into(), look, look.shadow_tint, s);
                crate::shell::draw_window_edge(b, w, h, ws, s, (ox, oy), state_look);
            }
            if ws.chrome {
                crate::shell::draw_ssd_unfrosted_at(b, w, h, ws, s, (ox, oy), state_look);
            }
        }
    });
    let [p, white] = images;
    let mut k = white;
    for (kp, pp) in k
        .as_chunks_mut::<4>()
        .0
        .iter_mut()
        .zip(p.as_chunks::<4>().0)
    {
        for c in 0..3 {
            kp[c] = kp[c].saturating_sub(pp[c]);
        }
        kp[3] = 255;
    }
    let solid = opaque_title_band(ws, s, (ox, oy), (w, h), &k);
    let pbox = nonblack_box(&p, w, h);
    Some(Deco {
        at: (ox * si, oy * si),
        size: (w, h),
        p,
        k,
        solid,
        pbox,
    })
}

/// The rows of a decoration's images that the title bar covers, made again on their own when hover, press, tabs or toolbar changes. `size` is the images' size as they are in the scene; None when the bar's rows cannot be made alone
/// (the size changed, no title bar, a window without the border ring), and then the whole decoration is made again.
/// The rows are exactly those `window_deco` makes (the shadow, the border and the bar drawn into a buffer of just those
/// rows, at the same offset): the images with these rows put in are the images of the whole.
pub struct DecoBand {
    /// the images' rows `y0..y1`
    pub rows: (u32, u32),
    pub size: (u32, u32),
    pub p: Vec<u8>,
    pub k: Vec<u8>,
    /// as `Deco::solid`, in the images' own pixels
    pub solid: Option<Rect>,
    /// where the images' top-left goes in the frame, as `Deco::at`
    pub at: (i32, i32),
}

pub fn window_deco_band(
    ws: &WindowState,
    s: u32,
    look: &crate::shell::SsdLook,
    size: (u32, u32),
) -> Option<DecoBand> {

    let s = s.max(1);
    let si = s as i32;
    let g = deco_geo(ws, s, look)?;
    if (g.w, g.h) != size || ws.fullscreen || !ws.chrome || crate::ssd::window_radius(ws) == 0 {
        return None;
    }
    let tb = crate::ssd::titlebar_rect(ws);
    let y0 = (tb.y - g.oy) * si;
    let bh = tb.height * s;
    if y0 < 0 || bh == 0 || (y0 as u32 + bh) > g.h {
        return None;
    }
    // the rows' own origin, on a whole logical pixel (the bar's top is)
    let origin = (g.ox, tb.y);
    let local = Rect {
        y: g.local.y - (tb.y - g.oy),
        ..g.local
    };
    let (w, bh) = (g.w, bh);
    let mut images = [0u8, 255u8].map(|v| {
        let mut b = vec![v; (w * bh * 4) as usize];
        for px in b.as_chunks_mut::<4>().0 {
            px[3] = 255;
        }
        b
    });
    crate::windows::motion::with_clock_held(|| {
        for b in images.iter_mut() {
            crate::windows::motion::draw_window_shadow(b, w, bh, ws, local.into(), look, look.shadow_tint, s);
            crate::shell::draw_window_edge(b, w, bh, ws, s, origin, look);
            crate::shell::draw_ssd_unfrosted_at(b, w, bh, ws, s, origin, look);
        }
    });
    let [p, white] = images;
    let mut k = white;
    for (kp, pp) in k
        .as_chunks_mut::<4>()
        .0
        .iter_mut()
        .zip(p.as_chunks::<4>().0)
    {
        for c in 0..3 {
            kp[c] = kp[c].saturating_sub(pp[c]);
        }
        kp[3] = 255;
    }
    let solid = opaque_title_band(ws, s, origin, (w, bh), &k).map(|r| Rect { y: r.y + y0, ..r });
    Some(DecoBand {
        rows: (y0 as u32, y0 as u32 + bh),
        size,
        p,
        k,
        solid,
        at: (g.ox * si, g.oy * si),
    })
}

/// Where a window's decoration goes (frame pixels, relative to the window's geometry origin) and its size, with nothing
/// drawn: the box of the shadow and the frame. None for a window with neither shadow nor title bar.
pub fn deco_place(
    ws: &WindowState,
    s: u32,
    look: &crate::shell::SsdLook,
) -> Option<((i32, i32), (u32, u32))> {
    let g = deco_geo(ws, s, look)?;
    let si = s.max(1) as i32;
    Some((
        (
            g.ox * si - ws.geometry.x * si,
            g.oy * si - ws.geometry.y * si,
        ),
        (g.w, g.h),
    ))
}

/// What a window's title bar picture depends on, in two parts: the size, focus, scale and look (the bar is made whole
/// again), and what only the bar shows (hover, press, tabs, toolbar). Neither holds the window's place or the focus
/// fade's step: the GPU draws the shadow and the ring from the window's numbers every frame.
pub fn bar_parts(ws: &WindowState, s: u32, look: &crate::shell::SsdLook) -> (u64, u64) {
    let mut h = std::collections::hash_map::DefaultHasher::new();
    let tb = crate::ssd::titlebar_rect(ws);
    (
        tb.width,
        tb.height,
        tb.x - ws.geometry.x,
        tb.y - ws.geometry.y,
    )
        .hash(&mut h);
    (ws.focused, ws.chrome, ws.fullscreen, ws.maximized, ws.tiled).hash(&mut h);
    // App ID selects fixed-size control rules; never look up the app catalogue per frame.
    // WN1: the raw window title has no pixels and is absent from the bar key.
    (ws.ssd_radius, s, &ws.app_id).hash(&mut h);
    format!("{look:?}").hash(&mut h);
    // BL1275: the bar image contains the sampled focus palette and controls.
    crate::windows::motion::shadow_focus_mix(ws).to_bits().hash(&mut h);
    let base = h.finish();
    let mut h = std::collections::hash_map::DefaultHasher::new();
    (
        ws.hovered_button,
        // BL1333: focused title-bar presence reveals glyphs without group hover.
        ws.titlebar_pointer,
        ws.pressed_button,
        ws.tab_group,
        ws.tab_index,
    )
        .hash(&mut h);
    ws.tabs.hash(&mut h);
    ws.toolbar.hash(&mut h);
    crate::ssd::hover_progress(ws).to_bits().hash(&mut h);
    (base, h.finish())
}

/// A window's title bar alone (no shadow, no ring under it): its offset and factor images, as `Deco`'s, and where it goes.
pub struct Bar {
    /// the images' top-left, frame pixels relative to the window's geometry origin
    pub rel: (i32, i32),
    pub size: (u32, u32),
    pub p: Vec<u8>,
    pub k: Vec<u8>,
    /// where the bar is opaque to the last pixel, in the same relative frame pixels
    pub solid: Option<Rect>,
}

/// The title bar of `ws` at scale `s` as an offset and a factor image of the bar's own rows (a hundred thousand pixels at 4K
/// where the whole decoration is ten million). None without a title bar.
pub fn window_bar(ws: &WindowState, s: u32, look: &crate::shell::SsdLook) -> Option<Bar> {
    if !ws.chrome || ws.fullscreen || ws.host_id.is_some_and(|h| h != crate::windows::HOME_HOST) {
        return None;
    }
    if crate::ssd::frames_itself(ws) {
        return None;
    }
    let s = s.max(1);
    let si = s as i32;
    let tb = crate::ssd::titlebar_rect(ws);
    let (w, h) = (tb.width * s, tb.height * s);
    if w == 0 || h == 0 {
        return None;
    }
    let origin = (tb.x, tb.y);
    let mut images = [0u8, 255u8].map(|v| {
        let mut b = vec![v; (w * h * 4) as usize];
        for px in b.as_chunks_mut::<4>().0 {
            px[3] = 255;
        }
        b
    });
    for b in images.iter_mut() {
        crate::shell::draw_ssd_unfrosted_at(b, w, h, ws, s, origin, look);
    }
    let [p, white] = images;
    let mut k = white;
    for (kp, pp) in k
        .as_chunks_mut::<4>()
        .0
        .iter_mut()
        .zip(p.as_chunks::<4>().0)
    {
        for c in 0..3 {
            kp[c] = kp[c].saturating_sub(pp[c]);
        }
        kp[3] = 255;
    }
    let rel = ((tb.x - ws.geometry.x) * si, (tb.y - ws.geometry.y) * si);
    let solid = opaque_title_band(ws, s, origin, (w, h), &k).map(|r| Rect {
        x: r.x + rel.0,
        y: r.y + rel.1,
        ..r
    });
    Some(Bar {
        rel,
        size: (w, h),
        p,
        k,
        solid,
    })
}

/// The bounding box of the pixels of the RGBA image `p` (`w` x `h`) whose colour is not black; None when all are.
pub fn nonblack_box(p: &[u8], w: u32, h: u32) -> Option<Rect> {
    let (mut x0, mut y0, mut x1, mut y1) = (w, h, 0u32, 0u32);
    for (y, row) in p.chunks_exact(w as usize * 4).enumerate().take(h as usize) {
        let y = y as u32;
        let Some(first) = row
            .as_chunks::<4>()
            .0
            .iter()
            .position(|px| px[..3] != [0, 0, 0])
        else {
            continue;
        };
        let last = row
            .as_chunks::<4>()
            .0
            .iter()
            .rposition(|px| px[..3] != [0, 0, 0])
            .unwrap_or(first);
        x0 = x0.min(first as u32);
        x1 = x1.max(last as u32 + 1);
        y0 = y0.min(y);
        y1 = y1.max(y + 1);
    }
    (x1 > x0 && y1 > y0).then(|| Rect {
        x: x0 as i32,
        y: y0 as i32,
        width: x1 - x0,
        height: y1 - y0,
    })
}

/// How a piece of a decoration is drawn.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DecoPass {
    /// the factor image alone: no offset here (the shadow's strips); one pass
    Mul,
    /// the offset image alone, replacing what is under it: the factor is zero here (an opaque title bar); one pass,
    /// and no read of the frame
    Replace,
    /// under * K + P: the factor, then the offset
    Both,
}

/// `piece` (frame pixels, inside the decoration placed at `at`) cut into the passes it needs, from the decoration's
/// `pbox` (where P is not black) and `solid` (where K is zero), both in the images' pixels. The pieces tile `piece`.
pub fn deco_passes(
    piece: Rect,
    at: Rect,
    pbox: Option<Rect>,
    solid: Option<Rect>,
) -> Vec<(Rect, DecoPass)> {
    let shift = |r: Rect| Rect {
        x: r.x + at.x,
        y: r.y + at.y,
        ..r
    };
    let Some(pb) = pbox.map(shift) else {
        return vec![(piece, DecoPass::Mul)];
    };
    let mut out: Vec<(Rect, DecoPass)> = around(piece, Some(pb))
        .into_iter()
        .map(|r| (r, DecoPass::Mul))
        .collect();
    let Some(inside) = intersect(piece, pb) else {
        return vec![(piece, DecoPass::Mul)];
    };
    match solid.map(shift).and_then(|s| intersect(inside, s)) {
        Some(sol) => {
            out.push((sol, DecoPass::Replace));
            out.extend(
                around(inside, Some(sol))
                    .into_iter()
                    .map(|r| (r, DecoPass::Both)),
            );
        }
        None => out.push((inside, DecoPass::Both)),
    }
    out
}

/// The overlap of two rectangles, None when they share no pixel.
pub fn intersect(a: Rect, b: Rect) -> Option<Rect> {
    let x0 = a.x.max(b.x);
    let y0 = a.y.max(b.y);
    let x1 = (a.x + a.width as i32).min(b.x + b.width as i32);
    let y1 = (a.y + a.height as i32).min(b.y + b.height as i32);
    (x1 > x0 && y1 > y0).then(|| Rect {
        x: x0,
        y: y0,
        width: (x1 - x0) as u32,
        height: (y1 - y0) as u32,
    })
}

/// The title bar's rows below the window's corners, inset from its sides by the corner radius, when the factor image `k`
/// (white less black: what of the frame under it shows through) is zero over all of it, i.e. the bar is opaque there.
/// In the images' pixels (`origin` is the images' top-left in logical pixels, `size` theirs in frame pixels).
fn opaque_title_band(
    ws: &WindowState,
    s: u32,
    origin: (i32, i32),
    size: (u32, u32),
    k: &[u8],
) -> Option<Rect> {
    if !ws.chrome || ws.fullscreen {
        return None;
    }
    let tb = crate::ssd::titlebar_rect(ws);
    let r = crate::ssd::window_radius(ws) as i32;
    let (x, y) = (tb.x + r, tb.y + r);
    let (w, h) = (tb.width as i32 - 2 * r, tb.height as i32 - r);
    if w <= 0 || h <= 0 {
        return None;
    }
    let si = s as i32;
    let band = Rect {
        x: (x - origin.0) * si,
        y: (y - origin.1) * si,
        width: (w * si) as u32,
        height: (h * si) as u32,
    };
    if band.x < 0
        || band.y < 0
        || (band.x as u32 + band.width) > size.0
        || (band.y as u32 + band.height) > size.1
    {
        return None;
    }
    for row in band.y as u32..band.y as u32 + band.height {
        let a = ((row * size.0 + band.x as u32) * 4) as usize;
        let b = a + band.width as usize * 4;
        if k[a..b]
            .as_chunks::<4>()
            .0
            .iter()
            .any(|px| px[..3] != [0, 0, 0])
        {
            return None;
        }
    }
    Some(band)
}

/// A hash of what the CPU draws under the windows (compose_below): output, scale and every surface drawn there.
pub fn background_signature(state: &CompositorState) -> u64 {
    let mut h = std::collections::hash_map::DefaultHasher::new();
    // A secondary's pixels are selected and decoded independently of the
    // primary wallpaper surface. Observe cold-decode completion and choices
    // even when that shared surface's texture has not changed.
    state.view_output.hash(&mut h);
    if state.view_output.is_some() {
        crate::shell::wallpaper_generation().hash(&mut h);
        crate::shell::wallpaper_ready(state).hash(&mut h);
    }
    state.output.physical_size.hash(&mut h);
    state.output.buffer_scale().hash(&mut h);
    state.display_modes.reduced_transparency.hash(&mut h);
    let mut ids: Vec<_> = state
        .shell_surfaces
        .values()
        .filter(|s| s.visible && (!s.client_drawn || s.layer < crate::shell::ABOVE_WINDOWS))
        .filter(|s| state.surface_in_view(s))
        .map(|s| s.id)
        .collect();
    ids.sort_by_key(|i| i.0);
    for id in ids {
        let s = &state.shell_surfaces[&id];
        (
            id.0,
            s.layer,
            s.client_drawn,
            s.geometry.x,
            s.geometry.y,
            s.geometry.width,
            s.geometry.height,
        )
            .hash(&mut h);
        if let Some(t) = &s.texture {
            // D09: hash frame_seq (content version) instead of pixels.as_ptr() (allocator address).
            // The pointer changes on every buffer reallocation even when content is identical,
            // causing false bg_changed triggers that force unnecessary CPU recomposition of the
            // entire desktop layer at 4K (~33 MB blit + upload per false trigger).
            (t.frame_seq, t.pixels.len(), t.width, t.height).hash(&mut h);
        }
        if let Some(c) = &s.client_pixels {
            // D09: hash buffer_seq (content version) instead of pixels.as_ptr() (allocator address).
            // Same fix as above for client-drawn background surfaces (top bar, dock, launcher).
            (s.buffer_seq, s.client_dest, c.pixels.len(), c.width, c.height, c.scale).hash(&mut h);
        }
    }
    h.finish()
}

/// The shell surfaces the background layer is made of, in the signature's order: each one's id, a key that changes with
/// what it draws, and where (frame pixels, at scale `s`; a texture bigger than its geometry counts).
pub fn background_items(state: &CompositorState, s: u32) -> Vec<super::damage::Item> {
    let mut ids: Vec<_> = state
        .shell_surfaces
        .values()
        .filter(|s| s.visible && (!s.client_drawn || s.layer < crate::shell::ABOVE_WINDOWS))
        .filter(|s| state.surface_in_view(s))
        .map(|s| s.id)
        .collect();
    ids.sort_by_key(|i| i.0);
    let si = s.max(1) as i32;
    ids.into_iter()
        .map(|id| {
            let ss = &state.shell_surfaces[&id];
            let g = ss.geometry;
            let mut rect = Rect {
                x: g.x * si,
                y: g.y * si,
                width: g.width * s,
                height: g.height * s,
            };
            if let Some(t) = &ss.texture {
                let k = if g.width > 0 && t.width == g.width * s {
                    1
                } else {
                    s
                };
                rect = super::damage::bounding(
                    rect,
                    Rect {
                        width: t.width * k,
                        height: t.height * k,
                        ..rect
                    },
                );
            }
            let client_rect = ss.client_pixels.as_ref()
                .map(|c| super::layer_client_rect(ss, c, s)).unwrap_or(rect);
            if ss.client_pixels.is_some() {
                rect = super::damage::bounding(rect, client_rect);
            }
            // Background uploads must include the surface's ambient shadow on
            // addition/removal, not just the client box plus backdrop blur.
            // Partial buffer damage remains anchored to the original client box.
            let painted = if ss.client_drawn && !state.display_modes.reduced_transparency {
                crate::shell::layer_shadow_for(ss.kind, &ss.namespace, state.windows_dark)
                    .map(|layers| super::damage::grow(rect, crate::shell::shadow_reach(layers, s) as u32))
                    .unwrap_or(rect)
            } else {
                rect
            };
            let key = |seq: u64| {
                let mut h = std::collections::hash_map::DefaultHasher::new();
                (id.0, ss.layer, ss.client_drawn, ss.client_dest, g.x, g.y, g.width, g.height).hash(&mut h);
                if let Some(t) = &ss.texture {
                    (
                        t.pixels.as_ptr() as usize,
                        t.pixels.len(),
                        t.width,
                        t.height,
                        t.frame_seq,
                    )
                        .hash(&mut h);
                }
                if let Some(c) = &ss.client_pixels {
                    (seq, c.pixels.len(), c.width, c.height, c.scale).hash(&mut h);
                }
                h.finish()
            };
            super::damage::Item {
                id: id.0,
                key: key(ss.buffer_seq),
                prev_key: key(ss.buffer_prev),
                rect: painted,
                part: client_part(
                    ss.client_pixels.as_ref(),
                    ss.buffer_rows,
                    ss.buffer_cols,
                    client_rect,
                    s,
                ),
            }
        })
        .collect()
}

/// Where a commit that changed buffer rows `rows` (and, within them, columns `cols`) changed a buffer drawn at `at`
/// (frame pixels), at scale `s`; a pixel more on each side for the rounding of the scale.
pub fn client_part(
    cb: Option<&crate::state::ClientBufferPixels>,
    rows: Option<(u32, u32)>,
    cols: Option<(u32, u32)>,
    at: Rect,
    s: u32,
) -> Option<Rect> {
    let cb = cb?;
    let (r0, r1) = rows?;
    let b = cb.scale.max(1);
    let (c0, c1) = cols.unwrap_or((0, cb.width));
    if cb.width == 0 || cb.height == 0 { return None; }
    if at.width as u64 != cb.width as u64 * s as u64 / b as u64
        || at.height as u64 != cb.height as u64 * s as u64 / b as u64 {
        // A viewport rescales buffer damage too. Round outward so a thin
        // changed source row/column never disappears between destination pixels.
        let left = c0 as u64 * at.width as u64 / cb.width as u64;
        let right = (c1 as u64 * at.width as u64).div_ceil(cb.width as u64);
        let top = r0 as u64 * at.height as u64 / cb.height as u64;
        let bottom = (r1 as u64 * at.height as u64).div_ceil(cb.height as u64);
        let part = Rect { x: at.x + left as i32, y: at.y + top as i32,
            width: right.saturating_sub(left) as u32, height: bottom.saturating_sub(top) as u32 };
        return (part.width > 0 && part.height > 0).then(|| super::damage::grow(part, s.max(1)));
    }
    let part = Rect {
        x: at.x + (c0 * s / b) as i32,
        y: at.y + (r0 * s / b) as i32,
        width: ((c1 - c0.min(c1)) * s).div_ceil(b),
        height: ((r1 - r0.min(r1)) * s).div_ceil(b),
    };
    (part.width > 0 && part.height > 0).then(|| super::damage::grow(part, s.max(1)))
}

/// The window overview on the GPU path (thumbnails as window snapshots, the rest as small images): ON by default since its GPU tests
/// run on software GL (`the_gpu_overview_dims_the_desktop_and_draws_each_window_in_its_slot`); `SANKASI_GPU_OVERVIEW=0` puts it back on
/// the CPU frame (CHECK-RULES 16: the coordinator saw it on the test machine first).
pub fn overview_on_gpu() -> bool {
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ON.get_or_init(|| std::env::var("SANKASI_GPU_OVERVIEW").map_or(true, |v| v != "0"))
}

/// Whether the layered GPU frame can draw this state; otherwise the CPU composes the desktop (the window overview, a
/// locked session, a bar of the compositor's own). Windows in motion are drawn by the GPU (gpu/motion.rs).
pub fn layered_ok(state: &CompositorState) -> bool {
    // a locked session is drawn whole by the CPU (shell::lock_frame): the layers would show windows
    !crate::session::idle_lock::is_locked(state)
        && (state.overview.is_none() || overview_on_gpu())
        && !crate::shell::top_bars_up(state)
    // AC3: the AI pointer overlay is a GPU layer of its own (Scene::set_ai_overlay): it does not hand the frame to the CPU
}

/// Whether `piece` (the part of it on the screen, `screen` wide and high) lies wholly inside one of `covers`, the opaque
/// parts of windows above it: then whatever is drawn there is overdrawn, and drawing it costs a pass over the area for
/// nothing. A piece with nothing on the screen is hidden.
pub fn hidden_by(piece: Rect, screen: (u32, u32), covers: &[Rect]) -> bool {
    let x0 = piece.x.max(0);
    let y0 = piece.y.max(0);
    let x1 = (piece.x + piece.width as i32).min(screen.0 as i32);
    let y1 = (piece.y + piece.height as i32).min(screen.1 as i32);
    if x1 <= x0 || y1 <= y0 {
        return true;
    }
    covers.iter().any(|c| {
        c.x <= x0 && c.y <= y0 && c.x + c.width as i32 >= x1 && c.y + c.height as i32 >= y1
    })
}

/// The plain (uncut) bands of a window buffer at `rect` whose corners are cut to `radii` (top, bottom; frame pixels): the
/// rows between the corners and the rows without any, as `Scene::draw_rounded` draws them. The corners' squares are not
/// in them. A buffer without cut corners is one band.
pub fn rounded_bands(rect: Rect, radii: (u32, u32)) -> Vec<Rect> {
    let (rt, rb) = (radii.0.min(rect.width / 2), radii.1.min(rect.width / 2));
    if rt == 0 && rb == 0 || rect.height <= rt + rb {
        return vec![rect];
    }
    let (x, y, w, h) = (rect.x, rect.y, rect.width, rect.height);
    let part = |px: i32, py: i32, pw: u32, ph: u32| Rect {
        x: px,
        y: py,
        width: pw,
        height: ph,
    };
    vec![
        part(x + rt as i32, y, w - 2 * rt, rt),
        part(x, y + rt as i32, w, h - rt - rb),
        part(x + rb as i32, y + (h - rb) as i32, w - 2 * rb, rb),
    ]
}

/// `a` without `hole` (clipped to `a`): up to four rectangles, the bands above and below the hole and the parts left
/// and right of it; all of `a` when there is no hole or it misses `a`.
pub fn around(a: Rect, hole: Option<Rect>) -> Vec<Rect> {
    let Some(h) = hole else {
        return vec![a];
    };
    let (ax1, ay1) = (a.x + a.width as i32, a.y + a.height as i32);
    let x0 = h.x.clamp(a.x, ax1);
    let y0 = h.y.clamp(a.y, ay1);
    let x1 = (h.x + h.width as i32).clamp(a.x, ax1);
    let y1 = (h.y + h.height as i32).clamp(a.y, ay1);
    if x1 <= x0 || y1 <= y0 {
        return vec![a];
    }
    let r = |x: i32, y: i32, x2: i32, y2: i32| Rect {
        x,
        y,
        width: (x2 - x).max(0) as u32,
        height: (y2 - y).max(0) as u32,
    };
    [
        r(a.x, a.y, ax1, y0),
        r(a.x, y1, ax1, ay1),
        r(a.x, y0, x0, y1),
        r(x1, y0, ax1, y1),
    ]
    .into_iter()
    .filter(|p| p.width > 0 && p.height > 0)
    .collect()
}

/// `a` without every one of `holes`: the pieces to draw when several opaque windows lie over it. Capped at `MAX_PIECES`
/// (past that the rest of the holes are ignored: drawing more than needed is only slower, never wrong).
pub fn around_all(a: Rect, holes: &[Rect]) -> Vec<Rect> {
    const MAX_PIECES: usize = 48;
    let mut pieces = vec![a];
    for h in holes {
        if pieces.len() > MAX_PIECES {
            break;
        }
        pieces = pieces
            .into_iter()
            .flat_map(|p| around(p, Some(*h)))
            .collect();
    }
    pieces
}

/// Whether `item` (frame pixels) and `region` overlap.
pub fn reaches(item: Rect, region: Rect) -> bool {
    let (ix1, iy1) = (
        item.x as i64 + item.width as i64,
        item.y as i64 + item.height as i64,
    );
    let (rx1, ry1) = (
        region.x as i64 + region.width as i64,
        region.y as i64 + region.height as i64,
    );
    (item.x as i64) < rx1
        && (region.x as i64) < ix1
        && (item.y as i64) < ry1
        && (region.y as i64) < iy1
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::state::{
        CompositorState, OutputConfig, ShellBand, ShellKind, ShellSurfaceId, ShellSurfaceState,
        SurfaceTexture,
    };

    /// D09: background_signature must be stable across buffer reallocations with
    /// identical content. The old implementation hashed pixels.as_ptr() which
    /// changed on every realloc even when frame_seq/buffer_seq and content were
    /// unchanged, causing false bg_changed triggers and unnecessary CPU
    /// recomposition of the entire desktop layer at 4K.
    #[test]
    fn background_signature_stable_across_texture_realloc() {
        let output = OutputConfig {
            name: "test".to_string(),
            physical_size: (1920, 1080),
            scale: 1.0,
            refresh_hz: 60,
            transform: crate::output::Transform::Normal,
            ..Default::default()
        };
        let mut state = CompositorState::new(output);
        let id = ShellSurfaceId(1);
        let mut tex_a = SurfaceTexture::new(8, 8);
        tex_a.frame_seq = 42;
        tex_a.pixels.fill(0xAA);
        let mut tex_b = SurfaceTexture::new(8, 8);
        tex_b.frame_seq = 42; // same content version
        tex_b.pixels.fill(0xAA); // same content
        assert_ne!(
            tex_a.pixels.as_ptr(),
            tex_b.pixels.as_ptr(),
            "test requires distinct allocations"
        );

        state.shell_surfaces.insert(
            id,
            ShellSurfaceState {
                popover_anim_start: None,
                popover_anim_closing: false,
        blur_behind: None, // BL3562
                client_dest: None,
                id,
                kind: ShellKind::Wallpaper,
                geometry: crate::state::Rect {
                    x: 0,
                    y: 0,
                    width: 8,
                    height: 8,
                },
                layer: 0,
                exclusive_zone_px: 0,
                side: None,
                input_region: None,
                texture: Some(tex_a),
                visible: true,
                texture_dirty: false,
                client_drawn: false,
                client_pixels: None,
                buffer_seq: 0,
                buffer_rows: None,
                buffer_prev: 0,
                buffer_cols: None,
                band: ShellBand::System,
                event_shield: false,
                modal_backdrop: false,
                pass_through: false,
                namespace: String::from("test"),
                output_id: None,
            },
        );

        let sig1 = background_signature(&state);

        // Replace texture with identical content but new allocation (simulates realloc)
        state.shell_surfaces.get_mut(&id).unwrap().texture = Some(tex_b);

        let sig2 = background_signature(&state);
        assert_eq!(
            sig1, sig2,
            "signature must be stable when texture content is identical despite pointer change"
        );

        // Changing frame_seq (actual content update) must change the signature
        state
            .shell_surfaces
            .get_mut(&id)
            .unwrap()
            .texture
            .as_mut()
            .unwrap()
            .frame_seq = 43;
        let sig3 = background_signature(&state);
        assert_ne!(
            sig2, sig3,
            "signature must change when frame_seq changes (real content update)"
        );
    }

    #[test]
    fn bl1222_background_damage_keeps_shadow_support_and_partial_buffer_origin() {
        use crate::state::ClientBufferPixels;
        for scale in [1u32, 2] {
            let mut state = CompositorState::new(OutputConfig {
                physical_size: (800, 600), scale: scale as f64, ..Default::default()
            });
            let id = ShellSurfaceId(1222);
            crate::layer_shell::register_layer_surface(&mut state, id, ShellKind::Launcher,
                Rect { x: 100, y: 70, width: 180, height: 120 }, 2, 0, None, "sankasi-calendar".into());
            crate::layer_shell::set_layer_buffer(&mut state, id, ClientBufferPixels {
                width: 180, height: 120, scale: 1, pixels: [40u8, 40, 40, 180].repeat(180 * 120)
            });
            let surface = state.shell_surfaces.get_mut(&id).unwrap();
            surface.buffer_rows = Some((10, 20));
            surface.buffer_cols = Some((20, 40));
            let items = background_items(&state, scale);
            let item = items.iter().find(|item| item.id == id.0).unwrap();
            let (x, y, width, height) = crate::windows::motion::shadow_extent(180 * scale, 120 * scale,
                crate::windows::motion::ShadowStyle { layers: crate::shell::elevation_layers_for(2, true), radius: 10.0 }, scale);
            let shadow = Rect { x: 100 * scale as i32 + x, y: 70 * scale as i32 + y, width, height };
            assert!(super::super::damage::contains(&item.rect, &shadow), "the full CPU shadow mask must be uploaded");
            assert_eq!(item.part, Some(Rect {
                x: 119 * scale as i32, y: 79 * scale as i32, width: 22 * scale, height: 12 * scale
            }), "partial client rows/columns must not move with the expanded shadow bounds");
        }
    }

}
