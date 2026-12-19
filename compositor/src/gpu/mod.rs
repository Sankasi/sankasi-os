//! CG2: composition on the GPU, with the CPU path as the fallback.
//!
//! The CPU composes the desktop under the topmost large overlay (the launcher, a control centre) once, as a texture;
//! the GPU draws that texture, the overlay over its frosted backdrop and the cursor into the display buffer. While the
//! overlay is open a hover change in it costs an upload of its buffer and one GPU pass, not a 3840 x 2160 CPU blend
//! (owner PC: 3 to 12 fps with the launcher open). With no overlay the GPU draws the CPU's frame and the cursor.
//!
//! Safety: EGL and GBM are loaded at run time, so a machine without them starts as before. Any failure (no EGL, a
//! software-only GL, a failed import of the display buffers, a GL error, a first frame that does not match the CPU's)
//! turns the GPU path off for the rest of the session and the CPU path draws. `SANKASI_GPU=0` (or desktop.json
//! `gpu_composition: false`) keeps it off.

use glow::HasContext;

pub(crate) mod damage;
pub(crate) mod egl;
pub mod layers;
mod motion;
pub mod rastertime;
pub mod readback;
mod scene;
pub use scene::MissingLayer;

pub use egl::gbm_device;
pub use egl::GlContext;
pub use scene::{OffscreenTarget, Scene, SceneInputs};

/// Scene bytes already carry the display transfer curve. The live readback
/// target and headless target must use linear storage, avoiding an extra encode.
pub const READBACK_INTERNAL_FORMAT: u32 = glow::RGBA8;

use crate::state::{CompositorState, Rect, ShellSurfaceId};

/// CG3: while the GPU composes, windows' dmabufs are imported as they are, not copied on commit.
/// Set by the main loop when someone asked for the frame the monitor really shows (the trigger file `save-gpu-frame` next to the inspect
/// socket): the next `readback_into` also writes what it read from the GPU as `gpu-frame.ppm` there. On the test machine (NVIDIA) the screen is this
/// readback; every screenshot (grim, screencopy, the PC checks) is the CPU composer's `capture_screenshot`, a different picture.
pub static SAVE_NEXT_READBACK: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// Write RGBA pixels as a binary PPM (RGB), through a temporary file and a rename so a reader never sees half of it.
pub fn write_ppm_atomic(path: &std::path::Path, w: u32, h: u32, rgba: &[u8]) -> std::io::Result<()> {
    use std::io::Write;
    let mut rgb = Vec::with_capacity((w * h * 3) as usize + 32);
    rgb.extend_from_slice(format!("P6\n{w} {h}\n255\n").as_bytes());
    for px in rgba.chunks_exact(4).take((w * h) as usize) {
        rgb.extend_from_slice(&px[..3]);
    }
    let tmp = path.with_extension("ppm.tmp");
    std::fs::File::create(&tmp)?.write_all(&rgb)?;
    std::fs::rename(&tmp, path)
}

thread_local! {
    /// The strips `draw_vibrancy_regions` probed this frame (window, x, y, width): `readback_into` reads them again from the finished frame.
    static VIB_PROBES: std::cell::RefCell<Vec<(u64, i32, i32, usize)>> = const { std::cell::RefCell::new(Vec::new()) };
}

// BL5151/BL5137 (loop42): the last GPU-composited frame pixels, stored after
// each successful Display-target composition so screencopy (which calls
// capture_screenshot → CPU re-render) can return the actual scanout content
// including vibrancy blur. Without this, grim/screencopy captures show no
// frost on the test machine (NVIDIA GPU path) even though the compositor log proves blur
// runs on the scanout. Thread-local because the GL context is thread-bound.
thread_local! {
    static LAST_GPU_FRAME: std::cell::RefCell<Option<(u32, u32, Vec<u8>)>> = const { std::cell::RefCell::new(None) };
}

/// Store the last GPU-composited frame for screencopy readback. Called after
/// finish_layers on Display targets. The pixels are RGBA at physical size.
pub fn store_last_gpu_frame(w: u32, h: u32, pixels: Vec<u8>) {
    LAST_GPU_FRAME.with(|f| *f.borrow_mut() = Some((w, h, pixels)));
}

/// The GPU path that kept the last frame stopped composing: captures compose on the CPU from now on.
pub fn forget_last_gpu_frame() {
    LAST_GPU_FRAME.with(|f| *f.borrow_mut() = None);
}

/// Read the last GPU-composited frame if available and matching `(w, h)`.
/// Returns None when the GPU path hasn't composed yet or the size differs.
pub fn last_gpu_frame(w: u32, h: u32) -> Option<Vec<u8>> {
    LAST_GPU_FRAME.with(|f| {
        f.borrow().as_ref()
            .filter(|(fw, fh, _)| *fw == w && *fh == h)
            .map(|(_, _, px)| px.clone())
    })
}

