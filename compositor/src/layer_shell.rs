//! DP3: zwlr_layer_shell_v1 pure-logic helpers for Panel, Dock and Overlay roles.
//!
//! This module provides testable, Wayland-free functions for registering and
//! removing layer shell surfaces in `CompositorState`. The protocol handler
//! (`WlrLayerShellHandler` impl) lives in `wayland_socket::server` because it
//! needs access to the private `WaylandServerState` type.
//!
//! ## Mapping from wlr-layer-shell to Sankasi ShellKind
//! | Layer     | Anchor           | ShellKind       | Z-order |
//! |-----------|------------------|-----------------|---------|
//! | Background| (any)            | Wallpaper       | 0       |
//! | Bottom    | TOP+LEFT+RIGHT   | TopBar          | 10      |
//! | Bottom    | BOTTOM+LEFT+RIGHT| Dock            | 10      |
//! | Top       | (any)            | ControlCentre   | 20      |
//! | Overlay   | (any)            | Launcher        | 50      |
//!
//! Exclusive zones are honoured: when a surface sets an exclusive zone on an
//! anchored edge, other surfaces and windows must not overlap that region.

use crate::state::{CompositorState, Rect, ShellKind, ShellSurfaceId, ShellSurfaceState};

/// Register a layer shell surface in compositor state.
///
/// Called by `wayland_socket::server::drain_pending_buffers` after the
/// `WlrLayerShellHandler::new_layer_surface` callback queues a pending
/// creation. Pure logic — no Wayland dependency.
pub fn register_layer_surface(
    state: &mut CompositorState,
    id: ShellSurfaceId,
    kind: ShellKind,
    geometry: Rect,
    layer_z: u32,
    exclusive_zone_px: u32,
    side: Option<crate::state::Side>,
    namespace: String,
) {
    let surface = ShellSurfaceState {
        client_dest: None,
        id,
        kind,
        geometry,
        layer: layer_z,
        exclusive_zone_px,
        side,
        input_region: None,
        texture: None,
        visible: true,
        // The client draws it: render_to_texture never runs, so never dirty.
        // client_drawn starts false: a surface with no committed buffer must not
        // receive pointer input (a full-anchor Bottom desktop surface that never
        // acked configure would otherwise steal clicks from the dock above it).
        // set_layer_buffer flips it true on the first buffer commit.
        texture_dirty: false,
        client_drawn: false,
        client_pixels: None,
        buffer_seq: 0,
        buffer_rows: None,
        buffer_cols: None,
        buffer_prev: 0,
        // OR1: band and shield/blocking derived from ShellKind. Shield-band surfaces
        // (greeter, lock screen) block all input to lower bands; launcher is hit-test-blocking
        // so its full-anchor backdrop consumes clicks without passing through.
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
        // BL1182: this read-only native tooltip never takes pointer input.
        // BL1948: tooltips and drag icons never take focus — pointer events
        // pass through to the control beneath. Matches any namespace containing
        // "tooltip", "drag-icon" or "dnd-icon".
        pass_through: crate::shell::is_tooltip_namespace(&namespace),
        namespace,
        output_id: None,
        popover_anim_start: None,
        popover_anim_closing: false,
        blur_behind: None, // BL3562
    };
    state.shell_surfaces.insert(id, surface);
    tracing::info!(
        id = id.0,
        kind = ?kind,
        layer = layer_z,
        exclusive_zone = exclusive_zone_px,
        ?side,
        "DP3: registered layer shell surface in compositor state"
    );
}

/// Remove a layer shell surface from compositor state.
///
/// Called by `wayland_socket::server::drain_pending_buffers` when the
/// `WlrLayerShellHandler::layer_destroyed` callback queues a removal.
/// Safe to call with an unknown ID (no-op).
pub fn remove_layer_surface(state: &mut CompositorState, id: ShellSurfaceId) {
    if let Some(ss) = state.shell_surfaces.remove(&id) {
        // OR20: its blurred backdrop is not kept
        crate::shell::glass::forget_glass(id.0);
        tracing::info!(
            id = id.0,
            "DP3: removed layer shell surface from compositor state"
        );
        // CG10: it leaves on screen from its last buffer, on the compositor's clock
        crate::shell::retained::layer_removed(state, ss);
    }
}

