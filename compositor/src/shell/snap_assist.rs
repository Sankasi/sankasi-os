//! Snap Assist: after a window is tiled from the snap layouts, the zones it left free are offered to the other windows. The first free
//! zone is lit and holds a card for every other window (its picture, its title); a click on a card tiles that window there, and the
//! next free zone is offered in turn until none is left or Escape / a click outside ends it. Pane's zones are the slots (halves,
//! quarters, thirds), so what is offered always fits what was chosen.

use super::switcher::{blit_icon, blit_scaled, card_icon, fill_rr, stroke_rr};
use super::{draw_aa_text, inter_font};
use crate::state::{CompositorState, Rect, SnapAssist, WindowId};
use sankasi_pane::TileZone;

const PAD: i32 = 20;
const GAP: u32 = 16;
const TITLE_H: i32 = 36;
const LABEL_H: u32 = 26;

/// The zones left free by a window tiled in `zone`, in the order they are offered.
pub fn remaining(zone: TileZone) -> Vec<TileZone> {
    use TileZone::*;
    match zone {
        LeftHalf => vec![RightHalf],
        RightHalf => vec![LeftHalf],
        LeftTwoThirds => vec![RightThird],
        RightThird => vec![LeftTwoThirds],
        LeftThird => vec![RightTwoThirds],
        RightTwoThirds => vec![LeftThird],
        MiddleThird => vec![LeftThird, RightThird],
        TopLeft => vec![TopRight, BottomLeft, BottomRight],
        TopRight => vec![TopLeft, BottomLeft, BottomRight],
        BottomLeft => vec![BottomRight, TopLeft, TopRight],
        BottomRight => vec![BottomLeft, TopLeft, TopRight],
    }
}

/// The windows that can fill a slot: on the workspace shown, not minimised, not the one just tiled, and not already tiled in a zone.
pub fn candidates(state: &CompositorState, tiled: &[WindowId]) -> Vec<WindowId> {
    let active = state.pane.active_workspace();
    crate::windows::switcher_order(state)
        .into_iter()
        .filter(|id| {
            !tiled.contains(id)
                && state.windows.get(id).is_some_and(|ws| {
                    !ws.minimized && !ws.fullscreen && ws.chrome && crate::windows::window_workspace(state, *id) == active
                })
                && crate::windows::tiled_zone(state, *id).is_none()
        })
        .collect()
}

/// Offer the free zones around `zone`, where `id` just was tiled. Nothing opens when no window could fill one.
pub fn start(state: &mut CompositorState, id: WindowId, zone: TileZone) {
    let mut zones = remaining(zone);
    zones.retain(|z| !state.windows.keys().any(|w| crate::windows::tiled_zone(state, *w) == Some(*z)));
    let mut tiled = vec![id];
    tiled.extend(state.windows.keys().copied().filter(|w| crate::windows::tiled_zone(state, *w).is_some()));
    if zones.is_empty() || candidates(state, &tiled).is_empty() {
        state.snap_assist = None;
        return;
    }
    state.snap_assist = Some(SnapAssist { zones, tiled, hover: None, at: std::time::Instant::now() });
    state.wayland_dirty = true;
}

pub fn close(state: &mut CompositorState) {
    if state.snap_assist.take().is_some() {
        state.wayland_dirty = true;
    }
}

/// The zone being offered, in logical px (the frame of the zone: its title bar included).
pub fn zone_rect(state: &CompositorState) -> Option<Rect> {
    let sa = state.snap_assist.as_ref()?;
    let z = *sa.zones.first()?;
    let a = crate::windows::snap_tile_area(state, false);
    let r = sankasi_pane::tile_rect(z, sankasi_pane::Rect { x: a.x, y: a.y, width: a.width, height: a.height });
    Some(Rect { x: r.x, y: r.y, width: r.width, height: r.height })
}

/// Each candidate's card (logical px) in the zone: a grid below the heading, thumbnails in the windows' own aspect.
pub fn cards(state: &CompositorState) -> Vec<(WindowId, Rect)> {
    let (Some(sa), Some(z)) = (state.snap_assist.as_ref(), zone_rect(state)) else { return Vec::new() };
    let ids = candidates(state, &sa.tiled);
    let sizes: Vec<(u32, u32)> = ids
        .iter()
        .filter_map(|id| state.windows.get(id))
        .map(|w| {
            let f = crate::windows::motion::frame_of(w);
            (f.width, f.height)
        })
        .collect();
    let area = Rect {
        x: z.x + PAD,
        y: z.y + PAD + TITLE_H,
        width: z.width.saturating_sub(2 * PAD as u32),
        height: z.height.saturating_sub(2 * PAD as u32 + TITLE_H as u32),
    };
    super::overview::grid(&sizes, area, GAP, LABEL_H, 0.6).into_iter().zip(ids).map(|(r, id)| (id, r)).collect()
}

