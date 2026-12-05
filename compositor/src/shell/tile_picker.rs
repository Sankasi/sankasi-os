//! The tile picker (window audit item 2): the box the title bar's Tile control opens, a small picture of the screen for every zone
//! Pane offers (halves, quarters, thirds). The layout and the zones are Pane's (`sankasi_pane::chrome::picker`); this only draws it and
//! says where it is, so a click can reach it (input/mod.rs).

use super::{fill_rect_blend, glass};
use crate::state::{CompositorState, WindowId};

/// The picker for the window that opened it, in logical pixels, kept inside the usable area.
pub fn layout(state: &CompositorState, id: WindowId) -> Option<sankasi_pane::chrome::Picker> {
    let ws = state.windows.get(&id)?;
    // hung from the maximise button when its hover opened it, from the Tile control when that was clicked
    let a = if state.tile_picker_hover { crate::ssd::button_rects(ws)[1] } else { crate::ssd::tile_button_rect(ws) };
    if a.width == 0 {
        return None;
    }
    let (ux, uy, uw, uh) = crate::windows::usable_area(state);
    let r = |x, y, width, height| sankasi_pane::Rect {
        x,
        y,
        width,
        height,
    };
    Some(sankasi_pane::chrome::picker(
        r(a.x, a.y, a.width, a.height),
        r(ux, uy, uw, uh),
    ))
}

fn hex(s: &str, fallback: [u8; 3]) -> [u8; 3] {
    let h = s.trim_start_matches('#');
    if h.len() < 6 {
        return fallback;
    }
    let p = |i: usize| u8::from_str_radix(&h[i..i + 2], 16).ok();
    match (p(0), p(2), p(4)) {
        (Some(r), Some(g), Some(b)) => [r, g, b],
        _ => fallback,
    }
}

/// How far the picker has opened (0..1, eased out) over `tile.picker.open`; 1 at rest and under Reduce motion.
pub fn open_progress(state: &CompositorState) -> f32 {
    match state.tile_picker_at {
        Some(at) => crate::windows::motion::event_progress("tile.picker.open", at, crate::windows::motion::reduced(state)),
        None => 1.0,
    }
}

/// Where the panel is in a `w` x `h` frame at `scale` (physical px), as it is drawn now (risen by its fade-in).
pub fn panel_rect(state: &CompositorState, scale: u32) -> Option<crate::state::Rect> {
    let id = state.tile_picker?;
    let pk = layout(state, id)?;
    let s = scale.max(1) as i32;
    let lift = ((1.0 - open_progress(state)) * 4.0 * s as f32).round() as i32;
    Some(crate::state::Rect { x: pk.rect.x * s, y: pk.rect.y * s + lift, width: pk.rect.width * s as u32, height: pk.rect.height * s as u32 })
}

/// The panel alone (no shadow, no frosting: the GPU frame adds both) as a premultiplied RGBA image and where it goes in the frame.
pub fn panel_image(state: &CompositorState, scale: u32) -> Option<(crate::state::Rect, Vec<u8>, u32, u32)> {
    let r = panel_rect(state, scale)?;
    let mut px = vec![0u8; (r.width * r.height * 4) as usize];
    draw_at(&mut px, r.width, r.height, state, scale, (r.x, r.y), false);
    Some((r, px, r.width, r.height))
}

/// The picker: a rounded glass panel with its layered shadow, a miniature screen for every zone with the zone lit in it, the zone
/// under the pointer in the accent, and its name below. It fades in and rises 4 px over `tile.picker.open`.
pub fn draw(pixels: &mut [u8], w: u32, h: u32, state: &CompositorState, scale: u32) {
    draw_at(pixels, w, h, state, scale, (0, 0), true);
}