/// Tests: build the frame in its own texture and copy it at the end, as the NVIDIA readback target does (it has no texture view to draw
/// straight into), whatever target the test made.
#[cfg(test)]
pub static FORCE_INDIRECT_TEST: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
#[cfg(test)]
use FORCE_INDIRECT_TEST as FORCE_INDIRECT;
#[cfg(not(test))]
static FORCE_INDIRECT: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// the test machine 26 Nov: why a window was not drawn by the layered GPU frame (once a second per window and reason), to find where the sidebar material
/// is lost.
fn note_frame_path(id: u64, why: &'static str) {
    static LAST: std::sync::Mutex<Option<std::collections::HashMap<(u64, &'static str), std::time::Instant>>> = std::sync::Mutex::new(None);
    let mut g = LAST.lock().unwrap_or_else(|e| e.into_inner());
    let m = g.get_or_insert_with(Default::default);
    if m.get(&(id, why)).is_none_or(|t| t.elapsed() >= std::time::Duration::from_secs(1)) {
        m.insert((id, why), std::time::Instant::now());
        tracing::info!(window = id, why, "gpu frame: window path");
    }
}

static ZERO_COPY: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// Milliseconds on the monotonic clock (for spacing retries).
pub fn monotonic_ms() -> u64 {
    static T0: std::sync::OnceLock<std::time::Instant> = std::sync::OnceLock::new();
    T0.get_or_init(std::time::Instant::now)
        .elapsed()
        .as_millis() as u64
}

/// Whether windows' dmabufs go to the GPU uncopied (the GPU path runs).
pub fn zero_copy() -> bool {
    ZERO_COPY.load(std::sync::atomic::Ordering::Relaxed)
}

/// Set by the backend when the GPU path starts or stops.
pub fn set_zero_copy(on: bool) {
    ZERO_COPY.store(on, std::sync::atomic::Ordering::Relaxed);
}

/// Whether the GPU path may be tried: on unless `SANKASI_GPU=0` or desktop.json says `gpu_composition: false`.
pub fn wanted(setting: Option<bool>) -> bool {
    match sankasi_env::var("SANKASI_GPU").ok().as_deref() {
        Some("0") | Some("off") | Some("false") => false,
        Some("1") | Some("on") | Some("true") => true,
        _ => setting.unwrap_or(true),
    }
}

/// Whether a software GL (llvmpipe, softpipe, swrast) may be used: only for tests and headless measuring
/// (`SANKASI_GPU_ALLOW_SOFTWARE=1`); on a real display it would be slower than the CPU path.
pub fn allow_software() -> bool {
    sankasi_env::var("SANKASI_GPU_ALLOW_SOFTWARE").is_ok_and(|v| v == "1")
}

/// The overlay the GPU blends itself: the topmost visible layer client above the windows, on a layer of its own,
/// covering at least a quarter of the screen, with a buffer. None while the window switcher is up (the CPU draws it
/// over everything).
pub fn overlay(state: &CompositorState) -> Option<ShellSurfaceId> {
    // a locked session shows the lock frame alone: no client surface is drawn over it
    if crate::session::idle_lock::is_locked(state) {
        return None;
    }
    // a bar of the compositor's own stays above any overlay, so the CPU composes them together
    if state.switcher.is_some() || crate::shell::top_bars_up(state) {
        return None;
    }
    let above: Vec<_> = state
        .shell_surfaces
        .values()
        .filter(|s| s.visible && s.client_drawn && s.layer >= crate::shell::ABOVE_WINDOWS)
        .filter(|s| s.client_pixels.is_some() && state.surface_in_view(s))
        .collect();
    // BL4496: select the topmost overlay by (layer, id) so the most recently mapped surface
    // always wins when multiple surfaces share the same layer. Without the id tiebreaker,
    // HashMap iteration order determines which surface max_by_key returns, causing flaky
    // compositing on slow CI runners where two hostile overlays race to map.
    let top = above.iter().max_by_key(|s| (s.layer, s.id.0))?;
    if above.iter().filter(|s| s.layer == top.layer).count() > 1 {
        return None;
    }
    let (lw, lh) = state.output.logical_size();
    let area = top.geometry.width as u64 * top.geometry.height as u64;
    (area * 4 >= lw as u64 * lh as u64).then_some(top.id)
}

/// A hash of everything the CPU draws under `overlay` (not its pixels: the identity of each buffer, which every
/// commit replaces). Equal hashes mean the desktop under the overlay is unchanged and its texture can stay. None when
/// it must be drawn again anyway (windows in motion).
pub fn base_signature(state: &CompositorState, overlay: Option<ShellSurfaceId>) -> Option<u64> {
    use std::hash::{Hash, Hasher};
    // a window that is closing is motion too: its ghost fades over the desktop for a while, and the frame it ends on must be drawn
    // again (without it, the cached frame stayed at the first frame of the fade: a closed window left on the screen)
    if !state.motion.active.is_empty() || !state.motion.ghosts.is_empty() {
        return None;
    }
    let mut h = std::collections::hash_map::DefaultHasher::new();
    // the lock frame: locked or not, and what the prompt shows
    (
        crate::session::idle_lock::is_locked(state),
        state.lock_prompt.rev,
        state.lock_prompt.shake_frame(),
    )
        .hash(&mut h);
    // the workspace pill is up for under two seconds after a switch: its words are part of what is on the screen, so the
    // frame is composed when it comes and when it goes, and reused in between (D09)
    state.workspace_osd.and_then(|o| o.text()).hash(&mut h);
    // BL9946: the level display over a frame the CPU composes (the lock screen): what it shows and how faded it is
    crate::shell::osd::level_look(state).map(|(g, f, a)| (format!("{g:?}"), f.to_bits(), (a * 255.0) as u8)).hash(&mut h);
    state.output.physical_size.hash(&mut h);
    state.output.buffer_scale().hash(&mut h);
    // SC5: which monitor's view this is, and whether its own wallpaper has been decoded
    state.view_output.hash(&mut h);
    if state.view_output.is_some() {
        crate::shell::wallpaper_ready(state).hash(&mut h);
    }
    crate::shell::capture_bar_text(state).hash(&mut h);
    // BL9107: the desktop context menu is drawn over the cached base: opening it without an input event (a finger's long-press,
    // opened by the frame loop's press timer) changed nothing else, so the frame was skipped and the menu not shown
    state.desktop_menu.as_ref().map(|m| (m.anchor_x, m.anchor_y, m.selected, m.sort_submenu_open, m.sort_selected)).hash(&mut h);
    // OR16: the safe-mode banner appearing or going must reach the screen
    crate::shell::safe_banner_text().hash(&mut h);
    state
        .remote_session
        .as_ref()
        .map(|s| (&s.who, s.control))
        .hash(&mut h);
    let mut ids: Vec<_> = state
        .shell_surfaces
        .iter()
        .filter(|(_, s)| state.surface_in_view(s))
        .map(|(id, _)| *id)
        .collect();
    ids.sort_by_key(|i| i.0);
    for id in ids {
        if Some(id) == overlay {
            continue;
        }
        let s = &state.shell_surfaces[&id];
        (id.0, s.visible, s.layer, s.client_drawn).hash(&mut h);
        rect_hash(s.geometry, &mut h);
        s.client_dest.hash(&mut h);
        if let Some(t) = &s.texture {
            (
                t.pixels.as_ptr() as usize,
                t.pixels.len(),
                t.width,
                t.height,
                t.frame_seq,
            )
                .hash(&mut h);
        }
        if let Some(c) = &s.client_pixels {
            (
                s.buffer_seq,
                c.pixels.as_ptr() as usize,
                c.pixels.len(),
                c.width,
                c.height,
                c.scale,
            )
                .hash(&mut h);
        }
    }
    let signature_order = if state.overview.is_some() {
        crate::windows::stacking_order(state)
    } else {
        crate::windows::visible_stacking_order(state)
    };
    for id in signature_order {
        let Some(w) = state.windows.get(&id) else {
            continue;
        };
        (
            id.0,
            &w.title,
            w.focused,
            w.minimized,
            w.maximized,
            w.fullscreen,
            w.chrome,
        )
            .hash(&mut h);
        (
            w.hovered_button,
            w.titlebar_pointer,
            w.pressed_button,
            w.tab_group,
            w.tab_index,
            &w.tabs,
            &w.toolbar,
            w.focus_t.map(|t| (t.elapsed().as_millis() / 16).min(9)),
            w.popups.len(),
            w.ssd_radius,
            w.sheet_parent.map(|p| p.0),
        )
            .hash(&mut h);
        for p in &w.popups {
            (p.id.0, p.position, p.client_seq, p.window_geometry_offset,
                crate::or10::should_exclude_from_capture(w.protection, false)).hash(&mut h);
            rect_hash(p.geometry, &mut h);
        }
        rect_hash(w.geometry, &mut h);
        crate::window_opacity::for_window(state, id).to_bits().hash(&mut h);
        crate::portal_sheets::blocked(state, id).hash(&mut h);
        // CG3: a window's dmabuf, by the identity of this commit's handle
        if let Some(d) = &w.client_dmabuf {
            (std::sync::Arc::as_ptr(d) as usize, d.inode).hash(&mut h);
        }
        if let Some(c) = &w.client_pixels {
            // D09: hash content identity (pointer + length + dimensions), not client_seq.
            // A partial in-place commit (client_rows.is_some()) writes damaged rows into the
            // existing buffer without reallocating, so the pointer and length stay the same.
            // Hashing client_seq here invalidated the signature on every commit, forcing full
            // 4K recomposition even when only a small region changed (owner PC: compose_ms=63
            // for a single dirty commit). With content-identity hashing, the signature stays
            // stable across partial commits and compose_cached takes the reuse path.
            (
                c.pixels.as_ptr() as usize,
                c.pixels.len(),
                c.width,
                c.height,
                c.scale,
            )
                .hash(&mut h);
        }
    }
    (state.pane.active_workspace(), state.windows_dark).hash(&mut h);
    let mut output_workspaces: Vec<_> = state.output_workspaces.iter().map(|(id, workspace)| (id.0, *workspace)).collect();
    output_workspaces.sort_unstable();
    output_workspaces.hash(&mut h);
    format!(
        "{:?}{:?}",
        state.display_modes,
        crate::shell::SsdLook::for_state(state)
    )
    .hash(&mut h);
    format!("{:?}", state.active_theme).hash(&mut h);
    Some(h.finish())
}

/// HD6: returns the output-space origin (gx, gy) for a window, offsetting by the
/// host's client_rect when the window is embedded inside another window's body rect.
/// Falls back to the window's own geometry when there is no host or the host is gone.
/// BL4411: the window acrylic's cloud field (screen-aligned) and the blur layers of the windows (one each).
const ACR_CLOUD: u64 = 21u64 << 56;
/// BL9946: the volume and brightness display.
const LEVEL_LAYER: u64 = 23u64 << 56;
fn acr_blur_id(id: crate::state::WindowId) -> u64 {
    (22u64 << 56) | id.0
}

/// BL4411: lay the acrylic (or, under Reduce transparency, its opaque fallback) under the window's pixels at `r`. What is blurred is
/// what lies behind the window in the frame so far: the desktop and the windows under it. The blur is kept while that and the place
/// are unchanged (`under`: the items drawn so far), so a window that does not move costs only its draw.
#[allow(clippy::too_many_arguments)]
fn draw_window_acrylic(
    gl: &glow::Context,
    scene: &mut scene::Scene,
    timer: &mut rastertime::RasterTimer,
    blurs: &mut u64,
    state: &CompositorState,
    ws: &crate::state::WindowState,
    r: Rect,
    radii: (u32, u32),
    size: (u32, u32),
    bg_sig: u64,
    under: &[(Rect, u64)],
) -> anyhow::Result<()> {
    use std::hash::{Hash, Hasher};
    let look = crate::shell::SsdLook::for_state(state);
    // BL9019: the CPU body and rim take the focus tokens (BL5237: rim 0.06 inactive to 0.14 active, eased with the focus cross-fade)
    let t = crate::window_acrylic::focus_tokens(look.dark, crate::windows::motion::shadow_focus_mix(ws));
    let (pw, ph) = size;
    let solid = crate::window_acrylic::solid_fallback(&state.display_modes);
    if !scene.has_layer(ACR_CLOUD, (pw / 8).max(8), (ph / 8).max(8)) {
        let (px, cw, ch) = crate::window_acrylic::cloud_texture(pw, ph);
        scene.upload_layer(gl, ACR_CLOUD, &px, cw, ch, None)?;
    }
    let region = clip_to(r, pw, ph);
    let mut blur = None;
    if !solid && region.width > 0 && region.height > 0 {
        timer.begin(gl, rastertime::Layer::Blur);
        // BL5309 (loop48/clear-glass-tuning): the window body pane backdrop
        // is the cached heavily-blurred wallpaper alone — never the live
        // scene with windows behind. This eliminates the central vertical
        // stroke from tile boundaries and rear terminal lettering showing
        // through the front window's title bar pane on GPU. Matches the
        // BL5148 fix already applied to shell surfaces and the CPU pane
        // body path. Falls back to live-scene blur when no wallpaper is
        // loaded (e.g. headless tests) to preserve GPU/CPU parity.
        const ACRYLIC_BACKDROP_LAYER: u64 = 18u64 << 56;
        let bid = acr_blur_id(ws.id);
        let radius = t.blur.max(crate::shell::backdrop_cache::DESKTOP_BLUR_RADIUS);
        // BL5601: the wallpaper, or the uniform fallback while there is none: never the live scene (the windows behind)
        let backdrop = crate::shell::backdrop_cache::window_backdrop(pw, ph);
        // BL5603: uploaded once per picture and size, blurred at a quarter of the resolution (the picture is already the blurred wallpaper)
        scene.upload_layer_tagged(gl, ACRYLIC_BACKDROP_LAYER, &backdrop, pw, ph, crate::shell::backdrop_cache::tag_of(&backdrop))?;
        let mut k = std::collections::hash_map::DefaultHasher::new();
        (bg_sig, region.x, region.y, region.width, region.height, look.dark).hash(&mut k);
        let blurred = scene.blur_layer_down(gl, bid, ACRYLIC_BACKDROP_LAYER, region, radius, k.finish())?;
        if blurred {
            *blurs += 1;
        }
        blur = Some(bid);
    }
    timer.begin(gl, rastertime::Layer::Glass);
    let mix = if solid || blur.is_none() {
        1.0
    } else if ws.focused {
        0.0
    } else {
        crate::window_acrylic::INACTIVE_SOLID_MIX
    };
    scene.draw_acrylic(gl, blur, region, ACR_CLOUD, r, radii, size, &t, mix, false)?;
    timer.end(gl);
    Ok(())
}

fn hosted_origin(ws: &crate::state::WindowState, state: &CompositorState, si: i32) -> (i32, i32) {
    if let Some(host_id) = ws.host_id {
        if let Some(host) = state.windows.get(&host_id) {
            let cr = crate::ssd::client_rect(host);
            return ((ws.geometry.x + cr.x) * si, (ws.geometry.y + cr.y) * si);
        }
    }
    (ws.geometry.x * si, ws.geometry.y * si)
}

fn rect_hash(r: Rect, h: &mut impl std::hash::Hasher) {
    use std::hash::Hash;
    (r.x, r.y, r.width, r.height).hash(h);
}

/// SC9: raw pointers to pitched XRGB8888 (little-endian BGRX) dumb buffers. The compositor loop is single-threaded,
/// so these are safe to hold; they are invalidated when the backend drops the DrmBuffers.
pub struct ReadbackSlot {
    pub ptr: *mut u8,
    pub pitch: u32,
    pub width: u32,
    pub height: u32,
}

// SAFETY: ReadbackSlot is only accessed from the single-threaded compositor loop.
unsafe impl Send for ReadbackSlot {}
unsafe impl Sync for ReadbackSlot {}

/// Where a frame goes: an offscreen texture (tests, headless) or one of the display's buffers (by index).
pub enum Target {
    Offscreen(OffscreenTarget),
    /// the display's buffers: a framebuffer on each and, when the driver can show one, a texture view of the same
    /// memory (then the frame is built straight in the buffer, with no copy at the end)
    Display(Vec<(glow::Framebuffer, Option<egl::ImportedDmabuf>)>),
    /// SC9: NVIDIA non-GBM path — render to an offscreen FBO, then glReadPixels into the mmap'd dumb buffer.
    /// The offscreen FBO is used for drawing; after finish_layers the caller invokes readback_into() to copy
    /// pixels into the slot matching the current back buffer index.
    Readback {
        fbo: glow::Framebuffer,
        tex: glow::Texture,
        slots: Vec<ReadbackSlot>,
    },
}

impl Target {
    /// BL358: the live dumb-buffer path and its tests use one linear RGBA8
    /// framebuffer setup. Encoding sRGB again here brightens the CPU frame.
    pub fn readback(gl: &glow::Context, w: u32, h: u32, slots: Vec<ReadbackSlot>) -> anyhow::Result<Self> {
        let target = OffscreenTarget::new(gl, w, h)?;
        Ok(Self::Readback { fbo: target.fb, tex: target.tex, slots })
    }
}

/// Where a window's decoration goes relative to its buffer's top-left (frame pixels), and its size.
type DecoPlace = ((i32, i32), (u32, u32));

/// The GPU path: its context, scene, targets and what is already uploaded.
pub struct GpuCompositor {
    pub ctx: GlContext,
    scene: Scene,
    pub target: Target,
    target_size: (u32,u32),
    /// BL497: conservative completion before KMS submission for the opt-in BO path.
    pub(crate) scanout_needs_finish: bool,
    /// Actual CPU frame readbacks; diagnostic reads for tests are separate.
    pub readback_frames: std::cell::Cell<u64>,
    /// the desktop under the overlay, as composed by the CPU, its signature and for which overlay
    base: Vec<u8>,
    base_sig: Option<u64>,
    base_for: Option<ShellSurfaceId>,
    base_at: Option<std::time::Instant>,
    /// the overlay buffer and the blurred backdrop last uploaded (identity of their pixels)
    over_key: Option<(usize, usize)>,
    over_frost: bool,
    /// the overlay commit uploaded last, and buffer rows uploaded so far (tests, the log)
    over_seq: Option<(ShellSurfaceId, u64)>,
    pub over_rows: u64,
    /// where the GPU blur was made (frame region, radius)
    blur_at: Option<(Rect, u32)>,
    /// blurs made on the GPU
    pub blurs: u64,
    /// BL4411: per client layer, whether its buffer leaves some of itself see-through (a window drawn as glass)
    glass: std::collections::HashMap<u64, bool>,
    /// layered frames: the background's signature, each window's decoration key and place relative to its buffer,
    /// the buffer identities uploaded per layer, and each layer client's commit and frost
    bg_sig: Option<u64>,
    deco: std::collections::HashMap<crate::state::WindowId, (u64, Option<DecoPlace>)>,
    /// each window's opaque title band, relative to its geometry's top-left (frame pixels), as of its decoration
    deco_solid: std::collections::HashMap<crate::state::WindowId, Option<Rect>>,
    /// where each decoration's offset image is not black (the images' pixels): outside it, one pass
    deco_pbox: std::collections::HashMap<crate::state::WindowId, Option<Rect>>,
    /// frame pixels drawn with a second (offset) pass, and passes of any kind, in all frames
    pub deco_add_px: u64,
    uploaded: std::collections::HashMap<u64, (usize, usize)>,
    /// BL5321: whether the previous frame drew a snap destination overlay; a frame where it is no longer lit
    /// is drawn in full so the overlay does not stay painted on the output
    snap_overlay_prev: bool,
    /// the window overview's thumbnails: each window's snapshot, remade when its buffer or frame changed (SANKASI_GPU_OVERVIEW)
    ov_snaps: std::collections::HashMap<crate::state::WindowId, ((u64, u64), Rect, std::sync::Arc<crate::windows::motion::Snapshot>)>,
    /// BL9807: overview thumbnails rebuilt on the CPU, and content refreshes drawn on the GPU instead (counters).
    pub ov_rebuilds: u64,
    pub ov_gpu_refreshes: u64,
    /// BL9951: when each thumbnail's content was last refreshed, the strips' small window pictures (and when each was made), and when a
    /// refresh put off by the rate limit is due; the pictures of the overview's pieces drawn so far (counter).
    ov_refreshed: std::collections::HashMap<crate::state::WindowId, std::time::Instant>,
    ov_minis: crate::shell::overview::Miniatures,
    ov_mini_at: std::collections::HashMap<crate::state::WindowId, std::time::Instant>,
    ov_due: Option<std::time::Instant>,
    /// BL9951: the rows of each shared-memory window its commits changed since its texture was uploaded.
    ov_rows: std::collections::HashMap<crate::state::WindowId, ChangedRows>,
    /// BL9951: where the pointer was in the last frame of the overview, and when it last moved.
    ov_pointer: ((f64, f64), Option<std::time::Instant>),
    pub ov_piece_draws: u64,
    client_seq: std::collections::HashMap<u64, u64>,
    frost: std::collections::HashMap<u64, bool>,
    /// CG3: clients' dmabufs imported as textures, by buffer identity (inode), with the frame they were last drawn in
    imported: std::collections::HashMap<u64, (egl::ImportedDmabuf, u64)>,
    /// dmabuf frames drawn without a copy, and imports made (tests, the log)
    pub zero_copy_draws: u64,
    /// Pieces of windows not drawn this run because an opaque window above covers them.
    pub culled: u64,
    /// Pixels of decoration (shadow, title bar) drawn, over all frames (tests, the log).
    pub deco_px: u64,
    /// D09: of the last whole pass, the background pixels drawn, the pixels opaque windows covered (not drawn), and how
    /// many of the windows were taken as opaque of all those shown (the PC's compositor-perf.json carries them)
    pub last_bg_px: u64,
    pub last_cover_px: u64,
    pub last_opaque: (u32, u32),
    pub imports: u64,
    /// the last import that failed, and why (tests, the log)
    pub last_import_error: Option<String>,
    /// whether a window's buffer (by its identity) has no translucent pixel: then nothing under it shows
    opaque: std::collections::HashMap<(usize, usize), bool>,
    /// layered frames drawn and decorations drawn by the CPU (tests, the log)
    pub layered_frames: u64,
    pub decos: u64,
    /// the part of each decoration key that the shadow and border depend on (the rest: the title bar), and the title bars
    /// made again alone (tests, the log)
    deco_base: std::collections::HashMap<crate::state::WindowId, u64>,
    pub deco_bands: u64,
    /// D09: shadows and frames drawn by the GPU (the shadow shader, the ring's nine slices, the title bar alone as a
    /// texture); off, the CPU makes the whole decoration as before (tests, and where the shader does not compile)
    pub gpu_deco: bool,
    /// whether the decorations cached were made for the GPU's way
    deco_mode: bool,
    /// the title bars made for the GPU's way: the bar's two key parts and where it is (relative to the buffer, size)
    deco_bar: std::collections::HashMap<crate::state::WindowId, (u64, u64, Option<DecoPlace>)>,
    /// a layered frame was built and its scene can be shown again with the cursor elsewhere
    scene_built: bool,
    /// Damage tracking: the items of the frame before, what changed in the frames drawn lately, and which frame each
    /// display buffer shows (see `damage`)
    prev_items: Option<Vec<damage::Item>>,
    prev_bg: Vec<damage::Item>,
    /// BL1983: for each glass layer, the background signature and the items under it that its last blur was made from
    blur_under: std::collections::HashMap<u64, (u64, Vec<(Rect, u64)>)>,
    history: damage::History,
    /// the next frame is drawn whole whatever changed (the perf probe's whole frames)
    whole_next: bool,
    /// the background is copied with glBlitFramebuffer instead of drawn as a textured quad (the default since D09; SANKASI_BG_BLIT=0 or a GL
    /// error from the blit puts the quad back)
    pub bg_blit: bool,
    /// when a whole layered frame was last drawn (a change nothing flagged shows within a second)
    whole_at: Option<std::time::Instant>,
    /// How long the scene may go without a whole frame (WHOLE_EVERY; tests widen it so a slow run is not a refresh).
    whole_every: std::time::Duration,
    /// layered frames that redrew only the damaged parts, the ones that drew the whole scene, the ones with nothing to
    /// draw in their buffer, and the pixels of the scissored parts (tests, the log)
    pub partial_frames: u64,
    pub whole_frames: u64,
    pub skipped_frames: u64,
    pub damage_px: u64,
    /// BL749: the damage of the frame last drawn: the rectangles redrawn (empty: nothing changed), None for a whole frame.
    pub last_damage: Option<Vec<Rect>>,
    /// per-layer timing of the layered frames (GL timer queries, read a frame or two later)
    timer: rastertime::RasterTimer,
    /// frames drawn, and of them how many composed the desktop on the CPU again
    pub frames: u64,
    pub base_frames: u64,
    /// OR20: each window's commit last seen by `release_idle` and when it was first seen
    idle: std::collections::HashMap<crate::state::WindowId, (u64, std::time::Instant)>,
    /// how long a window's buffer must go uncommitted before its CPU copy is freed
    release_after: std::time::Duration,
    /// CPU copies freed (tests, the log)
    pub released: u64,
    /// tests: the instant the windows in motion are drawn at (None: now)
    motion_now: Option<std::time::Instant>,
}

/// A window whose buffer has not changed for this long has its CPU copy freed once the GPU holds it.
const RELEASE_AFTER: std::time::Duration = std::time::Duration::from_secs(2);

impl Drop for GpuCompositor {
    fn drop(&mut self) {
        readback::unregister(&self.scene.mirror);
        let _=self.ctx.make_current();
        if let Target::Display(buffers)=&mut self.target {
            for (_,view) in buffers {if let Some(view)=view.take() {self.ctx.release_dmabuf(view);}}
            // BAR-FREEZE (PC5 14 Dec 10:29): the GPU path that kept this frame for screencopy is gone (CG2 fallback, a hotplug,
            // an output rebuild). Kept, it was what every capture returned from then on (capture_screenshot prefers it) while
            // the CPU presented new frames: grim and the usercheck saw the screen frozen at the fallback for 30 minutes.
            forget_last_gpu_frame();
        }
    }
}

impl GpuCompositor {
    /// A GPU path on `ctx` that draws into `target`; fails on a software GL unless `software_ok`, or when the frame does
    /// not fit a texture.
    pub fn new(
        ctx: GlContext,
        target: Target,
        frame: (u32, u32),
        software_ok: bool,
    ) -> anyhow::Result<Self> {
        if ctx.is_software() && !software_ok {
            anyhow::bail!(
                "only a software GL ({}): the CPU path is faster",
                ctx.renderer
            );
        }
        let scene = Scene::new(&ctx.gl)?;
        readback::register(ctx.gl_read.clone(), scene.mirror.clone());
        let timer = rastertime::RasterTimer::new(&ctx.gl);
        if frame.0 > scene.max_texture || frame.1 > scene.max_texture {
            anyhow::bail!(
                "frame {}x{} over the texture limit {}",
                frame.0,
                frame.1,
                scene.max_texture
            );
        }
        Ok(Self {
            ctx,
            scene,
            target,
            target_size: frame,
            scanout_needs_finish: false,
            readback_frames: std::cell::Cell::new(0),
            base: vec![],
            base_sig: None,
            base_for: None,
            base_at: None,
            over_key: None,
            over_frost: false,
            over_seq: None,
            over_rows: 0,
            blur_at: None,
            blurs: 0,
            glass: Default::default(),
            bg_sig: None,
            deco: Default::default(),
            deco_solid: Default::default(),
            deco_pbox: Default::default(),
            deco_add_px: 0,
            uploaded: Default::default(),
            snap_overlay_prev: false,
            ov_snaps: Default::default(),
            ov_rebuilds: 0,
            ov_gpu_refreshes: 0,
            ov_refreshed: Default::default(),
            ov_minis: Default::default(),
            ov_mini_at: Default::default(),
            ov_due: None,
            ov_rows: Default::default(),
            ov_pointer: Default::default(),
            ov_piece_draws: 0,
            client_seq: Default::default(),
            frost: Default::default(),
            imported: Default::default(),
            zero_copy_draws: 0,
            culled: 0,
            deco_px: 0,
            last_bg_px: 0,
            last_cover_px: 0,
            last_opaque: (0, 0),
            imports: 0,
            last_import_error: None,
            opaque: Default::default(),
            layered_frames: 0,
            decos: 0,
            deco_base: Default::default(),
            deco_bands: 0,
            gpu_deco: true,
            deco_mode: true,
            deco_bar: Default::default(),
            scene_built: false,
            prev_items: None,
            prev_bg: Vec::new(),
            blur_under: Default::default(),
            history: Default::default(),
            whole_next: false,
            bg_blit: sankasi_env::var_os("SANKASI_BG_BLIT").is_none_or(|v| v != "0"),
            whole_at: None,
            whole_every: WHOLE_EVERY,
            timer,
            partial_frames: 0,
            whole_frames: 0,
            skipped_frames: 0,
            damage_px: 0,
            last_damage: None,
            frames: 0,
            base_frames: 0,
            idle: Default::default(),
            release_after: RELEASE_AFTER,
            released: 0,
            motion_now: None,
        })
    }

    /// Draw the frame into display buffer `buf` (ignored offscreen). `full` is set when anything else than the
    /// pointer changed; the desktop under an overlay is composed again only when its signature changed.
    pub fn frame(&mut self, state: &CompositorState, full: bool, buf: usize) -> anyhow::Result<()> {
        self.ctx.make_current()?;
        crate::shell::glass::set_dark(crate::shell::SsdLook::for_state(state).dark);
        let s = state.output.buffer_scale().max(1);
        let (pw, ph) = state.output.physical_size;
        if state.output.render_size() != (pw, ph) {
            anyhow::bail!("fractional scale: the CPU path draws");
        }
        // AC3: the AI pointer overlay is a layer of its own over the frame, under the cursor: the GPU keeps drawing the frame
        // while it is up (it used to hand the whole frame to the CPU, 35 ms a frame at 4K)
        let ai = {
            let (lw, _) = state.output.logical_size();
            let k = pw as f32 / lw.max(1) as f32;
            crate::shell::ai_overlay_image(state, pw, ph, k)
        };
        self.scene.set_ai_overlay(
            ai.as_ref()
                .map(|(at, px, w, h)| (*at, px.as_slice(), *w, *h)),
        );
        if layers::layered_ok(state) {
            self.frame_layered(state, s, (pw, ph), buf, full)?;
            self.frames += 1;
            return Ok(());
        }
        note_frame_path(0, if crate::session::idle_lock::is_locked(state) { "not layered: locked" } else if state.overview.is_some() { "not layered: overview" } else { "not layered: a bar of the compositor's own (capture or safe mode)" });
        // windows in motion or the window switcher: the CPU composes the desktop (under the overlay, if any)
        // BL9778: the kept copy of the layered frame is patched by damage from now on: it is dropped (a capture composes on
        // the CPU) and read whole at the next layered frame
        LAST_GPU_FRAME.with(|f| *f.borrow_mut() = None);
        self.bg_sig = None;
        self.blur_under.clear();
        self.prev_items = None;
        self.history.reset();
        self.scene_built = false;
        let ov = overlay(state);
        let sig = base_signature(state, ov);
        // owner PC (Vega 8, 4K): a frame marked dirty with the desktop unchanged composed it on the CPU again (25 ms
        // and a 33 MB upload); now the GPU draws the whole frame from what it has. Once a second of steady activity
        // the CPU composes anyway, so a change the signature does not see shows within a second.
        let fresh = self
            .base_at
            .is_some_and(|t| t.elapsed() < std::time::Duration::from_secs(1));
        let same = sig.is_some() && sig == self.base_sig && ov == self.base_for && fresh;
        // OR20: after clearing the CPU copy post-upload, len() is always 0, so the
        // old length check would force recomposition every frame. Use the GPU layer
        // presence instead: the base texture persists on the GPU even when the CPU
        // buffer is released, so we only recompose when the scene actually changed
        // or the GPU has no base yet (first frame, context loss).
        // BG layer id is 1 (defined as const in frame_layered; reused here for the
        // non-layered path's base texture check).
        let gpu_has_base = self.scene.has_layer(1, pw, ph);
        let need_base = !gpu_has_base || (full && !same) || ov != self.base_for;
        if need_base {
            self.base = crate::shell::compose_physical_except(state, s, ov)?;
            // SC9 diagnostic: validate base pixels before upload. A zero-length or
            // all-zero buffer means compose_physical_except returned nothing, which
            // would cause scene.draw() to bail with "no desktop texture" and produce
            // a blank GPU frame (only clear colour).
            let base_len = self.base.len();
            let expected_len = (pw as usize) * (ph as usize) * 4;
            let base_nonzero = self.base.iter().any(|&b| b != 0);
            tracing::info!(
                target: "gpu_scene",
                base_len,
                expected_len,
                has_content = base_nonzero,
                pw, ph,
                "SC9: base pixels from compose_physical_except before upload"
            );
            if base_len < expected_len {
                tracing::error!(
                    target: "gpu_scene",
                    base_len,
                    expected_len,
                    "SC9: base buffer too small - GPU frame will be blank"
                );
            }
            self.scene
                .upload_base(&self.ctx.gl, &self.base, pw, ph, None)?;
            // SC9 diagnostic: check GL error immediately after base texture upload.
            // On NVIDIA, an invalid texture size or format causes a silent GL error
            // here, and the subsequent draw uses an uninitialised texture (blank frame).
            unsafe {
                let upload_err = self.ctx.gl.get_error();
                if upload_err != glow::NO_ERROR {
                    tracing::error!(
                        target: "gpu_scene",
                        gl_error = format_args!("{upload_err:#x}"),
                        pw, ph,
                        "SC9: GL error after upload_base - GPU frame will be blank"
                    );
                }
            }
            // OR20: release the CPU copy after upload — the GPU texture holds the
            // frame, and the signature gates recomposition. At 4K this reclaims ~32 MB.
            self.base.clear();
            self.base.shrink_to_fit();
            self.base_sig = sig;
            self.base_for = ov;
            self.base_at = Some(std::time::Instant::now());
            self.base_frames += 1;
        }
        let mut place = None;
        if let Some(id) = ov {
            let ss = &state.shell_surfaces[&id];
            let cb = ss.client_pixels.as_ref().expect("overlay has a buffer");
            // the commit's number, not the buffer's address (which the allocator reuses)
            // BL2429: under Reduce Transparency a glass surface is uploaded as its tint at alpha 1.0
            let solid = (state.display_modes.reduced_transparency && crate::shell::glass::is_glass(ss.kind))
                || crate::shell::glass::solid_surface(ss.kind, &ss.namespace);
            let key = (ss.buffer_seq as usize | ((solid as usize) << 62), cb.pixels.len());
            if self.over_key != Some(key) {
                // row 919: only the rows the commit changed, when it follows the one uploaded last
                let rows = (self.over_seq == Some((id, ss.buffer_prev)) && !solid)
                    .then_some(ss.buffer_rows)
                    .flatten();
                let opaque = solid.then(|| crate::shell::glass::opaque_copy(&cb.pixels));
                let shown: &[u8] = opaque.as_deref().unwrap_or(&cb.pixels);
                self.scene
                    .upload_overlay(&self.ctx.gl, shown, cb.width, cb.height, rows)?;
                self.over_rows += rows.map_or(cb.height as u64, |(a, b)| (b - a) as u64);
                self.over_key = Some(key);
                self.over_seq = Some((id, ss.buffer_seq));
                // BL5151/BL5137 (loop41): force_frost() ensures shell surfaces on the
                // GPU overlay path get frost even when their client buffer is fully
                // opaque, matching the shell layer path at line ~2298. Without this,
                // has_translucency() returns false for opaque shell clients and the
                // entire blur pass is skipped, leaving clear glass on the test machine (NVIDIA).
                // BL9956: `glass::frosts` — only the top bar and the dock may show the blurred wallpaper.
                self.over_frost = crate::shell::glass::frosts(ss.kind, &ss.namespace)
                    && (crate::shell::glass::has_translucency(shown)
                        || crate::shell::glass::force_frost(ss.kind, &ss.namespace));
            }
            let b = cb.scale.max(1);
            let rect = Rect {
                x: ss.geometry.x * s as i32,
                y: ss.geometry.y * s as i32,
                width: cb.width * s / b,
                height: cb.height * s / b,
            };
            let mut blur = None;
            // BL1023 (as reopened by BL2496): Reduce transparency skips the backdrop blur (the opaque material); Reduce motion does not: the
            // blur is a still picture, not motion, and depth-text-glass-rev1.md 4.4 bypasses the glass only for Reduce transparency
            if self.over_frost && !state.display_modes.reduced_transparency {
                // CG4: the backdrop is blurred on the GPU, again only when the desktop under it or the place changed
                let clip = clip_to(rect, pw, ph);
                if clip.width > 0 && clip.height > 0 {
                    // BL601: configurable backdrop blur radius from desktop.json glass tokens.
                    // BL716/BL760: the bar and its popovers blur harder (glass::bar_blur_radius()), here on the GPU as on the CPU
                    // BL5137 (loop27/backdrop-blur-strength): apply gpu_blur_boost so the
                    // damage-region base blur also defeats text legibility on real hardware.
                    let base_r = crate::shell::glass_blur_radius_for_output(state);
                    // BL5583: one source of truth: the token's radius through surface_blur_radius, exactly the call the CPU frame makes. The x2
                    // gpu_blur_boost (BL5137) made the GPU frost 83 sigma where the token (and the CPU frame) says 48; the GPU kernel is the same
                    // three-pass half-resolution box blur as the CPU's, so the same radius measures the same sigma.
                    let radius = crate::shell::glass::surface_blur_radius(ss.kind, &ss.namespace, base_r) * s;
                    // BL5151 (loop43): the launcher and other non-top-bar glass surfaces
                    // must use the cached wallpaper backdrop on the GPU overlay path,
                    // matching the shell layer path at line ~2369. Without this, the
                    // overlay path blurs the live framebuffer which shows window content
                    // behind the launcher instead of the frosted wallpaper. Only the top
                    // bar blurs the live frame; everything else uses the cached backdrop.
                    const OVERLAY_DESKTOP_BACKDROP_LAYER: u64 = 15u64 << 56;
                    let use_wp = crate::shell::glass::uses_wallpaper_backdrop(ss.kind, &ss.namespace);
                    if use_wp {
                        if let Some(backdrop) = crate::shell::backdrop_cache::get(pw, ph) {
                            self.scene.upload_layer_tagged(&self.ctx.gl, OVERLAY_DESKTOP_BACKDROP_LAYER, &backdrop, pw, ph, crate::shell::backdrop_cache::tag_of(&backdrop))?;
                            self.scene.blur_layer(&self.ctx.gl, ss.id.0 | (1u64 << 55), OVERLAY_DESKTOP_BACKDROP_LAYER, clip, radius, 0)?;
                            blur = Some(clip);
                        } else {
                            // BL5583: an empty wallpaper cache frosts the uniform fallback fill, as the CPU frame does (BL5151: never the
                            // live window pixels); it used to blur the live frame here, so the two renderers showed different first frames
                            // BL5603: the cached fallback picture, uploaded once (it was rebuilt and uploaded every frame)
                            let solid = crate::shell::backdrop_cache::get_or_fallback(pw, ph, crate::shell::SsdLook::for_state(state).dark);
                            self.scene.upload_layer_tagged(&self.ctx.gl, OVERLAY_DESKTOP_BACKDROP_LAYER, &solid, pw, ph, crate::shell::backdrop_cache::tag_of(&solid))?;
                            self.scene.blur_layer(&self.ctx.gl, ss.id.0 | (1u64 << 55), OVERLAY_DESKTOP_BACKDROP_LAYER, clip, radius, 0)?;
                            blur = Some(clip);
                        }
                    } else {
                        let key = (clip, radius);
                        if need_base || self.blur_at != Some(key) {
                            self.scene.blur_base(&self.ctx.gl, clip, radius)?;
                            self.blur_at = Some(key);
                            self.blurs += 1;
                        }
                        blur = Some(clip);
                    }
                }
            }
            let named = crate::shell::glass::material_of(ss.kind, &ss.namespace);
            let dark = crate::shell::SsdLook::for_state(state).dark;
            let clamp = named.and_then(|n| crate::shell::glass::measure_clamp(state, ss.id.0, rect, &cb.pixels, dark, n, s));
            // BL5095: the chrome (top bar) material keeps its saturation on the GPU overlay path like the
            // CPU frame's prepare_material_backdrop (which saturates every material, chrome included) —
            // the old `bar = named != "chrome"` gate dropped the top bar's 1.7 saturation on the GPU, so
            // the bar read as an opaque navy strip with no wallpaper colour bleed (review 2026-12-09-1722,
            // 01-desktop 1/5: bar saturation 0.60 vs the wallpaper's 0.70, no gain at all).
            let material = named.map(|n| (
                crate::shell::glass::material_saturation(n),
                // BL2495: the Control Centre keeps the lift and the adaptation; the popover, launcher and
                // notification (and chrome) have them only where the tint clamp cannot restore 4.5:1 text
                // contrast by itself
                if !crate::shell::glass::adapts_backdrop(n) && !clamp.is_some_and(|c| c.pull) { None } else { Some(dark) },
            ));
            let noise = named.map_or(0.0, |n| crate::shell::glass::backdrop_noise_amp(n, dark) / 255.0);
            place = Some(scene::OverlayPlace { rect, blur, material, noise, clamp });
        }
        let (at, img, cw, ch) = crate::shell::cursor_image_for(state, s);
        let inputs = SceneInputs {
            size: (pw, ph),
            overlay: place,
            cursor: Some((at, &img, cw, ch)),
            // BL15: night light adjustment for GPU/CPU parity; read from state each frame.
            adjust: state.display_adjust,
        };
        let fb = match &self.target {
            Target::Offscreen(t) => Some(t.fb),
            Target::Display(fbs) => Some(
                fbs.get(buf)
                    .ok_or_else(|| anyhow::anyhow!("no display buffer {buf}"))?
                    .0,
            ),
            // SC9: NVIDIA readback path — draw into the offscreen FBO; the caller copies pixels
            // into the dumb buffer after finish_layers via readback_into().
            Target::Readback { fbo, .. } => Some(*fbo),
        };
        self.scene.draw(&self.ctx.gl, fb, &inputs)?;
        self.frames += 1;
        Ok(())
    }

    /// The next layered frame is drawn whole whatever changed (the performance probe's whole frames).
    /// BL9803: forget what the upload caches say is on the GPU, so the next frame uploads every layer it draws again
    /// (after a `scene::MissingLayer`).
    pub fn forget_uploads(&mut self) {
        self.deco.clear();
        self.deco_solid.clear();
        self.deco_pbox.clear();
        self.deco_base.clear();
        self.deco_bar.clear();
        self.uploaded.clear();
        self.client_seq.clear();
        self.force_whole();
    }

    pub fn force_whole(&mut self) {
        self.whole_next = true;
    }

    /// The things the frame is made of, for the damage diff: (the background's shell surfaces, the rest in drawing order:
    /// the output, the windows, the layer clients above them, the cursor).
    fn scene_items(
        &self,
        state: &CompositorState,
        s: u32,
        (pw, ph): (u32, u32),
        look: &crate::shell::SsdLook,
        order: &[crate::state::WindowId],
        (cursor_at, cursor_px, cw, ch): (Rect, (i32, i32), u32, u32),
        moves: &[motion::MotionDraw],
    ) -> (Vec<damage::Item>, Vec<damage::Item>) {
        use std::hash::{Hash, Hasher};
        let si = s as i32;
        let hash = |f: &dyn Fn(&mut std::collections::hash_map::DefaultHasher)| {
            let mut h = std::collections::hash_map::DefaultHasher::new();
            f(&mut h);
            h.finish()
        };
        let mut items = Vec::new();
        // what changes the whole frame: the output, transparency, a retained motion playing (it changes every frame)
        let motion = !state.retained.entering.is_empty()
            || !state.retained.exiting.is_empty()
            || crate::windows::motion::workspace_slide(state).is_some()
            || crate::windows::motion::theme_fade(state).is_some();
        let nonce = if motion { self.layered_frames + 1 } else { 0 };
        let g = hash(&|h| {
            (pw, ph, s, state.display_modes.reduced_transparency, nonce).hash(h);
        });
        items.push(damage::Item {
            id: 0,
            key: g,
            prev_key: g,
            rect: Rect {
                x: 0,
                y: 0,
                width: pw,
                height: ph,
            },
            part: None,
        });
        for &id in order {
            // a window in motion is its snapshot at the pose of the moment: its rectangle is where the pose is
            if let Some(md) = moves.iter().find(|m| m.window == Some(id)) {
                items.push(damage::Item {
                    id: (1u64 << 56) | id.0,
                    key: md.key,
                    prev_key: md.key,
                    rect: md.rect,
                    part: None,
                });
                continue;
            }
            if state.overview.is_some() && layers::overview_on_gpu() {
                // the overview draws no window it has no thumbnail of
                continue;
            }
            let Some(ws) = state.windows.get(&id).filter(|w| !w.minimized) else {
                continue;
            };
            let (gx, gy) = hosted_origin(ws, state, si);
            let mut rect: Option<Rect> = None;
            if let Some(((ox, oy), (dw, dh))) = self.deco.get(&id).and_then(|d| d.1) {
                rect = Some(Rect {
                    x: gx + ox,
                    y: gy + oy,
                    width: dw,
                    height: dh,
                });
            }
            let mut at = Rect {
                x: gx,
                y: gy,
                width: 0,
                height: 0,
            };
            if let Some(cb) = &ws.client_pixels {
                (at.width, at.height) = client_draw_size(cb, ws.client_dest, s);
                rect = Some(rect.map_or(at, |r| union_clip(r, at)));
            }
            let Some(rect) = rect else { continue };
            let dk = layers::deco_key(ws, s, look);
            let dims = ws
                .client_pixels
                .as_ref()
                .map(|c| (c.width, c.height, c.scale));
            let inode = ws.client_dmabuf.as_ref().map(|d| d.inode);
            // the frosted regions the window declared belong to its key: a change in them redraws it
            let vib: Vec<(i32, i32, u32, u32)> = state
                .vibrancy
                .get(&id)
                .map(|v| v.iter().map(|r| (r.x, r.y, r.width, r.height)).collect())
                .unwrap_or_default();
            let opacity = crate::window_opacity::for_window(state, id).to_bits();
            let modal = crate::portal_sheets::blocked(state, id);
            let key = |seq: u64| hash(&|h| (id.0, dk, seq, inode, dims, gx, gy, &vib, opacity, modal).hash(h));
            items.push(damage::Item {
                id: (1u64 << 56) | id.0,
                key: key(ws.client_seq),
                prev_key: key(ws.client_prev),
                rect,
                // BL9778: with the columns that commit changed (Claude Desktop: 471 px of a 2560 px band)
                part: layers::client_part(ws.client_pixels.as_ref(), ws.client_rows,
                    state.client_cols.get(&id).filter(|(seq, _)| *seq == ws.client_seq).map(|c| c.1), at, s),
            });
            for popup in &ws.popups {
                let Some(cb) = &popup.client_pixels else { continue };
                let Some(rect) = popup.buffer_rect((gx, gy), s) else { continue };
                let key = hash(&|h| (popup.id.0, popup.client_seq,
                    crate::or10::should_exclude_from_capture(ws.protection, false)).hash(h));
                items.push(damage::Item {
                    id: (12u64 << 56) | popup.id.0,
                    key, prev_key: key, rect, part: None,
                });
            }
        }
        // the closing windows still fading, over the windows
        for md in moves.iter().filter(|m| m.window.is_none()) {
            items.push(damage::Item {
                id: (4u64 << 56) | md.layer,
                key: md.key,
                prev_key: md.key,
                rect: md.rect,
                part: None,
            });
        }
        let mut above: Vec<_> = state
            .shell_surfaces
            .values()
            .filter(|ss| ss.visible && ss.client_drawn && ss.layer >= crate::shell::ABOVE_WINDOWS)
            .filter(|ss| ss.client_pixels.is_some() && state.surface_in_view(ss))
            .collect();
        above.sort_by_key(|ss| (ss.layer, ss.id.0));
        for ss in above {
            let cb = ss.client_pixels.as_ref().unwrap();
            let rect = layer_client_rect(ss, cb, s);
            // Blank/nonblank transitions change the shadow outside client damage.
            // Hash coverage into both keys: a transition breaks the partial-damage
            // chain and redraws the complete old/new elevation footprint.
            let covered = crate::shell::glass::has_coverage(&cb.pixels);
            // Live output material changes damage the glass even without a
            // new client commit or wallpaper change.
            let material = (
                crate::shell::glass::surface_blur_radius(ss.kind, &ss.namespace,
                    crate::shell::glass_blur_radius_for_output(state)),
                state.display_modes.reduced_transparency, look.dark,
            );
            let key = |seq: u64| {
                hash(&|h| {
                    (
                        ss.id.0, ss.layer, seq, cb.width, cb.height, cb.scale, rect.x, rect.y, rect.width, rect.height, covered, material,
                    )
                        .hash(h)
                })
            };
            // a glass bar or popover also owns the shadow around it: a change there re-draws that too
            let item_rect = match crate::shell::layer_shadow_for(ss.kind, &ss.namespace, state.windows_dark) {
                Some(l) if !state.display_modes.reduced_transparency => {
                    let reach = crate::shell::shadow_reach(l, s);
                    Rect { x: rect.x - reach, y: rect.y - reach, width: rect.width + 2 * reach as u32, height: rect.height + 2 * reach as u32 }
                }
                _ => rect,
            };
            items.push(damage::Item {
                id: (2u64 << 56) | ss.id.0,
                key: key(ss.buffer_seq),
                prev_key: key(ss.buffer_prev),
                rect: item_rect,
                part: layers::client_part(Some(cb), ss.buffer_rows, ss.buffer_cols, rect, s),
            });
        }
        // AC3: the AI overlay's place (an empty one when it is off, so the items after it keep their index); it changes
        // every frame while it is up (it glides, ripples, fades), so its key is the frame's
        {
            let (lw, _) = state.output.logical_size();
            let k = pw as f32 / lw.max(1) as f32;
            let rect = crate::shell::ai_overlay_rect(state, pw, ph, k).unwrap_or(Rect {
                x: 0,
                y: 0,
                width: 0,
                height: 0,
            });
            let key = if rect.width > 0 {
                self.layered_frames + 1
            } else {
                0
            };
            items.push(damage::Item {
                id: 4u64 << 56,
                key,
                prev_key: key,
                rect,
                part: None,
            });
        }
        // the switcher's place (an empty one when it is closed); its picture changes with the highlight and its slide, so its key is
        // the frame's while it is up
        {
            let rect = crate::shell::switcher::overlay_rect(state, pw, ph, s).unwrap_or(Rect { x: 0, y: 0, width: 0, height: 0 });
            let key = if rect.width > 0 { self.layered_frames + 1 } else { 0 };
            items.push(damage::Item { id: 5u64 << 56, key, prev_key: key, rect, part: None });
        }
        // the snap layouts' and Snap Assist's places likewise (their pictures change with the pointer and their fade-in)
        {
            let reach = crate::shell::shadow_reach(crate::shell::elevation_geometry(3), s);
            let picker = crate::shell::tile_picker::panel_rect(state, s).map(|r| Rect { x: r.x - reach, y: r.y - reach, width: r.width + 2 * reach as u32, height: r.height + 2 * reach as u32 });
            for (id, rect) in [(8u64, picker), (9u64, crate::shell::snap_assist::slot_rect(state, s))] {
                let rect = rect.unwrap_or(Rect { x: 0, y: 0, width: 0, height: 0 });
                let key = if rect.width > 0 { self.layered_frames + 1 } else { 0 };
                items.push(damage::Item { id: id << 56, key, prev_key: key, rect, part: None });
            }
        }
        // BL1254: divider moves, recolours and disappearance damage their old/new
        // pixels independently of a client commit (including ending a split).
        for (id, rect, colour) in crate::shell::tile_picker::divider_lines(state, s) {
            let key = hash(&|h| (rect.x, rect.y, rect.width, rect.height, colour).hash(h));
            items.push(damage::Item {
                id: (14u64 << 56) | id, key, prev_key: key, rect, part: None,
            });
        }
        // BL5091 (review 2026-12-09-1544): the window menu's glass layers are damage items of their own — without
        // them a window repaint under the open menu redraws only the window's damaged rect while the menu's blur reads the
        // framebuffer across that redraw boundary — fresh pixels one side, stale ones the other: the vertical seam.
        items.extend(winmenu_damage_items(state, s, self.layered_frames));
        // BL9946: the HUD pill and the level display likewise. With no item of their own they came and went without damage: over a
        // still desktop the frame asked for them was skipped as unchanged, and nothing showed.
        for (id, rect) in [10u64 << 56, LEVEL_LAYER].into_iter().zip(crate::shell::osd::damage_rects(state, pw, ph, s)) {
            let key = if rect.width > 0 { self.layered_frames + 1 } else { 0 };
            items.push(damage::Item { id, key, prev_key: key, rect, part: None });
        }
        let ck = hash(&|h| (cursor_px, cw, ch, state.busy_cursor_active).hash(h));
        items.push(damage::Item {
            id: 3u64 << 56,
            key: ck,
            prev_key: ck,
            rect: cursor_at,
            part: None,
        });
        (layers::background_items(state, s), items)
    }

    /// The overview's thumbnails for this frame: each window's snapshot (remade when its buffer or frame changed), at the pose of
    /// the moment (`gpu::motion::overview_draws`).
    fn overview_moves(
        ov_snaps: &mut std::collections::HashMap<crate::state::WindowId, ((u64, u64), Rect, std::sync::Arc<crate::windows::motion::Snapshot>)>,
        refreshed: &mut std::collections::HashMap<crate::state::WindowId, std::time::Instant>,
        due: &mut Option<std::time::Instant>,
        state: &CompositorState,
        s: u32,
    ) -> (Vec<motion::MotionDraw>, Vec<crate::state::WindowId>, u64) {
        let mut refresh = Vec::new();
        let mut rebuilt = 0;
        let Some(l) = crate::shell::overview::layout_now(state) else { return (Vec::new(), refresh, rebuilt) };
        let look = crate::shell::SsdLook::for_state(state);
        let mut now = std::collections::HashSet::new();
        for t in &l.thumbs {
            let Some(ws) = state.windows.get(&t.id) else { continue };
            now.insert(t.id);
            let frame = crate::windows::motion::frame_of(ws);
            let revision = (ws.client_seq, crate::window_opacity::for_window(state, t.id).to_bits());
            let current = ov_snaps.get(&t.id).is_some_and(|(q, f, _)| *q == revision && *f == frame);
            let same_frame = ov_snaps.get(&t.id).is_some_and(|(_, f, _)| *f == frame);
            // BL9951: new content at most every OVERVIEW_REFRESH; a commit in between shows when that is over
            if !current && same_frame && put_off(refreshed.get(&t.id), OVERVIEW_REFRESH, due) {
                continue;
            }
            if !current {
                if same_frame {
                    refreshed.insert(t.id, std::time::Instant::now());
                }
                // BL9807 (PC5 14 Dec: the overview drew 6 to 9 frames a second, each ~115 ms, and input waited behind
                // them): a GPU client's new content (the frame the same) is drawn into its thumbnail on the GPU from the
                // buffer already imported, not read back to the CPU (16 MB out of GPU memory per commit) and uploaded again
                let gpu_content = ov_snaps.get(&t.id).is_some_and(|(_, f, _)| *f == frame)
                    && Self::overview_refreshable(state, ws, s);
                if gpu_content {
                    if let Some(e) = ov_snaps.get_mut(&t.id) {
                        e.0 = revision;
                    }
                    refresh.push(t.id);
                } else {
                    let snap = std::sync::Arc::new(crate::windows::motion::snapshot_opacity(ws, s, &look, crate::window_opacity::for_window(state, t.id)));
                    ov_snaps.insert(t.id, (revision, frame, snap));
                    rebuilt += 1;
                }
            }
        }
        ov_snaps.retain(|id, _| now.contains(id));
        refreshed.retain(|id, _| now.contains(id));
        let snaps: std::collections::HashMap<_, _> = ov_snaps.iter().map(|(id, (_, _, a))| (*id, a.clone())).collect();
        let mut draws = motion::overview_draws(state, s, &snaps);
        for d in &mut draws {
            // which content it shows is part of what it is (the frame redraws only what changed)
            if let Some((rev, ..)) = d.window.and_then(|id| ov_snaps.get(&id)) {
                use std::hash::{Hash, Hasher};
                let mut h = std::collections::hash_map::DefaultHasher::new();
                (d.key, rev).hash(&mut h);
                d.key = h.finish();
            }
        }
        (draws, refresh, rebuilt)
    }

    /// BL9951: a content refresh the rate limit put off is due: a frame must be drawn for it though nothing else changed.
    pub fn overview_due(&self) -> bool {
        self.ov_due.is_some_and(|t| std::time::Instant::now() >= t)
    }

    /// BL9951: the strips' small window pictures brought up to date: from the thumbnail's texture, reduced by the GPU, for a window that
    /// has one; on the CPU for the others (another workspace's), which commit seldom while they are hidden.
    #[allow(clippy::type_complexity)]
    fn overview_minis(
        gl: &glow::Context,
        scene: &mut scene::Scene,
        ov_snaps: &std::collections::HashMap<crate::state::WindowId, ((u64, u64), Rect, std::sync::Arc<crate::windows::motion::Snapshot>)>,
        minis: &mut crate::shell::overview::Miniatures,
        made: &mut std::collections::HashMap<crate::state::WindowId, std::time::Instant>,
        due: &mut Option<std::time::Instant>,
        state: &CompositorState,
        s: u32,
        thumbs: &std::collections::HashSet<crate::state::WindowId>,
        moved: Option<&std::time::Instant>,
    ) {
        use std::hash::{Hash, Hasher};
        let look = crate::shell::SsdLook::for_state(state);
        for (id, ws) in state.windows.iter().filter(|(_, w)| !w.minimized) {
            let snap = ov_snaps.get(id).filter(|_| thumbs.contains(id));
            let guarded = crate::or10::should_exclude_from_capture(ws.protection, false);
            let shown = snap.map_or(ws.client_seq, |e| e.0.0);
            let mut h = std::collections::hash_map::DefaultHasher::new();
            let f = crate::windows::motion::frame_of(ws);
            (shown, f.width, f.height, guarded, look.dark, &ws.title, ws.focused, ws.client_pixels.is_some()).hash(&mut h);
            let rev = h.finish();
            let had = minis.get(id).map(|e| e.0);
            if had == Some(rev) {
                continue;
            }
            // (a read back waits for the GPU, and the strip is drawn again: once a second is enough for a picture this small)
            // and none while the pointer moves: a strip drawn again takes a frame or two, and the pointer would stop for them
            if had.is_some() && (put_off(moved, OVERVIEW_POINTER_REST, due) || put_off(made.get(id), OVERVIEW_MINI_REFRESH, due)) {
                continue;
            }
            let reduced = snap.filter(|_| !guarded).and_then(|(_, _, snap)| {
                let pad = snap.pad * s.max(1);
                let (w, h) = (snap.width.checked_sub(2 * pad)?, snap.height.checked_sub(2 * pad)?);
                let k = (OVERVIEW_MINI_PX / w.max(h).max(1) as f32).min(1.0);
                let (dw, dh) = (((w as f32 * k).round() as u32).max(1), ((h as f32 * k).round() as u32).max(1));
                let pixels = scene.reduce_layer(gl, motion::overview_layer(*id), pad, (dw, dh))?;
                Some(crate::state::ClientBufferPixels { width: dw, height: dh, scale: 1, pixels })
            });
            let img = reduced.or_else(|| crate::shell::thumbnail::live_window_image(state, ws, crate::or10::CaptureRequester::Overview, 1));
            minis.insert(*id, (rev, img.map(std::sync::Arc::new)));
            made.insert(*id, std::time::Instant::now());
        }
        minis.retain(|id, _| state.windows.contains_key(id));
        made.retain(|id, _| state.windows.contains_key(id));
    }

    /// BL9807: whether a window's thumbnail content can be drawn on the GPU: a dmabuf or shared-memory pixels, copied one to one
    /// (`snapshot_client_place`), at full opacity, and not a surface kept out of captures (the CPU fills those).
    fn overview_refreshable(state: &CompositorState, ws: &crate::state::WindowState, s: u32) -> bool {
        // (pixels in shared memory are uploaded, their changed rows alone: an X11 app's window, loop 138 on PC5)
        (ws.client_dmabuf.is_some() || ws.client_pixels.as_ref().is_some_and(|c| !c.pixels.is_empty()))
            && !ws.client_released
            && crate::window_opacity::for_window(state, ws.id) >= 1.0
            && !crate::or10::should_exclude_from_capture(ws.protection, false)
            && crate::windows::motion::snapshot_client_place(ws, s).is_some()
    }


    /// The per-layer times (milliseconds) of the frames whose GPU timer queries came in since the last call.
    pub fn take_layer_times(&mut self) -> Vec<rastertime::Sample> {
        self.timer.poll(&self.ctx.gl);
        self.timer.drain()
    }

    /// How the layers are timed (off, GL timer queries, or glFinish by the env flag).
    pub fn layer_timing(&self) -> rastertime::Mode {
        self.timer.mode()
    }

    /// A layer client's GPU blur (layered frames, tests).
    #[cfg(test)]
    pub fn read_layer_blur(&self, id: ShellSurfaceId) -> Option<(Vec<u8>, (u32, u32))> {
        self.scene
            .read_layer_blur(&self.ctx.gl, (2u64 << 56) | id.0)
    }

    /// The GPU blur's half-size image (tests).
    #[cfg(test)]
    pub fn read_blur(&self) -> Option<(Vec<u8>, (u32, u32))> {
        self.scene.read_blur(&self.ctx.gl)
    }

    /// The desktop the CPU composed under the overlay (tests).
    #[cfg(test)]
    pub fn base_pixels(&self) -> &[u8] {
        &self.base
    }

    /// The frame in layers: background, windows (decoration, buffer), layer clients above the windows (frosted over
    /// a GPU blur of what is under them), cursor. The CPU works only for a layer that changed.
    fn frame_layered(
        &mut self,
        state: &CompositorState,
        s: u32,
        size: (u32, u32),
        buf: usize,
        full: bool,
    ) -> anyhow::Result<()> {
        use scene::Blend;
        use std::hash::{Hash, Hasher};
        const BG: u64 = 1;
        const WS_FROM: u64 = 5 << 56;
        const TH_FROM: u64 = 6 << 56;
        let (pw, ph) = size;
        let gl = &self.ctx.gl;
        let (target, view) = match &self.target {
            Target::Offscreen(t) => (Some(t.fb), Some(t.tex)),
            Target::Display(fbs) => {
                let (fb, v) = fbs
                    .get(buf)
                    .ok_or_else(|| anyhow::anyhow!("no display buffer {buf}"))?;
                (Some(*fb), v.as_ref().map(|v| v.tex))
            }
            // SC9: NVIDIA readback path — draw into the offscreen FBO; no texture view available
            // so damage tracking falls through to the whole-frame path and readback_into() copies
            // pixels into the dumb buffer after finish_layers.
            Target::Readback { fbo, .. } => (Some(*fbo), None),
        };
        // straight in the target when it can be read back as a texture (row 919: no full-screen copy at the end)
        // workspace.switch: the new workspace slides over the outgoing picture; that is drawn in the final copy, so the frame is built in
        // its own texture (not straight in the target) while it plays
        let slide = crate::windows::motion::workspace_slide(state);
        let theme_fade = crate::windows::motion::theme_fade(state);
        let direct = if slide.is_some() || theme_fade.is_some() || FORCE_INDIRECT.load(std::sync::atomic::Ordering::Relaxed) { None } else { view.zip(target) };
        // only the pointer moved: the frame built last time with the cursor at its new place
        if !full && self.scene_built && direct.is_none() && slide.is_none() && theme_fade.is_none() {
            let (at, img, cw, ch) = crate::shell::cursor_image_for(state, s);
            self.scene
                .finish_layers(gl, target, size, Some((at, &img, cw, ch)), None, None, &[])?;
            return Ok(());
        }
        let bg_sig = layers::background_signature(state);
        let (at, _, cw, ch) = crate::shell::cursor_image_for(state, s);
        let cursor_at = clip_to(
            Rect {
                x: at.0 - 2,
                y: at.1 - 2,
                width: cw + 4,
                height: ch + 4,
            },
            pw,
            ph,
        );
        // BL4411: the windows' title bar is part of the acrylic pane, not a frosted pane of its own
        let look = crate::window_acrylic::window_look(crate::shell::SsdLook::for_state(state));
        let si = s as i32;
        // Overview search may show thumbnails from hidden workspaces. Its
        // motion snapshots still need the complete global order.
        let order = if state.overview.is_some() && layers::overview_on_gpu() {
            crate::windows::stacking_order(state)
        } else {
            crate::windows::visible_stacking_order(state)
        };
        // windows wholly under opaque windows above them are not drawn, as on the CPU (OR3): a frosted bar is translucent, so
        // drawing them would show a stack of bars through the top one
        let occluded = crate::occlusion::compute_occluded(state);
        // D09: the GPU draws shadows and frames when its shader compiled and the theme's shadows fit it (four layers)
        let gpu_deco = self.gpu_deco
            && self.scene.has_gpu_decoration()
            && look.shadow(true).len() <= 4
            && look.shadow(false).len() <= 4;
        if gpu_deco != self.deco_mode {
            self.deco_mode = gpu_deco;
            self.deco.clear();
            self.deco_solid.clear();
            self.deco_pbox.clear();
            self.deco_base.clear();
            self.deco_bar.clear();
        }
        // the decorations are current before anything is culled by them (a title bar's opaque band hides what is under it)
        for &id in &order {
            if let Some(ws) = state.windows.get(&id).filter(|w| !w.minimized) {
                if gpu_deco {
                    refresh_deco_gpu(
                        gl,
                        &mut self.scene,
                        (
                            &mut self.deco,
                            &mut self.deco_solid,
                            &mut self.deco_pbox,
                            &mut self.decos,
                            &mut self.deco_bar,
                            &mut self.deco_bands,
                        ),
                        &mut self.timer,
                        ws,
                        s,
                        &look,
                    )?;
                    continue;
                }
                refresh_deco(
                    gl,
                    &mut self.scene,
                    (
                        &mut self.deco,
                        &mut self.deco_solid,
                        &mut self.deco_pbox,
                        &mut self.decos,
                        &mut self.deco_base,
                        &mut self.deco_bands,
                    ),
                    &mut self.timer,
                    ws,
                    state,
                    s,
                    &look,
                )?;
            }
        }
        // what changed since the frame before, and what this buffer needs drawn (damage.rs)
        // BL1008: dirty frames already compare every scene item, including
        // window commits and geometry. Only the pointer-only shortcut needs
        // the periodic whole-frame safeguard for changes it did not inspect.
        let stale = !full && self
            .whole_at
            .is_none_or(|t| t.elapsed() >= self.whole_every);
        // the window overview, when it is on the GPU path: every thumbnail is a window snapshot at its pose, and the windows themselves
        // are not drawn (the three window loops below skip them)
        let ov_gpu = state.overview.is_some() && layers::overview_on_gpu();
        let mut ov_refresh: Vec<crate::state::WindowId> = Vec::new();
        let moves = if ov_gpu {
            self.ov_due = None;
            let (moves, refresh, rebuilt) = Self::overview_moves(&mut self.ov_snaps, &mut self.ov_refreshed, &mut self.ov_due, state, s);
            ov_refresh = refresh;
            self.ov_rebuilds += rebuilt;
            moves
        } else {
            self.ov_snaps.clear();
            self.ov_refreshed.clear();
            self.ov_minis.clear();
            self.ov_mini_at.clear();
            self.ov_due = None;
            self.ov_rows.clear();
            crate::shell::overview::warm_scrim(state, (pw, ph), s);
            motion::draws(
                state,
                s,
                self.motion_now.unwrap_or_else(std::time::Instant::now),
            )
        };
        // BL9951: the overview's pictures are brought up to date first, so the frame knows which of its parts changed
        let mut ov_pieces: Vec<(u64, crate::shell::overview::PieceSpec)> = Vec::new();
        let mut ov_scrim = None;
        if ov_gpu {
            motion::upload_snapshots(
                gl,
                &mut self.scene,
                &mut self.uploaded,
                &mut self.timer,
                &moves,
            )?;
            // BL9951: what shared-memory windows changed is added up at every frame: the refresh limit skips commits
            for (id, ws) in state.windows.iter().filter(|(_, w)| w.client_dmabuf.is_none() && w.client_pixels.is_some()) {
                let up = self.uploaded.get(&((1u64 << 56) | (id.0 << 2) | 2)).map_or(0, |u| u.0 as u64);
                self.ov_rows.entry(*id).or_insert(ChangedRows::since(up)).commit(up, ws.client_seq, ws.client_prev, ws.client_rows);
            }
            self.ov_rows.retain(|id, _| state.windows.contains_key(id));
            // BL9807: each refreshed window's imported buffer drawn into its overview thumbnail (between the rounded corners)
            for &id in &ov_refresh {
                let Some(ws) = state.windows.get(&id) else { continue };
                let Some((place, rows)) = crate::windows::motion::snapshot_client_place(ws, s) else { continue };
                let Some(d) = ws.client_dmabuf.as_ref() else {
                    // its pixels are in shared memory: the window's own texture brought up to date, then drawn as a buffer is
                    let (Some(cb), cid) = (ws.client_pixels.as_ref(), (1u64 << 56) | (id.0 << 2) | 2) else { continue };
                    let ck = (ws.client_seq as usize, cb.pixels.len());
                    let have = self.scene.has_layer(cid, cb.width, cb.height);
                    if !have || self.uploaded.get(&cid) != Some(&ck) {
                        let same_size = self.uploaded.get(&cid).is_some_and(|u| u.1 == ck.1);
                        let changed = self.ov_rows.get(&id).and_then(|c| c.rows).filter(|_| have && same_size);
                        let t0 = std::time::Instant::now();
                        self.scene.upload_layer(gl, cid, &cb.pixels, cb.width, cb.height, changed)?;
                        self.timer.add_cpu(rastertime::Layer::UploadCpu, t0.elapsed());
                        self.uploaded.insert(cid, ck);
                        self.ov_rows.insert(id, ChangedRows::since(ws.client_seq));
                        // (the desktop's frame finds these with an upload of its own)
                        self.frost.entry(cid).or_insert_with(|| crate::shell::glass::has_translucency(&cb.pixels));
                        self.glass.entry(cid).or_insert_with(|| crate::window_acrylic::has_glass(&cb.pixels));
                    }
                    let tex = self.scene.layer_texture(cid)?;
                    self.scene.draw_into_layer(gl, motion::overview_layer(id), tex, place, &rows)?;
                    self.ov_gpu_refreshes += 1;
                    continue;
                };
                // a buffer the overview has not seen yet (a client turns two or three): imported here, once
                if !self.imported.contains_key(&d.inode) {
                    match self.ctx.import_dmabuf(d) {
                        Ok(i) => {
                            self.imports += 1;
                            self.imported.insert(d.inode, (i, self.layered_frames));
                        }
                        Err(e) => {
                            // not importable: this thumbnail is made on the CPU, now, as before
                            tracing::warn!(error = %e, "BL9807: a window's dmabuf could not be imported; its overview thumbnail is made by the CPU");
                            let look = crate::shell::SsdLook::for_state(state);
                            let snap = std::sync::Arc::new(crate::windows::motion::snapshot_opacity(ws, s, &look, crate::window_opacity::for_window(state, id)));
                            let layer = motion::overview_layer(id);
                            self.scene.upload_layer(gl, layer, &snap.pixels, snap.width, snap.height, None)?;
                            self.scene.mipmap_layer(gl, layer);
                            self.uploaded.insert(layer, (std::sync::Arc::as_ptr(&snap) as usize, snap.pixels.len()));
                            if let Some(e) = self.ov_snaps.get_mut(&id) {
                                e.2 = snap;
                            }
                            self.ov_rebuilds += 1;
                            continue;
                        }
                    }
                }
                let Some((imp, used)) = self.imported.get_mut(&d.inode) else { continue };
                *used = self.layered_frames;
                let tex = imp.tex;
                self.scene.draw_into_layer(gl, motion::overview_layer(id), tex, place, &rows)?;
                self.ov_gpu_refreshes += 1;
            }
            let thumbs = moves.iter().filter_map(|m| m.window).collect();
            if self.ov_pointer.0 != state.cursor_position {
                self.ov_pointer = (state.cursor_position, Some(std::time::Instant::now()));
            }
            Self::overview_minis(gl, &mut self.scene, &self.ov_snaps, &mut self.ov_minis, &mut self.ov_mini_at, &mut self.ov_due, state, s, &thumbs, self.ov_pointer.1.as_ref());
            // a picture is drawn once, when what it shows changes (they took 136 of the 150 ms of every frame); while the overview zooms, no
            // more of them in one frame than it has time for: the rest come with the next frames, as the labels fade in
            let zooming = crate::shell::overview::animating(state);
            let t0 = std::time::Instant::now();
            for piece in crate::shell::overview::piece_specs(state, pw, ph, s, Some(&self.ov_minis)) {
                use crate::shell::overview::Part;
                let n = match piece.part {
                    Part::Search => 2,
                    Part::Divider => 3,
                    Part::Drag => 4,
                    Part::Plus => 5,
                    Part::Strip(n) => 0x1_0000 + n as u64,
                    Part::Label(n) => 0x2_0000 + n as u64,
                    Part::All | Part::Strips => continue,
                };
                let (lid, r) = ((7u64 << 56) | n, piece.rect);
                let ukey = (piece.key as usize, (r.width * r.height * 4) as usize);
                if self.uploaded.get(&lid) != Some(&ukey) || !self.scene.has_layer(lid, r.width, r.height) {
                    if zooming && t0.elapsed() > OVERVIEW_PIECE_TIME {
                        self.ov_due = Some(t0);
                        continue;
                    }
                    let px = crate::shell::overview::draw_piece(state, &piece, (pw, ph), s, Some(&self.ov_minis));
                    self.scene.upload_layer(gl, lid, &px, r.width, r.height, None)?;
                    self.uploaded.insert(lid, ukey);
                    self.ov_piece_draws += 1;
                }
                ov_pieces.push((lid, piece));
            }
            ov_scrim = crate::shell::overview::scrim_glass_gpu(state, (pw, ph), s);
        }
        let (bg_items, mut items) = self.scene_items(
            state,
            s,
            size,
            &look,
            &order,
            (cursor_at, at, cw, ch),
            &moves,
        );
        if ov_gpu {
            overview_items(&mut items, &ov_pieces, ov_scrim.as_ref().map(|(sig, _, a)| (*sig, *a)), crate::shell::overview::scrim(state), (pw, ph));
        }
        let bg_changed = self.bg_sig != Some(bg_sig) || !self.scene.has_layer(BG, pw, ph);
        let mut bg_damage: Option<Vec<Rect>> = None;
        let forced = std::mem::take(&mut self.whole_next);
        // D09: only the pointer moved (the backend marks every other change dirty, so `full` is false): the cursor's two
        // places are the damage, found without the per-item diff, and the other items stay as the last full diff saw
        // them, so anything that changed without a mark shows at the next one or at the once-a-second whole frame
        let mut pointer_only = false;
        let frame_damage: Option<Vec<Rect>> = 'damage: {
            let (Some(prev), true) = (&self.prev_items, direct.is_some()) else {
                break 'damage None;
            };
            if forced || stale || self.bg_sig.is_none() {
                break 'damage None;
            }
            if !full && !bg_changed {
                let cursor_id = 3u64 << 56;
                let (Some(p), Some(c)) = (
                    prev.last().filter(|i| i.id == cursor_id),
                    items.last().filter(|i| i.id == cursor_id),
                ) else {
                    break 'damage None;
                };
                let mut d = Vec::new();
                if p.key != c.key || p.rect != c.rect {
                    damage::add(&mut d, p.rect);
                    damage::add(&mut d, c.rect);
                }
                pointer_only = true;
                break 'damage Some(d);
            }
            let by_item = damage::diff_by_item(prev, &items);
            let mut d: Vec<Rect> = Vec::new();
            for (_, r) in &by_item {
                damage::add(&mut d, *r);
            }
            // the damage under each item: the background's, then every item before it
            let mut under: Vec<(usize, Rect)> = by_item;
            if bg_changed {
                // the CPU composed the background again: where its surfaces changed, a blur's reach around them
                // BL601: configurable backdrop blur radius from desktop.json glass tokens.
                let pad = crate::shell::glass_blur_radius_for_output(state).max(crate::shell::glass::bar_blur_radius()).max(1) * s;
                let mut b = Vec::new();
                for r in damage::diff(&self.prev_bg, &bg_items) {
                    damage::add(&mut b, damage::clip(damage::grow(r, pad), pw, ph));
                }
                if b.is_empty() {
                    // it changed in a way no surface explains (the output's size or scale)
                    break 'damage None;
                }
                for r in &b {
                    damage::add(&mut d, *r);
                    under.push((0, *r));
                }
                bg_damage = Some(b);
            }
            // a frosted panel is blurred from what lies under it: a change under it reaches all of it
            if !state.display_modes.reduced_transparency {
                for _ in 0..3 {
                    let mut grew = false;
                    for (k, it) in items.iter().enumerate() {
                        if it.id >> 56 != 2 || self.frost.get(&it.id) != Some(&true) {
                            continue;
                        }
                        let region = clip_to(it.rect, pw, ph);
                        // BL601: configurable backdrop blur radius from desktop.json glass tokens.
                        let reach = damage::grow(region, crate::shell::glass_blur_radius_for_output(state).max(crate::shell::glass::bar_blur_radius()).max(1) * s);
                        if under
                            .iter()
                            .any(|(i, r)| *i < k && damage::touches(r, &reach))
                            && !d.iter().any(|r| damage::contains(r, &region))
                        {
                            damage::add(&mut d, region);
                            under.push((k, region));
                            grew = true;
                        }
                    }
                    if !grew {
                        break;
                    }
                }
            }
            Some(d)
        };
        if pointer_only {
            // only the cursor's entry is renewed
            if let (Some(prev), Some(c)) = (self.prev_items.as_mut(), items.into_iter().last()) {
                if let Some(last) = prev.last_mut() {
                    *last = c;
                }
            }
        } else {
            self.prev_items = direct.is_some().then_some(items);
        }
        self.prev_bg = bg_items;
        if direct.is_none() {
            self.history.reset();
        }
        self.last_damage = frame_damage.clone();
        self.history.push(frame_damage);
        let plan = if direct.is_some() {
            self.history.plan(buf, pw, ph)
        } else {
            damage::Plan::Full
        };
        // BL5321 (loop #72 review 2026-12-17-0606: "No distinct destination preview is visible"): the snap
        // destination overlay is no client surface, so the damage diff never sees it change; while a
        // destination is lit, redraw the whole frame so the zone grows in and dissolves on screen (the CPU
        // path paints the same overlay on every frame it composes). A frame where the overlay is no longer
        // lit, right after one that drew it, is drawn in full too: the background then covers the last
        // painted zone instead of leaving it on the output.
        let snap_lit = crate::shell::snap_zone_lit(state);
        let plan = if snap_lit || self.snap_overlay_prev {
            damage::Plan::Full
        } else {
            plan
        };
        self.snap_overlay_prev = snap_lit;
        if plan == damage::Plan::Nothing {
            // this buffer already shows the scene: nothing is drawn, nothing is uploaded
            self.history.drawn(buf);
            self.skipped_frames += 1;
            return Ok(());
        }
        let glass_blur = state.active_theme.colours.glass_blur_radius.max(1) * s;
        let reduced_transparency = state.display_modes.reduced_transparency;
        let shadow_tint = crate::shell::SsdLook::for_state(state).shadow_tint;
        // BL9946: the volume and brightness display; its shadow fades with it
        let level = crate::shell::osd::level_image(state, pw, ph, s);
        let hud = crate::shell::osd::hud_image(state, pw, ph, s);
        let (level_alpha, hud_alpha) = (level.as_ref().map_or(1.0, |l| l.4), hud.as_ref().map_or(1.0, |l| l.4));
        let shadow_alpha = |lid: u64| if lid == LEVEL_LAYER { level_alpha } else if lid == (10u64 << 56) { hud_alpha } else { 1.0 };
        let panels: [Option<(u64, Rect, Vec<u8>, u32, u32, f32, bool)>; 9] = [
            crate::shell::switcher::panel_image(state, pw, ph, s)
                .map(|(r, px, w, h)| (6u64 << 56, r, px, w, h, (crate::shell::switcher::R_PANEL * s as f32).round(), true)),
            crate::shell::tile_picker::panel_image(state, s).map(|(r, px, w, h)| (8u64 << 56, r, px, w, h, 14.0 * s as f32, true)),
            crate::shell::snap_assist::slot_image(state, s).map(|(r, px, w, h)| (9u64 << 56, r, px, w, h, 14.0 * s as f32, false)),
            // BL2351: the HUD pill (a layer of its own, its shadow under it)
            hud.map(|(r, px, w, h, _)| (10u64 << 56, r, px, w, h, r.height as f32 / 2.0, true)),
            level.map(|(r, px, w, h, _)| (LEVEL_LAYER, r, px, w, h, r.height as f32 / 2.0, true)),
            // BL2222: the keyboard window menu, its submenu and the hint pill of a window being moved or resized (popover and HUD materials)
            crate::shell::winmenu::menu_image(state, s).or_else(|| crate::shell::winmenu::desktop_menu_image(state, s)).map(|(r, px, w, h)| (11u64 << 56, r, px, w, h, 10.0 * s as f32, true)),
            crate::shell::winmenu::submenu_image(state, s).or_else(|| crate::shell::winmenu::desktop_submenu_image(state, s)).map(|(r, px, w, h)| (12u64 << 56, r, px, w, h, 10.0 * s as f32, true)),
            crate::shell::winmenu::pill_image(state, s).map(|(r, px, w, h)| (13u64 << 56, r, px, w, h, 8.0 * s as f32, true)),
            // BL2570: the missing-app dialog (popover material, e4)
            crate::shell::errors::dialog_image(state, s).map(|(r, px, w, h)| (16u64 << 56, r, px, w, h, crate::shell::errors::DIALOG_R * s as f32, true)),
        ];
        // BL9946: each panel is drawn whole or not at all: its glass blurs what lies under all of it. A redrawn part that reaches a
        // panel or its shadow takes in all of them; the parts stay apart, so one part holds the whole panel.
        let panel_layers = |lid: u64| crate::shell::elevation_layers_for(if lid == (16u64 << 56) || lid == (6u64 << 56) { 4 } else if lid == (11u64 << 56) || lid == (12u64 << 56) { 2 } else { 3 }, state.windows_dark);
        let panel_reach = |lid: u64, panel: Rect, shadow: bool| {
            let reach = if shadow && !reduced_transparency { crate::shell::shadow_reach(panel_layers(lid), s) } else { 0 };
            clip_to(Rect { x: panel.x - reach, y: panel.y - reach, width: panel.width + 2 * reach as u32, height: panel.height + 2 * reach as u32 }, pw, ph)
        };
        let plan = match plan {
            damage::Plan::Rects(v) => damage::Plan::Rects(damage::take_in(v, &panels.iter().flatten().map(|p| panel_reach(p.0, p.1, p.6)).collect::<Vec<_>>())),
            p => p,
        };
        self.timer.begin_frame(gl);
        if bg_changed {
            let t0 = std::time::Instant::now();
            let px = crate::shell::compose_below(state, s)?;
            self.timer.add_cpu(rastertime::Layer::BaseCpu, t0.elapsed());
            let t0 = std::time::Instant::now();
            // only the rows the background's changed surfaces reach, when the texture is there and only they changed
            let rows = bg_damage
                .filter(|_| self.scene.has_layer(BG, pw, ph))
                .map(|v| {
                    let y0 = v.iter().map(|r| r.y).min().unwrap_or(0).max(0) as u32;
                    let y1 = v
                        .iter()
                        .map(|r| r.y + r.height as i32)
                        .max()
                        .unwrap_or(0)
                        .max(0) as u32;
                    (y0, y1.min(ph))
                });
            self.scene.upload_layer(gl, BG, &px, pw, ph, rows)?;
            self.timer
                .add_cpu(rastertime::Layer::UploadCpu, t0.elapsed());
            self.bg_sig = Some(bg_sig);
            self.base_frames += 1;
        }
        let mut keep: std::collections::HashSet<u64> = [BG].into();
        if let Some(sl) = &slide {
            // the outgoing picture, uploaded once per switch (the same Arc for all its frames)
            let ptr = (std::sync::Arc::as_ptr(&sl.from) as usize, sl.from.0.len());
            if self.uploaded.get(&WS_FROM) != Some(&ptr) || !self.scene.has_layer(WS_FROM, sl.from.1, sl.from.2) {
                self.scene.upload_layer(gl, WS_FROM, &sl.from.0, sl.from.1, sl.from.2, None)?;
                self.uploaded.insert(WS_FROM, ptr);
            }
            keep.insert(WS_FROM);
        }
        if let Some(tf) = &theme_fade {
            let ptr = (std::sync::Arc::as_ptr(&tf.from) as usize, tf.from.0.len());
            if self.uploaded.get(&TH_FROM) != Some(&ptr) || !self.scene.has_layer(TH_FROM, tf.from.1, tf.from.2) {
                self.scene.upload_layer(gl, TH_FROM, &tf.from.0, tf.from.1, tf.from.2, None)?;
                self.uploaded.insert(TH_FROM, ptr);
            }
            keep.insert(TH_FROM);
        }
        if !ov_gpu {
            motion::upload_snapshots(
                gl,
                &mut self.scene,
                &mut self.uploaded,
                &mut self.timer,
                &moves,
            )?;
        }

        keep.extend(moves.iter().map(|m| m.layer));
        match direct {
            Some((tex, fb)) => self.scene.begin_layers_direct(gl, fb, tex, pw, ph),
            None => self.scene.begin_layers(gl, pw, ph)?,
        }
        let passes: Vec<Option<Rect>> = match &plan {
            damage::Plan::Rects(v) => v.iter().copied().map(Some).collect(),
            _ => vec![None],
        };
        let clips: Vec<Rect> = match &plan {
            damage::Plan::Rects(v) => v.clone(),
            _ => Vec::new(),
        };
        if let damage::Plan::Rects(v) = &plan {
            self.partial_frames += 1;
            self.damage_px += v
                .iter()
                .map(|r| r.width as u64 * r.height as u64)
                .sum::<u64>();
        } else {
            self.whole_frames += 1;
            self.whole_at = Some(std::time::Instant::now());
        }
        let whole = Rect {
            x: 0,
            y: 0,
            width: pw,
            height: ph,
        };
        for pass in &passes {
            match *pass {
                Some(part) => self.scene.set_scissor(gl, part),
                None => self.scene.clear_scissor(gl),
            }
            // row 919 (owner PC: 30 fps with one 4K window): what an opaque window covers is not drawn under it. The
            // background goes around the largest opaque window, a decoration around its window's buffer.
            let mut covers: std::collections::HashMap<crate::state::WindowId, Rect> =
                Default::default();
            let mut solid: std::collections::HashMap<crate::state::WindowId, Vec<Rect>> =
                Default::default();
            // the opaque bands of the title bars (frame pixels)
            let mut titles: std::collections::HashMap<crate::state::WindowId, Rect> =
                Default::default();
            for ws in order.iter().filter_map(|id| state.windows.get(id))
                .filter(|w| !ov_gpu && !w.minimized && !state.motion.active.contains_key(&w.id))
            {
                if let Some(Some(r)) = self.deco_solid.get(&ws.id) {
                    titles.insert(ws.id, {
                        let (gx, gy) = hosted_origin(ws, state, si);
                        Rect {
                            x: gx + r.x,
                            y: gy + r.y,
                            ..*r
                        }
                    });
                }
            }
            for ws in order.iter().filter_map(|id| state.windows.get(id))
                .filter(|w| !ov_gpu && !w.minimized && !state.motion.active.contains_key(&w.id))
            {
                let Some(cb) = &ws.client_pixels else {
                    continue;
                };
                let opaque = match &ws.client_dmabuf {
                    Some(d) => d.fourcc == crate::state::FOURCC_XRGB8888,
                    None if ws.client_released => ws.client_opaque,
                    None if !cb.pixels.is_empty() => *self
                        .opaque
                        .entry((ws.client_seq as usize, cb.pixels.len()))
                        .or_insert_with(|| crate::window_opacity::client_is_opaque(ws)),
                    None => false,
                };
                // a window that declared frosted regions (sankasi_vibrancy_v1) has transparent pixels there by contract (the material is
                // drawn under them): it covers nothing, or the background would be left out under it and show black
                let opaque = opaque && !state.vibrancy.contains_key(&ws.id)
                    && crate::window_opacity::for_window(state, ws.id) >= 1.0;
                if opaque {
                    let (width, height) = client_draw_size(cb, ws.client_dest, s);
                    // less the rows of its rounded corners: what shows outside them is drawn
                    let (top, bottom) = crate::ssd::client_radii(ws);
                    let (top, bottom) = (top * s, bottom * s);
                    // the bands the buffer is drawn in (no cut corners in them): opaque to the last pixel
                    let (gx, gy) = hosted_origin(ws, state, s as i32);
                    solid.insert(
                        ws.id,
                        layers::rounded_bands(
                            Rect {
                                x: gx,
                                y: gy,
                                width,
                                height,
                            },
                            (top, bottom),
                        ),
                    );
                    covers.insert(
                        ws.id,
                        Rect {
                            x: gx,
                            y: gy + top as i32,
                            width,
                            height: height.saturating_sub(top + bottom),
                        },
                    );
                }
            }
            self.opaque.retain(|k, _| {
                state.windows.values().any(|w| {
                    w.client_pixels
                        .as_ref()
                        .is_some_and(|c| (w.client_seq as usize, c.pixels.len()) == *k)
                })
            });
            // A frosted title bar reads its entire backdrop, including pixels
            // hidden by a later window. Keep those inputs painted: clipping them
            // leaves old foreground pixels that bleed past the occluder's edge.
            // BL4434: with the window acrylic the pane is the blur's reader: its title bar, and the whole window when its body may be glass
            let blur_inputs: Vec<Rect> = order.iter().filter_map(|id| state.windows.get(id))
                .filter(|ws| !ov_gpu && ws.chrome && !ws.minimized && !occluded.contains(&ws.id)
                    && !state.motion.active.contains_key(&ws.id))
                .filter_map(|ws| if crate::window_acrylic::acrylic_bar(ws) {
                    crate::window_acrylic::blur_input(state, ws)
                } else if !state.display_modes.reduced_transparency && look.bar_alpha < 255 && look.blur_radius > 0 {
                    Some(crate::ssd::titlebar_rect(ws))
                } else {
                    None
                })
                .map(|tb| clip_to(Rect { x: tb.x * si, y: tb.y * si, width: tb.width * s, height: tb.height * s }, pw, ph))
                .filter(|r| r.width > 0 && r.height > 0).collect();
            // The background still skips opaque coverage outside blur inputs.
            let mut holes: Vec<Rect> = covers.values()
                .flat_map(|r| layers::around_all(*r, &blur_inputs)).collect();
            holes.sort_by_key(|r| std::cmp::Reverse(r.width as u64 * r.height as u64));
            self.timer.begin(gl, rastertime::Layer::Background);
            let bg_parts = layers::around_all(whole, &holes);
            self.last_bg_px = bg_parts
                .iter()
                .map(|r| r.width as u64 * r.height as u64)
                .sum();
            self.last_cover_px = (pw as u64 * ph as u64).saturating_sub(self.last_bg_px);
            self.last_opaque = (
                covers.len() as u32,
                state.windows.values().filter(|w| !w.minimized).count() as u32,
            );
            for part in bg_parts {
                if self.bg_blit && direct.is_some() {
                    // D09: the blit is the default; a GL error from it (a driver without the copy) puts the quad back
                    let blitted = self.scene.blit_layer_part(gl, BG, part);
                    let gl_err = unsafe { glow::HasContext::get_error(gl) };
                    if blitted.is_err() || gl_err != glow::NO_ERROR {
                        eprintln!("D09: the background blit failed (gl error {gl_err:#x}); the quad draws it from now on");
                        self.bg_blit = false;
                        self.scene
                            .draw_layer_part(gl, BG, whole, part, Blend::Opaque, size)?;
                    }
                } else {
                    self.scene
                        .draw_layer_part(gl, BG, whole, part, Blend::Opaque, size)?;
                }
            }
            self.timer.end(gl);
            // BL5321: the solid destination bodies under the windows on the GPU path too, as the CPU frame
            // draws them (draw_snap_preview_bodies): a premultiplied layer over the background, so the dragged
            // window sits on its own destination; re-uploaded when the zone, its grow-in progress or the
            // theme's accent changes.
            if let Some((sig, px)) =
                crate::shell::snap_zone_gpu_image(state, pw, ph, s, crate::shell::SnapZonePart::Body)
            {
                let lid = 24u64 << 56;
                let key = (sig as usize, (pw * ph) as usize);
                if self.uploaded.get(&lid) != Some(&key) || !self.scene.has_layer(lid, pw, ph) {
                    self.scene.upload_layer(gl, lid, &px, pw, ph, None)?;
                    self.uploaded.insert(lid, key);
                }
                keep.insert(lid);
                self.timer.begin(gl, rastertime::Layer::Overlay);
                self.scene.draw_layer(gl, lid, whole, Blend::Premul, size)?;
                self.timer.end(gl);
            }
            if ov_gpu {
                // the desktop recedes under the switcher overlay glass of the desktop picture (BL2596), made as the CPU frame makes it
                if let Some((sig, img, alpha)) = ov_scrim.clone() {
                    let lid = 7u64 << 56 | 1;
                    if self.uploaded.get(&lid) != Some(&(sig as usize, (pw * ph) as usize)) || !self.scene.has_layer(lid, pw, ph) {
                        self.scene.upload_layer(gl, lid, &img, pw, ph, None)?;
                        self.uploaded.insert(lid, (sig as usize, (pw * ph) as usize));
                    }
                    keep.insert(lid);
                    self.scene.draw_layer_faded(gl, lid, whole, alpha, size)?;
                } else if let Some(c) = crate::shell::overview::scrim(state) {
                    let lid = 7u64 << 56;
                    if self.uploaded.get(&lid) != Some(&(u32::from_le_bytes(c) as usize, 4)) || !self.scene.has_layer(lid, 1, 1) {
                        self.scene.upload_layer(gl, lid, &c, 1, 1, None)?;
                        self.uploaded.insert(lid, (u32::from_le_bytes(c) as usize, 4));
                    }
                    keep.insert(lid);
                    self.scene.draw_layer(gl, lid, whole, Blend::Premul, size)?;
                }
            }
            // what lies under each layer so far: a layer client's blur is made again only when this changed
            // (the screen area it covers, a hash of what it is) of each item drawn so far: a blur depends only on those
            // that reach its region, so a window elsewhere changing does not blur a panel again
            let mut under: Vec<(Rect, u64)> = Vec::new();
            for (n, &id) in order.iter().enumerate() {
                let Some(ws) = state.windows.get(&id) else {
                    continue;
                };
                if let Some(md) = moves.iter().find(|m| m.window == Some(id)) {
                    // in motion: its snapshot at the pose, not the window; its own textures stay for when it settles
                    let lid = (1u64 << 56) | (id.0 << 2);
                    keep.extend([lid, lid | 1, lid | 2, lid | 3]);
                    self.timer.begin(gl, rastertime::Layer::Client);
                    motion::draw_motion(gl, &mut self.scene, md, s, size)?;
                    self.timer.end(gl);
                    note_frame_path(id.0, "in motion: its snapshot");
                    continue;
                }
                if ov_gpu {
                    // a window the overview does not show (another workspace, filtered out): not drawn; its textures stay
                    let lid = (1u64 << 56) | (id.0 << 2);
                    keep.extend([lid, lid | 1, lid | 2, lid | 3]);
                    continue;
                }
                if ws.minimized || occluded.contains(&id) {
                    note_frame_path(id.0, if ws.minimized { "minimized" } else { "occluded by an opaque window above" });
                    // its decoration textures stay: the cached key says they are current when it is restored (or uncovered)
                    let lid = (1u64 << 56) | (id.0 << 2);
                    keep.extend([lid, lid | 1, lid | 2, lid | 3]);
                    continue;
                }
                // OR20 raster (owner PC, four maximised 4K windows: 24 ms): what the opaque windows above this one cover is
                // not drawn here; a window under a maximised one costs its small strips, not a pass over the screen
                let above_covers: Vec<Rect> = order[n + 1..]
                    .iter()
                    .flat_map(|o| covers.get(o).into_iter().chain(titles.get(o)))
                    .flat_map(|r| layers::around_all(*r, &blur_inputs))
                    .collect();
                // what a buffer's bands may hide under: the covers and the bands of the opaque buffers above
                let above_solid: Vec<Rect> = above_covers
                    .iter()
                    .copied()
                    .chain(
                        order[n + 1..]
                            .iter()
                            .filter_map(|o| solid.get(o))
                            .flatten()
                            .flat_map(|r| layers::around_all(*r, &blur_inputs)),
                    )
                    .collect();
                let lid = (1u64 << 56) | (id.0 << 2);
                let mut item_rect: Option<Rect> = None;
                let (gx, gy) = hosted_origin(ws, state, si);
                let dk = layers::deco_key(ws, s, &look);
                // BL4411: the acrylic pane drawn under the title bar (and the body, when it is translucent): its rect, radii, and whether it
                // includes the body
                let mut acr_pane: Option<(Rect, (u32, u32), bool)> = None;
                if let Some(((ox, oy), (dw, dh))) = self.deco[&id].1 {
                    let r = Rect {
                        x: gx + ox,
                        y: gy + oy,
                        width: dw,
                        height: dh,
                    };
                    item_rect = Some(r);
                    self.timer.begin(gl, rastertime::Layer::Deco);
                    // the pieces of the decoration the opaque parts of the windows above leave (see `deco_pieces`)
                    let (deco_pieces_v, culled_pieces) = deco_pieces(r, covers.get(&id).copied(), &above_covers, size);
                    self.culled += culled_pieces;
                    let mut split_bar = false;
                    if crate::window_acrylic::acrylic_bar(ws) {
                        let tb = crate::ssd::titlebar_rect(ws);
                        let bar = Rect { x: tb.x * si, y: tb.y * si, width: tb.width * s, height: tb.height * s };
                        let body = crate::state::window_pixels(ws)
                            .filter(|cb| crate::window_acrylic::body_wanted(state, ws, &cb.pixels))
                            .map(|cb| {
                                let (bw, bh) = client_draw_size(&cb, ws.client_dest, s);
                                Rect { x: gx, y: gy, width: bw, height: bh }
                            });
                        let pane = body.map_or(bar, |c| Rect { x: bar.x, y: bar.y, width: bar.width, height: ((c.y + c.height as i32) - bar.y).max(0) as u32 });
                        let wr = crate::ssd::window_radius(ws) * s;
                        let radii = (wr, if body.is_some() { crate::ssd::content_radius(ws) * s } else { 0 });
                        if pane.width > 0 && pane.height > 0 && !layers::hidden_by(clip_to(pane, pw, ph), size, &above_covers) {
                            draw_window_acrylic(gl, &mut self.scene, &mut self.timer, &mut self.blurs, state, ws, pane, radii, size, bg_sig, &under)?;
                            keep.insert(acr_blur_id(id));
                            keep.insert(ACR_CLOUD);
                            if gpu_deco {
                                for piece in deco_pieces_v.iter().copied() {
                                    draw_deco_piece_gpu(
                                        gl,
                                        &mut self.scene,
                                        (&self.deco_bar, &self.deco_solid, &mut self.deco_add_px),
                                        ws,
                                        (gx, gy),
                                        lid,
                                        piece,
                                        &look,
                                        s,
                                        size,
                                        DecoPhase::Under,
                                    )?;
                                }
                                split_bar = true;
                            }
                            acr_pane = Some((pane, radii, body.is_some()));
                        }
                    }
                    // a frosted title bar (BL676: bar alpha under 255, a blur radius) lies over the BLURRED desktop, as on the CPU
                    // frame: the decoration's factor and offset images blend the bar over what is in the frame, so the frame under
                    // the bar is made the blurred backdrop first (the blur is not affine, so it cannot live in those images)
                    if ws.chrome
                        && !state.display_modes.reduced_transparency
                        && look.bar_alpha < 255
                        && look.blur_radius > 0
                    {
                        let tb = crate::ssd::titlebar_rect(ws);
                        let bar = Rect { x: tb.x * si, y: tb.y * si, width: tb.width * s, height: tb.height * s };
                        let region = clip_to(bar, pw, ph);
                        if region.width > 0 && region.height > 0 && !layers::hidden_by(region, size, &above_covers) {
                            let vid = (3u64 << 56) | (id.0 << 4) | 15;
                            let mut k = std::collections::hash_map::DefaultHasher::new();
                            (bg_sig, region.x, region.y, region.width, region.height).hash(&mut k);
                            // Under draws this window's own focus shadow/ring
                            // before the blur, so those changes invalidate it too.
                            (layers::deco_parts(ws, s, &look).0, crate::windows::motion::shadow_focus_mix(ws).to_bits()).hash(&mut k);
                            for (ir, ih) in &under {
                                if layers::reaches(*ir, region) {
                                    ih.hash(&mut k);
                                }
                            }
                            // the CPU blurs the frame as it is when it draws the bar: the window's shadow and ring are in it already, so
                            // they are drawn first and the blur reads them (the bar images then go over the frosted backdrop)
                            if gpu_deco {
                                for piece in deco_pieces_v.iter().copied() {
                                    draw_deco_piece_gpu(
                                        gl,
                                        &mut self.scene,
                                        (&self.deco_bar, &self.deco_solid, &mut self.deco_add_px),
                                        ws,
                                        (gx, gy),
                                        lid,
                                        piece,
                                        &look,
                                        s,
                                        size,
                                        DecoPhase::Under,
                                    )?;
                                }
                                split_bar = true;
                            }
                            // the blur is kept for the next frame (retain_layers forgets what is not in `keep`: without this it was made
                            // again every frame)
                            keep.insert(vid);
                            self.timer.begin(gl, rastertime::Layer::Blur);
                            // BL3984: this window's glass by focus state: regular (active) or thin (inactive)
                            let wl = look.for_focus(crate::windows::motion::shadow_focus_mix(ws) >= 0.5);
                            // BL5137 (owner/window-chrome-glass): window chrome (title bars,
                            // tab strips, toolbars, status bars) uses the cached wallpaper-only
                            // backdrop instead of blurring the live frame, so windows behind
                            // are never visible through chrome on the GPU path. Falls back to
                            // live blur when no wallpaper is loaded yet (first frame after boot).
                            const CHROME_BACKDROP_LAYER: u64 = 15u64 << 56;
                            // BL5601: the wallpaper, or the uniform fallback while there is none: never the live scene (the windows behind)
                            let backdrop = crate::shell::backdrop_cache::window_backdrop(pw, ph);
                            self.scene.upload_layer_tagged(gl, CHROME_BACKDROP_LAYER, &backdrop, pw, ph, crate::shell::backdrop_cache::tag_of(&backdrop))?;
                            if self.scene.blur_layer(gl, vid, CHROME_BACKDROP_LAYER, region, wl.blur_radius * s, k.finish())? {
                                self.blurs += 1;
                            }
                            self.timer.begin(gl, rastertime::Layer::Deco);
                            // BL639: the same neutral shell-bar backdrop material
                            // as the CPU, under the sharp decoration texture.
                            // BL2541: the title bar's material has no lift and no adaptation (rev1 2.1), and its grain (rev1 4.1)
                            self.scene.set_vibrancy_noise(crate::shell::glass::backdrop_noise_amp("bar", look.dark) / 255.0);
                            let k_weight = self.deco_bar.get(&id).and_then(|b| b.2).map(|(rel, sz)| {
                                (lid | 1, Rect { x: gx + rel.0, y: gy + rel.1, width: sz.0, height: sz.1 }, wl.bar_alpha as f32 / 255.0)
                            });
                            let k_present = k_weight.is_some();
                            // BL3822: the dark title bar's BL2253 tint clamp (the tint colour at `mix` over the blurred backdrop, under the sharp bar), measured on the
                            // desktop and the windows under the bar as the other glass is
                            // BL4266 ruling: the clamp measures the tint as painted, lifted by the focus lift (as the CPU bar does)
                            // BL5033: the same 40-step reach the CPU bar measures with (ssd_paint titlebar_clamp), not 17: the BL4916
                            // 0.32 tint needs the full +0.40 clamp over a bright backdrop, and the shorter GPU reach left the GPU
                            // frost lighter than the CPU's over a dark desktop (bl639 actual [150,152,153] vs native [101,104,106]).
                            let tb_tint = crate::shell::focus_transition::lifted(wl.bar_top, crate::shell::focus_transition::frame_lift(ws));
                            let tb_clamp = (look.dark && wl.bar_alpha > 0).then(|| {
                                let a = wl.bar_alpha as u32;
                                let px = [(tb_tint[0] as u32 * a / 255) as u8, (tb_tint[1] as u32 * a / 255) as u8, (tb_tint[2] as u32 * a / 255) as u8, wl.bar_alpha];
                                crate::shell::glass::measure_clamp_max(state, vid, bar, &px.repeat(12), look.dark, "bar", s, 40)
                                    .map(|c| crate::shell::glass::titlebar_margin(c, wl.bar_alpha, look.dark))
                            }).flatten();
                            self.scene.draw_vibrancy(
                                gl,
                                vid,
                                region,
                                size,
                                crate::shell::glass::material_saturation("bar"),
                                tb_clamp.map_or([0, 0, 0], |c| c.tint),
                                tb_clamp.map_or(0.0, |c| c.mix),
                                0.0,
                                0,
                                bar,
                                // with K as the weight the bar's own coverage (rounded top corners included) is the cut; without it
                                // (the CPU-made decoration images) the window's corner radius is
                                if k_present { (0, 0) } else { (crate::ssd::window_radius(ws) * s, 0) },
                                // Frost follows shape coverage, independently of tint alpha.
                                // K is normalized by its full material alpha in the shader.
                                if wl.bar_alpha == 0 { 0.0 } else { 1.0 },
                                k_weight,
                            )?;
                        }
                    }
                    // an opaque buffer covers the decoration's middle: only the strips around it (title bar, shadow)
                    {
                        for piece in deco_pieces_v.iter().copied() {
                            self.deco_px += piece.width as u64 * piece.height as u64;
                            if gpu_deco {
                                draw_deco_piece_gpu(
                                    gl,
                                    &mut self.scene,
                                    (&self.deco_bar, &self.deco_solid, &mut self.deco_add_px),
                                    ws,
                                    (gx, gy),
                                    lid,
                                    piece,
                                    &look,
                                    s,
                                    size,
                                    if split_bar { DecoPhase::Bar } else { DecoPhase::All },
                                )?;
                                continue;
                            }
                            let pbox = self.deco_pbox.get(&id).copied().flatten();
                            let band = self.deco_solid.get(&id).copied().flatten();
                            for (sub, pass) in layers::deco_passes(piece, r, pbox, band) {
                                match pass {
                                    layers::DecoPass::Mul => {
                                        self.scene.draw_layer_part(
                                            gl,
                                            lid | 1,
                                            r,
                                            sub,
                                            Blend::Mul,
                                            size,
                                        )?;
                                    }
                                    layers::DecoPass::Replace => {
                                        self.deco_add_px += sub.width as u64 * sub.height as u64;
                                        self.scene.draw_layer_part(
                                            gl,
                                            lid,
                                            r,
                                            sub,
                                            Blend::Opaque,
                                            size,
                                        )?;
                                    }
                                    layers::DecoPass::Both => {
                                        self.deco_add_px += sub.width as u64 * sub.height as u64;
                                        self.scene.draw_layer_part(
                                            gl,
                                            lid | 1,
                                            r,
                                            sub,
                                            Blend::Mul,
                                            size,
                                        )?;
                                        self.scene.draw_layer_part(
                                            gl,
                                            lid,
                                            r,
                                            sub,
                                            Blend::Add,
                                            size,
                                        )?;
                                    }
                                }
                            }
                        }
                    }
                    self.timer.end(gl);
                    keep.insert(lid);
                    keep.insert(lid | 1);
                }
                let radii = {
                    let (t, b) = crate::ssd::client_radii(ws);
                    (t * s, b * s)
                };
                let opacity = crate::window_opacity::for_window(state, id);
                let mut ck = (0, 0);
                // CG3: a dmabuf window: its buffer imported as it is, once per buffer
                let mut drew = false;
                if let (Some(d), Some(cb)) = (&ws.client_dmabuf, &ws.client_pixels) {
                    ck = (std::sync::Arc::as_ptr(d) as usize, d.inode as usize);
                    let frame_no = self.layered_frames;
                    if !self.imported.contains_key(&d.inode) {
                        match self.ctx.import_dmabuf(d) {
                            Ok(i) => {
                                self.imports += 1;
                                self.imported.insert(d.inode, (i, frame_no));
                            }
                            Err(e) => {
                                tracing::warn!(error = %e, "CG3: a window's dmabuf could not be imported; read by the CPU");
                                self.last_import_error = Some(format!("{e:#}"));
                            }
                        }
                    }
                    if let Some((imp, used)) = self.imported.get_mut(&d.inode) {
                        *used = frame_no;
                        let (width, height) = client_draw_size(cb, ws.client_dest, s);
                        let r = Rect { x: gx, y: gy, width, height };
                        let tex = imp.tex;
                        item_rect = Some(item_rect.map_or(r, |a| union_clip(a, r)));
                        if layers::hidden_by(r, size, &above_covers) {
                            self.culled += 1;
                        } else {
                            // its declared frosted regions (a GPU client's sidebar) go under it as for a shared-memory window
                            draw_vibrancy_regions(
                                gl,
                                &mut self.scene,
                                &mut self.timer,
                                &mut self.blurs,
                                state,
                                &look,
                                id,
                                r,
                                radii,
                                size,
                                bg_sig,
                                BG,
                                s,
                            )?;
                            // BL5176 (owner/card-glass-clear-gutters): for windows with
                            // vibrancy card regions, re-draw the BG layer (wallpaper-only)
// ONLY in gutter areas outside declared card regions. Card
                            // regions keep their frosted blur; gutters punch through any
                            // previously-drawn windows behind to show only wallpaper.
                            // BL5151 (loop47): skip when the window has ANY non-card vibrancy
                            // region (popover, chrome, sidebar, body) — gutter BG re-draw
                            // must not overwrite their frost either.
                            // BL10072: no wallpaper between solid cards either
                            let has_non_card_vibrancy = !crate::shell::glass::window_glass() || state.vibrancy.get(&id)
                                .is_some_and(|regions| regions.iter().any(|reg| reg.material != 4));
                            if let Some(regions) = state.vibrancy.get(&id).filter(|_| !has_non_card_vibrancy) {
                                let win_rect = clip_to(r, pw, ph);
                                if win_rect.width > 0 && win_rect.height > 0 {
                                    // BL5176 fix: slab decomposition covers gutters BETWEEN cards,
                                    // not just margins outside the bounding box. Collect scaled card
                                    // rects, gather unique Y edges, then for each horizontal band
                                    // draw BG in every gap between cards (and in bands with no cards).
                                    let mut cards: Vec<(i32, i32, i32, i32)> = Vec::with_capacity(regions.len());
                                    let mut y_edges: Vec<i32> = vec![win_rect.y, win_rect.y + win_rect.height as i32];
                                    for reg in regions {
                                        let rx = r.x + reg.x * s as i32;
                                        let ry = r.y + reg.y * s as i32;
                                        let rw = (reg.width * s) as i32;
                                        let rh = (reg.height * s) as i32;
                                        cards.push((rx, ry, rw, rh));
                                        y_edges.push(ry);
                                        y_edges.push(ry + rh);
                                    }
                                    y_edges.sort();
                                    y_edges.dedup();
                                    for band in y_edges.windows(2) {
                                        let band_top = band[0];
                                        let band_bot = band[1];
                                        if band_bot <= band_top { continue; }
                                        // Collect cards that overlap this vertical band, sorted by X.
                                        let mut spans: Vec<(i32, i32)> = Vec::new();
                                        for &(cx, cy, cw, ch) in &cards {
                                            if cy < band_bot && cy + ch > band_top {
                                                spans.push((cx, cx + cw));
                                            }
                                        }
                                        spans.sort();
                                        // Draw BG in gaps: before first card, between cards, after last card.
                                        let mut cursor = win_rect.x;
                                        let win_right = win_rect.x + win_rect.width as i32;
                                        for &(sx, sx_end) in &spans {
                                            let gap_left = cursor.max(win_rect.x);
                                            let gap_right = sx.min(win_right);
                                            if gap_right > gap_left {
                                                let strip = Rect { x: gap_left, y: band_top, width: (gap_right - gap_left) as u32, height: (band_bot - band_top) as u32 };
                                                let strip = clip_to(strip, pw, ph);
                                                if strip.width > 0 && strip.height > 0 {
                                                    self.scene.draw_layer_part(gl, BG, whole, strip, Blend::Opaque, size)?;
                                                }
                                            }
                                            cursor = cursor.max(sx_end);
                                        }
                                        // Gap after last card (or full band if no cards overlap).
                                        let tail_left = cursor.max(win_rect.x);
                                        if win_right > tail_left {
                                            let strip = Rect { x: tail_left, y: band_top, width: (win_right - tail_left) as u32, height: (band_bot - band_top) as u32 };
                                            let strip = clip_to(strip, pw, ph);
                                            if strip.width > 0 && strip.height > 0 {
                                                self.scene.draw_layer_part(gl, BG, whole, strip, Blend::Opaque, size)?;
                                            }
                                        }
                                    }
                                }
                            }
                            self.timer.begin(gl, rastertime::Layer::Client);
                            self.culled += self.scene.draw_rounded_opacity(
                                &self.ctx.gl,
                                tex,
                                r,
                                radii,
                                size,
                                covers.contains_key(&id) && !state.vibrancy.contains_key(&id),
                                &above_solid,
                                opacity as f32,
                            )? as u64;
                            self.timer.end(gl);
                            self.zero_copy_draws += 1;
                        }
                        drew = true;
                    }
                }
                if !drew {
                    // OR20: a window whose CPU copy was freed has its texture; the pixels are read back only when it has none
                    let resident = ws.client_released && {
                        let (w, h) = ws
                            .client_pixels
                            .as_ref()
                            .map_or((0, 0), |c| (c.width, c.height));
                        ck = (ws.client_seq as usize, (w * h * 4) as usize);
                        self.uploaded.get(&(lid | 2)) == Some(&ck)
                            && self.scene.has_layer(lid | 2, w, h)
                    };
                    let pix = if resident {
                        None
                    } else {
                        crate::state::window_pixels(ws)
                    };
                    let dims = match (&pix, resident, &ws.client_pixels) {
                        (Some(cb), _, _) => Some((cb.width, cb.height, cb.scale)),
                        (None, true, Some(cb)) => Some((cb.width, cb.height, cb.scale)),
                        _ => None,
                    };
                    if let Some((cw, ch, csc)) = dims {
                        if ck == (0, 0) {
                            ck = (
                                ws.client_seq as usize,
                                pix.as_ref().map_or(0, |c| c.pixels.len()),
                            );
                        }
                        let cid = lid | 2;
                        let b = csc.max(1);
                        let (width, height) = ws.client_pixels.as_ref()
                            .map(|cb| client_draw_size(cb, ws.client_dest, s))
                            .unwrap_or((cw * s / b, ch * s / b));
                        let r = Rect { x: gx, y: gy, width, height };
                        item_rect = Some(item_rect.map_or(r, |a| union_clip(a, r)));
                        if layers::hidden_by(r, size, &above_covers) {
                            note_frame_path(id.0, "shm window hidden by covers above");
                            // under an opaque window above: neither uploaded nor drawn now; a texture already there stays (and is
                            // uploaded afresh when the window shows again, its key being older than the commit)
                            self.culled += 1;
                            if self.scene.has_layer(cid, cw, ch) {
                                keep.insert(cid);
                            }
                        } else {
                            if self.uploaded.get(&cid) != Some(&ck)
                                || !self.scene.has_layer(cid, cw, ch)
                            {
                                if let Some(cb) = &pix {
                                    // row 919: only the rows the commit changed, when it follows the one uploaded
                                    let rows = (self.uploaded.get(&cid)
                                        == Some(&(ws.client_prev as usize, cb.pixels.len())))
                                    .then_some(ws.client_rows)
                                    .flatten()
                                    .filter(|_| self.scene.has_layer(cid, cw, ch));
                                    let t0 = std::time::Instant::now();
                                    self.scene.upload_layer(gl, cid, &cb.pixels, cw, ch, rows)?;
                                    self.timer
                                        .add_cpu(rastertime::Layer::UploadCpu, t0.elapsed());
                                    self.uploaded.insert(cid, ck);
                                    // an app surface with semi-transparent pixels is frosted over its backdrop
                                    self.frost.insert(cid, crate::shell::glass::has_translucency(&cb.pixels));
                                    self.glass.insert(cid, crate::window_acrylic::has_glass(&cb.pixels));
                                }
                            }
                            if self.scene.has_layer(cid, cw, ch) {
                                note_frame_path(id.0, "shm window drawn (material pass next)");
                                let tex = self.scene.layer_texture(cid)?;
                                // BL4411: a window with translucent pixels shows the v7 acrylic (or its solid fallback) under them
                                // BL9019: the same rule as the CPU frame and this frame's own title-bar pane (`window_acrylic::body_wanted`): a window
                                // that declares a material-0 region (a sidebar, or org_kde_kwin_blur, BL4413) has the acrylic body under it as well,
                                // and its rim; other windows with declared regions do not. This path left out every window with a declared region, so a
                                // sidebar window without a title bar had no body and no rim on the GPU while the CPU drew both.
                                let blur_behind = state.vibrancy.get(&id).is_some_and(|regions| regions.iter().any(|r| r.material == 0));
                                let acrylic = crate::window_acrylic::enabled()
                                    && opacity >= 1.0
                                    && !covers.contains_key(&id)
                                    && (blur_behind || (!state.vibrancy.contains_key(&id) && self.glass.get(&cid).copied().unwrap_or(false)))
                                    && !ws.fullscreen;
                                if acrylic && !acr_pane.is_some_and(|p| p.2) {
                                    draw_window_acrylic(gl, &mut self.scene, &mut self.timer, &mut self.blurs, state, ws, r, radii, size, bg_sig, &under)?;
                                    keep.insert(acr_blur_id(id));
                                    keep.insert(ACR_CLOUD);
                                }
                                // the window's declared frosted regions (its sidebar): the material under its own pixels
                                draw_vibrancy_regions(
                                    gl,
                                    &mut self.scene,
                                    &mut self.timer,
                                    &mut self.blurs,
                                    state,
                                    &look,
                                    id,
                                    r,
                                    radii,
                                    size,
                                    bg_sig,
                                    BG,
                                    s,
                                )?;
                                // BL5176 (owner/card-glass-clear-gutters): for windows with
                                // vibrancy card regions, re-draw the BG layer (wallpaper-only)
// ONLY in gutter areas outside declared card regions. Card
                                // regions keep their frosted blur; gutters punch through any
                                // previously-drawn windows behind to show only wallpaper.
                                // BL5151 (loop47): skip when the window has ANY non-card vibrancy
                                // region (popover, chrome, sidebar, body) — gutter BG re-draw
                                // must not overwrite their frost either.
                                // BL10072: no wallpaper between solid cards either
                                let has_non_card_vibrancy = !crate::shell::glass::window_glass() || state.vibrancy.get(&id)
                                    .is_some_and(|regions| regions.iter().any(|reg| reg.material != 4));
                                if let Some(regions) = state.vibrancy.get(&id).filter(|_| !has_non_card_vibrancy) {
                                    let win_rect = clip_to(r, pw, ph);
                                    if win_rect.width > 0 && win_rect.height > 0 {
                                        // BL5176 fix: slab decomposition covers gutters BETWEEN cards,
                                        // not just margins outside the bounding box. Collect scaled card
                                        // rects, gather unique Y edges, then for each horizontal band
                                        // draw BG in every gap between cards (and in bands with no cards).
                                        let mut cards: Vec<(i32, i32, i32, i32)> = Vec::with_capacity(regions.len());
                                        let mut y_edges: Vec<i32> = vec![win_rect.y, win_rect.y + win_rect.height as i32];
                                        for reg in regions {
                                            let rx = r.x + reg.x * s as i32;
                                            let ry = r.y + reg.y * s as i32;
                                            let rw = (reg.width * s) as i32;
                                            let rh = (reg.height * s) as i32;
                                            cards.push((rx, ry, rw, rh));
                                            y_edges.push(ry);
                                            y_edges.push(ry + rh);
                                        }
                                        y_edges.sort();
                                        y_edges.dedup();
                                        for band in y_edges.windows(2) {
                                            let band_top = band[0];
                                            let band_bot = band[1];
                                            if band_bot <= band_top { continue; }
                                            // Collect cards that overlap this vertical band, sorted by X.
                                            let mut spans: Vec<(i32, i32)> = Vec::new();
                                            for &(cx, cy, cw, ch) in &cards {
                                                if cy < band_bot && cy + ch > band_top {
                                                    spans.push((cx, cx + cw));
                                                }
                                            }
                                            spans.sort();
                                            // Draw BG in gaps: before first card, between cards, after last card.
                                            let mut cursor = win_rect.x;
                                            let win_right = win_rect.x + win_rect.width as i32;
                                            for &(sx, sx_end) in &spans {
                                                let gap_left = cursor.max(win_rect.x);
                                                let gap_right = sx.min(win_right);
                                                if gap_right > gap_left {
                                                    let strip = Rect { x: gap_left, y: band_top, width: (gap_right - gap_left) as u32, height: (band_bot - band_top) as u32 };
                                                    let strip = clip_to(strip, pw, ph);
                                                    if strip.width > 0 && strip.height > 0 {
                                                        self.scene.draw_layer_part(gl, BG, whole, strip, Blend::Opaque, size)?;
                                                    }
                                                }
                                                cursor = cursor.max(sx_end);
                                            }
                                            // Gap after last card (or full band if no cards overlap).
                                            let tail_left = cursor.max(win_rect.x);
                                            if win_right > tail_left {
                                                let strip = Rect { x: tail_left, y: band_top, width: (win_right - tail_left) as u32, height: (band_bot - band_top) as u32 };
                                                let strip = clip_to(strip, pw, ph);
                                                if strip.width > 0 && strip.height > 0 {
                                                    self.scene.draw_layer_part(gl, BG, whole, strip, Blend::Opaque, size)?;
                                                }
                                            }
                                        }
                                    }
                                }
                                let region = clip_to(r, pw, ph);
                                let frosted = !acrylic && opacity >= 1.0 && !state.display_modes.reduced_transparency
                                    && !covers.contains_key(&id)
                                    && self.frost.get(&cid).copied().unwrap_or(false)
                                    && region.width > 0
                                    && region.height > 0;
                                if frosted {
                                    // what the blur is made from: the background and the items drawn so far that reach its region
                                    let mut k = std::collections::hash_map::DefaultHasher::new();
                                    (bg_sig, region.x, region.y, region.width, region.height).hash(&mut k);
                                    for (ir, ih) in &under {
                                        if layers::reaches(*ir, region) {
                                            ih.hash(&mut k);
                                        }
                                    }
                                    self.timer.begin(gl, rastertime::Layer::Blur);
                                    let radius = state.active_theme.colours.glass_blur_radius.max(1) * s;
                                    // BL5601: a translucent client's frost is made from the wallpaper (or the uniform fallback), never the live scene
                                    const CLIENT_BACKDROP_LAYER: u64 = 17u64 << 56;
                                    let backdrop = crate::shell::backdrop_cache::window_backdrop(pw, ph);
                                    self.scene.upload_layer_tagged(gl, CLIENT_BACKDROP_LAYER, &backdrop, pw, ph, crate::shell::backdrop_cache::tag_of(&backdrop))?;
                                    let mut wk = std::collections::hash_map::DefaultHasher::new();
                                    (bg_sig, region.x, region.y, region.width, region.height, look.dark).hash(&mut wk);
                                    if self.scene.blur_layer(gl, cid, CLIENT_BACKDROP_LAYER, region, radius, wk.finish())? {
                                        self.blurs += 1;
                                    }
                                    self.timer.begin(gl, rastertime::Layer::Glass);
                                    self.scene.draw_glass(gl, cid, r, region, size, 1.0, radii, None, 0.0, None, 0.0, false, 0.0)?;
                                    self.timer.end(gl);
                                } else {
                                    self.timer.begin(gl, rastertime::Layer::Client);
                                    self.scene.draw_rounded_opacity(
                                        gl,
                                        tex,
                                        r,
                                        radii,
                                        size,
                                        covers.contains_key(&id) && !state.vibrancy.contains_key(&id),
                                        &above_solid,
                                        opacity as f32,
                                    )? as u64;
                                    self.timer.end(gl);
                                }
                                // BL5152: suppress the rim on edges shared with an adjacent tiled window so two
                                // side-by-side tiles do not paint a double-rim vertical stroke at screen centre.
                                let (adj_right, adj_left) = if ws.tiled {
                                    crate::windows::tiled_adjacent_edges(state, id)
                                } else {
                                    (false, false)
                                };
                                if acrylic {
                                    // the 1 px bright rim goes over the window's own pixels (the pane's edge, title bar included)
                                    let t = crate::window_acrylic::focus_tokens(look.dark, crate::windows::motion::shadow_focus_mix(ws)); // BL9019: as the CPU rim (BL5237)
                                    let (rr, rad) = acr_pane.filter(|p| p.2).map_or((r, radii), |p| (p.0, p.1));
                                    // BL4415: no rim on a maximized window, nor on a tiled window's edges at the screen's edge
                                    if let Some(g) = crate::window_acrylic::rim_rect_with_adjacency(ws, (rr.x, rr.y, rr.width, rr.height), size, adj_right, adj_left) {
                                        let rr = Rect { x: g.0, y: g.1, width: g.2, height: g.3 };
                                        self.scene.draw_acrylic(gl, None, Rect { x: 0, y: 0, width: 1, height: 1 }, ACR_CLOUD, rr, rad, size, &t, 0.0, true)?;
                                    }
                                } else if crate::window_acrylic::edge_is_rim(ws, &look) {
                                    // BL4438: an opaque body under a glass title bar: the rim is the perimeter, along the bar and down the sides
                                    if let Some(p) = acr_pane {
                                        let t = crate::window_acrylic::focus_tokens(look.dark, crate::windows::motion::shadow_focus_mix(ws)); // BL9019: as the CPU rim (BL5237)
                                        let whole = (p.0.x, p.0.y, p.0.width, ((r.y + r.height as i32) - p.0.y).max(0) as u32);
                                        if let Some(g) = crate::window_acrylic::rim_rect_with_adjacency(ws, whole, size, adj_right, adj_left) {
                                            let rr = Rect { x: g.0, y: g.1, width: g.2, height: g.3 };
                                            self.scene.draw_acrylic(gl, None, Rect { x: 0, y: 0, width: 1, height: 1 }, ACR_CLOUD, rr, (p.1.0, radii.1), size, &t, 0.0, true)?;
                                        }
                                    }
                                }
                                keep.insert(cid);
                            }
                        }
                    }
                }
                // a unified title row: the client's own pixels are the row; the compositor's round buttons are a small layer over its corner
                if crate::ssd::unified(ws) {
                    if let Some((zone, px, bw, bh)) = crate::shell::unified_controls_image(ws, s, &look) {
                        let clid = lid | 3;
                        let mut hh = std::collections::hash_map::DefaultHasher::new();
                        px.hash(&mut hh);
                        let ukey = (hh.finish() as usize, px.len());
                        if self.uploaded.get(&clid) != Some(&ukey) || !self.scene.has_layer(clid, bw, bh) {
                            self.scene.upload_layer(gl, clid, &px, bw, bh, None)?;
                            self.uploaded.insert(clid, ukey);
                        }
                        keep.insert(clid);
                        let rect = Rect { x: gx + (zone.x - ws.geometry.x) * si, y: gy + (zone.y - ws.geometry.y) * si, width: bw, height: bh };
                        self.timer.begin(gl, rastertime::Layer::Overlay);
                        self.scene.draw_layer(gl, clid, rect, Blend::Premul, size)?;
                        self.timer.end(gl);
                    }
                }
                // Real xdg_popup buffers are drawn after their parent, before
                // the next window in stacking order, without window decorations.
                for popup in &ws.popups {
                    if crate::or10::should_exclude_from_capture(ws.protection, false) { continue; }
                    let Some(cb) = &popup.client_pixels else { continue };
                    let cid = (12u64 << 56) | popup.id.0;
                    let key = (popup.client_seq as usize, cb.pixels.len());
                    if self.uploaded.get(&cid) != Some(&key)
                        || !self.scene.has_layer(cid, cb.width, cb.height) {
                        self.scene.upload_layer(gl, cid, &cb.pixels, cb.width, cb.height, None)?;
                        self.uploaded.insert(cid, key);
                    }
                    let rect = Rect {
                        x: gx + (popup.position.0 - popup.window_geometry_offset.0) * si,
                        y: gy + (popup.position.1 - popup.window_geometry_offset.1) * si,
                        width: cb.width * s / cb.scale.max(1),
                        height: cb.height * s / cb.scale.max(1),
                    };
                    self.scene.draw_layer(gl, cid, rect, Blend::Premul, size)?;
                    keep.insert(cid);
                    let mut hash = std::collections::hash_map::DefaultHasher::new();
                    (popup.id.0, popup.client_seq, rect.x, rect.y).hash(&mut hash);
                    under.push((rect, hash.finish()));
                }
                let modal = crate::portal_sheets::blocked(state, id);
                if modal {
                    const DIM_LAYER: u64 = 13u64 << 56;
                    if !self.scene.has_layer(DIM_LAYER, 1, 1) {
                        self.scene.upload_layer(gl, DIM_LAYER, &[0,0,0,crate::portal_sheets::DIM_ALPHA], 1, 1, None)?;
                    }
                    keep.insert(DIM_LAYER);
                    let edge = crate::ssd::edge_rect(ws);
                    let rect = Rect { x: gx + (edge.x-ws.geometry.x)*si,
                        y: gy + (edge.y-ws.geometry.y)*si, width:edge.width*s, height:edge.height*s };
                    let radius = crate::ssd::window_radius(ws)*s;
                    let texture = self.scene.layer_texture(DIM_LAYER)?;
                    self.scene.draw_rounded(gl, texture, rect, (radius,radius), size, false, &above_solid)?;
                }
                if let Some(r) = item_rect {
                    // what a blur under a later panel or title bar reads: the decoration (its shadow reaches far) changes with its own
                    // key, the window's pixels only where the window is: a repaint of the client must not make a bar or panel that
                    // only its shadow reaches blur again
                    let mut h = std::collections::hash_map::DefaultHasher::new();
                    (id.0, dk, gx, gy, modal).hash(&mut h);
                    under.push((r, h.finish()));
                    let client = Rect { x: gx, y: gy, width: ws.geometry.width * s, height: ws.geometry.height * s };
                    let mut h = std::collections::hash_map::DefaultHasher::new();
                    (id.0, ck, gx, gy, modal).hash(&mut h);
                    under.push((client, h.finish()));
                }
            }
            // BL9531: ghost motions (close animations after client exit) must retain
            // their GPU textures for the animation's duration. Without this, retain_layers
            // deletes the texture every frame and re-uploads it next frame; under CPU load
            // the delete/upload race with the GPU pipeline can leave a stale or corrupted
            // ghost image on screen after the client exits mid close-animation.
            for (n, md) in moves.iter().enumerate().filter(|(_, m)| m.window.is_none()) {
                let lid = motion::KIND | (1 << 55) | n as u64;
                keep.insert(lid);
                self.timer.begin(gl, rastertime::Layer::Client);
                motion::draw_motion(gl, &mut self.scene, md, s, size)?;
                self.timer.end(gl);
            }
            if ov_gpu {
                // the overview's strips, search field, labels and rings: small premultiplied images at their places
                for (lid, piece) in &ov_pieces {
                    keep.insert(*lid);
                    self.timer.begin(gl, rastertime::Layer::Overlay);
                    self.scene.draw_layer_faded(gl, *lid, piece.rect, piece.opacity, size)?;
                    self.timer.end(gl);
                }
            }
            // BL1683: the workspace behind the switcher is dimmed by the same scrim as the CPU frame (a stretched one-pixel layer), under the layer clients above the windows
            if state.switcher.as_ref().is_some_and(|sw| !sw.order.is_empty()) {
                let lid = (15u64 << 56) | 1;
                // BL1732: the scrim fades in over 140 ms as on the CPU frame (it was full strength at once), and never covers the top bar
                let fade = crate::shell::switcher::scrim_progress(state, std::time::Instant::now());
                let colour = [0, 0, 0, (crate::shell::switcher::SCRIM_ALPHA as f32 * fade).round() as u8];
                let key = (u32::from_le_bytes(colour) as usize, 4);
                if self.uploaded.get(&lid) != Some(&key) || !self.scene.has_layer(lid, 1, 1) {
                    self.scene.upload_layer(gl, lid, &colour, 1, 1, None)?;
                    self.uploaded.insert(lid, key);
                }
                keep.insert(lid);
                self.timer.begin(gl, rastertime::Layer::Overlay);
                // BL9273 (astra46/alt-tab-scrim-remove): the hard rectangular scrim behind
                // the rounded switcher is removed entirely. The single e4 switcher overlay
                // provides sufficient visual separation without a separate dimming layer.
                // The CPU scrim_workspace_at also returns early (switcher.rs).
                self.timer.end(gl);
            }
            // BL5321: the destinations' frames and label badges above the windows on the GPU path too, as
            // the CPU frame draws them (draw_snap_previews): the same premultiplied layer, above the windows
            // and below the layer-shell surfaces.
            if let Some((sig, px)) =
                crate::shell::snap_zone_gpu_image(state, pw, ph, s, crate::shell::SnapZonePart::Frame)
            {
                let lid = 25u64 << 56;
                let key = (sig as usize, (pw * ph) as usize);
                if self.uploaded.get(&lid) != Some(&key) || !self.scene.has_layer(lid, pw, ph) {
                    self.scene.upload_layer(gl, lid, &px, pw, ph, None)?;
                    self.uploaded.insert(lid, key);
                }
                keep.insert(lid);
                self.timer.begin(gl, rastertime::Layer::Overlay);
                self.scene.draw_layer(gl, lid, whole, Blend::Premul, size)?;
                self.timer.end(gl);
            }
            let mut above: Vec<_> = state
                .shell_surfaces
                .values()
                .filter(|ss| {
                    ss.visible && ss.client_drawn && ss.layer >= crate::shell::ABOVE_WINDOWS
                })
                .filter(|ss| ss.client_pixels.is_some() && state.surface_in_view(ss))
                .collect();
            above.sort_by_key(|ss| (ss.layer, ss.id.0));
            let glass_on = !state.display_modes.reduced_transparency;
            // BL1647: glass over glass nests to two levels; a deeper layer is drawn flat over what is composed
            crate::shell::glass::begin_glass_stack();
            crate::shell::note_glass_windows(state, s);
            for ss in above {
                let cb = ss.client_pixels.as_ref().unwrap();
                // BL5173: diagnose ghost frost rect at top-right (x 1160-1920, y 60-790).
                // Log every above-windows surface that gets frost so the next the test machine capture
                // identifies which namespace/kind/geometry produces the artifact.
                // BL9778: once per surface and rect, and the cheap position test first: it logged a WARN every frame while a
                // toast was up and scanned the whole buffer for translucency each frame to decide it
                let r = layer_client_rect(ss, cb, s);
                if r.x >= 1000 && r.y < 100 && r.width > 500
                    && bl5173_first_report(ss.id.0, (r.x, r.y, r.width, r.height))
                    && crate::shell::glass::is_glass(ss.kind)
                    && (crate::shell::glass::force_frost(ss.kind, &ss.namespace)
                        || crate::shell::glass::has_translucency(&cb.pixels))
                {
                    tracing::warn!(
                        id = ss.id.0,
                        kind = ?ss.kind,
                        namespace = %ss.namespace,
                        x = r.x, y = r.y, w = r.width, h = r.height,
                        buf_w = cb.width, buf_h = cb.height,
                        "BL5173: frosted above-windows surface in ghost rect region"
                    );
                }
                let lid = (2u64 << 56) | ss.id.0;
                // the commit's number, not the buffer's address (which the allocator reuses)
                // BL2429: under Reduce Transparency a glass surface is uploaded as its tint at alpha 1.0
                let solid = state.display_modes.reduced_transparency && crate::shell::glass::is_glass(ss.kind);
                let key = (ss.buffer_seq as usize | ((solid as usize) << 62), cb.pixels.len());
                if self.uploaded.get(&lid) != Some(&key)
                    || !self.scene.has_layer(lid, cb.width, cb.height)
                {
                    // only the rows this commit changed, when it follows the one uploaded last
                    let rows = (self.client_seq.get(&lid) == Some(&ss.buffer_prev) && !solid)
                        .then_some(ss.buffer_rows)
                        .flatten()
                        .filter(|_| self.scene.has_layer(lid, cb.width, cb.height));
                    let opaque = solid.then(|| crate::shell::glass::opaque_copy(&cb.pixels));
                    // BL5590: the Liquid Glass edge is already in the client pixels (liquid_edge_client at commit, shared with the CPU frame);
                    // BL5178's second pass here used a made-up radius (a quarter of the panel's short side) and drew a bright arc inside every panel
                    let decorated: Option<Vec<u8>> = None;
                    let shown: &[u8] = decorated.as_deref()
                        .or(opaque.as_deref())
                        .unwrap_or(&cb.pixels);
                    let t0 = std::time::Instant::now();
                    self.scene
                        .upload_layer(gl, lid, shown, cb.width, cb.height, rows)?;
                    self.timer
                        .add_cpu(rastertime::Layer::UploadCpu, t0.elapsed());
                    self.over_rows += rows.map_or(cb.height as u64, |(a, b)| (b - a) as u64);
                    self.uploaded.insert(lid, key);
                    self.client_seq.insert(lid, ss.buffer_seq);
                    // BL5151/BL5137 (loop40): force_frost() ensures shell surfaces
                    // (launcher, popovers, menus, notifications, Control Centre, window
                    // chrome) always get frost even when their client buffer is fully
                    // opaque. Without this, has_translucency() returns false and the
                    // entire blur pass is skipped, leaving clear glass with sharp
                    // window content visible behind.
// BL5173 (loop43/ghost-frost-rect): a closed panel (notification centre,
                    // control centre) may still commit buffers with valid geometry but fully
                    // transparent content (all alpha=0). force_frost() alone would draw a
                    // ghost frost rectangle over other windows. Require has_coverage() so
                    // that only buffers with at least one visible pixel get frost.
                    // BL9956: `glass::frosts` — only the top bar and the dock may show the blurred wallpaper.
                    self.frost.insert(
                        lid,
                        crate::shell::glass::frosts(ss.kind, &ss.namespace)
                            && (crate::shell::glass::has_translucency(shown)
                                || (crate::shell::glass::has_coverage(shown)
                                    && crate::shell::glass::force_frost(ss.kind, &ss.namespace))),
                    );
                }
                keep.insert(lid);
                let r = layer_client_rect(ss, cb, s);
                let region = clip_to(r, pw, ph);
                let frosted = glass_on && self.frost[&lid] && region.width > 0 && region.height > 0
                    && crate::shell::glass::push_glass_level(r) <= crate::shell::glass::MAX_BLUR_DEPTH;
                if frosted {
                    // what the blur is made from: the background and the items drawn so far that reach its region
                    let mut k = std::collections::hash_map::DefaultHasher::new();
                    (bg_sig, region.x, region.y, region.width, region.height).hash(&mut k);
                    let mut now: Vec<(Rect, u64)> = Vec::new();
                    for (ir, ih) in &under {
                        if layers::reaches(*ir, region) {
                            ih.hash(&mut k);
                            now.push((*ir, *ih));
                        }
                    }
                    // BL1983: what changed under the surface since its last blur: the rectangles of the items that came, went or
                    // changed (None: the background changed, or nothing is known, and the blur is made whole)
                    let changed = self.blur_under.get(&lid).filter(|(sig, _)| *sig == bg_sig).and_then(|(_, before)| {
                        let moved: Vec<Rect> = now.iter().filter(|e| !before.contains(e)).chain(before.iter().filter(|e| !now.contains(e))).map(|e| e.0).collect();
                        moved.into_iter().reduce(damage::bounding)
                    });
                    self.blur_under.insert(lid, (bg_sig, now));
                    self.scene.backdrop_damage = changed.map(|r| vec![r]);
                    self.timer.begin(gl, rastertime::Layer::Blur);
                    // BL5127 (loop33/calendar-frost-gpu-path): non-bar glass surfaces
                    // (popovers, menus, Control Centre) blur the cached heavily-blurred
                    // wallpaper backdrop instead of the live frame, so file dates and other
                    // sharp window content behind them are never readable on real hardware.
                    // The bar itself keeps blurring the live frame (its chrome already uses
                    // the cached backdrop via BL5146's draw_vibrancy path).
                    const DESKTOP_BACKDROP_LAYER: u64 = 14u64 << 56;
                    // BL5151/BL5137 (loop39): use uses_wallpaper_backdrop() instead of
                    // !is_bar so the launcher (which IS a bar material for blur radius)
                    // still routes through the cached wallpaper-only backdrop.
                    let use_wp = crate::shell::glass::uses_wallpaper_backdrop(ss.kind, &ss.namespace);
                    let blurred = if use_wp {
                        if let Some(backdrop) = crate::shell::backdrop_cache::get(pw, ph) {
                            self.scene.upload_layer_tagged(gl, DESKTOP_BACKDROP_LAYER, &backdrop, pw, ph, crate::shell::backdrop_cache::tag_of(&backdrop))?;
                            self.scene.blur_layer(gl, lid, DESKTOP_BACKDROP_LAYER, region,
                                {
                                    let base_r = crate::shell::glass_blur_radius_for_output(state);
                                    crate::shell::glass::surface_blur_radius(ss.kind, &ss.namespace, base_r)
                                } * s,
                                k.finish(),
                            )?
                        } else {
                            // BL5583: the uniform fallback fill, as on the CPU frame (BL5151), not the live scene
                            // BL5603: the cached fallback picture, uploaded once (it was rebuilt and uploaded every frame)
                            let solid = crate::shell::backdrop_cache::get_or_fallback(pw, ph, crate::shell::SsdLook::for_state(state).dark);
                            self.scene.upload_layer_tagged(gl, DESKTOP_BACKDROP_LAYER, &solid, pw, ph, crate::shell::backdrop_cache::tag_of(&solid))?;
                            self.scene.blur_layer(gl, lid, DESKTOP_BACKDROP_LAYER, region,
                                {
                                    let base_r = crate::shell::glass_blur_radius_for_output(state);
                                    crate::shell::glass::surface_blur_radius(ss.kind, &ss.namespace, base_r)
                                } * s,
                                k.finish(),
                            )?
                        }
                    } else {
                        self.scene.blur_scene(gl, lid, region,
                            {
                                let base_r = crate::shell::glass_blur_radius_for_output(state);
                                crate::shell::glass::surface_blur_radius(ss.kind, &ss.namespace, base_r)
                            } * s,
                            k.finish(),
                        )?
                    };
                    self.scene.backdrop_damage = None;
                    if blurred {
                        self.blurs += 1;
                    }
                }
                // Elevation belongs to the floating surface, independently of
                // whether its client pixels need backdrop frost.
                if glass_on {
                    // the bar and its popovers float on e3 / e2 (the CPU frame draws the same, after the backdrop was read)
                    if let Some(layers) = crate::shell::layer_shadow_for(ss.kind, &ss.namespace, state.windows_dark)
                        .filter(|_| self.frost[&lid] || crate::shell::glass::has_coverage(&cb.pixels)) {
                        let reach = crate::shell::shadow_reach(layers, s);
                        let part = clip_to(
                            Rect { x: r.x - reach, y: r.y - reach, width: r.width + 2 * reach as u32, height: r.height + 2 * reach as u32 },
                            pw,
                            ph,
                        );
                        let radius = (crate::shell::layer_corner_radius(ss.kind, &ss.namespace) * s as f64) as f32;
                        let tint = crate::shell::SsdLook::for_state(state).shadow_tint;
                        self.scene.draw_shadow_part(gl, r, radius, layers, tint, s, part, size, 1.0)?;
                    }
                }
                if frosted {
                    self.timer.begin(gl, rastertime::Layer::Glass);
                    let named = crate::shell::glass::material_of(ss.kind, &ss.namespace);
                    let bar = named.is_some_and(|n| n != "chrome");
                    let saturation = named.map_or(1.0, crate::shell::glass::material_saturation);
                    let noise = named.map_or(0.0, |n| crate::shell::glass::backdrop_noise_amp(n, look.dark) / 255.0);
                    // BL2253: the tint clamp, measured on the desktop under the surface (the CPU frame measures the frame so far)
                    let clamp = named.and_then(|n| crate::shell::glass::measure_clamp(state, ss.id.0, r, &cb.pixels, look.dark, n, s));
                    // BL2495: the lift and the adaptation only for the Control Centre, the HUD's kind of material, and where the clamp cannot do it alone
                    // (the Control Centre is the popover material now, `material_of`, so it has neither unless the clamp pulls)
                    let adapt = (named.is_some_and(|n| n != "chrome" && crate::shell::glass::adapts_backdrop(n))
                        || clamp.is_some_and(|c| c.pull))
                    .then_some(look.dark);
                    // BL4082: the level's surface lift, where the lifted tint keeps 4.5:1 text over the desktop under it (as the CPU frame decides)
                    let lift = crate::shell::glass::lift_for(state, ss.id.0, r, &cb.pixels, look.dark, named, s, crate::shell::glass::dark_lift_amount(ss.kind, &ss.namespace, look.dark));
                    let force = crate::shell::glass::force_frost(ss.kind, &ss.namespace);
                    // BL9367 (astra49/desktop-bar-rim): the top bar's 1 px inner rim highlight on the GPU path,
                    // matching the CPU fallback's liquid_rim_light call. The rim uses the material's rim_light
                    // token (bar: white × 0.45 dark / 0.50 light) per liquid-glass.md.
                    // BL5286: through glass::compositor_rim_alpha, which leaves the launcher (its client paints a shaped edge) out
                    let rim_alpha = named.map_or(0.0, |n| crate::shell::glass::compositor_rim_alpha(n, look.dark));
                    self.scene.draw_glass(gl, lid, r, region, size, saturation, (0, 0), adapt, noise, clamp, lift, force, rim_alpha)?;
                } else {
                    // a client's buffer: premultiplied
                    self.timer.begin(gl, rastertime::Layer::Overlay);
                    self.scene.draw_layer(gl, lid, r, Blend::Premul, size)?;
                }
                self.timer.end(gl);
                let mut h = std::collections::hash_map::DefaultHasher::new();
                (ss.id.0, key, r.x, r.y, r.width, r.height,
                    crate::shell::glass::surface_blur_radius(ss.kind, &ss.namespace,
                        crate::shell::glass_blur_radius_for_output(state)),
                    glass_on, look.dark).hash(&mut h);
                under.push((r, h.finish()));
            }
        }
        // the Alt+Tab switcher, the snap layouts and Snap Assist: each a layer of its own over everything, its shadow under it (the
        // switcher's and the picker's) and its glass frosted over what was drawn so far, as the bar's (the same blur and glass pass; the
        // CPU frame blurs the same pixels and draws the same panel). The pictures change with the highlight, the pointer and their
        // fade-in, so they are uploaded for every frame they are up (a fraction of the frame) and the blur is not kept between frames.
        for (lid, panel, px, uw, uh, radius, shadow) in panels.into_iter().flatten() {
            let region = clip_to(panel, pw, ph);
            if region.width == 0 || region.height == 0 {
                continue;
            }
            keep.insert(lid);
            // BL9946 (owner, PC5: the volume and brightness display blinked): the clip was still the last redrawn part's, so a frame
            // that also redrew another part (a window's commit, the pointer) painted what lies under the panel and not the panel
            let reach = panel_reach(lid, panel, shadow);
            match passes.iter().find(|p| p.is_none_or(|part| damage::touches(&part, &reach))) {
                Some(Some(part)) => self.scene.set_scissor(gl, *part),
                Some(None) => self.scene.clear_scissor(gl),
                None => continue,
            }
            self.scene.upload_layer(gl, lid, &px, uw, uh, None)?;
            if reduced_transparency {
                self.timer.begin(gl, rastertime::Layer::Overlay);
                self.scene.draw_layer(gl, lid, panel, Blend::Premul, size)?;
                self.timer.end(gl);
                continue;
            }
            // BL9337 (astra48/alt-tab-scrim): the switcher wears its e4 shadow on the GPU path as on the CPU frame (draw_at, BL3817).
            // BL4076 had dropped it here because the glass was then drawn without corners (a square fringe); the glass pass now clips
            // to R_PANEL and the shadow is the rounded-rect shadow at the same radius, so nothing rectangular shows behind the panel.
            if shadow {
                // BL5091: the window menu wears the lighter e2 shadow of the status popovers, matching the CPU panel draw
                let layers = panel_layers(lid);
                let part = reach;
                self.scene.draw_shadow_part(gl, panel, radius, layers, shadow_tint, s, part, size, shadow_alpha(lid))?;
            }
            // the on-screen displays are solid (owner, 15 Dec 2026): no glass under them
            if lid == (10u64 << 56) || lid == LEVEL_LAYER {
                self.timer.begin(gl, rastertime::Layer::Overlay);
                self.scene.draw_layer(gl, lid, panel, Blend::Premul, size)?;
                self.timer.end(gl);
                continue;
            }
            let mut k = std::collections::hash_map::DefaultHasher::new();
            (bg_sig, region.x, region.y, region.width, region.height, self.layered_frames).hash(&mut k);
            self.timer.begin(gl, rastertime::Layer::Blur);
            // BL9956 (owner/no-glass-menus-and-bodies): the window menu, its submenu, the missing-app dialog and the tile picker
            // draw a solid central material body with their own hairline (winmenu.rs, errors.rs, tile_picker.rs), so the GPU frame
            // blurs nothing under them and draws them as ordinary layers; the Alt+Tab switcher and the hint pill keep their glass.
            let solid_body = lid == (11u64 << 56) || lid == (12u64 << 56) || lid == (16u64 << 56);
            if solid_body {
                self.timer.begin(gl, rastertime::Layer::Overlay);
                self.scene.draw_layer(gl, lid, panel, Blend::Premul, size)?;
                self.timer.end(gl);
                continue;
            }
            let panel_blur = if lid == (6u64 << 56) {
                crate::shell::switcher::blur_radius(state) * s
            } else if lid == (13u64 << 56) {
                crate::shell::glass::material_blur("hud") * s
            } else if lid == (11u64 << 56) || lid == (12u64 << 56) || lid == (16u64 << 56) {
                crate::shell::glass::popover_frost_blur() * s
            } else { glass_blur };
            if self.scene.blur_scene(gl, lid, region, panel_blur, k.finish())? {
                self.blurs += 1;
            }
            self.timer.begin(gl, rastertime::Layer::Glass);
            // the switcher's own material (depth-text-glass.md section 4.1): its saturation and grain over the backdrop
            let (sat, noise) = if lid == (6u64 << 56) {
                (crate::shell::glass::material_saturation("switcher"), crate::shell::glass::backdrop_noise_amp("switcher", look.dark) / 255.0)
            } else if lid == (13u64 << 56) {
                (crate::shell::glass::material_saturation("hud"), crate::shell::glass::backdrop_noise_amp("hud", look.dark) / 255.0)
            } else if lid == (11u64 << 56) || lid == (12u64 << 56) || lid == (16u64 << 56) {
                (crate::shell::glass::material_saturation("popover"), crate::shell::glass::backdrop_noise_amp("popover", look.dark) / 255.0)
            } else { (1.0, 0.0) };
            // BL4076: pass the panel's corner radius so the GPU glass shader clips to the
            // rounded rect. Passing (0, 0) drew a rectangular glass surface outside the 18 px
            // panel radius, producing the visible square fringe reported by design defect-hunt.
            let corners = if lid == (6u64 << 56) {
                let r = (crate::shell::switcher::R_PANEL * s as f32).round() as u32;
                (r, r)
            } else {
                (0, 0)
            };
            self.scene.draw_glass(gl, lid, panel, region, size, sat, corners, None, noise, None, 0.0, false, 0.0)?;
            self.timer.end(gl);
        }
        // BL2568: the disk-full banner: opaque, no glass, over everything below the popovers
        if let Some((r, px, uw, uh)) = crate::shell::errors::banner_image(state, s) {
            let lid = 15u64 << 56;
            self.scene.upload_layer(gl, lid, &px, uw, uh, None)?;
            keep.insert(lid);
            self.timer.begin(gl, rastertime::Layer::Overlay);
            for pass in &passes {
                match *pass {
                    Some(part) => self.scene.set_scissor(gl, part),
                    None => self.scene.clear_scissor(gl),
                }
                self.scene.draw_layer(gl, lid, r, Blend::Premul, size)?;
            }
            self.timer.end(gl);
        }
        // BL2222: the accent outline of a window being moved or resized from the keyboard menu: solid, over its frame, no glass
        if let Some((r, px, uw, uh)) = crate::shell::winmenu::outline_image(state, s) {
            let lid = 14u64 << 56;
            self.scene.upload_layer(gl, lid, &px, uw, uh, None)?;
            keep.insert(lid);
            self.timer.begin(gl, rastertime::Layer::Overlay);
            for pass in &passes {
                match *pass {
                    Some(part) => self.scene.set_scissor(gl, part),
                    None => self.scene.clear_scissor(gl),
                }
                self.scene.draw_layer(gl, lid, r, Blend::Premul, size)?;
            }
            self.timer.end(gl);
        }
        // BL1254: the native layered path needs the same strong seam as CPU
        // composition. Stretch a one-pixel straight-alpha texture, not a full
        // screen overlay, and retain it only while the split is visible.
        for (id, rect, colour) in crate::shell::tile_picker::divider_lines(state, s) {
            let lid = (14u64 << 56) | id;
            let key = (u32::from_le_bytes(colour) as usize, 4);
            if self.uploaded.get(&lid) != Some(&key) || !self.scene.has_layer(lid, 1, 1) {
                self.scene.upload_layer(gl, lid, &colour, 1, 1, None)?;
                self.uploaded.insert(lid, key);
            }
            keep.insert(lid);
            self.timer.begin(gl, rastertime::Layer::Overlay);
            for pass in &passes {
                match *pass {
                    Some(part) => self.scene.set_scissor(gl, part),
                    None => self.scene.clear_scissor(gl),
                }
                self.scene.draw_layer(gl, lid, rect, Blend::Over, size)?;
            }
            self.timer.end(gl);
        }
        for w in state.windows.values().filter(|w| w.client_released) {
            keep.insert(readback::window_layer(w.id));
        }
        // BL9803 (PC5 14 Dec 13:08: "no texture for layer 0x100000400000021" turned the GPU off for the session): a window
        // that still exists keeps its textures whatever path this frame took for it (a frame without its decoration
        // placement dropped the decoration's K while `deco` still said it was uploaded, and it was never uploaded again);
        // only a closed window's go
        for id in state.windows.keys() {
            let lid = (1u64 << 56) | (id.0 << 2);
            keep.extend([lid, lid | 1, lid | 2, lid | 3]);
        }
        self.scene.retain_layers(gl, &keep);
        // CG3: imports of buffers no window showed for 120 frames go (a client keeps two or three in turn)
        let now = self.layered_frames;
        let stale: Vec<u64> = self
            .imported
            .iter()
            .filter(|(_, (_, u))| now.saturating_sub(*u) > 120)
            .map(|(k, _)| *k)
            .collect();
        for k in stale {
            if let Some((i, _)) = self.imported.remove(&k) {
                self.ctx.release_dmabuf(i);
            }
        }
        self.deco.retain(|id, _| state.windows.contains_key(id));
        self.deco_solid
            .retain(|id, _| state.windows.contains_key(id));
        self.deco_pbox
            .retain(|id, _| state.windows.contains_key(id));
        self.deco_bar.retain(|id, _| state.windows.contains_key(id));
        self.uploaded.retain(|k, _| keep.contains(k));
        let (at, img, cw, ch) = crate::shell::cursor_image_for(state, s);
        self.timer.begin(gl, rastertime::Layer::Cursor);
        if direct.is_some() {
            // the cursor goes on top inside each redrawn part (all of the frame when it was drawn whole)
            let on: Vec<Rect> = clips
                .iter()
                .map(|c| {
                    let x0 = c.x.max(cursor_at.x);
                    let y0 = c.y.max(cursor_at.y);
                    let x1 = (c.x + c.width as i32).min(cursor_at.x + cursor_at.width as i32);
                    let y1 = (c.y + c.height as i32).min(cursor_at.y + cursor_at.height as i32);
                    Rect {
                        x: x0,
                        y: y0,
                        width: (x1 - x0).max(0) as u32,
                        height: (y1 - y0).max(0) as u32,
                    }
                })
                .filter(|r| r.width > 0 && r.height > 0)
                .collect();
            if clips.is_empty() || !on.is_empty() {
                self.scene
                    .finish_direct(gl, Some((at, &img, cw, ch)), &on)?;
            } else {
                self.scene.finish_direct(gl, None, &[])?;
            }
            self.history.drawn(buf);
            // BL4417 diagnosis: SANKASI_GPU_DUMP=/dir writes the frame just built in the display buffer (ppm, at most 40 of them, the plan in the name)
            if let Some(dir) = sankasi_env::var_os("SANKASI_GPU_DUMP") {
                if let Target::Display(v) = &self.target {
                    if let Some((fb, _)) = v.get(buf) {
                        self.dump_display_frame(std::path::Path::new(&dir), *fb, (pw, ph), &plan);
                    }
                }
            }
        } else {
            let fade_arg = theme_fade.as_ref().map(|tf| (TH_FROM, tf.alpha_old as f32));
            let slide_arg = slide.as_ref().map(|sl| (WS_FROM, (sl.offset_frac * pw as f64) as f32, sl.alpha as f32));
            // BL1639: the frames of the stationary windows, kept out of the slide
            let keep: Vec<Rect> = if slide.is_some() {
                crate::windows::collection::stationary_frames(state)
                    .into_iter()
                    .filter_map(|(x, y, w, h)| {
                        let (x0, y0) = (x.max(0), y.max(0));
                        let (x1, y1) = ((x + w as i32).min(pw as i32), (y + h as i32).min(ph as i32));
                        (x1 > x0 && y1 > y0).then(|| Rect { x: x0, y: y0, width: (x1 - x0) as u32, height: (y1 - y0) as u32 })
                    })
                    .collect()
            } else {
                Vec::new()
            };
            self.scene
                .finish_layers(gl, target, size, Some((at, &img, cw, ch)), slide_arg, fade_arg, &keep)?;
            self.scene_built = true;
        }
        // BL5151/BL5137 (loop42): store the GPU-composited frame so screencopy
        // (grim/wlr-screencopy) can return the actual scanout content including
        // vibrancy blur. On the test machine (NVIDIA GBM/EGL Display target), screencopy was
        // re-rendering via CPU which produced no frost even though the GPU log
        // proved blur runs on the scanout. read_display reads back the just-
        // finished framebuffer; this is a one-time glReadPixels per frame that
        // only fires when the compositor is actively presenting.
        // BL9778: only what this frame drew is read back into the kept copy (PC5: the whole 2560 x 1600 frame was read
        // every frame, 16 MB and 9 % of the compositor's CPU, while Claude changed 139k pixels); the whole frame when it
        // was drawn whole or the copy is missing
        if matches!(&self.target, Target::Display(_)) {
            let rects = match &plan {
                damage::Plan::Rects(v) => Some(v.as_slice()),
                _ => None,
            };
            LAST_GPU_FRAME.with(|f| {
                let mut g = f.borrow_mut();
                let patched = match (g.as_mut().filter(|(fw, fh, px)| (*fw, *fh) == (pw, ph) && px.len() == pw as usize * ph as usize * 4), rects) {
                    (Some((_, _, px)), Some(rects)) => self.read_display_rects(buf, rects, px),
                    _ => false,
                };
                if !patched {
                    *g = self.read_display(buf).map(|px| (pw, ph, px));
                }
            });
        }
        self.timer.end_frame(gl);
        self.layered_frames += 1;
        Ok(())
    }

    /// OR20: free the CPU copy of every window whose buffer has gone `release_after` without a commit, once the GPU holds
    /// it (uploaded now when it is not, a window hidden under others included): the texture is what the screen shows, and
    /// a CPU reader gets the pixels back from it (`state::window_pixels`). Only where the GPU path draws every frame
    /// itself; dmabuf windows have no copy to free. Returns the number freed.
    pub fn release_idle(&mut self, state: &mut CompositorState, now: std::time::Instant) -> usize {
        if !layers::layered_ok(state) || state.output.render_size() != state.output.physical_size {
            return 0;
        }
        self.idle.retain(|id, _| state.windows.contains_key(id));
        let mut freed = 0;
        let gl = &self.ctx.gl;
        for ws in state.windows.values_mut() {
            let Some(cb) = ws.client_pixels.as_mut() else {
                continue;
            };
            if ws.client_released || ws.client_dmabuf.is_some() || cb.width == 0 || cb.height == 0 {
                continue;
            }
            let len = (cb.width as usize) * (cb.height as usize) * 4;
            if cb.pixels.len() != len {
                continue;
            }
            let seen = self.idle.entry(ws.id).or_insert((ws.client_seq, now));
            if seen.0 != ws.client_seq {
                *seen = (ws.client_seq, now);
            }
            if now.saturating_duration_since(seen.1) < self.release_after {
                continue;
            }
            let cid = readback::window_layer(ws.id);
            let key = (ws.client_seq as usize, len);
            if (self.uploaded.get(&cid) != Some(&key)
                || !self.scene.has_layer(cid, cb.width, cb.height))
                && self
                    .scene
                    .upload_layer(gl, cid, &cb.pixels, cb.width, cb.height, None)
                    .is_err()
            {
                continue;
            }
            self.uploaded.insert(cid, key);
            ws.client_opaque = cb.pixels.chunks_exact(4).all(|pixel| pixel[3] == 255);
            cb.pixels = Vec::new();
            ws.client_released = true;
            freed += 1;
        }
        self.released += freed as u64;
        freed
    }

    /// Give every window its CPU copy back (read from the textures): before the CPU draws windows (motion, the switcher,
    /// a capture's frames) or when the GPU path is going away. Returns the number restored.
    pub fn restore_all(&mut self, state: &mut CompositorState) -> usize {
        self.idle.clear();
        let mut n = 0;
        for ws in state.windows.values_mut().filter(|w| w.client_released) {
            if !crate::state::restore_pixels(ws) {
                tracing::warn!(
                    window = ws.id.0,
                    "OR20: a freed window's pixels could not be read back"
                );
            }
            n += 1;
        }
        n
    }

    /// Draw the windows in motion as they are at `t` (tests).
    #[cfg(test)]
    pub fn pin_motion_clock(&mut self, t: std::time::Instant) {
        self.motion_now = Some(t);
    }

    /// How long a window must go uncommitted before its CPU copy is freed (tests).
    #[cfg(test)]
    pub fn set_release_after(&mut self, d: std::time::Duration) {
        self.release_after = d;
    }

    /// BL4417 diagnosis: write the display buffer behind `fb` as a ppm (what the GPU really drew there, as read back from the hardware).
    fn dump_display_frame(&self, dir: &std::path::Path, fb: glow::Framebuffer, size: (u32, u32), plan: &damage::Plan) {
        static N: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
        let n = N.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        if n >= 40 {
            return;
        }
        let (w, h) = size;
        let mut px = vec![0u8; (w * h * 4) as usize];
        unsafe {
            let gl = &self.ctx.gl;
            gl.bind_framebuffer(glow::FRAMEBUFFER, Some(fb));
            gl.pixel_store_i32(glow::PACK_ALIGNMENT, 1);
            gl.read_pixels(0, 0, w as i32, h as i32, glow::RGBA, glow::UNSIGNED_BYTE, glow::PixelPackData::Slice(Some(&mut px[..])));
            gl.bind_framebuffer(glow::FRAMEBUFFER, None);
        }
        let kind = match plan {
            damage::Plan::Full => "full".to_string(),
            damage::Plan::Nothing => "nothing".to_string(),
            damage::Plan::Rects(v) => format!("rects{}", v.len()),
        };
        let _ = std::fs::create_dir_all(dir);
        // GL reads bottom-up: write the rows top-down
        let mut out = Vec::with_capacity((w * h * 3) as usize + 32);
        out.extend_from_slice(format!("P6\n{w} {h}\n255\n").as_bytes());
        for y in (0..h).rev() {
            for x in 0..w {
                let i = ((y * w + x) * 4) as usize;
                out.extend_from_slice(&px[i..i + 3]);
            }
        }
        let _ = std::fs::write(dir.join(format!("frame-{n:03}-{kind}.ppm")), out);
    }

    /// The offscreen target's pixels (tests, the headless check).
    pub fn read_offscreen(&self) -> Option<Vec<u8>> {
        match &self.target {
            Target::Offscreen(t) => Some(t.read(&self.ctx.gl)),
            Target::Display(_) | Target::Readback { .. } => None,
        }
    }

    /// SC9: NVIDIA non-GBM path — after finish_layers has drawn into the offscreen FBO,
    /// glReadPixels the rendered frame and copy it into the mmap'd dumb buffer at `buf`.
    /// Returns Ok(()) on success; the caller is responsible for calling this after every
    /// frame when the target is Readback.
    /// SC5: make this GPU path the one window pixels are read back from (a secondary output's path, created later,
    /// registers itself; the primary takes the registration back, since the windows' textures it keeps are the ones the
    /// CPU readers need).
    pub fn reregister_readback(&self) {
        readback::register(self.ctx.gl_read.clone(), self.scene.mirror.clone());
    }

    /// Inspect a display attachment only for self-check or explicit evidence.
    /// Normal GBM presentation never calls this per-frame diagnostic read.
    /// BL9778: read the parts `rects` of display buffer `slot` into `frame` (the whole frame, RGBA rows as `read_display`
    /// gives them). False when it could not (the caller reads the whole frame).
    pub(crate) fn read_display_rects(&self, slot: usize, rects: &[Rect], frame: &mut [u8]) -> bool {
        if self.ctx.make_current().is_err() {
            return false;
        }
        let Target::Display(buffers) = &self.target else {
            return false;
        };
        let Some((fb, _)) = buffers.get(slot) else { return false };
        let (w, h) = self.target_size;
        if frame.len() != w as usize * h as usize * 4 {
            return false;
        }
        let mut part = Vec::new();
        let mut ok = true;
        unsafe {
            self.ctx.gl.bind_framebuffer(glow::FRAMEBUFFER, Some(*fb));
            self.ctx.gl.pixel_store_i32(glow::PACK_ALIGNMENT, 1);
            for r in rects {
                let r = damage::clip(*r, w, h);
                if r.width == 0 || r.height == 0 {
                    continue;
                }
                part.resize(r.width as usize * r.height as usize * 4, 0);
                self.ctx.gl.read_pixels(r.x, r.y, r.width as i32, r.height as i32, glow::RGBA, glow::UNSIGNED_BYTE,
                    glow::PixelPackData::Slice(Some(&mut part)));
                if self.ctx.gl.get_error() != glow::NO_ERROR {
                    ok = false;
                    break;
                }
                let row = r.width as usize * 4;
                for (i, src) in part.chunks_exact(row).enumerate() {
                    let at = ((r.y as usize + i) * w as usize + r.x as usize) * 4;
                    frame[at..at + row].copy_from_slice(src);
                }
            }
            self.ctx.gl.bind_framebuffer(glow::FRAMEBUFFER, None);
        }
        ok
    }

    pub(crate) fn read_display(&self, slot: usize) -> Option<Vec<u8>> {
        self.ctx.make_current().ok()?;
        let Target::Display(buffers) = &self.target else {
            return None;
        };
        let (fb, _) = buffers.get(slot)?;
        let (w, h) = self.target_size;
        let mut pixels = vec![0u8; w as usize * h as usize * 4];
        unsafe {
            self.ctx.gl.bind_framebuffer(glow::FRAMEBUFFER, Some(*fb));
            self.ctx.gl.pixel_store_i32(glow::PACK_ALIGNMENT, 1);
            self.ctx.gl.read_pixels(
                0,
                0,
                w as i32,
                h as i32,
                glow::RGBA,
                glow::UNSIGNED_BYTE,
                glow::PixelPackData::Slice(Some(&mut pixels)),
            );
            let error = self.ctx.gl.get_error();
            self.ctx.gl.bind_framebuffer(glow::FRAMEBUFFER, None);
            if error != glow::NO_ERROR {
                return None;
            }
        }
        Some(pixels)
    }
    pub fn readback_into(&self, buf: usize) -> anyhow::Result<()> {
        self.ctx.make_current()?;
        let Target::Readback { fbo, tex: _, slots } = &self.target else {
            if self.scanout_needs_finish {
                // NVIDIA implicit fence export differs between driver versions.
                // Finish rendering before handing this BO to KMS; no CPU pixels.
                unsafe {self.ctx.gl.finish();}
                let error=unsafe {self.ctx.gl.get_error()};
                if error!=glow::NO_ERROR {anyhow::bail!("scanout rendering failed ({error:#x})");}
            }
            return Ok(()); // no CPU copy for a display target
        };
        let slot = slots
            .get(buf)
            .ok_or_else(|| anyhow::anyhow!("SC9: no readback slot for buffer {buf}"))?;
        let (w, h) = (slot.width, slot.height);
        let row_bytes = (w as usize).checked_mul(4).ok_or_else(|| anyhow::anyhow!("readback row size overflow"))?;
        if w == 0 || h == 0 || w > i32::MAX as u32 || h > i32::MAX as u32
            || (slot.pitch as usize) < row_bytes || slot.ptr.is_null() {
            anyhow::bail!("invalid readback slot {w}x{h} with pitch {}", slot.pitch);
        }
        let n = row_bytes.checked_mul(h as usize).ok_or_else(|| anyhow::anyhow!("readback size overflow"))?;
        // BL929: the frame is read into one scratch buffer that is kept between frames (a 8 MB `vec![0; n]` per frame was a page-fault
        // and zeroing cost on every present), its alpha set to opaque there (cached memory), and then copied to the dumb buffer row
        // by row with memcpy. The old loop wrote the four bytes of each of two million pixels one by one into write-combined memory.
        thread_local! {
            static SCRATCH: std::cell::RefCell<Vec<u8>> = const { std::cell::RefCell::new(Vec::new()) };
        }
        SCRATCH.with(|sc| -> anyhow::Result<()> {
            let mut pixels = sc.borrow_mut();
            if pixels.len() != n {
                pixels.clear();
                pixels.resize(n, 0);
            }
            let error = unsafe {
                self.ctx.gl.bind_framebuffer(glow::FRAMEBUFFER, Some(*fbo));
                self.ctx.gl.pixel_store_i32(glow::PACK_ALIGNMENT, 1);
                self.readback_frames.set(self.readback_frames.get()+1);
                self.ctx.gl.read_pixels(0, 0, w as i32, h as i32, glow::RGBA, glow::UNSIGNED_BYTE, glow::PixelPackData::Slice(Some(&mut pixels[..])));
                let error = self.ctx.gl.get_error();
                self.ctx.gl.bind_framebuffer(glow::FRAMEBUFFER, None);
                error
            };
            if error != glow::NO_ERROR {
                anyhow::bail!("GL readback failed ({error:#x}); scanout buffer was not changed");
            }
            // The vertex shader maps scene-top to GL row zero; glReadPixels therefore
            // returns the first displayed row first on every conforming GL driver.
            VIB_PROBES.with(|v| {
                for (id, x, y, w) in v.borrow_mut().drain(..) {
                    let row = (y.max(0) as usize * w_px_of(&slot.width)) + x.max(0) as usize;
                    let mx = (0..w).filter_map(|i| pixels.get((row + i) * 4..(row + i) * 4 + 3)).map(|p| (p[0] as u32 + p[1] as u32 + p[2] as u32) / 3).max().unwrap_or(0);
                    tracing::info!(window = id, strip_final = mx, "vibrancy: the same strip in the finished frame");
                }
            });
            if SAVE_NEXT_READBACK.swap(false, std::sync::atomic::Ordering::Relaxed) {
                if let Some(dir) = std::env::var_os("XDG_RUNTIME_DIR") {
                    let path = std::path::Path::new(&dir).join("sankasi").join("gpu-frame.ppm");
                    match write_ppm_atomic(&path, w, h, &pixels) {
                        Ok(()) => tracing::info!(path = %path.display(), "the GPU readback frame was saved"),
                        Err(e) => tracing::warn!(error = %e, "the GPU readback frame could not be saved"),
                    }
                }
            }
            // Convert in cached scratch memory, retaining BL929's row memcpy into
            // write-combined scanout memory. DRM XRGB8888 stores B G R X, not RGBA.
            for pixel in pixels.chunks_exact_mut(4) {
                pixel.swap(0, 2);
                pixel[3] = 0xff;
            }
            let pitch = slot.pitch as usize;
            for y in 0..h as usize {
                // SAFETY: the slot is a mapped dumb buffer of `pitch * h` bytes and `row_bytes <= pitch`
                unsafe {
                    std::ptr::copy_nonoverlapping(pixels.as_ptr().add(y * row_bytes), slot.ptr.add(y * pitch), row_bytes);
                }
            }
            Ok(())
        })?;
        Ok(())
    }
}

