//! SC5: crisp fractional scaling. A client that draws at the output's exact scale (wp_fractional_scale_v1: a buffer of
//! round(logical x 1.25) pixels at buffer scale 1, its logical size said with wp_viewport.set_destination) is shown 1:1.
//! The compositor composes a fractional output at the next whole scale and scales the frame down once; that resamples
//! the client's own pixels (soft text). So after that scale-down the client's buffer is pasted back as it is, where
//! nothing else is drawn over it: a window with no rounded corners (maximised or chromeless), opaque, not overlapped
//! by another window, its popups, a layer surface or an overlay, and no motion on the screen. The shadow of a layer
//! surface above it (the top bar's) is put back over the pasted pixels.

use super::*;
use crate::state::{ShellSurfaceId, WindowId};
use std::cell::RefCell;
use std::collections::HashMap;

thread_local! {
    /// The layer surfaces `compose_fractional_frame` composes natively after the scale-down: the whole-scale pass leaves them out.
    static NATIVE_LAYERS: RefCell<Vec<ShellSurfaceId>> = const { RefCell::new(Vec::new()) };
    /// Shadow layers scaled to physical pixels, by (kind of layer, scale bits): leaked once, a handful per run.
    static SCALED: RefCell<HashMap<(usize, u64), ShellLayersStatic>> = RefCell::new(HashMap::new());
}
type ShellLayersStatic = &'static [(f64, f64, f64)];

/// Whether the whole-scale pass leaves layer surface `id` out (it is composed natively on the fractional frame).
pub fn is_native_layer(id: ShellSurfaceId) -> bool {
    NATIVE_LAYERS.with(|n| n.borrow().contains(&id))
}

/// `layers` (y offset, blur, alpha in logical px) with the sizes multiplied by `k`.
pub fn scaled_layers(layers: ShadowLayers, k: f64) -> ShadowLayers {
    SCALED.with(|c| {
        *c.borrow_mut().entry((layers.as_ptr() as usize, k.to_bits())).or_insert_with(|| {
            let v: Vec<(f64, f64, f64)> = layers.iter().map(|l| (l.0 * k, l.1 * k, l.2)).collect();
            Box::leak(v.into_boxed_slice())
        })
    })
}

fn round_px(logical: u32, scale: f64) -> u32 {
    (logical as f64 * scale).round() as u32
}

fn intersects(a: (i32, i32, i32, i32), b: (i32, i32, i32, i32)) -> bool {
    a.0 < b.0 + b.2 && b.0 < a.0 + a.2 && a.1 < b.1 + b.3 && b.1 < a.1 + a.3
}

/// Whether anything is on the screen that is drawn over the windows by the compositor itself, or moving.
fn compositor_overlays_up(state: &CompositorState) -> bool {
    crate::session::idle_lock::is_locked(state)
        || state.switcher.is_some()
        || state.overview.is_some()
        || top_bars_up(state)
        || !state.motion.active.is_empty()
        || !state.motion.ghosts.is_empty()
        || !state.retained.entering.is_empty()
        || !state.retained.exiting.is_empty()
        || state.identify_active()
        || state.workspace_osd.and_then(|o| o.text()).is_some()
        || state.volume_osd.is_some()
        || state.brightness_osd.is_some()
        || state.hud_osd.is_some()
        || state.remote_session.is_some()
        || state.windows.values().any(|w| w.snap_preview.is_some())
        || state.session_lock_state != crate::state::SessionLockState::Unlocked
}