/// [`draw`] into `pixels`, a `w` x `h` part of the frame whose top-left corner is at `origin` (physical px); `backdrop`: shadow and
/// frost what is already in `pixels` (a frame) or not (a transparent image).
fn draw_at(pixels: &mut [u8], w: u32, h: u32, state: &CompositorState, scale: u32, origin: (i32, i32), backdrop: bool) {
    use super::switcher::{fill_rr, frost_rr, shadow_rr_for, stroke_rr};
    let Some(id) = state.tile_picker else { return };
    let Some(pk) = layout(state, id) else { return };
    let s = scale.max(1) as i32;
    let sf = s as f32;
    let c = &state.active_theme.colours;
    let (surface, accent, outline, on) = (
        hex(&c.surface, [24, 26, 32]),
        hex(&c.accent, [0, 102, 204]),
        hex(&c.outline, [90, 90, 100]),
        hex(&c.on_surface, [235, 235, 240]),
    );
    let p = open_progress(state);
    let lift = ((1.0 - p) * 4.0 * sf).round() as i32;
    let al = |v: f32| (v * p).round().clamp(0.0, 255.0) as u8;
    let sc = |r: sankasi_pane::Rect| crate::state::Rect {
        x: r.x * s - origin.0,
        y: r.y * s + lift - origin.1,
        width: r.width * s as u32,
        height: r.height * s as u32,
    };
    let panel = sc(pk.rect);
    let reduced = state.display_modes.reduced_transparency;
    if !reduced && backdrop {
        let tint = super::SsdLook::for_state(state).shadow_tint;
        // the shadow fades in with the panel
        if p >= 0.999 {
            shadow_rr_for(pixels, w, h, panel, 14.0 * sf, tint, state.windows_dark, sf);
        }
        frost_rr(pixels, w, h, panel, 14.0 * sf, state.active_theme.colours.glass_blur_radius.max(1) * s as u32, p);
    }
    fill_rr(pixels, w, h, panel, 14.0 * sf, surface, al(if reduced { 255.0 } else { 205.0 }));
    stroke_rr(pixels, w, h, panel, 14.0 * sf, sf, outline, al(200.0));
    let hover = crate::windows::picker_hover(state);
    for (i, cell) in pk.cells.iter().enumerate() {
        let cr = sc(cell.cell);
        // the zone under the pointer is lit: its cell takes the accent tint and its picture is solid
        let lit = hover == Some(i);
        if lit {
            fill_rr(pixels, w, h, cr, 8.0 * sf, accent, al(70.0));
            stroke_rr(pixels, w, h, cr, 8.0 * sf, 1.5 * sf, accent, al(255.0));
        } else {
            fill_rr(pixels, w, h, cr, 8.0 * sf, on, al(16.0));
        }
        // the miniature screen, and the zone in it
        let screen = crate::state::Rect { x: cr.x + 4 * s, y: cr.y + 4 * s, width: cr.width.saturating_sub(8 * s as u32), height: cr.height.saturating_sub(8 * s as u32) };
        fill_rr(pixels, w, h, screen, 3.0 * sf, on, al(22.0));
        let mr = sc(cell.mini);
        fill_rr(pixels, w, h, mr, 3.0 * sf, accent, al(if lit { 255.0 } else { 170.0 }));
    }
    // the name of the zone under the pointer, in the line under the cells
    if let Some(i) = hover {
        let (lx, ly, _, lh) = {
            let r = sc(pk.label);
            (r.x, r.y, r.width, r.height)
        };
        let px = (state.active_theme.typography.body_size.clamp(8.0, 32.0) as f32) * sf;
        let zone = sankasi_pane::TileZone::ALL[i];
        let name = format!("{}: {}", zone.group(), zone.label());
        super::draw_aa_text(
            pixels,
            w,
            h,
            lx.max(0) as u32,
            (ly + (lh as i32 - px as i32) / 2).max(0) as u32,
            &name,
            [on[0], on[1], on[2], al(255.0)],
            &super::inter_font(),
            px,
        );
    }
}

/// Physical split-divider rectangles and straight-alpha colour shared by both renderers.
/// Keep the existing strong, one-logical-pixel seam; the input hit target is wider.
pub(crate) fn divider_lines(state: &CompositorState, scale: u32) -> Vec<(u64, crate::state::Rect, [u8; 4])> {
    let s = scale.max(1);
    // BL3160: a split view is inset by the 8 px margin like every tiled zone, so its shared edge is too
    let usable = crate::windows::split_usable_rect(state);
    // BL2235: the shared edge is the 1 px `divider` token (the inactive-window outline), opaque
    let look = super::SsdLook::for_state(state);
    let mut divider = look.border_inactive;
    // BL4415 (design, 5 Dec, docs/design/window-acrylic/spec.md "Tiled title bars"): with the window acrylic the dark opaque fallback
    // ([51,54,62], Reduce transparency or Increase contrast) would swallow the dark divider [48,54,64]: there it is [63,66,74]
    if crate::window_acrylic::enabled() && look.dark && crate::window_acrylic::solid_fallback(&state.display_modes) {
        divider = crate::window_acrylic::TILED_DIVIDER_DARK_SOLID;
    }
    let colour = [divider[0], divider[1], divider[2], 255];
    state.pane.splits().pairs().iter().filter_map(|sp| {
        let visible = [sp.left, sp.right].into_iter().all(|id| {
            let id = WindowId(id);
            crate::windows::is_window_visible(state, id)
                && state.windows.get(&id).is_some_and(|w| !w.minimized && !w.fullscreen)
        });
        if !visible { return None; }
        let d = sp.divider(usable);
        Some((sp.left, crate::state::Rect {
            x: d.x * s as i32, y: d.y * s as i32,
            width: s, height: d.height * s,
        }, colour))
    }).collect()
}

/// The shared edge between tiled windows: no gap or grip handle (BL991/BL1254).
pub fn draw_dividers(pixels: &mut [u8], w: u32, h: u32, state: &CompositorState, scale: u32) {
    for (_, r, colour) in divider_lines(state, scale) {
        fill_rect_blend(pixels, w, h, r.x, r.y, r.width, r.height, colour);
    }
}