fn hit(state: &CompositorState, x: f64, y: f64) -> Option<WindowId> {
    cards(state).into_iter().find_map(|(id, r)| {
        (x >= (r.x - 4) as f64 && y >= (r.y - 4) as f64 && x < (r.x + r.width as i32 + 4) as f64 && y < (r.y + (r.height + LABEL_H) as i32 + 4) as f64).then_some(id)
    })
}

pub fn pointer_moved(state: &mut CompositorState, x: f64, y: f64) {
    let h = hit(state, x, y);
    if let Some(sa) = state.snap_assist.as_mut() {
        if sa.hover != h {
            sa.hover = h;
            state.wayland_dirty = true;
        }
    }
}

/// A press while Snap Assist is up: a card tiles its window into the zone and offers the next free one; a press anywhere else ends
/// the offer (the press is taken either way).
pub fn pointer_button(state: &mut CompositorState, pressed: bool, x: f64, y: f64) {
    if !pressed || state.snap_assist.is_none() {
        return;
    }
    let Some(id) = hit(state, x, y) else {
        close(state);
        return;
    };
    let Some(sa) = state.snap_assist.as_mut() else { return };
    let zone = sa.zones.remove(0);
    sa.tiled.push(id);
    sa.hover = None;
    sa.at = std::time::Instant::now();
    state.pending_snap.push((id, crate::state::SnapRequest::Zone(zone)));
    // the next free zone, if some window is left to fill it
    let tiled = state.snap_assist.as_ref().map(|s| s.tiled.clone()).unwrap_or_default();
    let more = state.snap_assist.as_ref().is_some_and(|s| !s.zones.is_empty()) && !candidates(state, &tiled).is_empty();
    if !more {
        state.snap_assist = None;
    }
    state.wayland_dirty = true;
}

/// How far the offer has come in (0..1) over `snap_assist.enter`.
pub fn progress(state: &CompositorState) -> f32 {
    match state.snap_assist.as_ref() {
        Some(sa) => crate::windows::motion::event_progress("snap_assist.enter", sa.at, crate::windows::motion::reduced(state)),
        None => 1.0,
    }
}

pub fn animating(state: &CompositorState) -> bool {
    state.snap_assist.is_some() && progress(state) < 1.0
}

/// The slot's rect in physical px at `scale`, the offered zone inset by 8 logical px.
pub fn slot_rect(state: &CompositorState, scale: u32) -> Option<Rect> {
    let z = zone_rect(state)?;
    let s = scale.max(1);
    Some(Rect { x: (z.x + 8) * s as i32, y: (z.y + 8) * s as i32, width: z.width.saturating_sub(16) * s, height: z.height.saturating_sub(16) * s })
}

/// The slot with its cards as a premultiplied RGBA image of its own (no frosting: the GPU frame adds it) and where it goes.
pub fn slot_image(state: &CompositorState, scale: u32) -> Option<(Rect, Vec<u8>, u32, u32)> {
    let r = slot_rect(state, scale)?;
    let mut px = vec![0u8; (r.width * r.height * 4) as usize];
    draw_at(&mut px, r.width, r.height, state, scale, (r.x, r.y), false);
    Some((r, px, r.width, r.height))
}

/// Draw the offer: the zone as a rounded accent-tinted slot, its heading, and a card for each window that can fill it.
pub fn draw(pixels: &mut [u8], w: u32, h: u32, state: &CompositorState, scale: u32) {
    draw_at(pixels, w, h, state, scale, (0, 0), true);
}