/// D09: the decoration made for the GPU's way: only the window's box (no pixel) and its title bar (an offset and a
/// factor image of the bar's own rows, a hundred thousand pixels at 4K). The shadow and the ring are drawn from the
/// window's numbers by `draw_deco_piece_gpu`, so a resize or a focus fade makes and uploads nothing of them.
type DecoBarMaps<'a> = (
    &'a mut std::collections::HashMap<crate::state::WindowId, (u64, Option<DecoPlace>)>,
    &'a mut std::collections::HashMap<crate::state::WindowId, Option<Rect>>,
    &'a mut std::collections::HashMap<crate::state::WindowId, Option<Rect>>,
    &'a mut u64,
    &'a mut std::collections::HashMap<crate::state::WindowId, (u64, u64, Option<DecoPlace>)>,
    &'a mut u64,
);

fn w_px_of(w: &u32) -> usize {
    *w as usize
}

fn refresh_deco_gpu(
    gl: &glow::Context,
    scene: &mut scene::Scene,
    (deco, deco_solid, deco_pbox, decos, deco_bar, deco_bands): DecoBarMaps<'_>,
    timer: &mut rastertime::RasterTimer,
    ws: &crate::state::WindowState,
    s: u32,
    look: &crate::shell::SsdLook,
) -> anyhow::Result<()> {
    let id = ws.id;
    let dk = layers::deco_key(ws, s, look);
    if deco.get(&id).map(|d| d.0) == Some(dk) {
        return Ok(());
    }
    let lid = (1u64 << 56) | (id.0 << 2);
    let t0 = std::time::Instant::now();
    let place = layers::deco_place(ws, s, look);
    let (base, bar) = layers::bar_parts(ws, s, look);
    let have = deco_bar.get(&id).copied();
    if have.map(|b| (b.0, b.1)) != Some((base, bar)) {
        let made = layers::window_bar(ws, s, look);
        match made {
            Some(b) => {
                scene.upload_layer(gl, lid, &b.p, b.size.0, b.size.1, None)?;
                scene.upload_layer(gl, lid | 1, &b.k, b.size.0, b.size.1, None)?;
                // a hover, a press or a title is the bar alone; anything else the bar was made for is a new decoration
                if have.is_some_and(|h| h.0 == base) {
                    *deco_bands += 1;
                } else {
                    *decos += 1;
                }
                deco_solid.insert(id, b.solid);
                deco_bar.insert(id, (base, bar, Some((b.rel, b.size))));
            }
            None => {
                if have.is_none_or(|h| h.0 != base) {
                    *decos += 1;
                }
                deco_solid.insert(id, None);
                deco_bar.insert(id, (base, bar, None));
            }
        }
    }
    timer.add_cpu(rastertime::Layer::UploadCpu, t0.elapsed());
    deco.insert(id, (dk, place));
    deco_pbox.insert(id, None);
    Ok(())
}