/// The windows whose client buffer is shown 1:1 on this fractional output (bottom to top).
pub fn exact_windows(state: &CompositorState) -> Vec<WindowId> {
    let f = state.output.scale;
    if !state.output.is_fractional_scale() || compositor_overlays_up(state) {
        return Vec::new();
    }
    let (occluded, _) = crate::occlusion::compute_occluded_with_opaque(state);
    let visible: Vec<WindowId> = crate::windows::visible_stacking_order(state)
        .into_iter()
        .filter(|id| !occluded.contains(id))
        .filter(|id| state.windows.get(id).is_some_and(|w| !w.minimized))
        .collect();
    // everything drawn over a window's client area: layer surfaces above the windows, popups
    let above_layers: Vec<(i32, i32, i32, i32)> = state
        .shell_surfaces
        .values()
        .filter(|s| s.visible && s.client_drawn && s.layer >= ABOVE_WINDOWS && state.surface_in_view(s))
        .map(|s| (s.geometry.x, s.geometry.y, s.geometry.width as i32, s.geometry.height as i32))
        .collect();
    let popups: Vec<(i32, i32, i32, i32)> = visible
        .iter()
        .filter_map(|id| state.windows.get(id))
        .flat_map(|w| {
            w.popups.iter().map(move |p| (w.geometry.x + p.position.0, w.geometry.y + p.position.1, p.geometry.width as i32, p.geometry.height as i32))
        })
        .collect();
    let mut out = Vec::new();
    for (i, id) in visible.iter().enumerate() {
        let Some(ws) = state.windows.get(id) else { continue };
        let Some(cb) = ws.client_pixels.as_ref() else { continue };
        let g = ws.geometry;
        let content = (g.x, g.y, g.width as i32, g.height as i32);
        if crate::window_opacity::for_window(state, *id) < 1.0
            || cb.pixels.is_empty()
            || cb.scale != 1
            || ws.client_dest != Some((g.width, g.height))
            || (cb.width, cb.height) != (round_px(g.width, f), round_px(g.height, f))
            || crate::ssd::client_radii(ws) != (0, 0)
            || crate::or10::should_exclude_from_capture(ws.protection, false)
            || glass::has_translucency(&cb.pixels)
        {
            continue;
        }
        // a window above it (its frame and the soft shadow around it), a popup, a layer surface
        let overlapped = visible[i + 1..].iter().filter_map(|o| state.windows.get(o)).any(|o| {
            let e = crate::ssd::edge_rect(o);
            intersects(content, (e.x - 56, e.y - 56, e.width as i32 + 112, e.height as i32 + 112))
        }) || popups.iter().any(|p| intersects(content, *p))
            || above_layers.iter().any(|l| intersects(content, *l));
        if !overlapped {
            out.push(*id);
        }
    }
    out
}

/// The layer surfaces above the windows whose buffer is exact (round(logical x scale) pixels at buffer scale 1 with the
/// viewport destination as its logical size): composed natively on the fractional frame, bottom to top.
pub fn exact_layer_surfaces(state: &CompositorState) -> Vec<ShellSurfaceId> {
    let f = state.output.scale;
    if !state.output.is_fractional_scale() || compositor_overlays_up(state) {
        return Vec::new();
    }
    let mut v: Vec<&ShellSurfaceState> = state
        .shell_surfaces
        .values()
        .filter(|s| s.visible && s.client_drawn && s.layer >= ABOVE_WINDOWS && state.surface_in_view(s))
        .filter(|s| {
            let g = s.geometry;
            s.client_pixels.as_ref().is_some_and(|cb| {
                !cb.pixels.is_empty()
                    && cb.scale == 1
                    && s.client_dest == Some((g.width, g.height))
                    && (cb.width, cb.height) == (round_px(g.width, f), round_px(g.height, f))
            })
        })
        .collect();
    v.sort_by_key(|s| (s.layer, s.id.0));
    v.into_iter().map(|s| s.id).collect()
}

/// Compose the native layer surfaces over `frame` (physical): the same drawing as the whole-scale pass (backdrop blur of the
/// frame under it, saturation / lift / adaptation, the layered shadow, then the client's pixels) but in physical pixels
/// at the exact scale, so a translucent bar's text and edges are the client's own pixels.
pub fn paste_native_layers(state: &CompositorState, frame: &mut [u8], pw: u32, ph: u32, ids: &[ShellSurfaceId]) {
    let f = state.output.scale;
    let glass_on = !state.display_modes.reduced_transparency;
    let look = SsdLook::for_state(state);
    for id in ids {
        let Some(ss) = state.shell_surfaces.get(id) else { continue };
        let Some(cb) = ss.client_pixels.as_ref() else { continue };
        let mut sp = ss.clone();
        sp.geometry = Rect {
            x: (ss.geometry.x as f64 * f).round() as i32,
            y: (ss.geometry.y as f64 * f).round() as i32,
            width: cb.width,
            height: cb.height,
        };
        blit_layer_client(
            state,
            frame,
            pw,
            ph,
            &sp,
            cb,
            1,
            glass_on,
            // BL1121: resolve per-output glass blur radius from desktop.json overrides.
            state.glass_blur_radius_for_primary_output(),
            look.shadow_tint,
            look.dark,
            f as f32,
        );
    }
}