/// DP4: store the latest buffer committed by a layer-shell client on its
/// shell surface. Unknown ids (surface already removed) are ignored.
pub fn set_layer_buffer(
    state: &mut CompositorState,
    id: ShellSurfaceId,
    pixels: crate::state::ClientBufferPixels,
) {
    set_layer_buffer_with_dest(state, id, pixels, None);
}

/// `set_layer_buffer` with the viewport destination of the commit (SC5: a fractional-scale buffer says its logical size).
pub fn set_layer_buffer_with_dest(
    state: &mut CompositorState,
    id: ShellSurfaceId,
    pixels: crate::state::ClientBufferPixels,
    dest: Option<(u32, u32)>,
) {
    // a new size it asked for takes effect with its first buffer of that size
    if let Some(r) = state.layer_resizes.get(&id).copied() {
        let b = pixels.scale.max(1);
        if dest.unwrap_or((pixels.width / b, pixels.height / b)) == (r.width, r.height) {
            state.layer_resizes.remove(&id);
            if let Some(ss) = state.shell_surfaces.get_mut(&id) {
                tracing::info!(id = id.0, ?r, "layer surface resized");
                ss.geometry = r;
            }
            if state.home_surface_id == Some(id) { state.home_work_area = Some(r); }
            state.wayland_dirty = true;
        }
    }
    // BL5590: the Liquid Glass edge of a glass surface's own pixels, once per commit, for the CPU frame and the GPU frame alike
    let mut pixels = pixels;
    if let Some(ss) = state.shell_surfaces.get(&id) {
        // Reduce transparency paints flat opaque fills (BL2254): no glass edge on those
        // BL5592: a hidden or empty surface gets no edge
        // BL9956: the glass edge is painted only on the surfaces that may show the blurred wallpaper (the top bar, the dock);
        // a menu, popover or panel is a solid `sankasi_ui::material` body and gets no liquid edge.
        if crate::shell::glass::frosts(ss.kind, &ss.namespace) && ss.visible && pixels.width > 0 && pixels.height > 0 && !state.display_modes.reduced_transparency {
            if let Some(name) = crate::shell::glass::material_of(ss.kind, &ss.namespace) {
                let dark = crate::shell::SsdLook::for_state(state).dark;
                let (w, h) = (pixels.width, pixels.height);
                crate::shell::glass::liquid_edge_client(&mut pixels.pixels, w, h, name, dark);
            }
        }
    }
    let mut opened_launcher = false;
    if let Some(ss) = state.shell_surfaces.get_mut(&id) {
        // First buffer commit: mark the surface as client-drawn so it becomes
        // eligible for pointer hit-testing and rendering. Subsequent commits
        // track changed rows for damage.
        let first_buffer = !ss.client_drawn;
        // BL1954: the launcher mapping while the overview is open closes the overview, so only one of them owns the screen
        opened_launcher = first_buffer && ss.namespace == "sankasi-launcher";
        ss.client_drawn = true;
        ss.client_dest = dest;
        // debug, not info: a bar that commits every frame wrote this line 60 times a second
        tracing::debug!(
            id = id.0,
            kind = ?ss.kind,
            width = pixels.width,
            height = pixels.height,
            first_buffer,
            "compositor: layer buffer received (client_drawn={})", ss.client_drawn
        );
        ss.buffer_cols = None;
        if !first_buffer {
            ss.buffer_rows = ss
                .client_pixels
                .as_ref()
                .and_then(|old| changed_rows(old, &pixels));
            ss.buffer_cols = ss
                .client_pixels
                .as_ref()
                .zip(ss.buffer_rows)
                .and_then(|(old, rows)| changed_cols(old, &pixels, rows));
        }
        static COMMITS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
        ss.buffer_prev = ss.buffer_seq;
        ss.buffer_seq = COMMITS.fetch_add(1, std::sync::atomic::Ordering::Relaxed) + 1;
        // OR20: the buffer it replaces goes back for the next commit's conversion
        if let Some(old) = ss.client_pixels.replace(pixels) {
            crate::state::give_spare(old.pixels);
        }
        // CG10: the first buffer starts its enter motion
        crate::shell::retained::layer_buffer(state, id);
    }
    if opened_launcher && crate::shell::overview::is_open(state) {
        crate::shell::overview::close(state, None);
    }
}