/// Which part of a window's decoration `draw_deco_piece_gpu` draws: all of it, or in two steps when the bar is frosted: the shadow
/// and ring first (the blur under the bar reads them, as the CPU's does), then the bar.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum DecoPhase {
    All,
    Under,
    Bar,
}

/// The pieces of a decoration (`r`, frame pixels) that remain after what an opaque buffer (`cover`) fills and what the opaque parts
/// of the windows above (`above_covers`) hide, and how many parts were hidden altogether (the `culled` counter).
fn deco_pieces(r: Rect, cover: Option<Rect>, above_covers: &[Rect], size: (u32, u32)) -> (Vec<Rect>, u64) {
    let mut pieces = Vec::new();
    let mut culled = 0;
    for part in layers::around(r, cover) {
        // only what the opaque parts of the windows above leave of it (a pile of maximised windows: the shadow's edge, not every
        // title bar over the one above); fully occluded parts are culled before the expensive subdivision (OR6)
        let rest = if layers::hidden_by(part, size, above_covers) {
            Vec::new()
        } else {
            layers::around_all(part, above_covers)
        };
        if rest.is_empty() {
            culled += 1;
            continue;
        }
        pieces.extend(rest);
    }
    (pieces, culled)
}

/// D09: `piece` (frame pixels, inside the window's decoration box) of a window's decoration by the GPU, in the
/// CPU's order: the shadow's factor, the ring and border, then the title bar (factor, offset). Where the title bar is opaque
/// to the last pixel only its offset is drawn, replacing what is under it.
#[allow(clippy::too_many_arguments)]
fn draw_deco_piece_gpu(
    gl: &glow::Context,
    scene: &mut scene::Scene,
    (deco_bar, deco_solid, deco_add_px): (
        &std::collections::HashMap<crate::state::WindowId, (u64, u64, Option<DecoPlace>)>,
        &std::collections::HashMap<crate::state::WindowId, Option<Rect>>,
        &mut u64,
    ),
    ws: &crate::state::WindowState,
    (gx, gy): (i32, i32),
    lid: u64,
    piece: Rect,
    look: &crate::shell::SsdLook,
    s: u32,
    size: (u32, u32),
    phase: DecoPhase,
) -> anyhow::Result<()> {
    use crate::windows::motion::ShadowStyle;
    let si = s as i32;
    let bar = deco_bar
        .get(&ws.id)
        .and_then(|b| b.2)
        .map(|(rel, sz)| Rect {
            x: gx + rel.0,
            y: gy + rel.1,
            width: sz.0,
            height: sz.1,
        });
    let solid = deco_solid.get(&ws.id).copied().flatten().map(|r| Rect {
        x: gx + r.x,
        y: gy + r.y,
        ..r
    });
    let solid_in = solid.and_then(|r| layers::intersect(piece, r));
    let e = crate::ssd::edge_rect(ws);
    let frame = Rect {
        x: gx + (e.x - ws.geometry.x) * si,
        y: gy + (e.y - ws.geometry.y) * si,
        width: e.width * s,
        height: e.height * s,
    };
    let style = ShadowStyle::of(ws, look);
    let radius = crate::ssd::window_radius(ws);
    // BL4438: a window whose perimeter is the acrylic rim has no border band: its shadow starts at the pane (as the CPU's draw_window_shadow)
    let shadow_frame = if crate::window_acrylic::edge_is_rim(ws, look) {
        let b = crate::ssd::border_w() * s;
        Rect { x: frame.x + b as i32, y: frame.y + b as i32, width: frame.width.saturating_sub(2 * b), height: frame.height.saturating_sub(2 * b) }
    } else {
        frame
    };
    for part in layers::around(piece, solid_in) {
        if !ws.fullscreen && phase != DecoPhase::Bar {
            // a focus change eases between the unfocused (e3) and focused (e4) shadow: each at its weight, one over the other (the
            // CPU's draw_window_shadow); at rest exactly one of them
            if crate::windows::motion::casts_window_shadow(ws) {
                let t = crate::windows::motion::shadow_focus_mix(ws);
                let radius_px = (style.radius * s as f64) as f32;
                let mut shadows: Vec<(crate::shell::ShadowLayers, f32)> = Vec::new();
                if t >= 0.999 {
                    shadows.push((look.shadow_for(ws, true), 1.0));
                } else if t <= 0.001 {
                    shadows.push((look.shadow_for(ws, false), 1.0));
                } else {
                    shadows.push((look.shadow_for(ws, false), (1.0 - t) as f32));
                    shadows.push((look.shadow_for(ws, true), t as f32));
                }
                for (layers, strength) in shadows {
                    scene.draw_shadow_part(gl, shadow_frame, radius_px, layers, look.shadow_tint, s, part, size, strength)?;
                }
            }
            if radius > 0 && !crate::window_acrylic::edge_is_rim(ws, look) {
                // Cross-fade endpoint pixels once; stacked translucent rings
                // produce a nonlinear excursion between identical colours.
                let mix = crate::windows::motion::shadow_focus_mix(ws);
                let key = crate::shell::ssd_paint::focus_edge_key(s, radius, mix, look);
                scene.draw_ring_part(
                    gl,
                    key,
                    || crate::shell::ssd_paint::focus_edge_tile_rgba(s, radius, mix, look),
                    frame,
                    s,
                    1.0,
                    part,
                    size,
                )?;
            }
        }
        if let Some(b) = bar.filter(|_| phase != DecoPhase::Under).and_then(|b| layers::intersect(part, b).map(|i| (b, i))) {
            *deco_add_px += b.1.width as u64 * b.1.height as u64;
            scene.draw_layer_part(gl, lid | 1, b.0, b.1, scene::Blend::Mul, size)?;
            scene.draw_layer_part(gl, lid, b.0, b.1, scene::Blend::Add, size)?;
        }
    }
    if let (Some(sol), Some(b)) = (solid_in.filter(|_| phase != DecoPhase::Under), bar) {
        if let Some(i) = layers::intersect(sol, b) {
            *deco_add_px += i.width as u64 * i.height as u64;
            scene.draw_layer_part(gl, lid, b, i, scene::Blend::Opaque, size)?;
        }
    }
    Ok(())
}

