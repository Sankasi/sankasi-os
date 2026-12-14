//! D09: windows in motion on the GPU. A window that opens, closes, minimises, restores or maximises is drawn from its
//! snapshot (windows::motion: title bar and content, premultiplied, taken when the motion starts) scaled into the pose of
//! the moment at its opacity. The CPU did this over the whole 4K frame (and so composed the whole desktop on the CPU
//! again for every frame of the motion: 100 to 300 ms a frame on the owner PC); here the snapshot is one texture,
//! uploaded once per motion, and each frame is a quad. The frame's damage is the rectangles the pose covers, so the
//! rest of the screen is not drawn again.
//!
//! The shadow of a moving window is not drawn (the CPU path drew it around the moving outline): it needs the shadow
//! mask of a new size every frame, which is the CPU work this removes. The window's own shadow is back with its
//! decoration the frame the motion ends.

use crate::state::{CompositorState, Rect, WindowId};
use crate::windows::motion::{dock_target, sample, Snapshot, Visual};
use std::sync::Arc;
use std::time::Instant;

/// The kind of layer a motion's snapshot texture is (the others: 1 window, 2 layer client, 3 cursor).
// BL9531: pub so gpu/mod.rs can construct ghost layer IDs for retain_layers.
pub(super) const KIND: u64 = 4 << 56;

/// One motion at one moment: what to draw and where.
pub struct MotionDraw {
    /// the window it is (None for a closing window that is already gone)
    pub window: Option<WindowId>,
    /// the snapshot's layer in the scene
    pub layer: u64,
    pub snap: Arc<Snapshot>,
    pub visual: Visual,
    /// the frame pixels the pose covers (what the damage is)
    pub rect: Rect,
    /// changes every frame the pose changes
    pub key: u64,
}

fn clip(v: f64) -> i32 {
    v.round().clamp(-1.0e6, 1.0e6) as i32
}

/// The motions of the moment: the windows in motion and the closing ones, `s` frame pixels per logical pixel.
pub fn draws(state: &CompositorState, s: u32, now: Instant) -> Vec<MotionDraw> {
    if state.motion.active.is_empty() && state.motion.ghosts.is_empty() {
        return Vec::new();
    }
    let icon = dock_target(state);
    let k = s.max(1) as f64;
    let mut out = Vec::new();
    let mut add =
        |window: Option<WindowId>, layer: u64, m: &crate::windows::motion::Motion, current| {
            let mut visual = sample(m, now, current, icon);
            // BL547: multiply per-app base opacity from desktop.json into the
            // motion-computed opacity so configured apps render translucent
            // even during open/close/minimize/restore transitions.
            if let Some(wid) = window {
                if let Some(ws) = state.windows.get(&wid) {
                    visual.opacity *= ws.app_opacity;
                }
            }
            if visual.opacity <= 0.003 || m.snap.width == 0 || m.snap.height == 0 {
                return;
            }
            let (mut x0, mut y0, mut x1, mut y1) = (i32::MAX, i32::MAX, i32::MIN, i32::MIN);
            for b in &visual.bands {
                x0 = x0.min(clip(b.dst.x * k) - 2);
                y0 = y0.min(clip(b.dst.y * k) - 2);
                x1 = x1.max(clip((b.dst.x + b.dst.w) * k) + 2);
                y1 = y1.max(clip((b.dst.y + b.dst.h) * k) + 2);
            }
            if x1 <= x0 || y1 <= y0 {
                return;
            }
            let ms = now.saturating_duration_since(m.start).as_micros() as u64;
            out.push(MotionDraw {
                window,
                layer,
                snap: m.snap.clone(),
                rect: Rect {
                    x: x0,
                    y: y0,
                    width: (x1 - x0) as u32,
                    height: (y1 - y0) as u32,
                },
                key: ms
                    ^ ((Arc::as_ptr(&m.snap) as usize as u64) << 1)
                    ^ (visual.opacity * 4096.0) as u64,
                visual,
            });
        };
    let mut ids: Vec<&WindowId> = state.motion.active.keys().collect();
    ids.sort_by_key(|i| i.0);
    for id in ids {
        let Some(ws) = state.windows.get(id).filter(|_| crate::windows::is_window_visible(state, *id)) else {
            continue;
        };
        add(
            Some(*id),
            KIND | id.0,
            &state.motion.active[id],
            crate::windows::motion::frame_of(ws),
        );
    }
    for (n, m) in state.motion.ghosts.iter().enumerate() {
        add(None, KIND | (1 << 55) | n as u64, m, m.snap.frame);
    }
    out
}