/// Apply committed viewport metadata without replacing the retained client buffer.
pub fn set_layer_destination(
    state: &mut CompositorState,
    id: ShellSurfaceId,
    dest: Option<(u32, u32)>,
) {
    let Some(ss) = state.shell_surfaces.get_mut(&id) else { return };
    if ss.client_dest == dest { return; }
    ss.client_dest = dest;
    // Buffer row damage cannot describe a change to the whole surface mapping.
    ss.buffer_rows = None;
    ss.buffer_cols = None;
    state.wayland_dirty = true;
    if let Some(cb) = ss.client_pixels.as_ref() {
        let b = cb.scale.max(1);
        let size = dest.unwrap_or((cb.width / b, cb.height / b));
        if let Some(r) = state.layer_resizes.get(&id).copied() {
            if size == (r.width, r.height) {
                state.layer_resizes.remove(&id);
                ss.geometry = r;
                if state.home_surface_id == Some(id) { state.home_work_area = Some(r); }
            }
        }
    }
}

/// The columns x0..x1 in which two buffers of one size differ within the rows `rows` (None when there are none, or the
/// sizes differ): with `changed_rows`, the rectangle a commit changed, for the GPU's damage.
pub fn changed_cols(
    old: &crate::state::ClientBufferPixels,
    new: &crate::state::ClientBufferPixels,
    rows: (u32, u32),
) -> Option<(u32, u32)> {
    if (old.width, old.height, old.scale) != (new.width, new.height, new.scale)
        || old.pixels.len() != new.pixels.len()
        || rows.1 <= rows.0
    {
        return None;
    }
    let stride = old.width as usize * 4;
    let (mut lo, mut hi) = (usize::MAX, 0usize);
    for y in rows.0 as usize..(rows.1 as usize).min(old.height as usize) {
        let (a, b) = (
            &old.pixels[y * stride..(y + 1) * stride],
            &new.pixels[y * stride..(y + 1) * stride],
        );
        if a == b {
            continue;
        }
        let first = a.iter().zip(b).position(|(p, q)| p != q).unwrap_or(0) / 4;
        let last = a.iter().zip(b).rposition(|(p, q)| p != q).unwrap_or(0) / 4 + 1;
        lo = lo.min(first);
        hi = hi.max(last);
    }
    (hi > lo).then_some((lo as u32, hi as u32))
}