/// A window's decoration textures, made again when what they depend on changed, and the opaque band of its title bar.
type DecoMaps<'a> = (
    &'a mut std::collections::HashMap<crate::state::WindowId, (u64, Option<DecoPlace>)>,
    &'a mut std::collections::HashMap<crate::state::WindowId, Option<Rect>>,
    &'a mut std::collections::HashMap<crate::state::WindowId, Option<Rect>>,
    &'a mut u64,
    &'a mut std::collections::HashMap<crate::state::WindowId, u64>,
    &'a mut u64,
);

#[allow(clippy::too_many_arguments)]
fn refresh_deco(
    gl: &glow::Context,
    scene: &mut scene::Scene,
    (deco, deco_solid, deco_pbox, decos, deco_base, deco_bands): DecoMaps<'_>,
    timer: &mut rastertime::RasterTimer,
    ws: &crate::state::WindowState,
    state: &CompositorState,
    s: u32,
    look: &crate::shell::SsdLook,
) -> anyhow::Result<()> {
    let id = ws.id;
    let lid = (1u64 << 56) | (id.0 << 2);
    let si = s as i32;
    let (gx, gy) = hosted_origin(ws, state, si);
    let dk = layers::deco_key(ws, s, look);
    let (base_key, _) = layers::deco_parts(ws, s, look);
    // only what the title bar shows changed (a hover, a press, a title, tabs): its rows are made again and uploaded, not the
    // shadow's megapixels (owner PC, 4K: 80 ms a hover on the CPU, 4 ms now)
    if let (Some((old_dk, Some(place))), Some(_)) = (deco.get(&id).copied(), deco_base.get(&id)) {
        if old_dk != dk && deco_base.get(&id) == Some(&base_key) {
            if let Some(band) = layers::window_deco_band(ws, s, look, place.1) {
                let t0 = std::time::Instant::now();
                let (w, h) = band.size;
                let wide = (w * 4) as usize;
                let (y0, y1) = band.rows;
                let ok = scene
                    .upload_layer_rows(gl, lid, &band.p, (w, h), y0)
                    .and_then(|()| scene.upload_layer_rows(gl, lid | 1, &band.k, (w, h), y0))
                    .is_ok()
                    && band.p.len() == wide * (y1 - y0) as usize;
                timer.add_cpu(rastertime::Layer::UploadCpu, t0.elapsed());
                if ok {
                    *deco_bands += 1;
                    deco.insert(id, (dk, Some(place)));
                    deco_solid.insert(
                        id,
                        band.solid.map(|r| Rect {
                            x: band.at.0 - gx + r.x,
                            y: band.at.1 - gy + r.y,
                            ..r
                        }),
                    );
                    return Ok(());
                }
            }
        }
    }
    if deco.get(&id).map(|d| d.0) != Some(dk) {
        let t0 = std::time::Instant::now();
        let mut band = None;
        let mut pbox = None;
        let place = match layers::window_deco(ws, s, look) {
            Some(d) => {
                scene.upload_layer(gl, lid, &d.p, d.size.0, d.size.1, None)?;
                scene.upload_layer(gl, lid | 1, &d.k, d.size.0, d.size.1, None)?;
                *decos += 1;
                band = d.solid.map(|r| Rect {
                    x: d.at.0 - gx + r.x,
                    y: d.at.1 - gy + r.y,
                    ..r
                });
                pbox = d.pbox;
                Some(((d.at.0 - gx, d.at.1 - gy), d.size))
            }
            None => None,
        };
        timer.add_cpu(rastertime::Layer::UploadCpu, t0.elapsed());
        deco.insert(id, (dk, place));
        deco_base.insert(id, base_key);
        deco_solid.insert(id, band);
        deco_pbox.insert(id, pbox);
    }
    Ok(())
}