/// Paste the exact windows' buffers into `frame` (physical, `pw` x `ph`, RGBA) and put the shadows of the layer
/// surfaces above them back. Returns how many windows were pasted.
pub fn paste_exact(state: &CompositorState, frame: &mut [u8], pw: u32, ph: u32) -> usize {
    let exact = exact_windows(state);
    if exact.is_empty() {
        return 0;
    }
    let f = state.output.scale;
    let s = state.output.buffer_scale().max(1);
    let look = SsdLook::for_state(state);
    let tint = look.shadow_tint;
    for id in &exact {
        let ws = &state.windows[id];
        let Some(cb) = ws.client_pixels.as_ref() else { continue };
        let (ox, oy) = ((ws.geometry.x as f64 * f).round() as i32, (ws.geometry.y as f64 * f).round() as i32);
        // the window's rows, clipped to the frame
        let x0 = ox.max(0);
        let x1 = (ox + cb.width as i32).min(pw as i32);
        if x1 <= x0 {
            continue;
        }
        for row in 0..cb.height as i32 {
            let y = oy + row;
            if y < 0 || y >= ph as i32 {
                continue;
            }
            let src = ((row as usize) * cb.width as usize + (x0 - ox) as usize) * 4;
            let dst = ((y as usize) * pw as usize + x0 as usize) * 4;
            let n = ((x1 - x0) as usize) * 4;
            frame[dst..dst + n].copy_from_slice(&cb.pixels[src..src + n]);
        }
        // Match the scene pass: solid accessibility mode has no layer shadows.
        // Keep the client's exact pixels rather than restoring a disabled shadow.
        if state.display_modes.reduced_transparency {
            continue;
        }
        // the shadow of each layer surface above the windows, over the pasted pixels
        for ss in state
            .shell_surfaces
            .values()
            .filter(|s| s.visible && s.client_drawn && s.layer >= ABOVE_WINDOWS && state.surface_in_view(s))
            .filter(|s| !is_native_layer(s.id))
        {
            let Some(layers) = layer_shadow_for(ss.kind, &ss.namespace, state.windows_dark) else { continue };
            let reach = (shadow_reach(layers, 1) + 1) as i32;
            let surf = (ss.geometry.x, ss.geometry.y, ss.geometry.width as i32, ss.geometry.height as i32);
            let zone = (surf.0 - reach, surf.1 - reach, surf.2 + 2 * reach, surf.3 + 2 * reach);
            let g = ws.geometry;
            let (ix0, iy0) = (zone.0.max(g.x), zone.1.max(g.y));
            let (ix1, iy1) = ((zone.0 + zone.2).min(g.x + g.width as i32), (zone.1 + zone.3).min(g.y + g.height as i32));
            if ix1 <= ix0 || iy1 <= iy0 {
                continue;
            }
            let (iw, ih) = ((ix1 - ix0) as u32, (iy1 - iy0) as u32);
            // the shadow on a white card of that region, at the whole scale, then scaled down like the frame
            let (sw, sh) = (iw * s, ih * s);
            let mut card = vec![255u8; (sw as usize) * (sh as usize) * 4];
            crate::windows::motion::draw_shadow(
                &mut card,
                sw,
                sh,
                crate::windows::motion::FRect {
                    x: (surf.0 - ix0) as f64,
                    y: (surf.1 - iy0) as f64,
                    w: surf.2 as f64,
                    h: surf.3 as f64,
                },
                crate::windows::motion::ShadowStyle {
                    layers,
                    radius: layer_corner_radius(ss.kind, &ss.namespace),
                },
                tint,
                s,
                1.0,
            );
            let (dw, dh) = (round_px(iw, f), round_px(ih, f));
            let card = fractional::downscale(&card, sw, sh, dw, dh);
            let (px0, py0) = ((ix0 as f64 * f).round() as i32, (iy0 as f64 * f).round() as i32);
            let tint_l = (tint[0] as f32 + tint[1] as f32 + tint[2] as f32) / 3.0;
            let span = (255.0 - tint_l).max(32.0);
            for cy in 0..dh as i32 {
                let y = py0 + cy;
                if y < 0 || y >= ph as i32 || y < oy || y >= oy + cb.height as i32 {
                    continue;
                }
                for cx in 0..dw as i32 {
                    let x = px0 + cx;
                    if x < 0 || x >= pw as i32 || x < ox || x >= ox + cb.width as i32 {
                        continue;
                    }
                    let ci = ((cy as usize) * dw as usize + cx as usize) * 4;
                    let w = (card[ci] as f32 + card[ci + 1] as f32 + card[ci + 2] as f32) / 3.0;
                    let a = ((255.0 - w) / span).clamp(0.0, 1.0);
                    if a <= 0.0 {
                        continue;
                    }
                    let fi = ((y as usize) * pw as usize + x as usize) * 4;
                    for c in 0..3 {
                        frame[fi + c] = (frame[fi + c] as f32 * (1.0 - a) + tint[c] as f32 * a).round() as u8;
                    }
                }
            }
        }
    }
    exact.len()
}