fn draw_at(pixels: &mut [u8], w: u32, h: u32, state: &CompositorState, scale: u32, origin: (i32, i32), backdrop: bool) {
    let Some(sa) = state.snap_assist.as_ref() else { return };
    let Some(z) = zone_rect(state) else { return };
    let s = scale.max(1);
    let sf = s as f32;
    let c = &state.active_theme.colours;
    let hexc = |t: &str, f: [u8; 3]| super::switcher::hex(t, f);
    let (surface, on, accent, outline) = (hexc(&c.surface, [24, 26, 32]), hexc(&c.on_surface, [235, 235, 240]), hexc(&c.accent, [0, 102, 204]), hexc(&c.outline, [90, 90, 100]));
    let p = progress(state);
    let al = |v: f32| (v * p).round().clamp(0.0, 255.0) as u8;
    let sc = |r: Rect| Rect { x: r.x * s as i32 - origin.0, y: r.y * s as i32 - origin.1, width: r.width * s, height: r.height * s };
    let slot = sc(Rect { x: z.x + 8, y: z.y + 8, width: z.width.saturating_sub(16), height: z.height.saturating_sub(16) });
    // BL9956 (owner/no-glass-menus-and-bodies): the offered slot is a solid central material card — no frost of the desktop
    // under it — with the material's 1 px 8 % hairline; the accent wash and the accent rim stay.
    {
        let mat = sankasi_ui::material::material(super::glass::panel_material("snap-assist"), state.active_theme.variant == "dark");
        fill_rr(pixels, w, h, slot, 14.0 * sf, mat.body, al(255.0));
        if let Some(hair) = mat.hairline {
            stroke_rr(pixels, w, h, slot, 13.5 * sf, sf, hair, al(mat.hairline_alpha));
        }
    }
    fill_rr(pixels, w, h, slot, 14.0 * sf, accent, al(34.0));
    stroke_rr(pixels, w, h, slot, 14.0 * sf, 2.0 * sf, accent, al(220.0));
    let font = inter_font();
    let body = state.active_theme.typography.body_size.clamp(8.0, 32.0) as f32 * sf;
    let zone = sa.zones[0];
    let heading = format!("Choose a window for the {}", zone.label());
    draw_aa_text(pixels, w, h, (slot.x + 20 * s as i32).max(0) as u32, (slot.y + 14 * s as i32).max(0) as u32, &heading, [on[0], on[1], on[2], al(240.0)], &font, body * 1.15);
    let dark = state.active_theme.variant == "dark";
    let look = super::ssd_paint::base_look(dark, state.display_modes.increased_contrast, None);
    for (id, r) in cards(state) {
        let Some(ws) = state.windows.get(&id) else { continue };
        let pr = sc(r);
        let lit = sa.hover == Some(id);
        fill_rr(pixels, w, h, pr, 8.0 * sf, surface, al(255.0));
        // the title bar's band, then the content
        // BL4273: unified windows have their title row inside the surface; no phantom strip.
        let tb = crate::ssd::preview_title_strip(ws, false) as f32;
        let f = crate::windows::motion::frame_of(ws);
        let tbh = (tb * s as f32 * r.height as f32 / f.height.max(1) as f32).round() as i32;
        let content = Rect { x: pr.x, y: pr.y + tbh, width: pr.width, height: pr.height.saturating_sub(tbh as u32) };
        match crate::state::window_pixels(ws).filter(|cp| cp.width > 0 && cp.height > 0 && !cp.pixels.is_empty()) {
            Some(cp) => blit_scaled(pixels, w, h, &cp, content, 6.0 * sf, p),
            None => {
                let ip = (32 * s).min(content.height / 2).min(content.width / 2).max(1);
                if let Some(icon) = card_icon(ws, &look, ip) {
                    blit_icon(pixels, w, h, &icon, content.x + (content.width as i32 - icon.width() as i32) / 2, content.y + (content.height as i32 - icon.height() as i32) / 2, p * 0.9);
                }
            }
        }
        if lit {
            let ring = Rect { x: pr.x - 3 * s as i32, y: pr.y - 3 * s as i32, width: pr.width + 6 * s, height: pr.height + 6 * s };
            stroke_rr(pixels, w, h, ring, 11.0 * sf, 2.0 * sf, accent, al(255.0));
        } else {
            stroke_rr(pixels, w, h, pr, 8.0 * sf, sf, outline, al(180.0));
        }
        let first = crate::shell::title_lines(&ws.title).0;
        let t0 = if first.is_empty() { ws.app_id.as_str() } else { first };
        let title = super::switcher::fit(if t0.is_empty() { "Window" } else { t0 }, pr.width as f32, body);
        draw_aa_text(pixels, w, h, pr.x.max(0) as u32, (pr.y + pr.height as i32 + 6 * s as i32).max(0) as u32, &title, [on[0], on[1], on[2], al(235.0)], &font, body);
    }
}

/// BL4273: unified windows must not reserve a phantom TITLEBAR_HEIGHT strip
/// in snap-assist slot previews — their title row is inside the surface geometry.
#[cfg(test)]
mod bl4273_tests {
    use crate::state::{CompositorState, OutputConfig, Rect, WindowId};
    use crate::windows::add_window;

    fn state_with_unified_window() -> CompositorState {
        let mut s = CompositorState::new(OutputConfig {
            name: "BL4273".into(),
            physical_size: (900, 508),
            scale: 1.0,
            refresh_hz: 60,
            transform: crate::output::Transform::Normal,
            ..Default::default()
        });
        add_window(
            &mut s,
            WindowId(1),
            "Unified".into(),
            Rect { x: 50, y: 50, width: 400, height: 300 },
            "com.test.unified".into(),
        );
        // Mark as unified: title row is inside the surface geometry.
        s.windows.get_mut(&WindowId(1)).unwrap().unified_title = Some(28);
        s.windows.get_mut(&WindowId(1)).unwrap().chrome = true;
        s.focused_window = Some(WindowId(1));
        s
    }

    /// BL4273 (BL4291): the strip snap assist reserves above a slot's picture comes from `ssd::preview_title_strip` (not the guard copied into the test).
    #[test]
    fn bl4273_unified_window_has_zero_titlebar_in_snap_assist() {
        let state = state_with_unified_window();
        assert_eq!(crate::ssd::preview_title_strip(&state.windows[&WindowId(1)], false), 0);
    }

    #[test]
    fn bl4273_non_unified_chrome_window_keeps_titlebar_in_snap_assist() {
        let mut state = state_with_unified_window();
        state.windows.get_mut(&WindowId(1)).unwrap().unified_title = None;
        assert_eq!(crate::ssd::preview_title_strip(&state.windows[&WindowId(1)], false), crate::ssd::TITLEBAR_HEIGHT);
    }
}