/// A whole layered frame is drawn at least this often, pointer moves or not.
const WHOLE_EVERY: std::time::Duration = std::time::Duration::from_secs(1);

/// The smallest rectangle holding `a` and `b`.
fn union_clip(a: Rect, b: Rect) -> Rect {
    let (x0, y0) = (a.x.min(b.x), a.y.min(b.y));
    let x1 = (a.x + a.width as i32).max(b.x + b.width as i32);
    let y1 = (a.y + a.height as i32).max(b.y + b.height as i32);
    Rect {
        x: x0,
        y: y0,
        width: (x1 - x0) as u32,
        height: (y1 - y0) as u32,
    }
}

/// `r` clipped to a `w` x `h` frame.

/// The vibrancy material of every frosted region a window declared (`sankasi_vibrancy_v1`), drawn under the window's own pixels:
/// each region's backdrop is the desktop only (the background layer `bg_layer`, blurred again only when `bg_sig` or the region changed;
/// never another window), then laid under the theme tint with a top highlight, cut to the window's rounded corners `radii`. `r` is the window's
/// client rect (frame pixels). Shared by the shared-memory and the dmabuf window.
#[allow(clippy::too_many_arguments)]
fn draw_vibrancy_regions(
    gl: &glow::Context,
    scene: &mut scene::Scene,
    timer: &mut rastertime::RasterTimer,
    blurs: &mut u64,
    state: &CompositorState,
    look: &crate::shell::SsdLook,
    id: crate::state::WindowId,
    r: Rect,
    radii: (u32, u32),
    size: (u32, u32),
    bg_sig: u64,
    bg_layer: u64,
    s: u32,
) -> anyhow::Result<()> {
    use std::hash::{Hash, Hasher};
    // BL5565 (slack/glass-grey-on-motion): card regions (material 4) must never
    // go flat grey during pointer motion. When reduced_transparency is forced
    // by tier degradation or safe mode during input, non-card materials still
    // skip vibrancy (accessibility intent), but cards keep a cheaper frost so
    // they read as frosted glass, not an opaque fill. Window opacity < 1.0
    // still skips everything (translucent windows are a different path).
    let reduced = state.display_modes.reduced_transparency;
    if crate::window_opacity::for_window(state, id) < 1.0 {
        return Ok(());
    }
    let Some(regions) = state.vibrancy.get(&id) else {
        return Ok(());
    };
    // BL5565: if reduced_transparency is on and this window has NO card regions,
    // skip entirely (non-card materials respect the accessibility setting).
    // BL10072: the regions are solid now, so Reduce transparency changes nothing about them
    let reduced = reduced && crate::shell::glass::window_glass();
    if reduced && !regions.iter().any(|reg| reg.material == 4) {
        return Ok(());
    }
    let (pw, ph) = size;
    for (n, reg) in regions.iter().enumerate() {
        // BL5565: under reduced_transparency, skip non-card materials but keep
        // card regions (material 4) with a cheaper blur so they stay frosted.
        if reduced && reg.material != 4 {
            continue;
        }
        let area = Rect {
            x: r.x + reg.x * s as i32,
            y: r.y + reg.y * s as i32,
            width: reg.width * s,
            height: reg.height * s,
        };
        let clipped = clip_to(intersect_rect(area, r), pw, ph);
        if clipped.width == 0 || clipped.height == 0 {
            continue;
        }
        let vid = (3u64 << 56) | (id.0 << 4) | n as u64;
        let mut k = std::collections::hash_map::DefaultHasher::new();
        (bg_sig, clipped.x, clipped.y, clipped.width, clipped.height).hash(&mut k);
        // the test machine 26 Nov: the sidebar shows the windows under it although this draw reports success. Once a second, say what the frame holds at
        // the region's corner before and after the material, so the next deploy shows whether the draw changes anything.
        let probe = |gl: &glow::Context| -> [u8; 4] {
            let mut px = [0u8; 4];
            unsafe {
                gl.pixel_store_i32(glow::PACK_ALIGNMENT, 1);
                gl.read_pixels(clipped.x + 12, clipped.y + 12, 1, 1, glow::RGBA, glow::UNSIGNED_BYTE, glow::PixelPackData::Slice(Some(&mut px[..])));
            }
            px
        };
        // per window: a single global limit only ever probed the lowest window of the stack
        static LAST_PROBE: std::sync::Mutex<Option<std::collections::HashMap<u64, std::time::Instant>>> = std::sync::Mutex::new(None);
        let want_probe = {
            let mut g = LAST_PROBE.lock().unwrap_or_else(|e| e.into_inner());
            let m = g.get_or_insert_with(Default::default);
            let due = m.get(&id.0).is_none_or(|t| t.elapsed() >= std::time::Duration::from_secs(1));
            if due {
                m.insert(id.0, std::time::Instant::now());
            }
            due
        };
        // the brightest pixel of a strip along the region's top (where the Terminal's tab text lies on the test machine), before the material, after it,
        // and in the finished frame (`readback_into`): a bleed that appears only in the last number was drawn after the material
        let strip = |gl: &glow::Context| -> u32 {
            let w = 130usize.min(clipped.width.saturating_sub(90) as usize).max(1);
            let mut px = vec![0u8; w * 4];
            unsafe {
                gl.pixel_store_i32(glow::PACK_ALIGNMENT, 1);
                gl.read_pixels(clipped.x + 80, clipped.y + 12, w as i32, 1, glow::RGBA, glow::UNSIGNED_BYTE, glow::PixelPackData::Slice(Some(&mut px[..])));
            }
            px.chunks_exact(4).map(|p| p[0] as u32 + p[1] as u32 + p[2] as u32).max().unwrap_or(0) / 3
        };
        let before_strip = want_probe.then(|| strip(gl));
        let before = want_probe.then(|| probe(gl));
        timer.begin(gl, rastertime::Layer::Blur);
        // BL3562: dispatch on material — 0 is sidebar, 1 is popover (blur-behind for overlays like Quick Look).
        let (blur_r, saturate, tint, alpha, highlight, lift, adapt) = look.vibrancy_material(reg.material);
        // BL10072: no glass in windows: the region is its solid material at full strength (the shader's tint at alpha 1 is the
        // colour itself), with no highlight; the blur below is kept only because the shader samples one, at the smallest radius
        let (blur_r, tint, alpha, highlight) = if crate::shell::glass::window_glass() {
            (blur_r, tint, alpha, highlight)
        } else {
            (1, crate::shell::glass::solid_region(reg.material, look.dark), 1.0, 0.0)
        };
        // BL5565: under reduced_transparency, card regions use half the blur
        // radius so they stay frosted at lower GPU cost instead of going flat.
        let effective_blur = if !crate::shell::glass::window_glass() {
            1
        } else if reduced && reg.material == 4 {
            (blur_r.max(1) / 2).max(1)
        } else {
            blur_r.max(1) * crate::shell::glass::gpu_blur_boost()
        };
        // the desktop (the background layer) only: another window under this one never shows, sharp or blurred
        let made = (|| -> anyhow::Result<bool> {
            let m = scene.blur_layer(gl, vid, bg_layer, clipped, effective_blur * s, k.finish())?;
            timer.begin(gl, rastertime::Layer::Glass);
            scene.set_vibrancy_material(lift, Some(look.dark), adapt);
            scene.draw_vibrancy(gl, vid, clipped, size, saturate, tint, alpha, highlight, s, r, radii, 1.0, None)?;
            Ok(m)
        })();
        let made_ok = made.is_ok();
        match made {
            Ok(m) => {
                if m {
                    *blurs += 1;
                }
            }
            Err(e) => {
                // the material could not be made: the region must still never show another window, so it takes the plain desktop
                tracing::warn!(error = %e, window = id.0, "vibrancy: no material for a frosted region; the desktop is drawn there instead");
                scene.draw_layer_part(gl, bg_layer, Rect { x: 0, y: 0, width: pw, height: ph }, clipped, scene::Blend::Opaque, size)?;
            }
        }
        timer.end(gl);
        if let Some(before) = before {
            let after = probe(gl);
            let after_strip = strip(gl);
            VIB_PROBES.with(|v| if v.borrow().len() < 64 { v.borrow_mut().push((id.0, clipped.x + 80, clipped.y + 12, 130usize.min(clipped.width.saturating_sub(90) as usize).max(1))) });
            tracing::info!(strip_before = before_strip, strip_after = after_strip, window = id.0, region = ?(clipped.x, clipped.y, clipped.width, clipped.height), client = ?(r.x, r.y, r.width, r.height), frame = ?size, ?before, ?after, tint = ?look.vib_tint, alpha = look.vib_alpha, ok = made_ok, "vibrancy: probe of a frosted region");
        }
    }
    Ok(())
}