/// The rows y0..y1 in which two buffers of one size differ (0..0 when none), None when the sizes differ.
pub fn changed_rows(
    old: &crate::state::ClientBufferPixels,
    new: &crate::state::ClientBufferPixels,
) -> Option<(u32, u32)> {
    if (old.width, old.height, old.scale) != (new.width, new.height, new.scale)
        || old.pixels.len() != new.pixels.len()
    {
        return None;
    }
    let stride = old.width as usize * 4;
    if stride == 0 {
        return Some((0, 0));
    }
    let rows = old
        .pixels
        .chunks_exact(stride)
        .zip(new.pixels.chunks_exact(stride));
    let mut first = None;
    let mut last = 0;
    for (y, (a, b)) in rows.enumerate() {
        if a != b {
            first.get_or_insert(y);
            last = y + 1;
        }
    }
    Some(first.map_or((0, 0), |f| (f as u32, last as u32)))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::state::{CompositorState, OutputConfig, Rect, ShellKind, ShellSurfaceId};

    fn test_state() -> CompositorState {
        CompositorState::new(OutputConfig {
            name: "HEADLESS".into(),
            physical_size: (1920, 1080),
            scale: 1.0,
            refresh_hz: 60,
            transform: crate::output::Transform::Normal,
            ..Default::default()
        })
    }

    #[test]
    fn register_and_remove_layer_surface() {
        let mut state = test_state();
        let id = ShellSurfaceId(100);
        let geo = Rect {
            x: 0,
            y: 0,
            width: 1920,
            height: 32,
        };

        register_layer_surface(
            &mut state,
            id,
            ShellKind::TopBar,
            geo,
            10,
            32,
            None,
            String::new(),
        );
        assert_eq!(state.shell_surfaces.len(), 1);
        let s = &state.shell_surfaces[&id];
        assert_eq!(s.kind, ShellKind::TopBar);
        assert_eq!(s.layer, 10);
        assert_eq!(s.exclusive_zone_px, 32);
        assert_eq!(s.geometry.width, 1920);
        assert!(s.visible);

        remove_layer_surface(&mut state, id);
        assert!(state.shell_surfaces.is_empty());
    }

    #[test]
    fn register_multiple_layers_different_z_order() {
        let mut state = test_state();

        register_layer_surface(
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
            0,
            None,
            String::new(),
        );
        register_layer_surface(
            &mut state,
            ShellSurfaceId(2),
            ShellKind::TopBar,
            Rect {
                x: 0,
                y: 0,
                width: 1920,
                height: 32,
            },
            10,
            32,
            None,
            String::new(),
        );
        register_layer_surface(
            &mut state,
            ShellSurfaceId(3),
            ShellKind::Launcher,
            Rect {
                x: 0,
                y: 0,
                width: 1920,
                height: 1080,
            },
            50,
            0,
            None,
            String::new(),
        );

        assert_eq!(state.shell_surfaces.len(), 3);
        assert_eq!(state.shell_surfaces[&ShellSurfaceId(1)].layer, 0);
        assert_eq!(state.shell_surfaces[&ShellSurfaceId(2)].layer, 10);
        assert_eq!(state.shell_surfaces[&ShellSurfaceId(3)].layer, 50);
    }

    #[test]
    fn remove_nonexistent_surface_is_safe() {
        let mut state = test_state();
        remove_layer_surface(&mut state, ShellSurfaceId(999));
        assert!(state.shell_surfaces.is_empty());
    }

    #[test]
    fn exclusive_zone_stored_correctly() {
        let mut state = test_state();
        let id = ShellSurfaceId(42);
        register_layer_surface(
            &mut state,
            id,
            ShellKind::Dock,
            Rect {
                x: 0,
                y: 1040,
                width: 1920,
                height: 40,
            },
            10,
            40,
            None,
            String::new(),
        );
        assert_eq!(state.shell_surfaces[&id].exclusive_zone_px, 40);
        assert_eq!(state.shell_surfaces[&id].kind, ShellKind::Dock);
    }

    /// BL1183: layer-shell surfaces anchor correctly to output edges —
    /// a top-anchored bar must sit at y=0 with full output width, and a
    /// bottom-anchored dock must sit at the output bottom edge. The
    /// compositor must store the geometry exactly as registered so that
    /// exclusive zones and input routing use correct coordinates.
    #[test]
    fn bl1183_layer_surfaces_anchor_to_output_edges() {
        let mut state = test_state();

        // Top-anchored panel: full width at y=0.
        let top_id = ShellSurfaceId(200);
        register_layer_surface(
            &mut state,
            top_id,
            ShellKind::TopBar,
            Rect { x: 0, y: 0, width: 1920, height: 36 },
            10,
            36,
            None,
            String::new(),
        );
        let top = &state.shell_surfaces[&top_id];
        assert_eq!(top.geometry.x, 0, "BL1183: top bar must start at x=0");
        assert_eq!(top.geometry.y, 0, "BL1183: top bar must anchor at y=0");
        assert_eq!(
            top.geometry.width, 1920,
            "BL1183: top bar must span full output width"
        );
        assert_eq!(
            top.exclusive_zone_px, 36,
            "BL1183: top bar exclusive zone must match height"
        );

        // Bottom-anchored dock: full width at output bottom edge.
        let bot_id = ShellSurfaceId(201);
        register_layer_surface(
            &mut state,
            bot_id,
            ShellKind::Dock,
            Rect { x: 0, y: 1040, width: 1920, height: 40 },
            10,
            40,
            None,
            String::new(),
        );
        let bot = &state.shell_surfaces[&bot_id];
        assert_eq!(
            bot.geometry.y + bot.geometry.height as i32,
            1080,
            "BL1183: bottom dock must align to output bottom edge"
        );
        assert_eq!(
            bot.geometry.width, 1920,
            "BL1183: bottom dock must span full output width"
        );
        assert_eq!(
            bot.exclusive_zone_px, 40,
            "BL1183: bottom dock exclusive zone must match height"
        );
    }
}
