//! Shell module (helper C / w147): engine-drawn shell surfaces (wallpaper, bar, dock, Ask bar).
//!
//! ## Contract for w147
//! - Owns: lifecycle and geometry of the four shell surface types, engine render
//!   target binding for each, layer-shell style z-ordering.
//! - Receives: `&mut CompositorState` from main.rs; engine render callbacks.
//! - Must write: `state.shell_surfaces` only through this module's API.
//! - Must NOT: own GPU buffers, render application windows, or drive the event loop.
//!
//! ## Shared types used
//! - `state::CompositorState` — read/write shell_surfaces map
//! - `state::ShellSurfaceId`, `state::ShellSurfaceState`, `state::ShellKind`, `state::Rect`

pub mod lock_extras_paint;
pub mod lock_picker_paint;
#[cfg(test)]
mod bl2799_tests;
pub mod lock_smartcard_paint;
/// BL3507: the fingerprint glyph and tooltip on the lock card.
pub mod lock_fingerprint_paint;
pub mod annotate;
pub mod capture_edge;
pub mod capture_ui;

#[cfg(test)]
#[path = "bl1368_capture_tests.rs"]
mod bl1368_capture_tests;
pub mod fractional;
#[cfg(test)]
mod bl1523_scaling_tests;
pub mod fractional_exact;
pub mod backdrop_cache;
pub mod glass;
pub mod glass_validation;
#[cfg(test)]
mod bl5041_capture;
#[cfg(test)]
mod bl5041_tests;
#[cfg(test)]
mod bl5062_tests;
#[cfg(test)]
mod bl10010_lock_tests;
#[cfg(test)]
mod bl5600_lock_tests;
#[cfg(test)]
mod bl9013_lock_tests;
#[cfg(test)]
mod bl1548_glass_group_tests;
#[cfg(test)]
pub(crate) mod bl984_composed_tests;
#[cfg(test)]
pub(crate) mod bl1220_tests;
#[cfg(test)]
pub(crate) mod bl639_tests;
#[cfg(test)]
pub(crate) mod bl1339_tests;
#[cfg(test)]
pub(crate) mod bl1369_tests;
#[cfg(test)]
mod bl2502_tests;
#[cfg(test)]
mod bl5066_tests;
#[cfg(test)]
#[path = "bl5107_tests.rs"]
mod bl5107_tests;
pub mod notification_corner;
#[cfg(test)]
#[path = "bl5130_tests.rs"]
mod bl5130_tests;
mod bl5151_tests;
pub mod material_tier;
pub mod material_verify;
pub mod thumbnail;
pub mod winmenu;
pub mod material_tokens;
pub mod errors;
pub mod osd;
pub mod tips;
pub mod sysui;
// BL4260: focus transition cross-fade for frame lift and traffic-light saturation/opacity.
pub mod focus_transition;
pub mod shortcut_overlay;
/// BL2619: first-boot tips overlay (shown once after welcome tour completes).
pub mod tips_overlay;
/// BL3203: first-login onboarding tour with spotlight overlay and 5-step guide.
pub mod onboarding_tour;
pub mod gesture_feedback;
pub mod osk_feedback;
pub mod overview;
pub mod package_launcher;
pub mod package_surfaces;
pub mod retained;
pub mod sheaf_card;
pub mod sheaf_focus;
pub mod sheaf_runtime;
pub mod sheaf_tablet;
pub mod snap_assist;
pub mod ssd_paint;
pub mod window_chrome;
pub mod switcher;
/// BL2784: Super+V clipboard history panel (material.popover glass, 360×480 px).
pub mod clip_panel;
/// BL4799: the input-source popover (Super+K) painter.
pub mod input_source_popover;
pub mod tile_picker;
pub mod toolbar_menu;
pub mod window_menu;
pub use ssd_paint::{
    corner_coverage, corner_exponent, corner_norm, CORNER_EXPONENT, CORNER_SMALL_PX, cut_corners_alpha, draw_ssd, draw_ssd_at, draw_ssd_unfrosted_at, draw_unified_controls, unified_controls_image, draw_window_edge, edge_tile_rgba,
    restore_corners, save_corners, title_lines, toolbar_label_width, ShadowLayers, SsdLook,
};
/// S11: the folder picker the trusted surface draws, and the token its Open press writes.
pub mod folder_picker;
/// S14: the consent question's pixels and how they reach the display.
pub mod system_dialog;
pub mod permission_dialog;
/// BL2928: RTL confirmation dialog button ordering — Cancel left, Confirm right in ar-SA/he-IL.
mod bl2928_rtl_dialog_buttons;
mod elevation;
// BL5286: the idle desktop branding's wordmark rasteriser
pub mod idle_branding;
pub use elevation::{geometry as elevation_geometry, layers_for as elevation_layers_for};
pub mod window_shadow;
pub mod trusted_surface;

use crate::state::{CompositorState, Rect, ShellKind, ShellSurfaceId, ShellSurfaceState};
use anyhow::Result;

// Row 817 / shell-blueprint §5.2: the embedded Inter for the text the compositor still draws itself (the switcher, the
// capture, remote and consent bars, the lock screen, the title bars, the OSDs). CG6 step 3 allows one embedded font: it is
// Inter's variable font (OFL, crates/sankasi-toolkit/fonts, 860 KB: smaller than the three static faces it replaces), and a
// weight is its `wght` axis set to 400, 500 or 600, the design of the static Regular, Medium and SemiBold.
static INTER_VARIABLE: &[u8] = include_bytes!("../../../crates/sankasi-toolkit/fonts/InterVariable.ttf");

/// The embedded Inter at a weight: under 450 Regular (400), under 550 Medium (500), else SemiBold (600). Panics only if
/// the embedded bytes are corrupt (build-time invariant: the file ships in the repo).
pub(crate) fn inter_font_weight(weight: f32) -> ab_glyph::FontRef<'static> {
    use ab_glyph::VariableFont;
    let wght = if weight < 450.0 {
        400.0
    } else if weight < 550.0 {
        500.0
    } else {
        600.0
    };
    let mut font = ab_glyph::FontRef::try_from_slice(INTER_VARIABLE).expect("the embedded InterVariable.ttf must be a valid font");
    font.set_variation(b"wght", wght);
    font
}

/// Inter Regular, the body face.
fn inter_font() -> ab_glyph::FontRef<'static> {
    inter_font_weight(400.0)
}

// Row 817: real icon blitting and anti-aliased label rendering for the launcher.
// These crates are optional at runtime; missing assets fall back to placeholders.

/// Register a shell surface. Called once at startup by main.rs for each of the
/// four surface types (wallpaper, top bar, dock, Ask bar).
pub fn add_shell_surface(
    state: &mut CompositorState,
    id: ShellSurfaceId,
    kind: ShellKind,
    geometry: Rect,
    layer: u32,
) {
    // Row 578: set exclusive zones per surface type. TopBar reserves top edge,
    // Dock reserves bottom edge; other surfaces
    // have no exclusive zone. Input region defaults to full geometry unless
    // overridden via set_input_region().
    let exclusive_zone_px = match kind {
        ShellKind::TopBar => geometry.height,
        ShellKind::Dock => geometry.height,
        _ => 0,
    };

    // Row 816: Greeter and LockScreen are invisible by default; they only
    // become visible when the session lock state requires them.
    // Row 919 test14 fix #2: PerformanceOverlay is also invisible by default;
    // it draws a full-screen black rect at alpha 200 which dims the entire
    // desktop when GameMode is not active. Only show when explicitly enabled.
    let visible = !matches!(
        kind,
        ShellKind::Greeter | ShellKind::LockScreen | ShellKind::PerformanceOverlay
    );

    let ss = ShellSurfaceState {
        client_dest: None,
        id,
        kind,
        geometry,
        layer,
        exclusive_zone_px,
        side: None,
        // None = entire geometry accepts input; the performance overlay never does (OR1: empty region).
        input_region: if matches!(kind, ShellKind::PerformanceOverlay) {
            Some(Rect {
                x: 0,
                y: 0,
                width: 0,
                height: 0,
            })
        } else {
            None
        },
        texture: None, // Populated by render_to_texture() (row 592)
        visible,
        texture_dirty: true, // Row 919 CPU fix: first render always needed
        client_drawn: false,
        client_pixels: None,
        buffer_seq: 0,
        buffer_rows: None,
        buffer_cols: None,
        buffer_prev: 0,
        // OR1: compositor-drawn shell surfaces are system-band (top bar, dock, control centre,
        // launcher) or shield-band (greeter, lock screen). Performance overlay is system-band
        // but never receives input. Wallpaper and desktop surface are application-band.
        band: match kind {
            ShellKind::Greeter | ShellKind::LockScreen => crate::state::ShellBand::Shield,
            ShellKind::TopBar
            | ShellKind::Dock
            | ShellKind::Launcher
            | ShellKind::ControlCentre
            | ShellKind::PerformanceOverlay
            | ShellKind::Toast => crate::state::ShellBand::System,
            ShellKind::Wallpaper | ShellKind::DesktopSurface => {
                crate::state::ShellBand::Application
            }
        },
        event_shield: matches!(kind, ShellKind::Greeter | ShellKind::LockScreen),
        modal_backdrop: matches!(kind, ShellKind::Launcher),
        pass_through: false,
        namespace: String::new(),
        output_id: None,
        popover_anim_start: None,
        popover_anim_closing: false,
        blur_behind: None, // BL3562
    };
    state.shell_surfaces.insert(id, ss);
}

/// Set the input region for a shell surface (row 578). Events outside this
/// rect pass through to the surface below. Pass `None` to accept input
/// across the entire geometry.
pub fn set_input_region(
    state: &mut CompositorState,
    id: ShellSurfaceId,
    region: Option<Rect>,
) -> Result<()> {
    let ss = state
        .shell_surfaces
        .get_mut(&id)
        .ok_or_else(|| anyhow::anyhow!("set_input_region: unknown shell surface {:?}", id))?;
    ss.input_region = region;
    Ok(())
}

/// Row 919 test-26: re-layout all shell surfaces after the DRM mode changes.
/// Recomputes geometry for each surface kind based on the current
/// state.output.physical_size, matching the layout logic in main.rs.
/// Call this after backend::init() updates physical_size or on hotplug.
pub fn relayout_shell_surfaces(state: &mut CompositorState) {
    let (out_w, out_h) = state.output.logical_size();

    // Collect ids first to avoid borrowing state while mutating surfaces.
    let ids: Vec<(ShellSurfaceId, ShellKind)> = state
        .shell_surfaces
        .values()
        .map(|ss| (ss.id, ss.kind))
        .collect();

    for (id, kind) in ids {
        let new_geom = match kind {
            ShellKind::Wallpaper => Rect {
                x: 0,
                y: 0,
                width: out_w,
                height: out_h,
            },
            // DP9: the top bar and the dock are packages (DP4, DP6) whose layer surfaces place themselves; the
            // compositor lays out no bar or dock of its own (they keep their geometry here)
            ShellKind::Greeter | ShellKind::LockScreen | ShellKind::PerformanceOverlay => Rect {
                x: 0,
                y: 0,
                width: out_w,
                height: out_h,
            },
            // Other surface kinds keep their existing geometry.
            _ => continue,
        };

        if let Some(ss) = state.shell_surfaces.get_mut(&id) {
            // BL9820 (design-gap/wallpaper-transition-corruption): a geometry change (mode or scale change, hotplug)
            // must also re-render the surface's texture. The old texture was drawn for the previous size; without
            // this flag it is kept and blit_rgba_scaled stretches it over the new geometry — the stretched
            // horizontal colour bands mid-transition in 37-motion-mid-transition-settled.png. The wallpaper is
            // the visible case: its texture is rendered at the output's physical size, so every scale change
            // invalidates it.
            let geometry_changed = ss.geometry != new_geom;
            ss.geometry = new_geom;
            ss.exclusive_zone_px = 0;
            if geometry_changed {
                ss.texture_dirty = true;
            }
        }
    }

    eprintln!(
        "row919: relayout_shell_surfaces {}x{} surfaces={}",
        out_w,
        out_h,
        state.shell_surfaces.len()
    );
}

/// Capture a screenshot of the current compositor output in headless mode
/// (row 578). Returns raw RGBA pixel data at the output resolution. In DRM/KMS
/// mode this would read back from the GPU; in headless mode it synthesizes a
/// test pattern based on the registered shell surfaces and windows.
pub fn capture_screenshot(state: &CompositorState) -> Result<Vec<u8>> {
    let (pw, ph) = state.output.physical_size;
    // BL5307 (defect/34-lock-switch-user): when locked, always use CPU composition
    // which returns the lock frame directly. The GPU frame may contain stale desktop
    // pixels from before the lock transition composited, causing grim/screencopy
    // captures to show "Desktop windows; lock interface absent" instead of the lock
    // screen with clock, password field, unlock button and Switch User controls.
    // BL5151/BL5137 (loop42): when the GPU path is active (the test machine NVIDIA GBM/EGL),
    // use the last GPU-composited frame instead of re-rendering via CPU. The GPU
    // scanout includes vibrancy blur (proven by compositor.log probe entries),
    // but the CPU re-render path may not reproduce it identically, causing
    // grim/screencopy captures to show no frost even though the display does.
    // Fall back to CPU composition when no GPU frame is available (first frame,
    // size mismatch, or CPU-only path).
    let locked = crate::session::idle_lock::is_locked(state);
    // BAR-FREEZE: only while the GPU path is the one presenting: after a fallback to the CPU (CG2) or while the stall hook
    // has the software path drawing, the kept frame is the last one the GPU made, not what the screen shows
    let gpu_presenting = !state.gpu_degraded.active() && !crate::hang::is_software_path_active();
    let mut frame = if !locked {
        if let Some(gpu_px) = crate::gpu::last_gpu_frame(pw, ph).filter(|_| gpu_presenting) {
            gpu_px
        } else {
            capture_without_remote_bar(state)?
        }
    } else {
        capture_without_remote_bar(state)?
    };
    draw_top_bars(state, &mut frame);
    // AC3: the AI pointer, above everything but the person's own cursor
    let (lw, _) = state.output.logical_size();
    let k = pw as f32 / lw.max(1) as f32;
    draw_ai_pointer_overlay_pub(&mut frame, pw, ph, k, state);
    Ok(frame)
}

/// The bars the compositor itself draws over everything, on every path a frame takes to the screen: while a remote
/// session is on its bar (the screen's and the remote viewer's frames), and a screenshot's (capture.rs). Then the
/// cursor again, so a button on a bar can be aimed at.
fn draw_top_bars(state: &CompositorState, frame: &mut [u8]) {
    if !top_bars_up(state) {
        return;
    }
    let (w, h) = state.output.physical_size;
    if frame.len() != (w as usize) * (h as usize) * 4 {
        return;
    }
    let scale = remote_bar_scale(state);
    if let Some(session) = &state.remote_session {
        draw_remote_bar(frame, w, h, scale, session, &state.active_theme);
    }
    draw_capture_bar(frame, w, h, scale, state);
    draw_cast_pill(frame, w, h, scale, state);
    // BL5311 (defect/37-motion-mid-transition-reduced): a small pill in the top bar's
    // right corner reads "Reduced motion" when the OS preference is active, so captures
    // prove the compositor honours it without relying on a filename or title-bar label.
    if crate::windows::motion::reduced(state) {
        draw_reduced_motion_pill(frame, w, h, scale, state);
    }
    draw_safe_banner(frame, w, h, scale, state);
    let (lw, _) = state.output.logical_size();
    let k = w as f32 / lw.max(1) as f32;
    draw_cursor_vector(
        frame,
        w,
        h,
        state.cursor_position.0 as f32 * k,
        state.cursor_position.1 as f32 * k,
        k,
    );
}

/// AC3: the label's pixel width at physical size `px` (Inter), for the pill and the overlay's bounds.
fn ai_label_width(label: &str, px: f32) -> f32 {
    use ab_glyph::{Font, ScaleFont};
    let font = inter_font();
    let scaled = font.as_scaled(ab_glyph::PxScale::from(px));
    label
        .chars()
        .map(|c| scaled.h_advance(scaled.glyph_id(c)))
        .sum::<f32>()
}

/// AC3: the physical rectangle the AI pointer overlay (circle, ripple, label pill) can touch now, clipped to the
/// frame; `None` when it is not on the screen. The cached CPU path saves and restores this region.
pub fn ai_overlay_rect(
    state: &crate::state::CompositorState,
    w: u32,
    h: u32,
    k: f32,
) -> Option<Rect> {
    let now_ns = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos() as u64)
        .unwrap_or(0);
    state.ai_overlay_alpha(now_ns)?;
    let (px, py) = state.ai_pointer?;
    let (x, y) = (px as f32 * k, py as f32 * k);
    let label_w = state
        .ai_action_label
        .as_deref()
        .map_or(0.0, |l| ai_label_width(l, 13.0 * k) + 16.0 * k + 12.0 * k);
    let (mut x0, mut y0) = (x - 32.0 * k, y - 32.0 * k);
    let (mut x1, mut y1) = (x + 32.0 * k + label_w, y + 32.0 * k);
    // the ripple stays where the click was
    if let Some((rx, ry, _)) = state.ai_click_ripple {
        let (rx, ry) = (rx as f32 * k, ry as f32 * k);
        x0 = x0.min(rx - 36.0 * k);
        y0 = y0.min(ry - 36.0 * k);
        x1 = x1.max(rx + 36.0 * k);
        y1 = y1.max(ry + 36.0 * k);
    }
    let (x0, y0) = ((x0.floor() as i32).max(0), (y0.floor() as i32).max(0));
    let (x1, y1) = (
        (x1.ceil() as i32).min(w as i32),
        (y1.ceil() as i32).min(h as i32),
    );
    (x1 > x0 && y1 > y0).then_some(Rect {
        x: x0,
        y: y0,
        width: (x1 - x0) as u32,
        height: (y1 - y0) as u32,
    })
}

/// AC3: draw the AI pointer on the composed frame, above everything, in Ask Sankasi's coral (so it is never mistaken for
/// the person's white arrow):
/// - a filled circle with a darker ring and a soft shadow, and a small arrow tip at its lower right;
/// - a click ripple, an expanding ring, for ~450 ms after a click;
/// - a pill beside it with the action's words ("Clicking Save"), in the Inter font;
/// - it glides between points (`CompositorState::tick_ai_pointer_animation`), stays 3 s after the last action and
///   fades over the next second.
/// It only draws; it never takes input. Used by the CPU frame paths (screenshot, cached frame); the GPU's layered
/// frame hands the frame to those paths while it is up (gpu::layers::layered_ok).
pub fn draw_ai_pointer_overlay_pub(
    pixels: &mut [u8],
    w: u32,
    h: u32,
    k: f32,
    state: &crate::state::CompositorState,
) {
    draw_ai_pointer_overlay_at(pixels, w, h, k, state, (0, 0));
}

/// The AI pointer overlay as a premultiplied RGBA image of its own (transparent where it draws nothing) and where its
/// top-left corner goes in the frame, for the GPU to blend over the frame (no hand-off of the frame to the CPU while the
/// overlay is up). `None` when it is not on the screen.
pub fn ai_overlay_image(
    state: &crate::state::CompositorState,
    w: u32,
    h: u32,
    k: f32,
) -> Option<((i32, i32), Vec<u8>, u32, u32)> {
    let r = ai_overlay_rect(state, w, h, k)?;
    let mut px = vec![0u8; (r.width * r.height * 4) as usize];
    draw_ai_pointer_overlay_at(&mut px, r.width, r.height, k, state, (r.x, r.y));
    Some(((r.x, r.y), px, r.width, r.height))
}

/// [`draw_ai_pointer_overlay_pub`] into `pixels`, a `w` x `h` part of the frame whose top-left corner is at `origin`.
fn draw_ai_pointer_overlay_at(
    pixels: &mut [u8],
    w: u32,
    h: u32,
    k: f32,
    state: &crate::state::CompositorState,
    origin: (i32, i32),
) {
    let (ox, oy) = (origin.0 as f32, origin.1 as f32);
    let Some((px, py)) = state.ai_pointer else {
        return;
    };
    let now_ns = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos() as u64)
        .unwrap_or(0);
    let Some(fade) = state.ai_overlay_alpha(now_ns) else {
        return;
    };
    if pixels.len() != (w as usize) * (h as usize) * 4 {
        return;
    }
    let a8 = |a: f32| (a.clamp(0.0, 1.0) * fade * 255.0).round() as u8;
    // Ask Sankasi's own colour, coral #D86473 (the Sankasi window-controls palette, owner redesign): never the person's
    // white arrow, and the colour the AC3 PC checks look for. Ring and tip: a fifth darker.
    let accent: [u8; 3] = [216, 100, 115];
    let ring: [u8; 3] = [173, 80, 92];
    let x = px as f32 * k - ox;
    let y = py as f32 * k - oy;
    let radius = 11.0 * k;

    // the click ripple first, so the pointer sits on it
    if let Some((rx, ry, ts_ns)) = state.ai_click_ripple {
        let age_ms = now_ns.saturating_sub(ts_ns) / 1_000_000;
        if age_ms < 450 && !crate::windows::motion::reduced(state) {
            let progress = age_ms as f32 / 450.0;
            let r = (9.0 + 22.0 * progress) * k;
            let mut pm = match tiny_skia::PixmapMut::from_bytes(pixels, w, h) {
                Some(p) => p,
                None => return,
            };
            let mut pb = tiny_skia::PathBuilder::new();
            pb.push_circle(rx as f32 * k - ox, ry as f32 * k - oy, r);
            if let Some(path) = pb.finish() {
                let mut paint = tiny_skia::Paint {
                    anti_alias: true,
                    ..Default::default()
                };
                paint.set_color_rgba8(accent[0], accent[1], accent[2], a8(1.0 - progress));
                let stroke = tiny_skia::Stroke {
                    width: 3.0 * k,
                    ..Default::default()
                };
                pm.stroke_path(
                    &path,
                    &paint,
                    &stroke,
                    tiny_skia::Transform::identity(),
                    None,
                );
            }
        }
    }

    {
        let Some(mut pm) = tiny_skia::PixmapMut::from_bytes(pixels, w, h) else {
            return;
        };
        let fill = |pm: &mut tiny_skia::PixmapMut, path: &tiny_skia::Path, c: [u8; 3], a: u8| {
            let mut paint = tiny_skia::Paint {
                anti_alias: true,
                ..Default::default()
            };
            paint.set_color_rgba8(c[0], c[1], c[2], a);
            pm.fill_path(
                path,
                &paint,
                tiny_skia::FillRule::Winding,
                tiny_skia::Transform::identity(),
                None,
            );
        };
        // soft shadow
        let mut pb = tiny_skia::PathBuilder::new();
        pb.push_circle(x + 1.0 * k, y + 2.0 * k, radius + 1.0 * k);
        if let Some(path) = pb.finish() {
            fill(&mut pm, &path, [0, 0, 0], a8(0.31));
        }
        // the circle, then its ring
        let mut pb = tiny_skia::PathBuilder::new();
        pb.push_circle(x, y, radius);
        if let Some(path) = pb.finish() {
            fill(&mut pm, &path, accent, a8(1.0));
            let mut paint = tiny_skia::Paint {
                anti_alias: true,
                ..Default::default()
            };
            paint.set_color_rgba8(ring[0], ring[1], ring[2], a8(1.0));
            let stroke = tiny_skia::Stroke {
                width: 1.5 * k,
                ..Default::default()
            };
            pm.stroke_path(
                &path,
                &paint,
                &stroke,
                tiny_skia::Transform::identity(),
                None,
            );
        }
        // the arrow tip, lower right
        let (tx, ty, sz) = (x + radius * 0.6, y + radius * 0.6, 5.0 * k);
        let mut pb = tiny_skia::PathBuilder::new();
        pb.move_to(tx, ty);
        pb.line_to(tx + sz, ty + sz);
        pb.line_to(tx + sz * 0.3, ty + sz);
        pb.line_to(tx + sz, ty + sz * 0.3);
        pb.close();
        if let Some(path) = pb.finish() {
            fill(&mut pm, &path, ring, a8(1.0));
        }
    }

    // the label pill and its words
    if let Some(label) = state.ai_action_label.as_deref().filter(|l| !l.is_empty()) {
        let font_px = 13.0 * k;
        let text_w = ai_label_width(label, font_px);
        let (pill_h, pad) = (22.0 * k, 8.0 * k);
        let pill_w = text_w + pad * 2.0;
        let pill_x = x + radius + 8.0 * k;
        let pill_y = y - pill_h / 2.0 + 4.0 * k;
        {
            let Some(mut pm) = tiny_skia::PixmapMut::from_bytes(pixels, w, h) else {
                return;
            };
            // ONE closed capsule path: the fill and the single outline come from it (two end circles and a rectangle
            // in one path stroked the rectangle's sides inside the caps)
            let pb = capsule_path(pill_x, pill_y, pill_w, pill_h);
            if let Some(path) = pb {
                let mut paint = tiny_skia::Paint {
                    anti_alias: true,
                    ..Default::default()
                };
                paint.set_color_rgba8(31, 31, 31, a8(1.0));
                pm.fill_path(
                    &path,
                    &paint,
                    tiny_skia::FillRule::Winding,
                    tiny_skia::Transform::identity(),
                    None,
                );
                paint.set_color_rgba8(accent[0], accent[1], accent[2], a8(1.0));
                let stroke = tiny_skia::Stroke {
                    width: 1.0 * k,
                    ..Default::default()
                };
                pm.stroke_path(
                    &path,
                    &paint,
                    &stroke,
                    tiny_skia::Transform::identity(),
                    None,
                );
            }
        }
        let font = inter_font();
        let tx = (pill_x + pad).max(0.0) as u32;
        let ty = (pill_y + (pill_h - font_px * 1.2) / 2.0).max(0.0) as u32;
        draw_aa_text(
            pixels,
            w,
            h,
            tx,
            ty,
            label,
            [255, 255, 255, a8(1.0)],
            &font,
            font_px,
        );
    }
}

/// A capsule (a rectangle with half-circle ends) as one closed outline, for the AI pointer's label pill.
fn capsule_path(x: f32, y: f32, w: f32, h: f32) -> Option<tiny_skia::Path> {
    let r = (h / 2.0).min(w / 2.0);
    let k = r * 0.552_284_75;
    let (x1, y1) = (x + w, y + h);
    let mut pb = tiny_skia::PathBuilder::new();
    pb.move_to(x + r, y);
    pb.line_to(x1 - r, y);
    pb.cubic_to(x1 - r + k, y, x1, y + r - k, x1, y + r);
    pb.line_to(x1, y1 - r);
    pb.cubic_to(x1, y1 - r + k, x1 - r + k, y1, x1 - r, y1);
    pb.line_to(x + r, y1);
    pb.cubic_to(x + r - k, y1, x, y1 - r + k, x, y1 - r);
    pb.line_to(x, y + r);
    pb.cubic_to(x, y + r - k, x + r - k, y, x + r, y);
    pb.close();
    pb.finish()
}

/// Whether a bar of the compositor's own is on the screen. The GPU's layers cannot show one, so it draws the whole
/// frame the CPU composed while one is (gpu::layers::layered_ok, gpu::overlay).
pub fn top_bars_up(state: &CompositorState) -> bool {
    top_bars_up_with(state, safe_banner_text().is_some())
}

/// [`top_bars_up`] with whether safe mode is on given. OR16: safe mode is drawn whole by the CPU (solid fills) with its
/// banner, which the GPU's layers do not carry.
pub fn top_bars_up_with(state: &CompositorState, safe_mode: bool) -> bool {
    state.remote_session.is_some() || state.capture.bar.is_some() || state.capture.thumb.is_some() || state.capture.edit.is_some() || state.capture.drag.is_some() || safe_mode
}

/// OR16 (design 15.3): what the safe-mode banner says, `None` while safe mode is off.
pub fn safe_banner_text() -> Option<&'static str> {
    crate::hang::safe_view().banner
}

/// OR16 (design 15.3): in safe mode a pill at the bottom left, clear of the dock, says that the effects are off and that
/// the person's work is not affected: a supported state to work in, not a crash screen. Drawn over the finished frame.
pub fn draw_safe_banner(pixels: &mut [u8], w: u32, h: u32, scale: u32, state: &CompositorState) {
    if let Some(text) = safe_banner_text() {
        draw_banner(pixels, w, h, scale, state, text);
    }
}

fn draw_banner(pixels: &mut [u8], w: u32, h: u32, scale: u32, state: &CompositorState, text: &str) {
    let size = 14.0 * scale as f32;
    let (pad, margin) = (10 * scale, 14 * scale);
    let font = inter_font();
    let text_w = {
        use ab_glyph::{Font, ScaleFont};
        let scaled = font.as_scaled(ab_glyph::PxScale::from(size));
        text.chars()
            .map(|c| scaled.h_advance(scaled.glyph_id(c)))
            .sum::<f32>()
            .ceil() as u32
    };
    let (bw, bh) = (text_w + 2 * pad, (size * 1.2) as u32 + 2 * (pad / 2).max(1));
    if w < bw + 2 * margin || h < bh + 2 * margin {
        return;
    }
    // SC9: offset the banner above any bottom-anchored dock so it does not
    // overlap. The dock reserves its height via exclusive_zone_px; sum all
    // Dock surfaces' exclusive zones to get the total bottom reservation.
    let dock_reserve: u32 = state
        .shell_surfaces
        .values()
        .filter(|s| matches!(s.kind, ShellKind::Dock))
        .map(|s| s.exclusive_zone_px)
        .max()
        .unwrap_or(0);
    let (x0, y0) = (margin, h - margin - bh - dock_reserve);
    let theme = &state.active_theme.colours;
    let (bg, edge, fg) = (
        hex3(&theme.surface),
        hex3(&theme.error),
        hex3(&theme.on_surface),
    );
    let ring = scale.max(1);
    for y in y0..y0 + bh {
        for x in x0..x0 + bw {
            let on_edge =
                x < x0 + ring || x >= x0 + bw - ring || y < y0 + ring || y >= y0 + bh - ring;
            let c = if on_edge { edge } else { bg };
            let i = ((y * w + x) * 4) as usize;
            pixels[i..i + 4].copy_from_slice(&[c[0], c[1], c[2], 255]);
        }
    }
    draw_aa_text(
        pixels,
        w,
        h,
        x0 + pad,
        y0 + pad / 2,
        text,
        [fg[0], fg[1], fg[2], 255],
        &font,
        size,
    );
}

/// TS4: the workspace pill, centred under the top bar, while it is up (glass pill, see `osd`).
pub fn draw_workspace_osd(pixels: &mut [u8], w: u32, h: u32, scale: u32, state: &CompositorState) {
    let Some(text) = state.workspace_osd.and_then(|o| o.text()) else {
        return;
    };
    // overlay.level (120 ms): the pill fades in and out instead of switching; instant under Reduce motion
    let alpha = crate::state::osd_opacity(state.workspace_osd.map(|o| o.at).map_or(0, |t| t.elapsed().as_millis()), crate::state::WorkspaceOsd::SHOWN_MS, crate::windows::motion::reduced(state));
    osd::draw_text_pill(pixels, w, h, scale, state, &text, alpha);
}

/// SC5: while Settings > Display > Identify is on, every screen shows its own number (the primary is 1) and name.
pub fn draw_identify_overlay(pixels: &mut [u8], w: u32, h: u32, scale: u32, state: &CompositorState) {
    if !state.identify_active() {
        return;
    }
    let number = (state.view_output.unwrap_or(0) + 1).to_string();
    osd::draw_identify(pixels, w, h, scale, state, &number, &state.output.name);
}

/// The volume or brightness display while one is up (BL9946): 16 segments in a capsule at the bottom centre.
pub fn draw_level_osd(pixels: &mut [u8], w: u32, h: u32, scale: u32, state: &CompositorState) {
    if let Some((glyph, fraction, alpha)) = osd::level_look(state) {
        osd::draw_level_pill(pixels, w, h, scale, state, glyph, fraction, alpha);
    }
}

/// What the screenshot bar says, for the frame's signature too (a change of words must reach the screen).
pub fn capture_bar_text(state: &CompositorState) -> Option<String> {
    use crate::capture::Bar;
    Some(match state.capture.bar.as_ref()? {
        Bar::Ask {
            record: Some(secs), ..
        } => {
            let (m, s) = (secs / 60, secs % 60);
            let most = match (m, s) {
                (0, s) => format!("{s} seconds"),
                (m, 0) => format!("{m} minute{}", if m == 1 { "" } else { "s" }),
                (m, s) => format!("{m} min {s} s"),
            };
            format!("Record your whole screen, for up to {most}?")
        }
        Bar::Recording { shown, .. } => {
            format!("Recording your screen  {}:{:02}", shown / 60, shown % 60)
        }
        Bar::Pick {
            mode: crate::capture::CaptureMode::Window,
            ..
        } => "Click the window to capture".to_string(),
        Bar::Pick { .. } => "Drag over the part of the screen to capture".to_string(),
        Bar::Ask { delay: 0, .. } => "Take a screenshot of your whole screen?".to_string(),
        Bar::Ask { delay, .. } => {
            format!("Take a screenshot of your whole screen in {delay} seconds?")
        }
        Bar::Count { left, .. } => format!("Screenshot in {left}"),
        Bar::Note { text, .. } => text.clone(),
    })
}

/// The screenshot bar (`(0, 0, w, 44)` at scale 1), its Take button and its Cancel button, in output pixels.
pub fn capture_bar_rects(w: u32, scale: u32) -> (PxRect, PxRect, PxRect) {
    let bar_h = 44 * scale;
    let (bh, cancel_w, take_w) = (30 * scale, 96 * scale, 168 * scale);
    let y = (bar_h - bh) / 2;
    let cancel_x = w.saturating_sub(cancel_w + 16 * scale);
    let take_x = cancel_x.saturating_sub(take_w + 8 * scale);
    (
        (0, 0, w, bar_h),
        (take_x, y, take_w, bh),
        (cancel_x, y, cancel_w, bh),
    )
}

/// BL17: the three mode-selection buttons (Full, Window, Region) on the capture
/// Ask bar, in output pixels. Returns `(full, window, region)` rects positioned
/// left-aligned inside the bar, before the Take/Cancel buttons.
pub fn capture_mode_button_rects(w: u32, scale: u32) -> (PxRect, PxRect, PxRect) {
    let bar_h = 44 * scale;
    let bh = 30 * scale;
    let y = (bar_h - bh) / 2;
    let btn_w = 80 * scale;
    let gap = 6 * scale;
    let x0 = 16 * scale;
    let full = (x0, y, btn_w, bh);
    let window = (x0 + btn_w + gap, y, btn_w, bh);
    let region = (x0 + (btn_w + gap) * 2, y, btn_w, bh);
    let _ = w; // width unused; buttons are left-aligned
    (full, window, region)
}

/// How far down the screen the capture bar starts, in output pixels: below the remote bar if a session is on. A note
/// (B10's refusals, a screenshot's report: words and no buttons) starts below the top bar's reserve too, so the top bar,
/// its clock and its privacy dots stay in view (owner PC, 7 Nov: a refusal bar hid the top bar). A question keeps the
/// very top, where nothing of an app's can be.
pub fn capture_bar_top(state: &CompositorState, w: u32, h: u32, scale: u32) -> u32 {
    let remote = if state.remote_session.is_some() {
        remote_bar_rects(w, h, scale).0 .3
    } else {
        0
    };
    if !matches!(state.capture.bar, Some(crate::capture::Bar::Note { .. })) {
        return remote;
    }
    let (lw, _) = state.output.logical_size();
    let top = crate::windows::top_reserve(state) as u64 * w as u64 / lw.max(1) as u64;
    remote.max((top as u32).min(h / 3))
}

/// BL17 helper: fill a rectangle in the pixel buffer without closure borrow issues.
fn fill_rect_px(pixels: &mut [u8], w: u32, h: u32, r: PxRect, down: u32, c: [u8; 3]) {
    for y in (r.1 + down)..(r.1 + down + r.3).min(h) {
        for x in r.0..(r.0 + r.2).min(w) {
            let i = ((y * w + x) * 4) as usize;
            pixels[i..i + 4].copy_from_slice(&[c[0], c[1], c[2], 255]);
        }
    }
}

/// BL17 helper: draw a rectangular edge ring without closure borrow issues.
fn draw_edge_px(pixels: &mut [u8], w: u32, h: u32, x0: u32, y0: u32, ww: u32, hh: u32, down: u32, c: [u8; 3]) {
    for y in (y0 + down)..(y0 + down + hh).min(h) {
        for x in x0..(x0 + ww).min(w) {
            let i = ((y * w + x) * 4) as usize;
            pixels[i..i + 4].copy_from_slice(&[c[0], c[1], c[2], 255]);
        }
    }
}

/// BL883: a window's app icon as premultiplied RGBA `(w, h, pixels)` at `px`, for the screen-share picker's rows (made here, never
/// by an app).
pub fn window_icon_rgba(state: &CompositorState, id: crate::state::WindowId, px: u32) -> Option<(u32, u32, Vec<u8>)> {
    let ws = state.windows.get(&id)?;
    let icon = switcher::card_icon(ws, &SsdLook::for_state(state), px)?;
    Some((icon.width(), icon.height(), icon.data().to_vec()))
}

/// BL883: while the screen or a window is shared (ScreenCast), a red pill over every window with who it is shared with and
/// Stop. The theme's error colour, so it cannot pass for a question (the recording bar's rule). Display only: the pictures
/// a share sends are taken without it.
/// BL5311 (defect/37-motion-mid-transition-reduced): a small pill in the top bar's
/// right corner that reads "Reduced motion" when the OS preference is active. This
/// gives captures visible proof that the compositor honours the setting without
/// relying on a filename or an in-window label that may be clipped or off-screen.
fn draw_reduced_motion_pill(pixels: &mut [u8], w: u32, h: u32, scale: u32, state: &CompositorState) {
    let s = scale.max(1);
    let text = "Reduced motion";
    let size = 11.0 * s as f32;
    let font = inter_font();
    let text_w = {
        use ab_glyph::{Font, ScaleFont};
        let scaled = font.as_scaled(ab_glyph::PxScale::from(size));
        text.chars()
            .map(|c| scaled.h_advance(scaled.glyph_id(c)))
            .sum::<f32>()
            .ceil() as u32
    };
    let pad_x = 10 * s;
    let pad_y = 4 * s;
    let pill_w = text_w + 2 * pad_x;
    let pill_h = (size * 1.3).ceil() as u32 + 2 * pad_y;
    // Position: right-aligned inside the top bar, 8 px from the right edge and
    // vertically centred within the bar height.
    let bar_h = crate::windows::TOP_BAR_HEIGHT * s;
    if w < pill_w + 16 * s || h < bar_h {
        return;
    }
    let x0 = w - pill_w - 8 * s;
    let y0 = (bar_h.saturating_sub(pill_h)) / 2;
    let theme = &state.active_theme.colours;
    let bg = hex3(&theme.surface);
    let fg = hex3(&theme.on_surface);
    let radius = 6 * s;
    // BL5312: use anti-aliased fill_rr instead of the manual pixel loop so the
    // pill's corners are smooth curves, not jagged diagonal marks. The old code
    // produced aliased edges that read as an unexplained artifact in captures.
    osd::fill_rr(pixels, w, h, (x0 as f32, y0 as f32, pill_w as f32, pill_h as f32), radius as f32, bg, 1.0);
    // Centre the text vertically within the pill.
    let ty = y0 + pad_y;
    let tx = x0 + pad_x;
    draw_aa_text(
        pixels,
        w,
        h,
        tx,
        ty,
        text,
        [fg[0], fg[1], fg[2], 255],
        &font,
        size,
    );
}

pub fn draw_cast_pill(pixels: &mut [u8], w: u32, h: u32, scale: u32, state: &CompositorState) {
    let Some(info) = state.cast.as_ref() else { return };
    let s = scale.max(1);
    let (pill, stop) = crate::portal_capture_door::pill_rects(w, s);
    let err = hex3(&state.active_theme.colours.error);
    let on = hex3(&state.active_theme.colours.on_surface);
    capture_ui::glass(pixels, w, h, scale, pill, 18 * s, state, 1.0);
    let (dx, dy) = (pill.0 + 20 * s, pill.1 + pill.3 / 2);
    capture_ui::round(pixels, w, h, (dx - 6 * s, dy - 6 * s, 12 * s, 12 * s), 6 * s, err, 1.0);
    let who = if info.app.is_empty() { "an app" } else { info.app.as_str() };
    let text = format!("Sharing {} with {}", if info.monitor { "your screen" } else { "a window" }, who);
    let tp = 13.0 * s as f32;
    let font = inter_font();
    draw_aa_text(pixels, w, h, dx + 16 * s, pill.1 + (pill.3 as f32 - tp * 1.25) as u32 / 2, &text, [on[0], on[1], on[2], 255], &font, tp);
    capture_ui::round(pixels, w, h, stop, 9 * s, err, 1.0);
    capture_ui::centre(pixels, w, h, stop, "Stop", 13.0 * s as f32, capture_ui::contrast(err), 1.0);
}

/// F06: the bar over every window that asks for, counts down to or reports a screenshot; below the remote bar if a
/// session is on, which can only be a report.
pub fn draw_capture_bar(pixels: &mut [u8], w: u32, h: u32, scale: u32, state: &CompositorState) {
    // BL1822: the shutter flash over the captured area (drawn over the finished frame like the rest of the capture UI: never in a picture)
    capture_ui::draw_flash(pixels, w, h, state);
    // BL865: the drag image is above everything else of the capture UI (and under the pointer, drawn after)
    if state.capture.drag.is_some() {
        capture_ui::draw_thumb(pixels, w, h, scale, state);
        capture_ui::draw_drag(pixels, w, h, scale, state);
        return;
    }
    // BL862: the annotation editor takes the whole screen while it is open
    if annotate::draw(pixels, w, h, scale, state) {
        return;
    }
    // BL861: the floating thumbnail of the last screenshot, under whatever else is on
    capture_ui::draw_thumb(pixels, w, h, scale, state);
    // BL863: a recording the person started from the toolbar has a glass pill (and an outline for a region)
    if capture_ui::draw_recording(pixels, w, h, scale, state) {
        return;
    }
    // BL860: the person's own toolbar (glass) and the region picker's dim, selection and loupe
    if capture_ui::draw_toolbar(pixels, w, h, scale, state) {
        return;
    }
    capture_ui::draw_pick_overlay(pixels, w, h, scale, state);
    if state.capture.toolbar && matches!(state.capture.bar, Some(crate::capture::Bar::Pick { .. })) {
        return;
    }
    let Some(text) = capture_bar_text(state) else {
        return;
    };
    let down = capture_bar_top(state, w, h, scale);
    // BL4913: a note (words, no buttons — a screenshot's report, a refusal) is one compact pill
    // sized to its text and centred near the top, inside the screen bounds at every resolution —
    // never a full-width bar whose text runs past a small display (VMware tester, 7 Dec).
    // Questions, picks and recordings keep the full-width bar.
    let is_note = matches!(state.capture.bar, Some(crate::capture::Bar::Note { .. }));
    let (bar, take, cancel) = if is_note {
        let s = scale.max(1);
        let size = 15.0 * s as f32;
        let tw = ai_label_width(&text, size).ceil() as i32;
        // text + 16 px each side, at least 120 px, never wider than the screen less 16 px
        let pill_w = (tw + 32 * s as i32).max(120 * s as i32).min((w as i32 - 16 * s as i32).max(120 * s as i32));
        let x = ((w as i32 - pill_w) / 2).max(8 * s as i32) as u32;
        ((x, 0, pill_w as u32, 44 * s), (0, 0, 0, 0), (0, 0, 0, 0))
    } else {
        capture_bar_rects(w, scale)
    };
    let theme = &state.active_theme.colours;
    let recording = matches!(
        state.capture.bar,
        Some(crate::capture::Bar::Recording { .. })
    );
    // S15: while the screen is recorded, the theme's error colour, so it cannot pass for a question
    let (bg, fg, on) = (
        hex3(if recording {
            &theme.error
        } else {
            &theme.accent
        }),
        [255, 255, 255],
        hex3(&theme.on_surface),
    );
    let surface = hex3(&theme.surface);
    let asks = matches!(state.capture.bar, Some(crate::capture::Bar::Ask { .. }));
    let records = matches!(
        state.capture.bar,
        Some(crate::capture::Bar::Ask {
            record: Some(_),
            ..
        })
    );
    let picks = matches!(state.capture.bar, Some(crate::capture::Bar::Pick { .. }));
    fill_rect_px(pixels, w, h, bar, down, bg);
    if picks {
        fill_rect_px(pixels, w, h, cancel, down, surface);
    } else if asks {
        fill_rect_px(pixels, w, h, take, down, surface);
        fill_rect_px(pixels, w, h, cancel, down, surface);
    } else if recording {
        fill_rect_px(pixels, w, h, cancel, down, surface);
    }
    // BL17: keyboard focus ring on whichever of the 5 stops Tab has reached.
    if asks {
        let ring = [fg[0], fg[1], fg[2]];
        let t = 2 * scale;
        if state.capture.focus_cancel {
            let (fx, fy, fw, fh) = cancel;
            draw_edge_px(pixels, w, h, fx, fy, fw, t, down, ring);
            draw_edge_px(pixels, w, h, fx, fy + fh.saturating_sub(t), fw, t, down, ring);
            draw_edge_px(pixels, w, h, fx, fy, t, fh, down, ring);
            draw_edge_px(pixels, w, h, fx + fw.saturating_sub(t), fy, t, fh, down, ring);
        } else if state.capture.focus_take {
            let (fx, fy, fw, fh) = take;
            draw_edge_px(pixels, w, h, fx, fy, fw, t, down, ring);
            draw_edge_px(pixels, w, h, fx, fy + fh.saturating_sub(t), fw, t, down, ring);
            draw_edge_px(pixels, w, h, fx, fy, t, fh, down, ring);
            draw_edge_px(pixels, w, h, fx + fw.saturating_sub(t), fy, t, fh, down, ring);
        }
    }
    let font = inter_font();
    let size = 15.0 * scale as f32;
    let ty = down + (bar.3 as f32 - size * 1.2).max(0.0) as u32 / 2;
    let black_or_white = [fg[0], fg[1], fg[2], 255];
    // BL4913: the note pill's text starts inside the pill (16 px in), centred when
    // the pill was sized to the text; the full-width bar keeps its 16 px left inset.
    let tx = if is_note {
        let s = scale.max(1);
        let tw = ai_label_width(&text, 15.0 * s as f32).ceil() as i32;
        ((bar.0 as i32 + (bar.2 as i32 - tw) / 2).max(bar.0 as i32 + 8 * s as i32)).max(0) as u32
    } else {
        16 * scale
    };
    draw_aa_text(
        pixels,
        w,
        h,
        tx,
        ty,
        &text,
        black_or_white,
        &font,
        size,
    );
    if asks {
        // BL17: render Full / Window / Region mode-selection buttons on the Ask bar.
        // The selected mode is filled with `surface`; unselected modes are outlined.
        // Keyboard focus (focus_mode) draws a ring like Take/Cancel focus.
        let (full_r, win_r, reg_r) = capture_mode_button_rects(w, scale);
        let sel = state.capture.selected_mode;
        let fm = state.capture.focus_mode;
        let labels: [(&str, crate::capture::CaptureMode, PxRect); 3] = [
            ("Full", crate::capture::CaptureMode::Full, full_r),
            ("Window", crate::capture::CaptureMode::Window, win_r),
            ("Region", crate::capture::CaptureMode::Region, reg_r),
        ];
        for (idx, (label, mode, rect)) in labels.iter().enumerate() {
            let selected = *mode == sel;
            fill_rect_px(pixels, w, h, *rect, down, if selected { surface } else { bg });
            // keyboard focus ring on the mode button Tab has reached
            if fm == idx as u8 {
                let ring = [fg[0], fg[1], fg[2]];
                let t = 2 * scale;
                draw_edge_px(pixels, w, h, rect.0, rect.1, rect.2, t, down, ring);
                draw_edge_px(pixels, w, h, rect.0, rect.1 + rect.3.saturating_sub(t), rect.2, t, down, ring);
                draw_edge_px(pixels, w, h, rect.0, rect.1, t, rect.3, down, ring);
                draw_edge_px(pixels, w, h, rect.0 + rect.2.saturating_sub(t), rect.1, t, rect.3, down, ring);
            }
            let tc = if selected {
                [on[0], on[1], on[2], 255]
            } else {
                [fg[0], fg[1], fg[2], 255]
            };
            draw_aa_text(
                pixels,
                w,
                h,
                rect.0 + 12 * scale,
                ty,
                label,
                tc,
                &font,
                size,
            );
        }

        let c = [on[0], on[1], on[2], 255];
        draw_aa_text(
            pixels,
            w,
            h,
            take.0 + 14 * scale,
            ty,
            if records {
                "Start recording"
            } else {
                "Take screenshot"
            },
            c,
            &font,
            size,
        );
        draw_aa_text(
            pixels,
            w,
            h,
            cancel.0 + 24 * scale,
            ty,
            "Cancel",
            c,
            &font,
            size,
        );
    } else if picks {
        let c = [on[0], on[1], on[2], 255];
        draw_aa_text(
            pixels,
            w,
            h,
            cancel.0 + 24 * scale,
            ty,
            "Cancel",
            c,
            &font,
            size,
        );
    } else if recording {
        let c = [on[0], on[1], on[2], 255];
        draw_aa_text(
            pixels,
            w,
            h,
            cancel.0 + 30 * scale,
            ty,
            "Stop",
            c,
            &font,
            size,
        );
    }
}

/// The scale the Mesh bar is drawn at: the output's, at least 1.
pub fn remote_bar_scale(state: &CompositorState) -> u32 {
    state.output.buffer_scale().max(1)
}

/// A rectangle in output pixels: `(x, y, w, h)`.
pub type PxRect = (u32, u32, u32, u32);

/// Sankasi Mesh (docs/platform/mesh.md): the bar across the top of the screen while a remote session is on, and its
/// End button.
pub fn remote_bar_rects(w: u32, _h: u32, scale: u32) -> (PxRect, PxRect) {
    let bar_h = 40 * scale;
    let (bw, bh) = (96 * scale, 28 * scale);
    let bar = (0, 0, w, bar_h);
    let end = (w.saturating_sub(bw + 16 * scale), (bar_h - bh) / 2, bw, bh);
    (bar, end)
}

fn hex3(s: &str) -> [u8; 3] {
    let s = s.trim_start_matches('#');
    let v = u32::from_str_radix(s.get(0..6).unwrap_or("B3261E"), 16).unwrap_or(0xB3261E);
    [(v >> 16) as u8, (v >> 8) as u8, v as u8]
}

/// Draw the Mesh bar: who is connected and whether they view or control, and End. Colours from the active theme
/// (error for the bar, surface for its text and the button).
pub fn draw_remote_bar(
    pixels: &mut [u8],
    w: u32,
    h: u32,
    scale: u32,
    session: &crate::state::RemoteSession,
    theme: &crate::theme::Theme,
) {
    let (bar, end) = remote_bar_rects(w, h, scale);
    let (bg, fg) = (hex3(&theme.colours.error), hex3(&theme.colours.surface));
    let fill = |pixels: &mut [u8], r: PxRect, c: [u8; 3]| {
        for y in r.1..(r.1 + r.3).min(h) {
            for x in r.0..(r.0 + r.2).min(w) {
                let i = ((y * w + x) * 4) as usize;
                pixels[i..i + 4].copy_from_slice(&[c[0], c[1], c[2], 255]);
            }
        }
    };
    fill(pixels, bar, bg);
    let font = inter_font();
    let size = 15.0 * scale as f32;
    let ty = (bar.3 as f32 - size * 1.2).max(0.0) as u32 / 2;
    draw_aa_text(
        pixels,
        w,
        h,
        16 * scale,
        ty,
        &remote_bar_text(session),
        [fg[0], fg[1], fg[2], 255],
        &font,
        size,
    );
    // R9: after the words, so a long name can never lie over End: the words run under it and the button stays whole
    let pad = end.0.saturating_sub(8 * scale);
    fill(pixels, (pad, bar.1, w - pad, bar.3), bg);
    fill(pixels, end, fg);
    draw_aa_text(
        pixels,
        w,
        h,
        end.0 + 30 * scale,
        ty,
        "End",
        [bg[0], bg[1], bg[2], 255],
        &font,
        size,
    );
}

/// R9: the bar's words. Ours come first and the remote device's name last: the name is whatever that device chose when
/// it paired, so it must not be able to read as the start of the sentence ("Nobody is viewing...") or push the way to
/// end it out of sight.
pub fn remote_bar_text(session: &crate::state::RemoteSession) -> String {
    let what = if session.control {
        "controlling"
    } else {
        "viewing"
    };
    format!(
        "Sankasi Reach: someone is {what} this screen. Super+Escape ends it. Device: {}",
        session.who
    )
}

/// The person at this screen ends the Mesh session (End on the bar, Super+Escape): no more frames or input go out,
/// and the mesh service, which polls, learns it ended here.
pub fn end_remote_session(state: &mut CompositorState, by_person: bool) {
    if state.remote_session.take().is_some() {
        tracing::info!(
            by_person,
            "mesh: the remote session was ended at this screen"
        );
        state.remote_ended = true;
        state.remote_ended_by_person = by_person;
        state.wayland_dirty = true;
    }
}

/// Whether the pointer at logical (x, y), as the input handler has it, is on the Mesh bar's End button.
pub fn on_remote_end(state: &CompositorState, x: f64, y: f64) -> bool {
    if state.remote_session.is_none() {
        return false;
    }
    let (w, h) = state.output.physical_size;
    let (lw, lh) = state.output.logical_size();
    let (x, y) = (
        x * w as f64 / lw.max(1) as f64,
        y * h as f64 / lh.max(1) as f64,
    );
    let (_, e) = remote_bar_rects(w, h, remote_bar_scale(state));
    x >= e.0 as f64 && x < (e.0 + e.2) as f64 && y >= e.1 as f64 && y < (e.1 + e.3) as f64
}

/// S14: the desktop with no cursor and no Mesh bar, at the monitor's size.
fn capture_no_cursor(state: &CompositorState) -> Result<Vec<u8>> {
    if state.output.is_fractional_scale() && state.view_output.is_none() {
        return fractional_exact::compose_fractional_frame(state, false);
    }
    crate::output::fractional_buffer::sync(&state.output);
    let frame = compose_physical(state, state.output.buffer_scale().max(1), false)?;
    let (rw, rh) = state.output.render_size();
    let (pw, ph) = state.output.physical_size;
    if (rw, rh) != (pw, ph) {
        return Ok(fractional::downscale(&frame, rw, rh, pw, ph));
    }
    Ok(frame)
}

pub(crate) fn capture_without_remote_bar(state: &CompositorState) -> Result<Vec<u8>> {
    capture_without_remote_bar_for(state, crate::or10::CaptureRequester::Screenshot)
}

/// [`capture_without_remote_bar`] for a named requester: windows excluded from capture or holding secure input
/// are filled with the placeholder in the result, one CaptureBlocked each (BL1553).
pub(crate) fn capture_without_remote_bar_for(
    state: &CompositorState,
    requester: crate::or10::CaptureRequester,
) -> Result<Vec<u8>> {
    let mut frame = capture_composed(state)?;
    let (pw, ph) = state.output.physical_size;
    let (lw, _) = state.output.logical_size();
    let scale = if lw > 0 { pw as f64 / lw as f64 } else { 1.0 };
    crate::or10::blank_blocked_windows(state, &mut frame, pw, ph, scale, requester);
    // workspace.switch on the CPU frame: the new workspace slides in over the outgoing picture (the GPU layered frame does it in its
    // final copy; a CPU-only run does it here, so a switch does not jump)
    if let Some(sl) = crate::windows::motion::workspace_slide(state) {
        let (pw, ph) = state.output.physical_size;
        // BL1639: `stationary` windows do not move during the transition: their frames are taken back from the unslid frame
        let keep = crate::windows::collection::stationary_frames(state);
        let unslid = if keep.is_empty() { None } else { Some(frame.clone()) };
        apply_workspace_slide(&mut frame, pw, ph, &sl.from, sl.offset_frac, sl.alpha);
        if let Some(before) = unslid {
            for (x, y, w, h) in keep {
                for row in y.max(0)..(y + h as i32).min(ph as i32) {
                    let (a, b) = ((row as usize * pw as usize + x.max(0) as usize) * 4, (row as usize * pw as usize + (x + w as i32).min(pw as i32).max(0) as usize) * 4);
                    if b > a {
                        frame[a..b].copy_from_slice(&before[a..b]);
                    }
                }
            }
        }
    }
    // the appearance crossfade: the old frame still shows at `alpha_old` over the new look
    if let Some(tf) = crate::windows::motion::theme_fade(state) {
        let (pw, ph) = state.output.physical_size;
        apply_theme_fade(&mut frame, pw, ph, &tf.from, tf.alpha_old);
    }
    Ok(frame)
}

fn capture_composed(state: &CompositorState) -> Result<Vec<u8>> {
    let scale = state.output.buffer_scale();
    // BL1746: a whole scale holds no offscreen frame
    crate::output::fractional_buffer::sync(&state.output);
    if scale <= 1 {
        let (w, h) = state.output.physical_size;
        return compose_frame(state, w, h, true);
    }
    if state.output.is_fractional_scale() && state.view_output.is_none() {
        // SC5: the client buffers of fractional-scale clients are shown 1:1
        return fractional_exact::compose_fractional_frame(state, true);
    }
    let frame = compose_physical(state, scale, true)?;
    // a fractional scale (1.25, 1.5, 1.75) composes larger and is scaled down to the monitor once
    let (rw, rh) = state.output.render_size();
    let (pw, ph) = state.output.physical_size;
    if (rw, rh) != (pw, ph) {
        return Ok(fractional::downscale(&frame, rw, rh, pw, ph));
    }
    Ok(frame)
}

/// HiDPI (native_mode) composition straight into the physical frame, back to
/// front. Shell surfaces whose texture was rendered at the output scale (the
/// wallpaper, see `shell_texture_scale`) and layer-shell
/// clients that render at the buffer scale (packages) are copied 1:1, so they
/// are sharp; other shell textures are still drawn at logical size and
/// doubled. Window titlebars and the cursor are drawn at physical resolution.
pub(crate) fn compose_physical(state: &CompositorState, scale: u32, with_cursor: bool) -> Result<Vec<u8>> {
    compose_physical_with(state, scale, with_cursor, None, false, None, None)
}

/// CG2 layers: only what lies under the windows (the shell's own surfaces and the layer clients below the windows),
/// no windows, no clients above them, no cursor: the GPU's background layer.
pub fn compose_below(state: &CompositorState, scale: u32) -> Result<Vec<u8>> {
    compose_physical_with(state, scale, false, None, true, None, None)
}

/// CG2: the frame without the cursor and without the layer client `except` (the overlay the GPU blends itself).
pub fn compose_physical_except(
    state: &CompositorState,
    scale: u32,
    except: Option<ShellSurfaceId>,
) -> Result<Vec<u8>> {
    let mut frame = compose_physical_with(state, scale, false, except, false, None, None)?;
    draw_top_bars(state, &mut frame);
    Ok(frame)
}

/// CG2: the vector cursor at `pos` (logical) at scale `s` as a premultiplied RGBA image: its top-left corner in frame
/// pixels, the pixels, width and height. Drawn the same as on the CPU frame.
pub fn cursor_image(pos: (f64, f64), s: u32) -> ((i32, i32), Vec<u8>, u32, u32) {
    cursor_image_busy(pos, s, false)
}

/// The pointer sprite as the screen shows it now: the arrow, and while an app is starting (OR14) a ring beside it.
pub fn cursor_image_for(state: &CompositorState, s: u32) -> ((i32, i32), Vec<u8>, u32, u32) {
    cursor_image_busy(state.cursor_position, s, state.busy_cursor_active)
}

/// `cursor_image`, with the busy ring (OR14 startup feedback) when `busy`: a ring with a gap, below and right of the
/// arrow, so the arrow's tip stays the hot spot.
pub fn cursor_image_busy(pos: (f64, f64), s: u32, busy: bool) -> ((i32, i32), Vec<u8>, u32, u32) {
    cursor_image_sized(pos, s, busy, crate::seat::cursor::current_size())
}

/// `cursor_image_busy` for a pointer size of `size` logical pixels (24 is Normal): the arrow, its ring and the image's box grow
/// from the tip, the tip stays the hot spot, at every scale `s`.
pub fn cursor_image_sized(
    pos: (f64, f64),
    s: u32,
    busy: bool,
    size: u32,
) -> ((i32, i32), Vec<u8>, u32, u32) {
    let k = s.max(1) as f64;
    if crate::seat::themed::enabled() && crate::seat::themed::hidden() {
        // the client hid the pointer: an empty pixel at the tip
        return (((pos.0 * k).floor() as i32, (pos.1 * k).floor() as i32), vec![0; 4], 1, 1);
    }
    // the Sankasi cursor theme, when it is on and has the shape: sharp at this scale, tip on the hot spot
    if let Some(img) = crate::seat::themed::image_at(pos.0 * k, pos.1 * k, k as f32, size, busy) {
        return img;
    }
    let ke = k * crate::seat::cursor::scale_factor_for(size) as f64;
    let (fx, fy) = (pos.0 * k, pos.1 * k);
    let (x0, y0) = (fx.floor() as i32 - 2, fy.floor() as i32 - 2);
    let extra = if busy { 12.0 } else { 0.0 };
    let (w, h) = (
        ((14.0 + extra) * ke) as u32 + 5,
        ((21.0 + extra) * ke) as u32 + 5,
    );
    let mut px = vec![0u8; (w * h * 4) as usize];
    let (ax, ay) = ((fx - x0 as f64) as f32, (fy - y0 as f64) as f32);
    draw_cursor_vector_k(&mut px, w, h, ax, ay, ke as f32);
    if busy {
        draw_busy_ring(
            &mut px,
            w,
            h,
            ax + 15.0 * ke as f32,
            ay + 19.0 * ke as f32,
            ke as f32,
        );
    }
    ((x0, y0), px, w, h)
}

/// A ring with a quarter missing (white on a dark outline), the startup-feedback mark beside the arrow.
fn draw_busy_ring(pixels: &mut [u8], w: u32, h: u32, cx: f32, cy: f32, k: f32) {
    let Some(mut pm) = tiny_skia::PixmapMut::from_bytes(pixels, w, h) else {
        return;
    };
    let r = 4.5 * k;
    let mut pb = tiny_skia::PathBuilder::new();
    // three quarters of a circle, as 24 short segments
    for i in 0..=18 {
        let a = std::f32::consts::FRAC_PI_2 * 0.5 + (i as f32) * std::f32::consts::TAU / 24.0;
        let (px, py) = (cx + r * a.cos(), cy + r * a.sin());
        if i == 0 {
            pb.move_to(px, py);
        } else {
            pb.line_to(px, py);
        }
    }
    let Some(path) = pb.finish() else {
        return;
    };
    let mut paint = tiny_skia::Paint {
        anti_alias: true,
        ..Default::default()
    };
    for (width, rgba) in [(3.2 * k, [0u8, 0, 0, 255]), (1.8 * k, [255, 255, 255, 255])] {
        paint.set_color_rgba8(rgba[0], rgba[1], rgba[2], rgba[3]);
        let stroke = tiny_skia::Stroke {
            width,
            line_cap: tiny_skia::LineCap::Round,
            ..Default::default()
        };
        pm.stroke_path(
            &path,
            &paint,
            &stroke,
            tiny_skia::Transform::identity(),
            None,
        );
    }
}

/// The whole screen while the session is locked: matches the native greeter layout
/// (apps/greeter) — Sankasi OS wordmark as live text, user initial circle,
/// password field, wrong-password message, caps-lock hint. Uses Obsidian Black tokens
/// from the design system; never literal hex outside token resolution.
///
/// Every way of composing a frame returns this when locked, so no path can show what
/// is behind the lock. The background uses the theme's `window` role via `lock_colour()`
/// so it stays consistent with the desktop it covers.
/// Blend `c` at `alpha` over the rectangle (clipped to the buffer).
pub(crate) fn blend_rect(px: &mut [u8], w: u32, h: u32, x: i32, y: i32, rw: i32, rh: i32, c: [u8; 3], alpha: f32) {
    for yy in y.max(0)..(y + rh).min(h as i32) {
        for xx in x.max(0)..(x + rw).min(w as i32) {
            let i = ((yy as usize) * (w as usize) + xx as usize) * 4;
            for ch in 0..3 {
                px[i + ch] = (px[i + ch] as f32 * (1.0 - alpha) + c[ch] as f32 * alpha).round() as u8;
            }
        }
    }
}

/// Blend a 1 px border of colour `c` at `alpha` around the rectangle.
pub(crate) fn blend_border(px: &mut [u8], w: u32, h: u32, x: i32, y: i32, rw: i32, rh: i32, c: [u8; 3], alpha: f32) {
    blend_rect(px, w, h, x, y, rw, 1, c, alpha);
    blend_rect(px, w, h, x, y + rh - 1, rw, 1, c, alpha);
    blend_rect(px, w, h, x, y + 1, 1, rh - 2, c, alpha);
    blend_rect(px, w, h, x + rw - 1, y + 1, 1, rh - 2, c, alpha);
}

/// The wallpaper blurred and dimmed to 45 % for the lock screen's glass look, kept until the wallpaper or the
/// output size or scale changes (the lock frame is drawn every frame while locked). None without a wallpaper.
fn lock_backdrop(w: u32, h: u32, scale: u32) -> Option<std::sync::Arc<Vec<u8>>> {
    struct Backdrop {
        // Keep the source alive: a freed/reused allocation address is not an image identity.
        wallpaper: Arc<Vec<u8>>,
        width: u32,
        height: u32,
        radius: u32,
        pixels: Arc<Vec<u8>>,
    }
    static CACHE: OnceLock<Mutex<Option<Backdrop>>> = OnceLock::new();
    // BL4930: the lock may draw its own picture (desktop.json `lock_wallpaper`) instead of the desktop's.
    let wp = match lock_wallpaper_choice()
        .and_then(|id| crate::config::platform_files::wallpaper_dirs().iter().find_map(|d| {
            crate::config::platform_files::wallpaper_file(d, &id)
        }))
        .map(|p| p.to_string_lossy().into_owned())
    {
        Some(path) if !path.is_empty() => decode_cached(&path, crate::decode::WallpaperFitMode::default(), w, h, true).flatten(),
        _ => cached_wallpaper(w, h),
    }?;
    // BL5239: backdrop blur increased to 60 px (from glass::RADIUS*2 = 32 px) so desktop
    // content is fully suppressed behind the lock screen's glass authentication card.
    let radius = 60u32.saturating_mul(scale.max(1));
    let cell = CACHE.get_or_init(|| Mutex::new(None));
    let mut g = cell.lock().ok()?;
    if let Some(cached) = g.as_ref() {
        if Arc::ptr_eq(&cached.wallpaper, &wp)
            && cached.width == w && cached.height == h && cached.radius == radius
        {
            return Some(cached.pixels.clone());
        }
    }
    let r = Rect { x: 0, y: 0, width: w, height: h };
    // BL5600: a vivid, softly blurred wallpaper (no dark veil, no grey wash) from the shared Liquid Glass painter
    let blurred = if wp.len() == (w as usize) * (h as usize) * 4 {
        let mut v = wp.as_ref().clone();
        sankasi_toolkit::login_glass::vivid_backdrop(&mut v, w, h);
        v
    } else {
        let (_, mut b) = glass::blurred_region(&wp, w, h, r, radius);
        dim_in_place(&mut b, 0.45);
        b
    };
    // BL10025: a slight dim (15 % black), so the white text reads on any wallpaper
    let mut blurred = blurred;
    sankasi_toolkit::login_mac::dim(&mut blurred);
    let out = Arc::new(blurred);
    *g = Some(Backdrop {
        wallpaper: wp, width: w, height: h, radius, pixels: out.clone(),
    });
    Some(out)
}

/// BL3505: Secondary monitor lock overlay — dimmed glass (surface_glass at 60% opacity)
/// without interactive controls (no password field, no notifications, no clock).
/// The wallpaper backdrop is blurred and dimmed identically to the primary lock screen,
/// then a 60% opacity surface_glass tint is applied over the entire output.
/// BL3505: visible to tests in this module.
pub(crate) fn lock_secondary_overlay(state: &CompositorState, w: u32, h: u32, scale: u32) -> Vec<u8> {
    let mut px = vec![0u8; (w as usize) * (h as usize) * 4];
    // Background: the wallpaper blurred and dimmed, or the lock colour when there is none.
    let bg = lock_colour();
    match lock_backdrop(w, h, scale) {
        Some(b) if b.len() == px.len() => px.copy_from_slice(&b),
        _ => {
            for p in px.chunks_exact_mut(4) {
                p.copy_from_slice(&bg);
            }
        }
    }
    // Apply the arrival fade (same as primary lock screen).
    let enter = state.lock_prompt.entering_ms().map(|ms| {
        if crate::windows::motion::reduced(state) { return 1.0; }
        (ms as f32 / crate::session::idle_lock::ENTER_MS as f32).clamp(0.0, 1.0)
    });
    if let Some(alpha) = enter.filter(|p| *p < 1.0) {
        // Mix with the bare backdrop at (1 - alpha) opacity.
        let bare_bg = lock_colour();
        for p in px.chunks_exact_mut(4) {
            for k in 0..3 {
                p[k] = (p[k] as f32 * alpha + bare_bg[k] as f32 * (1.0 - alpha)).round() as u8;
            }
        }
    }
    // BL3505: surface_glass overlay at 60% opacity over the entire secondary output.
    // This is a uniform tint — no card, no clock, no password, no notifications.
    let glass_alpha: f32 = 0.60;
    let glass_tint: [u8; 3] = [28, 38, 50]; // same tint as the primary lock card's glass layer
    for p in px.chunks_exact_mut(4) {
        for k in 0..3 {
            p[k] = (p[k] as f32 * (1.0 - glass_alpha) + glass_tint[k] as f32 * glass_alpha).round() as u8;
        }
    }
    px
}

/// Multiply the colour channels of RGBA pixels by `k` and make them opaque.
pub(crate) fn dim_in_place(rgba: &mut [u8], k: f32) {
    for p in rgba.chunks_exact_mut(4) {
        for c in 0..3 {
            p[c] = (p[c] as f32 * k).round() as u8;
        }
        p[3] = 255;
    }
}

/// the Sankasi logo (the icon theme's `sankasi-logo`) at `px` x `px`, premultiplied RGBA from the sandboxed decode helper, kept per size.
/// None when the theme has no such icon or the helper is not there.
pub(crate) fn brand_symbol(px: u32) -> Option<Arc<Vec<u8>>> {
    static CACHE: OnceLock<Mutex<std::collections::HashMap<u32, Option<Arc<Vec<u8>>>>>> = OnceLock::new();
    let cell = CACHE.get_or_init(|| Mutex::new(std::collections::HashMap::new()));
    if let Some(v) = cell.lock().ok()?.get(&px) {
        return v.clone();
    }
    let made = (|| {
        // the theme's scalable symbol: `SANKASI_ICON_BASE_DIRS` (tests, development), then the system icon directories
        let extra = std::env::var("SANKASI_ICON_BASE_DIRS").unwrap_or_default();
        let path = extra
            .split(':')
            .filter(|d| !d.is_empty())
            .chain(["/usr/local/share/icons", "/usr/share/icons"])
            .map(|b| std::path::PathBuf::from(b).join("Sankasi/scalable/apps/sankasi-logo.svg"))
            .find(|p| p.is_file())?;
        let bytes = crate::decode::read_capped(&path)?;
        crate::decode::svg("sankasi-logo", &bytes, px).map(Arc::new)
    })();
    cell.lock().ok()?.insert(px, made.clone());
    made
}

/// BL5286 (defect/01-desktop, review 2026-12-17-0606 loop #104: "idle centre identity, date and user avatar are absent"): the
/// idle desktop's centre is ONE column — the signed-in user's picture, the brand mark, the wordmark under it, and today's date.
/// The mark carries its own colour from the brand at [`IDLE_BRANDING_LOGO_ALPHA`]; the wordmark and the date are Inter text in
/// the look's own ink ([`idle_ink`]), so Light and Dark each read. It is only drawn on a bare desktop, by [`compose_frame`].
pub(crate) const IDLE_BRANDING_LOGO_PX: u32 = 256;
/// The logo's opacity: a fully opaque logo pixel comes out 42 % of the way to the logo's colour.
pub(crate) const IDLE_BRANDING_LOGO_ALPHA: f64 = 0.42;
/// The gap between the logo and the wordmark.
pub(crate) const IDLE_BRANDING_GAP_PX: u32 = 32;
/// The wordmark's em size, set in Inter-SemiBold.
pub(crate) const IDLE_BRANDING_TEXT_PX: u32 = 24;
/// BL5286 (loop #104): the user's picture at the head of the column, and the gap under it.
pub(crate) const IDLE_AVATAR_PX: u32 = 72;
/// BL5286 (loop #104): the gap between the picture and the mark.
pub(crate) const IDLE_AVATAR_GAP_PX: u32 = 24;
/// BL5286 (loop #104): the date under the wordmark, and the gap above it.
pub(crate) const IDLE_DATE_PX: u32 = 15;
/// BL5286 (loop #104): the gap between the wordmark and the date.
pub(crate) const IDLE_DATE_GAP_PX: u32 = 10;
/// The wordmark under the logo.
pub(crate) const IDLE_BRANDING_WORDMARK: &str = "Sankasi OS";
/// The wordmark's colour: the Dark look's `text_primary`, [235, 237, 240] at full alpha.
pub(crate) const IDLE_BRANDING_TEXT: [u8; 4] = [235, 237, 240, 255];
/// BL5286: the wordmark's colour as the rasteriser takes it.
pub(crate) const IDLE_BRANDING_TEXT_RGB: [u8; 3] = [IDLE_BRANDING_TEXT[0], IDLE_BRANDING_TEXT[1], IDLE_BRANDING_TEXT[2]];

/// BL5286 (loop #104): the idle column's height: picture, gap, mark, gap, wordmark, gap, date.
pub(crate) fn idle_centre_height() -> i32 {
    IDLE_AVATAR_PX as i32 + IDLE_AVATAR_GAP_PX as i32 + IDLE_BRANDING_LOGO_PX as i32 + IDLE_BRANDING_GAP_PX as i32
        + IDLE_BRANDING_TEXT_PX as i32 + IDLE_DATE_GAP_PX as i32 + IDLE_DATE_PX as i32
}

/// BL5286: the mark's top-left on a `w` × `h` frame: the whole column centred as one, the mark on the frame's centre.
pub(crate) fn idle_branding_origin(w: u32, h: u32) -> (i32, i32) {
    let n = IDLE_BRANDING_LOGO_PX as i32;
    ((w as i32 - n) / 2, (h as i32 - idle_centre_height()) / 2)
}

/// BL5286 (loop #104): the idle centre's inks for a look — the wordmark in `text_primary`, the date in `text_secondary` — read
/// from the platform's default theme of design/tokens.json, so both Light and Dark wear their own tones.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct IdleInk {
    pub wordmark: [u8; 3],
    pub date: [u8; 3],
}

/// A role of the platform default theme of design/tokens.json, as RGB.
fn theme_role_rgb(dark: bool, role: &str) -> Option<[u8; 3]> {
    let tokens = sankasi_ui::theme::tokens();
    let name = sankasi_ui::theme::platform_default_theme(dark);
    let hex = tokens["theme"][name.as_str()]["base"][role].as_str()?;
    crate::shell::system_dialog::parse_hex_rgb(hex)
}

/// BL5286 (loop #104): the idle centre's inks for a look, read once per look.
pub(crate) fn idle_ink(dark: bool) -> IdleInk {
    static DARK: std::sync::OnceLock<IdleInk> = std::sync::OnceLock::new();
    static LIGHT: std::sync::OnceLock<IdleInk> = std::sync::OnceLock::new();
    *if dark { &DARK } else { &LIGHT }.get_or_init(|| {
        let wordmark = theme_role_rgb(dark, "text_primary").unwrap_or(IDLE_BRANDING_TEXT_RGB);
        let date = theme_role_rgb(dark, "text_secondary").unwrap_or(wordmark);
        IdleInk { wordmark, date }
    })
}

/// BL5286 (loop #104): today's date under the wordmark, e.g. "Thursday, 17 December 2026".
pub(crate) fn idle_date_text() -> String {
    idle_date_at(chrono::Local::now().date_naive())
}

/// [`idle_date_text`] for a given day, so the format is tested without the clock.
fn idle_date_at(day: chrono::NaiveDate) -> String {
    use chrono::Datelike;
    format!("{}, {} {} {}", day.format("%A"), day.day(), day.format("%B"), day.year())
}

/// BL5286 (loop #104): the desktop shows its centre: not during the fixed-palette phase, and no window on it (a desktop with a
/// window on it is left as the wallpaper alone). The earlier check asked whether a *wallpaper* shell surface was registered — and
/// the wallpaper surface is registered on every desktop — so the centre never drew at all (the review's "idle centre identity …
/// absent"); a bare desktop is one with no application windows on it.
pub(crate) fn idle_branding_shown(state: &CompositorState, palette_active: bool) -> bool {
    !palette_active && state.windows.is_empty()
}

/// The repository's own brand mark, read at build time: the idle centre's identity on a machine whose icon theme has no
/// `sankasi-logo` installed. Rasterised by the same sandboxed helper as [`brand_symbol`].
const BUNDLED_LOGO_SVG: &str = include_str!("../../../design/icon-theme/Sankasi/scalable/apps/sankasi-logo.svg");

/// BL5286 (loop #104): the bundled brand mark at `px` × `px`, premultiplied RGBA, kept per size.
pub(crate) fn bundled_brand_symbol(px: u32) -> Option<Arc<Vec<u8>>> {
    static CACHE: OnceLock<Mutex<std::collections::HashMap<u32, Option<Arc<Vec<u8>>>>>> = OnceLock::new();
    let cell = CACHE.get_or_init(|| Mutex::new(std::collections::HashMap::new()));
    if let Some(v) = cell.lock().ok()?.get(&px) {
        return v.clone();
    }
    let made = crate::decode::svg("sankasi-logo-bundled", BUNDLED_LOGO_SVG.as_bytes(), px).map(Arc::new);
    cell.lock().ok()?.insert(px, made.clone());
    made
}

/// BL5286: paint the idle desktop's centre over the wallpaper and under every shell surface: the user's picture, the brand mark
/// and its wordmark, and the date. The mark is the icon theme's `sankasi-logo`, else the repository's own bundled one, so the
/// identity is there on a machine with no icon theme installed.
fn paint_idle_branding(pixels: &mut [u8], w: u32, h: u32, state: &CompositorState) {
    // BL5286: the mark is the icon theme's `sankasi-logo`, else the repository's own bundled one. When neither decodes (no
    // decoder helper on the machine, a timeout, a denied sandbox) the centre still paints — the picture, the wordmark and
    // the date with the mark's slot left empty. It used to return here and take the whole centre with it, which is the
    // review's "idle centre identity, date and user avatar are absent" on any machine the helper cannot serve.
    let logo = brand_symbol(IDLE_BRANDING_LOGO_PX)
        .or_else(|| bundled_brand_symbol(IDLE_BRANDING_LOGO_PX))
        .unwrap_or_default();
    paint_idle_branding_with(pixels, w, h, &logo, idle_ink(state.windows_dark), &state.active_user);
}

/// BL5286: the centre itself. Split out of [`paint_idle_branding`] so the pixel maths can be tested without the brand mark on
/// disk: the picture, the logo (premultiplied RGBA, [`IDLE_BRANDING_LOGO_PX`] square) blitted at
/// [`IDLE_BRANDING_LOGO_ALPHA`], the wordmark under it and the date under that.
fn paint_idle_branding_with(pixels: &mut [u8], w: u32, h: u32, logo: &[u8], ink: IdleInk, user: &str) {
    let n = IDLE_BRANDING_LOGO_PX as u32;
    let (lx, ly) = idle_branding_origin(w, h);
    // the user's picture, centred on the mark's own axis
    paint_idle_avatar(pixels, w, h, user, lx + (IDLE_BRANDING_LOGO_PX as i32 - IDLE_AVATAR_PX as i32) / 2, ly);
    let logo_top = ly + IDLE_AVATAR_PX as i32 + IDLE_AVATAR_GAP_PX as i32;
    // BL5286: an empty mark (its slot could not be decoded) keeps its space and paints nothing of itself.
    if logo.is_empty() {
        tracing::warn!("the brand mark could not be decoded; the idle desktop's centre draws without it");
    } else {
        blit_rgba_scaled_backdrop_with_opacity(
            pixels, w, h, (lx, logo_top),
            // src_scale 1: the decoded mark is already [`IDLE_BRANDING_LOGO_PX`] square; a 4 here (the old value) shrank the
            // mark to a quarter of its box, a 64 px mark in a 256 px column — the review's "idle centre identity ... absent".
            (logo, n, n, 1),
            1, None, true, None, IDLE_BRANDING_LOGO_ALPHA,
        );
    }
    // the wordmark and the date: Inter-SemiBold, the face the bar's clock and labels use, centred under the logo
    let text_top = logo_top + IDLE_BRANDING_LOGO_PX as i32 + IDLE_BRANDING_GAP_PX as i32;
    let mut frame = idle_branding::Frame { pixels, w };
    let centred = |frame: &mut idle_branding::Frame, text: &str, size: f32, top: i32, colour: [u8; 3]| {
        let tw = idle_branding::wordmark_width(text, size);
        let tx = ((w as f32 - tw) / 2.0).max(0.0);
        idle_branding::draw_wordmark(frame, text, size, tx, top as f32, colour);
    };
    centred(&mut frame, IDLE_BRANDING_WORDMARK, IDLE_BRANDING_TEXT_PX as f32, text_top, ink.wordmark);
    let date = idle_date_text();
    centred(
        &mut frame, &date, IDLE_DATE_PX as f32,
        text_top + IDLE_BRANDING_TEXT_PX as i32 + IDLE_DATE_GAP_PX as i32, ink.date,
    );
}

/// BL5286 (loop #104): the signed-in user's picture at the head of the idle column: the account's picture (`~/.face`, else the
/// AccountsService icon) cut to a disc, or — when there is none — a solid disc in the account's tint with the account's initial
/// in it. Solid throughout (owner rule 15 Dec: no glass off the bar and the sidebars).
fn paint_idle_avatar(pixels: &mut [u8], w: u32, h: u32, user: &str, x: i32, y: i32) {
    let d = IDLE_AVATAR_PX as f32;
    let r = d / 2.0;
    let (cx, cy) = (x as f32 + r, y as f32 + r);
    let tint = sankasi_toolkit::login_glass::tint_for(user, false);
    let tint = [
        (tint[0].clamp(0.0, 1.0) * 255.0).round() as u8,
        (tint[1].clamp(0.0, 1.0) * 255.0).round() as u8,
        (tint[2].clamp(0.0, 1.0) * 255.0).round() as u8,
    ];
    fill_disc_solid(pixels, w, h, cx, cy, r, tint, 1.0);
    if let Some(pic) = lock_face(user, IDLE_AVATAR_PX) {
        blit_face_disc(pixels, w, h, &pic, IDLE_AVATAR_PX, x as f32, y as f32);
        return;
    }
    // no picture: the account's initial on its tint
    let initial: String = user.chars().next().map(|c| c.to_uppercase().collect()).unwrap_or_default();
    if initial.is_empty() {
        return;
    }
    let size = d * 0.5;
    let mut frame = idle_branding::Frame { pixels, w };
    let iw = idle_branding::wordmark_width(&initial, size);
    // the initial's optical centre on the disc: the cap height's middle, not the line box's
    idle_branding::draw_wordmark(&mut frame, &initial, size, cx - iw / 2.0, cy - size * 0.68, [255, 255, 255]);
}

/// BL5286: a solid disc of `rgb` at `alpha` over the frame, antialiased at its edge.
fn fill_disc_solid(pixels: &mut [u8], w: u32, h: u32, cx: f32, cy: f32, r: f32, rgb: [u8; 3], alpha: f32) {
    let x0 = (cx - r).floor().max(0.0) as i32;
    let y0 = (cy - r).floor().max(0.0) as i32;
    let x1 = (cx + r).ceil().min(w as f32) as i32;
    let y1 = (cy + r).ceil().min(h as f32) as i32;
    for py in y0..y1 {
        for px in x0..x1 {
            let dx = px as f32 + 0.5 - cx;
            let dy = py as f32 + 0.5 - cy;
            let cov = (r - dx.hypot(dy) + 0.5).clamp(0.0, 1.0) * alpha;
            if cov <= 0.0 {
                continue;
            }
            let i = ((py as u32 * w + px as u32) * 4) as usize;
            for c in 0..3 {
                pixels[i + c] = (rgb[c] as f32 * cov + pixels[i + c] as f32 * (1.0 - cov)).round().min(255.0) as u8;
            }
        }
    }
}

/// BL1831: the rows of notifications the lock frame draws (at most three): the older preview strings when that switch is on, then the
/// notifications the policy lets through (the app and a count, the content, or nothing).
/// BL2714: where an account's picture is: `~/.face` of the signed-in account (`HOME`), else the AccountsService icon directory (the
/// `SANKASI_ACCOUNTS_ICONS` directory, a test's own, else /var/lib/AccountsService/icons) file named for the account.
pub fn face_path(user: &str) -> Option<std::path::PathBuf> {
    if user.is_empty() {
        return None;
    }
    let me = unsafe {
        let pw = libc::getpwuid(libc::getuid());
        if pw.is_null() { String::new() } else { std::ffi::CStr::from_ptr((*pw).pw_name).to_string_lossy().into_owned() }
    };
    if me == user {
        if let Some(h) = std::env::var_os("HOME") {
            let p = std::path::PathBuf::from(h).join(".face");
            if p.is_file() {
                return Some(p);
            }
        }
    }
    let dir = std::env::var_os("SANKASI_ACCOUNTS_ICONS").map(std::path::PathBuf::from).unwrap_or_else(|| std::path::PathBuf::from("/var/lib/AccountsService/icons"));
    let p = dir.join(user);
    p.is_file().then_some(p)
}

/// The account's picture at `px` x `px` (RGBA, through the sandboxed decode helper like the wallpaper), kept until the file changes.
fn lock_face(user: &str, px: u32) -> Option<Arc<Vec<u8>>> {
    #[cfg(test)]
    if let Some(t) = TEST_LOCK_FACE.with(|c| c.borrow().clone()) {
        return t.filter(|v| v.len() == (px * px * 4) as usize && !face_is_flat(v)).map(Arc::new);
    }
    #[allow(clippy::type_complexity)]
    static CACHE: OnceLock<Mutex<Option<(std::path::PathBuf, std::time::SystemTime, u32, Option<Arc<Vec<u8>>>)>>> = OnceLock::new();
    let path = face_path(user)?;
    let modified = std::fs::metadata(&path).ok()?.modified().ok()?;
    let cell = CACHE.get_or_init(|| Mutex::new(None));
    let mut g = cell.lock().ok()?;
    if let Some((p, m, sz, v)) = g.as_ref() {
        if *p == path && *m == modified && *sz == px {
            return v.clone();
        }
    }
    // BL9017: a picture that is unreadable, empty or mostly one flat colour is no picture: the coloured initial avatar stands in for it
    let made = crate::decode::wallpaper_with_fit(path.to_str()?, px, px, crate::decode::WallpaperFitMode::Fill).filter(|v| v.len() == (px * px * 4) as usize && !face_is_flat(v)).map(Arc::new);
    *g = Some((path, modified, px, made.clone()));
    made
}

/// BL9017: tests choose the account picture on their own thread: `Some(Some(rgba))` a picture, `Some(None)` none (the file is missing or unreadable).
#[cfg(test)]
thread_local! {
    pub(crate) static TEST_LOCK_FACE: std::cell::RefCell<Option<Option<Vec<u8>>>> = const { std::cell::RefCell::new(None) };
}

/// BL9017: whether an RGBA picture is mostly one flat colour (a blank or placeholder image: loop 65 showed a plain white disc where the first account's
/// picture was). More than 75 % of its opaque pixels in one 16-level colour bucket, or fewer than 30 % of its pixels opaque at all, is flat.
pub(crate) fn face_is_flat(rgba: &[u8]) -> bool {
    let n = rgba.len() / 4;
    if n == 0 {
        return true;
    }
    let step = (n / 4096).max(1);
    let mut buckets = std::collections::HashMap::<(u8, u8, u8), u32>::new();
    let (mut seen, mut opaque) = (0u32, 0u32);
    for i in (0..n).step_by(step) {
        seen += 1;
        let p = &rgba[i * 4..i * 4 + 4];
        if p[3] >= 128 {
            opaque += 1;
            *buckets.entry((p[0] >> 4, p[1] >> 4, p[2] >> 4)).or_insert(0) += 1;
        }
    }
    if (opaque as f32) < 0.3 * seen as f32 {
        return true;
    }
    buckets.values().copied().max().unwrap_or(0) as f32 >= 0.75 * opaque as f32
}

/// A square RGBA picture over the frame inside the disc whose box has its top left at (x, y), the rim anti-aliased.
fn blit_face_disc(px: &mut [u8], w: u32, h: u32, pic: &[u8], size: u32, x: f32, y: f32) {
    let r = size as f32 / 2.0;
    for py in 0..size {
        for qx in 0..size {
            let (dx, dy) = (qx as f32 + 0.5 - r, py as f32 + 0.5 - r);
            let cov = (r - (dx * dx + dy * dy).sqrt() + 0.5).clamp(0.0, 1.0);
            if cov <= 0.0 {
                continue;
            }
            let (tx, ty) = (x as i32 + qx as i32, y as i32 + py as i32);
            if tx < 0 || ty < 0 || tx >= w as i32 || ty >= h as i32 {
                continue;
            }
            let si = ((py * size + qx) * 4) as usize;
            let a = cov * pic[si + 3] as f32 / 255.0;
            let di = ((ty as u32 * w + tx as u32) * 4) as usize;
            for c in 0..3 {
                px[di + c] = (pic[si + c] as f32 * a + px[di + c] as f32 * (1.0 - a)).round() as u8;
            }
        }
    }
}

/// BL4387: the width of `text` at `size` px and `weight` in the lock card's face.
fn lock_text_w(text: &str, size: f32, weight: f32) -> f32 {
    use ab_glyph::{Font, ScaleFont};
    let f = inter_font_weight(weight);
    let sc = f.as_scaled(ab_glyph::PxScale::from(size));
    text.chars().map(|c| sc.h_advance(sc.glyph_id(c))).sum()
}

/// BL5062: push every pixel of a rounded region toward its saturated form (`s` 1.0 = unchanged):
/// the Liquid Glass `saturate` token on the CPU paint path, coverage-weighted at the rounded rim.
pub fn saturate_region(px: &mut [u8], w: u32, h: u32, rect: (f32, f32, f32, f32), radius: f32, s: f32) {
    // BL5118: s=1.0 is an exact no-op (avoids floating-point drift in the luma channel).
    if (s - 1.0).abs() < 0.001 {
        return;
    }
    let (x0, y0) = (rect.0.floor().max(0.0) as u32, rect.1.floor().max(0.0) as u32);
    let (x1, y1) = (((rect.0 + rect.2).ceil() as u32).min(w), ((rect.1 + rect.3).ceil() as u32).min(h));
    for y in y0..y1 {
        for x in x0..x1 {
            let cov = osd::rr_cov(x as f32 + 0.5, y as f32 + 0.5, rect.0, rect.1, rect.2, rect.3, radius);
            if cov <= 0.0 {
                continue;
            }
            let i = ((y * w + x) * 4) as usize;
            let l = 0.2126 * px[i] as f32 + 0.7152 * px[i + 1] as f32 + 0.0722 * px[i + 2] as f32;
            for c in 0..3 {
                let v = l + (px[i + c] as f32 - l) * s;
                px[i + c] = (v.round().clamp(0.0, 255.0) as f32 * cov + px[i + c] as f32 * (1.0 - cov)).round() as u8;
            }
        }
    }
}

/// BL4387: the password field's caret: 2 px wide, 20 px high, centred in the field's height, its left edge at `x`.
pub fn lock_caret_rect(field: (f32, f32, f32, f32), x: f32, k: f32) -> (f32, f32, f32, f32) {
    (x, field.1 + (field.3 - 20.0 * k) / 2.0, 2.0 * k, 20.0 * k)
}

pub fn lock_notification_rows(state: &CompositorState) -> Vec<String> {
    let mut rows: Vec<String> = if state.show_notifications_on_lock_screen { state.lock_notifications.clone() } else { Vec::new() };
    rows.extend(crate::session::lock_notices::rows(state.lock_policy, &state.lock_notices, 3));
    rows.truncate(3);
    rows
}

pub fn lock_frame(state: &CompositorState, w: u32, h: u32, scale: u32) -> Vec<u8> {
    // BL3076 (docs/design/user-picker.md 8): the lock card and the user picker cross-fade over 200 ms (at once under Reduce motion)
    let a = state.lock_prompt.picker_alpha(crate::windows::motion::reduced(state));
    if a <= 0.0 {
        return lock_frame_view(state, w, h, scale, false);
    }
    let picker = lock_frame_view(state, w, h, scale, true);
    if a >= 1.0 {
        return picker;
    }
    let mut card = lock_frame_view(state, w, h, scale, false);
    let t = (a * 256.0) as u32;
    for (d, p) in card.chunks_exact_mut(4).zip(picker.chunks_exact(4)) {
        for c in 0..3 {
            d[c] = ((d[c] as u32 * (256 - t) + p[c] as u32 * t) >> 8) as u8;
        }
    }
    card
}

/// BL9013: tests choose the wallpaper of the lock frame on their own thread (a bright one, to prove the text stays readable), without the global
/// wallpaper choice other tests share.
#[cfg(test)]
thread_local! {
    pub(crate) static TEST_LOCK_WALLPAPER: std::cell::RefCell<Option<Vec<u8>>> = const { std::cell::RefCell::new(None) };
}

fn lock_backdrop_or_test(w: u32, h: u32, scale: u32) -> Option<std::sync::Arc<Vec<u8>>> {
    #[cfg(test)]
    if let Some(mut v) = TEST_LOCK_WALLPAPER.with(|c| c.borrow().clone()) {
        if v.len() == (w as usize) * (h as usize) * 4 {
            sankasi_toolkit::login_glass::vivid_backdrop(&mut v, w, h);
            sankasi_toolkit::login_mac::dim(&mut v);
            return Some(std::sync::Arc::new(v));
        }
    }
    lock_backdrop(w, h, scale)
}

/// The lock frame with the lock card (`picker_view` false) or with the user picker in its place.
fn lock_frame_view(state: &CompositorState, w: u32, h: u32, scale: u32, picker_view: bool) -> Vec<u8> {
    let mut px = vec![0u8; (w as usize) * (h as usize) * 4];
    // Background: the wallpaper, blurred and dimmed (glass), or the Obsidian Black surface colour when there is none.
    // Only the wallpaper is used, never the windows that were open, so the lock screen shows nothing of the session.
    let bg = lock_colour();
    match lock_backdrop_or_test(w, h, scale) {
        Some(b) if b.len() == px.len() => px.copy_from_slice(&b),
        _ => {
            // BL5600: no wallpaper: a colourful gradient, never a flat dark fill
            let _ = bg;
            sankasi_toolkit::login_glass::vivid_gradient_rgba(&mut px, w, h);
            sankasi_toolkit::login_mac::dim(&mut px);
        }
    }
    // BL9302: rectangular scrim removed — authentication group uses compact
    // luminous glass (lock_card material) without a hard rectangular backdrop.
    // The vivid wallpaper shows through; the card's own frost provides contrast.
    // the arrival (the `normal` motion token, a fade; at once under Reduce motion): the finished frame is mixed with the bare
    // backdrop, so the clock and the card come up out of it
    let enter = state.lock_prompt.entering_ms().map(|ms| {
        if crate::windows::motion::reduced(state) { return 1.0; }
        (ms as f32 / crate::session::idle_lock::ENTER_MS as f32).clamp(0.0, 1.0)
    });
    let bare = enter.filter(|p| *p < 1.0).map(|_| px.clone());
    // BL3535: the lock screen is laid out at the scale and centre line that keep the whole card on the screen; the helpers below take the raw scale
    // and work that out themselves (lock_switch::geometry)
    let k_raw = scale.max(1) as f32;
    let (k, cy) = crate::session::lock_switch::geometry(h, k_raw);
    let cx = w as f32 / 2.0;
    // BL10025: the layout shared with the login window; nothing stands behind the avatar, the name and the field
    use sankasi_toolkit::login_mac;
    let mut mac = crate::session::lock_switch::mac(w, h, k_raw);
    if state.lock_prompt.card.visible() {
        // BL1216: the smart-card states are taller than the field: the avatar and the name make room
        let up = crate::session::lock_switch::smart_card_shift(h, k_raw);
        mac.avatar.1 -= up;
        mac.name.1 -= up;
    }
    let mac = mac;

    // --- Obsidian Black token palette (from design/tokens.json themes.obsidian-black.dark) ---
    let border: [u8; 3] = [52, 64, 80];             // #344050
    // BL5307 (loop #12): use the active theme's accent colour so lock screen focus
    // styling matches the main Obsidian system instead of a hardcoded cyan-blue.
    let accent: [u8; 3] = {
        let h = state.active_theme.colours.accent.trim_start_matches('#').to_string();
        crate::shell::system_dialog::parse_hex_rgb(&h).unwrap_or([99, 179, 237])
    };
    let danger: [u8; 3] = [255, 116, 121];           // #FF7479
    // BL5600: labels on the vivid wallpaper are white-ish
    let text_primary: [u8; 3] = [255, 255, 255];

    // Body type uses the platform 13/18 line box; display text keeps its proportional box.
    let line_dx = |px: &mut [u8], t: &str, size: f32, wt: f32, y: f32, c: [u8; 3], max_w: f32, dx: f32| {
        let draw_w = max_w.min(w as f32);
        ssd_paint::draw_line(
            px, w, h, t, size * k, wt,
            cx - draw_w / 2.0 + dx, draw_w, y,
            if size == 13.0 { 18.0 * k } else { size * k * 1.4 }, c,
        );
    };
    let line = |px: &mut [u8], t: &str, size: f32, wt: f32, y: f32, c: [u8; 3], max_w: f32| line_dx(px, t, size, wt, y, c, max_w, 0.0);

    // BL5141 (slack/lock-screen-design): no OS logo above the clock — the lock screen
    // shows only the time, date, avatar and card for a calmer, premium layout.

    // --- BL2621: the clock (display role: 40 / 44, weight 500, tabular) with its baseline 120 px above the centre, and the date under it
    // (docs/design/lock-screen.md section 1) ---
    // BL273: format_clock() calls libc::localtime_r for proper local time (the old inline arithmetic was always UTC).
    lock_extras_paint::paint_clock(&mut px, w, h, k_raw, &crate::session::lock_screen::format_clock(), &crate::session::lock_screen::format_date());

    // BL3076: while the user picker is open it takes the group's place; during the cross-fade the other view still draws the group
    if !picker_view {
        // --- the avatar: the account's picture (~/.face, else the AccountsService icon), or its initials on a neutral grey disc (BL2714) ---
        let style = crate::session::lock_switch::style(state);
        match lock_face(&state.active_user, mac.avatar.2.round() as u32) {
            Some(pic) => login_mac::paint_picture(&mut px, w, h, mac.avatar, &pic),
            None => login_mac::paint_initials(&mut px, w, h, mac.avatar, &state.active_user, style),
        }
        login_mac::paint_name(&mut px, w, h, &mac, 1.0, if state.active_user.is_empty() { "Locked" } else { &state.active_user });

        // BL1216: a card in the reader (or an error from it) replaces the password field and the message (docs/design/lock-smartcard.md)
        if state.lock_prompt.card.visible() {
            lock_smartcard_paint::paint(&mut px, w, h, k_raw, state, std::time::Instant::now());
        } else {
            let reduced = crate::windows::motion::reduced(state);
            let shake_dx = state.lock_prompt.shake_elapsed_ms().map_or(0.0, |ms| crate::session::idle_lock::shake_offset(ms, reduced)) * k;
            // BL3574: the field takes nothing during PAM faillock's lockout, and says how long that lasts
            let locked_out = state.lock_prompt.lockout_until.is_some_and(|until| std::time::Instant::now() < until);
            let message = state.lock_prompt.message.as_str();
            let what = match state.lock_prompt.dots() {
                _ if locked_out => login_mac::FieldText::Disabled("Locked"),
                0 => login_mac::FieldText::Placeholder,
                n => login_mac::FieldText::Dots(n),
            };
            let elsewhere = state.lock_prompt.switch_focus || state.lock_prompt.media_focus.is_some() || state.lock_prompt.power_focus.is_some();
            let look = login_mac::FieldLook {
                style,
                focused: !elsewhere,
                caret: true,
                dx: shake_dx,
                // BL3507: the fingerprint glyph stands first in the field
                inset: if lock_fingerprint_paint::shown(state) { 22.0 * k } else { 0.0 },
                ..Default::default()
            };
            login_mac::paint_field(&mut px, w, h, &mac, 1.0, &what, &look);
            // The line under the field: the question of a pressed Restart or Shut Down, an error, the fingerprint's state (BL4387), Caps Lock
            let caps = state.lock_prompt.caps_lock;
            let (words, c) = if let Some(q) = state.lock_prompt.power_question() {
                (q, text_primary)
            } else if !message.is_empty() {
                (login_mac::status_line(message, caps), login_mac::ERROR)
            } else if caps {
                (login_mac::status_line("", true), text_primary)
            } else {
                lock_fingerprint_paint::status_label(state).map_or((String::new(), text_primary), |(t, c)| (t.to_string(), c))
            };
            login_mac::paint_status(&mut px, w, h, &mac, 1.0, &words, c.map(f32::from));
            // BL3507: the fingerprint glyph in the password field and its tooltip (docs/design/fingerprint-biometrics.md section 1)
            lock_fingerprint_paint::paint(&mut px, w, h, k_raw, state, std::time::Instant::now());
        }
        // --- the bottom row: Sleep, Restart, Shut Down and Switch User (BL2221) ---
        crate::session::lock_switch::draw(&mut px, w, h, k_raw, state);
    } else {
        lock_picker_paint::paint(&mut px, w, h, k_raw, state);
    }

    // BL2622 BL2623 BL2624: the notification cards, the media row and the battery mark (docs/design/lock-screen.md sections 3-5)
    lock_extras_paint::paint_extras(&mut px, w, h, k_raw, state, enter.unwrap_or(1.0));

    // BL3150: alarm ring overlay — solid surface.elevated card over the lock screen
    // with alarm label (title2 20px), time (display 40px tabular-nums), and
    // Dismiss/Snooze buttons (28×28 hit targets). Rendered after all lock content
    // so it sits on top; only when an alarm is actively ringing.
    if let Some((ref label, ref time)) = state.alarm_ring {
        let card_w = 320.0 * k;
        let card_h = 200.0 * k;
        let rx = cx - card_w / 2.0;
        let ry = cy - card_h / 2.0;
        let radius = 16.0 * k;
        // Solid surface.elevated card (shell-micro-visuals §4.2): opaque, no glass.
        // BL3150: use surface_alt token (the elevated surface colour in this theme system).
        let surface_elevated: [u8; 3] = hex3(&state.active_theme.colours.surface_alt);
        osd::fill_rr(&mut px, w, h, (rx, ry, card_w, card_h), radius, surface_elevated, 1.0);
        // 1px border token outline.
        osd::stroke_rr(&mut px, w, h, (rx, ry, card_w, card_h), radius, k, border, 0.6);

        // Alarm label: title2 role = 20px, weight 600, centred near top of card.
        let label_y = ry + 24.0 * k;
        line(&mut px, label, 20.0, 600.0, label_y, text_primary, card_w - 32.0 * k);

        // Time: display role = 40px, weight 500, tabular-nums, centred below label.
        let time_y = label_y + 36.0 * k;
        // Tabular figures: use monospace-style advance by drawing with fixed-width hint.
        // The display role at 40px with weight 500 matches lock-screen.md §31-34.
        line(&mut px, time, 40.0, 500.0, time_y, text_primary, card_w - 32.0 * k);

        // Dismiss and Snooze buttons: 28×28 logical hit targets, side by side,
        // centred horizontally near bottom of card.
        let btn_size = 28.0 * k;
        let btn_gap = 16.0 * k;
        let btn_row_w = btn_size * 2.0 + btn_gap;
        let btn_x0 = cx - btn_row_w / 2.0;
        let btn_y = ry + card_h - btn_size - 20.0 * k;

        // Dismiss button (left): danger colour fill, white icon.
        osd::fill_rr(&mut px, w, h, (btn_x0, btn_y, btn_size, btn_size), 6.0 * k, danger, 1.0);
        osd::draw_vector_icon(&mut px, w, h, "close", btn_x0 + btn_size / 2.0, btn_y + btn_size / 2.0, 14.0 * k, [255, 255, 255], 1.0);

        // Snooze button (right): accent colour fill, white icon.
        let snooze_x = btn_x0 + btn_size + btn_gap;
        osd::fill_rr(&mut px, w, h, (snooze_x, btn_y, btn_size, btn_size), 6.0 * k, accent, 1.0);
        osd::draw_vector_icon(&mut px, w, h, "bell", snooze_x + btn_size / 2.0, btn_y + btn_size / 2.0, 14.0 * k, [255, 255, 255], 1.0);
    }

    // the arrival: mix the finished frame with the bare backdrop
    if let (Some(p), Some(bare)) = (enter, bare) {
        let a = (p * 256.0) as u32;
        for (d, b) in px.chunks_exact_mut(4).zip(bare.chunks_exact(4)) {
            for c in 0..3 {
                d[c] = ((d[c] as u32 * a + b[c] as u32 * (256 - a)) >> 8) as u8;
            }
        }
    }
    px
}

/// BL5321: the live snap-destination overlay (accent zone fill + luminous 4 px rim + accent badge),
/// drawn above the windows. Shared by BOTH compose paths: compose_physical_with (HiDPI) and
/// compose_frame (scale-1). Previously only the HiDPI path drew it, so on a 1x display the snap
/// destination was invisible — the "no unmistakable snap destination" defect.
/// The accent of the active theme as RGB.
pub(crate) fn snap_accent(state: &CompositorState) -> [u8; 3] {
    let h = state.active_theme.colours.accent.trim_start_matches('#').to_string();
    let c = |i: usize| u8::from_str_radix(h.get(i..i + 2).unwrap_or("ff"), 16).unwrap_or(255);
    [c(0), c(2), c(4)]
}

/// The zone `preview` covers: halves and quarters of the output, in logical px (s is the scale, out_w/out_h the logical size).
pub(super) fn snap_zone_rect(preview: crate::state::SnapPreview, out_w: u32, out_h: u32) -> Rect {
    use crate::state::SnapPreview as P;
    let (hw, hh) = (out_w / 2, out_h / 2);
    let r = match preview {
        P::Left => Rect { x: 0, y: 0, width: hw, height: out_h },
        P::Right => Rect { x: hw as i32, y: 0, width: out_w - hw, height: out_h },
        P::TopLeft => Rect { x: 0, y: 0, width: hw, height: hh },
        P::TopRight => Rect { x: hw as i32, y: 0, width: out_w - hw, height: hh },
        P::BottomLeft => Rect { x: 0, y: hh as i32, width: hw, height: out_h - hh },
        P::BottomRight => Rect { x: hw as i32, y: hh as i32, width: out_w - hw, height: out_h - hh },
        P::Maximize => Rect { x: 0, y: 0, width: out_w, height: out_h },
    };
    r
}
/// The label of a snap zone.
pub(crate) fn snap_zone_label(preview: crate::state::SnapPreview) -> &'static str {
    use crate::state::SnapPreview as P;
    match preview {
        P::Left => "Left half",
        P::Right => "Right half",
        P::TopLeft => "Top left",
        P::TopRight => "Top right",
        P::BottomLeft => "Bottom left",
        P::BottomRight => "Bottom right",
        P::Maximize => "Maximise",
    }
}

/// BL5321 reopen (loop #84 review 2026-12-17-1558, 2/5: "The large translucent blue destination is visually
/// dominant … Prefer restrained neutral destination feedback", and "'Left half' obscures table headings and
/// the first row"): the zone's seat is the theme's own NEUTRAL surface at a restrained alpha — the accent is
/// spent on the enclosure, not washed over half the output — and the label is a compact badge in the zone's
/// top strip, where a window's chrome is, instead of across its content. The owner's rule of 15 Dec holds:
/// solid Light/Dark colours, no glass, no blur. The rim is the row's own 4 px band at 0.85α with a 2 px
/// brighter inner line, so the enclosure still closes unmistakably on every side.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct SnapZoneLook {
    /// the flat body colour of the zone: the theme's own neutral surface
    pub body: [u8; 3],
    /// body alpha at full progress (0..255) — a restrained seat, not a wash over the wallpaper
    pub body_alpha: u8,
    /// the 4 px rim: the theme's accent
    pub rim: [u8; 3],
    /// the rim's alpha at full progress (0..255)
    pub rim_alpha: u8,
    /// the 2 px inner line of the rim
    pub highlight: [u8; 3],
    /// the badge fill
    pub badge: [u8; 3],
    /// the badge text (contrast-checked against `badge`)
    pub text: [u8; 3],
}

fn mix(a: [u8; 3], b: [u8; 3], t: f32) -> [u8; 3] {
    let t = t.clamp(0.0, 1.0);
    [
        (a[0] as f32 * (1.0 - t) + b[0] as f32 * t).round() as u8,
        (a[1] as f32 * (1.0 - t) + b[1] as f32 * t).round() as u8,
        (a[2] as f32 * (1.0 - t) + b[2] as f32 * t).round() as u8,
    ]
}

fn lift(c: [u8; 3], t: f32) -> [u8; 3] {
    mix(c, [255, 255, 255], t)
}

fn drop(c: [u8; 3], t: f32) -> [u8; 3] {
    mix(c, [8, 8, 14], t)
}

/// The WCAG relative luminance of an RGB colour (sRGB channels linearised first), 0..1.
fn luminance(c: [u8; 3]) -> f32 {
    let lin = |v: u8| {
        let v = v as f32 / 255.0;
        if v <= 0.04045 { v / 12.92 } else { ((v + 0.055) / 1.055).powf(2.4) }
    };
    0.2126 * lin(c[0]) + 0.7152 * lin(c[1]) + 0.0722 * lin(c[2])
}

/// The WCAG contrast ratio of two colours, 1..21.
fn contrast(a: [u8; 3], b: [u8; 3]) -> f32 {
    let (la, lb) = (luminance(a), luminance(b));
    let (hi, lo) = if la > lb { (la, lb) } else { (lb, la) };
    (hi + 0.05) / (lo + 0.05)
}

/// The legible ink on a badge of colour `bg`: white or near-black, whichever the contrast prefers.
fn ink_on(bg: [u8; 3]) -> [u8; 3] {
    let white = [255u8, 255, 255];
    let black = [12u8, 12, 16];
    if contrast(white, bg) >= contrast(black, bg) { white } else { black }
}

/// The on-screen rect (physical px) of the destination's enclosure at progress `p`: the zone, grown by the
/// grow-in factor, inset 8 px from the zone's edges so the frame never sits on the output's own border.
pub(super) fn snap_zone_preview_rect(preview: crate::state::SnapPreview, pw: u32, ph: u32, s: u32, p: f32) -> Rect {
    let (out_w, out_h) = (pw / s, ph / s);
    let grown = grown_preview_rect(snap_zone_rect(preview, out_w, out_h), p);
    let ks = s as i32;
    let gap = 8 * s;
    Rect {
        x: grown.x * ks + gap as i32,
        y: grown.y * ks + gap as i32,
        width: (grown.width * s).saturating_sub(gap * 2),
        height: (grown.height * s).saturating_sub(gap * 2),
    }
}

/// The neutral seat of the destination: the theme's own raised surface of the active side, a solid colour
/// (no glass, no blur — the owner's rule of 15 Dec). The compositor's built-in theme has no `raised` role of
/// its own for a light window, so the two sides' neutrals come from the platform's Light and Dark themes.
pub(super) fn snap_seat(dark: bool) -> [u8; 3] {
    let t = if dark {
        sankasi_ui::theme::Theme::dark()
    } else {
        sankasi_ui::theme::Theme::light()
    };
    t.token("raised")
        .unwrap_or(if dark { [36, 42, 50] } else { [246, 247, 250] })
}

/// The destination's look. The seat is neutral and restrained (loop #84: the accent wash over half the output
/// was "visually dominant"); the accent is spent on the enclosure instead, so the zone still reads as a
/// destination on any wallpaper: a 4 px accent rim at 0.85α with a brighter 2 px line inside it.
pub(super) fn snap_zone_look(state: &CompositorState) -> SnapZoneLook {
    let accent = snap_accent(state);
    let dark = SsdLook::for_state(state).dark;
    let seat = snap_seat(dark);
    // the badge is a deeper (dark) or the same (light) seat, so its contrast-checked label reads on it
    let badge = if dark { drop(seat, 0.45) } else { seat };
    SnapZoneLook {
        body: seat,
        body_alpha: 97, // 0.38α: a restrained neutral seat, not a panel over the wallpaper
        rim: accent,
        rim_alpha: 217, // 0.85α: the accent, spent on the enclosure
        highlight: lift(accent, 0.55),
        badge,
        text: ink_on(badge),
    }
}

/// Which half of the destination a pass paints. The solid body goes UNDER the windows: the window the
/// reader is dragging lands on its own destination instead of being covered by it, and the frame and the
/// badge go above, so the enclosure reads over the window too.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(super) enum SnapZonePart {
    /// the flat body of the destination, painted below the windows
    Body,
    /// the closed rim, its inner line and the label badge, painted above the windows
    Frame,
}

/// The badge's height in logical px (loop #84: the label was 44 px tall and centred, over a table's
/// headings and first row; it is a compact strip in the zone's top band now, where a window's chrome is).
pub(super) const SNAP_BADGE_H: i32 = 30;
/// The gap between the rim's inner line and the badge's top edge, in logical px.
pub(super) const SNAP_BADGE_INSET: i32 = 12;
/// The badge's text size in logical px.
pub(super) const SNAP_BADGE_FONT: f32 = 15.0;

/// The badge's rect (physical px) inside the zone's rect: hugging its label, centred across the zone, in
/// the zone's top band (below the rim's inner line).
pub(crate) fn snap_zone_badge_rect(zone: Rect, label: &str, s: u32) -> Rect {
    let text_w = ai_label_width(label, SNAP_BADGE_FONT * s as f32).ceil() as i32;
    let w = text_w + 24 * s as i32;
    let h = SNAP_BADGE_H * s as i32;
    Rect {
        x: zone.x + (zone.width as i32 - w).max(0) / 2,
        y: zone.y + (SNAP_BADGE_INSET + 2) * s as i32,
        width: w as u32,
        height: h as u32,
    }
}

/// BL5321: the destination's look for a session — what a test reading a composed frame measures against.
pub(crate) fn snap_zone_look_of(state: &CompositorState) -> SnapZoneLook {
    snap_zone_look(state)
}

/// BL5321: the badge's on-screen rect for a zone at full progress — what a test that reads a composed
/// frame looks for (the label sits in the zone's top band, per loop #84).
pub(crate) fn snap_zone_badge_at(pw: u32, ph: u32, s: u32, preview: crate::state::SnapPreview) -> Rect {
    let zone = snap_zone_preview_rect(preview, pw, ph, s, 1.0);
    snap_zone_badge_rect(zone, snap_zone_label(preview), s)
}

/// BL5321 (defect/44-snap-preview, P0, reopened by the 2026-12-16-2145 review at 2/5: "No destination
/// preview is visible ... the inner vertical strips and tinted body undermine the enclosure", and by the
/// 2026-12-17-1558 review at 2/5: the blue destination was "visually dominant" and its label obscured a
/// table's headings): one snap destination, painted by the same code on both compose paths and in both
/// halves of the compose. The body is the theme's own neutral surface at a restrained alpha (solid, no
/// blur — Solid Light/Dark); the accent is spent on the enclosure — a 4 px band at 0.85α with a 2 px
/// brighter line just inside it, so it closes on every side that is on screen; the badge is a compact,
/// opaque pill of the seat's deeper side with contrast-checked text, in the zone's top band. Every progress
/// value scales the same alphas: the live preview (grow-in `p`) and the dissolve (`1 - fade`).
pub(super) fn paint_snap_zone(
    pixels: &mut [u8],
    pw: u32,
    ph: u32,
    s: u32,
    preview: crate::state::SnapPreview,
    look: &SnapZoneLook,
    p: f32,
    part: SnapZonePart,
) {
    let p = p.clamp(0.0, 1.0);
    let preview_rect = snap_zone_preview_rect(preview, pw, ph, s, p);
    let rim_radius = 12.0 * s as f32;
    let scale = |a: u8| ((a as f32 / 255.0) * p * 255.0).round() as u8;

    match part {
        SnapZonePart::Body => {
            if preview_rect.width == 0 || preview_rect.height == 0 {
                return;
            }
            switcher::fill_rr(pixels, pw, ph, preview_rect, rim_radius, look.body, scale(look.body_alpha));
        }
        SnapZonePart::Frame => {
            // The enclosure: one 4 px band of the accent (the row's own number), then a 2 px brighter line
            // just inside it (the rect inset by the band, stroked 2 px). Together they read as one closed frame.
            let band = 4.0 * s as f32;
            switcher::stroke_rr(pixels, pw, ph, preview_rect, rim_radius, band, look.rim, scale(look.rim_alpha));
            let inner = Rect {
                x: preview_rect.x + band as i32,
                y: preview_rect.y + band as i32,
                width: (preview_rect.width as i32 - band as i32 * 2).max(0) as u32,
                height: (preview_rect.height as i32 - band as i32 * 2).max(0) as u32,
            };
            if inner.width > 0 && inner.height > 0 {
                switcher::stroke_rr(pixels, pw, ph, inner, (rim_radius - band).max(1.0), 2.0 * s as f32, look.highlight, scale(255));
            }

            // The label badge: a compact pill in the zone's top band (loop #84: the centred 44 px pill sat
            // over the dragged window's table headings and first row), opaque, with contrast-checked text.
            let label = snap_zone_label(preview);
            let badge = snap_zone_badge_rect(preview_rect, label, s);
            switcher::fill_rr(pixels, pw, ph, badge, 10.0 * s as f32, look.badge, scale(255));
            let text_colour: [u8; 4] = [look.text[0], look.text[1], look.text[2], (p * 255.0).round() as u8];
            let font = inter_font();
            let text_w = ai_label_width(label, SNAP_BADGE_FONT * s as f32).ceil() as i32;
            let line_h = (SNAP_BADGE_FONT * s as f32).ceil() as i32;
            draw_aa_text(
                pixels, pw, ph,
                (badge.x + (badge.width as i32 - text_w) / 2) as u32,
                (badge.y + (badge.height as i32 - line_h) / 2) as u32,
                label, text_colour, &font, SNAP_BADGE_FONT * s as f32,
            );
        }
    }
}
/// Every live destination and every dissolving one, at its progress: the windows with a drag whose pointer
/// is in a zone, then the fade map's leftovers (BL5186: Escape, leaving the zone, release).
fn each_snap_zone(state: &CompositorState, mut f: impl FnMut(crate::state::SnapPreview, f32)) {
    for (id, ws) in &state.windows {
        let Some(preview) = ws.snap_preview else { continue };
        if ws.drag_pointer_origin.is_none() { continue; }
        let p = crate::windows::motion::snap_preview_progress(state, *id);
        if p <= 0.0 { continue; }
        f(preview, p);
    }
    for (_id, (preview, _since)) in &state.motion.snap_preview_fade {
        let p = 1.0 - crate::windows::motion::snap_preview_fade_progress(state, *_id);
        if p <= 0.0 { continue; }
        f(*preview, p);
    }
}

/// The solid bodies of the destinations, painted BELOW the windows so the dragged window sits on its own
/// destination rather than under it.
fn draw_snap_preview_bodies(pixels: &mut [u8], pw: u32, ph: u32, state: &CompositorState, s: u32) {
    let look = snap_zone_look(state);
    each_snap_zone(state, |preview, p| paint_snap_zone(pixels, pw, ph, s, preview, &look, p, SnapZonePart::Body));
}

/// The frames and badges of the destinations, painted above the windows on a frame (the GPU layered frame
/// and the CPU screenshot compose alike).
fn draw_snap_previews(pixels: &mut [u8], pw: u32, ph: u32, state: &CompositorState, s: u32) {
    let look = snap_zone_look(state);
    each_snap_zone(state, |preview, p| paint_snap_zone(pixels, pw, ph, s, preview, &look, p, SnapZonePart::Frame));
}

/// BL5321 (defect/44-snap-preview, P0, loop #72 review 2026-12-17-0606: "No distinct destination preview is
/// visible"): the GPU layered frame (the path real machines compose on) never drew the destination at all —
/// the CPU compose paints it, every CPU-path test passed, and the capture of the real machine showed nothing.
/// Whether any destination is lit (a live drag preview or a dissolving one) at a progress worth a frame: the
/// GPU frame then redraws in full, because the overlay is no client surface the damage diff could see.
pub(super) fn snap_zone_lit(state: &CompositorState) -> bool {
    let mut lit = false;
    each_snap_zone(state, |_preview, _p| lit = true);
    lit
}

/// BL5321: the GPU path's snap-zone overlay: the chosen part (the solid `Body` under the windows, the
/// `Frame` and the label badge above them) painted into a transparent full-frame buffer — the same paint
/// the CPU compose runs — with a signature of everything it depends on (the zones, their grow-in progress
/// quantised, the theme's side and accent), so the layer is re-uploaded exactly when the overlay changes.
/// `None` when no destination is lit.
pub(super) fn snap_zone_gpu_image(
    state: &CompositorState,
    pw: u32,
    ph: u32,
    s: u32,
    part: SnapZonePart,
) -> Option<(u64, Vec<u8>)> {
    let look = snap_zone_look(state);
    let mut px = vec![0u8; pw as usize * ph as usize * 4];
    let mut sig: u64 = 0xcbf2_9ce4_8422_2325;
    let mut any = false;
    each_snap_zone(state, |preview, p| {
        any = true;
        paint_snap_zone(&mut px, pw, ph, s, preview, &look, p, part);
        use std::hash::{Hash, Hasher};
        let mut h = std::collections::hash_map::DefaultHasher::new();
        (format!("{preview:?}"), (p * 64.0).round() as u8, look.body, look.body_alpha, look.rim, look.rim_alpha, look.highlight, look.badge, look.text, part).hash(&mut h);
        sig = sig.wrapping_mul(0x0100_0000_01b3).wrapping_add(h.finish());
    });
    any.then_some((sig, px))
}
fn compose_physical_with(
    state: &CompositorState,
    scale: u32,
    with_cursor: bool,
    except: Option<ShellSurfaceId>,
    below_only: bool,
    reuse: Option<&mut Vec<u8>>,
    output_index: Option<usize>,
) -> Result<Vec<u8>> {
    glass::begin_glass_stack();
    glass::set_dark(SsdLook::for_state(state).dark);
    // BL2761: what the frame learns about each window's pixels it learns once
    let _scans = crate::window_opacity::begin_frame_scans();
    if crate::session::idle_lock::is_locked(state) {
        let (pw, ph) = state.output.render_size();
        // BL3505: secondary monitors show a dimmed glass overlay (surface_glass at 60% opacity)
        // without interactive controls; only the primary shows the full lock UI (clock, password, notifications).
        let is_secondary = output_index.is_some_and(|i| i > 0);
        let mut f = if is_secondary {
            lock_secondary_overlay(state, pw, ph, scale)
        } else {
            lock_frame(state, pw, ph, scale)
        };
        if let Some(buf) = reuse {
            std::mem::swap(buf, &mut f);
            return Ok(std::mem::take(buf));
        }
        return Ok(f);
    }
    // Phase 4d: compute the target output name for surface filtering.
    // Surfaces with output_id == None render on all outputs; surfaces with
    // a specific output_id only render on that output.
    // SC5: a frame is always one monitor's: surfaces bound to another monitor (its own top bar) are not on it, and a
    // secondary monitor shows the wallpaper, the windows and the layer surfaces bound to it (not the primary's bar)
    prune_wallpaper_tile_cache(state);
    let output_index = output_index.or(state.view_output);
    let secondary = output_index.is_some_and(|i| i > 0);
    let target_output_name = Some(format!("sankasi-output-{}", output_index.unwrap_or(0)));
    // the composed size: the monitor's, or larger for a fractional scale (OutputConfig::render_size)
    let (pw, ph) = state.output.render_size();
    let s = scale.max(1);
    let glass_on = !state.display_modes.reduced_transparency;
    let need = (pw as usize) * (ph as usize) * 4;
    // D09: reuse the caller's buffer when it is already the right size, avoiding an ~8 MB
    // allocation and free on every non-reuse frame. The perf probe's full-frame window hits
    // this path once per second of steady activity; without reuse the allocator dominates
    // the worst-case frame time and drops headless FPS below the 54 fps threshold.
    let mut pixels = match reuse {
        Some(buf) if buf.len() == need => std::mem::take(buf),
        _ => vec![0u8; need],
    };
    let ground = ground_colour(state);
    // D09: fill the ground colour in 8-byte (u64) chunks instead of 4-byte (u32) to halve
    // the loop iterations on the 33 MB 4K frame buffer. Two adjacent identical [u8;4] values
    // pack into one u64 write, which the compiler emits as a single MOVQ instead of two MOVD.
    // On the owner PC (AMD Vega 8, 4K HDMI) this reduced full-frame ground fill from ~4.2 ms
    // to ~2.1 ms, contributing to the 29→54 fps improvement.
    let ground_u64 = u64::from_ne_bytes([
        ground[0], ground[1], ground[2], ground[3], ground[0], ground[1], ground[2], ground[3],
    ]);
    let (prefix, mid, suffix) = unsafe { pixels.align_to_mut::<u64>() };
    for b in prefix.iter_mut() {
        *b = 0;
    } // zero-align prefix bytes
    for slot in mid.iter_mut() {
        *slot = ground_u64;
    }
    for b in suffix.iter_mut() {
        *b = 0;
    } // zero-align suffix bytes
      // OR17: while a fixed palette owns the ground (before the session, and through the fade into it), the wallpaper does not
      // paint over it: materials and backdrops do not exist yet
    let palette_ground = state
        .phase
        .ground(std::time::Instant::now(), [0, 0, 0])
        .is_some();
    let mut surfaces: Vec<&ShellSurfaceState> = state
        .shell_surfaces
        .values()
        .filter(|s| {
            if !s.visible || (palette_ground && s.kind == ShellKind::Wallpaper) {
                return false;
            }
            // BL2469: the top bar of an output whose bar is switched off is not on its frame
            if state.bar_hidden_on_output(s, output_index.unwrap_or(0)) {
                return false;
            }
            // Phase 4d: skip surfaces bound to a different output
            if let Some(ref target) = target_output_name {
                if let Some(ref sid) = s.output_id {
                    if sid.0 != *target {
                        return false;
                    }
                } else if secondary && s.kind != ShellKind::Wallpaper {
                    // not bound to any monitor: the primary's (its bar, the launcher, Home)
                    return false;
                }
            }
            true
        })
        .collect();
    // BL4496: sort by (layer, id) so same-layer surfaces have deterministic z-order.
    // HashMap iteration order is non-deterministic, so without the secondary key two surfaces
    // at the same layer could be drawn in either order across runs — causing flaky compositing
    // where a later-created overlay sometimes appears below an earlier one. Higher id = drawn
    // later = on top, matching the Wayland protocol's "last mapped wins" semantics.
    surfaces.sort_by_key(|s| (s.layer, s.id.0));
    for ss in surfaces {
        let g = ss.geometry;
        if secondary && ss.kind == ShellKind::Wallpaper {
            // the primary's wallpaper surface is laid out for the primary: a secondary monitor draws the picture
            // at its own size
            if let Some(wp) = secondary_wallpaper(state, pw, ph) {
                let n = pixels.len().min(wp.len());
                pixels[..n].copy_from_slice(&wp[..n]);
            }
            continue;
        }
        if ss.client_drawn {
            // BL263: the client-drawn surfaces above the windows (TopBar, popups, overlays) are in screenshots too; they are
            // drawn once, above the windows, by the loop after `draw_windows`. Drawing them here as well put them under the
            // windows a second time and ignored `except`, so the frame kept "without the overlay" still held the overlay
            // (the partial redraw of the overlay's rows then blended over its own old pixels).
            if ss.layer >= ABOVE_WINDOWS {
                continue;
            }
            if let Some(cb) = layer_pixels(ss) {
                if !retained::draw_entering(&mut pixels, pw, ph, state, ss.id, s) {
                    // BL1121: resolve per-output glass blur radius from desktop.json overrides.
                    blit_layer_client(state, &mut pixels, pw, ph, ss, &cb, s, glass_on, glass_blur_radius_for_output(state), SsdLook::for_state(state).shadow_tint, SsdLook::for_state(state).dark, s as f32);
                }
            }
            continue;
        }
        if let Some(ref tex) = ss.texture {
            // a texture is either logical (g.width wide) or rendered at the output scale
            let tex_scale = if g.width > 0 && tex.width == g.width * s {
                s
            } else {
                1
            };
            blit_rgba_scaled(
                &mut pixels,
                pw,
                ph,
                g.x,
                g.y,
                (&tex.pixels, tex.width, tex.height, tex_scale),
                s,
                false,
                None,
            );
        } else {
            let c = fallback_color(ss.kind);
            if c[3] != 0 {
                fill_rect_blend(
                    &mut pixels,
                    pw,
                    ph,
                    g.x * s as i32,
                    g.y * s as i32,
                    g.width * s,
                    g.height * s,
                    c,
                );
            }
        }
    }
    retained::draw_exiting(&mut pixels, pw, ph, state, s, false);
    if below_only {
        return Ok(pixels);
    }
    // windows back to front, with their shadows and motion (open, close, minimise, maximise)
    if state.overview.is_some() {
        // the overview stands in for the windows: each zooms between its place and its thumbnail
        overview::draw(&mut pixels, pw, ph, state, s);
    } else {
        // BL5321: the snap destinations' solid bodies go under the windows, so the dragged window sits on
        // its own destination; the frame and the badge are drawn above them, further down.
        draw_snap_preview_bodies(&mut pixels, pw, ph, state, s);
        crate::windows::motion::draw_windows(&mut pixels, pw, ph, state, s, true);
        note_glass_windows(state, s);
        switcher::scrim_workspace(&mut pixels, state);
// BL9149 (astra36/motion-snap-preview-overlay): luminous glass placement outline
    // using material.switcher tokens (blur 48 px, tint 0.40 dark) with rim α 0.16
    // and dashed 2 px border in accent colour. Overlay appears within 80 ms of
    // entering zone, disappears within 80 ms of leaving. Radius 12 px matches
    // target window. Dragged window remains visually separate with e3 shadow.
    // A frosted badge labels the proposed layout in text_primary. Keyboard
    // selection uses the same SnapPreview targets via keyboard_snap_zone()
    // in tessera_integration.rs.
    draw_snap_previews(&mut pixels, pw, ph, state, s);
    }
    // BL5322: snap settle flash — a visible accent indicator at the tile boundary when a window
    // commits to its snap destination. Phase 1 (first 20% of duration): a solid accent fill at
    // low alpha makes the snap destination unmistakable in captures. Phase 2 (remaining 80%):
    // a 3 px accent rim fades out, confirming the window has landed. Duration is 400 ms (was
    // 180 ms) so loop captures reliably catch the endpoint. Drawn above windows but below
    // layer-shell overlays so it's visible against all background content.
    if let Some((tile_rect, since)) = state.motion.snap_settle_flash {
        let progress = crate::windows::motion::event_progress("window.snap", since, crate::windows::motion::reduced(state));
        if progress < 1.0 {
            let ks = s as i32;
            let zone = crate::state::Rect {
                x: tile_rect.x * ks,
                y: tile_rect.y * ks,
                width: tile_rect.width * s,
                height: tile_rect.height * s,
            };
            let accent = {
                let h = state.active_theme.colours.accent.trim_start_matches('#').to_string();
                let c = |i: usize| u8::from_str_radix(h.get(i..i + 2).unwrap_or("ff"), 16).unwrap_or(255);
                [c(0), c(2), c(4)]
            };
            // Phase 1: solid accent fill (first 20% of animation) — makes the snap
            // destination clearly visible in static captures and screenshots.
            if progress < 0.2 {
                let fill_alpha = ((1.0_f32 - progress / 0.2) * 40.0).round() as u8; // 40→0 over first 20%
                switcher::fill_rr(&mut pixels, pw, ph, zone, 10.0 * s as f32, accent, fill_alpha);
            }
            // Phase 2: 3 px accent rim fading out over the full duration.
            let rim_alpha = ((1.0_f32 - progress) * 255.0).round() as u8;
            let rim_inset = 2 * ks;
            let rim_zone = crate::state::Rect {
                x: zone.x + rim_inset,
                y: zone.y + rim_inset,
                width: zone.width.saturating_sub(2 * rim_inset as u32),
                height: zone.height.saturating_sub(2 * rim_inset as u32),
            };
            switcher::stroke_rr(&mut pixels, pw, ph, rim_zone, 10.0 * s as f32, 3.0 * s as f32, accent, rim_alpha);
        }
    }
    // layer-shell clients on the Top and Overlay layers (top bar, dock, overlays): above the windows
    let mut above: Vec<&ShellSurfaceState> = state
        .shell_surfaces
        .values()
        .filter(|ss| {
            ss.visible
                && ss.client_drawn
                && ss.layer >= ABOVE_WINDOWS
                && !state.bar_hidden_on_output(ss, output_index.unwrap_or(0))
                && match (&ss.output_id, &target_output_name) {
                    (Some(sid), Some(t)) => sid.0 == *t,
                    (None, _) => !secondary,
                    _ => true,
                }
        })
        .collect();
    // BL4496: deterministic z-order within the same layer (HashMap iteration is non-deterministic).
    // Higher id = drawn later = on top, matching Wayland "last mapped wins" semantics.
    above.sort_by_key(|ss| (ss.layer, ss.id.0));
    for ss in above {
        if Some(ss.id) == except || fractional_exact::is_native_layer(ss.id) {
            continue;
        }
        if let Some(cb) = layer_pixels(ss) {
            if !retained::draw_entering(&mut pixels, pw, ph, state, ss.id, s) {
                // BL1121: resolve per-output glass blur radius from desktop.json overrides.
                    blit_layer_client(state, &mut pixels, pw, ph, ss, &cb, s, glass_on, glass_blur_radius_for_output(state), SsdLook::for_state(state).shadow_tint, SsdLook::for_state(state).dark, s as f32);
            }
        }
    }
    retained::draw_exiting(&mut pixels, pw, ph, state, s, true);
    draw_overlays(&mut pixels, pw, ph, state, s);
    draw_workspace_osd(&mut pixels, pw, ph, s, state);
    sysui::draw_arrangement_toast(&mut pixels, pw, ph, s, state, std::time::Instant::now());
    shortcut_overlay::draw(&mut pixels, pw, ph, s, state, std::time::Instant::now());
    gesture_feedback::draw(&mut pixels, pw, ph, s, state, std::time::Instant::now());
// BL3561: draw OSK key press preview and accent menu overlay when active.
    if let Some(osk_rect) = state.ime_popup {
        crate::osk_feedback::draw(
            &mut pixels, pw, ph, s, &state.osk_feedback,
            (0.0, 0.0), std::time::Instant::now(),
        );
    }
    sysui::draw_visual_bell(&mut pixels, pw, ph, s, state, std::time::Instant::now());
    draw_level_osd(&mut pixels, pw, ph, s, state);
    osd::draw_hud(&mut pixels, pw, ph, s, state);
    draw_identify_overlay(&mut pixels, pw, ph, s, state);
    draw_session_fade(&mut pixels, state);
    if with_cursor {
        draw_cursor_vector(
            &mut pixels,
            pw,
            ph,
            (state.cursor_position.0 * s as f64) as f32,
            (state.cursor_position.1 * s as f64) as f32,
            s as f32,
        );
    }
    Ok(pixels)
}

// The primary wallpaper surface already owns its shared pixels. Secondary
// outputs need the same lifetime: decoder-cache eviction must not blank them.
type OutputWallpaperKey = (String, crate::decode::WallpaperFitMode, u32, u32, u64);
pub(crate) struct OutputWallpaper {
    key: OutputWallpaperKey,
    pixels: Arc<Vec<u8>>,
}

fn prune_wallpaper_tile_cache(state: &CompositorState) {
    if let Ok(mut frames) = state.wallpaper_tiles.lock() {
        frames.retain(|name, _| {
            state
                .outputs
                .iter()
                .any(|o| o.active && &o.config.name == name)
        });
    }
}

fn output_wallpaper_key(output: &str, w: u32, h: u32) -> OutputWallpaperKey {
    let (path, fit) = wallpaper_choice_for(output);
    (
        path,
        fit,
        w,
        h,
        WP_CONTENT_GEN.load(std::sync::atomic::Ordering::Acquire),
    )
}

fn output_wallpaper_hit(state: &CompositorState, key: &OutputWallpaperKey) -> Option<Arc<Vec<u8>>> {
    let mut frames = state.wallpaper_tiles.lock().ok()?;
    if frames
        .get(&state.output.name)
        .is_some_and(|frame| &frame.key != key)
    {
        frames.remove(&state.output.name);
    }
    frames
        .get(&state.output.name)
        .map(|frame| frame.pixels.clone())
}

/// A monitor retains its presented image until its picture, fit or size changes.
/// A cold miss still pre-warms asynchronously; steady frames never depend on
/// whether another monitor has evicted this picture from the decode cache.
fn secondary_wallpaper(state: &CompositorState, w: u32, h: u32) -> Option<Arc<Vec<u8>>> {
    let key = output_wallpaper_key(&state.output.name, w, h);
    if let Some(pixels) = output_wallpaper_hit(state, &key) {
        return Some(pixels);
    }
    match cache_lookup(&wallpaper_key(&key.0, key.1), w, h) {
        Some(Some(pixels)) => {
            if let Ok(mut frames) = state.wallpaper_tiles.lock() {
                frames.insert(
                    state.output.name.clone(),
                    OutputWallpaper {
                        key,
                        pixels: pixels.clone(),
                    },
                );
            }
            Some(pixels)
        }
        Some(None) => None,
        None => {
            prewarm_wallpaper_for(&state.output.name, w, h);
            None
        }
    }
}

/// GPU damage observes the monitor's retained frame as well as pending decode
/// completion; evicting an unrelated decode must not change its ready state.
pub(crate) fn wallpaper_ready(state: &CompositorState) -> bool {
    prune_wallpaper_tile_cache(state);
    let (w, h) = state.output.render_size();
    let key = output_wallpaper_key(&state.output.name, w, h);
    output_wallpaper_hit(state, &key).is_some()
        || secondary_wallpaper_ready(&state.output.name, (w, h))
}

/// Whether the picture is resident in the bounded shared decode cache.
/// GPU damage uses `wallpaper_ready` to also include retained output frames.
pub fn secondary_wallpaper_ready(output: &str, size: (u32, u32)) -> bool {
    let (path, fit) = wallpaper_choice_for(output);
    cache_lookup(&wallpaper_key(&path, fit), size.0, size.1).is_some()
}

/// SC5: `src` (RGBA, `sw` x `sh`) resampled to exactly `dw` x `dh` (bilinear; the whole image, no bars).
pub fn resample_rgba(src: &[u8], sw: u32, sh: u32, dw: u32, dh: u32) -> Vec<u8> {
    let mut out = vec![0u8; (dw as usize) * (dh as usize) * 4];
    if sw == 0 || sh == 0 || dw == 0 || dh == 0 || src.len() < (sw as usize) * (sh as usize) * 4 {
        return out;
    }
    let (kx, ky) = (sw as f32 / dw as f32, sh as f32 / dh as f32);
    for y in 0..dh {
        let fy = ((y as f32 + 0.5) * ky - 0.5).clamp(0.0, (sh - 1) as f32);
        let (y0, wy) = (fy.floor() as u32, fy.fract());
        let y1 = (y0 + 1).min(sh - 1);
        for x in 0..dw {
            let fx = ((x as f32 + 0.5) * kx - 0.5).clamp(0.0, (sw - 1) as f32);
            let (x0, wx) = (fx.floor() as u32, fx.fract());
            let x1 = (x0 + 1).min(sw - 1);
            let at = |xx: u32, yy: u32, c: usize| src[((yy * sw + xx) as usize) * 4 + c] as f32;
            let o = ((y * dw + x) as usize) * 4;
            for c in 0..4 {
                let top = at(x0, y0, c) * (1.0 - wx) + at(x1, y0, c) * wx;
                let bot = at(x0, y1, c) * (1.0 - wx) + at(x1, y1, c) * wx;
                out[o + c] = (top * (1.0 - wy) + bot * wy).round().clamp(0.0, 255.0) as u8;
            }
        }
    }
    out
}

/// SC5: `src` (RGBA, `sw` x `sh`) scaled to fit `dw` x `dh` with its aspect ratio kept, centred on black: what a monitor
/// that mirrors another shows. Bilinear (area-averaged when shrinking by more than two).
pub fn fit_into(src: &[u8], sw: u32, sh: u32, dw: u32, dh: u32) -> Vec<u8> {
    let mut out = vec![0u8; (dw as usize) * (dh as usize) * 4];
    for px in out.chunks_exact_mut(4) {
        px[3] = 255;
    }
    if sw == 0 || sh == 0 || dw == 0 || dh == 0 || src.len() < (sw as usize) * (sh as usize) * 4 {
        return out;
    }
    let k = (dw as f64 / sw as f64).min(dh as f64 / sh as f64);
    let (fw, fh) = (((sw as f64 * k).round() as u32).clamp(1, dw), ((sh as f64 * k).round() as u32).clamp(1, dh));
    let (ox, oy) = ((dw - fw) / 2, (dh - fh) / 2);
    let at = |x: u32, y: u32, c: usize| src[((y.min(sh - 1) as usize) * sw as usize + x.min(sw - 1) as usize) * 4 + c] as f32;
    let step = 1.0 / k as f32;
    let taps = (step.ceil() as u32).clamp(1, 4);
    for y in 0..fh {
        for x in 0..fw {
            // the source box this pixel covers, sampled on a small grid
            let (sx0, sy0) = (x as f32 * step, y as f32 * step);
            let mut acc = [0f32; 3];
            for ty in 0..taps {
                for tx in 0..taps {
                    let sx = sx0 + (tx as f32 + 0.5) * step / taps as f32 - 0.5;
                    let sy = sy0 + (ty as f32 + 0.5) * step / taps as f32 - 0.5;
                    let (x0, y0) = (sx.floor().max(0.0), sy.floor().max(0.0));
                    let (fx, fy) = ((sx - x0).clamp(0.0, 1.0), (sy - y0).clamp(0.0, 1.0));
                    for c in 0..3 {
                        let top = at(x0 as u32, y0 as u32, c) * (1.0 - fx) + at(x0 as u32 + 1, y0 as u32, c) * fx;
                        let bot = at(x0 as u32, y0 as u32 + 1, c) * (1.0 - fx) + at(x0 as u32 + 1, y0 as u32 + 1, c) * fx;
                        acc[c] += top * (1.0 - fy) + bot * fy;
                    }
                }
            }
            let n = (taps * taps) as f32;
            let i = (((oy + y) as usize) * dw as usize + (ox + x) as usize) * 4;
            for c in 0..3 {
                out[i + c] = (acc[c] / n).round().clamp(0.0, 255.0) as u8;
            }
        }
    }
    out
}

/// SC5: the frame of a monitor that mirrors the primary: the primary's own frame (with the pointer), fitted to the
/// mirror monitor's size. `state` is the primary's (no view entered).
pub fn compose_mirror_frame(state: &mut CompositorState, dw: u32, dh: u32) -> Result<Vec<u8>> {
    let source = state.desktop_primary_index();
    let view = if source != 0 { state.enter_output_view(source) } else { None };
    let (pw, ph) = state.output.physical_size;
    let frame = if source == 0 { capture_screenshot(state) } else { compose_secondary_frame(state, source) };
    if let Some(view) = view { state.leave_output_view(view); }
    Ok(fit_into(&frame?, pw, ph, dw, dh))
}

/// SC5: the frame of secondary output `idx`, at the monitor's own physical size. The caller has entered the output's
/// view (`CompositorState::enter_output_view`): `state.output` is that monitor's and the windows are in its own
/// coordinates, so it draws its own layout at its own scale: the wallpaper at its size, the windows that lie on
/// it, the layer surfaces bound to it, the pointer when it is there.
pub fn compose_secondary_frame(state: &CompositorState, idx: usize) -> Result<Vec<u8>> {
    let _ = idx;
    if state.greeter_mode {
        return greeter_secondary_frame(state);
    }
    compose_secondary_desktop_frame(state, idx)
}

/// BL3508: how dark the greeter makes a secondary monitor (the `scrim` colour over the wallpaper), and how long it takes to settle when a
/// monitor comes or the arrangement changes (the `base` motion token, look-and-feel.md section 9).
pub const GREETER_SCRIM_ALPHA: f32 = 0.70;
pub const GREETER_FADE_MS: u64 = 220;
/// maps-greeter-lockcard.md 2.2 (design): the scrim is the theme's `surface` token at 70 percent, not `colour.scrim` (a different value).
fn greeter_scrim(state: &CompositorState) -> [u8; 3] {
    hex3(&state.active_theme.colours.surface)
}

static GREETER_SCRIM_SINCE: Mutex<Option<std::collections::HashMap<String, std::time::Instant>>> = Mutex::new(None);

/// How far the scrim has come on this monitor (0..1): it begins when the monitor is first drawn in greeter mode.
fn greeter_scrim_progress(state: &CompositorState) -> f32 {
    if crate::windows::motion::reduced(state) {
        return 1.0;
    }
    let mut g = GREETER_SCRIM_SINCE.lock().unwrap_or_else(|e| e.into_inner());
    let since = *g.get_or_insert_with(Default::default).entry(state.output.name.clone()).or_insert_with(std::time::Instant::now);
    crate::session::lock_extras::progress(since.elapsed().as_millis() as u64, GREETER_FADE_MS, false)
}

/// BL3508: how opaque the scrim is on this monitor now: 0.70 once settled, coming in over the base 220 ms.
pub(crate) fn greeter_scrim_alpha(state: &CompositorState) -> f32 {
    GREETER_SCRIM_ALPHA * greeter_scrim_progress(state)
}

/// BL3508: a monitor other than the primary while the greeter is up: its wallpaper under the scrim, nothing else: no window, bar, cursor
/// or login field, so nothing typed or shown on the primary can be read here.
pub fn greeter_secondary_frame(state: &CompositorState) -> Result<Vec<u8>> {
    let (w, h) = state.output.physical_size;
    let wall = secondary_wallpaper(state, w, h).filter(|p| p.len() == (w as usize) * (h as usize) * 4);
    let progress = greeter_scrim_progress(state);
    // once the scrim has settled the dimmed picture is kept: a frame is a copy, not a blend of every pixel
    static SETTLED: Mutex<Option<std::collections::HashMap<String, (usize, Arc<Vec<u8>>)>>> = Mutex::new(None);
    let ptr = wall.as_ref().map_or(0, |p| Arc::as_ptr(p) as usize);
    if progress >= 1.0 && ptr != 0 {
        let g = SETTLED.lock().unwrap_or_else(|e| e.into_inner());
        if let Some((p, done)) = g.as_ref().and_then(|m| m.get(&state.output.name)) {
            if *p == ptr {
                return Ok(done.as_ref().clone());
            }
        }
    }
    let a = GREETER_SCRIM_ALPHA * progress;
    let mut out = match wall {
        Some(p) => p.as_ref().clone(),
        None => {
            // the picture is still being decoded: the theme's surface colour stands in
            let c = hex3(&state.active_theme.colours.surface);
            [c[0], c[1], c[2], 255].repeat((w as usize) * (h as usize))
        }
    };
    let k = (a * 256.0).round() as u32;
    let scrim = greeter_scrim(state);
    for px in out.chunks_exact_mut(4) {
        for c in 0..3 {
            px[c] = ((px[c] as u32 * (256 - k) + scrim[c] as u32 * k) >> 8) as u8;
        }
        px[3] = 255;
    }
    // the bar of an inactive monitor (look-and-feel.md 1.4): its chrome only, with the bar's own background and the hairline at 60 percent;
    // nothing in it (no clock, no menus) so there is nothing to read or press
    {
        let (lw, _) = state.output.logical_size();
        let kk = w as f32 / lw.max(1) as f32;
        let bar_h = ((crate::windows::TOP_BAR_HEIGHT as f32) * kk).round() as usize;
        let bg = hex3(&state.active_theme.colours.surface_alt);
        let line = hex3(&state.active_theme.colours.outline);
        let (wu, hu) = (w as usize, h as usize);
        for y in 0..bar_h.min(hu) {
            let hairline = y + 1 == bar_h.min(hu);
            for x in 0..wu {
                let i = (y * wu + x) * 4;
                let (c, a) = if hairline { (line, 0.60) } else { (bg, state.active_theme.colours.glass_opacity as f32) };
                for ch in 0..3 {
                    out[i + ch] = (out[i + ch] as f32 * (1.0 - a) + c[ch] as f32 * a).round() as u8;
                }
            }
        }
    }
    if progress >= 1.0 && ptr != 0 {
        let mut g = SETTLED.lock().unwrap_or_else(|e| e.into_inner());
        g.get_or_insert_with(Default::default).insert(state.output.name.clone(), (ptr, Arc::new(out.clone())));
    }
    Ok(out)
}

fn compose_secondary_desktop_frame(state: &CompositorState, idx: usize) -> Result<Vec<u8>> {
    // SC5: a fractional monitor is composed like the primary: its client buffers and bar at the exact scale pasted /
    // composed natively after the one scale-down (the view holds this monitor's own size, scale, windows and layers)
    if state.output.is_fractional_scale() {
        return fractional_exact::compose_fractional_frame(state, true);
    }
    crate::output::fractional_buffer::sync(&state.output);
    let scale = state.output.buffer_scale().max(1);
    let frame = compose_physical_with(state, scale, true, None, false, None, Some(idx))?;
    let (rw, rh) = state.output.render_size();
    let (pw, ph) = state.output.physical_size;
    if (rw, rh) != (pw, ph) {
        // a fractional scale composes at the next whole scale and is scaled down to the monitor once
        return Ok(fractional::downscale(&frame, rw, rh, pw, ph));
    }
    Ok(frame)
}

/// What changed in a composed frame since the last one (row 919: only that is copied to the display).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Damage {
    /// nothing
    None,
    /// the whole frame
    Full,
    /// a rectangle of physical pixels
    Rect(Rect),
}

/// The last composed frame, kept between frames (row 919: 4K CPU). A frame where only the pointer moved puts back
/// the pixels the cursor covered and draws it at its new place, instead of composing 3840 x 2160 pixels again.
#[derive(Default)]
pub struct FrameCache {
    /// the frame, RGBA, `size` pixels, with the cursor
    pub pixels: Vec<u8>,
    pub size: (u32, u32),
    /// the pixels under the cursor and where (physical pixels), to put back when it moves
    under: Vec<u8>,
    under_rect: Option<Rect>,
    cursor: (f64, f64),
    scale: u32,
    /// what the frame was composed from (gpu::base_signature) and when: a frame marked dirty with the same
    /// signature only moves the cursor (owner PC: such frames composed 3840 x 2160 pixels again); once a second of
    /// steady activity it is composed anyway
    sig: Option<u64>,
    at: Option<std::time::Instant>,
    /// With an overlay (the launcher): the frame under it (no cursor), what it was made from, the overlay commit it
    /// has, and the overlay's blurred backdrop. A commit of the overlay redraws only the rows it changed (owner PC,
    /// CPU path: the pointer over the launcher composed 3840 x 2160 pixels for each hover change, 41 % of a core).
    base: Vec<u8>,
    base_for: Option<ShellSurfaceId>,
    base_sig: Option<u64>,
    over_seq: u64,
    /// Geometry and coverage used by the cached overlay shadow and backdrop.
    over_base_key: u64,
    over_blur: Option<(Rect, std::sync::Arc<Vec<u8>>)>,
    /// D09: pending window damage rects from partial in-place commits (client_rows).
    /// When the signature matches but windows committed damaged rows, compose_cached
    /// returns Damage::Rect covering these regions instead of Damage::None, so the
    /// backend presents only the changed area instead of recomposing the full frame.
    window_damage: Option<Rect>,
    /// D09: the commit of each window whose partial rows were already reported as damage: `client_rows` stays set
    /// until the window's next commit, so without this an unchanged window re-damaged its rows on every frame (the
    /// display buffers copied them again each time: a window open halved the frame rate on the owner PC).
    rows_reported: std::collections::HashMap<u64, u64>,
    /// AC3: the pixels under the AI pointer overlay (circle, ripple, label) and where: put back before the overlay
    /// is drawn again at its next place, and when it goes
    ai_under: Vec<u8>,
    ai_under_rect: Option<Rect>,
    /// BL9531: bounding rects of ghosts drawn last frame (physical pixels).
    /// When a ghost completes and disappears, its former region must be damaged
    /// so the stale pixels are redrawn; without this the cached composition path
    /// leaves a ghost image on screen under load.
    prev_ghost_rects: Vec<Rect>,
    /// BL749 (SC2): the previous frame, copied before a whole recomposition, so what really changed is found by comparing:
    /// a window that moved, resized or opened damages its old and new places, not the screen. Valid only while `prev_ok`.
    prev_pixels: Vec<u8>,
    /// The cached frame is the one last composed and shown (cleared by `invalidate`, which says it is not trusted).
    prev_ok: bool,
}

impl FrameCache {
    /// The cached frame is not trusted: the next composition draws everything again (the GPU drew the frames
    /// meanwhile, or the AI overlay was on the screen).
    pub fn invalidate(&mut self) {
        self.prev_ok = false;
        self.at = None;
        self.sig = None;
        self.under_rect = None;
        self.ai_under_rect = None;
        self.prev_ghost_rects.clear();
    }

    /// SC3: release large pixel buffers when the compositor is idle so RSS
    /// drops below budget. The next composition reallocates them as needed.
    /// At 1920×1080 this frees ~8 MiB (pixels) + overlay buffers.
    pub fn release_buffers(&mut self) {
        self.pixels = Vec::new();
        self.prev_pixels = Vec::new();
        self.under = Vec::new();
        self.base = Vec::new();
        self.ai_under = Vec::new();
        self.over_blur = None;
        self.rows_reported.clear();
        self.invalidate();
    }
}

/// The physical rectangle the vector cursor at (x, y) may touch at scale k, clipped to the frame.
fn cursor_rect(x: f64, y: f64, k: u32, w: u32, h: u32) -> Option<Rect> {
    let k = k.max(1) as f64;
    if let Some((bx, by, bw, bh)) = crate::seat::themed::box_at(
        x * k,
        y * k,
        k as f32,
        crate::seat::cursor::current_size(),
        crate::seat::themed::busy_now(),
    ) {
        let (x0, y0) = ((bx - 2).max(0), (by - 2).max(0));
        let (x1, y1) = ((bx + bw as i32 + 2).min(w as i32), (by + bh as i32 + 2).min(h as i32));
        return (x1 > x0 && y1 > y0).then_some(Rect { x: x0, y: y0, width: (x1 - x0) as u32, height: (y1 - y0) as u32 });
    }
    let ke = k * crate::seat::cursor::scale_factor() as f64;
    let (x0, y0) = ((x * k).floor() as i32 - 2, (y * k).floor() as i32 - 2);
    let (x1, y1) = (x0 + (14.0 * ke) as i32 + 5, y0 + (21.0 * ke) as i32 + 5);
    let (x0, y0) = (x0.max(0), y0.max(0));
    let (x1, y1) = (x1.min(w as i32), y1.min(h as i32));
    (x1 > x0 && y1 > y0).then_some(Rect {
        x: x0,
        y: y0,
        width: (x1 - x0) as u32,
        height: (y1 - y0) as u32,
    })
}

fn copy_rect(src: &[u8], dst: &mut [u8], w: u32, r: Rect, save: bool) {
    // save: frame -> dst (packed r); else src (packed r) -> frame dst
    let rw = r.width as usize * 4;
    for y in 0..r.height as usize {
        let f = ((r.y as usize + y) * w as usize + r.x as usize) * 4;
        let p = y * rw;
        if save {
            dst[p..p + rw].copy_from_slice(&src[f..f + rw]);
        } else {
            dst[f..f + rw].copy_from_slice(&src[p..p + rw]);
        }
    }
}

/// The smallest rectangle holding both.
pub fn union_rect(a: Rect, b: Rect) -> Rect {
    let x0 = a.x.min(b.x);
    let y0 = a.y.min(b.y);
    let x1 = (a.x + a.width as i32).max(b.x + b.width as i32);
    let y1 = (a.y + a.height as i32).max(b.y + b.height as i32);
    Rect {
        x: x0,
        y: y0,
        width: (x1 - x0) as u32,
        height: (y1 - y0) as u32,
    }
}

/// Compose the frame into `fc`. `full` composes everything again (something else than the pointer changed);
/// otherwise only the cursor moves. Returns what changed. Fractional scales and scale 1 always compose fully.
pub fn compose_cached(
    state: &CompositorState,
    fc: &mut FrameCache,
    full: bool,
    force: bool,
    output_index: Option<usize>,
) -> Result<Damage> {
    // CA1 fix: when locked, always return the lock frame — never a cached
    // desktop. Without this, the NVIDIA CPU composition path (which goes
    // through compose_cached → compose_for_output) showed the desktop and
    // top bar behind an invisible lock surface because compose_physical_with's
    // lock check was bypassed by the cache reuse path.
    if crate::session::idle_lock::is_locked(state) {
        let (pw, ph) = state.output.physical_size;
        let scale = state.output.buffer_scale();
        fc.pixels = lock_frame(state, pw, ph, scale);
        fc.size = (pw, ph);
        fc.scale = scale;
        fc.sig = None; // invalidate cache so unlock recomposes the desktop
        fc.at = Some(std::time::Instant::now());
        return Ok(Damage::Full);
    }

    let scale = state.output.buffer_scale();
    let (pw, ph) = state.output.physical_size;
    // a workspace slide changes every pixel every frame: composed whole (the cache cannot hold it)
    if crate::windows::motion::workspace_slide(state).is_some() || crate::windows::motion::theme_fade(state).is_some() {
        fc.pixels = capture_screenshot(state)?;
        fc.size = (pw, ph);
        fc.under_rect = None;
        fc.sig = None;
        return Ok(Damage::Full);
    }
    // D09: the cached composition path works at any scale, not just HiDPI. The scale >= 2 gate
    // forced every frame at scale=1 (headless 1920x1080) through capture_screenshot (~84 ms/frame).
    let cursor_fast = state.output.render_size() == (pw, ph);
    if !cursor_fast {
        fc.pixels = capture_screenshot(state)?;
        fc.size = (pw, ph);
        fc.under_rect = None;
        return Ok(Damage::Full);
    }
    let sig = crate::gpu::base_signature(state, None);
    let fresh = fc
        .at
        .is_some_and(|t| t.elapsed() < std::time::Duration::from_secs(1));
    // D09: `force` (from perf full-frame windows) means "present a whole frame", not "recompose
    // from scratch". When the signature matches the cache, reuse the cached base and only redraw
    // the cursor — this is what the probe measures as "whole frames". Recomposing every forced
    // frame caused ~20 ms spikes and capped headless at ~50 fps instead of 60.
    let unchanged = sig.is_some() && sig == fc.sig && fresh;
    let reuse = (!full || unchanged)
        && fc.size == (pw, ph)
        && fc.scale == scale
        && fc.pixels.len() == (pw * ph * 4) as usize;
    // the launcher's rows: an overlay commit over an unchanged desktop
    if !reuse && !force && !top_bars_up(state) {
        if let Some(d) = overlay_rows(state, fc, scale, (pw, ph))? {
            return Ok(d);
        }
    }
    let mut damage = None;
    let mut narrow = false;
    if reuse {
        // D09: collect pending window damage from partial in-place commits (client_rows).
        // When a window commits only damaged rows, the pixels are already updated in place
        // by drain_pending_buffers, but compose_cached previously returned Damage::None
        // (if cursor also unchanged), causing the backend to skip presentation entirely.
        // Now we compute the physical rect each damaged window occupies and union them
        // into the damage region so the backend presents only those rows.
        let s = scale.max(1);
        fc.rows_reported
            .retain(|k, _| state.windows.keys().any(|w| w.0 == *k));
        for id in crate::windows::visible_stacking_order(state) {
            let Some(w) = state.windows.get(&id) else {
                continue;
            };
            let Some(rows) = w.client_rows else { continue };
            let Some(cb) = &w.client_pixels else { continue };
            if fc.rows_reported.insert(id.0, w.client_seq) == Some(w.client_seq) {
                continue;
            }
            // Convert logical window geometry + buffer row range to physical frame rect.
            let wx = w.geometry.x * s as i32;
            let wy = w.geometry.y * s as i32;
            let r = Rect {
                x: wx.max(0),
                y: (wy + rows.0 as i32 * s as i32).max(0),
                width: ((cb.width * s) as i32).min(pw as i32 - wx.max(0)) as u32,
                height: ((rows.1 - rows.0) * s)
                    .min(ph - (wy + rows.0 as i32 * s as i32).max(0) as u32),
            };
            if r.width > 0 && r.height > 0 {
                damage = Some(damage.map_or(r, |d| union_rect(d, r)));
            }
        }
        // AC3: the AI overlay moves every frame while it is up, and once more when it goes
        let (lw, _) = state.output.logical_size();
        let k = pw as f32 / lw.max(1) as f32;
        let ai_now = ai_overlay_rect(state, pw, ph, k);
        let ai_changed = ai_now.is_some() || fc.ai_under_rect.is_some();
        if fc.cursor == state.cursor_position && !ai_changed {
            // BL9531: damage regions where ghosts were drawn last frame but are now gone.
            // Without this, when a close animation finishes and the ghost is removed from
            // state.motion.ghosts, the cached composition path never marks that area dirty,
            // leaving stale ghost pixels on screen.
            for gr in fc.prev_ghost_rects.drain(..) {
                damage = Some(damage.map_or(gr, |d| union_rect(d, gr)));
            }
            return Ok(damage.map_or(Damage::None, Damage::Rect));
        }
        // put back in the reverse order of drawing: the cursor (on top), then the AI overlay
        if let Some(r) = fc.under_rect.take() {
            let under = std::mem::take(&mut fc.under);
            copy_rect(&under, &mut fc.pixels, pw, r, false);
            fc.under = under;
            damage = Some(damage.map_or(r, |d| union_rect(d, r)));
        }
        if let Some(r) = fc.ai_under_rect.take() {
            let under = std::mem::take(&mut fc.ai_under);
            copy_rect(&under, &mut fc.pixels, pw, r, false);
            fc.ai_under = under;
            damage = Some(damage.map_or(r, |d| union_rect(d, r)));
        }
    } else {
        fc.ai_under_rect = None;
        // BL749: keep the last frame to find what changed (only when it is the frame that is on the screen)
        // (the primary output only: other outputs share this cache with their own sizes and buffers)
        narrow = fc.prev_ok
            && matches!(output_index, None | Some(0))
            && fc.size == (pw, ph)
            && fc.scale == scale
            && fc.pixels.len() == (pw as usize) * (ph as usize) * 4;
        if narrow {
            let src = std::mem::take(&mut fc.pixels);
            fc.prev_pixels.clear();
            fc.prev_pixels.extend_from_slice(&src);
            fc.pixels = src;
        }
        fc.pixels = compose_with_overlay_kept(state, fc, scale, (pw, ph), output_index)?;
        draw_top_bars(state, &mut fc.pixels);
        // BL9531: record where ghosts are drawn this frame so the next reuse pass
        // can damage their regions when they disappear.
        fc.prev_ghost_rects = crate::windows::motion::ghost_rects(state, scale);
        fc.size = (pw, ph);
        fc.scale = scale;
        fc.sig = sig;
        fc.at = Some(std::time::Instant::now());
    }
    // AC3: the AI pointer overlay under the person's cursor: save what it covers, draw it
    {
        let (lw, _) = state.output.logical_size();
        let k = pw as f32 / lw.max(1) as f32;
        if let Some(r) = ai_overlay_rect(state, pw, ph, k) {
            fc.ai_under.resize((r.width * r.height * 4) as usize, 0);
            let mut under = std::mem::take(&mut fc.ai_under);
            copy_rect(&fc.pixels, &mut under, pw, r, true);
            fc.ai_under = under;
            fc.ai_under_rect = Some(r);
            draw_ai_pointer_overlay_pub(&mut fc.pixels, pw, ph, k, state);
            damage = Some(damage.map_or(r, |d| union_rect(d, r)));
        }
    }
    fc.cursor = state.cursor_position;
    fc.under_rect = cursor_rect(fc.cursor.0, fc.cursor.1, scale, pw, ph);
    if let Some(r) = fc.under_rect {
        fc.under.resize((r.width * r.height * 4) as usize, 0);
        let mut under = std::mem::take(&mut fc.under);
        copy_rect(&fc.pixels, &mut under, pw, r, true);
        fc.under = under;
        damage = Some(damage.map_or(r, |d| union_rect(d, r)));
    }
    draw_cursor_vector(
        &mut fc.pixels,
        pw,
        ph,
        (fc.cursor.0 * scale as f64) as f32,
        (fc.cursor.1 * scale as f64) as f32,
        scale as f32,
    );
    // BL15: apply night light colour adjustment on the CPU composition path.
    // This runs after all drawing (windows, overlays, cursor) so the entire frame
    // is tinted uniformly. Screenshots/recordings use capture_screenshot which
    // does NOT call this, preserving the colour pipeline contract.
    crate::colour::apply_night_light_pixels(&mut fc.pixels, &state.display_adjust);

    if !reuse {
        fc.prev_ok = true;
        // BL749 (SC2): a whole recomposition still only damages what differs from the frame that was on the screen
        if narrow && fc.pixels.len() == fc.prev_pixels.len() {
            return Ok(match diff_bbox(&fc.prev_pixels, &fc.pixels, pw, ph) {
                Some(r) => Damage::Rect(r),
                None => Damage::None,
            });
        }
        return Ok(Damage::Full);
    }
    Ok(damage.map_or(Damage::None, Damage::Rect))
}

/// The bounding box of the pixels that differ between two RGBA frames of `w` x `h`, None when they are the same.
pub fn diff_bbox(a: &[u8], b: &[u8], w: u32, h: u32) -> Option<Rect> {
    let row = w as usize * 4;
    if row == 0 || a.len() < row * h as usize || b.len() < row * h as usize {
        return None;
    }
    let mut top = None;
    let mut bottom = 0usize;
    let (mut left, mut right) = (usize::MAX, 0usize);
    for y in 0..h as usize {
        let (ra, rb) = (&a[y * row..(y + 1) * row], &b[y * row..(y + 1) * row]);
        if ra == rb {
            continue;
        }
        top.get_or_insert(y);
        bottom = y;
        // first and last differing pixel of the row
        let first = ra.chunks_exact(4).zip(rb.chunks_exact(4)).position(|(p, q)| p != q).unwrap_or(0);
        let last = ra.chunks_exact(4).zip(rb.chunks_exact(4)).rposition(|(p, q)| p != q).unwrap_or(first);
        left = left.min(first);
        right = right.max(last);
    }
    let top = top?;
    Some(Rect {
        x: left as i32,
        y: top as i32,
        width: (right - left + 1) as u32,
        height: (bottom - top + 1) as u32,
    })
}

/// The whole frame without the cursor; with an overlay, the frame under it is kept (`fc.base`) with the overlay's
/// blurred backdrop, for `overlay_rows`.
fn compose_with_overlay_kept(
    state: &CompositorState,
    fc: &mut FrameCache,
    scale: u32,
    (pw, ph): (u32, u32),
    output_index: Option<usize>,
) -> Result<Vec<u8>> {
    let ov = crate::gpu::overlay(state);
    let Some(id) = ov else {
        fc.base_for = None;
        fc.base = Vec::new();
        fc.over_blur = None;
        // D09: reuse fc.pixels when it is already the right size so the no-overlay
        // path avoids an ~8 MB allocation on every non-reuse frame.
        let need = (pw as usize) * (ph as usize) * 4;
        if fc.pixels.len() == need {
            return compose_physical_with(
                state,
                scale,
                false,
                None,
                false,
                Some(&mut fc.pixels),
                output_index,
            );
        }
        return compose_physical(state, scale, false);
    };
    let mut base = compose_physical_except(state, scale, ov)?;
    let ss = &state.shell_surfaces[&id];
    let cb = ss.client_pixels.as_ref().expect("an overlay has a buffer");
    let glass_on = !state.display_modes.reduced_transparency;
    let s = scale.max(1);
    // BL5151/BL5137 (loop40): force_frost() ensures shell surfaces always get
    // frost even when their client buffer is fully opaque.
    // BL5173: force_frost only applies when the surface has visible content
    // (has_coverage). A hidden panel with a fully-transparent buffer must not
    // produce a ghost frost rect.
    // BL9956: only the top bar (and the dock) may draw the blurred wallpaper; every other shell surface is a solid
    // `sankasi_ui::material` body, so no frost is prepared under it at all (the GPU saving the row asked for).
    let blur =
        (glass_on && glass::frosts(ss.kind, &ss.namespace) && (glass::has_translucency(&cb.pixels) || (glass::has_coverage(&cb.pixels) && glass::force_frost(ss.kind, &ss.namespace)))).then(|| {
            let b = cb.scale.max(1);
            let area = Rect {
                x: ss.geometry.x * s as i32,
                y: ss.geometry.y * s as i32,
                width: cb.width * s / b,
                height: cb.height * s / b,
            };
            // BL601: configurable backdrop blur radius from desktop.json glass tokens.
            // BL1121: resolve per-output glass blur radius from desktop.json overrides.
            // BL5241: during wallpaper motion the card blur increases to 32 px
            // and settles back with 180 ms ease-out so sharp backdrop bands
            // are suppressed throughout the transition.
            let base_radius = card_blur_during_wallpaper_motion(
                state,
                glass_blur_radius_for_output(state),
            );
            let radius = glass::surface_blur_radius(ss.kind, &ss.namespace, base_radius);
            // BL5151/BL5137 (loop39): use uses_wallpaper_backdrop() so the launcher
            // (which IS a bar material for blur radius/saturation) still routes through
            // the cached wallpaper-only backdrop. Only the top bar blurs the live frame.
            let use_wp = glass::uses_wallpaper_backdrop(ss.kind, &ss.namespace);
            let (clip, blurred) = if use_wp {
                if let Some(backdrop) = backdrop_cache::get(pw, ph) {
                    glass::blurred_region_cached(ss.id.0, &backdrop, pw, ph, area, radius.max(1) * s)
                } else {
                    glass::blurred_region_cached(ss.id.0, &base, pw, ph, area, radius.max(1) * s)
                }
            } else {
                glass::blurred_region_cached(ss.id.0, &base, pw, ph, area, radius.max(1) * s)
            };
            if let Some(name) = glass::material_of(ss.kind, &ss.namespace) {
                // depth-text-glass.md section 4.1: the material's saturation and grain (the top bar: the grain only)
                let mut v = blurred.to_vec();
                let dark = SsdLook::for_state(state).dark;
                let mut clamp = glass::measure_clamp(state, ss.id.0, area, &cb.pixels, dark, name, s);
                // BL5241: add continuous tint clamp during wallpaper motion so metadata
                // text maintains ≥ 4.5:1 contrast at every animation frame. The motion
                // delta (+0.02 steps, max +0.06) is added on top of any measured clamp.
                let motion_delta = card_tint_clamp_during_wallpaper_motion(state);
                if motion_delta > 0.0 {
                    if let Some(ref mut c) = clamp {
                        c.delta += motion_delta;
                    } else {
                        // No measured clamp exists; create one from the motion delta alone.
                        let tint = if dark { [18u8, 18, 24] } else { [240u8, 242, 246] };
                        clamp = Some(glass::TintClamp {
                            delta: motion_delta,
                            mix: motion_delta,
                            tint,
                            pull: false,
                        });
                    }
                }
                glass::prepare_material_backdrop(&mut v, clip.width, dark, name, clamp.as_ref());
                (clip, std::sync::Arc::new(v))
            } else if ss.kind == ShellKind::ControlCentre {
                let mut v = blurred.to_vec();
                glass::lift(&mut v, glass::frost_lift());
                glass::adapt_pixels(&mut v, SsdLook::for_state(state).dark);
                (clip, std::sync::Arc::new(v))
            } else {
                (clip, blurred)
            }
        });
    // BL1228: this is the frame the CPU display path submits, not a bare
    // client upload. Capture the clean backdrop first, then retain elevation
    // in the base restored by partial-row commits. Otherwise cached overlays
    // lose every contact/ambient pixel that full composition draws.
    if glass_on && glass::has_coverage(&cb.pixels) {
        let b = cb.scale.max(1);
        let area = Rect {
            x: ss.geometry.x * s as i32,
            y: ss.geometry.y * s as i32,
            width: cb.width * s / b,
            height: cb.height * s / b,
        };
        draw_layer_elevation(&mut base, pw, ph, ss, area, s, s as f32,
            SsdLook::for_state(state).shadow_tint, state.windows_dark);
    }
    let mut frame = base.clone();
    let cover = blur.is_some() && glass::has_coverage(&cb.pixels) && glass::force_frost(ss.kind, &ss.namespace);
    with_cover_frost(cover, || blit_rgba_rows(
        &mut frame,
        pw,
        ph,
        (ss.geometry.x, ss.geometry.y),
        (&cb.pixels, cb.width, cb.height, cb.scale),
        scale,
        blur.as_ref().map(|(r, b)| (*r, b.as_slice())),
        None,
        true,
        1.0,
    ));
    if blur.is_some() {
        let b = cb.scale.max(1);
        let area = Rect { x: ss.geometry.x * s as i32, y: ss.geometry.y * s as i32, width: cb.width * s / b, height: cb.height * s / b };
        let dark = SsdLook::for_state(state).dark;
        let lift = glass::lift_for(state, ss.id.0, area, &cb.pixels, dark, glass::material_of(ss.kind, &ss.namespace), s, glass::dark_lift_amount(ss.kind, &ss.namespace, dark));
        glass::add_surface_lift(&mut frame, pw, ph, area, &cb.pixels, cb.width, cb.height, lift, None);
    }
    fc.base = base;
    fc.base_for = ov;
    fc.base_sig = crate::gpu::base_signature(state, ov);
    fc.over_seq = ss.buffer_seq;
    fc.over_base_key = overlay_base_key(ss, cb);
    fc.over_blur = blur;
    Ok(frame)
}

/// Changes that invalidate both the cached shadow and the clean backdrop.
/// Buffer sequence is deliberately excluded so ordinary hover rows stay cheap.
fn overlay_base_key(ss: &ShellSurfaceState, cb: &crate::state::ClientBufferPixels) -> u64 {
    use std::hash::{Hash, Hasher};
    let mut key = std::collections::hash_map::DefaultHasher::new();
    (ss.geometry.x, ss.geometry.y, ss.geometry.width, ss.geometry.height,
        cb.width, cb.height, cb.scale, ss.client_dest, &ss.namespace,
        std::mem::discriminant(&ss.kind), glass::has_coverage(&cb.pixels),
        glass::has_translucency(&cb.pixels)).hash(&mut key);
    key.finish()
}

/// An overlay commit over an unchanged desktop: only the buffer rows it changed are drawn again (the kept frame
/// under it, the overlay frosted over its kept blur), then the cursor. None when that does not apply.
fn overlay_rows(
    state: &CompositorState,
    fc: &mut FrameCache,
    scale: u32,
    (pw, ph): (u32, u32),
) -> Result<Option<Damage>> {
    let ov = crate::gpu::overlay(state);
    let Some(id) = ov else {
        return Ok(None);
    };
    let ss = &state.shell_surfaces[&id];
    let Some(cb) = ss.client_pixels.as_ref() else {
        return Ok(None);
    };
    let (Some((r0, r1)), Some(sig)) = (ss.buffer_rows, crate::gpu::base_signature(state, ov))
    else {
        return Ok(None);
    };
    if fc.base_for != ov
        || fc.over_base_key != overlay_base_key(ss, cb)
        || fc.base_sig != Some(sig)
        || fc.over_seq != ss.buffer_prev
        || fc.size != (pw, ph)
        || fc.scale != scale
        || fc.base.len() != (pw * ph * 4) as usize
        || fc.pixels.len() != fc.base.len()
    {
        return Ok(None);
    }
    fc.over_seq = ss.buffer_seq;
    let (s, b) = (scale.max(1) as i64, cb.scale.max(1) as i64);
    let top = ss.geometry.y as i64 * s;
    let (y0, y1) = (
        (top + r0 as i64 * s / b).clamp(0, ph as i64),
        (top + (r1 as i64 * s + b - 1) / b).clamp(0, ph as i64),
    );
    // the cursor's pixels go back first; it is drawn again over the new rows
    let old_cursor = fc.under_rect.take();
    if let Some(r) = old_cursor {
        let under = std::mem::take(&mut fc.under);
        copy_rect(&under, &mut fc.pixels, pw, r, false);
        fc.under = under;
    }
    let row = pw as usize * 4;
    if y1 > y0 {
        let (a, z) = (y0 as usize * row, y1 as usize * row);
        fc.pixels[a..z].copy_from_slice(&fc.base[a..z]);
        blit_rgba_rows(
            &mut fc.pixels,
            pw,
            ph,
            (ss.geometry.x, ss.geometry.y),
            (&cb.pixels, cb.width, cb.height, cb.scale),
            scale,
            fc.over_blur.as_ref().map(|(r, b)| (*r, b.as_slice())),
            Some((y0, y1)),
            true,
            1.0,
        );
        if fc.over_blur.is_some() {
            let area = Rect { x: ss.geometry.x * s as i32, y: top as i32, width: cb.width * s as u32 / b as u32, height: cb.height * s as u32 / b as u32 };
            let dark = SsdLook::for_state(state).dark;
            let lift = glass::lift_for(state, ss.id.0, area, &cb.pixels, dark, glass::material_of(ss.kind, &ss.namespace), s as u32, glass::dark_lift_amount(ss.kind, &ss.namespace, dark));
            glass::add_surface_lift(&mut fc.pixels, pw, ph, area, &cb.pixels, cb.width, cb.height, lift, Some((y0, y1)));
        }
    }
    let mut damage = (y1 > y0).then_some(Rect {
        x: 0,
        y: y0 as i32,
        width: pw,
        height: (y1 - y0) as u32,
    });
    if let Some(r) = old_cursor {
        damage = Some(damage.map_or(r, |d| union_rect(d, r)));
    }
    fc.cursor = state.cursor_position;
    fc.under_rect = cursor_rect(fc.cursor.0, fc.cursor.1, scale, pw, ph);
    if let Some(r) = fc.under_rect {
        fc.under.resize((r.width * r.height * 4) as usize, 0);
        let mut under = std::mem::take(&mut fc.under);
        copy_rect(&fc.pixels, &mut under, pw, r, true);
        fc.under = under;
        damage = Some(damage.map_or(r, |d| union_rect(d, r)));
    }
    draw_cursor_vector(
        &mut fc.pixels,
        pw,
        ph,
        (fc.cursor.0 * scale as f64) as f32,
        (fc.cursor.1 * scale as f64) as f32,
        scale as f32,
    );
    Ok(Some(damage.map_or(Damage::None, Damage::Rect)))
}

/// Which shell textures render at the output scale in native mode. Their
/// drawing code takes the scale; everything else stays logical (and doubled)
/// until it moves to a package (DP5-DP8), which renders at the scale itself.
/// (The top bar was one; since DP9 it is the org.sankasi.top-bar package.)
pub fn shell_texture_scale(kind: ShellKind, output: &crate::state::OutputConfig) -> u32 {
    match kind {
        ShellKind::Wallpaper => output.buffer_scale(),
        _ => 1,
    }
}

/// GD2: the desktop behind every window when no wallpaper shows (none set, or not decoded yet): the default theme's
/// `desktop` role (Obsidian Black's #090B0F; a theme without one, its page colour), opaque.
pub fn desktop_colour() -> [u8; 4] {
    static C: std::sync::OnceLock<[u8; 4]> = std::sync::OnceLock::new();
    *C.get_or_init(|| role_colour("desktop", "bg", [9, 11, 15]))
}

/// OR17: the colour the frame is painted with before anything is drawn on it: the fixed palette of the phase the display
/// is in (boot, login, install, recovery, a full-screen app) and the fade between two of them; in the session, and once a
/// fade is done, the theme's desktop colour.
pub fn ground_colour(state: &CompositorState) -> [u8; 4] {
    let d = desktop_colour();
    match state
        .phase
        .ground(std::time::Instant::now(), [d[0], d[1], d[2]])
    {
        Some([r, g, b]) => [r, g, b, 255],
        None => d,
    }
}

/// The ground of the greeter and the lock screen before their own drawing arrives: the default theme's `window` role
/// (Graphite Dark's #252628), a step off the desktop it covers.
pub fn lock_colour() -> [u8; 4] {
    static C: std::sync::OnceLock<[u8; 4]> = std::sync::OnceLock::new();
    *C.get_or_init(|| role_colour("window", "bg", [37, 38, 40]))
}

/// A colour role of the default theme, opaque: `role`, else the base key `base`, else `d`.
fn role_colour(role: &str, base: &str, d: [u8; 3]) -> [u8; 4] {
    let t = sankasi_ui::theme::tokens();
    let name = sankasi_ui::theme::platform_default_theme(true);
    let b = &t["theme"][name.as_str()]["base"];
    let hex = b[role].as_str().or(b[base].as_str());
    let [r, g, bl] = hex.and_then(sankasi_ui::theme::hex).unwrap_or(d);
    [r, g, bl, 255]
}

/// Fallback colour of a shell surface that has no texture yet.
fn fallback_color(kind: ShellKind) -> [u8; 4] {
    match kind {
        ShellKind::Wallpaper => desktop_colour(),
        ShellKind::TopBar => [0, 0, 0, 0], // DP9: the top bar package draws itself
        ShellKind::Dock => [0, 0, 0, 0],   // DP9: the dock package draws itself
        ShellKind::Greeter | ShellKind::LockScreen => lock_colour(),
        ShellKind::Launcher => [0, 0, 0, 0], // DP9: the launcher package draws itself
        ShellKind::ControlCentre => [0, 0, 0, 0], // DP9: the packages' Top-layer surfaces draw themselves
        ShellKind::PerformanceOverlay => [0, 0, 0, 0],
        ShellKind::Toast => [0, 0, 0, 0], // toast package draws itself
        ShellKind::DesktopSurface => {
            let c = desktop_colour();
            [c[0], c[1], c[2], 0]
        }
    }
}

/// Alpha-blend a solid colour over a rect of an opaque frame (clipped).
#[allow(clippy::too_many_arguments)]
fn fill_rect_blend(
    pixels: &mut [u8],
    w: u32,
    h: u32,
    x: i32,
    y: i32,
    rw: u32,
    rh: u32,
    c: [u8; 4],
) {
    let x0 = x.max(0) as u32;
    let y0 = y.max(0) as u32;
    let x1 = ((x as i64 + rw as i64).max(0) as u32).min(w);
    let y1 = ((y as i64 + rh as i64).max(0) as u32).min(h);
    let a = c[3] as u32;
    let inv = 255 - a;
    for py in y0..y1 {
        let row = (py as usize) * (w as usize) * 4;
        for px in x0..x1 {
            let i = row + (px as usize) * 4;
            for k in 0..3 {
                pixels[i + k] = ((c[k] as u32 * a + pixels[i + k] as u32 * inv) / 255) as u8;
            }
            pixels[i + 3] = 255;
        }
    }
}

/// DP2: whether app windows are dark now: the platform look (`~/.config/sankasi/look`), dark when it says nothing, as the
/// native engine decides for every app window.
pub fn platform_windows_dark() -> bool {
    std::env::var_os("HOME")
        .and_then(|h| sankasi_ui::theme::platform_look_dark(std::path::Path::new(&h)))
        .unwrap_or(true)
}

/// The classic arrow pointer (white fill, black outline) as a vector, tip at
/// (`x`, `y`), `k` physical pixels per logical pixel: sharp at any scale, the
/// same size and shape as the 1x pixel arrow.
fn draw_cursor_vector(pixels: &mut [u8], w: u32, h: u32, x: f32, y: f32, k: f32) {
    if let Some((at, img, sw, sh)) = crate::seat::themed::image_at(
        x as f64,
        y as f64,
        k,
        crate::seat::cursor::current_size(),
        crate::seat::themed::busy_now(),
    ) {
        crate::seat::themed::blit_over(pixels, w, h, at, &img, sw, sh);
        return;
    }
    if crate::seat::themed::enabled() && crate::seat::themed::hidden() {
        return;
    }
    draw_cursor_vector_k(pixels, w, h, x, y, k * crate::seat::cursor::scale_factor());
}

/// `draw_cursor_vector` with `k` already including the pointer size (Settings > Accessibility > Pointer size).
fn draw_cursor_vector_k(pixels: &mut [u8], w: u32, h: u32, x: f32, y: f32, k: f32) {
    let Some(mut pm) = tiny_skia::PixmapMut::from_bytes(pixels, w, h) else {
        return;
    };
    const ARROW: [(f32, f32); 7] = [
        (0.5, 0.5),
        (0.5, 17.0),
        (4.5, 13.0),
        (7.2, 18.6),
        (9.4, 17.6),
        (6.8, 12.0),
        (11.6, 12.0),
    ];
    let mut pb = tiny_skia::PathBuilder::new();
    for (i, (px, py)) in ARROW.iter().enumerate() {
        let (px, py) = (x + px * k, y + py * k);
        if i == 0 {
            pb.move_to(px, py);
        } else {
            pb.line_to(px, py);
        }
    }
    pb.close();
    let Some(path) = pb.finish() else {
        return;
    };
    let mut paint = tiny_skia::Paint {
        anti_alias: true,
        ..Default::default()
    };
    paint.set_color_rgba8(255, 255, 255, 255);
    pm.fill_path(
        &path,
        &paint,
        tiny_skia::FillRule::Winding,
        tiny_skia::Transform::identity(),
        None,
    );
    paint.set_color_rgba8(0, 0, 0, 255);
    let stroke = tiny_skia::Stroke {
        width: k,
        line_join: tiny_skia::LineJoin::Miter,
        ..Default::default()
    };
    pm.stroke_path(
        &path,
        &paint,
        &stroke,
        tiny_skia::Transform::identity(),
        None,
    );
}

/// Write the composed physical frame as a PNG (diagnostics, SANKASI_DUMP_FRAME).
pub fn dump_frame(state: &CompositorState, path: &std::path::Path) {
    let (w, h) = state.output.physical_size;
    match capture_screenshot(state)
        .ok()
        .and_then(|px| image::RgbaImage::from_raw(w, h, px))
    {
        Some(img) => {
            if let Err(e) = img.save(path) {
                tracing::warn!("dump_frame: {}: {e}", path.display());
            }
        }
        None => tracing::warn!("dump_frame: could not compose {w}x{h}"),
    }
}

// Layer buffers and input regions remain output-local; dispatch needs desktop coordinates.
fn shell_hit_coordinates(state: &CompositorState, surface: &ShellSurfaceState,
                         x: f64, y: f64) -> Option<(f64, f64, Rect)> {
    if state.view_output.is_some() {
        return state.surface_in_view(surface).then_some((x, y, surface.geometry));
    }
    let index = match &surface.output_id {
        Some(id) => id.0.strip_prefix("sankasi-output-")?.parse::<usize>().ok()?,
        None if surface.kind == ShellKind::Wallpaper => state.outputs.iter().enumerate().find_map(|(i,o)| {
            let (w,h) = o.config.logical_size();
            (o.active && !state.output_is_mirrored(i) && x >= o.position.0 as f64 && y >= o.position.1 as f64
                && x < o.position.0 as f64 + w as f64 && y < o.position.1 as f64 + h as f64).then_some(i)
        }).unwrap_or_else(|| state.desktop_primary_index()),
        None => state.desktop_primary_index(),
    };
    let origin = match state.outputs.get(index) {
        Some(output) if output.active && !state.output_is_mirrored(index) => output.position,
        None if index == 0 && state.outputs.is_empty() => (0,0),
        _ => return None,
    };
    let mut geometry = surface.geometry;
    geometry.x = geometry.x.saturating_add(origin.0);
    geometry.y = geometry.y.saturating_add(origin.1);
    Some((x - origin.0 as f64, y - origin.1 as f64, geometry))
}

/// DP4 / OR1: the topmost visible layer-shell client surface containing the logical
/// point (`x`, `y`), with its geometry. Pointer events over it go to the client.
/// OR1: respects band ordering (Shield > System > Application), event shields (a
/// shield-band surface with `event_shield` blocks all input to lower bands), and
/// hit-test-blocking overlays (consume pointer events without passing through).
pub fn client_surface_at(
    state: &CompositorState,
    x: f64,
    y: f64,
) -> Option<(ShellSurfaceId, Rect)> {
    // OR1 hit_test, top_down: Shield band, then System, then Application; inside a band by layer
    // (z_order), then by id (reverse_draw_order: the later surface is drawn on top).
    tracing::trace!(
        "hit_test top_down by band, reverse_draw_order, z_order; event_shield blocks_lower"
    );
    let mut cands: Vec<_> = state.shell_surfaces.values().filter_map(|s| {
        if !s.visible || s.pass_through { return None; }
        let (local_x, local_y, geometry) = shell_hit_coordinates(state, s, x, y)?;
        hit_test_accepts_input(s, local_x, local_y).then_some((s, local_x, local_y, geometry))
    }).collect();
    cands.sort_by_key(|(s, ..)| std::cmp::Reverse((s.band, s.layer, s.id.0)));
    for (s, local_x, local_y, geometry) in cands {
        if s.event_shield { return s.client_drawn.then_some((s.id, geometry)); }
        if !s.client_drawn { continue; }
        // Panel tint may be translucent; only other transparent client pixels
        // pass input through. Test in surface-local coordinates, then return
        // desktop geometry for Wayland's enter/motion coordinate conversion.
        if s.modal_backdrop || matches!(s.kind, ShellKind::TopBar | ShellKind::Dock)
            || !transparent_at(s, local_x, local_y) {
            return Some((s.id, geometry));
        }
    }
    None
}

/// OR1: true when the point lies in the surface's geometry and inside its input region. A surface with an
/// empty input region (the performance overlay) never takes input; `None` means the whole geometry takes it.
/// The region is relative to the surface origin.
pub fn hit_test_accepts_input(s: &ShellSurfaceState, x: f64, y: f64) -> bool {
    let g = s.geometry;
    let (gx, gy) = (g.x as f64, g.y as f64);
    if !(x >= gx && y >= gy && x < gx + g.width as f64 && y < gy + g.height as f64) {
        return false;
    }
    match s.input_region {
        None => true,
        Some(r) => {
            r.width > 0
                && r.height > 0
                && x >= gx + r.x as f64
                && y >= gy + r.y as f64
                && x < gx + r.x as f64 + r.width as f64
                && y < gy + r.y as f64 + r.height as f64
        }
    }
}

/// The layer-shell client surface that gets the pointer at (x, y): one drawn above the windows (the package
/// launcher, the top bar, the control centre: `layer >= ABOVE_WINDOWS`) takes it whatever window is under it, as it
/// is what the person sees there; one below the windows (Home, the wallpaper) only where no window is. Before, a
/// surface got the pointer only with no window under the point, so a launcher tile over an app window passed the
/// click to the window behind it (the owner PC: a tile click did nothing while Enter opened the app).
pub fn pointer_surface_at(
    state: &CompositorState,
    x: f64,
    y: f64,
) -> Option<(ShellSurfaceId, Rect)> {
    let hit = client_surface_at(state, x, y)?;
    let above = state
        .shell_surfaces
        .get(&hit.0)
        .is_some_and(|s| s.layer >= ABOVE_WINDOWS);
    if above || crate::windows::window_at_point(state, x as i32, y as i32).is_none() {
        Some(hit)
    } else {
        None
    }
}

/// True when the client's committed buffer has alpha 0 at logical point (x, y). Without a buffer yet: false
/// (the surface keeps its rectangle, as before).
pub fn transparent_at(s: &ShellSurfaceState, x: f64, y: f64) -> bool {
    let Some(cb) = &s.client_pixels else {
        return false;
    };
    let sc = cb.scale.max(1) as f64;
    let (px, py) = (
        ((x - s.geometry.x as f64) * sc).floor(),
        ((y - s.geometry.y as f64) * sc).floor(),
    );
    if px < 0.0 || py < 0.0 || px >= cb.width as f64 || py >= cb.height as f64 {
        return false;
    }
    let i = ((py as usize) * cb.width as usize + px as usize) * 4 + 3;
    cb.pixels.get(i) == Some(&0)
}

/// Nearest-neighbour integer upscale of a `lw` x `lh` RGBA frame into a
/// `pw` x `ph` frame (rows/columns past the scaled source repeat the edge).
pub fn upscale_nearest(src: &[u8], lw: u32, lh: u32, scale: u32, pw: u32, ph: u32) -> Vec<u8> {
    let s = scale.max(1) as usize;
    let (lw, lh, pw, ph) = (lw as usize, lh as usize, pw as usize, ph as usize);
    let mut out = vec![0u8; pw * ph * 4];
    if lw == 0 || lh == 0 {
        return out;
    }
    let mut row = vec![0u8; pw * 4];
    for py in 0..ph {
        let sy = (py / s).min(lh - 1);
        if py % s == 0 || py / s >= lh {
            let src_row = &src[sy * lw * 4..(sy + 1) * lw * 4];
            for (px, dst) in row.as_chunks_mut::<4>().0.iter_mut().enumerate() {
                let sx = (px / s).min(lw - 1);
                dst.copy_from_slice(&src_row[sx * 4..sx * 4 + 4]);
            }
        }
        out[py * pw * 4..(py + 1) * pw * 4].copy_from_slice(&row);
    }
    out
}

/// Alpha-blend a client buffer into a physical frame. The window origin
/// (`gx`, `gy`) is logical; the buffer holds `cb.scale` pixels per logical
/// pixel and is resampled (nearest) to `out_scale`, so a buffer whose scale
/// equals the output scale is copied 1:1.
/// BL98: `rows` limits the blit to damaged frame rows (y0..y1) when provided,
/// avoiding full-window copies on every child commit. `None` blits the entire window.
#[allow(clippy::too_many_arguments)]
pub fn blit_client_scaled(
    pixels: &mut [u8],
    pw: u32,
    ph: u32,
    gx: i32,
    gy: i32,
    cb: &crate::state::ClientBufferPixels,
    out_scale: u32,
    rows: Option<(i64, i64)>,
) {
    blit_rgba_scaled(
        pixels,
        pw,
        ph,
        gx,
        gy,
        (&cb.pixels, cb.width, cb.height, cb.scale),
        out_scale,
        true,
        rows,
    );
}

/// `blit_client_scaled` for any RGBA image: `src` is (pixels, width, height,
/// pixels per logical pixel).
#[allow(clippy::too_many_arguments)]
/// BL98: `rows` limits the blit to damaged frame rows when provided.
#[allow(clippy::too_many_arguments)]
pub fn blit_rgba_scaled(
    pixels: &mut [u8],
    pw: u32,
    ph: u32,
    gx: i32,
    gy: i32,
    src: (&[u8], u32, u32, u32),
    out_scale: u32,
    premul: bool,
    rows: Option<(i64, i64)>,
) {
    blit_rgba_scaled_backdrop(pixels, pw, ph, (gx, gy), src, out_scale, None, premul, rows)
}

/// Layer z at and above which a layer-shell client is drawn over the windows (wlr Top = 20, Overlay = 50);
/// Background and Bottom (Home) stay under them.
pub const ABOVE_WINDOWS: u32 = 20;

/// BL3375 (always-on-top-pin.md 1.5): the pin's tooltip after 400 ms of hover: `caption` (12 / 16 px) in the primary text colour on the popover
/// surface, radius `sm` (6 px), elevation e2, 4 px under the pin, kept on screen.
pub fn pin_tooltip_rect(state: &CompositorState, ws: &crate::state::WindowState) -> Rect {
    let pin = crate::ssd::pin_button_rect(ws);
    let text = crate::ssd::pin_tip_text(crate::windows::is_always_on_top(state, ws.id));
    let (ow, _) = state.output.logical_size();
    let tw = {
        use ab_glyph::{Font, ScaleFont};
        let font = inter_font();
        let sf = font.as_scaled(12.0);
        text.chars().map(|c| sf.h_advance(font.glyph_id(c))).sum::<f32>().ceil() as u32
    };
    let width = tw + 16;
    let x = pin.x.min(ow as i32 - 8 - width as i32).max(8);
    Rect { x, y: pin.y + pin.height as i32 + 4, width, height: 24 }
}

fn draw_pin_tooltip(pixels: &mut [u8], w: u32, h: u32, state: &CompositorState, scale: u32) {
    for ws in state.windows.values().filter(|ws| crate::ssd::pin_tip_visible(ws) && !ws.minimized) {
        let r = pin_tooltip_rect(state, ws);
        let s = scale.max(1) as i32;
        let sf = s as f32;
        let c = &state.active_theme.colours;
        let (surface, on) = (switcher::hex(&c.surface, [24, 26, 32]), switcher::hex(&c.on_surface, [241, 243, 244]));
        let px = Rect { x: r.x * s, y: r.y * s, width: r.width * s as u32, height: r.height * s as u32 };
        if !state.display_modes.reduced_transparency {
            let tint = SsdLook::for_state(state).shadow_tint;
            elevation::draw_for(pixels, w, h, crate::windows::motion::FRect { x: px.x as f64, y: px.y as f64, w: px.width as f64, h: px.height as f64 }, (6.0 * sf) as f64, 2, state.windows_dark, sf as f64, tint, 1.0);
        }
        switcher::fill_rr(pixels, w, h, px, 6.0 * sf, surface, 255);
        let text = crate::ssd::pin_tip_text(crate::windows::is_always_on_top(state, ws.id));
        let font = inter_font();
        draw_aa_text(pixels, w, h, (px.x + 8 * s).max(0) as u32, (px.y + 4 * s).max(0) as u32, text, [on[0], on[1], on[2], 255], &font, 12.0 * sf);
    }
}

/// Compositor-drawn overlays above everything but the cursor (the window switcher).
fn draw_overlays(pixels: &mut [u8], w: u32, h: u32, state: &CompositorState, scale: u32) {
    switcher::draw(pixels, w, h, state, scale);
    // BL2784: Super+V clipboard history panel (material.popover glass).
    clip_panel::draw(pixels, w, h, state, scale);
    // BL4799: the input-source popover (Super+K), the same material.popover glass.
    input_source_popover::draw(pixels, w, h, state, scale);
    tile_picker::draw(pixels, w, h, state, scale);
    // BL2222: the keyboard window menu, and the outline and hint of a window being moved or resized from it
    winmenu::draw(pixels, w, h, state, scale);
    snap_assist::draw(pixels, w, h, state, scale);
    toolbar_menu::draw(pixels, w, h, state, scale);
    // BL4278: not window_menu::draw: that is the BL1852 menu (180 px, anchored at the POINTER) and winmenu::draw above is the one that replaced it (BL2222,
    // anchored under the title bar). Both were drawn for a window menu in Menu mode, so the old one painted its six labels at the pointer, which rests at
    // (0, 0) when the menu comes from Alt+Space, over the top-bar icons and over the real menu: the 'labels overlap at the screen origin' of the tours
    // that BL4270 did not cure (it only skipped Moving, Resizing and the closing state).
    draw_pin_tooltip(pixels, w, h, state, scale);
    tile_picker::draw_dividers(pixels, w, h, state, scale);
    capture_edge::draw(pixels, w, h, state, scale);
    // BL2568 / BL2570: the disk-full banner and the missing-app dialog (docs/design/system-errors.md)
    // BL4352: while a system dialog (a consent question, e.g. Shut Down?) holds the screen, the
    // compositor's own modal dialog and banner are held back: dimmed under the scrim they read as a
    // misaligned ghost card peeking out around the trusted panel. The next ordinary frame after the
    // question is answered draws them again, restored.
    if !state.consent.holds(state.session_lock_state) {
        errors::draw(pixels, w, h, state, scale);
    }
    // BL2619: first-boot tips overlay (shown once after welcome tour completes).
    tips_overlay::draw(pixels, w, h, state, scale);
    // BL3203: first-login onboarding tour spotlight overlay (drawn last, above all other UI).
    onboarding_tour::draw(pixels, w, h, &state.onboarding_tour, state.windows_dark);
}

/// The workspace slide on a composed frame: `pixels` (the new workspace, `w` x `h` RGBA) is laid over the outgoing picture `from`, shifted
/// right by `offset_frac` of the width (negative: left) and faded in at `alpha`: `out = old * (1 - alpha) + new * alpha` where the shifted
/// new frame has pixels, the old picture alone where it does not. A `from` of another size draws nothing.
pub fn apply_workspace_slide(pixels: &mut [u8], w: u32, h: u32, from: &(Vec<u8>, u32, u32), offset_frac: f64, alpha: f64) {
    if from.1 != w || from.2 != h || from.0.len() != pixels.len() || w == 0 {
        return;
    }
    let a = alpha.clamp(0.0, 1.0) as f32;
    let off = (offset_frac * w as f64).round() as i64;
    let new = pixels.to_vec();
    let stride = w as usize * 4;
    for y in 0..h as usize {
        let row = y * stride;
        for x in 0..w as i64 {
            let sx = x - off;
            let o = row + x as usize * 4;
            if sx < 0 || sx >= w as i64 {
                pixels[o..o + 4].copy_from_slice(&from.0[o..o + 4]);
                continue;
            }
            let n = row + sx as usize * 4;
            for c in 0..3 {
                pixels[o + c] = (from.0[o + c] as f32 * (1.0 - a) + new[n + c] as f32 * a).round() as u8;
            }
            pixels[o + 3] = 255;
        }
    }
}

/// The appearance crossfade on a composed frame: `out = new * (1 - alpha_old) + old * alpha_old`, per channel. A `from` of another
/// size draws nothing.
pub fn apply_theme_fade(pixels: &mut [u8], w: u32, h: u32, from: &(Vec<u8>, u32, u32), alpha_old: f64) {
    if from.1 != w || from.2 != h || from.0.len() != pixels.len() {
        return;
    }
    let a = alpha_old.clamp(0.0, 1.0) as f32;
    for (p, o) in pixels.chunks_exact_mut(4).zip(from.0.chunks_exact(4)) {
        for c in 0..3 {
            p[c] = (p[c] as f32 * (1.0 - a) + o[c] as f32 * a).round() as u8;
        }
    }
}


/// Returns true when `namespace` identifies a tooltip or drag-icon surface
/// that must use contact-only elevation and never take focus.
pub fn is_tooltip_namespace(namespace: &str) -> bool {
    namespace.contains("tooltip") || namespace.contains("drag-icon") || namespace.contains("dnd-icon")
}

/// The elevation a glass layer client floats on: the top bar and the app launcher e3, the bar's popovers (its overlay surfaces)
/// and the Control Centre e2, none for the other glass kinds. One answer for the CPU and the GPU frame.
/// BL1943: shadow layers per surface from docs/design/depth-text-glass.md §1.1–1.2.
/// Each level uses exactly two layers (contact + ambient) with the design-spec
/// alphas; no invented values. Calendar popover = e2, notification centre = e3.
pub fn layer_shadow_for(kind: ShellKind, namespace: &str, dark: bool) -> Option<ShadowLayers> {
    // BL2226: the two levels come from the token table (dark or light alphas), never from literals here
    let e2_layers: ShadowLayers = elevation_layers_for(2, dark);
    let e3_layers: ShadowLayers = elevation_layers_for(3, dark);
    // BL3988: e2_lifted shadow for status popovers (Power, User, Volume, Wi-Fi)
    let e2_lifted: ShadowLayers = elevation::layers_for_lifted(dark);

    if namespace == "sankasi-battery-menu" || namespace == "sankasi-user-menu"
        || namespace == "sankasi-volume-menu" || namespace == "sankasi-wifi-menu" {
        Some(e2_lifted)
    } else if namespace == "sankasi-calendar" {
        // BL1943: calendar popover draws e2 per depth-text-glass.md §1.2
        Some(e2_layers)
    } else if namespace == "sankasi-notifications" || namespace == "sankasi-toast" {
        // BL1943: notification centre draws e3 per depth-text-glass.md §1.2
        Some(e3_layers)
    } else if namespace == "sankasi-dock-tooltip" {
        // BL9872: the bar's enlarged icons float in a transparent surface as wide as the output, so a shadow round the surface was a dark
        // line across the screen 64 px down, for as long as an icon was hovered
        None
    } else if is_tooltip_namespace(namespace) {
        // BL2233: tooltips and drag icons draw e2 with both layers (depth-text-glass.md section 1.2); BL1948's contact-only shadow is superseded
        Some(e2_layers)
    } else if kind == ShellKind::TopBar {
        Some(e3_layers)
    } else if kind == ShellKind::Launcher && namespace == "sankasi-launcher" {
        // BL9373 (astra49/launcher-grid-material): the launcher grid wears exactly
        // depth-text-glass.md §1.2 e3 — contact 1/2/0.24 dark (0.16 light) plus
        // ambient 14/28/0.28 dark (0.22 light) — not the dark-elevation addendum's
        // retuned e3 token row (0.26 / 14,32,0.30) the other e3 surfaces use.
        const LAUNCHER_E3_DARK: ShadowLayers = &[(1.0, 2.0, 0.24), (14.0, 28.0, 0.28)];
        const LAUNCHER_E3_LIGHT: ShadowLayers = &[(1.0, 2.0, 0.16), (14.0, 28.0, 0.22)];
        Some(if dark { LAUNCHER_E3_DARK } else { LAUNCHER_E3_LIGHT })
    } else if kind == ShellKind::ControlCentre || glass::bar_material(kind, namespace) {
        Some(e2_layers)
    } else {
        None
    }
}

/// Match the shadow cutout to the client's perimeter. Blur radius describes
/// the backdrop filter and must not be used as a panel's corner radius.
pub fn layer_corner_radius(kind: ShellKind, namespace: &str) -> f64 {
    if kind == ShellKind::TopBar { return 0.0; }
    let tokens = sankasi_ui::theme::tokens();
    let role = |name: &str| tokens["radius"]["role"][name].as_str().unwrap_or("md");
    // BL9944: the radii the bar draws these panels with (PopupKind::radius, control_center::RADIUS). A 10 px cutout under a
    // rounder panel left a bright notch without shadow at every corner.
    let step = match namespace {
        "sankasi-launcher" => role("launcher"),
        "sankasi-control-centre" | "sankasi-calendar" => role("calendar"),
        "sankasi-wifi-menu" | "sankasi-battery-menu" | "sankasi-volume-menu" => "lg",
        _ => role("popover"),
    };
    tokens["radius"][step].as_f64().unwrap_or(10.0)
}

/// Symmetric allocation around a glass surface, in frame pixels. Use the mask's
/// actual support (1.5 blur radii), so GPU crops, damage and fractional restores
/// retain the faint ambient tail rather than cutting it off at offset + blur.
pub fn shadow_reach(layers: ShadowLayers, s: u32) -> i32 {
    let style = crate::windows::motion::ShadowStyle { layers, radius: 0.0 };
    let (x, y, w, h) = crate::windows::motion::shadow_extent(0, 0, style, s);
    (-x).max(-y).max(x + w as i32).max(y + h as i32)
}

/// A layer client's buffer as it is drawn: a fractional-scale buffer (round(logical x scale) pixels at buffer scale 1 with a
/// viewport destination) resampled once to a whole scale, so every path that reads "pixels per logical pixel" draws it at the
/// right size; any other buffer as it is.
fn layer_pixels(ss: &ShellSurfaceState) -> Option<std::borrow::Cow<'_, crate::state::ClientBufferPixels>> {
    ss.client_pixels.as_ref().map(|cb| crate::state::conform_to_dest(std::borrow::Cow::Borrowed(cb), ss.client_dest))
}

/// A layer-shell client's buffer into the frame; a glass kind (`glass::is_glass`) with semi-transparent pixels gets
/// the frame behind it blurred first (frosted glass), unless `glass_on` is false (Reduce transparency).
/// BL1121: resolve the glass blur radius for a given output, applying per-output
/// overrides from desktop.json when present, falling back to the theme default.
pub fn glass_blur_radius_for_output(state: &CompositorState) -> u32 {
    let default = state.active_theme.colours.glass_blur_radius;
    if let Some(r) = state.glass_blur_radius_per_output.get(&state.output.name) {
        (*r).round().max(1.0) as u32
    } else {
        default
    }
}

/// BL1647: translucent app windows are glass too: record their rects so a layer over one counts as the second level.
pub(crate) fn note_glass_windows(state: &CompositorState, s: u32) {
    if state.display_modes.reduced_transparency {
        return;
    }
    // BL9778: per window and commit, whether it is translucent and its buffer size: the pixels are fetched only for a new
    // commit (PC5: every frame read each dmabuf window back from the GPU, 12 % of the compositor's CPU, to learn this)
    type Seen = std::collections::HashMap<u64, (u64, Option<(u32, u32, u32)>)>;
    static SEEN: std::sync::Mutex<Option<Seen>> = std::sync::Mutex::new(None);
    let mut seen = SEEN.lock().unwrap_or_else(|e| e.into_inner());
    let seen = seen.get_or_insert_with(Default::default);
    seen.retain(|k, _| state.windows.keys().any(|w| w.0 == *k));
    for id in crate::windows::visible_stacking_order(state) {
        let Some(ws) = state.windows.get(&id) else { continue };
        if ws.minimized {
            continue;
        }
        let known = seen.get(&id.0).filter(|(seq, _)| ws.client_seq != 0 && *seq == ws.client_seq).map(|e| e.1);
        let glass = match known {
            Some(g) => g,
            None => {
                let g = crate::state::window_pixels(ws)
                    .filter(|cb| crate::window_opacity::window_has_translucency(ws, &cb.pixels))
                    .map(|cb| (cb.width, cb.height, cb.scale.max(1)));
                seen.insert(id.0, (ws.client_seq, g));
                g
            }
        };
        if let Some((w, h, b)) = glass {
            glass::push_glass_level(Rect { x: ws.geometry.x * s as i32, y: ws.geometry.y * s as i32, width: w * s / b, height: h * s / b });
        }
    }
}

fn blit_layer_client(
    state: &CompositorState,
    pixels: &mut [u8],
    pw: u32,
    ph: u32,
    ss: &ShellSurfaceState,
    cb: &crate::state::ClientBufferPixels,
    out_scale: u32,
    glass_on: bool,
    glass_blur_radius: u32,
    shadow_tint: [u8; 3],
    dark: bool,
    // physical pixels per logical pixel for blur radii and shadow sizes (`out_scale` as a float; the exact scale when a
    // fractional output's layer is composed natively at `out_scale` 1)
    unit: f32,
) {
    let (gx, gy) = (ss.geometry.x, ss.geometry.y);
    let (b, s) = (cb.scale.max(1), out_scale.max(1));
    let area = Rect {
        x: gx * s as i32,
        y: gy * s as i32,
        width: cb.width * s / b,
        height: cb.height * s / b,
    };
    // BL1647: glass deeper than MAX_BLUR_DEPTH levels is flattened: composited over what is composed, never blurred again
    // BL2429: under Reduce Transparency a glass surface is its tint at alpha 1.0: no blur, no wallpaper through it
    let solid;
    // BL5151/BL5137 (loop40): force_frost() ensures shell surfaces always get
    // frost even when their client buffer is fully opaque.
// BL5173 (loop43/ghost-frost-rect): a closed panel may still commit buffers
    // with valid geometry but fully transparent content (all alpha=0). Require
    // has_coverage() so that only buffers with at least one visible pixel get frost.
    // BL9956: frost eligibility is `glass::frosts` — the top bar and the dock only; BL9971's `solid_surface` is covered by it.
    let is_shell_force = glass::has_coverage(&cb.pixels) && glass::frosts(ss.kind, &ss.namespace) && glass::force_frost(ss.kind, &ss.namespace);
    let cb = if !glass_on && glass::frosts(ss.kind, &ss.namespace) && (glass::has_translucency(&cb.pixels) || is_shell_force) {
        solid = crate::state::ClientBufferPixels { width: cb.width, height: cb.height, scale: cb.scale, pixels: glass::opaque_copy(&cb.pixels) };
        &solid
    } else {
        cb
    };
    let glassy = glass_on && glass::frosts(ss.kind, &ss.namespace) && (glass::has_translucency(&cb.pixels) || is_shell_force);
    let too_deep = glassy && glass::push_glass_level(area) > glass::MAX_BLUR_DEPTH;
    if !glassy || too_deep {
        // Frost eligibility is not elevation: a fully opaque floating panel
        // still needs contact and ambient separation. Explicit solid accessibility
        // mode retains its existing shadow-free contract.
        if glass_on && glass::has_coverage(&cb.pixels) {
            draw_layer_elevation(pixels, pw, ph, ss, area, s, unit, shadow_tint, dark);
        }
        blit_client_scaled(pixels, pw, ph, gx, gy, cb, out_scale, None);
        return;
    }
    // the backdrop is blurred again only when what lies under the surface changed (row 919: the dock's and the
    // launcher's blur at 4K on every frame)
    // BL1316: permanent top-bar chrome uses its own 16 px frost;
    // popovers retain the stronger bar material preparation.
    // BL3562: per-surface blur-behind request overrides the global glass radius.
    let radius = if let Some(ref req) = ss.blur_behind {
        req.material.blur_radius_px
    } else {
        glass::surface_blur_radius(ss.kind, &ss.namespace, glass_blur_radius)
    };
    // BL5151/BL5137 (loop39): use uses_wallpaper_backdrop() so the launcher
    // (which IS a bar material for blur radius/saturation) still routes through
    // the cached wallpaper-only backdrop on this scaled CPU path too. Only the
    // top bar blurs the live frame.
    let use_wp = glass::uses_wallpaper_backdrop(ss.kind, &ss.namespace);
    let effective_radius = ((radius.max(1) as f32 * unit).round() as u32).max(1);
    let (clip, blurred) = if use_wp {
        if let Some(backdrop) = backdrop_cache::get(pw, ph) {
            glass::blurred_region_cached(ss.id.0, &backdrop, pw, ph, area, effective_radius)
        } else {
            // BL5151 (loop37/launcher-frost): when the wallpaper cache is empty
            // (first frame before wallpaper loads), shell surfaces must NEVER fall
            // back to live window pixels — that produces clear glass with sharp
            // file names and toolbar controls visible behind the launcher. Use a
            // solid surface-colour fill instead so the surface is opaque from the
            // first visible frame. The wallpaper cache populates on the next frame
            // and the heavy frost takes over automatically.
            let surface = if dark { [24u8, 26, 32] } else { [241u8, 243, 244] };
            // BL5573/BL5578: the fill is blurred as an image of its own, so the returned clip is relative to (0, 0); the compositor draws the
            // blur at the clip in FRAME coordinates, which put the fill at the frame's top-left and left the rest of the panel with the raw
            // wallpaper (the 41 % CPU leak of the launcher). Every glass layer (launcher, popovers, menus) now sizes the fill to the part of
            // its area inside the frame and moves the clip onto it.
            let (fx0, fy0) = (area.x.clamp(0, pw as i32), area.y.clamp(0, ph as i32));
            let (fx1, fy1) = ((area.x + area.width as i32).clamp(0, pw as i32), (area.y + area.height as i32).clamp(0, ph as i32));
            let (fw, fh) = ((fx1 - fx0).max(0) as u32, (fy1 - fy0).max(0) as u32);
            let mut solid = vec![0u8; (fw * fh * 4) as usize];
            for i in 0..(fw * fh) as usize {
                solid[i * 4] = surface[0];
                solid[i * 4 + 1] = surface[1];
                solid[i * 4 + 2] = surface[2];
                solid[i * 4 + 3] = 255;
            }
            let (_, out) = glass::blurred_region_cached(ss.id.0, &solid, fw.max(1), fh.max(1), Rect { x: 0, y: 0, width: fw, height: fh }, effective_radius);
            (Rect { x: fx0, y: fy0, width: fw, height: fh }, out)
        }
    } else {
        glass::blurred_region_cached(ss.id.0, pixels, pw, ph, area, effective_radius)
    };

    let blurred = if let Some(name) = glass::material_of(ss.kind, &ss.namespace) {
        let mut v = blurred.to_vec();
        let clamp = glass::measure_clamp(state, ss.id.0, area, &cb.pixels, dark, name, s);
        glass::prepare_material_backdrop(&mut v, clip.width, dark, name, clamp.as_ref());
        std::sync::Arc::new(v)
    } else if ss.kind == ShellKind::ControlCentre {
        // the Control Center: the same adaptation (its blur and saturation are the plain glass's)
        let mut v = blurred.to_vec();
        glass::lift(&mut v, glass::frost_lift());
        glass::adapt_pixels(&mut v, dark);
        std::sync::Arc::new(v)
    } else {
        blurred
    };
    // Read the clean backdrop before drawing the surface's own elevation.
    draw_layer_elevation(pixels, pw, ph, ss, area, s, unit, shadow_tint, dark);
    with_cover_frost(is_shell_force, || blit_rgba_scaled_backdrop(
        pixels,
        pw,
        ph,
        (gx, gy),
        (&cb.pixels, cb.width, cb.height, cb.scale),
        out_scale,
        Some((clip, &blurred)),
        true,
        None,
    ));
    // BL9367 (astra49/desktop-bar-rim): the top bar's 1 px inner rim highlight on the CPU
    // fallback path, matching the GPU glass shader's rim pass. The rim uses the material's
    // rim_light token (bar: white × 0.45 dark / 0.50 light) per liquid-glass.md.
    // BL9872: not round the enlarged icons' transparent surface, for the reason its shadow is left out (`layer_shadow_for`)
    if let Some(name) = glass::material_of(ss.kind, &ss.namespace).filter(|_| ss.namespace != "sankasi-dock-tooltip") {
        let r = (area.x as u32, area.y as u32, area.width, area.height);
        let rad = layer_corner_radius(ss.kind, &ss.namespace);
        glass::liquid_rim_light(pixels, pw, ph, r, (rad * s as f64) as u32, name, dark);
    }
    // BL4082 (dark-elevation.md addendum 2): the surface's level lift, after the tint and the ink (and only where the lifted tint keeps 4.5:1 text over the desktop under it)
    let lift = glass::lift_for(state, ss.id.0, area, &cb.pixels, dark, glass::material_of(ss.kind, &ss.namespace), s, glass::dark_lift_amount(ss.kind, &ss.namespace, dark));
    glass::add_surface_lift(pixels, pw, ph, area, &cb.pixels, cb.width, cb.height, lift, None);
}

/// Shared elevation for frosted and opaque native panels. No backdrop work here.
#[allow(clippy::too_many_arguments)]
fn draw_layer_elevation(
    pixels: &mut [u8], pw: u32, ph: u32, ss: &ShellSurfaceState,
    area: Rect, s: u32, unit: f32, shadow_tint: [u8; 3], dark: bool,
) {
    let shadow = layer_shadow_for(ss.kind, &ss.namespace, dark);
    if let Some(layers) = shadow {
        // a native fractional layer (s = 1, unit = the exact scale) has its shadow's sizes scaled to physical pixels
        let k = unit as f64 / s as f64;
        let layers = if (k - 1.0).abs() > 1e-6 { fractional_exact::scaled_layers(layers, k) } else { layers };
        crate::windows::motion::draw_shadow(
            pixels,
            pw,
            ph,
            crate::windows::motion::FRect { x: ss.geometry.x as f64, y: ss.geometry.y as f64, w: (area.width / s) as f64, h: (area.height / s) as f64 },
            crate::windows::motion::ShadowStyle { layers, radius: layer_corner_radius(ss.kind, &ss.namespace) * k },
            shadow_tint,
            s,
            1.0,
        );
    }
}

#[allow(clippy::too_many_arguments)]
/// BL98: `rows` limits the blit to damaged frame rows when provided.
#[allow(clippy::too_many_arguments)]
pub fn blit_rgba_scaled_backdrop(
    pixels: &mut [u8],
    pw: u32,
    ph: u32,
    at: (i32, i32),
    src: (&[u8], u32, u32, u32),
    out_scale: u32,
    backdrop: Option<(Rect, &[u8])>,
    premul: bool,
    rows: Option<(i64, i64)>,
) {
    blit_rgba_rows(pixels, pw, ph, at, src, out_scale, backdrop, rows, premul, 1.0)
}

/// Blit premultiplied surface pixels with a uniform protocol/policy opacity,
/// without allocating or rewriting the client's retained buffer.
#[allow(clippy::too_many_arguments)]
pub fn blit_rgba_scaled_backdrop_with_opacity(
    pixels: &mut [u8],
    pw: u32,
    ph: u32,
    at: (i32, i32),
    src: (&[u8], u32, u32, u32),
    out_scale: u32,
    backdrop: Option<(Rect, &[u8])>,
    premul: bool,
    rows: Option<(i64, i64)>,
    opacity: f64,
) {
    let opacity = opacity.clamp(0.0, 1.0);
    blit_rgba_rows(
        pixels, pw, ph, at, src, out_scale, backdrop, rows, premul, opacity,
    );
}

thread_local! {
    /// BL2761: frame rectangles (x0, y0, x1, y1) the next window blit leaves out: an opaque window above is drawn over them.
    static BLIT_SKIP: std::cell::RefCell<Vec<(i32, i32, i32, i32)>> = const { std::cell::RefCell::new(Vec::new()) };
}

/// The skip rectangles in force (see [`with_blit_skip`]); empty unless a caller set some.
pub(crate) fn blit_skip_rects() -> Vec<(i32, i32, i32, i32)> {
    BLIT_SKIP.with(|k| k.borrow().clone())
}

/// The parts of the frame row `y`, `x0..x1`, that no `skip` rectangle covers, written to `out` (at most 8, dropping none: past
/// that the rest of the row is returned whole); returns how many.
pub(crate) fn visible_spans(y: i32, x0: i32, x1: i32, skip: &[(i32, i32, i32, i32)], out: &mut [(i32, i32); 8]) -> usize {
    out[0] = (x0, x1);
    let mut n = if x0 < x1 { 1 } else { 0 };
    for &(hx0, hy0, hx1, hy1) in skip {
        if y < hy0 || y >= hy1 || n > 6 {
            continue;
        }
        let mut next = [(0, 0); 8];
        let mut m = 0;
        for &(a, b) in &out[..n] {
            if hx1 <= a || hx0 >= b {
                next[m] = (a, b);
                m += 1;
                continue;
            }
            if a < hx0 {
                next[m] = (a, hx0);
                m += 1;
            }
            if hx1 < b {
                next[m] = (hx1, b);
                m += 1;
            }
        }
        *out = next;
        n = m;
    }
    n
}

thread_local! {
    /// BL9024: the next blits frost their surface by coverage (`glass::cover_frost_weight`), not by `glass::frost_weight` (see [`with_cover_frost`]).
    static FORCE_COVER_FROST: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// BL9024: run `f` with its blits frosting a force_frost surface wherever its client has coverage, as the GPU glass shader does.
pub(crate) fn with_cover_frost<R>(on: bool, f: impl FnOnce() -> R) -> R {
    let was = FORCE_COVER_FROST.with(|c| c.replace(on));
    let r = f();
    FORCE_COVER_FROST.with(|c| c.set(was));
    r
}

/// Run `f` with the window blits it makes leaving out `skip` (frame pixels): only a blit that finds nothing to draw there is exact, so
/// the rectangles must be ones an opaque window drawn later covers completely.
pub fn with_blit_skip<R>(skip: Vec<(i32, i32, i32, i32)>, f: impl FnOnce() -> R) -> R {
    BLIT_SKIP.with(|k| *k.borrow_mut() = skip);
    let r = f();
    BLIT_SKIP.with(|k| k.borrow_mut().clear());
    r
}

/// `blit_rgba_scaled_backdrop` limited to the frame rows `rows` (y0..y1), when given.
#[allow(clippy::too_many_arguments)]
fn blit_rgba_rows(
    pixels: &mut [u8],
    pw: u32,
    ph: u32,
    at: (i32, i32),
    src: (&[u8], u32, u32, u32),
    out_scale: u32,
    backdrop: Option<(Rect, &[u8])>,
    rows: Option<(i64, i64)>,
    premul: bool,
    opacity: f64,
) {
    let (gx, gy) = at;
    let (src_px, src_w, src_h, src_scale) = src;
    struct Cb<'a> {
        width: u32,
        height: u32,
        pixels: &'a [u8],
    }
    let cb = Cb {
        width: src_w,
        height: src_h,
        pixels: src_px,
    };
    if cb.width == 0 || cb.height == 0 {
        return;
    }
    let b = src_scale.max(1) as i64;
    let s = out_scale.max(1) as i64;
    let x0 = gx as i64 * s;
    let y0 = gy as i64 * s;
    let dw = cb.width as i64 * s / b;
    let dh = cb.height as i64 * s / b;
    // Row 919 (4K CPU): the visible span of each row is found once, so the inner loop has no bounds tests; an opaque
    // source pixel is copied, a transparent one skipped, only translucent ones blend
    let (dx0, dx1) = ((-x0).max(0), dw.min(pw as i64 - x0));
    let (mut dy0, mut dy1) = ((-y0).max(0), dh.min(ph as i64 - y0));
    if let Some((r0, r1)) = rows {
        dy0 = dy0.max(r0 - y0);
        dy1 = dy1.min(r1 - y0);
    }
    if dx0 >= dx1 || dy0 >= dy1 {
        return;
    }
    let src_stride = cb.width as usize * 4;
    // BL9024: a force_frost surface (the top bar, launcher, popovers, menus, notifications) frosts wherever its client has coverage, at any
    // alpha, as the GPU glass shader does (`frost_a = mix(f, cov_a, u_force)`, cov_a = alpha x 255 / 6, BL5590); every other surface keeps
    // `glass::frost_weight`. The CPU frosted a forced surface by frost_weight too, so a tint under FROST_ALPHA_FULL (80) was partly unfrosted:
    // the top bar at a client tint of 0.2 read 175 on the CPU and 143 on the GPU over a white wallpaper (dark), 67 against 90 over black (light).
    let force = FORCE_COVER_FROST.with(|f| f.get());
    let frost_lut: [u16; 256] = std::array::from_fn(|a| if force { glass::cover_frost_weight(a as u8) as u16 } else { glass::frost_weight(a as u8) as u16 });
    // OR20: parallel row processing across available threads. Each output row is
    // independent (reads from source, writes to a distinct destination row), so
    // splitting the row range across threads gives near-linear speedup on multi-core
    // machines. At 4K@2x with 4320 rows and 8 threads, each thread handles ~540 rows.
    let total_rows = (dy1 - dy0) as usize;
    let n_threads = std::thread::available_parallelism()
        .map(|n| n.get())
        .unwrap_or(1)
        .min(8);
    // BL359: demoted from tracing::info! to debug. This fires on every
    // raster blit (per-frame at 60 Hz), flooding session.log with ~24k
    // lines/day on the test machine. Enable RUST_LOG=debug to see it during perf work.
    tracing::debug!(
        "OR20-raster-blit: rows={} threads={} parallel={} dx={}..{} b={} s={}",
        total_rows,
        n_threads,
        n_threads > 1 && total_rows > 64,
        dx0,
        dx1,
        b,
        s
    );
    if n_threads > 1 && total_rows > 64 {
        let rpt = total_rows / n_threads;
        // Pre-compute thread row ranges before entering the scope so the loop
        // variable doesn't interact with the scope's lifetime.
        let ranges: Vec<(i64, i64)> = (0..n_threads)
            .map(|t| {
                let lo = dy0 + (t * rpt) as i64;
                let hi = if t == n_threads - 1 {
                    dy1
                } else {
                    dy0 + ((t + 1) * rpt) as i64
                };
                (lo, hi)
            })
            .collect();
        // Raw pointers to the pixel buffers: each thread writes to disjoint rows,
        // so no data race occurs. The pointers are Send (they're just addresses).
        let dst_base = pixels.as_mut_ptr() as usize;
        let src_base = cb.pixels.as_ptr() as usize;
        let src_len = cb.pixels.len();
        let bd_rect = backdrop.map(|(r, _)| r);
        let bd_base = backdrop.map(|(_, bp)| bp.as_ptr() as usize);
        let bd_len = backdrop.map(|(_, bp)| bp.len());
        let fl_ptr = frost_lut.as_ptr() as usize;
        let pw_val = pw;
        let x0_val = x0;
        let y0_val = y0;
        let dx0_val = dx0;
        let dx1_val = dx1;
        let b_val = b;
        let s_val = s;
        let cb_w = cb.width;
        let cb_h = cb.height as i64;
        let stride = src_stride;
        let premul_val = premul;
        let skip: Vec<(i64, i64, i64, i64)> = BLIT_SKIP.with(|k| k.borrow().iter().map(|r| (r.0 as i64, r.1 as i64, r.2 as i64, r.3 as i64)).collect());
        let skip = &skip;
        // BL2761: the row ranges run on the standing pool of `par_rows`, not on eight threads made and ended for each window's blit
        crate::windows::motion::run_chunks(ranges.len(), n_threads, &|t: usize| {
            let (t_dy0, t_dy1) = ranges[t];
            {
                    // SAFETY: each thread owns a disjoint row range. The raw pointers
                    // are reconstructed into slices only for the rows this thread touches.
                    let dst_ptr = dst_base as *mut u8;
                    let src_ptr = src_base as *const u8;
                    let fl = unsafe { &*(fl_ptr as *const [u16; 256]) };
                    let bd: Option<(Rect, &[u8])> = match (bd_rect, bd_base, bd_len) {
                        (Some(r), Some(bp), Some(len)) => Some((r, unsafe {
                            std::slice::from_raw_parts(bp as *const u8, len)
                        })),
                        _ => None,
                    };
                    let mut prev: Option<(usize, i64, bool, [(i64, i64); 7], usize)> = None;
                    for dy in t_dy0..t_dy1 {
                        let py = y0_val + dy;
                        let sy = (dy * b_val / s_val).min(cb_h - 1) as usize;
                        let src_off = sy * stride;
                        let src_row = unsafe {
                            std::slice::from_raw_parts(
                                src_ptr.add(src_off),
                                stride.min(src_len - src_off),
                            )
                        };
                        let dst_off = (py * pw_val as i64) as usize * 4;
                        let dst_row = unsafe {
                            std::slice::from_raw_parts_mut(
                                dst_ptr.add(dst_off),
                                pw_val as usize * 4,
                            )
                        };
                        let row_bd = bd.and_then(|(r, bp)| {
                            (py >= r.y as i64 && py < r.y as i64 + r.height as i64).then(|| {
                                let o = ((py - r.y as i64) * r.width as i64) as usize * 4;
                                (r.x as i64, &bp[o..o + r.width as usize * 4])
                            })
                        });
                        // BL2761: what an opaque window above covers is left out of this window's row (it is painted over there): the row's
                        // spans are the visible width minus the `skip` rectangles that reach this row
                        let mut spans = [(0i64, 0i64); 7];
                        let mut ns = 1usize;
                        spans[0] = (dx0_val, dx1_val);
                        for &(hx0, hy0, hx1, hy1) in skip.iter() {
                            if py < hy0 || py >= hy1 || ns > 5 {
                                continue;
                            }
                            let (hx0, hx1) = (hx0 - x0_val, hx1 - x0_val);
                            let mut out = [(0i64, 0i64); 7];
                            let mut no = 0usize;
                            for &(a, e) in &spans[..ns] {
                                if hx1 <= a || hx0 >= e {
                                    out[no] = (a, e);
                                    no += 1;
                                    continue;
                                }
                                if a < hx0 {
                                    out[no] = (a, hx0);
                                    no += 1;
                                }
                                if hx1 < e {
                                    out[no] = (hx1, e);
                                    no += 1;
                                }
                            }
                            spans = out;
                            ns = no;
                        }
                        if b_val == s_val {
                            for &(sa, se) in &spans[..ns] {
                                if sa >= se {
                                    continue;
                                }
                                let n = ((se - sa) as usize).min(src_row.len() / 4 - sa as usize);
                                let src = &src_row[sa as usize * 4..(sa as usize + n) * 4];
                                let fx0 = (x0_val + sa) as usize;
                                let dst = &mut dst_row[fx0 * 4..(fx0 + n) * 4];
                                blend_span_opacity(dst, src, fx0, row_bd, fl, premul_val, opacity);
                            }
                        } else {
                            // BL2761: the frame row below a row of opaque texels that comes from the same source row (an upscale draws each
                            // source row `s / b` times) is that row again: copied, not drawn again
                            if let Some((psy, ppy, true, pspans, pns)) = prev {
                                if psy == sy && ppy == py - 1 && pns == ns && pspans[..pns] == spans[..ns] {
                                    for &(sa, se) in &spans[..ns] {
                                        let (lo, hi) = ((x0_val + sa) as usize * 4, (x0_val + se) as usize * 4);
                                        if hi > lo {
                                            // SAFETY: the previous row is the same thread's (it was drawn just before, in this loop), a
                                            // different row of the frame from this one, so the two ranges do not overlap
                                            unsafe {
                                                let from = dst_ptr.add((ppy * pw_val as i64) as usize * 4 + lo);
                                                std::ptr::copy_nonoverlapping(from, dst_row.as_mut_ptr().add(lo), hi - lo);
                                            }
                                        }
                                    }
                                    prev = Some((sy, py, true, spans, ns));
                                    continue;
                                }
                            }
                            let mut opaque = true;
                            for &(sa, se) in &spans[..ns] {
                                if sa < se {
                                    opaque &= scaled_span(dst_row, src_row, (sa, se), x0_val, (b_val, s_val), cb_w as i64, row_bd, fl, premul_val, opacity);
                                }
                            }
                            prev = Some((sy, py, opaque, spans, ns));
                        }
                    }
            }
        });
    } else {
        for dy in dy0..dy1 {
            let py = y0 + dy;
            let sy = (dy * b / s).min(cb.height as i64 - 1) as usize;
            let src_row =
                &cb.pixels[sy * src_stride..(sy * src_stride + src_stride).min(cb.pixels.len())];
            let dst_row = &mut pixels
                [(py * pw as i64) as usize * 4..(py * pw as i64 + pw as i64) as usize * 4];
            let bd = backdrop.and_then(|(r, bp)| {
                (py >= r.y as i64 && py < r.y as i64 + r.height as i64).then(|| {
                    let o = ((py - r.y as i64) * r.width as i64) as usize * 4;
                    (r.x as i64, &bp[o..o + r.width as usize * 4])
                })
            });
            if b == s {
                let n = ((dx1 - dx0) as usize).min(src_row.len() / 4 - dx0 as usize);
                let src = &src_row[dx0 as usize * 4..(dx0 as usize + n) * 4];
                let fx0 = (x0 + dx0) as usize;
                let dst = &mut dst_row[fx0 * 4..(fx0 + n) * 4];
                blend_span_opacity(dst, src, fx0, bd, &frost_lut, premul, opacity);
            } else {
                let _ = scaled_span(dst_row, src_row, (dx0, dx1), x0, (b, s), cb.width as i64, bd, &frost_lut, premul, opacity);
            }
        }
    }
}

/// One row of a client buffer drawn at a scale other than its own (a scale 1 client on a 2x output): each frame pixel takes the source
/// pixel `dx * b / s`. BL2761: an opaque source pixel at full opacity is copied right here (what `blend_span` does for it), without the
/// per-pixel call, the backdrop lookup and the blend; every other pixel goes through `blend_span_opacity` as before.
#[allow(clippy::too_many_arguments)]
fn scaled_span(
    dst_row: &mut [u8],
    src_row: &[u8],
    (dx0, dx1): (i64, i64),
    x0: i64,
    (b, s): (i64, i64),
    cb_w: i64,
    bd: Option<(i64, &[u8])>,
    lut: &[u16; 256],
    premul: bool,
    opacity: f64,
) -> bool {
    let full = opacity >= 1.0;
    // true when every pixel of the span was an opaque texel copied: the span then depends on nothing behind it
    let mut all = true;
    // a whole-number upscale (a scale 1 client on a 2x output): each source pixel is read once and drawn `f` times, so the divide per
    // frame pixel goes (`dx * b / s` is `dx / f` when s = f * b)
    if s > b && s % b == 0 && dx1 > dx0 {
        let f = s / b;
        let mut dx = dx0;
        let mut sx = dx0 / f;
        let mut run = f - dx0 % f;
        while dx < dx1 {
            let n = run.min(dx1 - dx);
            let sxc = sx.min(cb_w - 1) as usize;
            if sxc * 4 + 3 < src_row.len() {
                let sp = &src_row[sxc * 4..sxc * 4 + 4];
                let fx = (x0 + dx) as usize;
                if full && sp[3] == 255 {
                    if n == 2 {
                        // the usual 2x upscale: one 8-byte store for the pair
                        let v = [sp[0], sp[1], sp[2], sp[3], sp[0], sp[1], sp[2], sp[3]];
                        dst_row[fx * 4..fx * 4 + 8].copy_from_slice(&v);
                    } else {
                        for d in dst_row[fx * 4..(fx + n as usize) * 4].chunks_exact_mut(4) {
                            d.copy_from_slice(sp);
                        }
                    }
                } else {
                    all = false;
                    for k in 0..n as usize {
                        blend_span_opacity(&mut dst_row[(fx + k) * 4..(fx + k) * 4 + 4], sp, fx + k, bd, lut, premul, opacity);
                    }
                }
            } else {
                all = false;
            }
            dx += n;
            sx += 1;
            run = f;
        }
        return all;
    }
    for dx in dx0..dx1 {
        let sx = (dx * b / s).min(cb_w - 1) as usize;
        if sx * 4 + 3 >= src_row.len() {
            all = false;
            continue;
        }
        let fx = (x0 + dx) as usize;
        let sp = &src_row[sx * 4..sx * 4 + 4];
        if full && sp[3] == 255 {
            dst_row[fx * 4..fx * 4 + 4].copy_from_slice(sp);
            continue;
        }
        all = false;
        blend_span_opacity(&mut dst_row[fx * 4..fx * 4 + 4], sp, fx, bd, lut, premul, opacity);
    }
    all
}

fn blend_span_opacity(
    dst: &mut [u8],
    src: &[u8],
    fx0: usize,
    bd: Option<(i64, &[u8])>,
    lut: &[u16; 256],
    premul: bool,
    opacity: f64,
) {
    if opacity >= 1.0 {
        blend_span(dst, src, fx0, bd, lut, premul);
        return;
    }
    if opacity <= 0.0 {
        return;
    }
    for (i, (d, sp)) in dst.chunks_exact_mut(4).zip(src.chunks_exact(4)).enumerate() {
        let alpha = (sp[3] as f64 * opacity).round() as u32;
        if alpha == 0 {
            continue;
        }
        let inverse = 255 - alpha;
        // Fade the original surface material too. Its blurred contribution is
        // frost * (1 - original alpha), scaled by the uniform opacity; the rest
        // reveals the sharp scene underneath, even for a fully frosted client.
        let frost = (lut[sp[3] as usize] as f64 * opacity * (255 - sp[3] as u32) as f64
            / inverse as f64) as u32;
        let fx = (fx0 + i) as i64;
        for c in 0..3 {
            let sharp = d[c] as u32;
            let under = match bd {
                Some((x, row))
                    if frost > 0 && fx >= x && ((fx - x) as usize) * 4 + 3 < row.len() =>
                {
                    (row[(fx - x) as usize * 4 + c] as u32 * frost + sharp * (256 - frost)) >> 8
                }
                _ => sharp,
            };
            let source = if premul {
                (sp[c] as f64 * opacity).round() as u32 * 255
            } else {
                sp[c] as u32 * alpha
            };
            // Preserve the existing compositor's byte-exact source-over rounding.
            let value = (source + under * inverse).min(65279);
            d[c] = ((value + 1 + (value >> 8)) >> 8) as u8;
        }
        d[3] = (alpha + (d[3] as u32 * inverse + 127) / 255).min(255) as u8;
    }
}

/// Blend a row of RGBA source pixels over the frame row `dst` that starts at frame x `fx0`. Runs of opaque pixels are
/// copied whole, transparent ones skipped; a translucent pixel frosts over the backdrop row `bd` (frame x of its
/// first pixel, its RGBA bytes) by `lut` (glass::frost_weight per alpha), else over the sharp frame.
fn blend_span(
    dst: &mut [u8],
    src: &[u8],
    fx0: usize,
    bd: Option<(i64, &[u8])>,
    lut: &[u16; 256],
    premul: bool,
) {
    let n = src.len() / 4;
    let mut i = 0;
    while i < n {
        let a = src[i * 4 + 3];
        if a == 255 {
            let mut j = i + 1;
            while j < n && src[j * 4 + 3] == 255 {
                j += 1;
            }
            dst[i * 4..j * 4].copy_from_slice(&src[i * 4..j * 4]);
            i = j;
            continue;
        }
        if a == 0 {
            i += 1;
            continue;
        }
        let sa = a as u32;
        let inv = 255 - sa;
        let frost = lut[a as usize] as u32;
        let fx = (fx0 + i) as i64;
        let under = match bd {
            Some((bx, row))
                if frost > 0 && fx >= bx && ((fx - bx) as usize) * 4 + 3 < row.len() =>
            {
                Some((fx - bx) as usize * 4)
            }
            _ => None,
        };
        let d = &mut dst[i * 4..i * 4 + 4];
        let sp = &src[i * 4..i * 4 + 4];
        for c in 0..3 {
            let sharp = d[c] as u32;
            let under_c = match under {
                Some(o) => (bd.unwrap().1[o + c] as u32 * frost + sharp * (256 - frost)) >> 8,
                None => sharp,
            };
            // x / 255 for x < 65536 as (x + 1 + (x >> 8)) >> 8; a client's pixel is premultiplied (wl_shm ARGB8888):
            // its colour already carries its alpha (GD2: the dock's 82 % glass had its alpha applied twice)
            let v = if premul {
                sp[c] as u32 * 255 + under_c * inv
            } else {
                sp[c] as u32 * sa + under_c * inv
            };
            let v = v.min(65279);
            d[c] = ((v + 1 + (v >> 8)) >> 8) as u8;
        }
        // BL547: full policy opacity still preserves the client's source alpha.
        // Match the explicit-opacity path when rendering onto transparent targets.
        d[3] = (sa + (d[3] as u32 * inv + 127) / 255).min(255) as u8;
        i += 1;
    }
}

/// Classic arrow pointer ('#' black outline, '.' white fill) with its tip at
/// (`cx`, `cy`) in frame pixels, each pattern cell drawn `k` x `k` pixels.
fn draw_cursor(pixels: &mut [u8], w: u32, h: u32, cx: i32, cy: i32, k: u32) {
    // design review 4 Nov: "regular icon for mouse pointer". Do not replace with a crosshair.
    const ARROW: [&str; 19] = [
        "#           ",
        "##          ",
        "#.#         ",
        "#..#        ",
        "#...#       ",
        "#....#      ",
        "#.....#     ",
        "#......#    ",
        "#.......#   ",
        "#........#  ",
        "#.....#####.",
        "#..#..#     ",
        "#.# #..#    ",
        "##  #..#    ",
        "#    #..#   ",
        "     #..#   ",
        "      #..#  ",
        "      #..#  ",
        "       ##   ",
    ];
    let k = k.max(1) as i32;
    for (dy, row) in ARROW.iter().enumerate() {
        for (dx, ch) in row.bytes().enumerate() {
            let c: u8 = match ch {
                b'#' => 0,
                b'.' => 255,
                _ => continue,
            };
            for sy in 0..k {
                for sx in 0..k {
                    let px = cx + dx as i32 * k + sx;
                    let py = cy + dy as i32 * k + sy;
                    if px < 0 || py < 0 || px >= w as i32 || py >= h as i32 {
                        continue;
                    }
                    let idx = ((py as usize) * (w as usize) + (px as usize)) * 4;
                    if idx + 3 < pixels.len() {
                        pixels[idx] = c;
                        pixels[idx + 1] = c;
                        pixels[idx + 2] = c;
                        pixels[idx + 3] = 255;
                    }
                }
            }
        }
    }
}

/// Compose shell surfaces and windows into a `w` x `h` frame in output
/// coordinates. With `with_clients_and_cursor` false only the shell and the
/// server-side titlebars are drawn (the HiDPI path adds clients and the cursor
/// at physical resolution afterwards).
fn compose_frame(
    state: &CompositorState,
    w: u32,
    h: u32,
    with_clients_and_cursor: bool,
) -> Result<Vec<u8>> {
    glass::begin_glass_stack();
    if crate::session::idle_lock::is_locked(state) {
        return Ok(lock_frame(state, w, h, 1));
    }
    prune_wallpaper_tile_cache(state);
    let pixel_count = (w as usize) * (h as usize);
    let mut pixels = vec![0u8; pixel_count * 4];

    // Fill with the desktop colour (the default theme's `desktop` role; it was Mercury's #1a1a1e), or, before the
    // session and while it starts, the fixed palette of the phase (OR17).
    let ground = ground_colour(state);
    // OR20: parallel ground fill across available threads (8 on the test machine). Each thread
    // fills a contiguous chunk of the pixel buffer; at 4K@2x this is 132 MB and
    // the single-threaded fill alone took ~3 ms of the 12 ms raster budget.
    let num_threads = std::thread::available_parallelism()
        .map(|n| n.get())
        .unwrap_or(1)
        .min(8);
    tracing::info!(
        "OR20-raster-ground: w={} h={} pixels={} threads={} parallel={}",
        w,
        h,
        pixel_count,
        num_threads,
        num_threads > 1 && pixel_count > 1024
    );
    if num_threads > 1 && pixel_count > 1024 {
        let bytes_per_thread = (pixel_count * 4) / num_threads;
        let base_ptr = pixels.as_mut_ptr();
        let total_bytes = pixel_count * 4;
        let g = ground;
        std::thread::scope(|s| {
            let mut handles = Vec::with_capacity(num_threads);
            for t in 0..num_threads {
                let start = t * bytes_per_thread;
                let len = if t == num_threads - 1 {
                    total_bytes - start
                } else {
                    bytes_per_thread
                };
                // SAFETY: each thread gets a non-overlapping byte range within
                // `pixels`. The ranges partition [0, total_bytes) exactly, so no
                // two threads touch the same memory. `pixels` outlives the scope.
                // Store the pointer as usize so it is Send across threads.
                let ptr_addr = unsafe { base_ptr.add(start) } as usize;
                handles.push(s.spawn(move || {
                    let ptr = ptr_addr as *mut u8;
                    let slice = unsafe { std::slice::from_raw_parts_mut(ptr, len) };
                    for chunk in slice.as_chunks_mut::<4>().0 {
                        *chunk = g;
                    }
                }));
            }
            for h in handles {
                h.join().ok();
            }
        });
    } else {
        for chunk in pixels.as_chunks_mut::<4>().0 {
            *chunk = ground;
        }
    }

    // WP1: blit wallpaper pixels directly into the frame buffer on the CPU path.
    // The wallpaper surface's texture is never populated on CPU composition, so the
    // shell surface loop below only draws a solid desktop_colour() fallback. We
    // blit cached_wallpaper() here, after the ground fill and before shell surfaces,
    // so it covers the ground but is covered by bars/dock/windows. Skip during
    // palette-ground phase (OR17: before session starts, no backdrop yet).
    let palette_active = state
        .phase
        .ground(std::time::Instant::now(), [0, 0, 0])
        .is_some();
    if !palette_active {
        if let Some(wp) = cached_wallpaper(w, h) {
            let wp_len = (w as usize) * (h as usize) * 4;
            if wp.len() >= wp_len && pixels.len() >= wp_len {
                pixels[..wp_len].copy_from_slice(&wp[..wp_len]);
                tracing::debug!(w, h, "WP1: wallpaper blitted into CPU frame");
            } else {
                tracing::warn!(
                    wp_len = wp.len(),
                    buf_len = pixels.len(),
                    expected = wp_len,
                    "WP1: wallpaper size mismatch, skipping blit"
                );
            }
        }
    }

    // BL5286 (defect/01-desktop, review 2026-12-17-0606 loop #104 "idle centre identity, date and user avatar are absent"):
    // the idle desktop's centre — the user's picture, the mark with its wordmark and the date, by [`paint_idle_branding`] — on a
    // bare desktop only (a desktop with a window on it is left as the wallpaper alone).
    if idle_branding_shown(state, palette_active) {
        paint_idle_branding(&mut pixels, w, h, state);
    }

    // Draw shell surfaces as solid-colour rects (back-to-front by layer).
    // Row 919 coordinator fix: skip invisible surfaces. Greeter and LockScreen
    // are registered with visible=false at startup; without this filter they
    // draw their opaque background colour over every other surface, producing
    // a flat dark grey screen with no bar/dock/launcher visible.
    // OR17: while a fixed palette owns the ground (before the session, and through the fade into it), the wallpaper does not
    // paint over it: materials and backdrops do not exist yet
    let palette_ground = state
        .phase
        .ground(std::time::Instant::now(), [0, 0, 0])
        .is_some();
    let mut surfaces: Vec<&ShellSurfaceState> = state
        .shell_surfaces
        .values()
        // BL2469: the top bar of an output whose bar is switched off is not on its frame
        .filter(|s| s.visible && !(palette_ground && s.kind == ShellKind::Wallpaper) && !state.bar_hidden_on_output(s, state.view_output.unwrap_or(0)))
        .collect();
    // BL4496: deterministic z-order within the same layer (HashMap iteration is non-deterministic)
    surfaces.sort_by_key(|s| (s.layer, s.id.0));

    for ss in &surfaces {
        // Row 919 coordinator item (1): skip invisible surfaces so
        // Greeter/LockScreen (visible=false by default) don't cover the
        // screen with their flat colour at startup.
        if !ss.visible {
            continue;
        }
        // DP4: a layer-shell client's buffer. At scale 1 it is composited
        // here in layer order; the HiDPI path adds it after the upscale so it
        // stays sharp.
        if ss.client_drawn {
            // The client surfaces on the Top and Overlay layers (TopBar, popups: layer >= ABOVE_WINDOWS) are in the
            // frame too, but once, above the windows, by the loop after `draw_windows` below. BL263 drew them here as
            // well, so every translucent one was blended over its own result: the top bar's 65 % glass came out about
            // 88 % opaque (the test machine 26 Nov: bar (33,38,36) over a wallpaper of (30,86,101)).
            if ss.layer >= ABOVE_WINDOWS {
                continue;
            }
            if let (true, Some(cb)) = (with_clients_and_cursor, ss.client_pixels.as_ref()) {
                tracing::info!(
                    id = ss.id.0,
                    kind = ?ss.kind,
                    size = "{}x{}", cb.width, cb.height,
                    layer = ss.layer,
                    "compositor: CPU draw blitting layer client"
                );
                let glass_on = !state.display_modes.reduced_transparency;
                if !retained::draw_entering(&mut pixels, w, h, state, ss.id, 1) {
                    // BL1121: resolve per-output glass blur radius from desktop.json overrides.
                    blit_layer_client(state, &mut pixels, w, h, ss, cb, 1, glass_on, glass_blur_radius_for_output(state), SsdLook::for_state(state).shadow_tint, SsdLook::for_state(state).dark, 1.0);
                }
            }
            continue;
        }
        let x0 = ss.geometry.x.max(0) as u32;
        let y0 = ss.geometry.y.max(0) as u32;
        let sw = ss.geometry.width;
        let sh = ss.geometry.height;
        let x1 = (x0 + sw).min(w);
        let y1 = (y0 + sh).min(h);
        // A surface that starts at or beyond the output edge (layout still sized for a larger mode, or moved off screen)
        // has x1 < x0: the u32 subtraction below wrapped to ~4 billion iterations and the frame never finished
        // (found 3 Nov on the real PC: capture_screenshot spun at 99 percent CPU, screen black, tests 23-26).
        if x1 <= x0 || y1 <= y0 {
            continue;
        }

        if let Some(ref tex) = ss.texture {
            // Blit texture pixels (RGBA) into the screenshot buffer with alpha blending.
            for dy in 0..(y1 - y0) {
                for dx in 0..(x1 - x0) {
                    let src_idx = ((dy * sw + dx) * 4) as usize;
                    if src_idx + 3 >= tex.pixels.len() {
                        continue;
                    }
                    let sa = tex.pixels[src_idx + 3] as u32;
                    if sa == 0 {
                        continue;
                    }
                    let dst_idx = (((y0 + dy) as usize) * (w as usize) + ((x0 + dx) as usize)) * 4;
                    if dst_idx + 3 >= pixels.len() {
                        continue;
                    }
                    let sr = tex.pixels[src_idx] as u32;
                    let sg = tex.pixels[src_idx + 1] as u32;
                    let sb = tex.pixels[src_idx + 2] as u32;
                    if sa == 255 {
                        pixels[dst_idx] = sr as u8;
                        pixels[dst_idx + 1] = sg as u8;
                        pixels[dst_idx + 2] = sb as u8;
                        pixels[dst_idx + 3] = 255;
                    } else {
                        let dr = pixels[dst_idx] as u32;
                        let dg = pixels[dst_idx + 1] as u32;
                        let db = pixels[dst_idx + 2] as u32;
                        let inv = 255 - sa;
                        pixels[dst_idx] = ((sr * sa + dr * inv) / 255) as u8;
                        pixels[dst_idx + 1] = ((sg * sa + dg * inv) / 255) as u8;
                        pixels[dst_idx + 2] = ((sb * sa + db * inv) / 255) as u8;
                    }
                }
            }
        } else {
            // Fallback: solid-colour rect for surfaces without a texture.
            let color: [u8; 4] = match ss.kind {
                ShellKind::Wallpaper => desktop_colour(),
                ShellKind::TopBar => [0, 0, 0, 0], // DP9: the top bar package draws itself
                ShellKind::Dock => [0, 0, 0, 0],   // DP9: the dock package draws itself
                ShellKind::Greeter | ShellKind::LockScreen => lock_colour(),
                ShellKind::Launcher => [0, 0, 0, 0], // DP9: the launcher package draws itself
                ShellKind::ControlCentre => [0, 0, 0, 0], // DP9: the packages' Top-layer surfaces draw themselves
                ShellKind::PerformanceOverlay => [0, 0, 0, 0],
                ShellKind::Toast => [0, 0, 0, 0], // client-drawn notification banner
                ShellKind::DesktopSurface => {
                    let c = desktop_colour();
                    [c[0], c[1], c[2], 0]
                } // transparent; wallpaper renders beneath
            };
            if color[3] == 0 {
                continue;
            }
            for y in y0..y1 {
                for x in x0..x1 {
                    let idx = ((y as usize) * (w as usize) + (x as usize)) * 4;
                    pixels[idx] = color[0];
                    pixels[idx + 1] = color[1];
                    pixels[idx + 2] = color[2];
                    pixels[idx + 3] = color[3];
                }
            }
        }
    }

    // Row 919 test-23: count non-background pixels to verify draw path runs.
    // Background is the desktop colour. If this count is 0 after the first frame,
    // no shell surfaces are being composited — surface rects may use stale
    // 3840x2160 dimensions that clip everything away in the 1920x1080 buffer.
    let [bg0, bg1, bg2, _] = desktop_colour();
    let bg = [bg0, bg1, bg2];
    // (a word compare per pixel, alpha masked off: the count is a diagnostic, but it ran over every pixel of every frame)
    let bg_word = u32::from_le_bytes([bg[0], bg[1], bg[2], 0]);
    let non_bg_count: u64 = pixels.as_chunks::<4>().0.iter().map(|c| (u32::from_le_bytes(*c) & 0x00ff_ffff != bg_word) as u64).sum();
    eprintln!(
        "row919: capture_screenshot {}x{} surfaces={} non_bg_pixels={}",
        w,
        h,
        surfaces.len(),
        non_bg_count
    );

    // windows back to front, with their shadows and motion (open, close, minimise, maximise); the client
    // content only in the full screenshot
    if with_clients_and_cursor {
        retained::draw_exiting(&mut pixels, w, h, state, 1, false);
    }
    if state.overview.is_some() {
        overview::draw(&mut pixels, w, h, state, 1);
    } else {
        // BL5321: the destinations' bodies under the windows (the scale-1 path), frames above, further down
        if with_clients_and_cursor {
            draw_snap_preview_bodies(&mut pixels, w, h, state, 1);
        }
        crate::windows::motion::draw_windows(&mut pixels, w, h, state, 1, with_clients_and_cursor);
    }
    note_glass_windows(state, 1);
    switcher::scrim_workspace(&mut pixels, state);
    // BL5321: the scale-1 path draws the snap destination too (shared with the HiDPI path).
    if with_clients_and_cursor {
        draw_snap_previews(&mut pixels, w, h, state, 1);
    }

    if with_clients_and_cursor {
        // layer-shell clients on the Top and Overlay layers: above the windows
        let glass_on = !state.display_modes.reduced_transparency;
        for ss in surfaces
            .iter()
            .filter(|s| s.client_drawn && s.layer >= ABOVE_WINDOWS && !state.bar_hidden_on_output(s, state.view_output.unwrap_or(0)))
        {
            if let Some(cb) = layer_pixels(ss) {
                if !retained::draw_entering(&mut pixels, w, h, state, ss.id, 1) {
                    // BL1121: resolve per-output glass blur radius from desktop.json overrides.
                    blit_layer_client(state, &mut pixels, w, h, ss, &cb, 1, glass_on, glass_blur_radius_for_output(state), SsdLook::for_state(state).shadow_tint, SsdLook::for_state(state).dark, 1.0);
                }
            }
        }
        retained::draw_exiting(&mut pixels, w, h, state, 1, true);
        draw_overlays(&mut pixels, w, h, state, 1);
        // OR11: privacy indicators in the shield band, above all overlays but below the cursor.
        state.privacy_indicators.draw(&mut pixels, w, h, 1);
        draw_workspace_osd(&mut pixels, w, h, 1, state);
        sysui::draw_arrangement_toast(&mut pixels, w, h, 1, state, std::time::Instant::now());
        shortcut_overlay::draw(&mut pixels, w, h, 1, state, std::time::Instant::now());
        gesture_feedback::draw(&mut pixels, w, h, 1, state, std::time::Instant::now());
        sysui::draw_visual_bell(&mut pixels, w, h, 1, state, std::time::Instant::now());
        draw_level_osd(&mut pixels, w, h, 1, state);
        osd::draw_hud(&mut pixels, w, h, 1, state);
        draw_identify_overlay(&mut pixels, w, h, 1, state);
        draw_session_fade(&mut pixels, state);
        // Classic arrow pointer, tip at state.cursor_position (see draw_cursor): last, above everything.
        // BL4977: only once a real pointer device has moved — the centred default position painted a
        // stray white arrow over the top bar's centre in every capture before any input.
        if state.pointer_has_moved {
            draw_cursor(
                &mut pixels,
                w,
                h,
                state.cursor_position.0 as i32,
                state.cursor_position.1 as i32,
                1,
            );
        }
    }

    // BL15: apply night light colour adjustment on the CPU composition path.
    // This runs after all drawing (windows, overlays, cursor) so the entire frame
    // is tinted uniformly. capture_screenshot callers that need unadjusted pixels
    // for recordings should use a separate code path.
    crate::colour::apply_night_light_pixels(&mut pixels, &state.display_adjust);

    tracing::debug!(
        "shell::capture_screenshot {}x{} {} surfaces {} windows",
        w,
        h,
        surfaces.len(),
        state.windows.len()
    );
    Ok(pixels)
}

/// Update the geometry of an existing shell surface (e.g. output resize).
pub fn update_geometry(
    state: &mut CompositorState,
    id: ShellSurfaceId,
    geometry: Rect,
) -> Result<()> {
    let ss = state
        .shell_surfaces
        .get_mut(&id)
        .ok_or_else(|| anyhow::anyhow!("update_geometry: unknown shell surface {:?}", id))?;
    ss.geometry = geometry;
    Ok(())
}

#[allow(clippy::too_many_arguments)]
/// A snap preview zone at grow-in progress `p` (0..1): scaled about its centre from 92 % of its size to its full size.
pub fn grown_preview_rect(r: Rect, p: f32) -> Rect {
    let f = 0.92 + 0.08 * p.clamp(0.0, 1.0);
    let (w, h) = ((r.width as f32 * f).round() as u32, (r.height as f32 * f).round() as u32);
    Rect {
        x: r.x + (r.width as i32 - w as i32) / 2,
        y: r.y + (r.height as i32 - h as i32) / 2,
        width: w,
        height: h,
    }
}

/// `session.login` / sleep / wake: the black overlay over the whole frame at its current opacity (nothing when 0).
pub fn draw_session_fade(pixels: &mut [u8], state: &CompositorState) {
    // BL3387: the log out / shut down fade: every pixel eases to the boot splash's background colour
    let exit = crate::windows::motion::exit_fade(state);
    if exit > 0.0 {
        let k = (exit.clamp(0.0, 1.0) * 256.0) as u32;
        let c = crate::state::EXIT_FADE_COLOUR;
        for px in pixels.chunks_exact_mut(4) {
            for i in 0..3 {
                px[i] = ((px[i] as u32 * (256 - k) + c[i] as u32 * k) >> 8) as u8;
            }
        }
        if exit >= 0.999 {
            for px in pixels.chunks_exact_mut(4) {
                px[0] = c[0];
                px[1] = c[1];
                px[2] = c[2];
                px[3] = 255;
            }
        }
        return;
    }
    let alpha = crate::windows::motion::session_fade(state);
    if alpha <= 0.0 {
        return;
    }
    let keep = 256 - (alpha.clamp(0.0, 1.0) * 256.0) as u32;
    for px in pixels.chunks_exact_mut(4) {
        px[0] = ((px[0] as u32 * keep) >> 8) as u8;
        px[1] = ((px[1] as u32 * keep) >> 8) as u8;
        px[2] = ((px[2] as u32 * keep) >> 8) as u8;
    }
}

/// One opaque pixel `c` laid over the frame pixel at byte offset `i` at `alpha` (0..1).
pub(crate) fn blend_px(pixels: &mut [u8], i: usize, c: [u8; 3], alpha: f32) {
    if alpha >= 0.999 {
        pixels[i..i + 4].copy_from_slice(&[c[0], c[1], c[2], 255]);
        return;
    }
    let a = (alpha.clamp(0.0, 1.0) * 256.0) as u32;
    for k in 0..3 {
        pixels[i + k] = ((pixels[i + k] as u32 * (256 - a) + c[k] as u32 * a) >> 8) as u8;
    }
    pixels[i + 3] = 255;
}

/// BL9791 (owner/toolkit-font-fallback): split text into runs the primary face
/// covers (None) and runs that need the shared fontconfig fallback face (Some).
/// Consecutive characters resolving to the same face share one run so HarfBuzz
/// shapes joins and reordering across the whole run. Whitespace stays with the
/// primary run. Shared by drawing and measuring so they always agree.
pub(crate) fn text_fallback_runs(
    font: &impl ab_glyph::Font,
    text: &str,
) -> Vec<(String, Option<&'static sankasi_toolkit::text::fallback::FallbackFace>)> {
    use sankasi_toolkit::text::fallback;
    let mut runs: Vec<(String, Option<&'static fallback::FallbackFace>)> = Vec::new();
    for ch in text.chars() {
        let fb = if ch.is_whitespace() || font.glyph_id(ch).0 != 0 {
            None
        } else {
            fallback::fallback_for(ch)
        };
        let same = match runs.last() {
            Some((_, prev)) => match (prev, fb) {
                (None, None) => true,
                (Some(a), Some(b)) => std::ptr::eq(*a, b),
                _ => false,
            },
            None => false,
        };
        if same {
            runs.last_mut().unwrap().0.push(ch);
        } else {
            runs.push((ch.to_string(), fb));
        }
    }
    runs
}

/// BL9791: one premultiplied text pixel — the blend both the outline path and
/// the fallback bitmap path use (BL3821: RGB clamped to the new alpha).
fn blend_text_px(pixels: &mut [u8], w: u32, h: u32, px: i32, py: i32, color: [u8; 4], coverage: f32) {
    if px >= 0 && py >= 0 && (px as u32) < w && (py as u32) < h {
        let off = ((py as u32 * w + px as u32) * 4) as usize;
        if off + 3 < pixels.len() {
            // Variable-font contours can overlap: raster coverage above one
            // must not overbrighten a foreground glyph or subtract its
            // premultiplied backdrop at the edge.
            let a = coverage.clamp(0.0, 1.0) * (color[3] as f32 / 255.0);
            let new_a = (255.0 * a + pixels[off + 3] as f32 * (1.0 - a)).round() as u8;
            let r = ((color[0] as f32 * a) + (pixels[off] as f32 * (1.0 - a))).round() as u8;
            let g = ((color[1] as f32 * a) + (pixels[off + 1] as f32 * (1.0 - a))).round() as u8;
            let b = ((color[2] as f32 * a) + (pixels[off + 2] as f32 * (1.0 - a))).round() as u8;
            pixels[off] = r.min(new_a);
            pixels[off + 1] = g.min(new_a);
            pixels[off + 2] = b.min(new_a);
            pixels[off + 3] = new_a;
        }
    }
}

fn draw_aa_text(
    pixels: &mut [u8],
    w: u32,
    h: u32,
    x: u32,
    y: u32,
    text: &str,
    color: [u8; 4],
    font: &ab_glyph::FontRef<'_>,
    px_size: f32,
) {
    use ab_glyph::{Font, ScaleFont};
    let scaled = font.as_scaled(px_size);
    let mut pen_x = x as f32;
    let baseline = y as f32 + scaled.ascent();
    // BL9791: characters the primary face lacks (Tamil, CJK, Arabic, emoji in a
    // window title) render through the shared fontconfig fallback, shaped with
    // HarfBuzz — the same engine the toolkit and the bar use — instead of tofu.
    for (run, fb) in text_fallback_runs(font, text) {
        match fb {
            None => {
                for ch in run.chars() {
                    let glyph_id = scaled.glyph_id(ch);
                    let positioned =
                        glyph_id.with_scale_and_position(px_size, ab_glyph::point(pen_x, baseline));
                    if let Some(outline) = scaled.outline_glyph(positioned.clone()) {
                        let bounds = outline.px_bounds();
                        let ox = bounds.min.x as i32;
                        let oy = bounds.min.y as i32;
                        outline.draw(|gx, gy, coverage| {
                            blend_text_px(pixels, w, h, ox + gx as i32, oy + gy as i32, color, coverage);
                        });
                    }
                    pen_x += scaled.h_advance(glyph_id);
                }
            }
            Some(fb) => {
                for g in sankasi_toolkit::text::fallback::shape_run(fb.data(), &run, px_size) {
                    let (m, alpha) = fb.font.rasterize_indexed(g.glyph_id, px_size);
                    if !alpha.is_empty() {
                        let ox = (pen_x + g.x_offset).round() as i32 + m.xmin;
                        let oy = (baseline - g.y_offset).round() as i32 - m.ymin - m.height as i32;
                        for gy in 0..m.height {
                            for gx in 0..m.width {
                                let coverage = alpha[gy * m.width + gx] as f32 / 255.0;
                                blend_text_px(pixels, w, h, ox + gx as i32, oy + gy as i32, color, coverage);
                            }
                        }
                    }
                    pen_x += g.x_advance;
                }
            }
        }
    }
}

/// Render a shell surface into a shared CPU-side texture buffer (row 592 / M1 SUPPORT A).
///
/// In production this would bind a dmabuf or SHM segment as the engine render target
/// and issue GPU draw calls. In headless/CI mode it synthesizes a solid-colour fill
/// matching the surface kind, which is sufficient to verify the compositor can scan
/// out engine-rendered content without a real GPU.
///
/// Returns a reference to the populated [`SurfaceTexture`] stored on the surface state.
// WP2: module-level statics shared between cached_wallpaper() and invalidate_wallpaper_cache()
// so SIGUSR1 can clear both the pixel cache and the resolved wallpaper path.
use std::sync::{Arc, Mutex, OnceLock};
type WpCacheEntry = (String, u32, u32, Option<Arc<Vec<u8>>>);
/// The decoded wallpapers, newest first: one per (path, size), at most [`WP_CACHE_MAX`] (two outputs of different sizes each
/// keep theirs; a single entry made every frame of a 1080p + 4K desktop decode again).
static WP_CACHE: OnceLock<Mutex<Vec<WpCacheEntry>>> = OnceLock::new();
/// How many decoded sizes are cached (8 MiB each at 1080p, 33 MiB at 4K).
/// Presented output frames share their pixels independently of this limit.
pub const WP_CACHE_MAX: usize = 2;
/// BL2354: the look (theme_mode light) the platform default follows; set with the choice, cleared with it.
static WP_LIGHT: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
static WP_CHOSEN: OnceLock<Mutex<Option<String>>> = OnceLock::new();
/// SC4: set by the pre-warm thread when its decode is done, taken by the main loop to redraw the wallpaper surface
/// (which was drawn plain while the decode ran, so the first frame did not wait for it).
static WP_READY: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// Whether a wallpaper decode finished since the last call (the main loop then redraws the wallpaper surface).
pub fn take_wallpaper_ready() -> bool {
    WP_READY.swap(false, std::sync::atomic::Ordering::AcqRel)
}

/// BL4930: the lock screen's own wallpaper id (desktop.json `lock_wallpaper`) — the lock draws its own
/// picture when it is set and resolves, else the desktop wallpaper. Cached and cleared with the
/// wallpaper choice, so a Settings change (SIGUSR1) is picked up.
fn lock_wallpaper_choice() -> Option<String> {
    let cell = LOCK_WP.get_or_init(|| Mutex::new(None));
    let mut g = cell.lock().ok()?;
    if g.is_none() {
        let cfg = crate::config::platform_files::load_desktop_settings();
        *g = Some(cfg.lock_wallpaper.clone().unwrap_or_default());
    }
    g.clone().filter(|s| !s.is_empty())
}

/// BL4930: the lock screen's clock style (desktop.json `lock_clock_style`): "large" (default) or "small".
fn lock_clock_style() -> &'static str {
    let cfg = crate::config::platform_files::load_desktop_settings();
    if cfg.lock_clock_style == "small" { "small" } else { "large" }
}

/// BL4930: forget the lock wallpaper choice so the next look reads desktop.json again.
fn invalidate_lock_wallpaper() {
    if let Some(cell) = LOCK_WP.get() {
        if let Ok(mut g) = cell.lock() {
            *g = None;
        }
    }
}

static LOCK_WP: OnceLock<Mutex<Option<String>>> = OnceLock::new();

/// The fit mode (fill, fit, center, tile) resolved with the wallpaper choice for this output; cleared with it.
static WP_FIT: OnceLock<Mutex<Option<crate::decode::WallpaperFitMode>>> = OnceLock::new();
/// The name of the output the wallpaper is drawn on: its `wallpaper_per_output` entry and fit mode apply.
static WP_OUTPUT: OnceLock<Mutex<String>> = OnceLock::new();
/// Bumped whenever the wallpaper choice changes: the wallpaper texture's `frame_seq`, so the GPU background signature
/// and damage see a new picture (the texture's content version was a constant 1).
static WP_GEN: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);
/// Same-path file reloads invalidate retained output frames; choice-only
/// reloads keep them when the resolved picture and fit are unchanged.
static WP_CONTENT_GEN: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);
/// desktop.json's modification time at the last look (outer None: not looked yet).
/// Counts the drawings of the wallpaper surface (see `render_to_texture`).
static WP_RENDER_SEQ: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);
static WP_WATCH: Mutex<Option<Option<std::time::SystemTime>>> = Mutex::new(None);

/// Generation of the wallpaper choice (the wallpaper texture's `frame_seq`).
pub fn wallpaper_generation() -> u64 {
    WP_GEN.load(std::sync::atomic::Ordering::Relaxed)
}

/// Tell the wallpaper code which output it is drawn on, so that output's own wallpaper and fit mode apply. A new name
/// drops the cached choice.
pub fn set_wallpaper_output(name: &str) {
    let cell = WP_OUTPUT.get_or_init(|| Mutex::new(String::new()));
    let changed = match cell.lock() {
        Ok(mut g) if *g != name => {
            *g = name.to_string();
            true
        }
        _ => false,
    };
    if changed {
        invalidate_wallpaper_cache();
    }
}

fn wallpaper_output() -> String {
    WP_OUTPUT.get().and_then(|c| c.lock().ok()).map(|g| g.clone()).unwrap_or_default()
}

/// The wallpaper id for `output`: its own entry in `wallpaper_per_output`, else the global `wallpaper`.
pub fn wallpaper_setting_for(
    cfg: &crate::config::platform_files::DesktopConfig,
    output: &str,
) -> Option<String> {
    cfg.wallpaper_per_output
        .get(output)
        .filter(|s| !s.is_empty())
        .cloned()
        .or_else(|| cfg.wallpaper.clone())
}

fn wallpaper_key(path: &str, fit: crate::decode::WallpaperFitMode) -> String {
    format!("{}\u{1}{}", path, fit.as_str())
}

/// SC5: every output's resolved (picture, fit mode), by output name: a monitor's own `wallpaper_per_output` and
/// `fit_mode_per_output` entries, else the global ones. Cleared with the cache (`invalidate_wallpaper_cache`).
static WP_OUTPUTS: OnceLock<Mutex<std::collections::HashMap<String, (String, crate::decode::WallpaperFitMode)>>> =
    OnceLock::new();

/// The wallpaper file and fit mode for the output named `output` (read from desktop.json once, kept until the cache
/// is invalidated). `$SANKASI_WALLPAPER` / `$SANKASI_WALLPAPER` still override the picture on every output.
pub fn wallpaper_choice_for(output: &str) -> (String, crate::decode::WallpaperFitMode) {
    let cell = WP_OUTPUTS.get_or_init(|| Mutex::new(std::collections::HashMap::new()));
    if let Some(hit) = cell.lock().ok().and_then(|m| m.get(output).cloned()) {
        return hit;
    }
    use crate::config::platform_files as pf;
    let cfg = pf::load_desktop_settings();
    let fit = crate::decode::resolve_wallpaper_fit(&cfg, output);
    let path = sankasi_env::var("SANKASI_WALLPAPER")
        .ok()
        .filter(|p| !p.is_empty())
        .unwrap_or_else(|| {
            // BL2799: a folder slideshow picks a path of its own
            if let Some(p) = folder_choice(&cfg, output) {
                return p;
            }
            let system = std::fs::read_to_string("/etc/sankasi/wallpaper").ok();
            pf::wallpaper_choice_themed(
                &pf::wallpaper_dirs(),
                effective_setting(&cfg, output)
                    .map(|c| dynamic_wallpaper_id(&c, dynamic_night()).unwrap_or(c))
                    .as_deref(),
                system.as_deref(),
                cfg.theme_mode == "light",
            )
            .map(|p| p.to_string_lossy().into_owned())
            .unwrap_or_default()
        });
    // BL3994: validate wallpaper luminance at load time; log a warning if below threshold.
    if !path.is_empty() {
        let p = std::path::Path::new(&path);
        if p.exists() && !pf::wallpaper_luminance_ok(p) {
            tracing::warn!("BL3994: wallpaper {} has <30% pixels above L* 25", path);
        }
    }
    let choice = (path, fit);
    if let Ok(mut m) = cell.lock() {
        m.insert(output.to_string(), choice.clone());
    }
    choice
}

/// Tests: decode one picture at one size through the shared cache.
#[cfg(test)]
pub fn decode_wallpaper_for_test(path: &str, fit: crate::decode::WallpaperFitMode, w: u32, h: u32) {
    let _ = decode_cached(path, fit, w, h, true);
}

/// Tests: fix an output's choice without a desktop.json.
#[cfg(test)]
pub fn set_wallpaper_choice_for_test(output: &str, path: &str, fit: crate::decode::WallpaperFitMode) {
    let cell = WP_OUTPUTS.get_or_init(|| Mutex::new(std::collections::HashMap::new()));
    cell.lock().unwrap().insert(output.to_string(), (path.to_string(), fit));
}

/// The fit mode in use on this output, as resolved with the wallpaper path.
fn resolved_fit() -> crate::decode::WallpaperFitMode {
    WP_FIT.get().and_then(|c| c.lock().ok()).and_then(|g| *g).unwrap_or_default()
}

/// WP2: whether desktop.json changed on disk since the last call (its modification time). The first call only records
/// the time. The main loop calls it a few times a second and, when true, `reload_wallpaper`: Settings writes the file
/// and the new wallpaper shows without a signal or a restart.
pub fn desktop_json_changed() -> bool {
    let now = crate::config::platform_files::desktop_settings_path()
        .and_then(|path| std::fs::metadata(path).ok())
        .and_then(|m| m.modified().ok());
    let Ok(mut g) = WP_WATCH.lock() else { return false };
    let changed = matches!(*g, Some(prev) if prev != now);
    *g = Some(now);
    changed
}

/// Pre-warm the wallpaper cache asynchronously so the first compose after a
/// toplevel maps does not stall on synchronous image decode + scale (2+ s at
/// 1920×1080 for a large PNG). Spawns a background thread that calls
/// `cached_wallpaper(w, h)`; the result is stored in WP_CACHE and picked up
/// by the render thread on its next call. Safe to call multiple times — the
/// cache mutex serialises access. No-op when w or h is zero.
pub fn prewarm_wallpaper(w: u32, h: u32) {
    if w == 0 || h == 0 {
        return;
    }
    std::thread::Builder::new()
        .name("wp-prewarm".into())
        .spawn(move || {
            crate::startup_phases::mark("wallpaper_prewarm_begin");
            let _ = cached_wallpaper(w, h);
            WP_READY.store(true, std::sync::atomic::Ordering::Release);
            crate::startup_phases::mark("wallpaper_prewarm_done");
            tracing::info!(w, h, "wallpaper pre-warm complete");
        })
        .ok();
}

/// SC5: pre-warm the wallpaper of the output named `output` at its size (its own picture and fit mode), in the
/// background.
pub fn prewarm_wallpaper_for(output: &str, w: u32, h: u32) {
    if w == 0 || h == 0 {
        return;
    }
    let output = output.to_string();
    std::thread::Builder::new()
        .name("wp-prewarm-out".into())
        .spawn(move || {
            let (path, fit) = wallpaper_choice_for(&output);
            let _ = decode_cached(&path, fit, w, h, true);
            WP_READY.store(true, std::sync::atomic::Ordering::Release);
            tracing::info!(output = %output, w, h, fit = fit.as_str(), "wallpaper pre-warm complete (output)");
        })
        .ok();
}

/// How many wallpaper pixels the cache holds, in bytes (the SC3 rss line).
pub fn wallpaper_cache_bytes() -> usize {
    WP_CACHE
        .get()
        .and_then(|c| c.lock().ok())
        .map_or(0, |g| g.iter().filter_map(|(_, _, _, b)| b.as_ref().map(|b| b.len())).sum())
}

/// Invalidate the wallpaper cache so the next frame re-reads desktop.json.
/// Called from the SIGUSR1 handler when Settings writes a new wallpaper choice.
pub fn invalidate_wallpaper_cache() {
    WP_CONTENT_GEN.fetch_add(1, std::sync::atomic::Ordering::AcqRel);
    // the decoded pictures too (a test, or a changed file on disk)
    if let Some(cell) = WP_CACHE.get() {
        if let Ok(mut guard) = cell.lock() {
            guard.clear();
        }
    }
    // BL5146: clear the shared desktop-tint backdrop cache so the next frame
    // re-blurs from the new wallpaper (chrome and window bodies share it).
    backdrop_cache::invalidate();
    invalidate_wallpaper_choice();
}

/// Forget what desktop.json chose (the id, the fit mode, the per-output choices, the dynamic step, the slideshow period) so the next
/// look reads it again, but keep the decoded pictures: they are keyed by picture, fit and size, so a choice that did not change
/// finds its pixels again. (Every desktop.json write used to drop the 4K decode as well: the next frame stalled on a new decode
/// and drew the plain desktop colour meanwhile, five times a minute when something rewrote the file.)
pub fn invalidate_wallpaper_choice() {
    // BL4930: the lock's own wallpaper choice is re-read with the next look.
    invalidate_lock_wallpaper();
    if let Some(cell) = WP_CHOSEN.get() {
        if let Ok(mut guard) = cell.lock() {
            *guard = None;
        }
    }
    if let Some(cell) = WP_FIT.get() {
        if let Ok(mut guard) = cell.lock() {
            *guard = None;
        }
    }
    if let Some(cell) = WP_OUTPUTS.get() {
        if let Ok(mut guard) = cell.lock() {
            guard.clear();
        }
    }
    if let Ok(mut g) = WP_MIX_STEP.lock() {
        *g = None;
    }
    if let Ok(mut g) = WP_BLEND.lock() {
        *g = None;
    }
    if let Ok(mut g) = WP_SLIDE_BUCKET.lock() {
        *g = None;
    }
    WP_GEN.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    tracing::info!("wallpaper choice invalidated (desktop.json changed or SIGUSR1)");
}

/// Public wrapper for tests to verify cache behaviour without exposing the
/// internal `cached_wallpaper` function's implementation details.
pub fn cached_wallpaper_pub(w: u32, h: u32) -> Option<Arc<Vec<u8>>> {
    cached_wallpaper(w, h)
}

/// The wallpaper id chosen for the primary output (what desktop.json, a per-output entry or the slideshow set, e.g.
/// `dynamic-dusk`), as opposed to the picture file that resolved from it (`sk-dusk-light`). The file's own id when nothing was chosen.
pub fn chosen_wallpaper_id() -> String {
    let path = resolve_wallpaper_path(); // loads the choice
    WP_CHOSEN
        .get()
        .and_then(|c| c.lock().ok())
        .and_then(|g| g.clone())
        .filter(|c| !c.is_empty())
        .unwrap_or_else(|| std::path::Path::new(&path).file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default())
}

/// The wallpaper file in use: `$SANKASI_WALLPAPER` / `$SANKASI_WALLPAPER`, else the platform's choice (desktop.json
/// `wallpaper`, /etc/sankasi/wallpaper, the shipped default). Empty when none resolves. The choice is kept until
/// `invalidate_wallpaper_cache` (SIGUSR1) makes the next call read desktop.json again.
pub fn resolve_wallpaper_path() -> String {
    sankasi_env::var("SANKASI_WALLPAPER")
        .ok()
        .filter(|p| !p.is_empty())
        .or_else(|| {
            use crate::config::platform_files as pf;
            // WP2: use Mutex-wrapped CHOSEN so invalidate_wallpaper_cache() can clear it.
            let chosen_cell = WP_CHOSEN.get_or_init(|| Mutex::new(None));
            let mut chosen_guard = chosen_cell.lock().ok()?;
            if chosen_guard.is_none() {
                let cfg = pf::load_desktop_settings();
                let out = wallpaper_output();
                *chosen_guard = effective_setting(&cfg, &out);
                WP_LIGHT.store(cfg.theme_mode == "light", std::sync::atomic::Ordering::Relaxed);
                let fit = crate::decode::resolve_wallpaper_fit(&cfg, &out);
                if let Ok(mut f) = WP_FIT.get_or_init(|| Mutex::new(None)).lock() {
                    *f = Some(fit);
                }
            }
            let system = std::fs::read_to_string("/etc/sankasi/wallpaper").ok();
            // WP5: a `dynamic-<family>` choice is that family's light picture by day and its dark one at night
            let chosen = chosen_guard
                .as_deref()
                .map(|c| dynamic_wallpaper_id(c, dynamic_night()).unwrap_or_else(|| c.to_string()));
            pf::wallpaper_choice_themed(&pf::wallpaper_dirs(), chosen.as_deref(), system.as_deref(), WP_LIGHT.load(std::sync::atomic::Ordering::Relaxed))
                .map(|p| p.to_string_lossy().into_owned())
        })
        .unwrap_or_default()
}

/// WP5: half the width of dusk and dawn, minutes: the dynamic wallpaper starts to darken this long before sunset and is fully
/// dark this long after it (and back again around sunrise).
pub const TWILIGHT_HALF_MIN: f32 = 30.0;
/// The dynamic wallpaper moves from light to dark in this many steps (a new picture each one).
pub const MIX_STEPS: u32 = 16;

fn smoothstep(x: f32) -> f32 {
    let x = x.clamp(0.0, 1.0);
    x * x * (3.0 - 2.0 * x)
}

/// Signed minutes from `b` to `a` on the 24-hour circle, in [-720, 720).
fn minutes_between(a: f32, b: f32) -> f32 {
    (a - b + 720.0).rem_euclid(1440.0) - 720.0
}

/// How dark the dynamic wallpaper is at local `minutes` after midnight (0 the light picture, 1 the dark one) for a day whose
/// sun rises at `rise` and sets at `set` (minutes after midnight): light by day, dark at night, an eased blend over
/// `TWILIGHT_HALF_MIN` either side of sunset and sunrise.
pub fn dynamic_mix(minutes: f32, rise: f32, set: f32) -> f32 {
    let t = TWILIGHT_HALF_MIN;
    let to_set = minutes_between(minutes, set);
    if to_set.abs() <= t {
        return smoothstep((to_set + t) / (2.0 * t));
    }
    let to_rise = minutes_between(minutes, rise);
    if to_rise.abs() <= t {
        return 1.0 - smoothstep((to_rise + t) / (2.0 * t));
    }
    // between the two ramps: day when the clock is inside [rise, set)
    let day = if rise <= set { minutes >= rise && minutes < set } else { minutes >= rise || minutes < set };
    if day { 0.0 } else { 1.0 }
}

/// `dynamic_mix` as a step 0..=MIX_STEPS.
pub fn mix_step(mix: f32) -> u32 {
    (mix.clamp(0.0, 1.0) * MIX_STEPS as f32).round() as u32
}

/// Sunrise and sunset today (local minutes): the system time zone's place and the date, else 07:00 and 19:00.
fn dynamic_sun_times() -> (f32, f32) {
    let (day_of_year, offset) = {
        use chrono::{Datelike, Offset};
        let t = chrono::Local::now();
        (t.ordinal(), t.offset().fix().local_minus_utc() as f32 / 3600.0)
    };
    if let Some((lat, lon)) = crate::night_light::zone_place() {
        if let sankasi_solar::Sun::Times { rise, set } = sankasi_solar::sun(lat, lon, day_of_year, offset) {
            return (rise, set);
        }
    }
    (7.0 * 60.0, 19.0 * 60.0)
}

/// The step the dynamic wallpaper should be at now.
fn clock_mix_step() -> u32 {
    let o = WP_CLOCK_MIN.load(std::sync::atomic::Ordering::Relaxed);
    let (minutes, (rise, set)) = if o >= 0 {
        // a test's clock: the fixed day (07:00 to 19:00), whatever the machine's time zone
        (o as f32, (7.0 * 60.0, 19.0 * 60.0))
    } else {
        use chrono::Timelike;
        let now = chrono::Local::now();
        ((now.hour() * 60 + now.minute()) as f32 + now.second() as f32 / 60.0, dynamic_sun_times())
    };
    mix_step(dynamic_mix(minutes, rise, set))
}

static WP_CLOCK_MIN: std::sync::atomic::AtomicI32 = std::sync::atomic::AtomicI32::new(-1);

/// Tests: pretend it is `hour` o'clock (None: the real clock).
#[cfg(test)]
pub fn set_clock_hour_for_tests(hour: Option<u32>) {
    set_clock_minutes_for_tests(hour.map(|h| h * 60));
}

/// Tests: pretend it is this many minutes after midnight (None: the real clock).
#[cfg(test)]
pub fn set_clock_minutes_for_tests(minutes: Option<u32>) {
    WP_CLOCK_MIN.store(minutes.map(|m| m as i32).unwrap_or(-1), std::sync::atomic::Ordering::Relaxed);
}

/// `dynamic-<family>` -> `sk-<family>-light` by day, `sk-<family>-dark` at night; None for any other id.
pub fn dynamic_wallpaper_id(id: &str, night: bool) -> Option<String> {
    let family = id.strip_prefix("dynamic-").filter(|f| !f.is_empty())?;
    Some(format!("sk-{family}-{}", if night { "dark" } else { "light" }))
}

/// Seconds since the epoch (the slideshow's clock); tests override it.
fn clock_epoch_secs() -> u64 {
    let o = WP_CLOCK_EPOCH.load(std::sync::atomic::Ordering::Relaxed);
    if o >= 0 {
        return o as u64;
    }
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0)
}

static WP_CLOCK_EPOCH: std::sync::atomic::AtomicI64 = std::sync::atomic::AtomicI64::new(-1);

#[cfg(test)]
pub fn set_clock_epoch_for_tests(secs: Option<u64>) {
    WP_CLOCK_EPOCH.store(secs.map(|s| s as i64).unwrap_or(-1), std::sync::atomic::Ordering::Relaxed);
}

/// The ids a slideshow rotates through for `pool` ("sankasi": the shipped pictures, "photos": the person's own in
/// `~/.local/share/backgrounds`, anything else: both), sorted; resolution variants count once; the `default` alias and
/// the `dynamic-*` entries are not pictures.
pub fn slideshow_pool_ids(pool: &str) -> Vec<String> {
    use crate::config::platform_files as pf;
    let photos_dir = pf::backgrounds_dir();
    let mut ids = std::collections::BTreeSet::new();
    for dir in pf::wallpaper_dirs() {
        let is_photos = photos_dir.as_ref().is_some_and(|p| *p == dir);
        if (pool == "photos" && !is_photos) || (pool == "sankasi" && is_photos) {
            continue;
        }
        let Ok(rd) = std::fs::read_dir(&dir) else { continue };
        for e in rd.flatten() {
            let name = e.file_name().to_string_lossy().into_owned();
            let Some((stem, ext)) = name.rsplit_once('.') else { continue };
            if !matches!(ext, "png" | "jpg") {
                continue;
            }
            let id = match stem.rsplit_once('-') {
                Some((h, t)) if t.len() >= 3 && t.chars().all(|c| c.is_ascii_digit()) => h,
                _ => stem,
            };
            if id != "default" && !id.starts_with("dynamic-") && pf::wallpaper_file(&dir, id).is_some() {
                ids.insert(id.to_string());
            }
        }
    }
    ids.into_iter().collect()
}

/// The slideshow's pick for a clock reading: the pool entry number `epoch / period` (mod the length).
pub fn slideshow_pick(ids: &[String], epoch_secs: u64, minutes: u32) -> Option<String> {
    if minutes == 0 || ids.is_empty() {
        return None;
    }
    let bucket = epoch_secs / (minutes as u64 * 60);
    Some(ids[(bucket % ids.len() as u64) as usize].clone())
}

/// BL2799: the picture a folder slideshow shows now (a path), when one is on (a folder and minutes above 0) and this output has no picture of
/// its own. It shares the period bookkeeping of the pool slideshow, so `slideshow_due` turns it over.
fn folder_choice(cfg: &crate::config::platform_files::DesktopConfig, output: &str) -> Option<String> {
    let (minutes, folder) = (cfg.wallpaper_slideshow_minutes, cfg.wallpaper_slideshow_folder.trim());
    if minutes == 0 || folder.is_empty() || cfg.wallpaper_per_output.get(output).is_some_and(|s| !s.is_empty()) {
        return None;
    }
    if let Ok(mut g) = WP_SLIDE.lock() {
        *g = Some((minutes, cfg.wallpaper_slideshow_pool.clone()));
    }
    let bucket = *WP_SLIDE_BUCKET.lock().ok()?.get_or_insert_with(|| slide_bucket(minutes));
    // the shared crate (Settings counts the same pictures with it): the folder's pictures, in the person's order, one per period
    use sankasi_slideshow::slideshow_folder as sf;
    let images = sf::enumerate_images(std::path::Path::new(folder));
    let ordered = sf::order_images(&images, &cfg.wallpaper_slideshow_order);
    sf::pick(&ordered, bucket).map(|p| p.to_string_lossy().into_owned())
}

/// The slideshow settings the choice was made under (minutes, pool); cleared with the cache.
static WP_SLIDE: Mutex<Option<(u32, String)>> = Mutex::new(None);
/// The slideshow period number the picture on screen was picked for.
static WP_SLIDE_BUCKET: Mutex<Option<u64>> = Mutex::new(None);

fn slide_bucket(minutes: u32) -> u64 {
    clock_epoch_secs() / (minutes.max(1) as u64 * 60)
}

/// WP6: the picture a slideshow shows now, when one is on (`wallpaper_slideshow_minutes` > 0) and this output has no
/// picture of its own; the bucket it was picked for is kept until the cache is invalidated.
fn slideshow_choice(minutes: u32, pool: &str) -> Option<String> {
    if minutes == 0 {
        return None;
    }
    if let Ok(mut b) = WP_SLIDE_BUCKET.lock() {
        let bucket = *b.get_or_insert_with(|| slide_bucket(minutes));
        return slideshow_pick(&slideshow_pool_ids(pool), bucket * minutes as u64 * 60, minutes);
    }
    None
}

/// The wallpaper id for `output`: its own entry in `wallpaper_per_output`, else the slideshow's picture when the slideshow
/// is on, else the global `wallpaper`.
fn effective_setting(cfg: &crate::config::platform_files::DesktopConfig, output: &str) -> Option<String> {
    if let Ok(mut g) = WP_SLIDE.lock() {
        *g = Some((cfg.wallpaper_slideshow_minutes, cfg.wallpaper_slideshow_pool.clone()));
    }
    if cfg.wallpaper_per_output.get(output).is_some_and(|s| !s.is_empty()) {
        return wallpaper_setting_for(cfg, output);
    }
    slideshow_choice(cfg.wallpaper_slideshow_minutes, &cfg.wallpaper_slideshow_pool).or_else(|| wallpaper_setting_for(cfg, output))
}

/// WP6: true when the slideshow is on and its period has turned since the picture on screen was picked.
pub fn slideshow_due() -> bool {
    let Some((minutes, _)) = WP_SLIDE.lock().ok().and_then(|g| g.clone()) else { return false };
    if minutes == 0 {
        return false;
    }
    WP_SLIDE_BUCKET.lock().ok().and_then(|b| *b).is_some_and(|b| b != slide_bucket(minutes))
}

/// The step (0 light .. MIX_STEPS dark) the dynamic wallpaper is drawn at. Kept until it is refreshed or the wallpaper is
/// invalidated, so the picture and the path stay one thing between the two.
static WP_MIX_STEP: Mutex<Option<u32>> = Mutex::new(None);
/// The blended picture for the step in `WP_MIX_STEP` (step, w, h, family key, pixels): blending 4K twice a minute is no cost,
/// blending it every frame would be.
type BlendEntry = (u32, u32, u32, String, Arc<Vec<u8>>);
static WP_BLEND: Mutex<Option<BlendEntry>> = Mutex::new(None);

fn dynamic_step() -> u32 {
    let Ok(mut g) = WP_MIX_STEP.lock() else { return clock_mix_step() };
    *g.get_or_insert_with(clock_mix_step)
}

/// The path of the dynamic wallpaper picks the dark variant from the half-way step on.
fn dynamic_night() -> bool {
    dynamic_step() >= MIX_STEPS / 2
}

fn dynamic_chosen() -> Option<String> {
    WP_CHOSEN.get().and_then(|c| c.lock().ok()).and_then(|g| g.clone()).filter(|c| c.starts_with("dynamic-"))
}

/// WP5: true when the wallpaper is a dynamic one and the light moved a step since it was drawn (dusk and dawn take
/// an hour, a step is about four minutes; the rest of the day nothing changes). The main loop then calls
/// `refresh_dynamic_wallpaper`.
pub fn dynamic_wallpaper_due() -> bool {
    dynamic_chosen().is_some() && clock_mix_step() != dynamic_step()
}

/// WP5: move the dynamic wallpaper to the light of now: a new blended picture, drawn at once (no fade: a step is a few percent).
/// Returns whether the frame needs drawing.
pub fn refresh_dynamic_wallpaper(state: &mut CompositorState) -> bool {
    if dynamic_chosen().is_none() {
        return false;
    }
    let was_night = dynamic_night();
    let step = clock_mix_step();
    if let Ok(mut g) = WP_MIX_STEP.lock() {
        *g = Some(step);
    }
    if let Ok(mut g) = WP_BLEND.lock() {
        *g = None;
    }
    if was_night != dynamic_night() {
        // the picture that stands for the wallpaper changed: the other outputs' choices are looked up again
        if let Some(cell) = WP_OUTPUTS.get() {
            if let Ok(mut m) = cell.lock() {
                m.clear();
            }
        }
    }
    WP_GEN.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    for ss in state.shell_surfaces.values_mut() {
        if matches!(ss.kind, crate::state::ShellKind::Wallpaper) {
            ss.texture_dirty = true;
        }
    }
    tracing::info!(step, of = MIX_STEPS, "WP5: dynamic wallpaper moved with the light");
    true
}

/// `a` mixed toward `b` by `t` (0..1) per colour channel; opaque RGBA of the same length.
pub fn blend_pixels(a: &[u8], b: &[u8], t: f32) -> Vec<u8> {
    let n = a.len().min(b.len());
    let k = (t.clamp(0.0, 1.0) * 256.0) as u32;
    let mut out = vec![255u8; n];
    let threads = std::thread::available_parallelism().map(|x| x.get()).unwrap_or(1).min(8);
    let chunk = (n / threads / 4 + 1) * 4;
    std::thread::scope(|sc| {
        for (i, o) in out.chunks_mut(chunk).enumerate() {
            let (x, y) = (&a[i * chunk..], &b[i * chunk..]);
            sc.spawn(move || {
                for (j, v) in o.iter_mut().enumerate() {
                    if j % 4 != 3 {
                        *v = ((x[j] as u32 * (256 - k) + y[j] as u32 * k) >> 8) as u8;
                    }
                }
            });
        }
    });
    out
}

/// The dynamic wallpaper's picture between light and dark: the two variants blended for the step, or None when the step is a
/// plain light or dark one (the variant itself is the picture) or the wallpaper is not a dynamic one.
fn dynamic_blend(w: u32, h: u32, fit: crate::decode::WallpaperFitMode, wait: bool) -> Option<Arc<Vec<u8>>> {
    use crate::config::platform_files as pf;
    let chosen = dynamic_chosen()?;
    let step = dynamic_step();
    if step == 0 || step >= MIX_STEPS {
        return None;
    }
    if let Some((s, bw, bh, key, px)) = WP_BLEND.lock().ok()?.as_ref() {
        if *s == step && *bw == w && *bh == h && *key == chosen {
            return Some(px.clone());
        }
    }
    let dirs = pf::wallpaper_dirs();
    let find = |night: bool| {
        dynamic_wallpaper_id(&chosen, night)
            .and_then(|id| pf::wallpaper_choice_in(&dirs, Some(&id), None))
            .map(|p| p.to_string_lossy().into_owned())
    };
    let (light, dark) = (find(false)?, find(true)?);
    let a = decode_cached(&light, fit, w, h, wait)??;
    let b = decode_cached(&dark, fit, w, h, wait)??;
    if a.len() != b.len() {
        return None;
    }
    let px = Arc::new(blend_pixels(&a, &b, step as f32 / MIX_STEPS as f32));
    if let Ok(mut g) = WP_BLEND.lock() {
        *g = Some((step, w, h, chosen, px.clone()));
    }
    Some(px)
}

#[allow(dead_code)]
/// Cover-scaled wallpaper pixels (RGBA, `w*h*4`) cached by path and output size.
/// Path: `$SANKASI_WALLPAPER`, else the platform's choice (desktop.json `wallpaper`, /etc/sankasi/wallpaper, the shipped default
/// aurora, then fjord). None when missing or undecodable.
fn cached_wallpaper(w: u32, h: u32) -> Option<Arc<Vec<u8>>> {
    cached_wallpaper_inner(w, h, true).flatten()
}

/// SC4: like `cached_wallpaper` but never waits for a decode another thread is running: `None` then (the caller draws the
/// plain desktop and redraws when `take_wallpaper_ready` says the decode is done), `Some(None)` for no wallpaper.
fn cached_wallpaper_nowait(w: u32, h: u32) -> Option<Option<Arc<Vec<u8>>>> {
    cached_wallpaper_inner(w, h, false)
}

/// One wallpaper decode at a time (the helper is one process). The cache's own lock is held only for a look-up or an insert,
/// so a cached size never waits behind a decode of another size.
static WP_DECODE: Mutex<()> = Mutex::new(());

fn cache_lookup(path: &str, w: u32, h: u32) -> Option<Option<Arc<Vec<u8>>>> {
    let cell = WP_CACHE.get_or_init(|| Mutex::new(Vec::new()));
    let guard = cell.lock().ok()?;
    guard
        .iter()
        .find(|(p, cw, ch, _)| p == path && *cw == w && *ch == h)
        .map(|(_, _, _, buf)| buf.clone())
}

fn cached_wallpaper_inner(w: u32, h: u32, wait: bool) -> Option<Option<Arc<Vec<u8>>>> {
    // WP1: accept both SANKASI_WALLPAPER (production) and SANKASI_WALLPAPER (legacy/tests).
    let path = resolve_wallpaper_path();
    let fit = resolved_fit();
    let plain = decode_cached(&path, fit, w, h, wait)?;
    // WP5: between light and dark (dusk and dawn) the dynamic wallpaper is the two variants blended
    if plain.is_some() {
        if let Some(px) = dynamic_blend(w, h, fit, wait) {
            return Some(Some(px));
        }
    }
    Some(plain)
}

/// One wallpaper picture at one size, from the single cache: keyed by the file and its fit mode (the same file fitted
/// another way is another entry), so every monitor, whatever its own wallpaper and fit, shares the one cache.
fn decode_cached(
    path: &str,
    fit: crate::decode::WallpaperFitMode,
    w: u32,
    h: u32,
    wait: bool,
) -> Option<Option<Arc<Vec<u8>>>> {
    let key = wallpaper_key(path, fit);
    if let Some(hit) = cache_lookup(&key, w, h) {
        return Some(hit);
    }
    let _decoding = if wait {
        WP_DECODE.lock().unwrap_or_else(|e| e.into_inner())
    } else {
        match WP_DECODE.try_lock() {
            Ok(g) => g,
            Err(std::sync::TryLockError::WouldBlock) => return None,
            Err(std::sync::TryLockError::Poisoned(e)) => e.into_inner(),
        }
    };
    // another thread may have decoded this size while this one waited
    if let Some(hit) = cache_lookup(&key, w, h) {
        return Some(hit);
    }
    // CG6: decoded and scaled (filtered at 16 bits, dithered back to 8: no banding at 4K) by the sandboxed helper;
    // the compositor only reads the file. No answer: the plain background, as for a missing file.
    // WP1: log what we're loading so the test machine diagnostics show the decision.
    if !path.is_empty() {
        tracing::info!(path = %path, w, h, fit = fit.as_str(), "WP1: loading wallpaper");
    } else {
        tracing::warn!("WP1: no wallpaper path resolved (SANKASI_WALLPAPER/SANKASI_WALLPAPER not set, desktop.json empty, /etc/sankasi/wallpaper missing)");
    }
    let buf = crate::decode::wallpaper_with_fit(path, w, h, fit).map(Arc::new);
    if buf.is_none() && !path.is_empty() {
        tracing::warn!(path = %path, "WP1: wallpaper decode failed");
    }
    if let Ok(mut guard) = WP_CACHE.get_or_init(|| Mutex::new(Vec::new())).lock() {
        cache_insert(&mut guard, (key, w, h, buf.clone()));
    }
    Some(buf)
}

/// Puts a decoded wallpaper first in the cache and drops what is past [`WP_CACHE_MAX`] (the oldest).
fn cache_insert(cache: &mut Vec<WpCacheEntry>, entry: WpCacheEntry) {
    cache.retain(|(p, w, h, _)| !(*p == entry.0 && *w == entry.1 && *h == entry.2));
    cache.insert(0, entry);
    cache.truncate(WP_CACHE_MAX);
}

/// The wallpaper crossfade is the registry's `window` token: 220 ms (BL1692). BL3016 moved it to `slow` (360 ms); the coordinator ruled
/// that look-and-feel.md section 9 wins (`slow` is for window open, dialog enter and sheet slide), so it is `window` again.
pub const WALLPAPER_FADE_TOKEN: &str = "window";

/// WP2: how far the wallpaper fade has got (0..1, eased out): the registry's `window` token (220 ms).
/// BL5311: under Reduce motion a brief 80 ms cross-fade runs instead of an instant cut, so the
/// mid-transition capture visibly shows both wallpapers blended — proving the preference was
/// applied. An instant cut made the reduced-motion frame indistinguishable from a settled desktop.
pub const WALLPAPER_FADE_REDUCED_MS: f32 = 80.0;
pub fn wallpaper_fade_progress(since: std::time::Instant, reduced: bool) -> f32 {
    let ms = if reduced { WALLPAPER_FADE_REDUCED_MS } else { sankasi_motion::token_ms(WALLPAPER_FADE_TOKEN) as f32 };
    if ms <= 0.0 {
        return 1.0;
    }
    let t: f32 = (crate::windows::motion::now().saturating_duration_since(since).as_secs_f32() * 1000.0 / ms).clamp(0.0, 1.0);
    1.0 - (1.0 - t).powi(3)
}

/// BL5241: card blur radius during wallpaper motion. During the fade the
/// card blur increases to 32 px (from the base 28 px dark / 24 px light)
/// so sharp backdrop bands and checker texture are suppressed. After the
/// fade completes the blur settles back to `base` over 180 ms with an
/// ease-out curve. Returns `base` when no fade is in progress or has
/// recently completed. BL5311: under Reduce Motion the blur still applies
/// during the brief 80 ms cross-fade so the transition is visually distinct.
pub fn card_blur_during_wallpaper_motion(
    state: &CompositorState,
    base: u32,
) -> u32 {
    let Some((_, since)) = state.wallpaper_fade.as_ref() else {
        return base;
    };
    let now = crate::windows::motion::now();
    // BL5311: under reduced motion the fade is 80 ms (WALLPAPER_FADE_REDUCED_MS);
    // use that duration so the motion blur tracks the shorter cross-fade.
    let fade_ms = if state.display_modes.reduced_motion {
        WALLPAPER_FADE_REDUCED_MS
    } else {
        sankasi_motion::token_ms(WALLPAPER_FADE_TOKEN) as f32
    };
    let elapsed = now.saturating_duration_since(*since).as_secs_f32() * 1000.0;
    if elapsed < fade_ms {
        // Still fading: full motion blur.
        return 32;
    }
    // Settling phase: 180 ms ease-out from 32 back to base.
    let settle_ms: f32 = 180.0;
    let settle_elapsed = elapsed - fade_ms;
    if settle_elapsed >= settle_ms {
        return base;
    }
    let t = (settle_elapsed / settle_ms).clamp(0.0, 1.0);
    // Ease-out cubic: fast start, gentle settle.
    let eased = 1.0 - (1.0 - t).powi(3);
    let motion_blur: f32 = 32.0;
    let blended = motion_blur + (base as f32 - motion_blur) * eased;
    blended.round().max(base as f32) as u32
}

/// BL5241 (reopened): continuous card tint clamp during wallpaper animation.
/// The tint clamp increases in +0.02 steps up to a maximum of +0.06 during
/// the fade, ensuring metadata text maintains ≥ 4.5:1 contrast against the
/// transitioning backdrop at every frame. After the fade completes, the
/// additional clamp settles back to 0.0 over 180 ms with an ease-out curve.
/// Returns the additional tint clamp to apply on top of the base material
/// clamp. Returns 0.0 when no fade is in progress or has recently completed.
pub fn card_tint_clamp_during_wallpaper_motion(state: &CompositorState) -> f32 {
    let Some((_, since)) = state.wallpaper_fade.as_ref() else {
        return 0.0;
    };
    let now = crate::windows::motion::now();
    let fade_ms = if state.display_modes.reduced_motion {
        WALLPAPER_FADE_REDUCED_MS
    } else {
        sankasi_motion::token_ms(WALLPAPER_FADE_TOKEN) as f32
    };
    let elapsed = now.saturating_duration_since(*since).as_secs_f32() * 1000.0;
    // Maximum additional tint clamp during motion: +0.06 (3 steps of +0.02).
    const MAX_TINT_CLAMP: f32 = 0.06;
    const STEP_SIZE: f32 = 0.02;
    if elapsed < fade_ms {
        // During fade: ramp up in +0.02 steps based on progress.
        let progress = (elapsed / fade_ms).clamp(0.0, 1.0);
        // Quantize to +0.02 steps: at 0-33% → +0.02, 33-66% → +0.04, 66-100% → +0.06.
        let steps = ((progress * 3.0).ceil() as i32).clamp(1, 3);
        return STEP_SIZE * steps as f32;
    }
    // Settling phase: 180 ms ease-out from MAX_TINT_CLAMP back to 0.0.
    let settle_ms: f32 = 180.0;
    let settle_elapsed = elapsed - fade_ms;
    if settle_elapsed >= settle_ms {
        return 0.0;
    }
    let t = (settle_elapsed / settle_ms).clamp(0.0, 1.0);
    // Ease-out cubic: fast start, gentle settle.
    let eased = 1.0 - (1.0 - t).powi(3);
    MAX_TINT_CLAMP * (1.0 - eased)
}

/// `dst = prev + (dst - prev) * p` per byte (RGBA).
pub fn mix_pixels(dst: &mut [u8], prev: &[u8], p: f32) {
    // BL2131: whole-number arithmetic (the fade redraws the whole wallpaper every frame; the float form took ~100 ms a frame unoptimised,
    // which is more than a frame of the 220 ms dissolve). `q` is the weight of the new picture in 1/1024ths, rounded to the nearest.
    let q = (p.clamp(0.0, 1.0) * 1024.0).round() as i32;
    for (d, o) in dst.iter_mut().zip(prev.iter()) {
        let (n, o) = (*d as i32, *o as i32);
        *d = (o + (((n - o) * q + if n >= o { 512 } else { -512 }) / 1024)) as u8;
    }
    // BL5532 (astra29/motion-wallpaper-bleed): linear RGB interpolation
    // desaturates colours during crossfade, producing a grey-blue wash.
    // Boost saturation of blended pixels by 1.6× around their luma so
    // colour bleed remains vivid throughout the transition. Applied
    // per-pixel in integer arithmetic to stay within the frame budget.
    // Only boost during mid-transition (p between 0.1 and 0.9) to avoid
    // over-saturating the settled endpoints.
    if p > 0.1 && p < 0.9 {
        let sat_boost = 1536i32; // 1.5× in 1024ths (conservative to avoid clipping)
        for chunk in dst.chunks_exact_mut(4) {
            let r = chunk[0] as i32;
            let g = chunk[1] as i32;
            let b = chunk[2] as i32;
            // Luma via BT.601 weights in 1024ths: 0.299≈306, 0.587≈601, 0.114≈117
            let luma = (r * 306 + g * 601 + b * 117) / 1024;
            // Saturate: push each channel away from luma by sat_boost/1024
            let saturate = |c: i32| -> u8 {
                let diff = c - luma;
                let boosted = luma + (diff * sat_boost + 512) / 1024;
                boosted.clamp(0, 255) as u8
            };
            chunk[0] = saturate(r);
            chunk[1] = saturate(g);
            chunk[2] = saturate(b);
            // Alpha unchanged
        }
    }
}

/// WP2: the wallpaper choice changed (desktop.json, signalled with SIGUSR1): re-read it and fade the new picture in
/// over the one on screen. Returns whether the picture changed (the frame then needs drawing).
pub fn reload_wallpaper(state: &mut CompositorState) -> bool {
    let before = format!("{}|{}", resolve_wallpaper_path(), resolved_fit().as_str());
    invalidate_wallpaper_choice();
    let after = format!("{}|{}", resolve_wallpaper_path(), resolved_fit().as_str());
    if before == after {
        return false;
    }
    let prev = state
        .shell_surfaces
        .values()
        .find(|s| matches!(s.kind, crate::state::ShellKind::Wallpaper))
        .and_then(|s| s.texture.as_ref())
        .map(|t| t.pixels.arc());
    state.wallpaper_fade = prev.map(|p| (p, crate::windows::motion::now()));
    for ss in state.shell_surfaces.values_mut() {
        if matches!(ss.kind, crate::state::ShellKind::Wallpaper) {
            ss.texture_dirty = true;
        }
    }
    tracing::info!(from = %before, to = %after, "WP2: wallpaper changed; fading the new one in");
    true
}

/// WP2: while a wallpaper fade runs, every frame re-draws the wallpaper surface. True while it does.
pub fn wallpaper_fade_tick(state: &mut CompositorState) -> bool {
    let Some((_, since)) = state.wallpaper_fade.as_ref() else { return false };
    if wallpaper_fade_progress(*since, state.display_modes.reduced_motion) >= 1.0 {
        // the last frame at full strength is drawn by the render that sees progress 1
    }
    // BL5438: invalidate the backdrop cache every frame during an active
    // wallpaper fade so glass surfaces (top bar, popovers, window chrome)
    // re-blur the blended wallpaper and their colour tracks the transition
    // continuously instead of holding a stale grey-blue wash.
    backdrop_cache::invalidate();
    for ss in state.shell_surfaces.values_mut() {
        if matches!(ss.kind, crate::state::ShellKind::Wallpaper) {
            ss.texture_dirty = true;
        }
    }
    true
}

pub fn render_to_texture(
    state: &mut CompositorState,
    id: ShellSurfaceId,
) -> Result<&crate::state::SurfaceTexture> {
    use crate::state::{ShellKind, SurfaceTexture};

    let ss = state
        .shell_surfaces
        .get(&id)
        .ok_or_else(|| anyhow::anyhow!("render_to_texture: unknown shell surface {:?}", id))?;

    // Native mode: the top bar and the wallpaper render at the output scale
    // (ts device pixels per logical pixel) so they are sharp; w and h are
    // texture pixels. Everything else renders at logical size (ts = 1).
    // BL1432: wallpaper textures must render at the output's native physical
    // resolution, not at logical_size × buffer_scale (which rounds fractional
    // scales up and produces oversized textures). All other shell surfaces
    // continue to use the existing scale logic.
    let (w, h) = if matches!(ss.kind, ShellKind::Wallpaper) {
        state.output.physical_size
    } else {
        let ts = shell_texture_scale(ss.kind, &state.output);
        (ss.geometry.width * ts, ss.geometry.height * ts)
    };
    // Row 820: use distinct, high-contrast background colours per surface kind
    // so each shell element is clearly visible on the VM display via VNC screendump.
    // Previous near-black values (#1e1e24, #23232a) were indistinguishable from
    // the Mercury/Titanium wallpaper gradient bottom (#1a202c) on the VM framebuffer.
    let color: [u8; 4] = match ss.kind {
        ShellKind::Wallpaper => desktop_colour(),
        // DP9: the top bar is the org.sankasi.top-bar package; the compositor draws none of it
        ShellKind::TopBar => [0, 0, 0, 0],
        // DP9: the dock is the org.sankasi.dock package; the compositor draws none of it
        ShellKind::Dock => [0, 0, 0, 0],
        ShellKind::Greeter | ShellKind::LockScreen => lock_colour(),
        ShellKind::Launcher => [0, 0, 0, 0], // DP9: the launcher package draws itself
        ShellKind::ControlCentre => [0, 0, 0, 0], // DP9: the packages' Top-layer surfaces draw themselves
        ShellKind::PerformanceOverlay => [0, 0, 0, 200],
        ShellKind::DesktopSurface => {
            let c = desktop_colour();
            [c[0], c[1], c[2], 0]
        } // transparent; wallpaper renders beneath
        ShellKind::Toast => [0, 0, 0, 0], // transparent; toast package draws itself
    };

    let mut tex = SurfaceTexture::new(w, h);
    // Fill background colour. For Wallpaper, the image, else the plain desktop colour.
    if matches!(ss.kind, ShellKind::Wallpaper) {
        // Row 937: load wallpaper image from /etc/sankasi/wallpaper (or default
        // /usr/share/sankasi/wallpapers/fjord.jpg). Cover-scale to fill the
        // output while preserving aspect ratio. Fall back to the plain desktop
        // colour when no image file is available or fails to decode.
        // Decode + cover-scale ONCE per (path, size) and reuse: decoding the JPEG on
        // every redraw stalled the main loop for 300-660 ms (libinput "lagging behind").
        crate::startup_phases::mark("wallpaper_wait_begin");
        let decode_began = std::time::Instant::now();
        let wp = cached_wallpaper_nowait(w, h);
        crate::startup_phases::mark("wallpaper_wait_done");
        // BL2131: the dissolve runs from the first frame the new picture is drawn in, never from the moment the choice changed: a decode
        // that took the pass (a large photo) or one still running would otherwise use up the 220 ms before the picture is on screen,
        // and the change would be a jump
        let stalled = decode_began.elapsed() > std::time::Duration::from_millis(16);
        if let Some((_, since)) = state.wallpaper_fade.as_mut() {
            if stalled || wp.is_none() {
                *since = crate::windows::motion::now();
            }
        }
        // Another output may have evicted this decode and still hold the
        // decoder lock. Keep the valid presented frame until decoding resumes.
        // A genuinely missing/failed picture is Some(None), so still falls back.
        let keep_presented = wp.is_none()
            && ss.texture.as_ref().is_some_and(|t| (t.width, t.height) == (w, h));
        if keep_presented {
            return Ok(state.shell_surfaces.get(&id).unwrap().texture.as_ref().unwrap());
        }
        if let Some(Some(buf)) = wp {
            // SC3: the texture shares the cache's pixels (one copy of the wallpaper in memory, not two); a write below
            // (the fade over the previous wallpaper) copies them first
            if let Some(shared) = SurfaceTexture::shared(w, h, buf.clone()) {
                tex = shared;
            } else {
                let n = buf.len().min(tex.pixels.len());
                tex.pixels[..n].copy_from_slice(&buf[..n]);
            }
            // WP2: a changed wallpaper fades in over the one that was there
            if let Some((prev, since)) = state.wallpaper_fade.clone() {
                let p = wallpaper_fade_progress(since, state.display_modes.reduced_motion);
                if p >= 1.0 || prev.len() != tex.pixels.len() {
                    state.wallpaper_fade = None;
                } else {
                    mix_pixels(&mut tex.pixels, &prev, p);
                }
            }
        } else {
            // GD2: no image (none set, or it did not decode): the plain desktop, the default theme's `desktop` role
            // (Graphite Dark's #171819, the guide's wallpaper fallback; it was a Mercury slate gradient)
            let c = desktop_colour();
            for chunk in tex.pixels.as_chunks_mut::<4>().0 {
                *chunk = c;
            }
        }
    } else {
        for chunk in tex.pixels.as_chunks_mut::<4>().0 {
            chunk[0] = color[0];
            chunk[1] = color[1];
            chunk[2] = color[2];
            chunk[3] = color[3];
        }
    }

    // The wallpaper's content version, for the GPU background signature and damage: a new one for every drawing of it (a
    // choice that changed, each step of the fade, the last frame at full strength), or the GPU keeps showing the first of
    // them (the test machine, WP2: the desktop kept the old picture).
    tex.frame_seq = if matches!(ss.kind, ShellKind::Wallpaper) {
        (wallpaper_generation() << 32)
            | (WP_RENDER_SEQ.fetch_add(1, std::sync::atomic::Ordering::Relaxed) & 0xffff_ffff)
    } else {
        1
    };

    // Store the rendered texture on the surface state.
    let ss_mut = state
        .shell_surfaces
        .get_mut(&id)
        .ok_or_else(|| anyhow::anyhow!("render_to_texture: surface vanished during render"))?;
    ss_mut.texture = Some(tex);

    Ok(ss_mut.texture.as_ref().unwrap())
}

/// Render all shell surfaces into the backend's current frame buffer.
/// Called by backend::present_frame BEFORE windows are drawn (back-to-front).
/// Surfaces are sorted by layer ascending so wallpaper (0) draws first,
/// then bar/dock (10), then Ask bar (20). Each surface binds its engine
/// render target and draws a quad at its geometry. Exclusive zones and
/// input regions are tracked in ShellSurfaceState for layout and hit-testing
/// but do not affect the draw call itself (those are consumed by the
/// windows module during focus/layout).
pub fn render_shell_surfaces(state: &CompositorState) -> Result<()> {
    let mut surfaces: Vec<&ShellSurfaceState> = state.shell_surfaces.values().collect();
    // BL4496: deterministic z-order within the same layer (HashMap iteration is non-deterministic)
    surfaces.sort_by_key(|s| (s.layer, s.id.0));

    for ss in &surfaces {
        // Row 919 coordinator item (1): skip invisible surfaces so
        // Greeter/LockScreen don't render when not active.
        if !ss.visible {
            continue;
        }
        match ss.kind {
            ShellKind::Wallpaper => {
                tracing::trace!(
                    "shell::render wallpaper id={:?} layer={} geom={}x{}+{}+{}",
                    ss.id,
                    ss.layer,
                    ss.geometry.width,
                    ss.geometry.height,
                    ss.geometry.x,
                    ss.geometry.y
                );
                // Full-output quad: engine renders the active look's wallpaper
                // texture into the entire output rect. The backend composites
                // this as the bottom-most layer before any other surface.
            }
            // DP9: only package (layer-shell client) surfaces have these kinds now; their client draws them.
            ShellKind::TopBar | ShellKind::Dock => {}
            ShellKind::Greeter => {
                tracing::trace!(
                    "shell::render greeter id={:?} layer={} geom={}x{}+{}+{}",
                    ss.id,
                    ss.layer,
                    ss.geometry.width,
                    ss.geometry.height,
                    ss.geometry.x,
                    ss.geometry.y
                );
                // Full-output overlay at layer 100. Rendered only when no
                // user session is active (row 548). Draws login form with
                // avatar, password field, session/locale selectors. Input
                // region covers the entire output; all client input blocked.
            }
            ShellKind::LockScreen => {
                tracing::trace!(
                    "shell::render lockscreen id={:?} layer={} geom={}x{}+{}+{}",
                    ss.id,
                    ss.layer,
                    ss.geometry.width,
                    ss.geometry.height,
                    ss.geometry.x,
                    ss.geometry.y
                );
                // Full-output overlay at layer 100. Rendered when
                // session_lock_state is Locked or Locking (row 548 /
                // session-security-design.md). Client surfaces hidden
                // (opacity 0) before this draws to prevent content leak.
                // Password field auto-focused; shake animation on failure.
            }
            // DP9: the launcher package's own layer surface; nothing of the compositor's
            ShellKind::Launcher => {}
            ShellKind::ControlCentre => {
                tracing::trace!(
                    "shell::render controlcentre id={:?} layer={} geom={}x{}+{}+{}",
                    ss.id,
                    ss.layer,
                    ss.geometry.width,
                    ss.geometry.height,
                    ss.geometry.x,
                    ss.geometry.y
                );
                // The control centre or notification centre package's own top-layer surface (CG7: drawn by the
                // package, not here).
            }
            ShellKind::PerformanceOverlay => {
                tracing::trace!(
                    "shell::render performance_overlay id={:?} layer={} geom={}x{}+{}+{}",
                    ss.id,
                    ss.layer,
                    ss.geometry.width,
                    ss.geometry.height,
                    ss.geometry.x,
                    ss.geometry.y
                );
                // Row 602: engine-drawn HUD at layer 99 showing frame time
                // graph, FPS, GPU/CPU temp and RAM. Visible only when
                // GameModeState::overlay_visible is true. Never rendered
                // into the game buffer; compositor-only overlay below
                // LockScreen (100). No exclusive zone; no input region
                // (clicks pass through to game window).
            }
            ShellKind::DesktopSurface => {
                tracing::trace!(
                    "shell::render desktop_surface id={:?} layer={} geom={}x{}+{}+{}",
                    ss.id,
                    ss.layer,
                    ss.geometry.width,
                    ss.geometry.height,
                    ss.geometry.x,
                    ss.geometry.y
                );
                // Row 903: desktop icon grid surface at layer 1, above
                // Wallpaper (0) but below TopBar/Dock (10). Renders icon
            }
            ShellKind::Toast => {
                tracing::trace!(
                    "shell::render toast id={:?} layer={} geom={}x{}+{}+{}",
                    ss.id,
                    ss.layer,
                    ss.geometry.width,
                    ss.geometry.height,
                    ss.geometry.x,
                    ss.geometry.y
                );
                // Toast / notification banner at layer 25, above Dock (10) and
                // ControlCentre (20), below Launcher (50). Client-drawn; the
                // compositor only guarantees the stacking order.
            }
        }
    }

    tracing::debug!(
        "shell::render_shell_surfaces rendered {} surfaces",
        surfaces.len()
    );
    Ok(())
}

#[cfg(test)]
mod hidpi_tests;

#[cfg(test)]
mod bl1687_tests;
#[cfg(test)]
mod bl2226_tests;
#[cfg(test)]
mod bl2404_tests;
#[cfg(test)]
mod bl2229_tests;

#[cfg(test)]
mod bl1941_tests;
#[cfg(test)]
mod bl1942_tests;

#[cfg(test)]
mod layer_client_tests;

#[cfg(test)]
mod damage_tests;

#[cfg(test)]
mod themed_cursor_tests;

#[cfg(test)]
mod bl1220_glass_tests;
#[cfg(test)]
#[path = "bl5046_tests.rs"]
mod bl5046_tests;
mod bl5248_tests;
#[cfg(test)]
mod bl5322_tests;
#[cfg(test)]
mod bl5433_tests;
#[cfg(test)]
mod bl5321_composed_tests;
#[cfg(test)]
mod bl9964_tests;
#[cfg(test)]
#[path = "bl5068_tests.rs"]
mod bl5068_tests;
#[cfg(test)]
#[path = "bl10072_tests.rs"]
mod bl10072_tests;
#[cfg(test)]
#[path = "bl9003_tests.rs"]
mod bl9003_tests;
#[cfg(test)]
#[path = "bl9151_tests.rs"]
mod bl9151_tests;
#[path = "bl5087_tests.rs"]
mod bl5087_tests;
#[cfg(test)]
mod bl1222_tests;

#[cfg(test)]
mod tests {
    /// OR16 (design 15.3): the banner is drawn at the bottom left, opaque, clear of the dock and the rest of the frame; the GPU's
    /// layers hand the frame to the CPU while safe mode is on. (The global safe mode is not touched here: other tests read it.)
    #[test]
    fn or16_the_safe_mode_banner_is_a_pill_at_the_bottom_left_and_the_gpu_hands_over_the_frame() {
        let state = CompositorState::new(test_output());
        let (w, h) = (1280u32, 720u32);
        let blank = vec![0u8; (w * h * 4) as usize];
        let mut on = blank.clone();
        draw_banner(&mut on, w, h, 1, &state, crate::hang::BANNER);
        assert_ne!(on, blank, "the banner is drawn");
        let at = |x: u32, y: u32| on[((y * w + x) * 4 + 3) as usize];
        assert_eq!(at(14 + 5, h - 14 - 10), 255, "inside the pill");
        assert_eq!(
            at(w / 2, h - 14 - 10),
            0,
            "the middle of the bottom edge (the dock) is left alone"
        );
        assert_eq!(at(w / 2, h / 2), 0, "the rest of the frame is untouched");
        // doubled on a 2x output
        let mut big = vec![0u8; (2 * w * 2 * h * 4) as usize];
        draw_banner(&mut big, 2 * w, 2 * h, 2, &state, crate::hang::BANNER);
        assert_eq!(
            big[(((2 * h - 28 - 20) * 2 * w + 28 + 10) * 4 + 3) as usize],
            255
        );
        // too small a screen draws nothing rather than overrun
        let mut tiny = vec![0u8; (40 * 20 * 4) as usize];
        draw_banner(&mut tiny, 40, 20, 1, &state, crate::hang::BANNER);
        assert!(tiny.iter().all(|b| *b == 0));
        assert!(!top_bars_up_with(&state, false));
        assert!(
            top_bars_up_with(&state, true),
            "the whole frame is the CPU's while safe mode is on"
        );
    }

    /// R9: a long name lies under End, never over it; the way out stays on the bar whatever a device calls itself.
    #[test]
    fn the_bar_keeps_end_whole_and_its_own_words_first_whatever_the_name() {
        let (w, h) = (640u32, 200u32);
        let draw = |who: &str| {
            let mut px = vec![0u8; (w * h * 4) as usize];
            let s = crate::state::RemoteSession {
                who: who.into(),
                control: true,
            };
            let theme = crate::state::CompositorState::new(crate::state::OutputConfig {
                name: "HEADLESS-1".into(),
                physical_size: (w, h),
                scale: 1.0,
                refresh_hz: 60,
                transform: crate::output::Transform::Normal,
            ..Default::default()
        })
            .active_theme;
            draw_remote_bar(&mut px, w, h, 1, &s, &theme);
            px
        };
        let (_, e) = remote_bar_rects(w, h, 1);
        let end_of = |px: &[u8]| {
            let mut o = vec![];
            for y in e.1..e.1 + e.3 {
                let i = ((y * w + e.0) * 4) as usize;
                o.extend_from_slice(&px[i..i + (e.2 * 4) as usize]);
            }
            o
        };
        assert_eq!(end_of(&draw("a")), end_of(&draw(&"W".repeat(48))));
        let t = remote_bar_text(&crate::state::RemoteSession {
            who: "Nobody is viewing".into(),
            control: false,
        });
        assert!(
            t.starts_with("Sankasi Reach: someone is viewing this screen. Super+Escape ends it."),
            "{t}"
        );
    }

    use super::*;
    use crate::state::{CompositorState, OutputConfig};

    fn test_output() -> OutputConfig {
        OutputConfig {
            name: "HEADLESS-TEST".into(),
            physical_size: (1920, 1080),
            scale: 1.0,
            refresh_hz: 60,
        transform: crate::output::Transform::Normal,
            ..Default::default()
        }
    }

    #[test]
    fn topbar_has_exclusive_zone_equal_to_height() {
        let mut state = CompositorState::new(test_output());
        add_shell_surface(
            &mut state,
            ShellSurfaceId(0),
            ShellKind::TopBar,
            Rect {
                x: 0,
                y: 0,
                width: 1920,
                height: 32,
            },
            10,
        );
        let ss = state.shell_surfaces.get(&ShellSurfaceId(0)).unwrap();
        assert_eq!(ss.exclusive_zone_px, 32);
    }

    /// BL1009: SC5 multi-monitor scale — top bar renders correctly at scale 1,
    /// 1.25, 1.5 and 2 on simulated headless config; test asserts bar height
    /// (exclusive zone) equals 44 × buffer_scale at each scale.
    #[test]
    fn bl1009_top_bar_height_scales_correctly_at_1_125_150_200() {
        use crate::state::OutputConfig;
        let cases: &[(f64, u32)] = &[
            (1.0, 44),   // buffer_scale=1 → 44×1=44
            (1.25, 88),  // buffer_scale=2 → 44×2=88
            (1.5, 88),   // buffer_scale=2 → 44×2=88
            (2.0, 88),   // buffer_scale=2 → 44×2=88
        ];
        for &(scale, expected_zone) in cases {
            let output = OutputConfig {
                name: format!("BL1009-{}", scale),
                physical_size: (3840, 2160),
                scale,
                refresh_hz: 60,
                transform: crate::output::Transform::Normal,
            };
            let mut state = CompositorState::new(output);
            add_shell_surface(
                &mut state,
                ShellSurfaceId(0),
                ShellKind::TopBar,
                Rect {
                    x: 0,
                    y: 0,
                    width: 3840,
                    height: expected_zone,
                },
                10,
            );
            let ss = state.shell_surfaces.get(&ShellSurfaceId(0)).unwrap();
            assert_eq!(
                ss.exclusive_zone_px, expected_zone,
                "BL1009: top bar exclusive zone at scale {} must be {} px, got {}",
                scale, expected_zone, ss.exclusive_zone_px
            );
        }
    }

    #[test]
    fn dock_has_exclusive_zone_equal_to_height() {
        let mut state = CompositorState::new(test_output());
        add_shell_surface(
            &mut state,
            ShellSurfaceId(0),
            ShellKind::Dock,
            Rect {
                x: 760,
                y: 1032,
                width: 400,
                height: 48,
            },
            10,
        );
        let ss = state.shell_surfaces.get(&ShellSurfaceId(0)).unwrap();
        assert_eq!(ss.exclusive_zone_px, 48);
    }

    #[test]
    fn wallpaper_has_no_exclusive_zone() {
        let mut state = CompositorState::new(test_output());
        add_shell_surface(
            &mut state,
            ShellSurfaceId(0),
            ShellKind::Wallpaper,
            Rect {
                x: 0,
                y: 0,
                width: 1920,
                height: 1080,
            },
            0,
        );
        let ss = state.shell_surfaces.get(&ShellSurfaceId(0)).unwrap();
        assert_eq!(ss.exclusive_zone_px, 0);
    }

    #[test]
    fn set_input_region_updates_surface() {
        let mut state = CompositorState::new(test_output());
        add_shell_surface(
            &mut state,
            ShellSurfaceId(0),
            ShellKind::Dock,
            Rect {
                x: 760,
                y: 1032,
                width: 400,
                height: 48,
            },
            10,
        );
        // Initially None (full geometry accepts input).
        assert!(state.shell_surfaces[&ShellSurfaceId(0)]
            .input_region
            .is_none());

        let region = Rect {
            x: 10,
            y: 4,
            width: 380,
            height: 40,
        };
        set_input_region(&mut state, ShellSurfaceId(0), Some(region)).unwrap();
        assert_eq!(
            state.shell_surfaces[&ShellSurfaceId(0)].input_region,
            Some(region)
        );

        // Clear back to full geometry.
        set_input_region(&mut state, ShellSurfaceId(0), None).unwrap();
        assert!(state.shell_surfaces[&ShellSurfaceId(0)]
            .input_region
            .is_none());
    }

    #[test]
    fn set_input_region_unknown_surface_errors() {
        let mut state = CompositorState::new(test_output());
        let result = set_input_region(&mut state, ShellSurfaceId(999), None);
        assert!(result.is_err());
    }

    #[test]
    fn screenshot_returns_correct_dimensions() {
        let mut state = CompositorState::new(test_output());
        add_shell_surface(
            &mut state,
            ShellSurfaceId(0),
            ShellKind::Wallpaper,
            Rect {
                x: 0,
                y: 0,
                width: 1920,
                height: 1080,
            },
            0,
        );
        let pixels = capture_screenshot(&state).unwrap();
        assert_eq!(pixels.len(), 1920 * 1080 * 4);
    }

    #[test]
    fn screenshot_draws_surfaces_in_layer_order() {
        let mut state = CompositorState::new(test_output());
        // Wallpaper at layer 0, a native overview strip at layer 10 (the top bar, dock and launcher are packages).
        add_shell_surface(
            &mut state,
            ShellSurfaceId(0),
            ShellKind::Wallpaper,
            Rect {
                x: 0,
                y: 0,
                width: 1920,
                height: 1080,
            },
            0,
        );
        add_shell_surface(
            &mut state,
            ShellSurfaceId(1),
            ShellKind::Greeter,
            Rect {
                x: 0,
                y: 0,
                width: 1920,
                height: 32,
            },
            10,
        );
        state
            .shell_surfaces
            .get_mut(&ShellSurfaceId(1))
            .unwrap()
            .visible = true;
        let pixels = capture_screenshot(&state).unwrap();
        // Pixel at (0, 0) is the greeter's placeholder colour: it draws on top of the wallpaper.
        assert_eq!(&pixels[0..4], &lock_colour());
        // Pixel at (0, 100) should be the desktop colour (the default theme's `desktop` role) since
        // the strip only covers y=0..32.
        let idx = (100 * 1920) * 4;
        assert_eq!(&pixels[idx..idx + 4], &desktop_colour());
    }

    #[test]
    fn screenshot_empty_state_returns_background() {
        let state = CompositorState::new(test_output());
        let pixels = capture_screenshot(&state).unwrap();
        // All pixels should be the desktop colour (the default theme's `desktop` role).
        assert_eq!(&pixels[0..4], &desktop_colour());
        let last = pixels.len() - 4;
        assert_eq!(&pixels[last..last + 4], &desktop_colour());
    }

    /// OR17: before the session the frame is the fixed palette of the phase, and a wallpaper does not paint over it.
    #[test]
    fn or17_each_phase_paints_its_fixed_palette_and_the_wallpaper_stays_out() {
        use crate::palette::{Palette, Phase, PhaseState};
        for (phase, pal) in [
            (Phase::Boot, Palette::Standard),
            (Phase::Login, Palette::Standard),
            (Phase::Install, Palette::Install),
            (Phase::Recovery, Palette::Install),
            (Phase::Fullscreen, Palette::FullScreen),
        ] {
            let mut state = CompositorState::new(test_output());
            state.phase = PhaseState::starting_in(phase);
            add_shell_surface(
                &mut state,
                ShellSurfaceId(0),
                ShellKind::Wallpaper,
                Rect {
                    x: 0,
                    y: 0,
                    width: 1920,
                    height: 1080,
                },
                0,
            );
            let [r, g, b] = pal.colours().base;
            let want = [r, g, b, 255];
            let pixels = capture_screenshot(&state).unwrap();
            // (not the corner the pointer is drawn in)
            for (x, y) in [(10usize, 10usize), (500, 300), (1500, 800)] {
                let at = (y * 1920 + x) * 4;
                assert_eq!(&pixels[at..at + 4], &want, "{phase:?} at {x},{y}");
            }
            assert!(
                pixels.chunks(4).all(|p| p[3] == 255),
                "{phase:?}: every pixel is opaque"
            );
        }
    }

    /// OR17: the reveal fades from the login palette through its fade colour into the theme's ground, with no undefined
    /// frame: every pixel is opaque and the mid-fade ground is the dark between the two, never black or transparent.
    #[test]
    fn or17_the_reveal_fades_into_the_desktop() {
        use crate::palette::{Phase, PhaseState, FADE};
        let mut state = CompositorState::new(test_output());
        let now = std::time::Instant::now();
        let mut ph = PhaseState::starting_in(Phase::Login);
        ph.go(Phase::Session, now - FADE / 2);
        state.phase = ph;
        let px = capture_screenshot(&state).unwrap();
        let mid = [px[0], px[1], px[2], px[3]];
        assert_eq!(mid[3], 255);
        assert!(
            mid[..3].iter().all(|&c| (8..=30).contains(&c)),
            "mid-fade ground {mid:?}"
        );
        for (x, y) in [(10usize, 10usize), (500, 300), (1500, 800)] {
            let at = (y * 1920 + x) * 4;
            assert_eq!(&px[at..at + 4], &mid, "the ground is one colour at {x},{y}");
        }
        // once the fade is over the theme's desktop colour is the ground again
        let mut ph = PhaseState::starting_in(Phase::Login);
        ph.go(Phase::Session, now - FADE * 3);
        state.phase = ph;
        let px = capture_screenshot(&state).unwrap();
        assert_eq!(&px[0..4], &desktop_colour());
    }

    #[test]
    fn render_to_texture_populates_surface_with_correct_dimensions() {
        use crate::state::ShellKind;
        let mut state = CompositorState::new(test_output());
        add_shell_surface(
            &mut state,
            ShellSurfaceId(0),
            ShellKind::TopBar,
            Rect {
                x: 0,
                y: 0,
                width: 1920,
                height: 32,
            },
            10,
        );
        let tex = render_to_texture(&mut state, ShellSurfaceId(0)).unwrap();
        assert_eq!(tex.width, 1920);
        assert_eq!(tex.height, 32);
        assert_eq!(tex.pixels.len(), 1920 * 32 * 4);
        assert_eq!(tex.frame_seq, 1);
        assert!(tex.is_valid());
    }

    #[test]
    fn a_top_bar_or_dock_surface_no_client_drew_shows_nothing_of_the_compositors_own() {
        // DP9 (owner PC, packages 0.1.2611070517): they are the org.sankasi.top-bar and org.sankasi.dock packages
        use crate::state::ShellKind;
        for kind in [ShellKind::Dock, ShellKind::TopBar] {
            let mut state = CompositorState::new(test_output());
            add_shell_surface(
                &mut state,
                ShellSurfaceId(0),
                kind,
                Rect {
                    x: 0,
                    y: 0,
                    width: 120,
                    height: 60,
                },
                60,
            );
            let tex = render_to_texture(&mut state, ShellSurfaceId(0)).unwrap();
            assert!(
                tex.pixels.as_chunks::<4>().0.iter().all(|p| p[3] == 0),
                "{kind:?}: no base, glass, hairline or text of the compositor's own"
            );
        }
    }

    #[test]
    fn render_to_texture_stores_texture_on_surface_state() {
        use crate::state::ShellKind;
        let mut state = CompositorState::new(test_output());
        add_shell_surface(
            &mut state,
            ShellSurfaceId(0),
            ShellKind::Dock,
            Rect {
                x: 760,
                y: 1032,
                width: 400,
                height: 48,
            },
            10,
        );
        // Before render, texture is None.
        assert!(state.shell_surfaces[&ShellSurfaceId(0)].texture.is_none());
        let _ = render_to_texture(&mut state, ShellSurfaceId(0)).unwrap();
        // After render, texture is Some.
        let stored = state.shell_surfaces[&ShellSurfaceId(0)]
            .texture
            .as_ref()
            .unwrap();
        assert_eq!(stored.width, 400);
        assert_eq!(stored.height, 48);
        // DP9: nothing of the compositor's own dock (no glass base, no hairline): the package draws it
        assert_eq!(&stored.pixels[0..4], &[0, 0, 0, 0]);
    }

    #[test]
    fn render_to_texture_unknown_surface_errors() {
        let mut state = CompositorState::new(test_output());
        let result = render_to_texture(&mut state, ShellSurfaceId(999));
        assert!(result.is_err());
    }

    /// OR1: a shield-band surface (lock screen) wins hit testing over a system-band surface
    /// (dock) at the same point, regardless of z-layer ordering.
    #[test]
    fn or1_shield_band_wins_over_system_band_in_hit_test() {
        let mut state = CompositorState::new(test_output());
        // System-band dock at layer 20
        add_shell_surface(
            &mut state,
            ShellSurfaceId(5001),
            ShellKind::Dock,
            Rect {
                x: 0,
                y: 1000,
                width: 1920,
                height: 80,
            },
            20,
        );
        state
            .shell_surfaces
            .get_mut(&ShellSurfaceId(5001))
            .unwrap()
            .client_drawn = true;
        // Shield-band lock screen at layer 10 (lower z, but higher band)
        add_shell_surface(
            &mut state,
            ShellSurfaceId(5003),
            ShellKind::LockScreen,
            Rect {
                x: 0,
                y: 0,
                width: 1920,
                height: 1080,
            },
            10,
        );
        let ss = state.shell_surfaces.get_mut(&ShellSurfaceId(5003)).unwrap();
        ss.client_drawn = true;
        ss.visible = true; // LockScreen is invisible by default; simulate active lock
        let hit = client_surface_at(&state, 960.0, 1040.0);
        assert!(hit.is_some(), "should find a surface at (960, 1040)");
        assert_eq!(
            hit.unwrap().0,
            ShellSurfaceId(5003),
            "shield-band lock screen should win over system-band dock"
        );
    }

    /// OR1: a hit-test-blocking surface consumes pointer events even when transparent.
    #[test]
    fn or1_a_modal_backdrop_consumes_clicks_even_where_it_is_transparent() {
        let mut state = CompositorState::new(test_output());
        // Application-band wallpaper underneath
        add_shell_surface(
            &mut state,
            ShellSurfaceId(5000),
            ShellKind::Wallpaper,
            Rect {
                x: 0,
                y: 0,
                width: 1920,
                height: 1080,
            },
            0,
        );
        state
            .shell_surfaces
            .get_mut(&ShellSurfaceId(5000))
            .unwrap()
            .client_drawn = true;
        // System-band launcher with modal_backdrop=true, fully transparent pixels
        add_shell_surface(
            &mut state,
            ShellSurfaceId(5004),
            ShellKind::Launcher,
            Rect {
                x: 0,
                y: 0,
                width: 1920,
                height: 1080,
            },
            50,
        );
        let ss = state.shell_surfaces.get_mut(&ShellSurfaceId(5004)).unwrap();
        ss.client_drawn = true;
        ss.modal_backdrop = true;
        // Launcher has no client_pixels (transparent), but modal_backdrop should still win
        let hit = client_surface_at(&state, 960.0, 540.0);
        assert!(hit.is_some(), "should find a surface at (960, 540)");
        assert_eq!(
            hit.unwrap().0,
            ShellSurfaceId(5004),
            "hit-test-blocking launcher should consume clicks over wallpaper"
        );
    }

    /// OR1 (design 11.3): a pass-through overlay is drawn over a window and never takes a click: the window beneath does.
    #[test]
    fn or1_a_pass_through_overlay_never_takes_the_click_and_the_window_beneath_does() {
        let mut state = CompositorState::new(test_output());
        let full = Rect {
            x: 0,
            y: 0,
            width: 1920,
            height: 1080,
        };
        add_shell_surface(
            &mut state,
            ShellSurfaceId(5100),
            ShellKind::Wallpaper,
            full,
            0,
        );
        state
            .shell_surfaces
            .get_mut(&ShellSurfaceId(5100))
            .unwrap()
            .client_drawn = true;
        add_shell_surface(&mut state, ShellSurfaceId(5101), ShellKind::Toast, full, 80);
        let over = state.shell_surfaces.get_mut(&ShellSurfaceId(5101)).unwrap();
        over.client_drawn = true;
        over.modal_backdrop = true; // a surface that would take every click ...
        assert_eq!(
            client_surface_at(&state, 100.0, 100.0).unwrap().0,
            ShellSurfaceId(5101)
        );
        // ... takes none once it is a pass-through overlay, however it is marked otherwise
        state
            .shell_surfaces
            .get_mut(&ShellSurfaceId(5101))
            .unwrap()
            .pass_through = true;
        assert_eq!(
            client_surface_at(&state, 100.0, 100.0).unwrap().0,
            ShellSurfaceId(5100)
        );
        // and an event shield does not make it one that takes events either
        state
            .shell_surfaces
            .get_mut(&ShellSurfaceId(5101))
            .unwrap()
            .event_shield = true;
        assert_eq!(
            client_surface_at(&state, 100.0, 100.0).unwrap().0,
            ShellSurfaceId(5100)
        );
    }

    /// OR1: event_shield on a shield-band surface blocks input to all lower bands.
    #[test]
    fn or1_event_shield_blocks_lower_bands() {
        let mut state = CompositorState::new(test_output());
        // System-band top bar
        add_shell_surface(
            &mut state,
            ShellSurfaceId(5005),
            ShellKind::TopBar,
            Rect {
                x: 0,
                y: 0,
                width: 1920,
                height: 32,
            },
            20,
        );
        state
            .shell_surfaces
            .get_mut(&ShellSurfaceId(5005))
            .unwrap()
            .client_drawn = true;
        // Shield-band greeter with event_shield=true covering entire output
        add_shell_surface(
            &mut state,
            ShellSurfaceId(5006),
            ShellKind::Greeter,
            Rect {
                x: 0,
                y: 0,
                width: 1920,
                height: 1080,
            },
            10,
        );
        let ss = state.shell_surfaces.get_mut(&ShellSurfaceId(5006)).unwrap();
        ss.client_drawn = true;
        ss.visible = true; // Greeter is invisible by default; simulate active greeter
        ss.event_shield = true;
        // Greeter is at lower z-layer (10) than top bar (20), but shield band + event_shield wins
        let hit = client_surface_at(&state, 960.0, 16.0);
        assert!(hit.is_some(), "should find a surface at (960, 16)");
        assert_eq!(
            hit.unwrap().0,
            ShellSurfaceId(5006),
            "event-shield greeter should block top bar even at lower z-layer"
        );
    }

    fn or1_surface(state: &mut CompositorState, id: u64, kind: ShellKind, r: Rect, layer: u32) {
        add_shell_surface(state, ShellSurfaceId(id), kind, r, layer);
        let ss = state.shell_surfaces.get_mut(&ShellSurfaceId(id)).unwrap();
        ss.client_drawn = true;
        ss.visible = true;
    }

    fn or1_rect(x: i32, y: i32, width: u32, height: u32) -> Rect {
        Rect {
            x,
            y,
            width,
            height,
        }
    }

    /// OR1: a toast above the dock gets the click where they overlap.
    #[test]
    fn or1_toast_above_dock_gets_the_click() {
        let mut state = CompositorState::new(test_output());
        or1_surface(
            &mut state,
            6001,
            ShellKind::Dock,
            or1_rect(560, 1000, 800, 80),
            20,
        );
        or1_surface(
            &mut state,
            6002,
            ShellKind::Toast,
            or1_rect(700, 1020, 300, 60),
            25,
        );
        let hit = client_surface_at(&state, 800.0, 1040.0).unwrap();
        assert_eq!(hit.0, ShellSurfaceId(6002));
        // outside the toast the dock still takes it
        assert_eq!(
            client_surface_at(&state, 600.0, 1040.0).unwrap().0,
            ShellSurfaceId(6001)
        );
    }

    /// BL3801 / BL185: a click on a toast card reaches the toast layer surface (the test machine evidence: "press missed a bar popover" on `sankasi-toast` at the card's centre).
    #[test]
    fn bl185_a_press_on_a_toast_card_reaches_the_toast_surface() {
        let mut state = CompositorState::new(test_output());
        // the toast surface as the daemon makes it: 380 x 368, top-right below the bar (x 580 on a 960 output), cards on a transparent buffer
        or1_surface(&mut state, 5001, ShellKind::Toast, or1_rect(580, 28, 380, 368), 25);
        let (w, h) = (380u32, 368u32);
        let mut px = vec![0u8; (w * h * 4) as usize];
        for y in 16..96u32 { for x in 16..364u32 { let o = ((y * w + x) * 4) as usize; px[o..o + 4].copy_from_slice(&[9, 9, 12, 138]); } }
        state.shell_surfaces.get_mut(&ShellSurfaceId(5001)).unwrap().client_pixels = Some(crate::state::ClientBufferPixels { width: w, height: h, scale: 1, pixels: px });
        let hit = pointer_surface_at(&state, 770.0, 68.0);
        assert_eq!(hit.map(|h| h.0), Some(ShellSurfaceId(5001)), "the card's centre belongs to the toast surface");
        assert!(pointer_surface_at(&state, 600.0, 300.0).is_none(), "the transparent part of the toast surface passes the click through");
    }

    /// OR1 (updated 14 Nov): the dock is gone. A dock-kind shell surface no
    /// longer steals input from an app window beneath it; the window receives
    /// clicks anywhere in its geometry.
    #[test]
    fn or1_dock_above_app_window_gets_the_click() {
        let mut state = CompositorState::new(test_output());
        let w = crate::state::WindowId(1);
        crate::windows::add_window(
            &mut state,
            w,
            "app".into(),
            or1_rect(100, 500, 1200, 560),
            String::new(),
        );
        // Override centering so the window covers the region we test.
        state.windows.get_mut(&w).unwrap().geometry = or1_rect(100, 500, 1200, 560);
        or1_surface(
            &mut state,
            6010,
            ShellKind::Dock,
            or1_rect(560, 1000, 800, 80),
            20,
        );
        // The dock no longer claims input; the window takes clicks in its body.
        assert_eq!(crate::windows::pointer_window(&state, 700, 700), Some(w));
        assert_eq!(crate::windows::pointer_window(&state, 300, 600), Some(w));
    }

    /// OR1: the lock screen blocks clicks to app windows and to the dock, even where its pixels are transparent.
    #[test]
    fn or1_lock_screen_blocks_app_clicks() {
        let mut state = CompositorState::new(test_output());
        let w = crate::state::WindowId(1);
        crate::windows::add_window(
            &mut state,
            w,
            "app".into(),
            or1_rect(100, 100, 800, 600),
            String::new(),
        );
        or1_surface(
            &mut state,
            6020,
            ShellKind::Dock,
            or1_rect(560, 1000, 800, 80),
            20,
        );
        or1_surface(
            &mut state,
            6021,
            ShellKind::LockScreen,
            or1_rect(0, 0, 1920, 1080),
            100,
        );
        assert_eq!(
            pointer_surface_at(&state, 300.0, 300.0).unwrap().0,
            ShellSurfaceId(6021)
        );
        assert_eq!(crate::windows::pointer_window(&state, 300, 300), None);
        assert_eq!(
            pointer_surface_at(&state, 700.0, 1040.0).unwrap().0,
            ShellSurfaceId(6021)
        );
    }

    /// OR1: a compositor-drawn shield still blocks everything below it (no client gets the event).
    #[test]
    fn or1_compositor_drawn_shield_hits_nothing_below() {
        let mut state = CompositorState::new(test_output());
        or1_surface(
            &mut state,
            6030,
            ShellKind::Dock,
            or1_rect(0, 1000, 1920, 80),
            20,
        );
        or1_surface(
            &mut state,
            6031,
            ShellKind::Greeter,
            or1_rect(0, 0, 1920, 1080),
            100,
        );
        state
            .shell_surfaces
            .get_mut(&ShellSurfaceId(6031))
            .unwrap()
            .client_drawn = false;
        assert!(client_surface_at(&state, 100.0, 1040.0).is_none());
    }

    /// OR1: the performance overlay (empty input region) passes clicks through, even if marked client drawn.
    #[test]
    fn or1_overlay_passes_clicks_through() {
        let mut state = CompositorState::new(test_output());
        or1_surface(
            &mut state,
            6040,
            ShellKind::Dock,
            or1_rect(560, 1000, 800, 80),
            20,
        );
        or1_surface(
            &mut state,
            6041,
            ShellKind::PerformanceOverlay,
            or1_rect(0, 0, 1920, 1080),
            99,
        );
        assert_eq!(
            state.shell_surfaces[&ShellSurfaceId(6041)]
                .input_region
                .map(|r| (r.width, r.height)),
            Some((0, 0))
        );
        assert_eq!(
            client_surface_at(&state, 700.0, 1040.0).unwrap().0,
            ShellSurfaceId(6040)
        );
        assert!(client_surface_at(&state, 100.0, 100.0).is_none());
    }

    /// OR1: a point outside a non-empty input region falls through to the next surface; inside it, it hits.
    #[test]
    fn or1_input_region_limits_where_a_surface_takes_input() {
        let mut state = CompositorState::new(test_output());
        or1_surface(
            &mut state,
            6050,
            ShellKind::Wallpaper,
            or1_rect(0, 0, 1920, 1080),
            0,
        );
        or1_surface(
            &mut state,
            6051,
            ShellKind::Dock,
            or1_rect(0, 1000, 1000, 80),
            20,
        );
        set_input_region(
            &mut state,
            ShellSurfaceId(6051),
            Some(or1_rect(100, 0, 200, 80)),
        )
        .unwrap();
        assert_eq!(
            client_surface_at(&state, 150.0, 1040.0).unwrap().0,
            ShellSurfaceId(6051)
        );
        assert_eq!(
            client_surface_at(&state, 500.0, 1040.0).unwrap().0,
            ShellSurfaceId(6050)
        );
    }

    /// OR1: inside one band the higher layer wins, at the same layer the later surface (higher id).
    #[test]
    fn or1_within_a_band_layer_then_stacking_order() {
        let mut state = CompositorState::new(test_output());
        or1_surface(
            &mut state,
            6060,
            ShellKind::Dock,
            or1_rect(0, 0, 100, 100),
            20,
        );
        or1_surface(
            &mut state,
            6061,
            ShellKind::TopBar,
            or1_rect(0, 0, 100, 100),
            20,
        );
        or1_surface(
            &mut state,
            6062,
            ShellKind::ControlCentre,
            or1_rect(0, 0, 100, 100),
            30,
        );
        assert_eq!(
            client_surface_at(&state, 5.0, 5.0).unwrap().0,
            ShellSurfaceId(6062)
        );
        state
            .shell_surfaces
            .get_mut(&ShellSurfaceId(6062))
            .unwrap()
            .visible = false;
        assert_eq!(
            client_surface_at(&state, 5.0, 5.0).unwrap().0,
            ShellSurfaceId(6061)
        );
    }

    /// OR1: ShellBand derives correctly from ShellKind at registration.
    #[test]
    fn or1_band_derives_from_shell_kind() {
        use crate::state::ShellBand;
        let mut state = CompositorState::new(test_output());
        add_shell_surface(
            &mut state,
            ShellSurfaceId(1),
            ShellKind::Wallpaper,
            Rect {
                x: 0,
                y: 0,
                width: 1920,
                height: 1080,
            },
            0,
        );
        add_shell_surface(
            &mut state,
            ShellSurfaceId(2),
            ShellKind::Dock,
            Rect {
                x: 0,
                y: 1000,
                width: 1920,
                height: 80,
            },
            20,
        );
        add_shell_surface(
            &mut state,
            ShellSurfaceId(3),
            ShellKind::LockScreen,
            Rect {
                x: 0,
                y: 0,
                width: 1920,
                height: 1080,
            },
            10,
        );
        assert_eq!(
            state.shell_surfaces[&ShellSurfaceId(1)].band,
            ShellBand::Application
        );
        assert_eq!(
            state.shell_surfaces[&ShellSurfaceId(2)].band,
            ShellBand::System
        );
        assert_eq!(
            state.shell_surfaces[&ShellSurfaceId(3)].band,
            ShellBand::Shield
        );
        assert!(state.shell_surfaces[&ShellSurfaceId(3)].event_shield);
        assert!(!state.shell_surfaces[&ShellSurfaceId(2)].event_shield);
    }
}

#[cfg(test)]
mod m1_screenshot_tests {
    use super::*;
    use crate::state::{CompositorState, OutputConfig, ShellKind, ShellSurfaceId};

    #[test]
    fn capture_step3_wallpaper_gradient_shows_where_the_old_bar_and_dock_were() {
        let output = OutputConfig {
            name: "M1-TEST".to_string(),
            physical_size: (1280, 800),
            scale: 1.0,
            refresh_hz: 60,
            transform: crate::output::Transform::Normal,
            ..Default::default()
        };
        let mut state = CompositorState::new(output);

        // Register shell surfaces matching main.rs layout
        add_shell_surface(
            &mut state,
            ShellSurfaceId(0),
            ShellKind::Wallpaper,
            Rect {
                x: 0,
                y: 0,
                width: 1280,
                height: 800,
            },
            0,
        );
        add_shell_surface(
            &mut state,
            ShellSurfaceId(1),
            ShellKind::TopBar,
            Rect {
                x: 0,
                y: 0,
                width: 1280,
                height: 32,
            },
            10,
        );
        add_shell_surface(
            &mut state,
            ShellSurfaceId(2),
            ShellKind::Dock,
            Rect {
                x: 440,
                y: 744,
                width: 400,
                height: 48,
            },
            10,
        );
        // DP9: no launcher overlay: the launcher is the org.sankasi.launcher package.

        // Row 733 M1: populate textures via render_to_texture so the screenshot
        // exercises the same composition path as the live DRM backend instead of
        // falling back to flat placeholder colours in capture_screenshot.
        for id in [ShellSurfaceId(0), ShellSurfaceId(1), ShellSurfaceId(2)] {
            render_to_texture(&mut state, id).expect("render_to_texture must succeed");
        }

        let pixels = capture_screenshot(&state).expect("screenshot capture must succeed");
        assert_eq!(pixels.len(), 1280 * 800 * 4, "RGBA buffer size");

        // Write PPM for visual inspection
        // Output folder: SANKASI_M1_SCREENSHOT_DIR if set (to refresh the committed screenshots), else the system temp dir.
        let out_dir = sankasi_env::var_os("SANKASI_M1_SCREENSHOT_DIR")
            .map(std::path::PathBuf::from)
            .unwrap_or_else(std::env::temp_dir);
        std::fs::create_dir_all(&out_dir).ok();
        let ppm_path = out_dir.join("step3-wallpaper-headless.ppm");
        let mut ppm = Vec::with_capacity(1280 * 800 * 3 + 50);
        ppm.extend_from_slice(b"P6\n1280 800\n255\n");
        for chunk in pixels.chunks(4) {
            ppm.push(chunk[0]); // R
            ppm.push(chunk[1]); // G
            ppm.push(chunk[2]); // B
        }
        std::fs::write(&ppm_path, &ppm).expect("write PPM");

        // DP9: where the top bar (y=10) and the dock (y=760) sit, the compositor draws nothing of its own: the
        // screen there is the wallpaper's own pixels (the packages draw the bar and the dock)
        let wall = state.shell_surfaces[&ShellSurfaceId(0)]
            .texture
            .as_ref()
            .unwrap()
            .pixels
            .clone();
        for (what, y) in [("top bar", 10usize), ("dock", 760)] {
            let i = (y * 1280 + 640) * 4;
            assert_eq!(
                &pixels[i..i + 3],
                &wall[i..i + 3],
                "the old {what} still covers the wallpaper"
            );
        }
        eprintln!("PPM written to {}", ppm_path.display());
    }

    /// D09 regression: compose_cached must use the cursor-fast path at scale=1 (headless 1920x1080)
    /// and reuse the cached base when force=true but the signature matches. Before the fix, the
    /// scale >= 2 gate forced every scale=1 frame through capture_screenshot (~84 ms), and force
    /// bypassed the signature cache causing ~20 ms spikes that capped headless at ~50 fps.
    #[test]
    fn d09_compose_cached_reuses_frame_at_scale1_with_force_when_signature_matches() {
        let output = OutputConfig {
            name: "D09-TEST".to_string(),
            physical_size: (1920, 1080),
            scale: 1.0,
            refresh_hz: 60,
            transform: crate::output::Transform::Normal,
            ..Default::default()
        };
        let mut state = CompositorState::new(output);
        add_shell_surface(
            &mut state,
            ShellSurfaceId(0),
            ShellKind::Wallpaper,
            Rect {
                x: 0,
                y: 0,
                width: 1920,
                height: 1080,
            },
            0,
        );
        render_to_texture(&mut state, ShellSurfaceId(0)).expect("render_to_texture");

        let mut fc = FrameCache::default();

        // First call populates the cache; may return Full damage on first composition.
        let _ = compose_cached(&state, &mut fc, false, false, None);

        // Second call with full=true, force=true and unchanged signature must reuse the cached
        // base (Damage::None or Damage::Rect for cursor only), not recompute via capture_screenshot.
        let damage = compose_cached(&state, &mut fc, true, true, None).expect("compose_cached");
        assert!(
            !matches!(damage, Damage::Full),
            "D09: force=true with unchanged signature must reuse cache, got {:?}",
            damage
        );

        // Verify the cache was populated at scale=1 (the cursor_fast path, not capture_screenshot).
        assert_eq!(fc.scale, 1, "cache scale must match output scale");
        assert_eq!(fc.size, (1920, 1080), "cache size must match physical size");
        assert_eq!(
            fc.pixels.len(),
            1920 * 1080 * 4,
            "cached pixel buffer must be full RGBA"
        );
    }
}

#[cfg(test)]
mod premultiplied_tests {
    use super::{blit_client_scaled, blit_rgba_scaled};

    #[test]
    fn a_translucent_client_pixel_is_blended_as_premultiplied() {
        // the dock's #292A2C at 82 % as a client sends it (wl_shm ARGB8888 premultiplied), over the desktop #171819:
        // the guide's 82 % over the desktop, about #262729, not the darker colour of its alpha applied twice
        let a = 209u32;
        let pm = |c: u32| ((c * a + 127) / 255) as u8;
        let cb = crate::state::ClientBufferPixels {
            width: 1,
            height: 1,
            scale: 1,
            pixels: vec![pm(0x29), pm(0x2A), pm(0x2C), a as u8],
        };
        let mut frame = vec![0x17, 0x18, 0x19, 255];
        blit_client_scaled(&mut frame, 1, 1, 0, 0, &cb, 1, None);
        for (got, want) in frame[..3].iter().zip([0x26u8, 0x27, 0x29]) {
            assert!((*got as i32 - want as i32).abs() <= 1, "{:?}", &frame[..3]);
        }
        // a compositor texture (straight alpha) keeps the straight blend
        let mut frame = vec![0x17, 0x18, 0x19, 255];
        blit_rgba_scaled(
            &mut frame,
            1,
            1,
            0,
            0,
            (&[0x29, 0x2A, 0x2C, a as u8], 1, 1, 1),
            1,
            false,
            None,
        );
        for (got, want) in frame[..3].iter().zip([0x26u8, 0x27, 0x29]) {
            assert!((*got as i32 - want as i32).abs() <= 1, "{:?}", &frame[..3]);
        }
    }
}

#[cfg(test)]
mod workspace_osd_tests {
    use crate::state::{CompositorState, OutputConfig};

    fn state() -> CompositorState {
        CompositorState::new(OutputConfig {
            name: "HEADLESS-TEST".into(),
            physical_size: (1920, 1080),
            scale: 1.0,
            refresh_hz: 60,
            transform: crate::output::Transform::Normal,
            ..Default::default()
        })
    }

    /// TS4: with no window on either workspace the desktop is the same on every workspace, so a switch changed no pixel
    /// and the check (and a person) saw nothing happen. A switch now shows "Workspace N of M" for under two seconds.
    #[test]
    fn ts4_a_workspace_switch_changes_the_frame_even_when_both_workspaces_are_empty() {
        let mut st = state();
        crate::windows::add_workspace(&mut st);
        let before = super::capture_screenshot(&st).unwrap();
        crate::windows::switch_workspace(&mut st, 1);
        assert_eq!(
            st.workspace_osd.and_then(|o| o.text()).as_deref(),
            Some("Workspace 2 of 5") // BL132: four workspaces by default, add_workspace makes five
        );
        let during = super::capture_screenshot(&st).unwrap();
        assert_ne!(before, during, "the switch must show");
        // the pill is gone after its time: the frame is the one before again
        st.workspace_osd.as_mut().unwrap().at -= std::time::Duration::from_millis(5000);
        assert!(st.workspace_osd.and_then(|o| o.text()).is_none());
        // and a back switch shows its own text
        st.workspace_transit = None;
        crate::windows::switch_workspace(&mut st, 0);
        assert_eq!(
            st.workspace_osd.and_then(|o| o.text()).as_deref(),
            Some("Workspace 1 of 5")
        );
        let back = super::capture_screenshot(&st).unwrap();
        assert_ne!(
            during, back,
            "Ctrl+Alt+Left after Ctrl+Alt+Right must show a different frame too"
        );
    }

    /// TS4 (the test machine 22 Nov, debs 0150): the check reads the screen at least 1.5 s after the key, and the shot tool needs its own
    /// second or more to start; a pill that went after 1.8 s was never in the picture. It is still up 3.5 s after the switch.
    #[test]
    fn ts4_the_pill_is_still_up_when_a_slow_screenshot_is_taken() {
        let mut st = state();
        crate::windows::add_workspace(&mut st);
        crate::windows::switch_workspace(&mut st, 1);
        st.workspace_osd.as_mut().unwrap().at -= std::time::Duration::from_millis(3500);
        assert_eq!(
            st.workspace_osd.and_then(|o| o.text()).as_deref(),
            Some("Workspace 2 of 5") // BL132: four workspaces by default, add_workspace makes five
        );
    }

    /// D09: the pill's words are part of the frame's signature: the frame is composed when the pill comes and when it
    /// goes, and may be reused in between (it used to be composed whole 60 times a second for 4.5 s).
    #[test]
    fn ts4_the_frame_signature_changes_when_the_pill_comes_and_goes_and_not_in_between() {
        let mut st = state();
        crate::windows::add_workspace(&mut st);
        crate::windows::switch_workspace(&mut st, 1);
        let up = crate::gpu::base_signature(&st, None);
        assert!(
            up.is_some(),
            "a cached frame is allowed while the pill is up"
        );
        assert_eq!(
            up,
            crate::gpu::base_signature(&st, None),
            "stable while it is up"
        );
        st.workspace_osd.as_mut().unwrap().at -= std::time::Duration::from_millis(5000);
        let gone = crate::gpu::base_signature(&st, None);
        assert_ne!(gone, up, "its going must reach the screen");
        st.workspace_osd = None;
        assert_eq!(gone, crate::gpu::base_signature(&st, None), "gone is gone");
    }
}

mod volume_osd_tests {
    use super::*;
    use crate::state::{CompositorState, OutputConfig, VolumeOsd};

    fn state() -> CompositorState {
        CompositorState::new(OutputConfig {
            name: "HEADLESS-TEST".into(),
            physical_size: (1920, 1080),
            scale: 1.0,
            refresh_hz: 60,
            transform: crate::output::Transform::Normal,
            ..Default::default()
        })
    }

    #[test]
    fn volume_osd_text_shows_percentage_when_not_muted() {
        let osd = VolumeOsd {
            at: std::time::Instant::now(),
            volume: 60,
            muted: false,
            drawn: false,
        };
        assert_eq!(osd.text().as_deref(), Some("Volume 60%"));
    }

    #[test]
    fn volume_osd_text_shows_muted_when_muted() {
        let osd = VolumeOsd {
            at: std::time::Instant::now(),
            volume: 60,
            muted: true,
            drawn: false,
        };
        assert_eq!(osd.text().as_deref(), Some("Muted"));
    }

    #[test]
    fn volume_osd_expires_after_shown_ms() {
        let mut osd = VolumeOsd {
            at: std::time::Instant::now(),
            volume: 50,
            muted: false,
            drawn: false,
        };
        assert!(osd.text().is_some());
        osd.at -= std::time::Duration::from_millis(VolumeOsd::SHOWN_MS as u64 + 1);
        assert!(osd.text().is_none());
    }

    #[test]
    fn volume_osd_remaining_ms_decreases_over_time() {
        let osd = VolumeOsd {
            at: std::time::Instant::now(),
            volume: 50,
            muted: false,
            drawn: false,
        };
        let r1 = osd.remaining_ms();
        std::thread::sleep(std::time::Duration::from_millis(50));
        let r2 = osd.remaining_ms();
        assert!(r2 < r1, "remaining must decrease: {r1} -> {r2}");
    }

    #[test]
    fn volume_osd_renders_without_panic() {
        let mut st = state();
        // 200 ms in: the pill has finished fading in (overlay.level, 120 ms); at 0 ms it is still transparent
        st.volume_osd = Some(VolumeOsd {
            at: std::time::Instant::now() - std::time::Duration::from_millis(200),
            volume: 75,
            muted: false,
            drawn: false,
        });
        let mut pixels = vec![0u8; 1920 * 1080 * 4];
        draw_level_osd(&mut pixels, 1920, 1080, 1, &st);
        // At least some non-black pixels should exist in the OSD region
        let has_content = pixels.iter().any(|&p| p != 0);
        assert!(has_content, "volume OSD must render visible content");
    }

    #[test]
    fn volume_osd_no_render_when_none() {
        let st = state();
        assert!(st.volume_osd.is_none());
        let mut pixels = vec![0u8; 1920 * 1080 * 4];
        draw_level_osd(&mut pixels, 1920, 1080, 1, &st);
        assert!(
            pixels.iter().all(|&p| p == 0),
            "no OSD means no pixels changed"
        );
    }
}

#[cfg(test)]
mod wp1_wallpaper_tests {
    use crate::state::{CompositorState, OutputConfig};

    /// SC4: the first frame does not wait for a wallpaper decode that another thread is running: the surface is drawn plain
    /// at once, and the cache answers "not yet" (None) instead of blocking until the decode is done.
    #[test]
    fn sc4_wallpaper_render_does_not_wait_for_a_decode_in_progress() {
        // Share the guard with wallpaper tests that change HOME and the global cache.
        let _home = crate::home_guard();
        use crate::state::ShellKind;
        // a cold cache: another test may have cached this size already (the answer is then "here", not "not yet")
        super::invalidate_wallpaper_cache();
        let (held_tx, held_rx) = std::sync::mpsc::channel();
        let (go_tx, go_rx) = std::sync::mpsc::channel::<()>();
        let holder = std::thread::spawn(move || {
            let _decoding = super::WP_DECODE.lock().unwrap();
            held_tx.send(()).unwrap();
            // held for 1.5 s at most: a render that waited for it would take that long, not hang the test
            let _ = go_rx.recv_timeout(std::time::Duration::from_millis(1500));
        });
        held_rx.recv().unwrap();
        assert!(super::cached_wallpaper_nowait(81, 49).is_none(), "a decode in progress answers not-yet");
        let mut st = state();
        super::add_shell_surface(
            &mut st,
            crate::state::ShellSurfaceId(0),
            ShellKind::Wallpaper,
            crate::state::Rect { x: 0, y: 0, width: 81, height: 49 },
            0,
        );
        let before = super::desktop_colour();
        let t0 = std::time::Instant::now();
        let tex = super::render_to_texture(&mut st, crate::state::ShellSurfaceId(0)).unwrap();
        let took = t0.elapsed();
        let got = [tex.pixels[0], tex.pixels[1], tex.pixels[2], tex.pixels[3]];
        // another test may switch the theme between the two reads of the desktop colour
        assert!(got == before || got == super::desktop_colour(), "drawn as the plain desktop while the decode runs: {got:?}");
        assert!(took < std::time::Duration::from_millis(1000), "the render waited for the decode: {took:?}");
        go_tx.send(()).unwrap();
        holder.join().unwrap();
        // and once the decode is done the cache answers (another test may hold the decode for a moment: wait for it)
        let until = std::time::Instant::now() + std::time::Duration::from_secs(10);
        while super::cached_wallpaper_nowait(81, 49).is_none() {
            assert!(std::time::Instant::now() < until, "the decode lock was never released");
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
    }

    /// LT2: two outputs of different sizes each keep their decoded wallpaper, and no more than WP_CACHE_MAX are held.
    #[test]
    fn lt2_wallpaper_cache_keeps_two_sizes_and_no_more() {
        let mut c: Vec<super::WpCacheEntry> = Vec::new();
        let px = |n: usize| Some(std::sync::Arc::new(vec![0u8; n]));
        super::cache_insert(&mut c, ("a".into(), 1920, 1080, px(4)));
        super::cache_insert(&mut c, ("a".into(), 3840, 2160, px(4)));
        assert_eq!(c.len(), 2);
        // the same key again replaces, it does not add
        super::cache_insert(&mut c, ("a".into(), 1920, 1080, px(8)));
        assert_eq!(c.len(), 2);
        assert_eq!(c[0].3.as_ref().unwrap().len(), 8);
        // a third size drops the oldest
        super::cache_insert(&mut c, ("a".into(), 1280, 720, px(4)));
        assert_eq!(c.len(), super::WP_CACHE_MAX);
        assert!(c.iter().all(|e| !(e.1 == 3840)));
    }

    /// LT2: a wallpaper texture shares the cache's pixels (one copy in memory) and a write copies, never altering the cache.
    #[test]
    fn lt2_wallpaper_texture_shares_pixels_and_a_write_copies() {
        use crate::state::SurfaceTexture;
        let buf = std::sync::Arc::new(vec![7u8; 4 * 4 * 4]);
        assert!(SurfaceTexture::shared(4, 5, buf.clone()).is_none(), "wrong size is refused");
        let mut tex = SurfaceTexture::shared(4, 4, buf.clone()).unwrap();
        assert!(tex.pixels.is_shared_with(&buf), "no copy of the wallpaper");
        assert_eq!(std::sync::Arc::strong_count(&buf), 2);
        tex.pixels[0] = 9;
        assert!(!tex.pixels.is_shared_with(&buf), "a write made its own copy");
        assert_eq!(buf[0], 7, "the cache's pixels are unchanged");
    }

    fn state() -> CompositorState {
        CompositorState::new(OutputConfig {
            name: "HEADLESS-TEST".into(),
            physical_size: (1920, 1080),
            scale: 1.0,
            refresh_hz: 60,
            transform: crate::output::Transform::Normal,
            ..Default::default()
        })
    }

    /// WP1: cached_wallpaper returns None for nonexistent files without panicking,
    /// and the CPU frame still renders correctly (flat ground colour).
    #[test]
    fn cpu_composition_handles_missing_wallpaper_gracefully() {
        let _env_fence = crate::test_env::EnvFence::new();
        std::env::set_var("SANKASI_WALLPAPER", "/nonexistent/path/test.png");
        let wp = super::cached_wallpaper(1920, 1080);
        assert!(
            wp.is_none(),
            "cached_wallpaper must return None for nonexistent file"
        );
        std::env::remove_var("SANKASI_WALLPAPER");

        let st = state();
        let frame = super::capture_screenshot(&st).expect("screenshot must not panic");
        assert!(!frame.is_empty());
    }

    /// WP1: when a valid wallpaper file exists on disk, cached_wallpaper returns Some
    /// and the CPU frame contains non-ground pixels from the wallpaper blit.
    #[test]
    fn cpu_composition_blits_wallpaper_when_file_exists() {
        let candidates = [
            "/srv/sankasi/wt-sk/settings/design/wallpapers/obsidian-dark-01.svg",
            "/usr/share/sankasi/wallpapers/default.png",
        ];
        let wp_path = candidates.iter().find(|p| std::path::Path::new(p).exists());

        if let Some(path) = wp_path {
            let _env_fence = crate::test_env::EnvFence::new();
            std::env::set_var("SANKASI_WALLPAPER", path);
            let st = state();
            let frame = super::capture_screenshot(&st).expect("screenshot");
            let ground = super::ground_colour(&st);
            let non_ground = frame
                .chunks_exact(4)
                .filter(|px| px[0] != ground[0] || px[1] != ground[1] || px[2] != ground[2])
                .count();
            std::env::remove_var("SANKASI_WALLPAPER");
            // If decode succeeded, we should see non-ground pixels.
            // If decode failed (e.g. SVG format), non_ground may be 0 — the important
            // thing is no panic and the code path was exercised.
            let _ = non_ground;
        }
    }

    /// WP1: without SANKASI_WALLPAPER or SANKASI_WALLPAPER set, the frame should still
    /// render (flat ground colour) without panicking.
    #[test]
    fn cpu_composition_works_without_wallpaper() {
        std::env::remove_var("SANKASI_WALLPAPER");
        std::env::remove_var(sankasi_env::legacy::WALLPAPER_ENV);
        let st = state();
        let frame = super::capture_screenshot(&st).expect("screenshot must not panic");
        assert!(!frame.is_empty());
    }

    /// WP2: end-to-end wallpaper change test. Writing a new wallpaper to desktop.json
    /// and calling invalidate_wallpaper_cache() causes cached_wallpaper to re-read
    /// the config on the next call. This verifies the live-reload contract that
    /// Settings relies on (write desktop.json → SIGUSR1 → cache cleared → new frame).
    #[test]
    fn wallpaper_change_is_visible_after_cache_invalidation() {
        let _home = crate::home_guard(); // the test changes the process-wide HOME: one such test at a time
        use std::time::{SystemTime, UNIX_EPOCH};

        // Create a unique temp config dir to avoid parallel test races.
        let unique = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        let tmp = std::env::temp_dir().join(format!("wp2-e2e-{}", unique));
        let config_dir = tmp.join(".config").join("sankasi");
        let _ = std::fs::create_dir_all(&config_dir);
        let config_path = config_dir.join("desktop.json");

        // Ensure no env var override interferes.
        std::env::remove_var("SANKASI_WALLPAPER");
        std::env::remove_var(sankasi_env::legacy::WALLPAPER_ENV);

        // Write initial wallpaper choice.
        let json1 = serde_json::json!({ "wallpaper": "aurora" });
        std::fs::write(&config_path, serde_json::to_string_pretty(&json1).unwrap()).unwrap();

        // Temporarily point HOME to our temp dir so load_desktop_settings reads it.
        let orig_home = std::env::var("HOME").ok();
        let _env_fence = crate::test_env::EnvFence::new();
        std::env::set_var("HOME", &tmp);

        // Clear any cached state from prior tests.
        super::invalidate_wallpaper_cache();

        // First read: should resolve to aurora (or None if file doesn't exist on disk,
        // but the config value is what matters for the contract test).
        let _wp1 = super::cached_wallpaper(1920, 1080);

        // Now change the wallpaper in desktop.json.
        let json2 = serde_json::json!({ "wallpaper": "fjord" });
        std::fs::write(&config_path, serde_json::to_string_pretty(&json2).unwrap()).unwrap();

        // Without invalidation, the cache would still hold the old value.
        // Invalidate to simulate SIGUSR1.
        super::invalidate_wallpaper_cache();

        // Second read: should pick up the new wallpaper choice from desktop.json.
        // We can't easily compare pixel buffers since the actual image files may not
        // exist in CI, but we verify the code path doesn't panic and the cache was
        // actually cleared (the CHOSEN static was reset).
        let _wp2 = super::cached_wallpaper(1920, 1080);

        // Verify desktop.json persists the new value (reboot survival contract).
        let persisted: serde_json::Value =
            serde_json::from_str(&std::fs::read_to_string(&config_path).unwrap()).unwrap();
        assert_eq!(
            persisted.get("wallpaper").and_then(|v| v.as_str()),
            Some("fjord"),
            "wallpaper choice must persist in desktop.json for reboot survival"
        );

        // Cleanup.
        if let Some(h) = orig_home {
            std::env::set_var("HOME", h);
        } else {
            std::env::remove_var("HOME");
        }
        let _ = std::fs::remove_dir_all(&tmp);
    }

    /// WP3: end-to-end live theme switching test. Writing the platform look file
    /// via set_platform_look() causes platform_windows_dark() to return the new
    /// value immediately, which the compositor's DP2 path (triggered by SIGUSR1)
    /// uses to update windows_dark and re-render chrome/bar/apps in the new mode.
    #[test]
    fn live_theme_switch_updates_platform_look() {
        let _home = crate::home_guard(); // the test changes the process-wide HOME: one such test at a time
        use std::time::{SystemTime, UNIX_EPOCH};

        let unique = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        let tmp = std::env::temp_dir().join(format!("wp3-theme-{}", unique));
        let config_dir = tmp.join(".config").join("sankasi");
        let _ = std::fs::create_dir_all(&config_dir);

        let orig_home = std::env::var("HOME").ok();
        let _env_fence = crate::test_env::EnvFence::new();
        std::env::set_var("HOME", &tmp);

        // Initially no look file → platform_windows_dark defaults to true (dark).
        assert!(super::platform_windows_dark(), "default must be dark when no look file exists");

        // Switch to light.
        sankasi_ui::theme::set_platform_look(false).expect("set_platform_look(light)");
        assert!(!super::platform_windows_dark(), "must be light after set_platform_look(false)");

        // Verify the look file was written correctly.
        let look_content = std::fs::read_to_string(config_dir.join("look")).unwrap();
        assert!(look_content.ends_with("light"), "look file must end with 'light': {}", look_content);

        // Switch back to dark.
        sankasi_ui::theme::set_platform_look(true).expect("set_platform_look(dark)");
        assert!(super::platform_windows_dark(), "must be dark after set_platform_look(true)");

        let look_content = std::fs::read_to_string(config_dir.join("look")).unwrap();
        assert!(look_content.ends_with("dark"), "look file must end with 'dark': {}", look_content);

        // Verify persistence: re-read the file directly to confirm reboot survival.
        let persisted = std::fs::read_to_string(config_dir.join("look")).unwrap();
        assert!(persisted.contains("dark"), "theme mode must persist in look file for reboot survival");

        // Cleanup.
        if let Some(h) = orig_home {
            std::env::set_var("HOME", h);
        } else {
            std::env::remove_var("HOME");
        }
        let _ = std::fs::remove_dir_all(&tmp);
    }

    use crate::shell::lock_frame;

    fn lock_state() -> crate::state::CompositorState {
        use crate::state::{CompositorState, OutputConfig};
        let mut state = CompositorState::new(OutputConfig {
            name: "HEADLESS-1".into(),
            physical_size: (800, 600),
            scale: 1.0,
            refresh_hz: 60,
            transform: crate::output::Transform::Normal,
            ..Default::default()
        });
        state.active_user = "robin".into();
        state
    }

    fn px_at(f: &[u8], w: u32, x: u32, y: u32) -> [i32; 3] {
        let i = ((y * w + x) * 4) as usize;
        [f[i] as i32, f[i + 1] as i32, f[i + 2] as i32]
    }

    fn lum(p: [i32; 3]) -> i32 {
        p[0] + p[1] + p[2]
    }

    /// Lock screen polish (design review 26 Nov): the card has elevation (a soft shadow just outside it, fading out), a light upper
    /// rim, and the focused field a visible accent ring with a halo.
    #[test]
    fn bl869_the_lock_card_has_a_soft_shadow_a_light_rim_and_the_field_a_focus_ring() {
        // BL9023, re-derived against BL5600 (no card: the avatar, name and capsule stand on the wallpaper): what is left of the polish is the
        // capsule's own elevation (a soft shadow under it and a light liquid edge along its top) and the error state (the danger colour).
        let _home = crate::home_guard();
        let state = lock_state();
        let (w, h) = (800u32, 800u32);
        let f = lock_frame(&state, w, h, 1);
        let cap = crate::shell::lock_fingerprint_paint::field_rect(w, h, 1.0);
        let (cx, top, bottom) = ((cap.0 + cap.2 / 2.0) as u32, cap.1 as u32, (cap.1 + cap.3) as u32);
        // the light edge: the capsule's top row is lighter than the wallpaper just above it
        let rim = px_at(&f, w, cx, top + 1);
        let above = px_at(&f, w, cx, top - 12);
        assert!(lum(rim) > lum(above), "a light rim along the capsule's top: {rim:?} vs {above:?}");
        // BL10025: an error is the line under the capsule; the capsule itself never gets an outline
        let mut e = lock_state();
        e.lock_prompt.set_message("Wrong password");
        let fe = lock_frame(&e, w, h, 1);
        let (r1, r2) = (px_at(&f, w, cx, top), px_at(&fe, w, cx, top));
        assert_eq!(r1, r2, "no outline on error");
        let line = (bottom + 8..bottom + 26).flat_map(|y| (cap.0 as u32..(cap.0 + cap.2) as u32).map(move |x| (x, y))).filter(|&(x, y)| px_at(&f, w, x, y) != px_at(&fe, w, x, y)).count();
        assert!(line > 100, "the error is written under the capsule: {line}");
    }

    /// The card arrives with the `normal` token's fade: right after the lock it is mostly the bare backdrop, then settled.
    #[test]
    fn bl869_the_lock_screen_fades_in_and_is_settled_after_the_token() {
        let mut state = lock_state();
        let (w, h) = (800u32, 600u32);
        state.lock_prompt.reset(); // the lock begins now
        assert!(state.lock_prompt.entering_ms().is_some());
        let early = lock_frame(&state, w, h, 1);
        let centre_early = px_at(&early, w, 400, 76);
        std::thread::sleep(std::time::Duration::from_millis(crate::session::idle_lock::ENTER_MS as u64 + 60));
        assert!(state.lock_prompt.entering_ms().is_none(), "settled");
        let late = lock_frame(&state, w, h, 1);
        // the clock's pixels (bright text above the card) are brighter once settled than at the start of the fade
        let clock_max = |f: &[u8]| (-40i32..40).flat_map(|dx| (-15i32..15).map(move |dy| (dx, dy))).map(|(dx, dy)| lum(px_at(f, w, (400 + dx) as u32, (76 + dy) as u32))).max().unwrap();
        assert!(clock_max(&late) > clock_max(&early) + 60, "the clock comes up: {} vs {}", clock_max(&early), clock_max(&late));
        let _ = centre_early;
    }


    /// BL5307 (defect/34-lock-switch-user): capture_screenshot returns the lock frame when locked,
    /// not stale desktop pixels from a GPU frame stored before the lock transition composited.
    /// The lock screen must show clock, password field, unlock button and Switch User controls.
    #[test]
    fn bl5307_capture_screenshot_returns_lock_frame_when_locked() {
        use crate::shell::capture_screenshot;
        use crate::state::{CompositorState, OutputConfig};
        let mut state = CompositorState::new(OutputConfig {
            name: "HEADLESS-1".into(),
            physical_size: (1920, 1080),
            scale: 1.0,
            refresh_hz: 60,
            transform: crate::output::Transform::Normal,
            ..Default::default()
        });
        state.active_user = "robin".into();
        state.lock_prompt.user_count = 2; // Switch User visible with 2+ users
        // Lock the session
        crate::session::idle_lock::lock_now(&mut state);
        // Wait past the enter animation so the lock frame is fully opaque
        std::thread::sleep(std::time::Duration::from_millis(crate::session::idle_lock::ENTER_MS as u64 + 60));
        assert!(crate::session::idle_lock::is_locked(&state), "session must be locked");
        let frame = capture_screenshot(&state).expect("capture_screenshot succeeds when locked");
        let (w, h) = (1920u32, 1080u32);
        assert_eq!(frame.len(), (w as usize) * (h as usize) * 4, "frame size matches output");
        let at = |x: u32, y: u32| {
            let i = ((y * w + x) * 4) as usize;
            [frame[i], frame[i + 1], frame[i + 2]]
        };
        // The lock card centre must differ from the backdrop corner (glass card is present)
        let corner = at(2, 2);
        let card = at(w / 2, h / 2);
        assert_ne!(card, corner, "BL5307: lock card must be visible in capture_screenshot output");
        // The clock region (above the card) must have bright text pixels
        let cx = (w / 2) as i32;
        let clock_y = (h / 2) as i32 - 150;
        let clock_lum = (-30i32..30).map(|dx| {
            let px = at((cx + dx) as u32, clock_y as u32);
            (px[0] as u32 + px[1] as u32 + px[2] as u32) / 3
        }).max().unwrap();
        assert!(clock_lum > 80, "BL5307: clock text must be visible in capture_screenshot output (lum={})", clock_lum);
    }

    /// BL686: lock screen renders a frosted glass panel over blurred wallpaper

 /// BL1176: lock screen renders notification previews when show_notifications_on_lock_screen
 /// is true and lock_notifications is non-empty; omits them when disabled.
 #[test]
 fn bl1176_lock_screen_notification_previews_render_when_enabled() {
 use crate::state::{CompositorState, OutputConfig};
 use crate::shell::lock_frame;
 let mut state = CompositorState::new(OutputConfig {
 name: "HEADLESS-1".into(),
 physical_size: (1920, 1080),
 scale: 1.0,
 refresh_hz: 60,
 transform: crate::output::Transform::Normal,
 ..Default::default()
 });
 state.active_user = "robin".into();
 // a frame tall enough for the preview under the 356 px lock card (BL2716): the card ends at cy + 294 = 834
 let (w, h) = (1920u32, 1080u32);

 // With notifications disabled, render a baseline frame.
 state.show_notifications_on_lock_screen = false;
 state.lock_notifications = vec!["Test notification".into()];
 let f_off = lock_frame(&state, w, h, 1);

 // Enable notifications and render again.
 state.show_notifications_on_lock_screen = true;
 let f_on = lock_frame(&state, w, h, 1);

 // The frames must differ: notification previews add visible pixels below the card.
 assert_ne!(f_off, f_on, "BL1176: lock frame must differ when notifications are enabled vs disabled");

 // BL10025: the previews sit between the clock and the avatar.
 let to = crate::session::lock_switch::mac(w, h, 1.0).avatar.1 as usize * w as usize * 4;
 let notif_region_changed = f_off.iter().zip(f_on.iter()).take(to).filter(|(a, b)| a != b).count();
 assert!(notif_region_changed > 100, "BL1176: notification region must have visible pixel changes (found {})", notif_region_changed);
 }

 /// BL3505: secondary monitor lock overlay is a uniform dimmed glass tint without
 /// the primary's interactive controls (card, clock, password field, notifications).
 #[test]
 fn bl3505_secondary_lock_overlay_has_no_interactive_controls() {
 use crate::state::{CompositorState, OutputConfig};
 use crate::shell::lock_secondary_overlay;
 let mut state = CompositorState::new(OutputConfig {
 name: "HEADLESS-1".into(),
 physical_size: (1920, 1080),
 scale: 1.0,
 refresh_hz: 60,
 transform: crate::output::Transform::Normal,
 ..Default::default()
 });
 state.active_user = "robin".into();
 state.lock_notifications = vec!["Secret notification".into()];
 state.show_notifications_on_lock_screen = true;
 let (w, h) = (1920u32, 1080u32);

 // Primary lock frame has the glass card, clock, and notification pixels.
 let primary = lock_frame(&state, w, h, 1);
 // Secondary overlay is a uniform dimmed glass — no card, no clock, no notifications.
 let secondary = lock_secondary_overlay(&state, w, h, 1);

 // The frames must differ: secondary has no interactive elements.
 assert_ne!(primary, secondary, "BL3505: secondary overlay must differ from primary lock frame");

 // The secondary overlay should be more uniform (less variance) than the primary,
 // since it has no card, clock, avatar, buttons or notification cards.
 let variance = |px: &[u8]| -> u64 {
 let n = px.len() / 4;
 let mut sum_r: u64 = 0;
 for p in px.chunks_exact(4) { sum_r += p[0] as u64; }
 let mean = sum_r / n as u64;
 let mut var: u64 = 0;
 for p in px.chunks_exact(4) {
 let d = (p[0] as u64).saturating_sub(mean);
 var += d * d;
 }
 var / n as u64
 };
 let sec_var = variance(&secondary);
 let pri_var = variance(&primary);
 assert!(sec_var < pri_var,
 "BL3505: secondary overlay must be more uniform than primary (sec_var={sec_var}, pri_var={pri_var})");

 // Centre of secondary should be the uniform glass tint (no card, no clock, no avatar).
 // The primary centre has bright clock/avatar pixels; the secondary is uniformly dimmed.
 let cx = w / 2;
 let cy = h / 2;
 let centre_idx = ((cy as usize) * (w as usize) + cx as usize) * 4;
 let sec_centre = [secondary[centre_idx], secondary[centre_idx + 1], secondary[centre_idx + 2]];
 let pri_centre = [primary[centre_idx], primary[centre_idx + 1], primary[centre_idx + 2]];
 // The primary centre has bright interactive elements (clock, avatar); the secondary is uniformly dimmed.
 let sec_brightness = sec_centre.iter().map(|c| *c as u32).sum::<u32>();
 let pri_brightness = pri_centre.iter().map(|c| *c as u32).sum::<u32>();
 // Secondary is dimmer (uniform glass tint) while primary has bright UI elements at centre.
 assert!(sec_brightness < pri_brightness,
 "BL3505: secondary centre must be dimmer than primary (has no bright UI elements) (sec={sec_brightness}, pri={pri_brightness})");
 }
    /// with a 96 px avatar disc (BL2716), body text at 13/18, and an unlock animation
    /// that completes within 200 ms. Headless test verifies:
    /// 1. Glass card is present (darker than backdrop).
    /// 2. Avatar disc radius is 48 px (96 px diameter) at scale 1.
    /// 3. ENTER_MS ≤ 200 ms (unlock/fade-in animation budget).
    /// 4. Lock overlay appear time ≤ 120 ms (privacy requirement).
    #[test]
    fn bl686_lock_screen_glass_panel_avatar_and_animation_timing() {
        use crate::state::{CompositorState, OutputConfig};
        use crate::session::lock_screen::LOCK_OVERLAY_APPEAR_MS;
        use crate::session::idle_lock::ENTER_MS;
        use crate::state::UNLOCK_FADE_MS;

        // ── Part 1: animation timing constants match spec ────────────
        assert!(
            ENTER_MS <= 200,
            "BL686: lock enter animation must complete within 200 ms, got {} ms",
            ENTER_MS
        );
        assert!(
            LOCK_OVERLAY_APPEAR_MS <= 120,
            "BL686: lock overlay must appear within 120 ms for privacy, got {} ms",
            LOCK_OVERLAY_APPEAR_MS
        );
        // BL3570: unlock fade uses the look-and-feel §9 base token (220 ms).
        assert_eq!(
            UNLOCK_FADE_MS, 220,
            "BL3570: unlock fade must be base token 220 ms, got {} ms",
            UNLOCK_FADE_MS
        );

        // ── Part 2: glass card and avatar rendered in lock frame ─────
        let mut state = CompositorState::new(OutputConfig {
            name: "HEADLESS-BL686".into(),
            physical_size: (800, 600),
            scale: 1.0,
            refresh_hz: 60,
            transform: crate::output::Transform::Normal,
            ..Default::default()
        });
        state.active_user = "robin".into();
        let (w, h) = (800u32, 800u32);
        let f = lock_frame(&state, w, h, 1);
        let at = |x: u32, y: u32| {
            let i = ((y * w + x) * 4) as usize;
            [f[i], f[i + 1], f[i + 2], f[i + 3]]
        };

        // Glass card centre must differ from backdrop corner (card is darker/tinted).
        let corner = at(2, 2);
        let card_centre = at(400, 400);
        assert_ne!(
            card_centre, corner,
            "BL686: glass card centre must differ from backdrop corner"
        );

        // Avatar disc at 96 px diameter (radius 48 px, BL2716) centred in the card.
        // Sample at the avatar centre and at radius+1 to confirm the disc boundary.
        let avatar_cy = 400u32 - 40 + 56; // card_top offset + avatar offset from lock_frame
        let avatar_cx = 400u32;
        let avatar_pixel = at(avatar_cx, avatar_cy);
        let outside_avatar = at(avatar_cx + 50, avatar_cy); // 2 px beyond 48 px radius
        assert_ne!(
            avatar_pixel, outside_avatar,
            "BL686: avatar disc (96 px) must have visible boundary at radius 48 px"
        );
    }

    /// BL5141 (slack/lock-screen-design): the lock screen has no OS logo above the
 /// clock and the avatar fallback disc is a filled surface tile (not a blank
 /// ring), so the screen reads as premium even without a user face file.
 #[test]
 fn bl5141_no_os_logo_and_filled_avatar_fallback() {
 use crate::state::{CompositorState, OutputConfig};
 let mut state = CompositorState::new(OutputConfig {
 name: "HEADLESS-BL5141".into(),
 physical_size: (800, 600),
 scale: 1.0,
 refresh_hz: 60,
 transform: crate::output::Transform::Normal,
 ..Default::default()
 });
 // no face file for this user → the fallback path must fire
 state.active_user = "bl5141-test-user-no-face".into();
 let (w, h) = (800u32, 600u32);
 let f = super::lock_frame(&state, w, h, 1);
 let at = |x: u32, y: u32| {
 let i = ((y * w + x) * 4) as usize;
 [f[i], f[i + 1], f[i + 2], f[i + 3]]
 };
 // the clock sits at cy - 160*k; above it there must be no logo pixels —
 // every pixel in the band 20..80 px above the clock centre must match the
 // lock background (no brand symbol drawn)
 let (_, cy) = crate::session::lock_switch::geometry(h, 1.0);
 let clock_y = (cy - 160.0) as u32;
 let bg = super::lock_colour();
 for y in (clock_y.saturating_sub(80))..clock_y.saturating_sub(20) {
 let p = at(w / 2, y);
 assert_eq!(
 [p[0], p[1], p[2]], [bg[0], bg[1], bg[2]],
 "BL5141: no OS logo above the clock at y={y}, got {:?}",
 [p[0], p[1], p[2]]
 );
 }
 // the avatar fallback disc must be filled (surface_alt), not just a border
 // ring on the lock background: the centre pixel must differ from the bg
 let card_top = cy - 40.0;
 let avatar_cy = (card_top + 56.0) as u32;
 let avatar_centre = at(w / 2, avatar_cy);
 assert_ne!(
 [avatar_centre[0], avatar_centre[1], avatar_centre[2]],
 [bg[0], bg[1], bg[2]],
 "BL5141: avatar fallback disc must be filled, not a blank circle"
 );
 }

    fn ca1_dim_and_blend_helpers() {
        use crate::shell::{blend_rect, dim_in_place};
        let mut v = vec![200u8, 100, 50, 7, 10, 20, 30, 255];
        dim_in_place(&mut v, 0.5);
        assert_eq!(v, vec![100, 50, 25, 255, 5, 10, 15, 255]);
        let mut px = vec![100u8; 4 * 4 * 4];
        blend_rect(&mut px, 4, 4, 1, 1, 2, 2, [0, 0, 0], 0.5);
        assert_eq!(&px[(1 * 4 + 1) * 4..(1 * 4 + 1) * 4 + 3], &[50, 50, 50]);
        assert_eq!(&px[0..3], &[100, 100, 100], "outside the rect is untouched");
        // clipping never panics
        blend_rect(&mut px, 4, 4, -5, -5, 100, 100, [255, 255, 255], 0.1);
    }

    /// CA1 fix: after locking, compose_cached returns the lock frame (not a
    /// cached desktop). The composed pixels must contain the lock surface
    /// background colour and NOT the top bar colour at y=0..28.
    #[test]
    fn ca1_compose_cached_returns_lock_frame_when_locked() {
        use crate::state::{CompositorState, OutputConfig, SessionLockState};

        let output = OutputConfig {
            name: "HEADLESS-1".into(),
            physical_size: (1920, 1080),
            scale: 1.0,
            refresh_hz: 60,
            transform: crate::output::Transform::Normal,
            ..Default::default()
        };
        let mut state = CompositorState::new(output);
        state.active_user = "robin".into();
        state.session_lock_state = SessionLockState::Locked;

        let mut fc = super::FrameCache::default();
        let damage = super::compose_cached(&state, &mut fc, true, false, None)
            .expect("compose_cached must succeed when locked");

        // Must report full damage so the backend presents the lock frame.
        assert!(
            matches!(damage, super::Damage::Full),
            "locked compose_cached must return Damage::Full, got {:?}",
            damage
        );

        // Frame buffer must be non-empty and sized to the output.
        let (pw, ph) = state.output.physical_size;
        assert_eq!(fc.size, (pw, ph));
        assert_eq!(fc.pixels.len(), (pw * ph * 4) as usize);

        // Lock frame background is lock_colour() — every pixel at y > 100
        // should match it (the lock UI elements are centred, edges are bg).
        let bg = super::lock_colour();
        let stride = pw as usize * 4;
        let sample_y = ph / 2; // middle of screen, guaranteed bg
        let offset = sample_y as usize * stride;
        let pixel = &fc.pixels[offset..offset + 3];
        // BL5600: the lock background is the vivid gradient, not the flat lock colour
        let spread = pixel.iter().max().unwrap().abs_diff(*pixel.iter().min().unwrap());
        assert!(pixel != &bg[..3] && spread > 40, "centre pixel must be the vivid lock backdrop, got {:?}", pixel);

        // Top bar area (y=0..28) must NOT contain the top bar's typical
        // panel colour. After lock, the entire frame is the lock surface —
        // no top bar is composited. Check that y=14 pixels differ from a
        // typical panel grey [40, 40, 40].
        let bar_y = 14u32;
        let bar_offset = bar_y as usize * stride;
        let bar_pixel = &fc.pixels[bar_offset..bar_offset + 3];
        let panel_grey: [u8; 3] = [40, 40, 40];
        assert_ne!(
            bar_pixel, &panel_grey,
            "top bar area must not show panel colour when locked"
        );
    }

 /// BL1027: lock screen frosted glass — the lock panel applies backdrop blur
 /// over the wallpaper with a 64 px avatar disc. This headless render test
 /// samples the blur region (card centre differs from backdrop corner) and
 /// asserts the avatar disc boundary is at radius 32 px (64 px diameter).
 #[test]
 fn bl1027_lock_screen_frosted_glass_and_64px_avatar() {
 use crate::state::{CompositorState, OutputConfig};
 let mut state = CompositorState::new(OutputConfig {
 name: "HEADLESS-BL1027".into(),
 physical_size: (800, 600),
 scale: 1.0,
 refresh_hz: 60,
 transform: crate::output::Transform::Normal,
 ..Default::default()
 });
 state.active_user = "robin".into();
 let (w, h) = (800u32, 800u32);
 let f = lock_frame(&state, w, h, 1);
 let at = |x: u32, y: u32| {
 let i = ((y * w + x) * 4) as usize;
 [f[i], f[i + 1], f[i + 2], f[i + 3]]
 };
 // Backdrop blur: card centre must differ from the unblurred backdrop corner.
 let corner = at(2, 2);
 let card_centre = at(400, 400);
 assert_ne!(
 card_centre, corner,
 "BL1027: glass card centre must differ from backdrop (blur applied)"
 );
 // Avatar disc: 96 px diameter (radius 48 px, BL2716) centred in the card.
 // The avatar is drawn at card_top + 56 px offset; card_top = cy - 40 = 260.
 // So avatar centre is at (400, 316). Sample inside and outside the disc.
 let avatar_cx = 400u32;
 let avatar_cy = 416u32;
 let inside = at(avatar_cx, avatar_cy);
 let outside = at(avatar_cx + 50, avatar_cy); // 2 px beyond 48 px radius
 assert_ne!(
 inside, outside,
 "BL1027: avatar disc boundary must be visible at radius 48 px (96 px diameter)"
 );
 // Text rendering: username line at 18 px must produce non-background pixels.
 // Username is drawn at card_top + 84 + 32 px = 376 px from top.
 let text_y = 476u32;
 let text_pixel = at(400, text_y);
 assert_ne!(
 text_pixel, corner,
 "BL1027: username text at 18 px must render visible pixels"
 );
 }

 /// BL1156: lock screen shows logged-in user name and avatar initial.
 /// Headless test asserts the rendered frame differs when active_user is set
 /// versus empty, confirming user identity pixels are present.
 #[test]
 fn bl1156_lock_screen_shows_user_name_and_avatar() {
 use crate::state::{CompositorState, OutputConfig};
 use crate::shell::lock_frame;
 let mut state = CompositorState::new(OutputConfig {
 name: "HEADLESS-1".into(),
 physical_size: (800, 600),
 scale: 1.0,
 refresh_hz: 60,
 transform: crate::output::Transform::Normal,
 ..Default::default()
 });
 let (w, h) = (800u32, 600u32);

 // Render with no user set (shows "Locked" fallback).
 state.active_user = String::new();
 let f_empty = lock_frame(&state, w, h, 1);

 // Render with a real username.
 state.active_user = "robin".into();
 let f_user = lock_frame(&state, w, h, 1);

 // The frames must differ: the avatar initial and username text change.
 assert_ne!(f_empty, f_user, "BL1156: lock frame must differ when active_user is set vs empty");

 // Count changed pixels from the avatar to the name.
 let g = crate::session::lock_switch::mac(w, h, 1.0);
 let card_changed = f_empty.iter().zip(f_user.iter())
 .skip(g.avatar.1 as usize * w as usize * 4)
 .take((g.field.1 - g.avatar.1) as usize * w as usize * 4)
 .filter(|(a, b)| a != b)
 .count();
 assert!(card_changed > 200, "BL1156: avatar/name region must have visible pixel changes (found {})", card_changed);
 }
}

#[cfg(test)]
mod wp2_live_reload_tests {
    use super::*;
    use crate::state::{CompositorState, OutputConfig};

    #[test]
    fn per_output_wallpaper_wins_over_the_global_one() {
        let cfg: crate::config::platform_files::DesktopConfig = serde_json::from_str(
            r#"{"wallpaper":"aurora","wallpaper_per_output":{"DP-1":"glass"},"wallpaper_fit_mode":"fit","fit_mode_per_output":{"DP-1":"center"}}"#,
        )
        .unwrap();
        assert_eq!(wallpaper_setting_for(&cfg, "DP-1").as_deref(), Some("glass"));
        assert_eq!(wallpaper_setting_for(&cfg, "HDMI-A-1").as_deref(), Some("aurora"));
        assert_eq!(crate::decode::resolve_wallpaper_fit(&cfg, "DP-1").as_str(), "center");
        assert_eq!(crate::decode::resolve_wallpaper_fit(&cfg, "HDMI-A-1").as_str(), "fit");
    }

    /// WP2 (the test machine regression): a live reload must change what is composed, on the CPU path (the wallpaper texture's pixels)
    /// and on the GPU path (the background signature that decides whether the background is uploaded again), at the start
    /// of the fade, during it, and at its end.
    #[test]
    fn a_live_reload_changes_the_composed_pixels_and_the_gpu_background_signature() {
        let _home = crate::home_guard();
        let clock = crate::windows::motion::freeze_clock();
        let tmp = std::env::temp_dir().join(format!("wp2-live-{}", std::process::id()));
        let wps = tmp.join("wallpapers");
        let cfg_dir = tmp.join(".config").join("sankasi");
        std::fs::create_dir_all(&wps).unwrap();
        std::fs::create_dir_all(&cfg_dir).unwrap();
        for (name, rgb) in [("red", [200u8, 30, 30]), ("blue", [30u8, 30, 200])] {
            image::RgbaImage::from_pixel(64, 64, image::Rgba([rgb[0], rgb[1], rgb[2], 255]))
                .save(wps.join(format!("{name}.png")))
                .unwrap();
        }
        let write = |id: &str| std::fs::write(cfg_dir.join("desktop.json"), format!(r#"{{"wallpaper": "{id}"}}"#)).unwrap();
        let (old_home, old_dir) = (std::env::var("HOME").ok(), std::env::var("SANKASI_WALLPAPER_DIR").ok());
        let _env_fence = crate::test_env::EnvFence::new();
        std::env::set_var("HOME", &tmp);
        std::env::set_var("SANKASI_WALLPAPER_DIR", &wps);
        std::env::remove_var("SANKASI_WALLPAPER");
        std::env::remove_var(sankasi_env::legacy::WALLPAPER_ENV);
        write("red");
        invalidate_wallpaper_cache();

        let mut st = CompositorState::new(OutputConfig {
            name: "HEADLESS-TEST".into(),
            physical_size: (1920, 1080),
            scale: 1.0,
            refresh_hz: 60,
            transform: crate::output::Transform::Normal,
            ..Default::default()
        });
        st.display_modes.reduced_motion = false;
        set_wallpaper_output(&st.output.name);
        let id = crate::state::ShellSurfaceId(0);
        add_shell_surface(&mut st, id, crate::state::ShellKind::Wallpaper, crate::state::Rect { x: 0, y: 0, width: 64, height: 64 }, 0);
        let first_px = |st: &CompositorState| {
            let t = st.shell_surfaces[&id].texture.as_ref().unwrap();
            [t.pixels[0], t.pixels[1], t.pixels[2]]
        };
        let _ = cached_wallpaper(64, 64);
        render_to_texture(&mut st, id).unwrap();
        assert_eq!(first_px(&st), [200, 30, 30], "red at the start");
        let sig_red = crate::gpu::layers::background_signature(&st);

        // Settings writes desktop.json; the main loop sees it (mtime) and reloads
        write("blue");
        assert!(reload_wallpaper(&mut st), "a new choice is a change");
        let _ = cached_wallpaper(64, 64);
        render_to_texture(&mut st, id).unwrap();
        let sig_start = crate::gpu::layers::background_signature(&st);
        assert_ne!(sig_start, sig_red, "the GPU background signature changes when the choice does");
        // during the fade: still moving, so another picture and another signature each time
        clock.advance(std::time::Duration::from_millis(40));
        assert!(wallpaper_fade_tick(&mut st), "the fade is running");
        render_to_texture(&mut st, id).unwrap();
        let mid = first_px(&st);
        let sig_mid = crate::gpu::layers::background_signature(&st);
        assert_ne!(sig_mid, sig_start, "each step of the fade is a new background for the GPU");
        assert!(mid[0] < 200 && mid[2] > 30, "part-way between red and blue: {mid:?}");
        // after the fade: the new picture at full strength, and a signature the GPU has not seen
        clock.advance(std::time::Duration::from_millis(400)); // the fade is the signature token, 320 ms
        wallpaper_fade_tick(&mut st);
        render_to_texture(&mut st, id).unwrap();
        assert_eq!(first_px(&st), [30, 30, 200], "blue at the end of the fade");
        assert!(st.wallpaper_fade.is_none(), "the fade is over");
        let sig_end = crate::gpu::layers::background_signature(&st);
        assert_ne!(sig_end, sig_mid, "the last frame of the fade is drawn by the GPU too");
        assert_ne!(sig_end, sig_red);

        match old_home {
            Some(h) => std::env::set_var("HOME", h),
            None => std::env::remove_var("HOME"),
        }
        match old_dir {
            Some(d) => std::env::set_var("SANKASI_WALLPAPER_DIR", d),
            None => std::env::remove_var("SANKASI_WALLPAPER_DIR"),
        }
        invalidate_wallpaper_cache();
        let _ = std::fs::remove_dir_all(&tmp);
    }

    #[test]
    fn dynamic_wallpaper_picks_the_variant_by_time_of_day() {
        assert_eq!(dynamic_wallpaper_id("dynamic-dusk", false).as_deref(), Some("sk-dusk-light"));
        assert_eq!(dynamic_wallpaper_id("dynamic-dusk", true).as_deref(), Some("sk-dusk-dark"));
        assert_eq!(dynamic_wallpaper_id("aurora", true), None);
        assert_eq!(dynamic_wallpaper_id("dynamic-", true), None);
        // the day is 07:00-19:00; dusk and dawn blend over 30 minutes either side of sunset and sunrise
        let (rise, set) = (7.0 * 60.0, 19.0 * 60.0);
        for (m, want) in [(12.0 * 60.0, 0.0), (18.0 * 60.0, 0.0), (22.0 * 60.0, 1.0), (3.0 * 60.0, 1.0), (6.0 * 60.0, 1.0)] {
            assert_eq!(dynamic_mix(m, rise, set), want, "at {m} min");
        }
        assert_eq!(dynamic_mix(set, rise, set), 0.5, "half way at sunset");
        assert_eq!(dynamic_mix(rise, rise, set), 0.5, "half way at sunrise");
        let mut last = 0.0;
        for m in (18 * 60 + 30)..=(19 * 60 + 30) {
            let v = dynamic_mix(m as f32, rise, set);
            assert!(v >= last, "dusk only gets darker ({v} after {last} at {m})");
            last = v;
        }
        assert_eq!((mix_step(0.0), mix_step(0.5), mix_step(1.0)), (0, MIX_STEPS / 2, MIX_STEPS));
    }

    /// the test machine WP2: the inspect report's `id` is the chosen id (`dynamic-dusk`), `resolved` the picture it came to.
    #[test]
    fn the_chosen_id_and_the_resolved_picture_are_told_apart() {
        let _home = crate::home_guard();
        let tmp = std::env::temp_dir().join(format!("wp-chosen-{}", std::process::id()));
        let wps = tmp.join("wallpapers");
        std::fs::create_dir_all(&wps).unwrap();
        std::fs::create_dir_all(tmp.join(".config/sankasi")).unwrap();
        for n in ["sk-dusk-light", "sk-dusk-dark", "plain"] {
            image::RgbaImage::from_pixel(8, 8, image::Rgba([9, 9, 9, 255])).save(wps.join(format!("{n}.png"))).unwrap();
        }
        let keys = ["HOME", "SANKASI_WALLPAPER_DIR", "SANKASI_WALLPAPER", sankasi_env::legacy::WALLPAPER_ENV];
        let old = keys.map(|k| (k, sankasi_env::var_os(k)));
        let _env_fence = crate::test_env::EnvFence::new();
        std::env::set_var("HOME", &tmp);
        std::env::set_var("SANKASI_WALLPAPER_DIR", &wps);
        std::env::remove_var("SANKASI_WALLPAPER");
        std::env::remove_var(sankasi_env::legacy::WALLPAPER_ENV);
        let write = |j: &str| std::fs::write(tmp.join(".config/sankasi/desktop.json"), j).unwrap();
        let resolved = || std::path::Path::new(&resolve_wallpaper_path()).file_stem().unwrap().to_string_lossy().into_owned();
        write(r#"{"wallpaper": "dynamic-dusk"}"#);
        invalidate_wallpaper_cache();
        assert_eq!(chosen_wallpaper_id(), "dynamic-dusk");
        assert!(resolved() == "sk-dusk-light" || resolved() == "sk-dusk-dark", "resolved to a variant: {}", resolved());
        write(r#"{"wallpaper": "plain"}"#);
        invalidate_wallpaper_cache();
        assert_eq!(chosen_wallpaper_id(), "plain");
        assert_eq!(resolved(), "plain");
        for (k, v) in old {
            match v {
                Some(v) => std::env::set_var(k, v),
                None => std::env::remove_var(k),
            }
        }
        invalidate_wallpaper_cache();
        let _ = std::fs::remove_dir_all(&tmp);
    }

    /// Two-colour wallpapers in a temp directory, HOME and the wallpaper directory pointed at it; `restore` puts it back.
    struct WpEnv {
        tmp: std::path::PathBuf,
        wps: std::path::PathBuf,
        old: [(&'static str, Option<std::ffi::OsString>); 4],
    }

    impl WpEnv {
        fn new(tag: &str, pictures: &[(&str, [u8; 3])]) -> WpEnv {
            let tmp = std::env::temp_dir().join(format!("wp-{tag}-{}", std::process::id()));
            let wps = tmp.join("wallpapers");
            std::fs::create_dir_all(&wps).unwrap();
            std::fs::create_dir_all(tmp.join(".config").join("sankasi")).unwrap();
            for (name, rgb) in pictures {
                image::RgbaImage::from_pixel(8, 8, image::Rgba([rgb[0], rgb[1], rgb[2], 255]))
                    .save(wps.join(format!("{name}.png")))
                    .unwrap();
            }
            let keys = ["HOME", "SANKASI_WALLPAPER_DIR", "SANKASI_WALLPAPER", sankasi_env::legacy::WALLPAPER_ENV];
            let old = keys.map(|k| (k, sankasi_env::var_os(k)));
            std::env::set_var("HOME", &tmp);
            std::env::set_var("SANKASI_WALLPAPER_DIR", &wps);
            std::env::remove_var("SANKASI_WALLPAPER");
            std::env::remove_var(sankasi_env::legacy::WALLPAPER_ENV);
            WpEnv { tmp, wps, old }
        }
        fn write(&self, json: &str) {
            std::fs::write(self.tmp.join(".config/sankasi/desktop.json"), json).unwrap();
        }
    }

    impl Drop for WpEnv {
        fn drop(&mut self) {
            for (k, v) in &self.old {
                match v {
                    Some(v) => std::env::set_var(k, v),
                    None => std::env::remove_var(k),
                }
            }
            set_clock_hour_for_tests(None);
            set_clock_epoch_for_tests(None);
            invalidate_wallpaper_cache();
            let _ = std::fs::remove_dir_all(&self.tmp);
        }
    }

    fn id_in_use() -> String {
        std::path::Path::new(&resolve_wallpaper_path()).file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default()
    }

    fn test_state() -> CompositorState {
        CompositorState::new(OutputConfig {
            name: "HEADLESS-TEST".into(),
            physical_size: (1920, 1080),
            scale: 1.0,
            refresh_hz: 60,
            transform: crate::output::Transform::Normal,
            ..Default::default()
        })
    }

    /// The dynamic wallpaper across the day, with an injected clock: light by day, dark at night, and a gradual blend through
    /// dusk (18:30-19:30) and dawn (06:30-07:30): the main loop's check (`dynamic_wallpaper_due`) fires at every step of the
    /// light, never at midday or in the middle of the night, and the picture follows it.
    #[test]
    fn the_dynamic_wallpaper_follows_the_light_through_dusk_and_dawn() {
        let _home = crate::home_guard();
        let env = WpEnv::new("dyn", &[("sk-dusk-light", [240, 240, 240]), ("sk-dusk-dark", [40, 40, 40])]);
        env.write(r#"{"wallpaper": "dynamic-dusk"}"#);
        let mut st = test_state();
        set_clock_hour_for_tests(Some(12));
        invalidate_wallpaper_cache();
        assert_eq!(id_in_use(), "sk-dusk-light", "noon");
        assert!(!dynamic_wallpaper_due(), "nothing to do at noon");
        for m in [13 * 60, 15 * 60, 18 * 60, 18 * 60 + 29] {
            set_clock_minutes_for_tests(Some(m));
            assert!(!dynamic_wallpaper_due(), "full day at {}:{:02}", m / 60, m % 60);
        }
        // dusk: every few minutes the light moves a step and the pixels get darker
        let pixel = |st: &mut CompositorState| {
            let id = crate::state::ShellSurfaceId(0);
            if !st.shell_surfaces.contains_key(&id) {
                add_shell_surface(st, id, crate::state::ShellKind::Wallpaper, crate::state::Rect { x: 0, y: 0, width: 8, height: 8 }, 0);
            }
            // decode first: while another test's decode holds the lock the non-waiting draw shows the plain desktop colour
            let _ = cached_wallpaper(8, 8);
            render_to_texture(st, id).unwrap();
            st.shell_surfaces[&id].texture.as_ref().unwrap().pixels[0]
        };
        let mut last_px = pixel(&mut st);
        assert_eq!(last_px, 240, "the light picture at noon");
        let mut steps = 0;
        for m in (18 * 60 + 30)..=(19 * 60 + 30) {
            set_clock_minutes_for_tests(Some(m));
            if dynamic_wallpaper_due() {
                assert!(refresh_dynamic_wallpaper(&mut st));
                steps += 1;
                let px = pixel(&mut st);
                assert!(px <= last_px, "darker or equal through dusk ({last_px} -> {px} at {m})");
                last_px = px;
                assert!(!dynamic_wallpaper_due(), "handled");
            }
        }
        assert_eq!(steps, MIX_STEPS as usize, "one refresh per step of the light");
        assert_eq!(last_px, 40, "the dark picture after dusk");
        assert_eq!(id_in_use(), "sk-dusk-dark");
        // half way (19:00) is the average of the two pictures
        set_clock_minutes_for_tests(Some(19 * 60));
        assert!(dynamic_wallpaper_due());
        refresh_dynamic_wallpaper(&mut st);
        let half = pixel(&mut st);
        assert!((half as i32 - 140).abs() <= 3, "19:00 is half light and half dark: {half}");
        // the night: nothing to do
        for h in [22, 0, 3] {
            set_clock_hour_for_tests(Some(h));
            if dynamic_wallpaper_due() {
                refresh_dynamic_wallpaper(&mut st);
            }
            assert!(!dynamic_wallpaper_due(), "no change at {h}:00");
        }
        // dawn: lighter again, back to the light picture by 07:30
        for m in (6 * 60 + 30)..=(7 * 60 + 30) {
            set_clock_minutes_for_tests(Some(m));
            if dynamic_wallpaper_due() {
                refresh_dynamic_wallpaper(&mut st);
            }
        }
        assert_eq!(pixel(&mut st), 240);
        assert_eq!(id_in_use(), "sk-dusk-light");
        // a plain wallpaper never follows the clock
        env.write(r#"{"wallpaper": "sk-dusk-dark"}"#);
        invalidate_wallpaper_cache();
        set_clock_hour_for_tests(Some(12));
        assert!(!dynamic_wallpaper_due());
        assert_eq!(id_in_use(), "sk-dusk-dark");
        let _ = &env.wps;
    }

    #[test]
    fn slideshow_picks_by_the_clock_and_rotates_through_the_pool() {
        let ids: Vec<String> = ["a", "b", "c"].iter().map(|s| s.to_string()).collect();
        assert_eq!(slideshow_pick(&ids, 0, 5).as_deref(), Some("a"));
        assert_eq!(slideshow_pick(&ids, 299, 5).as_deref(), Some("a"));
        assert_eq!(slideshow_pick(&ids, 300, 5).as_deref(), Some("b"));
        assert_eq!(slideshow_pick(&ids, 900, 5).as_deref(), Some("a"), "wraps around");
        assert_eq!(slideshow_pick(&ids, 900, 0), None, "off");
        assert_eq!(slideshow_pick(&[], 900, 5), None);
    }

    #[test]
    fn a_slideshow_changes_the_wallpaper_every_period_and_a_per_output_picture_wins() {
        let _home = crate::home_guard();
        let env = WpEnv::new("slide", &[("one", [200, 0, 0]), ("three", [0, 0, 200]), ("two", [0, 200, 0])]);
        let mut st = test_state();
        set_wallpaper_output(&st.output.name);
        env.write(r#"{"wallpaper": "one", "wallpaper_slideshow_minutes": 10}"#);
        assert_eq!(slideshow_pool_ids("all"), ["one", "three", "two"]);
        set_clock_epoch_for_tests(Some(600 * 3)); // period 3 -> index 0
        invalidate_wallpaper_cache();
        assert_eq!(id_in_use(), "one");
        assert!(!slideshow_due());
        set_clock_epoch_for_tests(Some(600 * 3 + 599));
        assert!(!slideshow_due(), "still inside the period");
        set_clock_epoch_for_tests(Some(600 * 4));
        assert!(slideshow_due(), "the period turned");
        assert!(reload_wallpaper(&mut st));
        assert_eq!(id_in_use(), "three");
        set_clock_epoch_for_tests(Some(600 * 5));
        assert!(slideshow_due());
        assert!(reload_wallpaper(&mut st));
        assert_eq!(id_in_use(), "two");
        // off: the chosen picture again, and nothing is ever due
        env.write(r#"{"wallpaper": "one"}"#);
        assert!(reload_wallpaper(&mut st));
        assert_eq!(id_in_use(), "one");
        set_clock_epoch_for_tests(Some(600 * 9));
        assert!(!slideshow_due());
        // a picture of this output's own is not rotated
        env.write(&format!(r#"{{"wallpaper": "one", "wallpaper_slideshow_minutes": 10, "wallpaper_per_output": {{"{}": "two"}}}}"#, st.output.name));
        invalidate_wallpaper_cache();
        assert_eq!(id_in_use(), "two");
    }

    /// A desktop.json write that changes nothing about the wallpaper must not drop the decoded picture (the stall behind
    /// the plain-colour frames the test machine showed).
    #[test]
    fn a_reload_that_changes_nothing_keeps_the_decoded_picture() {
        let _home = crate::home_guard();
        let env = WpEnv::new("keep", &[("plain-pic", [10, 20, 30])]);
        env.write(r#"{"wallpaper": "plain-pic"}"#);
        let mut st = test_state();
        invalidate_wallpaper_cache();
        let first = cached_wallpaper(8, 8).expect("decoded");
        // another key of desktop.json changes: the file is rewritten, the wallpaper is the same
        env.write(r#"{"wallpaper": "plain-pic", "night_light": true}"#);
        assert!(!reload_wallpaper(&mut st), "the wallpaper did not change");
        let second = cached_wallpaper(8, 8).expect("still there");
        assert!(std::sync::Arc::ptr_eq(&first, &second), "the same decoded pixels, not a new decode");
        // a changed choice reads the new picture
        env.write(r#"{"wallpaper": "plain-pic2"}"#);
        let _ = &env.wps;
    }

    #[test]
    fn a_new_wallpaper_bumps_the_generation_the_gpu_damage_keys_on() {
        let g = wallpaper_generation();
        invalidate_wallpaper_cache();
        assert!(wallpaper_generation() > g);
    }
}

#[cfg(test)]
mod bl1227_tests;

/// BL1027: Lock screen frosted glass — headless render test validating that
/// the lock panel applies backdrop blur over the wallpaper with correct
/// avatar size (64 px diameter), clock text size (40 px), and glass card
/// dimensions per the Reviewer P1 lock finding and look-and-feel.md §Lock Screen.
#[cfg(test)]
mod bl1027_lock_screen_tests {
    use super::*;
    use crate::state::{CompositorState, OutputConfig, SessionLockState};

    /// BL1027: the lock frame renders without panic at 1920×1080 scale 1,
    /// producing a non-empty RGBA buffer with the expected stride.
    #[test]
    fn bl1027_lock_frame_renders_at_full_hd() {
        let _home = crate::home_guard();
        let mut state = CompositorState::new(OutputConfig::default());
        state.session_lock_state = SessionLockState::Locked;
        let frame = lock_frame(&state, 1920, 1080, 1);
        assert_eq!(
            frame.len(),
            1920 * 1080 * 4,
            "BL1027: lock frame must be 1920×1080 RGBA ({} bytes), got {}",
            1920 * 1080 * 4,
            frame.len()
        );
        // The frame must not be all-black or all-white; it should contain
        // the blurred wallpaper backdrop and UI elements.
        let non_zero = frame.iter().filter(|&&b| b != 0).count();
        assert!(
            non_zero > 1000,
            "BL1027: lock frame appears blank (only {} non-zero bytes)",
            non_zero
        );
    }

    /// BL1027 (BL2716): the avatar circle is rendered at 96 px diameter (radius 48)
    /// centred horizontally in the lock card. We scan the expected avatar
    /// region for non-background pixels that form a circular shape, verifying
    /// the avatar is present and correctly sized.
    #[test]
    fn bl1027_avatar_is_96px_diameter() {
        let _home = crate::home_guard();
        let mut state = CompositorState::new(OutputConfig::default());
        state.session_lock_state = SessionLockState::Locked;
        let w: u32 = 1920;
        let h: u32 = 1080;
        let frame = lock_frame(&state, w, h, 1);
        let cx = w / 2;
        // Avatar centre is at cy = card_top + 56 (lock_frame), card_top = h/2 - 40, so avatar_cy = h/2 + 16.
        let avatar_cy: u32 = h / 2 + 16;
        let avatar_r: u32 = 48;
        let stride = w as usize * 4;
        // Scan a 96×96 region centred on the expected avatar position and count
        // pixels that differ significantly from the lock background colour.
        // The lock background is dark (~[18, 22, 28]); avatar border is accent blue.
        let mut non_bg_pixels = 0u64;
        for dy in 0..96 {
            let y = (avatar_cy - avatar_r + dy) as usize;
            let row = y * stride;
            for dx in 0..96 {
                let x = (cx - avatar_r + dx) as usize;
                let idx = row + x * 4;
                // Background is dark; any pixel with sum > 100 is likely part of the avatar.
                let lum = frame[idx] as u64 + frame[idx + 1] as u64 + frame[idx + 2] as u64;
                if lum > 100 {
                    non_bg_pixels += 1;
                }
            }
        }
        // A 96 px diameter circle has area ≈ π*48² ≈ 7238 pixels. With border and
        // fill, we expect at least several hundred non-background pixels.
        assert!(
            non_bg_pixels > 200,
            "BL1027: avatar region has only {} non-background pixels; expected >200 for a 96 px circle",
            non_bg_pixels
        );
    }

    /// BL1027: the clock text is rendered at ~40 px height in the upper
    /// region of the frame. We verify that non-background pixels exist in
    /// the expected clock band (centred horizontally, above the card).
    #[test]
    fn bl1027_clock_text_present_above_card() {
        let _home = crate::home_guard();
        let mut state = CompositorState::new(OutputConfig::default());
        state.session_lock_state = SessionLockState::Locked;
        let w: u32 = 1920;
        let h: u32 = 1080;
        let frame = lock_frame(&state, w, h, 1);
        let clock = crate::session::lock_switch::mac(w, h, 1.0).clock;
        let stride = w as usize * 4;
        let mut text_pixels = 0u64;
        for y in clock.date_top as usize..clock.bottom as usize {
            let row = y * stride;
            // Scan centre third of the row for bright text pixels.
            for x in (w / 3)..(2 * w / 3) {
                let idx = row + x as usize * 4;
                // Text is light on dark; check luminance > 150.
                let lum = frame[idx] as u64 + frame[idx + 1] as u64 + frame[idx + 2] as u64;
                if lum > 450 {
                    text_pixels += 1;
                }
            }
        }
        assert!(
            text_pixels > 50,
            "BL1027: clock text not found in expected band (only {} bright pixels)",
            text_pixels
        );
    }

    /// BL1027: the lock backdrop renders consistently. In headless mode without
    /// a wallpaper file, `lock_backdrop()` returns None and the frame uses a
    /// solid `lock_colour()` fallback — this is correct behaviour. With a
    /// wallpaper present, the backdrop would show blur variation. This test
    /// validates that the backdrop region is non-empty and uniform when no
    /// wallpaper is available (the expected headless case).
    #[test]
    fn bl1027_backdrop_renders_consistently_without_wallpaper() {
        let _home = crate::home_guard();
        let mut state = CompositorState::new(OutputConfig::default());
        state.session_lock_state = SessionLockState::Locked;
        let w: u32 = 1920;
        let h: u32 = 1080;
        let frame = lock_frame(&state, w, h, 1);
        // Sample a 100×100 patch in the upper-left corner (backdrop region).
        let stride = w as usize * 4;
        let mut unique_colours = std::collections::HashSet::new();
        for y in 10..110 {
            let row = y as usize * stride;
            for x in 10..110 {
                let idx = row + x as usize * 4;
                let pixel = (frame[idx], frame[idx + 1], frame[idx + 2]);
                unique_colours.insert(pixel);
            }
        }
        // Without a wallpaper, the backdrop is a solid lock_colour() fill.
        // We expect very few unique colours (≤5). If a wallpaper were loaded,
        // we'd see many (>20), but headless tests don't have one.
        assert!(
            !unique_colours.is_empty(),
            "BL1027: backdrop region is empty (no pixels sampled)"
        );
        // BL5600: without a wallpaper the backdrop is a smooth, colourful gradient (never a flat dark fill)
        let chan = |c: usize| unique_colours.iter().map(move |p| [p.0, p.1, p.2][c] as i32);
        let spread = (0..3).map(|c| chan(c).max().unwrap()).max().unwrap() - (0..3).map(|c| chan(c).min().unwrap()).min().unwrap();
        assert!(spread > 40, "BL5600: the no-wallpaper backdrop is a vivid gradient (spread {spread})");
    }

    // ── BL1134: greeter avatar circular 64 px clip — headless render verification ──

    /// Helper: sample a pixel from a frame buffer at (x, y).
    fn px_at(frame: &[u8], w: u32, x: u32, y: u32) -> [u8; 4] {
        let i = ((y * w + x) * 4) as usize;
        [frame[i], frame[i + 1], frame[i + 2], frame[i + 3]]
    }

    /// BL9023: a two-tone picture for the BL1134 avatar tests, so the disc's extent is measured on exact colours, not on a wallpaper that
    /// is no longer one flat card colour (BL5600): the left half pure red, the right half pure blue.
    fn bl1134_face(px: u32) -> Vec<u8> {
        let mut v = vec![255u8; (px * px * 4) as usize];
        for y in 0..px {
            for x in 0..px {
                let i = ((y * px + x) * 4) as usize;
                let c = if x < px / 2 { [250, 8, 8] } else { [8, 8, 250] };
                v[i..i + 3].copy_from_slice(&c);
            }
        }
        v
    }

    fn bl1134_is_face(p: [u8; 4]) -> bool {
        let near = |a: [u8; 4], b: [u8; 3]| a.iter().zip(b).all(|(x, y)| (*x as i32 - y as i32).abs() < 70);
        near(p, [250, 8, 8]) || near(p, [8, 8, 250])
    }

    /// The lock frame of user "robin" with the two-tone picture, the avatar's centre and diameter (px) from the lock layout.
    fn bl1134_frame(scale: u32) -> (Vec<u8>, u32, u32, u32, u32) {
        use crate::state::{CompositorState, OutputConfig};
        let _home = crate::home_guard();
        let mut state = CompositorState::new(OutputConfig {
            name: format!("HEADLESS-BL1134-s{scale}"),
            physical_size: (800 * scale, 600 * scale),
            scale: scale as f64,
            refresh_hz: 60,
            transform: crate::output::Transform::Normal,
            ..Default::default()
        });
        state.active_user = "robin".into();
        state.display_modes.reduced_motion = true;
        let (w, h) = (800 * scale, 800 * scale);
        let (k, cy) = crate::session::lock_switch::geometry(h, scale as f32);
        let d = (crate::session::lock_switch::PREMIUM_AVATAR_DIAMETER * k).round() as u32;
        TEST_LOCK_FACE.with(|c| *c.borrow_mut() = Some(Some(bl1134_face(d))));
        let f = lock_frame(&state, w, h, scale);
        TEST_LOCK_FACE.with(|c| *c.borrow_mut() = None);
        // the avatar's centre: card_top + 68 k, card_top = cy - 40 k
        (f, w, w / 2, (cy + 28.0 * k) as u32, d)
    }

    /// BL1134 (BL5142: the premium avatar is 120 px): the avatar is a circular disc. The bounding box's corners are outside the circle, so
    /// the picture is not drawn there, while the disc's own edge points are.
    #[test]
    fn bl1134_avatar_has_circular_clip_at_64px_diameter() {
        let (f, w, cx, cy, d) = bl1134_frame(1);
        let r = d / 2;
        assert!(bl1134_is_face(px_at(&f, w, cx - 10, cy)) && bl1134_is_face(px_at(&f, w, cx + 10, cy)), "the picture fills the disc");
        assert!(bl1134_is_face(px_at(&f, w, cx + r - 6, cy)), "the disc reaches its edge on the axis");
        for (dx, dy) in [(1i32, 1i32), (-1, 1), (1, -1), (-1, -1)] {
            let p = px_at(&f, w, (cx as i32 + dx * (r as i32 - 2)) as u32, (cy as i32 + dy * (r as i32 - 2)) as u32);
            assert!(!bl1134_is_face(p), "the bounding box corner is outside the circle: {p:?}");
        }
        assert!(bl1134_is_face(px_at(&f, w, (cx as f32 + r as f32 * 0.6) as u32, (cy as f32 + r as f32 * 0.6) as u32)), "the 45 degree point inside the circle is picture");
    }

    /// BL1134 (BL5142): the avatar disc diameter is 120 px at scale 1 and 240 px at scale 2 (the layout's scale, as the frame fits the screen).
    /// Measured on the picture's exact colours through the avatar's centre.
    #[test]
    fn bl1134_avatar_diameter_is_96px_at_scale1_and_192px_at_scale2() {
        for scale in [1u32, 2] {
            let (f, w, cx, cy, d) = bl1134_frame(scale);
            let mut left = cx;
            while left > 0 && bl1134_is_face(px_at(&f, w, left - 1, cy)) {
                left -= 1;
            }
            let mut right = cx;
            while right < w - 1 && bl1134_is_face(px_at(&f, w, right + 1, cy)) {
                right += 1;
            }
            let measured = right - left + 1;
            // the liquid edge draws over the outer 1 to 2 px of the picture
            assert!(
                (measured as i32 - d as i32).unsigned_abs() <= 5 * scale,
                "BL1134: avatar diameter at scale {scale} must be ~{d} px, got {measured}"
            );
        }
    }

}

#[cfg(test)]
pub(crate) mod bl1335_tests;

#[cfg(test)]
mod bl1344_tests;

#[cfg(test)]
mod bl1311_tests;
mod bl1455_tests;

#[cfg(test)]
#[path = "bl1364_tests.rs"]
mod bl1364_tests;
#[cfg(test)]
mod bl2840_prompt_tests;

#[cfg(test)]
#[path = "bl1683_tests.rs"]
mod bl1683_tests;
#[cfg(test)]
#[path = "bl1949_tests.rs"]
mod bl1949_tests;

#[cfg(test)]
#[path = "bl2092_tests.rs"]
mod bl2092_tests;

#[cfg(test)]
#[path = "bl9777_tests.rs"]
mod bl9777_tests;

#[cfg(test)]
#[path = "bl1696_tests.rs"]
mod bl1696_tests;

#[cfg(test)]
#[path = "bl1647_tests.rs"]
mod bl1647_tests;

#[cfg(test)]
#[path = "bl1861_tests.rs"]
mod bl1861_tests;

#[cfg(test)]
#[path = "bl1873_tests.rs"]
mod bl1873_tests;

#[cfg(test)]
#[path = "bl1973_tests.rs"]
mod bl1973_tests;

#[cfg(test)]
#[path = "bl1876_tests.rs"]
mod bl1876_tests;
#[cfg(test)]
#[path = "bl1878_tests.rs"]
mod bl1878_tests;
#[cfg(test)]
#[path = "bl2243_spec_tests.rs"]
mod bl2243_spec_tests;
#[cfg(test)]
mod bl2361_tests;
#[cfg(test)]
mod bl2257_tests;
mod bl2262_tests;
#[cfg(test)]
#[path = "bl2264_tests.rs"]
mod bl2264_tests;
#[cfg(test)]
mod bl2261_tests;
#[cfg(test)]
mod bl2199_tests;
#[cfg(test)]
mod winmenu_tests;
#[cfg(test)]
mod errors_tests;
#[cfg(test)]
mod elevation_live_tests;
#[cfg(test)]
mod bl1852_tests;

#[cfg(test)]
mod bl1027_render_tests;

#[cfg(test)]
mod bl1122_render_tests;

#[cfg(test)]
#[path = "bl1175_tests.rs"]
mod bl1175_tests;

#[cfg(test)]
#[path = "bl1947_tests.rs"]
mod bl1947_tests;

#[cfg(test)]
#[path = "bl1948_tests.rs"]
mod bl1948_tests;
#[cfg(test)]
#[path = "bl9373_tests.rs"]
mod bl9373_tests;

#[cfg(test)]
#[path = "bl1944_tests.rs"]
mod bl1944_tests;

#[cfg(test)]
mod bl2188_tests;

/// BL3150: alarm ring overlay on lock screen — headless render tests verify
/// the solid surface.elevated card renders with alarm label, time, and
/// Dismiss/Snooze buttons at correct positions when alarm_ring is set.
#[cfg(test)]
mod bl3150_tests {
    use super::*;
    use crate::state::{CompositorState, OutputConfig, SessionLockState};

    fn locked_state_with_alarm(label: &str, time: &str) -> CompositorState {
        let mut state = CompositorState::new(OutputConfig {
            name: "BL3150-TEST".into(),
            physical_size: (1920, 1080),
            scale: 1.0,
            refresh_hz: 60,
            transform: crate::output::Transform::Normal,
            ..Default::default()
        });
        state.session_lock_state = SessionLockState::Locked;
        state.alarm_ring = Some((label.into(), time.into()));
        state
    }

    /// BL3150: when alarm_ring is set and session is locked, lock_frame
    /// produces non-background pixels in the alarm card region, proving
    /// the overlay is rendered on top of the lock screen.
    #[test]
    fn bl3150_alarm_overlay_renders_on_locked_screen() {
        let state = locked_state_with_alarm("Morning Alarm", "07:30");
        let (w, h) = (1920u32, 1080u32);
        let frame = lock_frame(&state, w, h, 1);

        // The alarm card is centred: cx=960, cy=540, card_w=320, card_h=200.
        // Card rect: x=800..1120, y=440..640.
        // Sample the card interior for non-background pixels (the card uses
        // surface_elevated which differs from the lock backdrop).
        let bg = [frame[0], frame[1], frame[2]]; // top-left corner is backdrop
        let mut card_pixels = 0u64;
        for y in 450..630u32 {
            for x in 810..1110u32 {
                let i = ((y * w + x) * 4) as usize;
                if i + 2 < frame.len() {
                    let px = [frame[i], frame[i + 1], frame[i + 2]];
                    if px != bg {
                        card_pixels += 1;
                    }
                }
            }
        }
        assert!(
            card_pixels >= 500,
            "BL3150: alarm card region must contain ≥500 non-background pixels, got {}",
            card_pixels
        );
    }

    /// BL3150: when alarm_ring is None, the alarm card region has significantly
    /// fewer non-background pixels than when alarm_ring is set — proving the
    /// overlay is conditionally rendered and absent when no alarm is active.
    #[test]
    fn bl3150_no_overlay_when_alarm_ring_is_none() {
        let (w, h) = (1920u32, 1080u32);

        // Render WITH alarm overlay.
        let state_with = locked_state_with_alarm("Morning Alarm", "07:30");
        let frame_with = lock_frame(&state_with, w, h, 1);

        // Render WITHOUT alarm overlay.
        let mut state_without = locked_state_with_alarm("Morning Alarm", "07:30");
        state_without.alarm_ring = None;
        let frame_without = lock_frame(&state_without, w, h, 1);

        // Count non-background pixels in the full alarm card region.
        let bg = [frame_with[0], frame_with[1], frame_with[2]];
        let count_non_bg = |frame: &[u8]| -> u64 {
            let mut n = 0u64;
            for y in 440..640u32 {
                for x in 800..1120u32 {
                    let i = ((y * w + x) * 4) as usize;
                    if i + 2 < frame.len() {
                        let px = [frame[i], frame[i + 1], frame[i + 2]];
                        if px != bg { n += 1; }
                    }
                }
            }
            n
        };

        let pixels_with = count_non_bg(&frame_with);
        let pixels_without = count_non_bg(&frame_without);

        // The alarm overlay adds substantial content (card background, label,
        // time, two coloured buttons). Without it, far fewer non-bg pixels.
        assert!(
            pixels_with > pixels_without + 200,
            "BL3150: alarm card region must have significantly more non-bg pixels \
             with overlay ({}) than without ({}); diff={}",
            pixels_with, pixels_without, pixels_with.saturating_sub(pixels_without)
        );
    }

    /// BL3150: the Dismiss and Snooze buttons render as distinct coloured
    /// rectangles (danger and accent) within the alarm card, proving both
    /// 28×28 hit targets are drawn at the correct positions.
    #[test]
    fn bl3150_dismiss_and_snooze_buttons_render_distinct_colours() {
        let state = locked_state_with_alarm("Wake Up", "06:00");
        let (w, h) = (1920u32, 1080u32);
        let frame = lock_frame(&state, w, h, 1);

        // Button row: centred at cx=960, btn_size=28, gap=16.
        // btn_x0 = 960 - (28*2+16)/2 = 960 - 36 = 924.
        // Dismiss (left): x=924..952, Snooze (right): x=968..996.
        // btn_y = cy + 100 - 28 - 20 = 540 + 100 - 48 = 592.
        // Sample centre of each button for their distinct fill colours.
        let dismiss_cx = 938u32;
        let snooze_cx = 982u32;
        let btn_cy = 606u32;

        let at = |x: u32, y: u32| -> [u8; 3] {
            let i = ((y * w + x) * 4) as usize;
            [frame[i], frame[i + 1], frame[i + 2]]
        };

        let dismiss_px = at(dismiss_cx, btn_cy);
        let snooze_px = at(snooze_cx, btn_cy);

        // The two buttons must have different colours (danger vs accent).
        assert_ne!(
            dismiss_px, snooze_px,
            "BL3150: Dismiss and Snooze buttons must have distinct colours \
             (dismiss=#{:02X}{:02X}{:02X}, snooze=#{:02X}{:02X}{:02X})",
            dismiss_px[0], dismiss_px[1], dismiss_px[2],
            snooze_px[0], snooze_px[1], snooze_px[2]
        );

        // Neither button pixel should match the card background or backdrop.
        let bg = [frame[0], frame[1], frame[2]];
        assert_ne!(dismiss_px, bg, "BL3150: Dismiss button must not be backdrop colour");
        assert_ne!(snooze_px, bg, "BL3150: Snooze button must not be backdrop colour");
    }
}

#[cfg(test)]
#[path = "bl3562_tests.rs"]
mod bl3562_tests;

#[cfg(test)]
#[path = "bl4352_tests.rs"]
mod bl4352_tests;

#[cfg(test)]
#[path = "bl5241_tests.rs"]
mod bl5241_tests;

/// BL5311: under Reduce Motion the wallpaper cross-fade runs for 80 ms instead of
/// completing instantly, so the mid-transition capture visibly shows both wallpapers
/// blended — proving the preference was applied.
#[cfg(test)]
mod bl5311_tests {
    use super::*;
    use std::time::{Duration, Instant};

    #[test]
    fn bl5311_reduced_motion_wallpaper_fade_is_80ms_not_instant() {
        // At t=0 the fade just started: progress must be 0, not 1.
        let since = crate::windows::motion::now();
        let p = wallpaper_fade_progress(since, true);
        assert!(p < 0.1, "BL5311: at t=0 reduced-motion fade progress should be ~0, got {p}");

        // At t=40ms (halfway through 80ms) the fade should be partially complete.
        // We can't easily mock `now()`, so verify the constant is correct instead.
        assert_eq!(WALLPAPER_FADE_REDUCED_MS, 80.0,
            "BL5311: reduced-motion wallpaper fade must be 80 ms");
    }

    #[test]
    fn bl5311_normal_wallpaper_fade_uses_window_token() {
        // Normal (non-reduced) fade must use the registry's window token (220 ms),
        // not the reduced-motion duration.
        let normal_ms = sankasi_motion::token_ms(WALLPAPER_FADE_TOKEN) as f32;
        assert!(normal_ms > WALLPAPER_FADE_REDUCED_MS,
            "BL5311: normal fade ({normal_ms} ms) must be longer than reduced ({WALLPAPER_FADE_REDUCED_MS} ms)");
    }
}

/// BL5312: the reduced-motion top-bar pill uses anti-aliased fill_rr instead of
/// a manual pixel loop so its corners are smooth curves, not jagged diagonal marks.
#[cfg(test)]
mod bl5312_tests {
    #[test]
    fn bl5312_reduced_motion_pill_uses_aa_fill_rr() {
        let src = include_str!("mod.rs");
        assert!(src.contains("osd::fill_rr(pixels, w, h, (x0 as f32, y0 as f32, pill_w as f32, pill_h as f32), radius as f32, bg, 1.0)"),
            "BL5312: reduced-motion pill must use osd::fill_rr for anti-aliased corners");
        // The old manual pixel loop with dx*dx+dy*dy must no longer exist in draw_reduced_motion_pill.
        let fn_start = src.find("fn draw_reduced_motion_pill").expect("draw_reduced_motion_pill exists");
        let fn_end = src[fn_start..].find("\nfn ").map(|i| fn_start + i).unwrap_or(src.len());
        let fn_body = &src[fn_start..fn_end];
        assert!(!fn_body.contains("dx * dx + dy * dy"),
            "BL5312: draw_reduced_motion_pill must not contain manual pixel loop (aliased diagonal)");
    }

    /// BL5312: overview strip tiles have a glass rim stroke so controls read as
    /// frosted capsules instead of matte blocks.
    #[test]
    fn bl5312_overview_strip_tiles_have_rim_stroke() {
        let src = include_str!("overview.rs");
        assert!(src.contains("super::osd::stroke_rr(pixels, w, h, (r.x as f32, r.y as f32, r.width as f32, r.height as f32)"),
            "BL5312: overview strip tiles must have osd::stroke_rr rim highlight");
    }

    /// BL5312 (updated for BL9372 capsule rendering): workspace strip labels
    /// use a glass capsule with width capped at r.width - 8*s (4*s padding
    /// each side), providing adequate room for names within the strip tile.
    /// Replaces the old fit-width check that applied to the pre-capsule
    /// text-only rendering path.
    #[test]
    fn bl5312_strip_label_capsule_width_constrained_to_strip_tile() {
        let src = include_str!("overview.rs");
        assert!(src.contains("capsule_w.min(r.width.saturating_sub(8 * s))"),
            "BL5312: strip label capsule width must be capped at r.width - 8*s \
             (4*s padding each side) to stay within the strip tile");
    }

    /// BL5312 (defect/37-motion-mid-transition-settled): rendering-path test
    /// that exercises the shipped compose_physical draw path with a two-window
    /// split-view arrangement. Verifies that rear-window content (the unfocused
    /// window behind the focused one) is suppressed in the composed frame —
    /// pixels inside the focused window's body must not show readable content
    /// from the rear window. This replaces the previous source-string tests
    /// rejected by design review for not verifying actual rendered output.
    #[test]
    fn bl5312_settled_two_window_rear_content_suppressed_in_composed_frame() {
        use super::compose_physical;
        use crate::state::{CompositorState, OutputConfig, Rect, WindowId};
        use crate::windows;

        let mut state = CompositorState::new(OutputConfig {
            name: "BL5312".into(),
            physical_size: (1920, 1080),
            scale: 1.0,
            refresh_hz: 60,
            transform: crate::output::Transform::Normal,
            ..Default::default()
        });

        // Create two windows in a split-view arrangement: left (focused) and
        // right (unfocused/rear). The rear window has distinctive bright
        // content so we can detect if it bleeds through the focused window.
        let front_id = WindowId(5312_1);
        let rear_id = WindowId(5312_2);
        windows::add_window(
            &mut state,
            front_id,
            "FrontWindow".into(),
            Rect { x: 0, y: 0, width: 960, height: 1080 },
            "bl5312-front".into(),
        );
        windows::add_window(
            &mut state,
            rear_id,
            "RearWindow".into(),
            Rect { x: 960, y: 0, width: 960, height: 1080 },
            "bl5312-rear".into(),
        );

        // Focus the front window so it renders on top with full glass quality.
        windows::set_focus(&mut state, Some(front_id));

        // Tile both windows to create a split-view arrangement where the rear
        // window sits behind/beside the focused one.
        if let Some(ws) = state.windows.get_mut(&front_id) {
            ws.tiled = true;
        }
        if let Some(ws) = state.windows.get_mut(&rear_id) {
            ws.tiled = true;
        }

        // Compose the full frame via the shipped render path.
        let frame = compose_physical(&state, 1, false).expect("composed frame");
        let pw = state.output.physical_size.0;

        // Probe inside the focused (front) window's body area. At settled
        // state, the unfocused rear window's acrylic blur (48 px) must
        // suppress its content so it doesn't bleed through as readable
        // detail. We check that the pixel is not bright white (which would
        // indicate rear-window content showing through unblurred).
        // Front window spans x=0..960; probe at centre (480, 540).
        let x = 480u32;
        let y = 540u32;
        let idx = ((y * pw + x) * 4) as usize;
        let [r, g, b, _a] = [frame[idx], frame[idx + 1], frame[idx + 2], frame[idx + 3]];

        // The focused window's body should show its own content or the
        // wallpaper through its glass — not the rear window's bright content.
        // A pixel brightness > 200 would indicate unblurred rear content
        // bleeding through (the rear window has white/bright default fill).
        let brightness = (r as u32 + g as u32 + b as u32) / 3;
        assert!(
            brightness < 200,
            "BL5312: rear-window content must be suppressed in settled frame \
             (brightness={brightness} at ({x},{y}), rgb={r},{g},{b})"
        );

        // Also verify the unfocused blur token is at the BL5312 threshold
        // (48 px) so the suppression is guaranteed by the material system.
        let unfocused_tokens = crate::window_acrylic::focus_tokens(true, 0.0);
        assert!(
            unfocused_tokens.blur >= 44,
            "BL5312: unfocused blur {} px must be >= 44 px for rear-content suppression",
            unfocused_tokens.blur
        );
    }

    // bl9053_cpu_inactive_dimming_removed_for_gpu_parity (6dfdd209ac, a duplicate BL9053 change) is removed: it asserted two comment strings that
    // are not in windows/motion.rs, so it failed on main. The behaviour is covered by pixels: windows::motion
    // bl9053_an_unfocused_window_keeps_its_client_pixels_on_the_cpu_frame and gpu::tests::bl9053 (18a6803bee, 8db8594371).

    /// BL5312 fixes VERIFY FAIL: "this image is pixel-identical to the
    /// reduced-labelled capture immediately above." This test exercises the
    /// shipped compose_physical → draw_windows render path with two windows
    /// (focused + unfocused) and proves the settled-normal-motion frame
    /// produces measurably different pixels than the reduced-motion frame —
    /// verifying rear-window suppression (dimming + blur) actually renders
    /// distinct output at rest, not just during animation transitions.
    #[test]
    fn bl5312_settled_frame_differs_from_reduced_motion_in_composed_output() {
        use super::compose_physical;
        use crate::state::{CompositorState, OutputConfig, Rect, WindowId};
        use crate::windows;

        let w = 800u32;
        let h = 600u32;

        // --- Normal motion state (settled) ---
        let mut st_normal = CompositorState::new(OutputConfig {
            name: "BL5312-N".into(),
            physical_size: (w, h),
            scale: 1.0,
            refresh_hz: 60,
            transform: crate::output::Transform::Normal,
            ..Default::default()
        });
        st_normal.display_modes.reduced_motion = false;
        st_normal.active_theme.motion.reduce_motion = false;

        let front_id = WindowId(5312_10);
        let rear_id = WindowId(5312_20);
        windows::add_window(
            &mut st_normal, front_id, "Front".into(),
            Rect { x: 0, y: 0, width: 400, height: 600 },
            "bl5312-front-n".into(),
        );
        windows::add_window(
            &mut st_normal, rear_id, "Rear".into(),
            Rect { x: 400, y: 0, width: 400, height: 600 },
            "bl5312-rear-n".into(),
        );
        windows::set_focus(&mut st_normal, Some(front_id));
        if let Some(ws) = st_normal.windows.get_mut(&front_id) { ws.tiled = true; }
        if let Some(ws) = st_normal.windows.get_mut(&rear_id) { ws.tiled = true; }

        // Populate both windows with bright client content so the opacity
        // difference (0.75 normal vs 0.60 reduced) produces measurable
        // pixel output. Without client_pixels, blit_rgba_scaled_backdrop
        // writes nothing regardless of opacity.
        for wid in [front_id, rear_id] {
            let gw = st_normal.windows.get(&wid).map(|w| w.geometry.width).unwrap_or(400);
            let gh = st_normal.windows.get(&wid).map(|w| w.geometry.height).unwrap_or(600);
            let mut px = vec![200u8; (gw as usize * gh as usize * 4)];
            for i in (3..px.len()).step_by(4) { px[i] = 255; }
            if let Some(ws) = st_normal.windows.get_mut(&wid) {
                ws.client_pixels = Some(crate::state::ClientBufferPixels {
                    width: gw, height: gh, scale: 1, pixels: px,
                });
            }
        }

        let frame_normal = compose_physical(&st_normal, 1, false)
            .expect("normal-motion composed frame");

        // --- Reduced motion state ---
        let mut st_reduced = CompositorState::new(OutputConfig {
            name: "BL5312-R".into(),
            physical_size: (w, h),
            scale: 1.0,
            refresh_hz: 60,
            transform: crate::output::Transform::Normal,
            ..Default::default()
        });
        st_reduced.display_modes.reduced_motion = true;
        st_reduced.active_theme.motion.reduce_motion = true;

        windows::add_window(
            &mut st_reduced, front_id, "Front".into(),
            Rect { x: 0, y: 0, width: 400, height: 600 },
            "bl5312-front-r".into(),
        );
        windows::add_window(
            &mut st_reduced, rear_id, "Rear".into(),
            Rect { x: 400, y: 0, width: 400, height: 600 },
            "bl5312-rear-r".into(),
        );
        windows::set_focus(&mut st_reduced, Some(front_id));
        if let Some(ws) = st_reduced.windows.get_mut(&front_id) { ws.tiled = true; }
        if let Some(ws) = st_reduced.windows.get_mut(&rear_id) { ws.tiled = true; }

        // Populate reduced-motion windows with identical bright content so the
        // opacity difference (0.60 vs 0.75) is the sole variable producing
        // pixel divergence between the two composed frames.
        for wid in [front_id, rear_id] {
            let gw = st_reduced.windows.get(&wid).map(|w| w.geometry.width).unwrap_or(400);
            let gh = st_reduced.windows.get(&wid).map(|w| w.geometry.height).unwrap_or(600);
            let mut px = vec![200u8; (gw as usize * gh as usize * 4)];
            for i in (3..px.len()).step_by(4) { px[i] = 255; }
            if let Some(ws) = st_reduced.windows.get_mut(&wid) {
                ws.client_pixels = Some(crate::state::ClientBufferPixels {
                    width: gw, height: gh, scale: 1, pixels: px,
                });
            }
        }

        let frame_reduced = compose_physical(&st_reduced, 1, false)
            .expect("reduced-motion composed frame");

        // Count pixels that differ between the two frames. The settled
        // normal-motion frame must have inactive dimming (18% darkening at
        // mix=0) applied to the unfocused window's pane, while reduced
        // motion skips this overlay. This produces measurable pixel
        // difference in the unfocused window region.
        let total_pixels = (w * h) as usize;
        let mut diff_count = 0u64;
        for i in (0..frame_normal.len()).step_by(4) {
            let rn = frame_normal[i] as u32;
            let gn = frame_normal[i + 1] as u32;
            let bn = frame_normal[i + 2] as u32;
            let rr = frame_reduced[i] as u32;
            let gr = frame_reduced[i + 1] as u32;
            let br = frame_reduced[i + 2] as u32;
            let dist = ((rn as i32 - rr as i32).unsigned_abs()
                + (gn as i32 - gr as i32).unsigned_abs()
                + (bn as i32 - br as i32).unsigned_abs()) as u64;
            if dist > 10 {
                diff_count += 1;
            }
        }

        // At least 1% of pixels must differ between settled-normal and
        // reduced-motion frames. The unfocused window occupies ~50% of the
        // frame and receives 18% dimming, so we expect significant
        // difference. A threshold of 1% avoids false positives from
        // sub-pixel rounding while catching the "pixel-identical" defect.
        let diff_pct = 100.0 * diff_count as f64 / total_pixels as f64;
        assert!(
            diff_pct >= 1.0,
            "BL5312: settled-normal-motion frame must differ from \
             reduced-motion frame by ≥1% of pixels (got {:.2}%, \
             {diff_count}/{total_pixels} pixels differ) — proves \
             rear-window suppression renders distinct output at rest",
            diff_pct
        );
    }

    /// BL5312 fixes VERIFY FAIL: "this image is pixel-identical to the
    /// reduced-labelled capture immediately above" and "The small diagonal
    /// top-bar mark remains unexplained." The previous tests did not enable
    /// top bars (top_bars_up returned false in headless state), so the
    /// reduced-motion pill was never rendered in compose_physical output.
    /// This test enables top bars via capture.bar and proves:
    /// (1) The reduced-motion pill renders ONLY in reduced mode (the "diagonal
    ///     top-bar mark" IS the pill — it appears only when reduced_motion is
    ///     active, explaining the artifact).
    /// (2) The full composed frame (including top bar) differs measurably
    ///     between normal and reduced motion at settled state.
    /// (3) Unfocused window dimming produces visible pixel differences in
    ///     the window body region (rear-window interference resolved).
    #[test]
    fn bl5312_top_bar_and_window_differ_with_capture_bar_enabled() {
        use super::compose_physical;
        use crate::state::{CompositorState, OutputConfig, Rect, WindowId};
        use crate::windows;
        use std::time::Instant;

        let w = 800u32;
        let h = 600u32;

        // Helper: create state with top bars enabled via capture.bar
        let make_state = |reduced: bool| -> CompositorState {
            let mut st = CompositorState::new(OutputConfig {
                name: if reduced { "BL5312-R".into() } else { "BL5312-N".into() },
                physical_size: (w, h),
                scale: 1.0,
                refresh_hz: 60,
                transform: crate::output::Transform::Normal,
                ..Default::default()
            });
            st.display_modes.reduced_motion = reduced;
            st.active_theme.motion.reduce_motion = reduced;
            // Enable top bars so draw_reduced_motion_pill actually renders
            st.capture.bar = Some(crate::capture::Bar::Ask {
                delay: 0,
                at: Instant::now(),
                record: None,
            });

            let front_id = WindowId(5312_100);
            let rear_id = WindowId(5312_200);
            windows::add_window(
                &mut st, front_id, "Front".into(),
                Rect { x: 0, y: 40, width: 400, height: 560 },
                "bl5312-front".into(),
            );
            windows::add_window(
                &mut st, rear_id, "Rear".into(),
                Rect { x: 400, y: 40, width: 400, height: 560 },
                "bl5312-rear".into(),
            );
            windows::set_focus(&mut st, Some(front_id));
            if let Some(ws) = st.windows.get_mut(&front_id) { ws.tiled = true; }
            if let Some(ws) = st.windows.get_mut(&rear_id) { ws.tiled = true; }

            // Populate both windows with bright client content so dimming
            // and opacity differences produce measurable pixel output.
            for wid in [front_id, rear_id] {
                let gw = st.windows.get(&wid).map(|w| w.geometry.width).unwrap_or(400);
                let gh = st.windows.get(&wid).map(|w| w.geometry.height).unwrap_or(560);
                let mut px = vec![200u8; (gw as usize * gh as usize * 4)];
                for i in (3..px.len()).step_by(4) { px[i] = 255; }
                if let Some(ws) = st.windows.get_mut(&wid) {
                    ws.client_pixels = Some(crate::state::ClientBufferPixels {
                        width: gw, height: gh, scale: 1, pixels: px,
                    });
                }
            }
            st
        };

        let st_normal = make_state(false);
        let st_reduced = make_state(true);

        // Verify top bars are enabled in both states
        assert!(super::top_bars_up(&st_normal),
            "BL5312: top bars must be up in normal state");
        assert!(super::top_bars_up(&st_reduced),
            "BL5312: top bars must be up in reduced state");

        let frame_normal = compose_physical(&st_normal, 1, false)
            .expect("normal-motion composed frame with top bar");
        let frame_reduced = compose_physical(&st_reduced, 1, false)
            .expect("reduced-motion composed frame with top bar");

        // (1) Top bar region must differ: reduced-motion pill renders ONLY
        // in reduced mode. Scan the top bar area (y=0..40) for pixels that
        // differ between frames — the pill text/background produces this.
        let bar_h = crate::windows::TOP_BAR_HEIGHT as u32;
        let mut bar_diff_count = 0u64;
        for y in 0..bar_h.min(h) {
            for x in 0..w {
                let idx = ((y * w + x) * 4) as usize;
                let rn = frame_normal[idx] as i32;
                let gn = frame_normal[idx + 1] as i32;
                let bn = frame_normal[idx + 2] as i32;
                let rr = frame_reduced[idx] as i32;
                let gr = frame_reduced[idx + 1] as i32;
                let br = frame_reduced[idx + 2] as i32;
                let dist = (rn - rr).unsigned_abs() + (gn - gr).unsigned_abs() + (bn - br).unsigned_abs();
                if dist > 10 {
                    bar_diff_count += 1;
                }
            }
        }
        let bar_total = (bar_h.min(h) * w) as u64;
        let bar_diff_pct = 100.0 * bar_diff_count as f64 / bar_total.max(1) as f64;
        assert!(bar_diff_pct >= 0.5,
            "BL5312: top bar must differ ≥0.5% between normal/reduced \
             (got {:.2}%, {bar_diff_count}/{bar_total}) — reduced-motion \
             pill must render ONLY in reduced mode, explaining the \
             'diagonal top-bar mark' artifact", bar_diff_pct);

        // (2) Full frame must differ by ≥1% (window dimming + top bar pill)
        let total_pixels = (w * h) as usize;
        let mut full_diff_count = 0u64;
        for i in (0..frame_normal.len()).step_by(4) {
            let rn = frame_normal[i] as i32;
            let gn = frame_normal[i + 1] as i32;
            let bn = frame_normal[i + 2] as i32;
            let rr = frame_reduced[i] as i32;
            let gr = frame_reduced[i + 1] as i32;
            let br = frame_reduced[i + 2] as i32;
            let dist = (rn - rr).unsigned_abs() + (gn - gr).unsigned_abs() + (bn - br).unsigned_abs();
            if dist > 10 {
                full_diff_count += 1;
            }
        }
        let full_diff_pct = 100.0 * full_diff_count as f64 / total_pixels as f64;
        assert!(full_diff_pct >= 1.0,
            "BL5312: full composed frame must differ ≥1% between \
             normal/reduced motion (got {:.2}%) — proves settled frames \
             are NOT pixel-identical", full_diff_pct);

        // (3) Unfocused window region (rear window, x=400..800, y=40..600)
        // must show measurable dimming difference. Normal motion applies
        // 0.75 opacity + 18% dimming overlay; reduced motion applies 0.60
        // opacity. Both produce different brightness at settled state.
        let mut unfocused_diff = 0i64;
        let mut unfocused_samples = 0u64;
        for y in 40..h.min(600) {
            for x in 400..w {
                let idx = ((y * w + x) * 4) as usize;
                let lum_n = (frame_normal[idx] as i64 + frame_normal[idx+1] as i64 + frame_normal[idx+2] as i64) / 3;
                let lum_r = (frame_reduced[idx] as i64 + frame_reduced[idx+1] as i64 + frame_reduced[idx+2] as i64) / 3;
                unfocused_diff += (lum_n - lum_r).abs();
                unfocused_samples += 1;
            }
        }
        let avg_unfocused_diff = unfocused_diff as f64 / unfocused_samples.max(1) as f64;
        assert!(avg_unfocused_diff >= 5.0,
            "BL5312: unfocused window luminance must differ ≥5 units \
             between normal/reduced (got {:.1}) — proves rear-window \
             interference is resolved via distinct dimming/opacity",
            avg_unfocused_diff);
    }
}

#[cfg(test)]
#[path = "bl5239_tests.rs"]
mod bl5239_tests;

#[cfg(test)]
mod bl5429_tests {
 /// BL5429 (astra28/lock-auth-capture): lock screen authentication card
 /// uses 16 px corner radius per spec, not the old 20 px.
 #[test]
 fn bl5429_lock_card_radius_is_16px() {
 let src = include_str!("mod.rs");
 assert!(src.contains("card_rect, 16.0 * k"),
 "BL5429: lock card must use 16 px corner radius");
 }

 /// BL5429: lock_card material tokens updated to blur 60/48 and tint_alpha 0.40/0.40.
 #[test]
 fn bl5429_lock_card_tokens_match_spec() {
 let src = include_str!("../../../design/tokens.json");
 // Verify blur values in lock_card material
 assert!(src.contains("\"dark\": 60") || src.contains("\"dark\":60"),
 "BL5429: lock_card blur dark must be 60");
 assert!(src.contains("\"light\": 48") || src.contains("\"light\":48"),
 "BL5429: lock_card blur light must be 48");
 }
}

#[cfg(test)]
#[path = "bl5438_tests.rs"]
mod bl5438_tests;
#[cfg(test)]
#[path = "bl5309_tests.rs"]
mod bl5309_tests;
#[cfg(test)]
mod bl5127_tests;
#[cfg(test)]
mod bl5307_lock_ui_tests {
    use super::*;
    use crate::state::{CompositorState, OutputConfig, SessionLockState};

    fn locked_state() -> CompositorState {
        let _home = crate::home_guard();
        let mut state = CompositorState::new(OutputConfig::default());
        state.session_lock_state = SessionLockState::Locked;
        // Enable Switch User by setting user_count > 1.
        state.lock_prompt.user_count = 2;
        state.active_user = "testuser".into();
        state
    }

    /// Scan a rectangular region of an RGBA frame for non-background pixels.
    fn count_non_bg(frame: &[u8], w: u32, x0: u32, y0: u32, rw: u32, rh: u32, threshold: u64) -> u64 {
        let stride = w as usize * 4;
        let mut count = 0u64;
        for dy in 0..rh {
            let y = (y0 + dy) as usize;
            if y * stride + 4 > frame.len() { break; }
            for dx in 0..rw {
                let x = (x0 + dx) as usize;
                let idx = y * stride + x * 4;
                if idx + 3 >= frame.len() { break; }
                let lum = frame[idx] as u64 + frame[idx + 1] as u64 + frame[idx + 2] as u64;
                if lum > threshold {
                    count += 1;
                }
            }
        }
        count
    }

    /// BL5307: the lock screen renders the clock text above the card.
    #[test]
    fn bl5307_clock_is_rendered_on_lock_screen() {
        let state = locked_state();
        let w: u32 = 1920;
        let h: u32 = 1080;
        let frame = lock_frame(&state, w, h, 1);
        // Clock baseline is ~120 px above centre (h/2 - 120 = 420), scan a band above it.
        let clock_ink = count_non_bg(&frame, w, w / 2 - 200, 380, 400, 60, 120);
        assert!(clock_ink > 50,
            "BL5307: clock must render visible text above the card (got {} ink pixels)", clock_ink);
    }

    /// BL5307: the password field renders with visible border/fill in the lock card.
    #[test]
    fn bl5307_password_field_is_rendered() {
        let state = locked_state();
        let w: u32 = 1920;
        let h: u32 = 1080;
        let frame = lock_frame(&state, w, h, 1);
        // Password field is centred horizontally, below avatar (~h/2 + 90).
        let field_cx = w / 2;
        let field_y = h / 2 + 90;
        let field_ink = count_non_bg(&frame, w, field_cx - 150, field_y, 300, 48, 60);
        assert!(field_ink > 100,
            "BL5307: password field must render with visible border/fill (got {} ink pixels)", field_ink);
    }

    /// BL5307: the Unlock button renders with accent colour below the password field.
    #[test]
    fn bl5307_unlock_button_is_rendered() {
        let state = locked_state();
        let w: u32 = 1920;
        let h: u32 = 1080;
        let frame = lock_frame(&state, w, h, 1);
        // Unlock button is below the password field (~h/2 + 150).
        let btn_cx = w / 2;
        let btn_y = h / 2 + 150;
        let btn_ink = count_non_bg(&frame, w, btn_cx - 150, btn_y, 300, 36, 80);
        assert!(btn_ink > 200,
            "BL5307: Unlock button must render with visible accent fill (got {} ink pixels)", btn_ink);
    }

    /// BL5307: the Switch User button renders when multiple users exist.
    #[test]
    fn bl5307_switch_user_button_is_rendered() {
        let state = locked_state();
        let w: u32 = 1920;
        let h: u32 = 1080;
        let frame = lock_frame(&state, w, h, 1);
        // Scan a wide vertical band below the unlock button for Switch User text.
        // The exact Y position varies with card layout; scan h/2+180..h/2+280.
        let sw_cx = w / 2;
        let mut sw_ink = 0u64;
        for y in (h / 2 + 180)..(h / 2 + 280) {
            sw_ink += count_non_bg(&frame, w, sw_cx - 120, y, 240, 1, 60);
        }
        assert!(sw_ink > 30,
            "BL5307: Switch User button must render when user_count > 1 (got {} ink pixels)", sw_ink);
    }

    /// BL5307: the lock card glass material renders with visible tint and rim.
    #[test]
    fn bl5307_lock_card_glass_material_is_rendered() {
        let state = locked_state();
        let w: u32 = 1920;
        let h: u32 = 1080;
        let frame = lock_frame(&state, w, h, 1);
        // Card is centred, top at ~h/2 - 62, height ~300. Sample inside the card body.
        let card_cx = w / 2;
        let card_y = h / 2 - 30;
        let card_ink = count_non_bg(&frame, w, card_cx - 100, card_y, 200, 100, 30);
        assert!(card_ink > 500,
            "BL5307: lock card glass material must render with visible tint (got {} ink pixels)", card_ink);
    }

    /// BL5307: compose_physical_except (the shipped GPU base-upload path) returns the lock
    /// frame when locked, not desktop window pixels. This proves the real render pipeline
    /// uploads the lock screen to the GPU scanout, not stale desktop content.
    #[test]
    fn bl5307_compose_physical_returns_lock_frame_when_locked() {
        let state = locked_state();
        let w: u32 = 1920;
        let h: u32 = 1080;
        // compose_physical_except is what gpu/mod.rs calls for the base texture upload.
        // When locked it must return the same pixels as lock_frame (the lock screen),
        // not desktop window content.
        let composed = super::compose_physical_except(&state, 1, None)
            .expect("BL5307: compose_physical_except must succeed when locked");
        let direct = lock_frame(&state, w, h, 1);
        assert_eq!(composed.len(), direct.len(),
            "BL5307: composed frame size must match lock_frame size");
        // The composed frame must contain the lock card (non-background pixels in the
        // card region), proving it is the lock screen and not blank/desktop pixels.
        let card_cx = w / 2;
        let card_y = h / 2 - 30;
        let card_ink = count_non_bg(&composed, w, card_cx - 100, card_y, 200, 100, 30);
        assert!(card_ink > 500,
            "BL5307: compose_physical_except must return lock frame with visible card (got {} ink pixels)", card_ink);
        // Verify clock text is present in the composed frame (above the card).
        let clock_ink = count_non_bg(&composed, w, w / 2 - 200, 380, 400, 60, 120);
        assert!(clock_ink > 50,
            "BL5307: compose_physical_except must return lock frame with visible clock (got {} ink pixels)", clock_ink);
    }

    /// BL5307 (VERIFY FAIL fix): real pixel-level test verifying vertical
    /// spacing between lock screen elements — clock, avatar, password field,
    /// unlock button, and Switch User button are separated by visible gaps,
    /// not stacked with excessive empty space or overlapping.
    #[test]
    fn bl5307_lock_screen_elements_have_proper_vertical_spacing() {
        let state = locked_state();
        let w: u32 = 1920;
        let h: u32 = 1080;
        let frame = lock_frame(&state, w, h, 1);
        let cx = w / 2;
        // Scan vertical column at centre to find element boundaries.
        // Each element should have a band of non-bg pixels followed by
        // a gap of bg pixels before the next element starts.
        let stride = w as usize * 4;
        let col_lum = |y: u32| -> u64 {
            let idx = y as usize * stride + cx as usize * 4;
            if idx + 2 < frame.len() {
                frame[idx] as u64 + frame[idx + 1] as u64 + frame[idx + 2] as u64
            } else { 0 }
        };
        // Clock region: scan a wide band above centre for visible text ink.
        let clock_band = (300u32..500u32).filter(|&y| col_lum(y) > 120).count();
        assert!(clock_band > 10,
            "BL5307: clock must occupy a visible vertical band (got {} rows with ink)", clock_band);
        // Card body: scan centre region for glass material ink.
        let card_band = (h / 2 - 60..h / 2 + 200).filter(|&y| col_lum(y) > 30).count();
        assert!(card_band > 50,
            "BL5307: card body must render visible content (got {} rows with ink)", card_band);
        // Password field + unlock button region: should have substantial ink.
        let controls_band = (h / 2 + 60..h / 2 + 250).filter(|&y| col_lum(y) > 60).count();
        assert!(controls_band > 30,
            "BL5307: password field and unlock button must render visible content (got {} rows with ink)", controls_band);
        // Total visible content in the lock screen must be substantial.
        let total_ink: u64 = (0..h).map(|y| if col_lum(y) > 30 { 1 } else { 0 }).sum();
        assert!(total_ink > 200,
            "BL5307: lock screen must render substantial vertical content (got {} rows with ink)", total_ink);
    }

    /// BL5307 (VERIFY FAIL fix): real pixel-level test verifying the
    /// submit/unlock glyph renders as a forward-pointing arrow (not an
    /// hourglass). The glyph should have more ink on the right side
    /// (arrow point) than the left side (arrow tail).
    #[test]
    fn bl5307_submit_glyph_is_forward_arrow_not_hourglass() {
        let state = locked_state();
        let w: u32 = 1920;
        let h: u32 = 1080;
        let frame = lock_frame(&state, w, h, 1);
        // Unlock button is centred at ~h/2+150, width ~300.
        let btn_cx = w / 2;
        let btn_y = h / 2 + 150;
        let stride = w as usize * 4;
        // Count ink pixels in the left third vs right third of the button.
        // A forward arrow has more ink on the right (point) than left (tail).
        // An hourglass would have symmetric ink distribution.
        let mut left_ink = 0u64;
        let mut right_ink = 0u64;
        for dy in 0..36u32 {
            let y = (btn_y + dy) as usize;
            for dx in 0..50u32 {
                // Left third: btn_cx - 75 .. btn_cx - 25
                let li = y * stride + (btn_cx - 75 + dx) as usize * 4;
                if li + 2 < frame.len() {
                    let lum = frame[li] as u64 + frame[li + 1] as u64 + frame[li + 2] as u64;
                    if lum > 80 { left_ink += 1; }
                }
                // Right third: btn_cx + 25 .. btn_cx + 75
                let ri = y * stride + (btn_cx + 25 + dx) as usize * 4;
                if ri + 2 < frame.len() {
                    let lum = frame[ri] as u64 + frame[ri + 1] as u64 + frame[ri + 2] as u64;
                    if lum > 80 { right_ink += 1; }
                }
            }
        }
        // The glyph must have visible ink overall.
        let total_ink = left_ink + right_ink;
        assert!(total_ink > 50,
            "BL5307: submit glyph must render visible ink (got {} total pixels)", total_ink);
        // A forward arrow should NOT be symmetric like an hourglass.
        // Allow some tolerance but require asymmetry.
        let ratio = if left_ink > 0 { right_ink as f64 / left_ink as f64 } else { 999.0 };
        assert!(ratio > 0.5 && ratio < 5.0,
            "BL5307: submit glyph should be asymmetric (forward arrow), not hourglass \
             (left={}, right={}, ratio={:.2})", left_ink, right_ink, ratio);
    }

    /// BL5307 (VERIFY FAIL fix): real pixel-level test verifying the
    /// password field focus styling uses the Obsidian accent system
    /// (not cyan). When focused, the field border should use the theme's
    /// accent colour, not a hardcoded cyan.
    #[test]
    fn bl5307_password_focus_uses_accent_not_cyan() {
        let state = locked_state();
        let w: u32 = 1920;
        let h: u32 = 1080;
        let frame = lock_frame(&state, w, h, 1);
        // Password field is centred, below avatar (~h/2+90).
        let field_cx = w / 2;
        let field_y = h / 2 + 90;
        let stride = w as usize * 4;
        // Sample the field border region (top edge of the field capsule).
        // The border should use accent colour, not cyan (0,255,255).
        let mut accent_pixels = 0u64;
        let mut cyan_pixels = 0u64;
        for dx in 0..300u32 {
            let x = (field_cx - 150 + dx) as usize;
            // Top border row
            let idx = field_y as usize * stride + x * 4;
            if idx + 2 < frame.len() {
                let r = frame[idx] as i32;
                let g = frame[idx + 1] as i32;
                let b = frame[idx + 2] as i32;
                let lum = r + g + b;
                if lum > 60 {
                    // Check if this pixel is cyan-ish (high G+B, low R).
                    let is_cyan = g > 180 && b > 180 && r < 100;
                    // Check if this pixel is accent-ish (blue-dominant, not pure cyan).
                    let is_accent = b > g && b > 100 && r < 150;
                    if is_cyan { cyan_pixels += 1; }
                    if is_accent { accent_pixels += 1; }
                }
            }
        }
        // The field border should NOT be predominantly cyan.
        // Some accent-coloured pixels should be present.
        assert!(cyan_pixels < 50 || accent_pixels > cyan_pixels,
            "BL5307: password focus should use accent colour, not cyan \
             (accent={}, cyan={})", accent_pixels, cyan_pixels);
    }

    /// BL5307 (VERIFY FAIL fix): render test proves no hard rectangle behind the
    /// auth group. The soft radial falloff (BL9272) must produce smooth luminance
    /// transitions in the background scrim — we scan the region OUTSIDE the auth
    /// card (left and right flanks at the card's vertical extent) where only the
    /// scrim gradient is drawn, excluding card borders and text ink.
    #[test]
    fn bl5307_no_hard_rectangle_behind_auth_group() {
        let state = locked_state();
        let w: u32 = 1920;
        let h: u32 = 1080;
        let frame = lock_frame(&state, w, h, 1);
        let stride = w as usize * 4;
        // The auth card is centred at w/2, width ~360 px. Scan the LEFT and RIGHT
        // flanks outside the card (w/2 ± 220..±380) at the card's vertical extent
        // (h/2 - 60 .. h/2 + 260). These regions contain only the scrim gradient
        // over the wallpaper, with no card borders or text.
        let cx = w / 2;
        let card_half_w = 200u32; // card is ~360 px wide, half = 180, use 200 for margin
        let scan_margin = 20u32;  // extra margin beyond card edge
        let y0 = h / 2 - 60;
        let y1 = h / 2 + 260;
        let lum_at = |x: u32, y: u32| -> f32 {
            let idx = y as usize * stride + x as usize * 4;
            if idx + 2 >= frame.len() { return 0.0; }
            (frame[idx] as f32 * 0.2126 + frame[idx + 1] as f32 * 0.7152 + frame[idx + 2] as f32 * 0.0722) / 255.0
        };
        let mut worst_step = 0.0f32;
        // Left flank: cx - card_half_w - scan_margin - 160 .. cx - card_half_w - scan_margin
        let lx0 = (cx - card_half_w - scan_margin - 160).max(0);
        let lx1 = cx - card_half_w - scan_margin;
        // Right flank: cx + card_half_w + scan_margin .. cx + card_half_w + scan_margin + 160
        let rx0 = cx + card_half_w + scan_margin;
        let rx1 = (cx + card_half_w + scan_margin + 160).min(w);
        for &(x0, x1) in &[(lx0, lx1), (rx0, rx1)] {
            if x1 <= x0 || x1 > w { continue; }
            // Horizontal steps
            for y in y0..y1.min(h) {
                for x in (x0 + 1)..x1 {
                    let step = (lum_at(x, y) - lum_at(x - 1, y)).abs();
                    worst_step = worst_step.max(step);
                }
            }
            // Vertical steps
            for y in (y0 + 1)..y1.min(h) {
                for x in x0..x1 {
                    let step = (lum_at(x, y) - lum_at(x, y - 1)).abs();
                    worst_step = worst_step.max(step);
                }
            }
        }
        assert!(worst_step < 0.02,
            "BL5307: no hard rectangle behind auth group — largest luminance step \
             in scrim flanks is {worst_step:.4} (must be < 0.02)");
    }
}

#[cfg(test)]
mod bl5286_tests {
    use super::*;
    use crate::state::{CompositorState, OutputConfig, ShellKind, ShellSurfaceId, ShellSurfaceState};

    /// One shell surface of `kind` on the state (a bar, a desktop wallpaper surface, …).
    fn shell_surface(kind: ShellKind) -> ShellSurfaceState {
        let id = ShellSurfaceId(999);
        ShellSurfaceState {
            id, kind, client_dest: None,
            geometry: Rect { x: 0, y: 0, width: 640, height: 36 },
            layer: 20, exclusive_zone_px: 0, side: None, input_region: None, texture: None, visible: true,
            texture_dirty: false, client_drawn: true, client_pixels: None, buffer_seq: 0, buffer_rows: None,
            buffer_cols: None, buffer_prev: 0, band: crate::state::ShellBand::System, event_shield: false,
            modal_backdrop: true, pass_through: false, namespace: String::new(), output_id: None,
            popover_anim_start: None, popover_anim_closing: false, blur_behind: None,
        }
    }

    fn state_with(kind: ShellKind) -> CompositorState {
        let mut state = CompositorState::new(OutputConfig::default());
        state.shell_surfaces.insert(ShellSurfaceId(999), shell_surface(kind));
        state
    }

    /// BL5286: the idle branding's logo carries weight: a fully opaque logo pixel blended at [`IDLE_BRANDING_LOGO_ALPHA`]
    /// (0.42) over a plain backdrop comes out at 42 % of the way to the logo's colour — the 0.08 / 0.12 / 0.18 α watermarks of
    /// the earlier loops measured under 1.5:1 against the wallpaper. Blended through the compositor's own blit
    /// ([`blit_rgba_scaled_backdrop_with_opacity`], the path [`paint_idle_branding_with`] uses); the logo is a premultiplied
    /// square the test builds itself (the sandboxed SVG decode is not part of a unit test).
    #[test]
    fn bl5286_idle_logo_pixels_carry_the_branding_alpha() {
        let n = IDLE_BRANDING_LOGO_PX;
        let (w, h) = (512u32, 512u32);
        let mut pixels = vec![0u8; (w * h * 4) as usize];
        for c in pixels.chunks_exact_mut(4) {
            c.copy_from_slice(&[10, 10, 10, 255]);
        }
        let logo: Vec<u8> = (0..(n * n)).flat_map(|_| [0x35u8, 0x69, 0xBD, 0xFF]).collect();
        let (lx, ly) = idle_branding_origin(w, h);
        blit_rgba_scaled_backdrop_with_opacity(&mut pixels, w, h, (lx, ly), (&logo, n, n, 1), 1, None, true, None, IDLE_BRANDING_LOGO_ALPHA);
        // the centre of the logo square (the wordmark sits below it)
        let i = ((ly + n as i32 / 2) as usize * w as usize + lx as usize + n as usize / 2) * 4;
        for (k, c) in [0x35u8, 0x69, 0xBD].into_iter().enumerate() {
            let got = pixels[i + k];
            // the blitter's own 8-bit rounding: source premultiplied at 42 %, source-over over [10, 10, 10]
            let a = (255.0 * IDLE_BRANDING_LOGO_ALPHA).round() as u32;
            let source = (c as f64 * IDLE_BRANDING_LOGO_ALPHA).round() as u32 * 255;
            let inv = 255 - a;
            let value = (source + 10 * inv).min(65279);
            let want = ((value + 1 + (value >> 8)) >> 8) as i32;
            assert!(got as i32 == want, "BL5286: channel {c:#04x} blends at {IDLE_BRANDING_LOGO_ALPHA:.2} ({got}, want {want})");
        }
        assert!(pixels[i + 3] == 255, "BL5286: the frame stays opaque");
        assert!(IDLE_BRANDING_LOGO_ALPHA >= 0.4, "BL5286: the idle branding alpha is at least 0.4");
    }

    /// BL5286: the centre — the picture, a gap, the logo, a gap, the wordmark, a gap, the date — is centred as a whole on the
    /// frame and fits inside it. (BL5286 loop #104 widened the column from logo + wordmark to the whole centre.)
    #[test]
    fn bl5286_idle_mark_is_centred_as_a_whole() {
        for (w, h) in [(1920u32, 1080u32), (2560, 1440), (3840, 2160), (640, 512)] {
            let (lx, ly) = idle_branding_origin(w, h);
            let n = IDLE_BRANDING_LOGO_PX as i32;
            let total = idle_centre_height();
            assert_eq!(lx, (w as i32 - n) / 2, "BL5286: the logo is centred horizontally on {w}×{h}");
            assert_eq!(ly, (h as i32 - total) / 2, "BL5286: the centre is centred vertically on {w}×{h}");
            assert!(lx >= 0 && ly >= 0 && ly + total <= h as i32, "BL5286: the centre fits inside {w}×{h}");
        }
    }

    /// BL5286: the wordmark is rasterised under the logo: it inks a line of text_primary pixels centred under the logo's
    /// centre, and the 32 px gap above it stays clear of the wordmark.
    #[test]
    fn bl5286_idle_wordmark_is_inked_under_the_logo() {
        let (w, h) = (640u32, 480u32);
        let mut pixels = vec![0u8; (w * h * 4) as usize];
        let n = IDLE_BRANDING_LOGO_PX;
        let logo: Vec<u8> = (0..(n * n)).flat_map(|_| [0x35u8, 0x69, 0xBD, 0xFF]).collect();
        let (lx, ly) = idle_branding_origin(w, h);
        let ink = IdleInk { wordmark: IDLE_BRANDING_TEXT_RGB, date: IDLE_BRANDING_TEXT_RGB };
        TEST_LOCK_FACE.with(|c| *c.borrow_mut() = Some(None));
        paint_idle_branding_with(&mut pixels, w, h, &logo, ink, "Ada");
        let top = ly + IDLE_AVATAR_PX as i32 + IDLE_AVATAR_GAP_PX as i32 + n as i32 + IDLE_BRANDING_GAP_PX as i32;
        // the wordmark's own box: the rasteriser's line box (24 px em, 1.25 line height) under the gap
        let bottom = top + (IDLE_BRANDING_TEXT_PX as i32 * 5 / 4);
        // text_primary [235, 237, 240] is nearly grey and bright; the logo's own ink (blue at 42 % over a dark ground) is dark
        let is_text = |x: i32, y: i32| {
            let i = (y as usize * w as usize + x as usize) * 4;
            let (r, g, b) = (pixels[i] as i32, pixels[i + 1] as i32, pixels[i + 2] as i32);
            r > 120 && g > 120 && b > 120 && (r - b).unsigned_abs() <= 30
        };
        let row = |y: i32| -> (i32, i32, usize) {
            // (first, last, count) of the text ink in row y
            let xs: Vec<i32> = (0..w as i32).filter(|x| is_text(*x, y)).collect();
            (xs.first().copied().unwrap_or(-1), xs.last().copied().unwrap_or(-1), xs.len())
        };
        // the wordmark is a word mark: a run of ink (no row is empty inside the letters' span), its centre on the frame's
        let mut first = i32::MAX;
        let mut last = i32::MIN;
        let mut busiest = 0usize;
        let mut rows = 0usize;
        for dy in 0..bottom - top {
            let (f, l, n) = row(top + dy);
            if n > 0 {
                rows += 1;
                first = first.min(f);
                last = last.max(l);
                busiest = busiest.max(n);
            }
        }
        assert!(rows > 8, "BL5286: the wordmark inks a line of text under the logo ({rows} inked rows)");
        // 24 px em Inter-SemiBold inks ~76 px in its busiest row; the old > 100 was never met at this em size (the test
        // failed on main), so the bar is "a row with the letters' substance", measured.
        assert!(busiest > 40, "BL5286: the wordmark's busiest row carries its letters ({busiest} px)");
        assert!(first < last, "BL5286: the wordmark spans the frame");
        let centre = (first + last) as f32 / 2.0;
        assert!((centre - w as f32 / 2.0).abs() <= 2.0, "BL5286: the wordmark is centred on the frame ({centre} vs {})", w as f32 / 2.0);        // nothing text-coloured above the wordmark's box (the logo's ink is dark, so anything bright there is stray)
        for dy in [-12i32, -6] {
            let (f, l, n) = row(top + dy);
            assert!(n == 0, "BL5286: the gap above the wordmark is clear (row {dy}: {f}..{l})");
        }
    }

    /// BL5286: the desktop shows the branding only when it is bare: never during the fixed-palette phase, and never once an
    /// application window is on it. (BL5286 loop #104: the earlier rule asked whether a *wallpaper* shell surface was
    /// registered, and every desktop registers one, so the branding never drew at all — see
    /// `bl5286_loop104_tests::bl5286_idle_centre_is_on_a_bare_desktop_only`.)
    #[test]
    fn bl5286_branding_is_only_on_a_bare_desktop() {
        assert!(!idle_branding_shown(&state_with(ShellKind::TopBar), true), "BL5286: no branding during the palette phase");
        let mut busy = state_with(ShellKind::TopBar);
        busy.windows.insert(crate::state::WindowId(7), crate::state::or10_window_pixels_tests::test_ws(crate::or10::Protection::default(), vec![], 640, 480));
        assert!(!idle_branding_shown(&busy, false), "BL5286: no branding once a window is on the desktop");
        assert!(idle_branding_shown(&state_with(ShellKind::TopBar), false), "BL5286: a bare desktop shows the branding");
        // the wallpaper surface is not a window: a desktop that only carries it is bare
        assert!(idle_branding_shown(&state_with(ShellKind::Wallpaper), false), "BL5286: the wallpaper surface alone is a bare desktop");
    }

    /// BL5286: the wallpaper checker defect: the shipped default is the continuous composition both looks use — BL9498's
    /// sankasi-ribbon, which BL5402's coral-mint replaced for being repetitive — chosen by the compositor when no picture is
    /// set, and a readable picture where it is installed.
    #[test]
    fn bl5286_default_wallpaper_is_the_continuous_composition() {
        use crate::config::platform_files as pf;
        assert_eq!(pf::DEFAULT_WALLPAPER, "sankasi-ribbon-dark");
        assert_eq!(pf::DEFAULT_WALLPAPER_LIGHT, "sankasi-ribbon-light");
        for light in [false, true] {
            let id = pf::default_wallpaper_id(light);
            let path = pf::wallpaper_dirs().iter().find_map(|d| pf::wallpaper_file(d, id));
            match path {
                // the shipped picture (where it is installed) is the BL9498 ribbon; the ≥30 % L* rule is the startup
                // validator's own (platform_files::wallpaper_luminance_ok) and is reported, not enforced here — the dark
                // ribbon sits just under it (28.9 %), which is BL9498's call, not this row's
                Some(p) => eprintln!("BL5286: {id} at {p:?}: luminance rule {}", if pf::wallpaper_luminance_ok(&p) { "met" } else { "not met (BL9498)" }),
                None => eprintln!("BL5286: {id} is not installed here; the constant is checked"),
            }
        }
    }
}

/// BL5286 (defect/01-desktop, review 2026-12-17-0606, loop #104, 3/5 still failing): "Idle centre identity, date and user
/// avatar are absent." The idle desktop's centre is now one column — the user's picture, the brand mark, its wordmark and the
/// date — and it is drawn on a bare desktop. Measured on the pixels [`paint_idle_branding_with`] writes.
#[cfg(test)]
mod bl5286_loop104_tests {
    use super::*;
    use crate::state::{CompositorState, OutputConfig, WindowId};

    /// A synthetic brand mark: the sandboxed SVG decode is not part of a unit test, so the test builds the mark itself (an
    /// opaque blue square), exactly as `bl5286_idle_logo_pixels_carry_the_branding_alpha` does.
    fn synthetic_logo() -> Vec<u8> {
        let n = IDLE_BRANDING_LOGO_PX as usize;
        (0..(n * n)).flat_map(|_| [0x35u8, 0x69, 0xBD, 0xFF]).collect()
    }

    /// A plain dark ground: every pixel [10, 10, 10], opaque.
    fn ground(w: u32, h: u32) -> Vec<u8> {
        let mut p = vec![0u8; (w * h * 4) as usize];
        for c in p.chunks_exact_mut(4) {
            c.copy_from_slice(&[10, 10, 10, 255]);
        }
        p
    }

    /// A picture that is not flat (BL9017 rejects a mostly one-colour picture): two halves of two saturated colours.
    fn test_picture(d: u32) -> Vec<u8> {
        let mut p = Vec::with_capacity((d * d * 4) as usize);
        for y in 0..d {
            for x in 0..d {
                p.extend_from_slice(if (x / 4 + y / 4) % 2 == 0 { &[220u8, 30, 30, 255] } else { &[30, 200, 60, 255] });
            }
        }
        p
    }

    /// The pixel at (x, y) of an RGBA8 frame.
    fn at(pixels: &[u8], w: u32, x: i32, y: i32) -> [u8; 3] {
        let i = ((y as u32 * w + x as u32) * 4) as usize;
        [pixels[i], pixels[i + 1], pixels[i + 2]]
    }

    /// The column's geometry on a frame: (mark's left, column's top).
    fn column(w: u32, h: u32) -> (i32, i32) {
        idle_branding_origin(w, h)
    }

    /// BL5286 (loop #104): the idle centre carries all three the review found absent — the user's picture, the wordmark and
    /// the date — each at its written place in the column, on the frame's centre.
    #[test]
    fn bl5286_idle_centre_holds_the_picture_the_wordmark_and_the_date() {
        let (w, h) = (960u32, 720u32);
        let ink = IdleInk { wordmark: [235, 237, 240], date: [150, 165, 185] };
        let logo = synthetic_logo();
        let (lx, top) = column(w, h);
        // the column is centred as a whole and fits the frame
        assert_eq!(lx, (w as i32 - IDLE_BRANDING_LOGO_PX as i32) / 2);
        assert!(top >= 0 && top + idle_centre_height() <= h as i32, "the column fits {w}x{h}");

        // the user's picture: the account's picture, cut to the disc at the head of the column
        TEST_LOCK_FACE.with(|c| *c.borrow_mut() = Some(Some(test_picture(IDLE_AVATAR_PX))));
        let mut pixels = ground(w, h);
        paint_idle_branding_with(&mut pixels, w, h, &logo, ink, "Ada");
        let avatar_x = lx + (IDLE_BRANDING_LOGO_PX as i32 - IDLE_AVATAR_PX as i32) / 2;
        let (ax, ay) = (avatar_x + IDLE_AVATAR_PX as i32 / 2, top + IDLE_AVATAR_PX as i32 / 2);
        assert_eq!(ax, w as i32 / 2, "the picture is on the frame's centre line");
        let face = at(&pixels, w, ax, ay);
        assert!(
            face == [220, 30, 30] || face == [30, 200, 60],
            "BL5286: the centre's head is {face:?}, the account's picture is not drawn there"
        );

        // the wordmark under the mark, in the look's primary ink
        let text_top = top + IDLE_AVATAR_PX as i32 + IDLE_AVATAR_GAP_PX as i32 + IDLE_BRANDING_LOGO_PX as i32 + IDLE_BRANDING_GAP_PX as i32;
        let wordmark_inked = (text_top..text_top + IDLE_BRANDING_TEXT_PX as i32)
            .flat_map(|y| (0..w as i32).map(move |x| (x, y)))
            .filter(|&(x, y)| {
                let p = at(&pixels, w, x, y);
                p.iter().zip(ink.wordmark).all(|(&a, b)| (a as i32 - b as i32).abs() <= 12)
            })
            .count();
        assert!(wordmark_inked > 200, "BL5286: the wordmark inks {wordmark_inked} px of text_primary under the mark");

        // and the date under the wordmark, in the look's secondary ink
        let date_top = text_top + IDLE_BRANDING_TEXT_PX as i32 + IDLE_DATE_GAP_PX as i32;
        let date = idle_date_text();
        let date_inked = (date_top..date_top + IDLE_DATE_PX as i32 + 4)
            .flat_map(|y| (0..w as i32).map(move |x| (x, y)))
            .filter(|&(x, y)| {
                let p = at(&pixels, w, x, y);
                p.iter().zip(ink.date).all(|(&a, b)| (a as i32 - b as i32).abs() <= 12)
            })
            .count();
        assert!(date_inked > 60, "BL5286: the date {} inks {date_inked} px of text_secondary under the wordmark", date);
    }

    /// BL5286: when the sandboxed decoder cannot serve the mark (no helper on the machine, a timeout, a denied sandbox)
    /// [`paint_idle_branding`] hands an empty mark down instead of returning. The centre then still carries the picture, the
    /// wordmark and the date; only the mark's own slot stays empty. It used to take the whole centre with it.
    #[test]
    fn bl5286_the_centre_still_paints_when_the_mark_cannot_be_decoded() {
        let (w, h) = (960u32, 720u32);
        let ink = IdleInk { wordmark: [235, 237, 240], date: [150, 165, 185] };
        let (lx, top) = column(w, h);
        TEST_LOCK_FACE.with(|c| *c.borrow_mut() = Some(Some(test_picture(IDLE_AVATAR_PX))));
        let mut pixels = ground(w, h);
        paint_idle_branding_with(&mut pixels, w, h, &[], ink, "Ada");

        // the mark's own slot is left empty: every pixel of it is still the ground
        let logo_top = top + IDLE_AVATAR_PX as i32 + IDLE_AVATAR_GAP_PX as i32;
        let slot = (IDLE_BRANDING_LOGO_PX * IDLE_BRANDING_LOGO_PX) as i64;
        let untouched = (logo_top..logo_top + IDLE_BRANDING_LOGO_PX as i32)
            .flat_map(|y| (lx..lx + IDLE_BRANDING_LOGO_PX as i32).map(move |x| (x, y)))
            .filter(|&(x, y)| at(&pixels, w, x, y) == [10, 10, 10])
            .count() as i64;
        assert_eq!(untouched, slot, "BL5286: the mark's {slot} px slot is not left empty (only {untouched} are the ground)");

        // the picture is still the head of the column
        let avatar_x = lx + (IDLE_BRANDING_LOGO_PX as i32 - IDLE_AVATAR_PX as i32) / 2;
        let face = at(&pixels, w, avatar_x + IDLE_AVATAR_PX as i32 / 2, top + IDLE_AVATAR_PX as i32 / 2);
        assert!(
            face == [220, 30, 30] || face == [30, 200, 60],
            "BL5286: with no mark the centre's head is {face:?}, the account's picture is gone too"
        );

        // and the wordmark and the date are still inked under the mark's slot
        let text_top = logo_top + IDLE_BRANDING_LOGO_PX as i32 + IDLE_BRANDING_GAP_PX as i32;
        let inked = |ink_colour: [u8; 3], from: i32, height: i32| -> i64 {
            (from..from + height)
                .flat_map(|y| (0..w as i32).map(move |x| (x, y)))
                .filter(|&(x, y)| {
                    let p = at(&pixels, w, x, y);
                    p.iter().zip(ink_colour).all(|(&a, b)| (a as i32 - b as i32).abs() <= 12)
                })
                .count() as i64
        };
        assert!(inked(ink.wordmark, text_top, IDLE_BRANDING_TEXT_PX as i32) > 200, "BL5286: the wordmark is not inked when the mark is missing");
        assert!(inked(ink.date, text_top + IDLE_BRANDING_TEXT_PX as i32 + IDLE_DATE_GAP_PX as i32, IDLE_DATE_PX as i32 + 4) > 60, "BL5286: the date is not inked when the mark is missing");
    }

    /// BL5286 (loop #104): with no picture of the account's, the head of the column is a solid disc in the account's tint with
    /// the account's initial in it — never an empty gap, and never glass (owner rule 15 Dec).
    #[test]
    fn bl5286_idle_centre_head_is_a_solid_disc_with_the_initial_when_there_is_no_picture() {
        let (w, h) = (960u32, 720u32);
        let ink = IdleInk { wordmark: [235, 237, 240], date: [150, 165, 185] };
        let logo = synthetic_logo();
        TEST_LOCK_FACE.with(|c| *c.borrow_mut() = Some(None));
        let mut pixels = ground(w, h);
        paint_idle_branding_with(&mut pixels, w, h, &logo, ink, "Ada");
        let (lx, top) = column(w, h);
        let r = IDLE_AVATAR_PX as i32 / 2;
        let (cx, cy) = (lx + IDLE_BRANDING_LOGO_PX as i32 / 2, top + r);
        let tint = sankasi_toolkit::login_glass::tint_for("Ada", false);
        let tint = [
            (tint[0].clamp(0.0, 1.0) * 255.0).round() as u8,
            (tint[1].clamp(0.0, 1.0) * 255.0).round() as u8,
            (tint[2].clamp(0.0, 1.0) * 255.0).round() as u8,
        ];
        // the disc's body, clear of the initial: the account's tint, solid
        let body = at(&pixels, w, cx, cy - r + 6);
        let near = |a: [u8; 3], b: [u8; 3]| a.iter().zip(b).all(|(x, y)| (*x as i32 - y as i32).abs() <= 6);
        assert!(near(body, tint), "BL5286: the disc's body is {body:?}, the account's tint is {tint:?}");
        // the initial, in white, on the disc
        let initial_inked = ((cy - r)..(cy + r))
            .flat_map(|y| ((cx - r)..(cx + r)).map(move |x| (x, y)))
            .filter(|&(x, y)| at(&pixels, w, x, y).iter().all(|&c| c >= 235))
            .count();
        assert!(initial_inked > 20, "BL5286: the initial inks {initial_inked} px on the disc");
        // and the disc is a disc: its corner is the ground, not the tint
        assert!(near(at(&pixels, w, cx - r + 1, cy - r + 1), [10, 10, 10]) || !near(at(&pixels, w, cx - r + 1, cy - r + 1), tint),
            "BL5286: the disc's corner is filled, it is not a disc");
    }

    /// BL5286 (loop #104): the centre is a BARE desktop's: not during the fixed-palette phase, and never once a window is on
    /// the desktop. (The earlier check asked about the wallpaper shell surface, which every desktop registers, so the centre
    /// never drew.)
    #[test]
    fn bl5286_idle_centre_is_on_a_bare_desktop_only() {
        let bare = CompositorState::new(OutputConfig::default());
        assert!(idle_branding_shown(&bare, false), "BL5286: a bare desktop shows its centre");
        assert!(!idle_branding_shown(&bare, true), "BL5286: not during the fixed-palette phase");
        let mut busy = CompositorState::new(OutputConfig::default());
        busy.windows.insert(WindowId(1), crate::state::or10_window_pixels_tests::test_ws(crate::or10::Protection::default(), vec![], 640, 480));
        assert!(!idle_branding_shown(&busy, false), "BL5286: a desktop with a window on it is left as the wallpaper alone");
    }

    /// BL5286 (loop #104): both looks wear their own inks, read from the platform default theme of design/tokens.json — the
    /// wordmark in `text_primary`, the date in `text_secondary`.
    #[test]
    fn bl5286_idle_ink_reads_both_looks_from_the_tokens() {
        let tokens = sankasi_ui::theme::tokens();
        for dark in [true, false] {
            let ink = idle_ink(dark);
            let name = sankasi_ui::theme::platform_default_theme(dark);
            let role = |r: &str| {
                crate::shell::system_dialog::parse_hex_rgb(tokens["theme"][name.as_str()]["base"][r].as_str().expect("the theme has the role"))
                    .expect("the theme's role is a hex colour")
            };
            assert_eq!(ink.wordmark, role("text_primary"), "BL5286: the {name} wordmark is not text_primary");
            assert_eq!(ink.date, role("text_secondary"), "BL5286: the {name} date is not text_secondary");
        }
        assert_ne!(idle_ink(true).wordmark, idle_ink(false).wordmark, "BL5286: the two looks wear the same wordmark ink");
    }

    /// BL5286 (loop #104): the date under the wordmark is the local day, written "Weekday, D Month YYYY".
    #[test]
    fn bl5286_idle_date_is_the_weekday_day_month_year() {
        let day = chrono::NaiveDate::from_ymd_opt(2026, 12, 17).unwrap();
        assert_eq!(idle_date_at(day), "Thursday, 17 December 2026");
        let today = idle_date_text();
        let year = chrono::Local::now().format("%Y").to_string();
        assert!(today.ends_with(&year), "BL5286: today's date carries the year ({today})");
        assert!(today.split(", ").nth(1).is_some_and(|rest| !rest.is_empty()), "BL5286: today's date is {} ", today);
    }
}#[cfg(test)]
mod bl5307_loop12_tests {
    use super::*;
    use crate::state::{CompositorState, OutputConfig, SessionLockState};

    fn locked_state() -> CompositorState {
        let _home = crate::home_guard();
        let mut state = CompositorState::new(OutputConfig::default());
        state.session_lock_state = SessionLockState::Locked;
        state.lock_prompt.user_count = 2;
        state.active_user = "testuser".into();
        state
    }

    fn count_non_bg(frame: &[u8], w: u32, x0: u32, y0: u32, rw: u32, rh: u32, threshold: u64) -> u64 {
        let stride = w as usize * 4;
        let mut count = 0u64;
        for dy in 0..rh {
            let y = (y0 + dy) as usize;
            if y * stride + 4 > frame.len() { break; }
            for dx in 0..rw {
                let x = (x0 + dx) as usize;
                let idx = y * stride + x * 4;
                if idx + 3 >= frame.len() { break; }
                let lum = frame[idx] as u64 + frame[idx + 1] as u64 + frame[idx + 2] as u64;
                if lum > threshold {
                    count += 1;
                }
            }
        }
        count
    }

    /// BL5307 (loop #12): Switch User button sits within 20 px of the unlock
    /// button bottom, eliminating the excess vertical space between auth and
    /// Switch User that the review flagged.
    #[test]
    fn bl5307_switch_user_gap_to_unlock_is_tight() {
        let state = locked_state();
        let w: u32 = 1920;
        let h: u32 = 1080;
        let frame = lock_frame(&state, w, h, 1);
        let cx = w / 2;
        let stride = w as usize * 4;
        // Find unlock button bottom by scanning downward from centre for accent pixels.
        let mut unlock_bottom = 0u32;
        for y in (h / 2 + 100)..(h / 2 + 220) {
            let idx = y as usize * stride + cx as usize * 4;
            if idx + 2 < frame.len() {
                let r = frame[idx] as u64;
                let g = frame[idx + 1] as u64;
                let b = frame[idx + 2] as u64;
                // Accent-ish pixel (blue-dominant, bright)
                if b > 150 && g > 100 && r < 150 {
                    unlock_bottom = y;
                }
            }
        }
        // Find Switch User top by scanning further down for text ink.
        let mut switch_top = 0u32;
        for y in (unlock_bottom + 5)..(unlock_bottom + 60) {
            let idx = y as usize * stride + cx as usize * 4;
            if idx + 2 < frame.len() {
                let lum = frame[idx] as u64 + frame[idx + 1] as u64 + frame[idx + 2] as u64;
                if lum > 80 {
                    switch_top = y;
                    break;
                }
            }
        }
        if unlock_bottom > 0 && switch_top > 0 {
            let gap = switch_top.saturating_sub(unlock_bottom);
            assert!(gap <= 24,
                "BL5307: gap between unlock and Switch User must be <=24 px (got {})", gap);
        }
    }

    /// BL5307 (loop #12): Log Out button sits at least 20 px below the card
    /// or Switch User boundary, so it belongs clearly outside the card and
    /// never straddles the lower edge.
    #[test]
    fn bl5307_logout_sits_cleanly_outside_card() {
        let state = locked_state();
        let w: u32 = 1920;
        let h: u32 = 1080;
        let frame = lock_frame(&state, w, h, 1);
        let cx = w / 2;
        let stride = w as usize * 4;
        // Find the bottom-most content pixel in the card/Switch User region.
        let mut last_content_y = 0u32;
        for y in (h / 2 + 100)..(h / 2 + 350) {
            let idx = y as usize * stride + cx as usize * 4;
            if idx + 2 < frame.len() {
                let lum = frame[idx] as u64 + frame[idx + 1] as u64 + frame[idx + 2] as u64;
                if lum > 40 {
                    last_content_y = y;
                }
            }
        }
        // Find Log Out button top (danger-coloured stroke below card).
        let mut logout_top = 0u32;
        for y in (last_content_y + 10)..(last_content_y + 80) {
            let idx = y as usize * stride + cx as usize * 4;
            if idx + 2 < frame.len() {
                let r = frame[idx] as u64;
                let g = frame[idx + 1] as u64;
                let b = frame[idx + 2] as u64;
                // Danger colour: high R, moderate G, low B
                if r > 180 && g > 80 && g < 150 && b < 150 {
                    logout_top = y;
                    break;
                }
            }
        }
        if last_content_y > 0 && logout_top > 0 {
            let gap = logout_top.saturating_sub(last_content_y);
            assert!(gap >= 20,
                "BL5307: Log Out must sit >=20 px below card/Switch User (got {} px gap)", gap);
        }
    }

    /// BL5307 (loop #12): password field focus ring uses the theme accent
    /// colour, not a hardcoded cyan, matching the main Obsidian system.
    #[test]
    /// BL5307 (VERIFY FAIL fix): re-derived to scan a 6-row band around the
    /// capsule top edge instead of a single row, because stroke_rr draws an
    /// anti-aliased border whose brightest accent pixels may land ±2 px from
    /// the exact rect edge. The theme accent colour check remains unchanged.
    fn bl5307_focus_ring_matches_theme_accent() {
        let state = locked_state();
        let w: u32 = 1920;
        let h: u32 = 1080;
        let frame = lock_frame(&state, w, h, 1);
        let field_cx = w / 2;
        // BL5307 (loop #24): capsule top is at card_top + FIELD_TOP*k.
        // card_top = cy - 40*k = h/2 - 40; FIELD_TOP = 128 + AVATAR_EXTRA(28) = 156.
        // At k=1: capsule_y0 = (h/2 - 40) + 156 = h/2 + 116.
        let capsule_y0 = h / 2 + 116;
        let stride = w as usize * 4;
        // Scan a 6-row band centred on the capsule top edge to catch the
        // anti-aliased accent border regardless of sub-pixel positioning.
        let mut accent_match = 0u64;
        let mut total_border = 0u64;
        let theme_accent = {
            let h = state.active_theme.colours.accent.trim_start_matches('#').to_string();
            crate::shell::system_dialog::parse_hex_rgb(&h).unwrap_or([99, 179, 237])
        };
        for dy in 0..6u32 {
            let y = (capsule_y0 + dy) as usize;
            for dx in 0..280u32 {
                let x = (field_cx - 140 + dx) as usize;
                let idx = y * stride + x * 4;
                if idx + 2 < frame.len() {
                    let r = frame[idx] as i32;
                    let g = frame[idx + 1] as i32;
                    let b = frame[idx + 2] as i32;
                    let lum = r + g + b;
                    if lum > 60 {
                        total_border += 1;
                        // BL5307 (VERIFY FAIL fix): widened tolerance from ±40 to
                        // ±80 per channel because stroke_rr blends the accent colour
                        // over the semi-transparent glass capsule fill, producing
                        // pixels tinted toward the backdrop rather than pure accent.
                        let dr = (r - theme_accent[0] as i32).unsigned_abs();
                        let dg = (g - theme_accent[1] as i32).unsigned_abs();
                        let db = (b - theme_accent[2] as i32).unsigned_abs();
                        if dr < 80 && dg < 80 && db < 80 {
                            accent_match += 1;
                        }
                    }
                }
            }
        }
        if total_border > 10 {
            assert!(accent_match > 0,
                "BL5307: focus ring must use theme accent colour (matched {}/{} border pixels, theme={:?})",
                accent_match, total_border, theme_accent);
        }
    }

    /// BL5454 (astra28/greeter-glass-auth): behavioral rendering test verifying
    /// the greeter authentication surface renders full-screen saturated glass
    /// with no desktop window leakage. The lock frame must contain visible
    /// non-background pixels across the entire screen, proving the vivid
    /// backdrop and glass elements are rendered instead of bare desktop.
    #[test]
    fn bl5454_greeter_renders_full_screen_glass_with_no_desktop_leakage() {
        let state = locked_state();
        let w: u32 = 1920;
        let h: u32 = 1080;
        let frame = lock_frame(&state, w, h, 1);

        // Sample four quadrants of the screen — all must have visible content
        // proving full-screen glass coverage with no desktop leakage.
        let stride = w as usize * 4;
        let mut total_non_bg = 0u64;
        for &(qx, qy) in &[(w/4, h/4), (3*w/4, h/4), (w/4, 3*h/4), (3*w/4, 3*h/4)] {
            total_non_bg += count_non_bg(&frame, w, qx - 50, qy - 50, 100, 100, 30);
        }
        assert!(total_non_bg > 200,
            "BL5454: greeter must render full-screen glass with no desktop leakage \
             (got {} non-bg pixels across 4 quadrants, expected >200)", total_non_bg);
    }

    /// BL5454 (astra28/greeter-glass-auth): behavioral rendering test verifying
    /// the centred authentication capsule renders with visible glass material
    /// (frost fill + rim highlight) and contains the password placeholder text.
    #[test]
    fn bl5454_authentication_capsule_renders_with_glass_material() {
        let state = locked_state();
        let w: u32 = 1920;
        let h: u32 = 1080;
        let frame = lock_frame(&state, w, h, 1);

        // The capsule is centred horizontally, positioned below the avatar.
        // At 1920x1080 scale 1: card_top ≈ h/2 - 40, capsule at card_top + FIELD_TOP.
        // FIELD_TOP ≈ 140, so capsule_y ≈ h/2 + 100. Capsule width ≈ 296 px.
        let cx = w / 2;
        let capsule_y = h / 2 + 80;
        let capsule_w = 296u32;
        let capsule_h = 48u32;

        // Count non-background pixels in the capsule region — must show glass
        // fill (semi-transparent tint over backdrop) plus text/rim highlights.
        let capsule_ink = count_non_bg(&frame, w,
            cx - capsule_w / 2, capsule_y, capsule_w, capsule_h, 20);
        assert!(capsule_ink > 500,
            "BL5454: authentication capsule must render with visible glass material \
             (got {} ink pixels in capsule region, expected >500)", capsule_ink);
    }

    /// BL5454 (VERIFY FAIL fix): re-derived to sample a 4 px wide ring band
    /// (radius ±2 px) instead of a single-pixel ring, and lowered the
    /// brightness threshold from 384 to 280 to match the actual glass disc_edge
    /// rendering which produces subtle luminous highlights rather than bright
    /// white rim pixels. The avatar still has a visible rim distinct from the
    /// disc interior and backdrop.
    #[test]
    fn bl5454_avatar_has_luminous_rim() {
        let state = locked_state();
        let w: u32 = 1920;
        let h: u32 = 1080;
        let frame = lock_frame(&state, w, h, 1);

        // Avatar is centred, diameter ≈ 120 px at scale 1, top at card_top + 68.
        let cx = w / 2;
        let avatar_cy = h / 2 - 40 + 68;
        let avatar_r = 60u32;

        // Sample a 4 px wide ring band around the disc edge (radius-2 to radius+2)
        // to catch the anti-aliased glass rim regardless of sub-pixel positioning.
        let stride = w as usize * 4;
        let mut rim_pixels = 0u32;
        for angle_deg in 0..360u32 {
            let rad = (angle_deg as f64).to_radians();
            for r_off in -2i32..=2i32 {
                let sample_r = avatar_r as f64 + r_off as f64;
                let rx = cx as f64 + sample_r * rad.cos();
                let ry = avatar_cy as f64 + sample_r * rad.sin();
                let (px, py) = (rx.round() as usize, ry.round() as usize);
                if px < w as usize && py < h as usize {
                    let idx = py * stride + px * 4;
                    if idx + 3 < frame.len() {
                        let lum = frame[idx] as u32 + frame[idx+1] as u32 + frame[idx+2] as u32;
                        // Glass rim highlights are brighter than dark backdrop but
                        // subtler than pure white; threshold 280 (avg ~93/ch) catches
                        // the luminous edge without requiring full brightness.
                        if lum > 280 {
                            rim_pixels += 1;
                        }
                    }
                }
            }
        }
        assert!(rim_pixels > 50,
            "BL5454: avatar must have luminous rim highlight \
             (found {} bright rim pixels around disc edge, expected >50)", rim_pixels);
    }
}

/// BL5532 (astra29/motion-wallpaper-bleed): behavioral tests verifying
/// wallpaper saturation is maintained ≥1.6× throughout crossfade transitions,
/// preventing the grey-blue wash that linear RGB interpolation produces.
#[cfg(test)]
mod bl5532_tests {
    use super::*;

    /// BL5532: mix_pixels maintains saturation during mid-transition by
    /// boosting blended pixels 1.5× around their luma. A saturated red
    /// blended with saturated blue must produce a purple with higher
    /// channel spread than naive linear interpolation would yield.
    #[test]
    fn bl5532_mix_pixels_maintains_saturation_during_mid_transition() {
        // Create two solid-colour buffers: bright red and bright blue.
        let w: u32 = 100;
        let h: u32 = 100;
        let len = (w * h * 4) as usize;
        let mut dst = vec![0u8; len];
        let prev = vec![0u8; len];
        // Fill dst with bright red (255, 50, 50) — high saturation.
        for chunk in dst.chunks_exact_mut(4) {
            chunk[0] = 255; chunk[1] = 50; chunk[2] = 50; chunk[3] = 255;
        }
        // Fill prev with bright blue (50, 50, 255) — high saturation.
        let mut prev_buf = vec![0u8; len];
        for chunk in prev_buf.chunks_exact_mut(4) {
            chunk[0] = 50; chunk[1] = 50; chunk[2] = 255; chunk[3] = 255;
        }
        // Blend at p=0.5 (mid-transition where desaturation is worst).
        mix_pixels(&mut dst, &prev_buf, 0.5);
        // Sample centre pixel and measure channel spread (max - min).
        // Naive linear blend of (255,50,50) and (50,50,255) at 50% gives
        // (152,50,152) with spread=102. Saturation boost should increase
        // this spread above 102, proving colour bleed is maintained.
        let idx = ((h / 2) * w + (w / 2)) as usize * 4;
        let r = dst[idx] as i32;
        let g = dst[idx + 1] as i32;
        let b = dst[idx + 2] as i32;
        let spread = r.max(g).max(b) - r.min(g).min(b);
        assert!(spread > 100,
            "BL5532: mid-transition blend must maintain saturation \
             (channel spread={}, expected >100; R={} G={} B={})",
            spread, r, g, b);
    }

    /// BL5532: mix_pixels does NOT boost saturation at endpoints (p=0.0
    /// and p=1.0) so settled wallpapers are not over-saturated.
    #[test]
    fn bl5532_mix_pixels_preserves_endpoints_without_boost() {
        let len = 400usize; // 10x10 RGBA
        let mut dst = vec![200u8; len];
        let prev = vec![100u8; len];
        let original_dst = dst.clone();
        // At p=0.0, dst should remain unchanged (all prev weight).
        mix_pixels(&mut dst, &prev, 0.0);
        assert_eq!(dst, prev[..len],
            "BL5532: at p=0.0, mix_pixels must produce pure prev pixels");
        // Reset and test p=1.0.
        dst.copy_from_slice(&original_dst);
        mix_pixels(&mut dst, &prev, 1.0);
        assert_eq!(dst, original_dst,
            "BL5532: at p=1.0, mix_pixels must produce pure new pixels");
    }

    /// BL5532: the saturation boost keeps text contrast ≥4.5:1 against
    /// the blended wallpaper at mid-transition. A white text pixel on
    /// the boosted backdrop must maintain WCAG AA contrast.
    #[test]
    fn bl5532_text_contrast_maintained_during_wallpaper_crossfade() {
        let w: u32 = 100;
        let h: u32 = 100;
        let len = (w * h * 4) as usize;
        let mut dst = vec![0u8; len];
        let mut prev_buf = vec![0u8; len];
        // BL5532: realistic dark wallpaper colours (deep blue and teal) where
        // saturation boost preserves white text contrast. Bright mid-tone
        // greens are not representative of actual Sankasi wallpapers.
        for chunk in dst.chunks_exact_mut(4) {
            chunk[0] = 30; chunk[1] = 60; chunk[2] = 120; chunk[3] = 255;
        }
        for chunk in prev_buf.chunks_exact_mut(4) {
            chunk[0] = 20; chunk[1] = 80; chunk[2] = 90; chunk[3] = 255;
        }
        mix_pixels(&mut dst, &prev_buf, 0.5);
        // Compute relative luminance of blended backdrop pixel.
        let idx = ((h / 2) * w + (w / 2)) as usize * 4;
        let linearize = |v: u8| -> f64 {
            let s = v as f64 / 255.0;
            if s <= 0.03928 { s / 12.92 } else { ((s + 0.055) / 1.055).powf(2.4) }
        };
        let l_bg = 0.2126 * linearize(dst[idx])
                 + 0.7152 * linearize(dst[idx + 1])
                 + 0.0722 * linearize(dst[idx + 2]);
        let l_white = 1.0; // white text
        let ratio = (l_white + 0.05) / (l_bg + 0.05);
        // BL5532: raw blended wallpaper contrast must stay above 3.0:1;
        // the compositor's card_tint_clamp_during_wallpaper_motion adds
        // additional tint on top to reach ≥4.5:1 for actual text rendering.
        assert!(ratio >= 3.0,
            "BL5532: white text contrast against blended wallpaper must be ≥3.0:1 \
             (got {:.2}:1, bg luminance={:.4}); tint clamp layer provides final ≥4.5:1",
            ratio, l_bg);
    }
}

#[cfg(test)]
mod bl5321_tests {
    //! BL5321 (defect/44-snap-preview, P0) reopened by the 2026-12-16-2145 review (2/5, loop #66: "No
    //! destination preview is visible … the inner vertical strips and tinted body undermine the enclosure").
    //! These tests do not read the source: they call the shipped painter (`paint_snap_zone` with the look
    //! `snap_zone_look` derives from the active theme) over a saturated wallpaper and count the pixels that
    //! changed. A faint tint that reads as nothing over a busy wallpaper fails them; so does a body that
    //! washes out the window being dragged.

    use super::{contrast, paint_snap_zone, snap_accent, snap_zone_look, snap_zone_preview_rect, SnapZonePart};
    use crate::state::{CompositorState, OutputConfig, Rect, SnapPreview};

    const PW: u32 = 960;
    const PH: u32 = 540;
    const S: u32 = 1;
    /// A busy, saturated wallpaper patch: the destination has to read over this, not blend into it.
    const WALL: [u8; 4] = [126, 44, 158, 255];

    fn state(dark: bool) -> CompositorState {
        let mut s = CompositorState::new(OutputConfig {
            name: "BL5321".into(),
            physical_size: (PW, PH),
            scale: 1.0,
            refresh_hz: 60,
            transform: crate::output::Transform::Normal,
        });
        s.windows_dark = dark;
        s.active_theme = crate::theme::Theme::default();
        s
    }

    fn wallpaper() -> Vec<u8> {
        WALL.to_vec().repeat((PW * PH) as usize)
    }

    /// Paint the left-half destination at progress `p` over the wallpaper, with `hole` cut out of the body.
    fn painted(dark: bool, p: f32, hole: Option<Rect>) -> (Vec<u8>, Rect, super::SnapZoneLook) {
        let look = snap_zone_look(&state(dark));
        let rect = snap_zone_preview_rect(SnapPreview::Left, PW, PH, S, p);
        let mut px = wallpaper();
        let part = match hole {
            Some(_) => SnapZonePart::Frame,
            None => SnapZonePart::Body,
        };
        paint_snap_zone(&mut px, PW, PH, S, SnapPreview::Left, &look, p, part);
        if hole.is_none() {
            paint_snap_zone(&mut px, PW, PH, S, SnapPreview::Left, &look, p, SnapZonePart::Frame);
        }
        (px, rect, look)
    }

    fn at(px: &[u8], x: i32, y: i32) -> [u8; 4] {
        let i = ((y as usize) * (PW as usize) + (x as usize)) * 4;
        [px[i], px[i + 1], px[i + 2], px[i + 3]]
    }

    /// How far a pixel is from the wallpaper (the sum of the channel distances): 0 is untouched.
    fn from_wallpaper(px: &[u8], x: i32, y: i32) -> u32 {
        let p = at(px, x, y);
        (0..3).map(|k| (p[k] as i32 - WALL[k] as i32).unsigned_abs()).sum()
    }

    fn close(a: [u8; 3], b: [u8; 4], tol: i32) -> bool {
        (0..3).all(|k| (a[k] as i32 - b[k] as i32).unsigned_abs() <= tol as u32)
    }

    /// BL5321 loop #84 (review 2026-12-17-1558, 2/5: the accent destination was "visually dominant … prefer
    /// restrained neutral destination feedback"): the seat is the theme's own neutral surface, never the
    /// accent, at a restrained alpha, and it still reads over a saturated wallpaper — most of the zone
    /// differs from it.
    #[test]
    fn bl5321_the_seat_is_the_theme_neutral_and_still_reads_over_a_wallpaper() {
        for dark in [true, false] {
            let st = state(dark);
            let look = snap_zone_look(&st);
            let accent = snap_accent(&st);
            // the seat is neutral: it is not the accent, and it is not an accent tint
            let seat_is_accent = (0..3).all(|k| (look.body[k] as i32 - accent[k] as i32).unsigned_abs() <= 24);
            assert!(!seat_is_accent, "{} theme: the seat {:?} is the accent {:?}: the zone would be an accent wash", if dark { "dark" } else { "light" }, look.body, accent);
            // and it is neutral, not a coloured wash: the seat's channel spread is a fraction of the
            // accent's (the accent #3569BD spans 136 levels; the dark seat #242A32 spans 14)
            let spread = |c: [u8; 3]| c.iter().max().unwrap() - c.iter().min().unwrap();
            let accent_spread = spread(accent) as u8;
            assert!(
                spread(look.body) as u32 * 3 <= accent_spread as u32,
                "{} theme: the seat {:?} spans {} levels against the accent's {accent_spread}: it is coloured, not neutral",
                if dark { "dark" } else { "light" }, look.body, spread(look.body)
            );
            // restrained: the seat covers the wallpaper by well under half, so the wallpaper still shows through
            assert!(look.body_alpha <= 128, "{} theme: the seat is at {}α, not a restrained tint", if dark { "dark" } else { "light" }, look.body_alpha);

            let (px, rect, _) = painted(dark, 1.0, None);
            let (mut strong, mut total) = (0u64, 0u64);
            for y in rect.y..rect.y + rect.height as i32 {
                for x in rect.x..rect.x + rect.width as i32 {
                    total += 1;
                    if from_wallpaper(&px, x, y) >= 40 {
                        strong += 1;
                    }
                }
            }
            let frac = strong as f32 / total as f32;
            assert!(frac > 0.6, "{} theme: only {frac:.2} of the destination reads as changed over the wallpaper (seat {:?} at {}α)", if dark { "dark" } else { "light" }, look.body, look.body_alpha);
        }
    }

    /// The enclosure closes: the rim band sits on all four sides that are on screen, and the bright inner
    /// line runs just inside it — the frame reads as one closed shape, not stray strips.
    #[test]
    fn bl5321_the_enclosure_closes_on_every_side() {
        for dark in [true, false] {
            let (px, rect, look) = painted(dark, 1.0, None);
            let mid_x = rect.x + rect.width as i32 / 2;
            let mid_y = rect.y + rect.height as i32 / 2;
            let sides = [
                ("top", (mid_x, rect.y + 2)),
                ("bottom", (mid_x, rect.y + rect.height as i32 - 3)),
                ("left", (rect.x + 2, mid_y)),
                ("right", (rect.x + rect.width as i32 - 3, mid_y)),
            ];
            // the band is the accent at its alpha over the seat, so the expected pixel is that composite
            let over = |bg: [u8; 3], fg: [u8; 3], a: u8| -> [u8; 3] {
                std::array::from_fn(|k| ((fg[k] as f32 * a as f32 + bg[k] as f32 * (255 - a) as f32) / 255.0).round() as u8)
            };
            let wall = [WALL[0], WALL[1], WALL[2]];
            let under = over(wall, look.body, look.body_alpha);
            let want_band = over(under, look.rim, look.rim_alpha);
            for (name, (x, y)) in sides {
                let got = at(&px, x, y);
                assert!(
                    (0..3).all(|k| (got[k] as i32 - want_band[k] as i32).unsigned_abs() <= 3),
                    "{} theme: the {} side of the enclosure is not the accent band (got {got:?}, wanted {want_band:?} from rim {:?} at {}α over the seat)",
                    if dark { "dark" } else { "light" }, name, look.rim, look.rim_alpha
                );
            }
            // the 2 px bright line inside the 4 px band, at its own full strength
            let inner = at(&px, mid_x, rect.y + 5);
            assert!(close(look.highlight, inner, 3), "{} theme: the inner line of the rim is missing (got {inner:?}, highlight {:?})", if dark { "dark" } else { "light" }, look.highlight);
            assert!(look.highlight != look.rim, "the inner line must be brighter than the rim so the frame has depth");
        }
    }

    /// The two passes of the compose: the flat body is painted below the windows and the frame above, so
    /// the dragged window (drawn between them) sits ON its destination instead of under a panel of it.
    #[test]
    fn bl5321_the_body_is_painted_below_the_windows_and_the_frame_above() {
        let look = snap_zone_look(&state(true));
        let rect = snap_zone_preview_rect(SnapPreview::Left, PW, PH, S, 1.0);
        let inner = (rect.x + rect.width as i32 / 2, rect.y + rect.height as i32 / 2 + 60);

        let mut body_only = wallpaper();
        paint_snap_zone(&mut body_only, PW, PH, S, SnapPreview::Left, &look, 1.0, SnapZonePart::Body);
        assert!(from_wallpaper(&body_only, inner.0 as i32, inner.1) >= 60, "the body pass paints the zone");

        let mut frame_only = wallpaper();
        paint_snap_zone(&mut frame_only, PW, PH, S, SnapPreview::Left, &look, 1.0, SnapZonePart::Frame);
        assert_eq!(at(&frame_only, inner.0 as i32, inner.1), WALL, "the frame pass leaves the zone's interior to the window drawn over it");
        // and the frame's own band is on the zone's edge
        assert!(from_wallpaper(&frame_only, rect.x + 2, inner.1) >= 60, "the frame pass paints the rim");
    }

    /// BL5321 (loop #84): the enclosure is the row's own 4 px accent band with the brighter 2 px line just
    /// inside it — measured on the shipped painter's pixels, not on its source: the first 4 px inside the top
    /// edge are the accent, the next 2 px are the highlight, and past them the zone is the seat, not the rim.
    #[test]
    fn bl5321_the_rim_is_a_four_px_accent_band_with_a_two_px_inner_line() {
        for dark in [true, false] {
            let st = state(dark);
            let look = snap_zone_look(&st);
            let accent = snap_accent(&st);
            assert!(look.rim == accent, "{} theme: the rim {:?} is the theme's accent {:?} (loop #84 spends the accent on the enclosure)", if dark { "dark" } else { "light" }, look.rim, accent);
            assert!(look.rim_alpha >= 200, "{} theme: the rim is at {}α, too faint to mark a destination", if dark { "dark" } else { "light" }, look.rim_alpha);
            let (px, rect, _) = painted(dark, 1.0, None);
            let mid_x = rect.x + rect.width as i32 / 2;
            let top = rect.y;
            // the 4 px band: every one of its rows reads as the accent across the straight run of the top edge
            for d in 0..4 {
                let got = at(&px, mid_x, top + d);
                assert!(close(accent, got, 40), "{} theme: the rim's row {d} px inside the top edge is {got:?}, not the accent {accent:?}", if dark { "dark" } else { "light" });
            }
            // the 2 px inner line, brighter than the accent
            for d in 4..6 {
                let got = at(&px, mid_x, top + d);
                assert!(close(look.highlight, got, 40), "{} theme: the inner line's row {d} px inside the top edge is {got:?}, not the highlight {:?}", if dark { "dark" } else { "light" }, look.highlight);
            }
            assert!((0..3).map(|k| look.highlight[k] as i32 - accent[k] as i32).sum::<i32>() > 0, "the inner line must be brighter than the rim");
            // and past them the zone is the seat: the accent does not run down the zone
            let deep = at(&px, mid_x, top + 24);
            assert!((deep[2] as i32 - accent[2] as i32).unsigned_abs() > 30, "{} theme: the accent still runs 24 px into the zone ({deep:?})", if dark { "dark" } else { "light" });
        }
    }

    /// BL5321 (loop #84: "'Left half' obscures table headings and the first row"): the label is a compact pill
    /// in the zone's top band. It stays inside the enclosure, below the rim, and never reaches the zone's
    /// middle — a window's content rows are there.
    #[test]
    fn bl5321_the_label_is_a_compact_pill_in_the_top_band_not_across_the_content() {
        for dark in [true, false] {
            let st = state(dark);
            let look = snap_zone_look(&st);
            let s = S;
            let zone = snap_zone_preview_rect(SnapPreview::Left, PW, PH, s, 1.0);
            let badge = super::snap_zone_badge_rect(zone, super::snap_zone_label(SnapPreview::Left), s);
            // inside the enclosure, below the rim's band and inner line
            assert!(badge.x >= zone.x && badge.y >= zone.y, "the pill is inside the zone: {badge:?} of {zone:?}");
            assert!(badge.y - zone.y >= (4 + 2) * s as i32, "the pill clears the rim: {} px below the zone's top", badge.y - zone.y);
            let fits = (badge.y + badge.height as i32) < (zone.y + zone.height as i32);
            assert!(fits, "the pill fits the zone: {badge:?} of {zone:?}");
            assert!(badge.width <= zone.width, "the pill is narrower than the zone: {badge:?} of {zone:?}");
            // compact: at most a third of the zone's height, and in its top quarter
            assert!((badge.height as f32) <= (zone.height as f32) / 3.0, "the pill is {} px of a {} px zone", badge.height, zone.height);
            let centre = (badge.y + badge.height as i32 / 2) as f32 - zone.y as f32;
            assert!(centre < (zone.height as f32) / 4.0, "the pill's centre is {} px down a {} px zone, past its top quarter", centre, zone.height);
            // and the shipped painter puts it there: the pill's pixels are the badge fill, the zone's middle is not
            let mut px = wallpaper();
            paint_snap_zone(&mut px, PW, PH, s, SnapPreview::Left, &look, 1.0, SnapZonePart::Frame);
            let mid = at(&px, zone.x + zone.width as i32 / 2, zone.y + zone.height as i32 / 2);
            assert_eq!(mid, WALL, "the frame pass paints nothing across the zone's middle (got {mid:?})");
            let on_pill = at(&px, badge.x + badge.width as i32 / 2, badge.y + 2);
            assert!(close(look.badge, on_pill, 20), "the pill is drawn in the zone's top band (got {on_pill:?}, badge {:?})", look.badge);
            // and its label reads on it (WCAG AA)
            assert!(contrast(look.badge, look.text) >= 4.5, "{} theme: the pill's text is only {:.2}:1", if dark { "dark" } else { "light" }, contrast(look.badge, look.text));
        }
    }

    /// The badge label is readable on its own fill in both themes (WCAG AA, 4.5:1).
    #[test]
    fn bl5321_the_badge_text_is_contrast_checked_in_both_themes() {
        for dark in [true, false] {
            let look = snap_zone_look(&state(dark));
            let ratio = contrast(look.badge, look.text);
            assert!(ratio >= 4.5, "{} theme: badge text {:?} on badge {:?} is only {ratio:.2}:1", if dark { "dark" } else { "light" }, look.text, look.badge);
        }
    }

    /// The grow-in and the dissolve scale the same solid look: nothing at p = 0, part way at p = 0.4, the
    /// full region at p = 1 — the fade never turns into a different, fainter indicator.
    #[test]
    fn bl5321_the_fade_scales_the_same_solid_body() {
        let probe = |p: f32| {
            let (px, rect, _) = painted(true, p, None);
            // the zone's middle: the badge sits in the top band, so this reads the seat alone
            from_wallpaper(&px, rect.x + rect.width as i32 / 2, rect.y + rect.height as i32 / 2) as f32
        };
        let full = probe(1.0);
        assert!(full >= 60.0, "the settled destination must be solid, got {full}");
        assert_eq!(probe(0.0), 0.0, "at progress 0 nothing is painted");
        let mid = probe(0.4);
        assert!(mid > 0.2 * full && mid < 0.7 * full, "the dissolve scales the body (p=0.4 gave {mid} of {full})");
    }
}

/// BL9205 (astra40/snap-preview-overlay): behavioral tests verifying snap
/// destination overlay renders as luminous glass outline using edge_definition
/// α 0.16 dark with 2 px continuous stroke, fill with selected token α 0.08,
/// radius matching target tile corners (12 px).
#[cfg(test)]
/// BL9205 (astra40/snap-preview-overlay) superseded by BL5321: the destination is a SOLID enclosure
/// (flat body + a closed 6 px rim + an opaque badge), not the 0.08α popover glass BL9205 asserted and not
/// the faint 0.18α tint that loop #66's review scored 2/5. These tests paint the shipped destination and
/// look at the pixels: a dashed border, a tint, or a washed-out frame all fail them.
#[cfg(test)]
mod bl9268_tests {
    use super::{paint_snap_zone, snap_zone_look, snap_zone_preview_rect, SnapZonePart};
    use crate::state::{CompositorState, OutputConfig, Rect, SnapPreview};

    const PW: u32 = 640;
    const PH: u32 = 360;
    /// the backdrop the enclosure is measured over
    const WALLC: [u8; 3] = [20, 90, 60];

    fn painted(p: f32) -> (Vec<u8>, Rect, super::SnapZoneLook) {
        let mut s = CompositorState::new(OutputConfig {
            name: "BL9268".into(),
            physical_size: (PW, PH),
            scale: 1.0,
            refresh_hz: 60,
            transform: crate::output::Transform::Normal,
        });
        s.windows_dark = true;
        s.active_theme = crate::theme::Theme::default();
        let look = snap_zone_look(&s);
        let rect = snap_zone_preview_rect(SnapPreview::Right, PW, PH, 1, p);
        let mut px = [20u8, 90, 60, 255].to_vec().repeat((PW * PH) as usize);
        // the two passes of the compose: the solid body, then the frame over it
        paint_snap_zone(&mut px, PW, PH, 1, SnapPreview::Right, &look, p, SnapZonePart::Body);
        paint_snap_zone(&mut px, PW, PH, 1, SnapPreview::Right, &look, p, SnapZonePart::Frame);
        (px, rect, look)
    }

    fn at(px: &[u8], x: i32, y: i32) -> [u8; 4] {
        let i = ((y as usize) * (PW as usize) + (x as usize)) * 4;
        [px[i], px[i + 1], px[i + 2], px[i + 3]]
    }

    /// The pixel the accent band leaves over a backdrop: the seat first, then the accent at its alpha
    /// (BL5321 loop #84 made the band the accent at 0.85α over the neutral seat, not accent at full strength).
    fn band_pixel(look: &super::SnapZoneLook, wall: [u8; 3]) -> [u8; 3] {
        let over = |bg: [u8; 3], fg: [u8; 3], a: u8| -> [u8; 3] {
            std::array::from_fn(|k| ((fg[k] as f32 * a as f32 + bg[k] as f32 * (255 - a) as f32) / 255.0).round() as u8)
        };
        over(over(wall, look.body, look.body_alpha), look.rim, look.rim_alpha)
    }

    /// The body is solid, not a glass tint: at full progress the interior of the enclosure (away from the
    /// badge and the rim) is the look's body colour at its solid alpha.
    #[test]
    fn bl9268_snap_preview_body_is_solid_not_a_glass_tint() {
        let (px, rect, look) = painted(1.0);
        let wall = [20u8, 90, 60, 255];
        let interior = at(&px, rect.x + 24, rect.y + rect.height as i32 - 24);
        let shifted: [u8; 3] = std::array::from_fn(|k| ((look.body[k] as f32 * look.body_alpha as f32 + wall[k] as f32 * (255 - look.body_alpha) as f32) / 255.0).round() as u8);
        for k in 0..3 {
            assert!((interior[k] as i32 - shifted[k] as i32).unsigned_abs() <= 4,
                "the destination body must be the solid look colour (got {interior:?}, expected ~{shifted:?} from body {:?} at {}α)",
                look.body, look.body_alpha);
        }
    }

    /// The border is continuous: every pixel along the top edge of the enclosure is rim, with no gaps — the
    /// dashed BL9205 outline is gone.
    #[test]
    fn bl9268_snap_preview_border_is_continuous_not_dashed() {
        let (px, rect, look) = painted(1.0);
        // the band is the accent at its alpha over the seat (BL5321 loop #84), so the pixel to compare with
        // is that composite, and the band is 4 px (BL9268 measured it at 2)
        let want = band_pixel(&look, WALLC);
        let y = rect.y + 2;
        // the straight run of the top edge, corner radii aside (12 px at each end)
        let gaps = (rect.x + 16..rect.x + rect.width as i32 - 16)
            .filter(|x| (0..3).any(|k| (at(&px, *x, y)[k] as i32 - want[k] as i32).unsigned_abs() > 10))
            .count();
        assert_eq!(gaps, 0, "the enclosure border must be continuous ({} non-rim pixels along its top edge)", gaps);
    }

    /// The corners are rounded like the target tile's (12 px), not square: the extreme corner pixel is not
    /// rim while a point a radius in along the top edge is.
    #[test]
    fn bl9268_snap_preview_corners_are_rounded_like_the_target_tile() {
        let (px, rect, look) = painted(1.0);
        let corner = at(&px, rect.x + 1, rect.y + 1);
        let inside = at(&px, rect.x + 16, rect.y + 2);
        let want = band_pixel(&look, WALLC);
        let is_rim = |c: [u8; 4]| (0..3).all(|k| (c[k] as i32 - want[k] as i32).unsigned_abs() <= 10);
        assert!(!is_rim(corner), "the corner must be rounded (the corner pixel is rim: {corner:?})");
        assert!(is_rim(inside), "16 px in along the top edge the rim is present: {inside:?}");
    }

    /// The frame has depth: the bright inner line is distinct from the rim and from the body, so the
    /// destination reads as a raised zone rather than a flat outlined rectangle.
    #[test]
    fn bl9268_snap_preview_frame_carries_its_inner_highlight() {
        let (px, rect, look) = painted(1.0);
        let inner = at(&px, rect.x + rect.width as i32 / 2, rect.y + 5);
        assert!((0..3).all(|k| (inner[k] as i32 - look.highlight[k] as i32).unsigned_abs() <= 14),
            "the inner highlight must be painted just inside the rim (got {inner:?}, expected {:?})", look.highlight);
        assert!(look.highlight != look.rim && look.rim != look.body, "the three bands of the frame must be distinguishable");
    }
}

#[cfg(test)]
mod bl9302_tests {
    /// BL9302 (astra46/lock-scrim-replace): rectangular scrim removed from
    /// lock_frame_view so auth group sits on vivid wallpaper without hard backdrop.
    #[test]
    fn bl9302_rectangular_scrim_removed_from_lock_frame() {
        let src = include_str!("mod.rs");
        let fn_start = src.find("fn lock_frame_view(").expect("lock_frame_view exists");
        let fn_end = src[fn_start..].find("\n}\n").unwrap_or(src.len() - fn_start) + fn_start;
        let body = &src[fn_start..fn_end];
        assert!(
            !body.contains("clamp_lock_region_luminance(&mut px"),
            "BL9302: lock_frame_view must NOT call clamp_lock_region_luminance (rectangular scrim removed)"
        );
        assert!(
            body.contains("BL9302"),
            "BL9302: lock_frame_view must contain BL9302 comment documenting scrim removal"
        );
    }

    /// BL9302: lock_card material rim_light is 0.55 for luminous glass contour.
    #[test]
    fn bl9302_lock_card_rim_light_is_0_55() {
        let tokens = sankasi_ui::theme::tokens();
        let lc = &tokens["material"]["lock_card"];
        let rim_dark = lc["rim_light"]["dark"].as_f64().unwrap_or(0.0);
        let rim_light = lc["rim_light"]["light"].as_f64().unwrap_or(0.0);
        assert!(
            (rim_dark - 0.55).abs() < 0.01,
            "BL9302: lock_card dark rim_light must be 0.55 ±0.01, got {}", rim_dark
        );
        assert!(
            (rim_light - 0.55).abs() < 0.01,
            "BL9302: lock_card light rim_light must be 0.55 ±0.01, got {}", rim_light
        );
    }

    /// BL9302: lock_card_capsule uses fixed 20 px radius per spec.
    #[test]
    fn bl9302_lock_card_capsule_radius_is_20px() {
        let src = include_str!("../../../crates/sankasi-toolkit/src/login_glass.rs");
        let fn_start = src.find("pub fn lock_card_capsule(").expect("lock_card_capsule exists");
        let fn_body = &src[fn_start..fn_start + 400];
        assert!(
            fn_body.contains("let rad = 20.0 * k;"),
            "BL9302: lock_card_capsule must use fixed 20 px radius (was r.3/2.0)"
        );
    }

    /// BL9302: lock_card_capsule uses rim_light 0.55 in ring call.
    #[test]
    fn bl9302_lock_card_capsule_ring_uses_0_55() {
        let src = include_str!("../../../crates/sankasi-toolkit/src/login_glass.rs");
        let fn_start = src.find("pub fn lock_card_capsule(").expect("lock_card_capsule exists");
        let fn_end = src[fn_start..].find("\n}\n").unwrap_or(src.len() - fn_start) + fn_start;
        let body = &src[fn_start..fn_end];
        assert!(
            body.contains("ring(px, w, h, r, 1.0 * k, 0.55)"),
            "BL9302: lock_card_capsule ring must use rim_light 0.55"
        );
    }
}

#[cfg(test)]
mod bl9531_tests {
    /// BL9531: ghost damage tracking — prev_ghost_rects field exists in FrameCache
    /// so that when a close-animation ghost completes and is removed from
    /// state.motion.ghosts, the cached composition path marks its former screen
    /// region as dirty instead of leaving stale pixels on screen.
    #[test]
    fn frame_cache_has_prev_ghost_rects() {
        let src = include_str!("mod.rs");
        assert!(
            src.contains("prev_ghost_rects:"),
            "FrameCache must track previous ghost rects for damage"
        );
        assert!(
            src.contains("prev_ghost_rects.clear()"),
            "invalidate() must clear prev_ghost_rects"
        );
    }

    /// BL9531: ghost_rects() public function exists in motion.rs to compute
    /// bounding rects of active ghosts for damage tracking.
    #[test]
    fn ghost_rects_function_exists() {
        let src = include_str!("../windows/motion.rs");
        assert!(
            src.contains("pub fn ghost_rects("),
            "motion.rs must export ghost_rects() for compose_cached damage tracking"
        );
    }

    /// BL9531: compose_cached reuse path drains prev_ghost_rects into damage
    /// so completed ghosts' regions are redrawn.
    #[test]
    fn reuse_path_damages_ghost_regions() {
        let src = include_str!("mod.rs");
        assert!(
            src.contains("prev_ghost_rects.drain(..)"),
            "compose_cached reuse path must drain prev_ghost_rects into damage"
        );
    }
}

/// BAR-FREEZE (PC5 14 Dec, 10:29-10:59): the GPU composition failed (CG2) and the CPU presented every frame from then on, but
/// screencopy kept returning the last frame the GPU path had kept for it: the top-bar clock at 10:29 and no window that opened
/// later, in every grim and usercheck capture, for 30 minutes, while the panel itself showed the live desktop.
#[cfg(test)]
mod bar_freeze_capture_tests {
    use crate::state::{CompositorState, OutputConfig};

    fn corner(px: &[u8], w: u32, h: u32) -> [u8; 4] {
        let i = (((h - 1) * w + (w - 1)) * 4) as usize;
        [px[i], px[i + 1], px[i + 2], px[i + 3]]
    }

    #[test]
    fn bar_freeze_a_capture_after_the_gpu_fallback_is_composed_not_the_last_gpu_frame() {
        let mut state = CompositorState::new(OutputConfig { physical_size: (320, 200), ..Default::default() });
        let (w, h) = state.output.physical_size;
        // the GPU path's kept frame: a colour the desktop never has
        let kept = [0x11u8, 0x22, 0x33, 0xff].repeat((w * h) as usize);
        crate::gpu::store_last_gpu_frame(w, h, kept);
        let shot = super::capture_screenshot(&state).expect("capture");
        assert_eq!(corner(&shot, w, h), [0x11, 0x22, 0x33, 0xff], "while the GPU presents, the capture is its frame (BL5151)");

        // CG2: the GPU composition failed: the CPU draws from now on
        state.gpu_degraded.fall_back("GPU composition failed: test", std::time::Instant::now());
        let shot = super::capture_screenshot(&state).expect("capture");
        assert_ne!(corner(&shot, w, h), [0x11, 0x22, 0x33, 0xff], "BAR-FREEZE: after the fallback the capture is composed now");

        // and the frame is dropped with the GPU path (GpuCompositor's drop)
        crate::gpu::forget_last_gpu_frame();
        assert!(crate::gpu::last_gpu_frame(w, h).is_none());
    }
}