/// The part of `a` that lies inside `b`.
fn intersect_rect(a: Rect, b: Rect) -> Rect {
    let x0 = a.x.max(b.x);
    let y0 = a.y.max(b.y);
    let x1 = (a.x + a.width as i32).min(b.x + b.width as i32);
    let y1 = (a.y + a.height as i32).min(b.y + b.height as i32);
    Rect { x: x0, y: y0, width: (x1 - x0).max(0) as u32, height: (y1 - y0).max(0) as u32 }
}

/// A layer buffer may contain more pixels than its logical panel (wp_viewport).
/// Use the destination for drawing, frost, shadows and damage on the same grid.
fn layer_client_rect(ss: &crate::state::ShellSurfaceState, cb: &crate::state::ClientBufferPixels, scale: u32) -> Rect {
    let (width, height) = client_draw_size(cb, ss.client_dest, scale);
    Rect { x: ss.geometry.x * scale.max(1) as i32, y: ss.geometry.y * scale.max(1) as i32, width, height }
}

/// Drawing and occlusion must agree on a viewported buffer's logical bounds.
fn client_draw_size(cb: &crate::state::ClientBufferPixels, dest: Option<(u32, u32)>, scale: u32) -> (u32, u32) {
    let scale = scale.max(1);
    if let Some((w, h)) = dest.filter(|&(w, h)| w > 0 && h > 0) {
        (w.saturating_mul(scale), h.saturating_mul(scale))
    } else {
        let buffer_scale = cb.scale.max(1);
        (cb.width * scale / buffer_scale, cb.height * scale / buffer_scale)
    }
}