/// The layer a window's overview snapshot is in the scene (the motions' kinds use `KIND | id` and `KIND | 1 << 55 | n`).
pub fn overview_layer(id: WindowId) -> u64 {
    KIND | (1 << 54) | id.0
}

/// The overview's thumbnails, each a window snapshot drawn at the pose of the moment: its frame zooms between where the window is
/// and its slot (`shell::overview::layout`) over `overview.enter` and back over `overview.exit`, at the opacity of the pose. These are
/// motions in the sense of `draws`: the layered frame draws them from the snapshot textures instead of the windows.
pub fn overview_draws(
    state: &CompositorState,
    s: u32,
    snaps: &std::collections::HashMap<WindowId, Arc<Snapshot>>,
) -> Vec<MotionDraw> {
    use crate::windows::motion::{whole, FRect};
    let Some(ov) = state.overview.as_ref() else { return Vec::new() };
    let Some(l) = crate::shell::overview::layout_now(state) else { return Vec::new() };
    let pz = crate::shell::overview::pose(state, ov);
    let k = s.max(1) as f64;
    let lerp = |a: i32, b: i32| a as f64 + (b - a) as f64 * pz.spatial as f64;
    let mut out = Vec::new();
    for t in &l.thumbs {
        let Some(snap) = snaps.get(&t.id) else { continue };
        let dragged = ov.drag.is_some_and(|(id, _)| id == t.id);
        let ws_min = state.windows.get(&t.id).is_some_and(|w| w.minimized);
        let opacity = pz.thumb_alpha as f64 * if dragged { 0.35 } else if ws_min { 0.6 } else { 1.0 };
        let outline = FRect {
            x: lerp(t.home.x, t.rect.x),
            y: lerp(t.home.y, t.rect.y),
            w: lerp(t.home.width as i32, t.rect.width as i32),
            h: lerp(t.home.height as i32, t.rect.height as i32),
        };
        let bands = whole(snap, outline);
        let (mut x0, mut y0, mut x1, mut y1) = (i32::MAX, i32::MAX, i32::MIN, i32::MIN);
        for b in &bands {
            x0 = x0.min(clip(b.dst.x * k) - 2);
            y0 = y0.min(clip(b.dst.y * k) - 2);
            x1 = x1.max(clip((b.dst.x + b.dst.w) * k) + 2);
            y1 = y1.max(clip((b.dst.y + b.dst.h) * k) + 2);
        }
        if x1 <= x0 || y1 <= y0 || opacity <= 0.003 {
            continue;
        }
        out.push(MotionDraw {
            window: Some(t.id),
            layer: overview_layer(t.id),
            snap: snap.clone(),
            rect: Rect { x: x0, y: y0, width: (x1 - x0) as u32, height: (y1 - y0) as u32 },
            key: (pz.spatial.to_bits() as u64) ^ ((opacity * 4096.0) as u64) << 32 ^ t.id.0,
            visual: Visual { bands, opacity, shadow: 1.0, outline, done: false },
        });
    }
    out
}