/// A fractional output's frame: composed at the whole scale above it, scaled down once, the exact windows pasted back,
/// and the pointer drawn at the output's own scale (sharp). `with_cursor` draws the pointer.
pub fn compose_fractional_frame(state: &CompositorState, with_cursor: bool) -> Result<Vec<u8>> {
    let s = state.output.buffer_scale().max(1);
    // the layer surfaces composed natively afterwards are left out of the whole-scale pass
    let native = exact_layer_surfaces(state);
    NATIVE_LAYERS.with(|n| *n.borrow_mut() = native.clone());
    // BL1746: the 2x offscreen frame is the output's kept buffer, reused from frame to frame
    let mut kept = crate::output::fractional_buffer::take(&state.output);
    let frame = compose_physical_with(state, s, false, None, false, Some(&mut kept), None);
    NATIVE_LAYERS.with(|n| n.borrow_mut().clear());
    let frame = frame?;
    let (rw, rh) = state.output.render_size();
    let (pw, ph) = state.output.physical_size;
    let mut out = if (rw, rh) != (pw, ph) {
        let scaled = fractional::downscale(&frame, rw, rh, pw, ph);
        crate::output::fractional_buffer::put(&state.output, frame);
        scaled
    } else {
        frame
    };
    // the native layers are known to the shadow pass of the windows, so it leaves theirs to them
    NATIVE_LAYERS.with(|n| *n.borrow_mut() = native.clone());
    let pasted = paste_exact(state, &mut out, pw, ph);
    paste_native_layers(state, &mut out, pw, ph, &native);
    NATIVE_LAYERS.with(|n| n.borrow_mut().clear());
    // the mechanism, in the log when it starts, stops or changes (the the test machine sharpness check reads it)
    static LAST: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(usize::MAX);
    let key = pasted * 100 + native.len();
    if LAST.swap(key, std::sync::atomic::Ordering::Relaxed) != key {
        tracing::info!(windows = pasted, layers = native.len(), scale = state.output.scale, "SC5: exact fractional paste");
    }
    // BL3585: draw OSK key press preview and accent menu overlay on fractional outputs too.
    if let Some(osk_rect) = state.ime_popup {
        let s = state.output.buffer_scale().max(1);
        crate::osk_feedback::draw(
            &mut out, pw, ph, s, &state.osk_feedback,
            (osk_rect.x as f32 * s as f32, osk_rect.y as f32 * s as f32), std::time::Instant::now(),
        );
    }
    if with_cursor {
        let f = state.output.scale;
        draw_cursor_vector(
            &mut out,
            pw,
            ph,
            (state.cursor_position.0 * f) as f32,
            (state.cursor_position.1 * f) as f32,
            f as f32,
        );
    }
    Ok(out)
}