/// BL5091 (review 2026-12-09-1544): the window menu's glass layers (11 menu, 12 submenu, 13 pill) as damage
/// items of their own, each grown by its e2 shadow reach like a layer client's glass; an empty rect when a layer
/// is down, so the diff sees it come and go as a whole. Without them a window repaint under the open menu
/// redraws only the window's damaged rect while the menu's blur reads the framebuffer across that redraw
/// boundary — fresh pixels one side, stale ones the other: the vertical seam over Files.
pub(crate) fn winmenu_damage_items(state: &crate::state::CompositorState, s: u32, frame: u64) -> Vec<damage::Item> {
    let reach = crate::shell::shadow_reach(crate::shell::elevation_layers_for(2, state.windows_dark), s);
    [(11u64, crate::shell::winmenu::menu_rect(state, s)),
     (12u64, crate::shell::winmenu::submenu_rect(state, s)),
     (13u64, crate::shell::winmenu::pill_rect(state, s))]
        .into_iter()
        .map(|(id, rect)| {
            let rect = rect
                .map(|r| Rect { x: r.x - reach, y: r.y - reach, width: r.width + 2 * reach as u32, height: r.height + 2 * reach as u32 })
                .unwrap_or(Rect { x: 0, y: 0, width: 0, height: 0 });
            let key = if rect.width > 0 { frame + 1 } else { 0 };
            damage::Item { id: id << 56, key, prev_key: key, rect, part: None }
        })
        .collect()
}

/// BL9951: the overview shows a window's new content at most this often (10 times a second), and a window's of another workspace, which
/// only its strip shows and the CPU reduces, once a second.
const OVERVIEW_REFRESH: std::time::Duration = std::time::Duration::from_millis(100);
/// BL9951: rows a window's commits changed since its texture had the pixels of commit `base`. `rows` None: all of them, or not known.
#[derive(Clone, Copy, Debug, PartialEq)]
struct ChangedRows {
    base: u64,
    seen: u64,
    rows: Option<(u32, u32)>,
}

impl ChangedRows {
    fn since(base: u64) -> Self {
        Self { base, seen: base, rows: Some((0, 0)) }
    }

    /// The window shows commit `seq` now, which changed `rows` of commit `prev`; its texture has commit `up`.
    fn commit(&mut self, up: u64, seq: u64, prev: u64, rows: Option<(u32, u32)>) {
        if self.base != up {
            *self = Self::since(up);
        }
        if self.seen == seq {
            return;
        }
        self.rows = match (self.rows, rows) {
            (Some((0, 0)), Some(b)) if prev == self.seen => Some(b),
            (Some(a), Some(b)) if prev == self.seen => Some((a.0.min(b.0), a.1.max(b.1))),
            _ => None,
        };
        self.seen = seq;
    }
}

/// BL9951: how long the pointer must have been still before the strips' window pictures are made again.
const OVERVIEW_POINTER_REST: std::time::Duration = std::time::Duration::from_millis(250);
const OVERVIEW_MINI_REFRESH: std::time::Duration = std::time::Duration::from_millis(1000);
/// How long one frame of the zoom draws the overview's labels and strips for.
const OVERVIEW_PIECE_TIME: std::time::Duration = std::time::Duration::from_millis(6);
/// The longer side of a window's picture for the strips, in pixels (`thumbnail::live_window_image` makes the same size).
const OVERVIEW_MINI_PX: f32 = 320.0;

/// Whether a refresh last made at `last` must wait for `every` to pass; then `due` is brought forward to the moment it may be made.
fn put_off(last: Option<&std::time::Instant>, every: std::time::Duration, due: &mut Option<std::time::Instant>) -> bool {
    let Some(next) = last.map(|t| *t + every).filter(|t| *t > std::time::Instant::now()) else { return false };
    *due = Some(due.map_or(next, |d| d.min(next)));
    true
}

/// BL9951: the overview's own items, for the damage: its scrim under the thumbnails and its pieces over them. With them a frame where only
/// the pointer moved, or one window's thumbnail changed, draws that and not the screen.
fn overview_items(
    items: &mut Vec<damage::Item>,
    pieces: &[(u64, crate::shell::overview::PieceSpec)],
    glass: Option<(u64, f32)>,
    flat: Option<[u8; 4]>,
    (pw, ph): (u32, u32),
) {
    use std::hash::{Hash, Hasher};
    let item = |id: u64, rect: Rect, f: &dyn Fn(&mut std::collections::hash_map::DefaultHasher)| {
        let mut h = std::collections::hash_map::DefaultHasher::new();
        f(&mut h);
        let key = h.finish();
        damage::Item { id, key, prev_key: key, rect, part: None }
    };
    let over = items.iter().rposition(|i| i.id >> 56 == 1).map_or(1, |n| n + 1);
    items.splice(over..over, pieces.iter().map(|(lid, p)| {
        item(*lid, clip_to(p.rect, pw, ph), &|h| (p.key, p.opacity.to_bits(), p.rect.x, p.rect.y).hash(h))
    }));
    let whole = Rect { x: 0, y: 0, width: pw, height: ph };
    items.insert(1, item(7u64 << 56, whole, &|h| (glass.map(|(sig, a)| (sig, a.to_bits())), flat).hash(h)));
}

fn clip_to(r: Rect, w: u32, h: u32) -> Rect {
    let x0 = r.x.clamp(0, w as i32);
    let y0 = r.y.clamp(0, h as i32);
    let x1 = (r.x + r.width as i32).clamp(0, w as i32);
    let y1 = (r.y + r.height as i32).clamp(0, h as i32);
    Rect {
        x: x0,
        y: y0,
        width: (x1 - x0) as u32,
        height: (y1 - y0) as u32,
    }
}

/// How many sample points of two RGBA frames differ by more than `tol` in a channel (every `step`-th pixel of every
/// `step`-th row), and how many were compared: the first-frame check of the GPU path against the CPU's frame.
pub fn sample_mismatch(a: &[u8], b: &[u8], w: u32, h: u32, step: u32, tol: u8) -> (usize, usize) {
    let (mut bad, mut n) = (0, 0);
    let mut y = step / 2;
    while y < h {
        let mut x = (y * 7) % step;
        while x < w {
            let i = ((y * w + x) * 4) as usize;
            if i + 3 < a.len() && i + 3 < b.len() {
                n += 1;
                if (0..3).any(|c| a[i + c].abs_diff(b[i + c]) > tol) {
                    bad += 1;
                }
            }
            x += step;
        }
        y += step;
    }
    (bad, n)
}

/// CG2: deterministic test scene rendered identically by both GPU and CPU paths.
/// Contains solid fills, a horizontal gradient, an alpha-blended rectangle, and
/// a simple text-like pattern. Returns RGBA pixel data at (w, h). The same
/// function is used for both paths so the comparison is content-identical;
/// only the rendering pipeline differs.
pub fn cg2_test_scene(w: u32, h: u32) -> Vec<u8> {
    let len = (w as usize) * (h as usize) * 4;
    let mut px = vec![0u8; len];
    // Region 1 (top third): solid dark blue fill — tests flat colour accuracy
    // Region 2 (middle third): horizontal gradient R=0→255, G=128, B=x/2 — tests interpolation
    // Region 3 (bottom third): checkerboard with alpha blend — tests blending and edges
    let third = h / 3;
    for y in 0..h {
        for x in 0..w {
            let i = ((y * w + x) * 4) as usize;
            if y < third {
                // Solid fill: dark blue (R=20, G=30, B=80)
                px[i] = 20;
                px[i + 1] = 30;
                px[i + 2] = 80;
                px[i + 3] = 255;
            } else if y < third * 2 {
                // Horizontal gradient
                let r = (x * 255 / w.max(1)) as u8;
                let b = ((x * 128 / w.max(1)) as u8).saturating_add(40);
                px[i] = r;
                px[i + 1] = 128;
                px[i + 2] = b;
                px[i + 3] = 255;
            } else {
                // Checkerboard with alpha-blended overlay rect in center
                let check = ((x / 32) + (y / 32)) % 2 == 0;
                let (base_r, base_g, base_b) = if check { (60, 60, 60) } else { (180, 180, 180) };
                // Alpha-blended rect: center quarter of bottom third, semi-transparent green
                let cx = w / 4..3 * w / 4;
                let cy = 2 * third + third / 4..2 * third + 3 * third / 4;
                if cx.contains(&x) && cy.contains(&y) {
                    // Blend: src=(0, 200, 50, 128) over base
                    let a = 128u16;
                    let inv = 256 - a;
                    px[i] = ((0 * a + base_r as u16 * inv) / 256) as u8;
                    px[i + 1] = ((200 * a + base_g as u16 * inv) / 256) as u8;
                    px[i + 2] = ((50 * a + base_b as u16 * inv) / 256) as u8;
                    px[i + 3] = 255;
                } else {
                    px[i] = base_r;
                    px[i + 1] = base_g;
                    px[i + 2] = base_b;
                    px[i + 3] = 255;
                }
            }
        }
    }
    px
}

/// CG2: render the deterministic test scene through the GPU pipeline and read back
/// the result. Uploads the test scene as the base texture, draws it through the
/// scene shader (plain RGBA bytes plus display adjust, without an extra sRGB encode), then reads
/// back via the same path used for live frames. Returns RGBA pixels or None on error.
/// The legacy callback remains for API compatibility; failed GL reads must
/// never be accepted using unrelated CPU memory. The live backend selects its
/// free back-buffer slot explicitly via the helper.
pub fn cg2_gpu_test_frame<F>(
    g: &mut GpuCompositor,
    w: u32,
    h: u32,
    read_xrgb_fn: F,
) -> Option<Vec<u8>>
where
    F: FnOnce(u32, u32) -> Vec<u8>,
{
    cg2_gpu_test_frame_on(g, w, h, 0, read_xrgb_fn)
}

pub(crate) fn cg2_gpu_test_frame_on<F>(
    g: &mut GpuCompositor,
    w: u32,
    h: u32,
    slot: usize,
    _read_xrgb_fn: F,
) -> Option<Vec<u8>>
where
    F: FnOnce(u32, u32) -> Vec<u8>,
{
    g.ctx.make_current().ok()?;
    if g.target_size != (w, h) {
        return None;
    }
    let test_px = cg2_test_scene(w, h);
    // Upload test scene as base texture and draw through the full pipeline
    if g.scene
        .upload_base(&g.ctx.gl, &test_px, w, h, None)
        .is_err()
    {
        return None;
    }
    // The self-check replaced Scene's base texture. A subsequent cached
    // non-layered desktop must upload its real base again before presentation.
    g.base_sig = None;
    let inputs = crate::gpu::scene::SceneInputs {
        size: (w, h),
        overlay: None,
        cursor: None,
        adjust: Default::default(),
    };
    // BL9533: render the CG2 test scene into a temporary offscreen FBO so
    // the checkerboard never appears on the real scanout buffer. The owner
    // saw a chess-board flash after every compositor start because the test
    // scene was drawn directly into the display/readback target.
    let gl = &g.ctx.gl;
    let tmp_target = crate::gpu::scene::OffscreenTarget::new(gl, w, h).ok()?;
    if g.scene.draw(gl, Some(tmp_target.fb), &inputs).is_err() {
        unsafe {
            gl.delete_framebuffer(tmp_target.fb);
            gl.delete_texture(tmp_target.tex);
        }
        return None;
    }
    // Read back from the temporary offscreen target — never touches scanout.
    let px = {
        unsafe {
            gl.bind_framebuffer(glow::FRAMEBUFFER, Some(tmp_target.fb));
            let mut buf = vec![0u8; w as usize * h as usize * 4];
            gl.read_pixels(
                0,
                0,
                w as i32,
                h as i32,
                glow::RGBA,
                glow::UNSIGNED_BYTE,
                glow::PixelPackData::Slice(Some(&mut buf)),
            );
            gl.bind_framebuffer(glow::FRAMEBUFFER, None);
            buf
        }
    };
    // Clean up the temporary offscreen resources.
    unsafe {
        gl.delete_framebuffer(tmp_target.fb);
        gl.delete_texture(tmp_target.tex);
    }
    Some(px)
}
/// CG2: render the deterministic test scene through the CPU path.
/// Returns the raw test scene bytes unchanged. The GPU path uploads the
/// base texture with `glow::RGBA` internal format (linear, no sRGB decode
/// on sampling on NVIDIA GLES2), draws it through the compose shader into
/// a linear RGBA8 readback FBO, and reads back via glReadPixels. Since
/// both upload and readback are linear passthrough with no colour space
/// conversion, the GPU output matches the input bytes exactly. The CPU
/// reference therefore returns the same raw bytes — no gamma correction
/// is applied on either side.
pub fn cg2_cpu_test_frame(w: u32, h: u32) -> Vec<u8> {
    cg2_test_scene(w, h)
}

/// CG2: like `sample_mismatch`, but a sample point where `before` and `after` (the CPU's frame drawn just before and just
/// after the GPU's) differ is animating (a clock, a fade, a cursor blink) and is left out. Returns (bad, compared,
/// excluded).
pub fn sample_mismatch_stable(
    got: &[u8],
    before: &[u8],
    after: &[u8],
    w: u32,
    h: u32,
    step: u32,
    tol: u8,
) -> (usize, usize, usize) {
    let (mut bad, mut n, mut skipped) = (0, 0, 0);
    let mut y = step / 2;
    while y < h {
        let mut x = (y * 7) % step;
        while x < w {
            let i = ((y * w + x) * 4) as usize;
            if i + 3 < got.len() && i + 3 < before.len() && i + 3 < after.len() {
                if (0..3).any(|c| before[i + c].abs_diff(after[i + c]) > tol) {
                    skipped += 1;
                } else {
                    n += 1;
                    if (0..3).any(|c| got[i + c].abs_diff(before[i + c]) > tol) {
                        bad += 1;
                    }
                }
            }
            x += step;
        }
        y += step;
    }
    (bad, n, skipped)
}

/// CG2: when the comparison fails, write the GPU frame, the CPU frame and a diff image (differing pixels red over a
/// dimmed CPU frame) as PNGs into `dir`, and return a one-line summary of where the differences are (an 8 x 6 grid of
/// the share of differing pixels per cell, the bounding box of the differences, the mean signed difference per
/// channel). Pixels are XRGB bytes (B, G, R, X), as `read_xrgb` and the screenshot give them.
pub fn dump_mismatch(
    dir: &std::path::Path,
    tag: &str,
    got: &[u8],
    want: &[u8],
    w: u32,
    h: u32,
    tol: u8,
) -> String {
    let _ = std::fs::create_dir_all(dir);
    let len = (w as usize) * (h as usize) * 4;
    if got.len() < len || want.len() < len {
        return format!(
            "sizes differ: got {} want {} expected {len}",
            got.len(),
            want.len()
        );
    }
    let mut diff = vec![0u8; len];
    let (mut gx, mut gy) = ([[0u32; 8]; 6], [[0u32; 8]; 6]);
    let (mut x0, mut y0, mut x1, mut y1) = (u32::MAX, u32::MAX, 0u32, 0u32);
    let mut sum = [0i64; 3];
    let mut cnt = 0i64;
    for y in 0..h {
        for x in 0..w {
            let i = ((y * w + x) * 4) as usize;
            let d = (0..3).any(|c| got[i + c].abs_diff(want[i + c]) > tol);
            let cell = ((y * 6 / h) as usize, (x * 8 / w) as usize);
            gy[cell.0][cell.1] += 1;
            if d {
                gx[cell.0][cell.1] += 1;
                diff[i..i + 4].copy_from_slice(&[0, 0, 255, 255]);
                x0 = x0.min(x);
                y0 = y0.min(y);
                x1 = x1.max(x);
                y1 = y1.max(y);
                for c in 0..3 {
                    sum[c] += got[i + c] as i64 - want[i + c] as i64;
                }
                cnt += 1;
            } else {
                for c in 0..3 {
                    diff[i + c] = want[i + c] / 3;
                }
                diff[i + 3] = 255;
            }
        }
    }
    // BL358: cg2_gpu_test_frame now returns proper RGBA (BGRX→RGBA conversion
    // applied in the readback slot copy), so no channel swap is needed here.
    // The CPU frame from cg2_cpu_test_frame is also RGBA. Extract RGB directly.
    let save_gpu = |name: &str, px: &[u8]| {
        let mut rgb = Vec::with_capacity((w as usize) * (h as usize) * 3);
        for p in px[..len].chunks_exact(4) {
            rgb.extend_from_slice(&[p[0], p[1], p[2]]);
        }
        if let Some(img) = image::RgbImage::from_raw(w, h, rgb) {
            let _ = img.save(dir.join(format!("{tag}-{name}.png")));
        }
    };
    let save_cpu = |name: &str, px: &[u8]| {
        let mut rgb = Vec::with_capacity((w as usize) * (h as usize) * 3);
        for p in px[..len].chunks_exact(4) {
            rgb.extend_from_slice(&[p[0], p[1], p[2]]);
        }
        if let Some(img) = image::RgbImage::from_raw(w, h, rgb) {
            let _ = img.save(dir.join(format!("{tag}-{name}.png")));
        }
    };
    save_gpu("gpu", got);
    save_cpu("cpu", want);
    save_cpu("diff", &diff);
    let mut grid = String::new();
    for r in 0..6 {
        for c in 0..8 {
            let pct = if gy[r][c] == 0 {
                0
            } else {
                gx[r][c] as u64 * 100 / gy[r][c] as u64
            };
            grid.push_str(&format!("{pct:3}"));
        }
        grid.push('/');
    }
    let mean = if cnt > 0 {
        [sum[0] / cnt, sum[1] / cnt, sum[2] / cnt]
    } else {
        [0; 3]
    };
    format!(
        "dump {}/{tag}-*.png; differing pixels {cnt} in box {x0},{y0}..{x1},{y1}; mean (B,G,R) gpu-cpu {mean:?}; % per cell (6 rows x 8 cols) {grid}",
        dir.display()
    )
}

#[cfg(test)]
mod tests;

/// BL9778: whether the BL5173 ghost-rect diagnostic has not yet reported this surface at this rect (it is a one-off clue,
/// not a per-frame line).
pub(crate) fn bl5173_first_report(id: u64, rect: (i32, i32, u32, u32)) -> bool {
    static SEEN: std::sync::Mutex<Vec<(u64, (i32, i32, u32, u32))>> = std::sync::Mutex::new(Vec::new());
    SEEN.lock().map_or(false, |mut v| {
        if v.contains(&(id, rect)) {
            false
        } else {
            if v.len() >= 256 {
                v.clear();
            }
            v.push((id, rect));
            true
        }
    })
}