/// Upload the snapshot of each motion (once per motion: the snapshot is the same `Arc` for all its frames).
pub(super) fn upload_snapshots(
    gl: &glow::Context,
    scene: &mut super::scene::Scene,
    uploaded: &mut std::collections::HashMap<u64, (usize, usize)>,
    timer: &mut super::rastertime::RasterTimer,
    moves: &[MotionDraw],
) -> anyhow::Result<()> {
    for md in moves {
        let ptr = (Arc::as_ptr(&md.snap) as usize, md.snap.pixels.len());
        if uploaded.get(&md.layer) == Some(&ptr)
            && scene.has_layer(md.layer, md.snap.width, md.snap.height)
        {
            continue;
        }
        let t0 = Instant::now();
        scene.upload_layer(
            gl,
            md.layer,
            &md.snap.pixels,
            md.snap.width,
            md.snap.height,
            None,
        )?;
        // BL2106: the snapshot is drawn reduced (the overview's thumbnails): a mip chain, so the preview is averaged
        scene.mipmap_layer(gl, md.layer);
        timer.add_cpu(super::rastertime::Layer::UploadCpu, t0.elapsed());
        uploaded.insert(md.layer, ptr);
    }
    Ok(())
}

/// Draw one motion: each band of its snapshot into its place in the frame, at the motion's opacity.
pub(super) fn draw_motion(
    gl: &glow::Context,
    scene: &mut super::scene::Scene,
    md: &MotionDraw,
    s: u32,
    size: (u32, u32),
) -> anyhow::Result<()> {
    let mut tex = scene.layer_texture(md.layer)?;
    let k = s.max(1) as f64;
    // BL2114: a reduction the area shader cannot draw (it did not build, or the test hook) is made on the CPU with the same filter, here:
    // the snapshot reduced to its placed size, uploaded as a layer of its own and drawn 1:1
    let mut src_size = (md.snap.width, md.snap.height);
    let mut reduced_place: Option<(f64, f64)> = None;
    if let Some(b) = md.visual.bands.first() {
        let bh = (b.src_y1 - b.src_y0).max(1) as f64;
        let place_w = (b.dst.w * k) as f32;
        let place_h = (b.dst.h * k * md.snap.height as f64 / bh) as f32;
        if super::scene::Scene::wants_area(src_size, [0.0, 0.0, place_w, place_h]) && !scene.area_ready(gl) {
            let (dw, dh) = ((place_w.round() as u32).max(1), (place_h.round() as u32).max(1));
            let reduced = crate::shell::switcher::area_reduce(&md.snap.pixels, md.snap.width, md.snap.height, dw, dh);
            let tmp = md.layer ^ (1 << 62);
            scene.upload_layer(gl, tmp, &reduced, dw, dh, None)?;
            tex = scene.layer_texture(tmp)?;
            src_size = (dw, dh);
            reduced_place = Some((place_w as f64 / dw as f64, place_h as f64 / dh as f64));
        }
    }
    let _ = reduced_place;
    for b in &md.visual.bands {
        if b.src_y1 <= b.src_y0 || b.dst.w <= 0.0 || b.dst.h <= 0.0 {
            continue;
        }
        let (dx0, dy0) = (b.dst.x * k, b.dst.y * k);
        let (dw, dh) = (b.dst.w * k, b.dst.h * k);
        let bh = (b.src_y1 - b.src_y0) as f64;
        let total = md.snap.height as f64;
        // the whole texture placed so that the band's rows fall on the band's place
        let place = [
            dx0 as f32,
            (dy0 - b.src_y0 as f64 * dh / bh) as f32,
            dw as f32,
            (dh * total / bh) as f32,
        ];
        // the pixels the CPU path covers: the rounded edges
        let (px0, py0) = (dx0.round(), dy0.round());
        let (px1, py1) = ((dx0 + dw).round(), (dy0 + dh).round());
        let part = [
            px0 as f32,
            py0 as f32,
            (px1 - px0) as f32,
            (py1 - py0) as f32,
        ];
        scene.draw_snapshot(gl, tex, place, part, md.visual.opacity as f32, size, src_size);
    }
    Ok(())
}
