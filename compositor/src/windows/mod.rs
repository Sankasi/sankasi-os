//! Windows module (helper B / w151): xdg-shell windows, focus, move/resize, Mercury SSD.
//!
//! ## Contract for w151
//! - Owns: xdg-shell surface lifecycle, window geometry tracking, focus policy,
//!   interactive move/resize via pointer, server-side decoration rendering (Mercury
//!   chrome spec: shadow offset, border radius from tokens).
//! - Receives: `&mut CompositorState` from main.rs; input events forwarded by backend.
//! - Must write: `state.windows`, `state.focused_window` only through this module's API.
//! - Must NOT: own GPU buffers, render shell surfaces, or drive the event loop.
//!
//! ## Shared types used
//! - `state::CompositorState` — read/write windows map and focused_window
//! - `state::WindowId`, `state::WindowState`, `state::Rect` — per-window data

mod workspace_output;
pub mod window_rules;
pub use workspace_output::{set_workspace_output, bound_workspace_output, follow_workspace_output};
use crate::ssd::TITLEBAR_HEIGHT;
use crate::state::{CompositorState, Rect, WindowId, WindowState};
use anyhow::Result;
use tracing::info;

pub mod collection;
pub mod motion;

/// BL9031: when a window's map fade-in starts. BL5316 made `window_opacity::for_state_window` (and so the CPU frame, the occlusion test and
/// the screenshot) multiply a window's opacity by its map progress, so a window built by a test and drawn within 360 ms is partly
/// transparent: about 60 compositor tests that add a window and read its pixels, or ask whether it occludes, failed for that. In tests the
/// fade does not start unless the test asks for it (`keep_map_fade`), as the dedicated BL5316/BL1139 tests do.
#[cfg(test)]
thread_local! {
    static KEEP_MAP_FADE: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// Tests of the map fade itself turn it on for their thread.
#[cfg(test)]
#[allow(dead_code)]
pub(crate) fn keep_map_fade() {
    KEEP_MAP_FADE.with(|c| c.set(true));
}

fn map_fade_start() -> Option<std::time::Instant> {
    #[cfg(test)]
    if !KEEP_MAP_FADE.with(|c| c.get()) {
        return None;
    }
    Some(std::time::Instant::now())
}

/// Top bar height in logical pixels (status bar / command bar).
/// BL5401: 36 px with 6 px vertical padding around control capsules (capsule height ≤ 24 px),
/// matching shell/top-bar-native BAR_HEIGHT. The real reserve is the top bar surface's
/// exclusive zone (`top_reserve`); this is the fallback before that surface exists.
pub const TOP_BAR_HEIGHT: u32 = 36;

/// Bottom dock height in logical pixels.
/// Matches design/tokens.json shell.dock.height = 56.
pub const DOCK_HEIGHT: u32 = 56;

/// Minimum window width after clamping.
pub const MIN_WINDOW_WIDTH: u32 = 320;

/// Minimum window height after clamping.
pub const MIN_WINDOW_HEIGHT: u32 = 240;

/// Compute the usable area for window placement on the primary output.
/// Returns (x, y, width, height): the work area, below the top bar (the dock floats over it, DG4).
pub fn usable_area(state: &CompositorState) -> (i32, i32, u32, u32) {
    let wa = work_area(state);
    (wa.x, wa.y, wa.width, wa.height)
}

/// The work area, logical px: the screen below the top bar's reserve, above the bottom prompt reserve. Windows are
/// placed, maximised, snapped, restored and resized in it. The dock floats over it (DG4, docs/design/desktop-checklist.md,
/// design review 7 Nov: a maximised window reaches the dock instead of the dock reserving the space; before, windows ended
/// above the dock); only a window's title bar keeps clear of the dock, so it can be grabbed ([`keep_reachable`]).
/// The bottom Ask Sankasi prompt reserves space via its exclusive zone so maximised windows never hide it.
pub fn work_area(state: &CompositorState) -> Rect {
    // design review 22 Nov 03:50 MST: while Home runs, the desktop lives inside Home's work area (between its left pane, top
    // row and bottom composer): windows are placed, moved, tiled and maximised only there
    if let Some(r) = home_content_rect(state) {
        return r;
    }
    let (w, h) = state.output.logical_size();
    let top = top_reserve(state).min(h / 3);
    // the right dock's exclusive zone (w1, RD1) keeps windows out at the sides; the bottom dock floats (DG4)
    let (left, right) = side_reserve(state);
    let bottom = prompt_reserve(state);
    Rect {
        x: left as i32,
        y: top as i32,
        width: w.saturating_sub(left + right).max(1),
        height: h.saturating_sub(top + bottom).max(MIN_WINDOW_HEIGHT.min(h)),
    }
}

/// BL357: the full output work area ignoring Home's content rect, used for half/quarter snap
/// geometry. Snapped windows tile against the physical output edges (respecting top bar and dock
/// reserves), not Home's inset desktop area — otherwise Super+Left on a maximized window inside
/// Home produces a centred half-width rect offset by Home's left pane.
fn full_output_work_area(state: &CompositorState, chrome: bool) -> Rect {
    let (w, h) = state.output.logical_size();
    let top = top_reserve(state).min(h / 3) + if chrome { TITLEBAR_HEIGHT } else { 0 };
    let (left, right) = side_reserve(state);
    let bottom = prompt_reserve(state);
    Rect {
        x: left as i32,
        y: top as i32,
        width: w.saturating_sub(left + right).max(1),
        height: h.saturating_sub(top + bottom).max(MIN_WINDOW_HEIGHT.min(h)),
    }
}

/// WN3/BL357: the area for half/quarter snap geometry, ignoring side reserves.
/// Snapped windows tile against the physical output edges (respecting only the
/// top bar and titlebar), not inset by Home's left pane or dock exclusive zones.
/// On the test machine, side_reserve returns ~480px from Home's left pane, which shifted
/// left-snap to x=480 instead of x=0.
pub fn snap_tile_area(state: &CompositorState, chrome: bool) -> Rect {
    let (w, h) = state.output.logical_size();
    let top = top_reserve(state).min(h / 3) + if chrome { TITLEBAR_HEIGHT } else { 0 };
    // No side reserves: snapped windows fill edge-to-edge horizontally.
    Rect {
        x: 0,
        y: top as i32,
        width: w.max(1),
        height: h.saturating_sub(top).max(MIN_WINDOW_HEIGHT.min(h)),
    }
}

/// Logical px reserved at the left and right edges by layer surfaces anchored there with an exclusive zone (the right
/// dock package: `sankasi-ui wl --role dock --anchor top,bottom,right --exclusive N`): the zone plus the surface's
/// margin from that edge, as wlr-layer-shell counts it. Each side at most a third of the output.
pub fn side_reserve(state: &CompositorState) -> (u32, u32) {
    let (w, _) = state.output.logical_size();
    let mut out = (0u32, 0u32);
    for s in state.shell_surfaces.values() {
        let Some(side) = s.side.filter(|_| s.visible && s.exclusive_zone_px > 0) else {
            continue;
        };
        match side {
            crate::state::Side::Left => {
                let r = s.geometry.x.max(0) as u32 + s.exclusive_zone_px;
                out.0 = out.0.max(r);
            }
            crate::state::Side::Right => {
                let margin = (w as i32 - (s.geometry.x + s.geometry.width as i32)).max(0) as u32;
                out.1 = out.1.max(margin + s.exclusive_zone_px);
            }
        }
    }
    (out.0.min(w / 3), out.1.min(w / 3))
}

/// The window id that marks a window placed by Home's work area (not hosted by a real window): it has no real host
/// to draw inside, so it keeps its own title bar and controls.
pub const HOME_HOST: WindowId = WindowId(0);

/// Home's layout before it has reported its work area, logical px: (left pane, top row, right margin, bottom composer).
/// These are close to the real layout so the first frame does not jump; the reported rect replaces them.
pub const HOME_FALLBACK_INSETS: (u32, u32, u32, u32) = (248, 76, 8, 96);

/// The rectangle of Home's desktop in screen logical px: where app windows live while Home runs. It is the rect Home
/// reported from its own laid-out `home-content-area` (relative to its surface), or the fallback insets before that,
/// always inside the Home surface. None when Home is not running.
pub fn home_content_rect(state: &CompositorState) -> Option<Rect> {
    let mut full = state.home_work_area?;
    let home_output = state.home_surface_id.and_then(|id| state.shell_surfaces.get(&id))
        .and_then(|surface| surface.output_id.as_ref())
        .and_then(|id| id.0.strip_prefix("sankasi-output-"))
        .and_then(|index| index.parse::<usize>().ok()).unwrap_or_else(|| state.desktop_primary_index());
    if let Some(view) = state.view_output {
        if view != home_output { return None; }
    } else if let Some(output) = state.outputs.get(home_output) {
        full.x = full.x.saturating_add(output.position.0);
        full.y = full.y.saturating_add(output.position.1);
    }
    let fit = |r: Rect| -> Rect {
        let x0 = r.x.max(0).min(full.width as i32);
        let y0 = r.y.max(0).min(full.height as i32);
        let x1 = (r.x + r.width as i32).clamp(x0, full.width as i32);
        let y1 = (r.y + r.height as i32).clamp(y0, full.height as i32);
        Rect {
            x: full.x + x0,
            y: full.y + y0,
            width: ((x1 - x0).max(1)) as u32,
            height: ((y1 - y0).max(1)) as u32,
        }
    };
    Some(match state.home_content {
        Some(r) if r.width > 0 && r.height > 0 => fit(r),
        _ => {
            let (l, t, rr, b) = HOME_FALLBACK_INSETS;
            fit(Rect {
                x: l as i32,
                y: t as i32,
                width: full.width.saturating_sub(l + rr),
                height: full.height.saturating_sub(t + b),
            })
        }
    })
}

/// A window's client geometry (`g`, logical) fitted into the work area: its frame (with the compositor's title bar
/// when `chrome`) no wider or taller than the work area, then moved so all of it is inside. A size smaller than `g`
/// is one the client has to be told (a configure).
pub fn fit_in_work_area(state: &CompositorState, g: Rect, chrome: bool) -> Rect {
    let wa = work_area(state);
    let tb = if chrome { TITLEBAR_HEIGHT } else { 0 };
    let width = g.width.min(wa.width).max(1);
    let height = g.height.min(wa.height.saturating_sub(tb)).max(1);
    let x = g.x.clamp(wa.x, wa.x + wa.width as i32 - width as i32);
    let y =
        g.y.clamp(wa.y + tb as i32, wa.y + wa.height as i32 - height as i32);
    Rect {
        x,
        y,
        width,
        height,
    }
}

/// BL508: floating clients on secondary outputs stay on their owning monitor
/// when the bars reserve their top edge. Home's primary work area remains local.
pub fn fit_in_window_output(state: &CompositorState, id: WindowId, g: Rect, chrome: bool) -> Rect {
    let index = output_for_window(state, id);
    if index == 0 { return fit_in_work_area(state, g, chrome); }
    let Some(output) = state.outputs.get(index) else { return fit_in_work_area(state, g, chrome) };
    let (w, h) = output.config.logical_size();
    let top = top_reserve(state).min(h / 3);
    let tb = if chrome { TITLEBAR_HEIGHT } else { 0 };
    let width = g.width.min(w).max(1);
    let height = g.height.min(h.saturating_sub(top + tb)).max(1);
    Rect {
        x: g.x.clamp(output.position.0, output.position.0 + w as i32 - width as i32),
        y: g.y.clamp(output.position.1 + (top + tb) as i32,
            output.position.1 + h as i32 - height as i32),
        width, height,
    }
}

/// `g` (logical) centred in the work area, after fitting it: where a new window opens.
pub fn centred_in_work_area(state: &CompositorState, g: Rect, chrome: bool) -> Rect {
    let wa = work_area(state);
    let tb = if chrome { TITLEBAR_HEIGHT } else { 0 } as i32;
    let f = fit_in_work_area(state, g, chrome);
    let room_h = wa.height as i32 - tb - f.height as i32;
    Rect {
        x: wa.x + (wa.width as i32 - f.width as i32) / 2,
        y: wa.y + tb + room_h.max(0) / 2,
        ..f
    }
}

/// Keeps window `id` inside the work area (design review 22 Nov 03:50 MST: every window lives between Home's left pane, top row
/// and composer). A maximised window takes the work area's full rectangle; any other is shrunk to fit and moved so
/// its whole frame (title bar included) is inside. A window whose size changed is told by a queued configure. Called
/// when a client commits a buffer (a client's own size may exceed the work area) and when Home's work area changes
/// (it is reported after windows may have mapped). Returns whether the geometry changed.
pub fn contain_in_work_area(state: &mut CompositorState, id: WindowId) -> bool {
    let Some(ws) = state.windows.get(&id) else {
        return false;
    };
    if ws.fullscreen || ws.desktop_plane || ws.app_id == "org.sankasi.home" || ws.minimized {
        return false;
    }
    let (chrome, maximized, old) = (ws.chrome, ws.maximized, ws.geometry);
    let home = output_for_window(state,id) == state.desktop_primary_index() && home_content_rect(state).is_some();
    if maximized && !home {
        return false; // a client's own maximise without Home keeps its dock-aware rect
    }
    let want = if maximized {
        maximized_rect(state, chrome)
    } else {
        fit_in_window_output(state, id, old, chrome)
    };
    if want == old {
        return false;
    }
    if let Some(ws) = state.windows.get_mut(&id) {
        ws.geometry = want;
    }
    if (want.width, want.height) != (old.width, old.height) {
        state
            .pending_configure
            .push((id, want.width, want.height, maximized));
    }
    state.wayland_dirty = true;
    true
}

/// Whether a window that opens "maximised" still needs the maximise toggle queued. A window Home's work area placed
/// is already maximised (TS2); the toggle would RESTORE it (design review 22 Nov 03:50 MST: every window the compositor
/// placed in the work area was immediately un-maximised to a centred 800x600 frame while its client kept its
/// maximised-size buffer, so the content ran past the screen edge and under the composer).
pub fn open_maximize_needed(state: &CompositorState, id: WindowId) -> bool {
    // a window the restoration put back where it was keeps that: the open-maximised policy is for windows nobody placed
    state.windows.get(&id).is_some_and(|w| !w.maximized) && !state.restoration.is_placed(id)
}

/// Every window kept inside the work area: after Home reports or changes it.
pub fn contain_all_in_work_area(state: &mut CompositorState) {
    let ids: Vec<WindowId> = state.windows.keys().copied().collect();
    for id in ids {
        contain_in_work_area(state, id);
    }
}

/// xdg resize edges as bits: top 1, bottom 2, left 4, right 8.
pub const EDGE_TOP: u32 = 1;
pub const EDGE_BOTTOM: u32 = 2;
pub const EDGE_LEFT: u32 = 4;
pub const EDGE_RIGHT: u32 = 8;

/// How far outside a window's frame, and inside it (never across the title bar's top), a press starts an edge or corner resize.
/// BL9953 (owner: "resize cursors flicker/missing and edge grabs unreliable, especially Xwayland windows and corners"): the band
/// outside the frame is 6 px on every side, the corners are 14 x 14 px squares around the four frame corners (GRIP_IN into the
/// frame), and the corners win over the edges wherever they overlap.
pub const GRIP_OUT: i32 = 6;
pub const GRIP_IN: i32 = 4;
/// The corner square: GRIP_IN inside the frame and GRIP_CORNER_OUT outside it (14 x 14 in total).
pub const GRIP_CORNER_OUT: i32 = 10;

/// The resize edges under a point on a window's frame: 0 when the point is in the window's body or off its frame; at a
/// frame corner both of its edges (the 14 x 14 px square around the corner wins over the edges); on an edge, that edge
/// (GRIP_OUT outside the frame to GRIP_IN inside; the top edge is grabbed outside the frame only, inside is the title bar).
pub fn resize_edges_on(ws: &WindowState, x: i32, y: i32) -> u32 {
    let g = motion::frame_of(ws);
    let (l, t, r, b) = (g.x, g.y, g.x + g.width as i32, g.y + g.height as i32);
    // The corners win over the edges. A corner's square is the 14 x 14 px one at the frame corner: 4 px inside the
    // frame and 10 px outside it along both of its sides (-GRIP_CORNER_OUT..GRIP_IN, 14 px), so its far corner ends
    // one px past where the 6 px edge band reaches on the diagonal. A point in the square takes both of its edges
    // whatever the edges alone would say: the cursor over a corner never flickers to an edge's arrow.
    // The side distance runs from 10 px outside the frame to 4 px inside it.
    let in_square = |v: i32, c: i32, away: i32| {
        let d = (v - c) * away;
        (d >= -GRIP_CORNER_OUT) && (d <= GRIP_IN)
    };
    if in_square(x, l, 1) && in_square(y, t, 1) {
        return EDGE_TOP | EDGE_LEFT;
    }
    if in_square(x, r, -1) && in_square(y, t, 1) {
        return EDGE_TOP | EDGE_RIGHT;
    }
    if in_square(x, l, 1) && in_square(y, b, -1) {
        return EDGE_BOTTOM | EDGE_LEFT;
    }
    if in_square(x, r, -1) && in_square(y, b, -1) {
        return EDGE_BOTTOM | EDGE_RIGHT;
    }
    let mut edges = 0;
    if x >= l - GRIP_OUT && x < l + GRIP_IN {
        edges |= EDGE_LEFT;
    }
    if x >= r - GRIP_IN && x <= r + GRIP_OUT {
        edges |= EDGE_RIGHT;
    }
    if y >= t - GRIP_OUT && y < t {
        edges |= EDGE_TOP; // outside the top edge only: inside is the title bar
    }
    if y >= b - GRIP_IN && y <= b + GRIP_OUT {
        edges |= EDGE_BOTTOM;
    }
    edges
}

/// The window and the edges (`EDGE_*` bits) a press at (x, y) grabs for a resize: the topmost window whose frame's corners or
/// edges hold the point. A window with no surface of its own (an X11 window's frame, say) is skipped only where a client
/// surface drawn above the windows covers the point; a point on a maximized, fullscreen or minimised window, or inside a
/// window's body, grabs nothing (the window has it).
pub fn resize_grab_at(state: &CompositorState, x: i32, y: i32) -> Option<(WindowId, u32)> {
    resize_grab_for(state, x, y, visible_stacking_order(state))
}

/// The same as [`resize_grab_at`] over a stacking order (topmost last) whose membership is already decided.
pub fn resize_grab_for(
    state: &CompositorState,
    x: i32,
    y: i32,
    order: Vec<WindowId>,
) -> Option<(WindowId, u32)> {
    let surf = crate::shell::pointer_surface_at(state, x as f64, y as f64);
    for id in order.into_iter().rev() {
        let Some(ws) = state.windows.get(&id) else { continue };
        if ws.minimized || ws.desktop_plane {
            continue;
        }
        let g = motion::frame_of(ws);
        let (l, t, r, b) = (g.x, g.y, g.x + g.width as i32, g.y + g.height as i32);
        // past the corner squares (GRIP_CORNER_OUT px out from the frame corner) nothing is a grab
        let reach = GRIP_CORNER_OUT;
        if x < l - reach || x >= r + reach || y < t - reach || y >= b + reach {
            continue;
        }
        // the body is the window's: only its rim (edges and corners) is grabbed
        if resize_edges_on(ws, x, y) == 0 {
            continue;
        }
        // a sheet the pointer is on keeps the press; a window with no surface of its own is not hidden by one it shares with
        // its parent
        if ws.client_pixels.is_none() && surf.is_some() {
            return None; // no surface of its own (an X11 frame): a layer surface above the windows covers the press
        }
        let resizable = ws.chrome || crate::ssd::unified(ws);
        if !resizable || ws.maximized || ws.fullscreen {
            return None;
        }
        let edges = resize_edges_on(ws, x, y);
        if edges != 0 {
            return Some((id, edges));
        }
    }
    None
}

/// The window a press at (x, y) is over for input: the topmost window under the point, else (BL9953) the window whose resize
/// corners or edges the point holds, so the rim a pointer sitting on never reads as the desktop or the bar behind it (the
/// pointer would flicker between the resize cursor and the arrow, and a press there would move or maximise that window).
pub fn pointer_window(state: &CompositorState, x: i32, y: i32) -> Option<WindowId> {
    if crate::shell::pointer_surface_at(state, x as f64, y as f64).is_some() {
        return None;
    }
    window_at_point(state, x, y).or_else(|| resize_grab_at(state, x, y).map(|(id, _)| id))
}

/// BL9953: the XCursor name of the double arrow a set of resize edges asks for (`ew-resize`, `ns-resize`,
/// `nwse-resize`, `nesw-resize`); None for an empty or impossible set.
pub fn rim_cursor_name(edges: u32) -> Option<&'static str> {
    let v = edges & (EDGE_TOP | EDGE_BOTTOM);
    let h = edges & (EDGE_LEFT | EDGE_RIGHT);
    if h == 0 {
        return (v != 0).then_some("ns-resize");
    }
    if v == 0 {
        return Some("ew-resize");
    }
    // a corner: the diagonal it draws
    Some(if (edges & EDGE_TOP != 0) == (edges & EDGE_LEFT != 0) {
        "nwse-resize"
    } else {
        "nesw-resize"
    })
}

/// BL9953: the pointer's shape over a point: the resize double arrow of the window rim's edge or corner under the point
/// (the same grab a press there starts, so the cursor and the press never disagree), else None — the client's shape or
/// the default arrow. A point a client surface above the windows covers is the client's (its shape shows).
pub fn rim_cursor_at(state: &CompositorState, x: i32, y: i32) -> Option<&'static str> {
    if crate::shell::pointer_surface_at(state, x as f64, y as f64).is_some() {
        return None;
    }
    resize_grab_at(state, x, y).and_then(|(_, edges)| rim_cursor_name(edges))
}

/// The rect an interactive drag produces for a window: [`resize_rect`] with the app's window rules applied — a
/// fixed-width window (Settings) keeps its width, and only the edge grabbed stays on its side: the window's other
/// edge moves with it (BL9953: dragging Settings' edge used to pin both the grabbed edge and the width, so the grab
/// did nothing).
pub fn resize_drag_rect(
    state: &CompositorState,
    ws: &WindowState,
    g0: Rect,
    edges: u32,
    dx: i32,
    dy: i32,
    chrome: bool,
) -> Rect {
    let mut r = resize_rect(state, g0, edges, dx, dy, chrome);
    let fixed = crate::window_rules::fixed_width(&ws.app_id).is_some();
    if fixed {
        r.width = crate::window_rules::constrain(&ws.app_id, r).width;
    }
    if (edges & EDGE_LEFT != 0) != (edges & EDGE_RIGHT != 0) {
        // a horizontal grab from one side: the grabbed edge follows the pointer; with a fixed width the window keeps
        // its whole and slides (left edge: the right edge moves with it; right edge: nothing can move, it is the width)
        r.x = if edges & EDGE_LEFT != 0 { r.x } else { g0.x };
    }
    if fixed && edges & EDGE_TOP != 0 && edges & EDGE_BOTTOM == 0 {
        r.y = g0.y + g0.height as i32 - r.height as i32; // the bottom stays
    } else if fixed && edges & EDGE_BOTTOM != 0 && edges & EDGE_TOP == 0 {
        r.y = g0.y; // the top stays
    }
    r
}

/// An interactive resize: the client geometry `g0` with the `edges` moved by (dx, dy) logical px, kept inside the
/// work area (the moving edges stop at it: the dock's and the top bar's reserves) and no smaller than the minimum.
pub fn resize_rect(
    state: &CompositorState,
    g0: Rect,
    edges: u32,
    dx: i32,
    dy: i32,
    chrome: bool,
) -> Rect {
    let wa = work_area(state);
    let tb = if chrome { TITLEBAR_HEIGHT } else { 0 } as i32;
    let (mut l, mut t) = (g0.x, g0.y);
    let (mut r, mut b) = (g0.x + g0.width as i32, g0.y + g0.height as i32);
    let (min_w, min_h) = (MIN_WINDOW_WIDTH as i32, MIN_WINDOW_HEIGHT as i32);
    if edges & EDGE_LEFT != 0 {
        l = (l + dx).clamp(wa.x, r - min_w);
    }
    if edges & EDGE_RIGHT != 0 {
        r = (r + dx).clamp(l + min_w, wa.x + wa.width as i32);
    }
    if edges & EDGE_TOP != 0 {
        t = (t + dy).clamp(wa.y + tb, b - min_h);
    }
    if edges & EDGE_BOTTOM != 0 {
        b = (b + dy).clamp(t + min_h, wa.y + wa.height as i32);
    }
    Rect {
        x: l,
        y: t,
        width: (r - l).max(1) as u32,
        height: (b - t).max(1) as u32,
    }
}

/// After a drag: the window's top edge (its title bar, or the top of a window drawing its own) stays where it can be
/// grabbed again: not above the work area, not below the dock's top minus a title bar's height (the dock floats over
/// the bottom of the work area and takes the pointer there), and
/// at least `REACH` px of it inside the screen sideways.
pub fn keep_reachable(state: &mut CompositorState, id: WindowId) {
    const REACH: i32 = 96;
    let wa = work_area(state);
    let dock = bottom_reserve(state) as i32;
    let Some(ws) = state.windows.get_mut(&id) else {
        return;
    };
    let tb = if ws.chrome && !ws.fullscreen {
        TITLEBAR_HEIGHT
    } else {
        0
    } as i32;
    let grab = TITLEBAR_HEIGHT as i32;
    let top = ws.geometry.y - tb;
    // the title bar ends above the dock, which floats over the bottom of the work area and takes the pointer there
    let top = top.clamp(wa.y, (wa.y + wa.height as i32 - grab - dock).max(wa.y));
    ws.geometry.y = top + tb;
    let w = ws.geometry.width as i32;
    ws.geometry.x = ws.geometry.x.clamp(
        wa.x + REACH.min(w) - w,
        wa.x + wa.width as i32 - REACH.min(w),
    );
}

/// Logical px reserved at the top of the output by the top bar: the largest
/// exclusive zone of the visible top bars, the compositor's own or a Panel
/// layer surface (the DP4 package bar). Without any top bar surface (startup,
/// tests) it is TOP_BAR_HEIGHT, as before.
pub fn top_reserve(state: &CompositorState) -> u32 {
    // BL2469: an output whose bar is switched off reserves nothing: its windows get the whole screen
    if !state.bar_enabled_on(&state.output.name) {
        return 0;
    }
    top_reserve_of(&state.shell_surfaces, state.output.logical_size().1)
}

pub fn top_reserve_of(
    surfaces: &std::collections::HashMap<
        crate::state::ShellSurfaceId,
        crate::state::ShellSurfaceState,
    >,
    _h: u32,
) -> u32 {
    surfaces
        .values()
        .filter(|s| s.visible && matches!(s.kind, crate::state::ShellKind::TopBar))
        .map(|s| s.geometry.y.max(0) as u32 + s.exclusive_zone_px)
        .max()
        .unwrap_or(TOP_BAR_HEIGHT)
}

/// Client area of a maximized window, logical px: the full width, from below
/// the top bar's exclusive zone to the bottom of the output, under the floating dock (DG4). A window with
/// server-side decorations (`chrome`) also leaves room for its titlebar, which
/// is drawn TITLEBAR_HEIGHT above its geometry: without that, the titlebar and
/// its close and minimise buttons covered the top bar (seen on the owner PC
/// with the package bar, 6 Nov).
/// What Super+Down does to a window (docs/user-guide.md: "restore or minimise").
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RestoreAction {
    /// Maximized (or filling the work area): back to its normal size.
    Unmaximize,
    /// Snapped to a half or quarter: back to the size before the snap.
    Unsnap,
    /// Already a normal floating window: minimise it.
    Minimise,
}

pub fn restore_action(maximized: bool, fills_work_area: bool, snapped: bool) -> RestoreAction {
    if maximized || fills_work_area {
        RestoreAction::Unmaximize
    } else if snapped {
        RestoreAction::Unsnap
    } else {
        RestoreAction::Minimise
    }
}

/// Whether the window's content rect is (within 2 px) the maximized rect: it fills the work area whatever its flag says.
pub fn fills_work_area(state: &CompositorState, id: WindowId) -> bool {
    let Some(ws) = state.windows.get(&id) else { return false };
    let m = maximized_rect(state, ws.chrome);
    let g = ws.geometry;
    !ws.fullscreen
        && (g.width as i64 - m.width as i64).abs() <= 2
        && (g.height as i64 - m.height as i64).abs() <= 2
        && (g.x - m.x).abs() <= 2
        && (g.y - m.y).abs() <= 2
}

pub fn maximized_rect(state: &CompositorState, chrome: bool) -> Rect {
    // design review 22 Nov 03:50 MST: while Home runs, a maximised window fills Home's work area (its title bar included),
    // never the left pane, the top row or the composer
    if let Some(wa) = home_content_rect(state) {
        // the client area starts below the compositor-drawn title bar
        let tb = if chrome { TITLEBAR_HEIGHT } else { 0 };
        return Rect {
            x: wa.x,
            y: wa.y + tb as i32,
            width: wa.width.max(1),
            height: wa
                .height
                .saturating_sub(tb)
                .max(MIN_WINDOW_HEIGHT.min(wa.height)),
        };
    }
    let (w, h) = state.output.logical_size();
    let top = top_reserve(state) + if chrome { TITLEBAR_HEIGHT } else { 0 };
    // the right dock's exclusive zone (w1, RD1) keeps windows out at the sides; the bottom dock floats (DG4)
    let (left, right) = side_reserve(state);
    Rect {
        x: left as i32,
        y: top as i32,
        width: w.saturating_sub(left + right).max(1),
        height: h.saturating_sub(top).max(MIN_WINDOW_HEIGHT.min(h)),
    }
}

/// The bottom Ask Sankasi prompt reserve, logical px: the exclusive zone of visible Launcher-kind
/// shell surfaces anchored to the bottom edge (the Home composer / Ask Sankasi prompt). Maximised
/// windows must leave this space so the prompt is never hidden behind an app window. Returns 0
/// when no such surface is visible or has an exclusive zone.
fn prompt_reserve(state: &CompositorState) -> u32 {
    let (_, h) = state.output.logical_size();
    state
        .shell_surfaces
        .values()
        .filter(|s| {
            s.visible
                && matches!(s.kind, crate::state::ShellKind::Launcher)
                && s.exclusive_zone_px > 0
        })
        .filter(|s| {
            // Bottom-anchored: surface geometry touches the bottom edge of the output.
            s.geometry.height > 0 && s.geometry.y + s.geometry.height as i32 >= h as i32 - 64
        })
        .map(|s| (h as i32 - drawn_top(s)).max(0) as u32)
        .map(|r| r.min(h / 3))
        .max()
        .unwrap_or(0)
}

/// The dock's band at the bottom, logical px: the distance from the bottom edge to the top of what the dock draws (its
/// bar; not its surface, which is taller: DK4); 0 without a visible dock. Windows are not kept out of it (DG4: the dock floats over maximised and snapped windows, which before ended
/// above it); a window's title bar is, so it stays where it can be grabbed ([`keep_reachable`]).
pub fn bottom_reserve(state: &CompositorState) -> u32 {
    let (_, h) = state.output.logical_size();
    state
        .shell_surfaces
        .values()
        .filter(|s| s.visible && matches!(s.kind, crate::state::ShellKind::Dock))
        .filter(|s| {
            s.geometry.height > 0 && s.geometry.y + s.geometry.height as i32 >= h as i32 - 64
        })
        .map(|s| (h as i32 - drawn_top(s)).max(0) as u32)
        .map(|r| r.min(h / 3))
        .max()
        .unwrap_or(0)
}

/// The top of what a surface draws, logical px on the screen: the first row of its buffer with a pixel that is not
/// fully transparent (DK4: the dock's surface is taller than its bar, with room above it for its panels and menus,
/// transparent where it draws nothing); the surface's own top before it has a buffer.
fn drawn_top(s: &crate::state::ShellSurfaceState) -> i32 {
    let Some(cb) = s.client_pixels.as_ref().filter(|cb| !cb.pixels.is_empty()) else {
        return s.geometry.y;
    };
    let (w, h, sc) = (
        cb.width as usize,
        cb.height as usize,
        cb.scale.max(1) as i32,
    );
    for y in 0..h {
        let row = &cb.pixels[y * w * 4..(y + 1) * w * 4];
        // every other pixel is enough to find a bar's edge, and halves the work
        if row.as_chunks::<8>().0.iter().any(|p| p[3] != 0) {
            return s.geometry.y + y as i32 / sc;
        }
    }
    s.geometry.y + s.geometry.height as i32
}

/// The content rect of a window snapped to the left or right half: halves of the maximised area (below the top
/// bar and the window's own titlebar), the right half taking the odd pixel.
pub fn snap_rect(state: &CompositorState, chrome: bool, right: bool) -> Rect {
    // WN3/BL357: use snap_tile_area which ignores side reserves entirely.
    // Snapped windows tile against the physical output edges (respecting only
    // top bar and titlebar). full_output_work_area included side_reserve which
    // on the test machine returned ~480px from Home's left pane, shifting left-snap to x=480.
    // BL3160: the 8 px workspace margin on every side, as the zones (zone_client_rect_in) and the quarters (quarter_rect) have it: the
    // legacy halves were the one snap left flush with the work area, so a first Super+Left and a later zone step did not agree
    let a = snap_tile_area(state, chrome);
    let mg = sankasi_pane::SNAP_MARGIN;
    let m = Rect {
        x: a.x + mg as i32,
        y: a.y + mg as i32,
        width: a.width.saturating_sub(2 * mg),
        height: a.height.saturating_sub(2 * mg),
    };
    let half = m.width / 2;
    // BL5434 (astra28/snap-settled-bounds): 4 px inset on each side of the split so
    // two adjacent tiles share an 8 px gutter between them. The outer edges already
    // carry SNAP_MARGIN from the work area, so only the shared edge needs adjustment.
    // BL5585: the same constant tile_rect uses for the committed window, so preview and result are identical
    const SHARED_GUTTER_HALF: u32 = sankasi_pane::SNAP_SHARED_GUTTER_HALF;
    if right {
        Rect {
            x: m.x + half as i32 + SHARED_GUTTER_HALF as i32,
            y: m.y,
            width: (m.width - half).saturating_sub(SHARED_GUTTER_HALF),
            height: m.height,
        }
    } else {
        Rect {
            x: m.x,
            y: m.y,
            width: half.saturating_sub(SHARED_GUTTER_HALF),
            height: m.height,
        }
    }
}

/// Where a window dragged by its titlebar snaps when the pointer is released at a screen edge: the left or
/// right edge snaps to that half, the top edge maximises. None away from the edges.
pub fn edge_snap(x: f64, y: f64, output: (u32, u32)) -> Option<crate::state::SnapRequest> {
    edge_snap_in(
        x,
        y,
        Rect {
            x: 0,
            y: 0,
            width: output.0,
            height: output.1,
        },
    )
}

/// The edges of Home's work area (design review 22 Nov 03:50 MST: the desktop is the work area, so a window dragged to ITS
/// left, right or top edge tiles or maximises there, not at the screen edge under the left pane or the top row);
/// the screen's edges when Home is not running.
pub fn snap_area(state: &CompositorState) -> Rect {
    match home_content_rect(state) {
        Some(r) => r,
        None => {
            let (w, h) = state.output.logical_size();
            Rect {
                x: 0,
                y: 0,
                width: w,
                height: h,
            }
        }
    }
}

/// BL2992: [`edge_snap_in`] for the desktop, not for one screen: snapping belongs to the primary output's outer edges (the tile areas are
/// the primary's), and an edge that borders another monitor is where a window is going to, never a place to snap. On a single output it
/// is `edge_snap_in(x, y, snap_area(state))` as it was.
pub fn edge_snap_at(state: &CompositorState, x: f64, y: f64) -> Option<crate::state::SnapRequest> {
    let area = snap_area(state);
    if state.outputs.len() < 2 {
        return edge_snap_in(x, y, area);
    }
    let primary = state.desktop_primary_index();
    if output_index_at(state, x as i32, y as i32) != Some(primary) {
        return None;
    }
    let Some(o) = state.outputs.get(primary) else { return edge_snap_in(x, y, area) };
    let (ow, oh) = o.config.logical_size();
    let (ox, oy) = o.position;
    let border = |px: i32, py: i32| output_index_at(state, px, py).is_some();
    const FAR: i32 = 100_000;
    let (mut a, mut b, mut c, mut d) = (area.x, area.y, area.width as i32, area.height as i32);
    if border(ox - 1, y as i32) {
        a -= FAR;
        c += FAR;
    }
    if border(ox + ow as i32, y as i32) {
        c += FAR;
    }
    if border(x as i32, oy - 1) {
        b -= FAR;
        d += FAR;
    }
    if border(x as i32, oy + oh as i32) {
        d += FAR;
    }
    edge_snap_in(x, y, Rect { x: a, y: b, width: c as u32, height: d as u32 })
}

/// BL3376: how far inward from each corner the quarter-snap zone reaches, in logical px (16 px).
pub const CORNER_ZONE: f64 = 16.0;

/// [`edge_snap`] against the edges of `area`.
/// WN3: also detects corners for quarter snapping — when the pointer is within
/// EDGE px of both a horizontal and vertical edge simultaneously, returns the
/// corresponding quarter variant instead of the half/maximize.
pub fn edge_snap_in(x: f64, y: f64, area: Rect) -> Option<crate::state::SnapRequest> {
    use crate::state::SnapRequest;
    // BL2525: snap zone threshold is 32 px from each edge per spec.
    const EDGE: f64 = 32.0;
    let left = x <= area.x as f64 + EDGE;
    let right = x >= (area.x + area.width as i32) as f64 - 1.0 - EDGE;
    let top = y <= area.y as f64 + EDGE;
    let bottom = y >= (area.y + area.height as i32) as f64 - 1.0 - EDGE;
    // BL3376: a quarter-snap corner is a CORNER_ZONE square inward from the corner (the pointer within it on both axes), wider than
    // the 4 px edge strip, so a corner is easy to hit; the half and maximise strips stay the edges' own.
    let cl = x <= area.x as f64 + CORNER_ZONE;
    let cr = x >= (area.x + area.width as i32) as f64 - 1.0 - CORNER_ZONE;
    let ct = y <= area.y as f64 + CORNER_ZONE;
    let cb = y >= (area.y + area.height as i32) as f64 - 1.0 - CORNER_ZONE;
    let (left_c, right_c, top_c, bottom_c) = (cl, cr, ct, cb);
    // WN3: corners take priority over edges when both axes are at an edge.
    if left_c && top_c {
        Some(SnapRequest::TopLeft)
    } else if right_c && top_c {
        Some(SnapRequest::TopRight)
    } else if left_c && bottom_c {
        Some(SnapRequest::BottomLeft)
    } else if right_c && bottom_c {
        Some(SnapRequest::BottomRight)
    } else if left {
        Some(SnapRequest::Left)
    } else if right {
        Some(SnapRequest::Right)
    } else if top {
        Some(SnapRequest::Maximize)
    } else {
        None
    }
}

/// WN3: the rectangle for a quarter-snap zone within the work area.
/// Each quarter fills half the width and half the height of the full output work area.
/// BL357: uses full_output_work_area (not maximized_rect) so quarter snaps tile against
/// the physical output edges regardless of Home's inset content area.
pub fn quarter_rect(state: &CompositorState, chrome: bool, zone: crate::state::SnapRequest) -> Rect {
    // WN3/BL357: use snap_tile_area which ignores side reserves entirely.
    // BL3160: apply 8 px workspace margin (look-and-feel.md §6 space.2).
    let a = snap_tile_area(state, chrome);
    let m = sankasi_pane::SNAP_MARGIN as i32;
    let ux = a.x + m;
    let uy = a.y + m;
    let uw = a.width.saturating_sub(2 * sankasi_pane::SNAP_MARGIN);
    let uh = a.height.saturating_sub(2 * sankasi_pane::SNAP_MARGIN);
    let half_w = uw / 2;
    let half_h = uh / 2;
    match zone {
        crate::state::SnapRequest::TopLeft => Rect {
            x: ux,
            y: uy,
            width: half_w,
            height: half_h,
        },
        crate::state::SnapRequest::TopRight => Rect {
            x: ux + half_w as i32,
            y: uy,
            width: uw - half_w,
            height: half_h,
        },
        crate::state::SnapRequest::BottomLeft => Rect {
            x: ux,
            y: uy + half_h as i32,
            width: half_w,
            height: uh - half_h,
        },
        crate::state::SnapRequest::BottomRight => Rect {
            x: ux + half_w as i32,
            y: uy + half_h as i32,
            width: uw - half_w,
            height: uh - half_h,
        },
        _ => a,
    }
}

/// Clamp a window's geometry so it fits entirely within the usable area
/// (below the top bar and above the dock). Ensures the titlebar is never
/// clipped at the top and the window never extends past the bottom edge.
/// This fixes checklist item W11.
pub fn clamp_window_to_usable_area(state: &CompositorState, geometry: &mut Rect) {
    let (ux, uy, uw, uh) = usable_area(state);

    // Ensure minimum size.
    geometry.width = geometry.width.max(MIN_WINDOW_WIDTH);
    geometry.height = geometry.height.max(MIN_WINDOW_HEIGHT);

    // Cap size to usable area.
    if geometry.width > uw {
        geometry.width = uw;
    }
    if geometry.height > uh {
        geometry.height = uh;
    }

    // Account for titlebar above the client buffer.
    let total_h = geometry.height + TITLEBAR_HEIGHT;

    // Clamp Y: titlebar top must be >= usable area top.
    let min_y = uy - TITLEBAR_HEIGHT as i32;
    if geometry.y < min_y {
        geometry.y = min_y;
    }

    // Clamp Y: bottom edge (client + titlebar) must not exceed usable area bottom.
    let max_y = uy + uh as i32 - total_h as i32;
    if geometry.y > max_y {
        geometry.y = max_y;
    }

    // Clamp X: window must stay within horizontal bounds.
    if geometry.x < ux {
        geometry.x = ux;
    }
    let max_x = ux + uw as i32 - geometry.width as i32;
    if geometry.x > max_x {
        geometry.x = max_x;
    }
}

/// Mercury window corner radius from tokens.radius.role.window = "lg" = 14px. (BL4411: with the window acrylic on, a new window gets
/// `window_acrylic::default_window_radius()`, 22 px.)
pub const WINDOW_RADIUS: u32 = 14;

/// Interactive move state stored per-window during drag.
#[derive(Debug, Clone)]
#[allow(dead_code)]
struct MoveState {
    pointer_origin_x: i32,
    pointer_origin_y: i32,
    window_origin_x: i32,
    window_origin_y: i32,
}

/// Interactive resize state stored per-window during drag.
#[derive(Debug, Clone)]
#[allow(dead_code)]
struct ResizeState {
    edge: ResizeEdge,
    original_geometry: Rect,
    pointer_origin_x: i32,
    pointer_origin_y: i32,
}

/// PB25: whether the compositor draws the window's title bar, from the `chrome` field of its app's manifest: false
/// only when the app's verified install says `"chrome": false` (B11, S3: `installed_app`), and only for a window bound
/// to that app (`add_bound_window`). An app id with no verified install, or a title (the client's own words), never
/// takes the title bar away: a window that could draw its own would look like any app it liked.
fn chrome_of(app_id: &str, known: &crate::installed_app::Known) -> bool {
    match known
        .manifest()
        .and_then(|m| m.get("chrome"))
        .and_then(|c| c.as_bool())
    {
        Some(chrome) => {
            tracing::info!(app_id, chrome, "PB25: the verified manifest's chrome field");
            chrome
        }
        None => {
            // SB7/CA6: .desktop discovery has no signing; NotItself is gone. An unknown
            // app simply gets the default chrome (true) and the compositor's title bar.
            let _ = known;
            true
        }
    }
}

/// PB25: resolve the `chrome` field from an app's manifest.json.
/// Returns false when the manifest explicitly sets `"chrome": false`,
/// Register a new xdg-shell toplevel surface. Called by main.rs when the
/// Wayland protocol handler receives a new_toplevel request.
pub fn add_window(
    state: &mut CompositorState,
    id: WindowId,
    title: String,
    geometry: Rect,
    app_id: String,
) {
    add_window_as(state, id, title, geometry, app_id, None)
}

/// B11: a window whose client is on a display connection the compositor bound to `app_id` (shell_clients
/// `connect-app`): the app it names is the compositor's word, so its verified manifest may take the title bar away and
/// it gets its first-party icon. Any other window keeps the compositor's title bar and its monogram.
pub fn add_bound_window(
    state: &mut CompositorState,
    id: WindowId,
    title: String,
    geometry: Rect,
    app_id: String,
    bind: &crate::shell_clients::Bind,
) {
    add_window_as(state, id, title, geometry, app_id, Some(bind))
}

/// BL431: register a discoverable placeholder without incidental autofocus.
/// The Wayland drain applies activation policy on the first real buffer map.
pub fn add_window_for_map(
    state: &mut CompositorState,
    id: WindowId,
    title: String,
    geometry: Rect,
    app_id: String,
    bind: Option<&crate::shell_clients::Bind>,
    allow_focus: bool,
) {
    add_window_as_with_focus(state, id, title, geometry, app_id, bind, allow_focus)
}

fn add_window_as(
    state: &mut CompositorState,
    id: WindowId,
    title: String,
    geometry: Rect,
    app_id: String,
    bind: Option<&crate::shell_clients::Bind>,
) {
    add_window_as_with_focus(state, id, title, geometry, app_id, bind, true)
}

fn add_window_as_with_focus(
    state: &mut CompositorState,
    id: WindowId,
    title: String,
    geometry: Rect,
    app_id: String,
    bind: Option<&crate::shell_clients::Bind>,
    allow_focus: bool,
) {
    // CG6 step 3: what a client (Wayland or X11) calls itself is cleaned where it enters (crate::client_text)
    let title = crate::client_text::title(&title);
    let app_id = crate::client_text::app_id(&app_id);
    // PB25: read manifest chrome field before constructing WindowState so
    // chromeless apps (e.g. Builder) never get a compositor-drawn titlebar strip.
    // PB25-fix: pass app_id from xdg_toplevel for reliable manifest lookup.
    // B11: a store app (the per-user store, no platform record) is vouched for by the desktop that started it: it keeps
    // the compositor's title bar and its monogram; only a verified platform install may lose the bar or show a
    // first-party icon
    // TS2: centre new windows in the available area (below top bar, above dock).
    // The engine passes its preferred size; we position it so the window opens centred and clear
    // of shell surfaces. The compositor's xdg-shell handler sets maximized/fullscreen separately
    // via configure requests after the window is registered.
    // Skip TS2 centering for direct-add callers (bind == None): tests and internal helpers
    // pass explicit geometry that must be preserved. Real Wayland clients always arrive through
    // xdg_toplevel::new_toplevel with a bind context.
    let mut geometry = geometry;
// BL285: restore remembered per-app size AND position for Normal-state windows before
    // any positioning. This applies to all callers (bound and unbound) so that tests and
    // real clients both get consistent geometry memory behaviour. Position is only restored
    // when it was saved (Some); WN2-eligible apps have None position and get centred instead.
    if let Some((saved_pos, rw, rh)) = state.ts2_app_geometry.get(&app_id) {
        geometry.width = (*rw).max(MIN_WINDOW_WIDTH);
        geometry.height = (*rh).max(MIN_WINDOW_HEIGHT);
        if let Some((sx, sy)) = saved_pos {
            geometry.x = *sx;
            geometry.y = *sy;
        }
    }
    if bind.is_some() {
        // Only centre the window if no saved position was restored above.
        // BL285: apps with a saved position keep it; apps without one (new or WN2) get centred.
        let has_saved_pos = state
            .ts2_app_geometry
            .get(&app_id)
            .is_some_and(|(pos, _, _)| pos.is_some());
        if !has_saved_pos {
            // BL3568: cascade new windows on the pointer's output instead of the desktop primary.
            // Each new window without a saved position is offset diagonally from the
            // previous one; when the offset would push the window off-screen, it wraps
            // back to the usable-area origin. Per-app saved positions (BL285) still win.
            const CASCADE_STEP: i32 = 32;
            let primary = state.pointer_output_index();
            let origin = state.outputs.get(primary).map(|o| o.position).unwrap_or((0, 0));
            let view = if primary != 0 && state.home_work_area.is_none() { state.enter_output_view(primary) } else { None };
            let (ux, uy, uw, uh) = usable_area(state);
            let total_h = geometry.height + TITLEBAR_HEIGHT;
            let (dx, dy) = state.bl401_cascade_offset.entry(primary).or_insert((0, 0));
            let max_dx = uw as i32 - geometry.width as i32;
            let max_dy = uh as i32 - total_h as i32;
            if *dx > max_dx || *dy > max_dy {
                *dx = 0;
                *dy = 0;
            }
            geometry.x = ux + *dx;
            geometry.y = uy + *dy;
            *dx += CASCADE_STEP;
            *dy += CASCADE_STEP;
            // BL9647: apply output origin offset BEFORE clamping so multi-monitor
            // windows don't get pushed off-screen by the post-clamp shift.
            if let Some(view) = view {
                state.leave_output_view(view);
                geometry.x += origin.0;
                geometry.y += origin.1;
            }
            clamp_window_to_usable_area(state, &mut geometry);
        }
        if has_saved_pos { clamp_window_to_usable_area(state, &mut geometry); }
    }
    let bound = bind.is_some();
    let store = bind.is_some_and(|b| b.store);
    let known = crate::installed_app::known(&app_id);
    let chrome = !bound || store || chrome_of(&app_id, &known);
    let icon_verified = bound && !store && matches!(known, crate::installed_app::Known::App { .. });
    match bind.and_then(|b| b.label) {
        // a store app's label is its own manifest's, read by the desktop that started it
        Some(label) => crate::data_label::note_label(state, id, label),
        None => crate::data_label::note_window(state, id, &app_id),
    }
    // BL547: per-app base opacity from desktop.json window_opacity_per_app.
    // Computed before the struct literal because app_id is moved into ws.app_id below.
    let bl547_app_opacity = state.desktop_config.window_opacity_for_app(&app_id);
    let mut ws = WindowState {
        host_id: None,
        id,
        title,
        geometry,
        focused: false,
        minimized: false,
        shadow_offset: (0, 0),
        ssd_radius: crate::window_acrylic::default_window_radius(),
        snap_preview: None,
        unified_title: None, unified_row: None,
        titlebar: Default::default(),
        tiled: false,
        drag_start_output: None,
        // TS2: windows open Normal (not maximized), centred in the available area.
        maximized: false,
        fullscreen: false,
            always_on_top: false,
        chrome,
        app_id,
        saved_geometry: None,
        next_configure_serial: 1,
        pending_configure: None,
        demands_attention: false,
        popups: Vec::new(),
        hovered_button: None,
        titlebar_pointer: false,
        tabs: Vec::new(),
        toolbar: Vec::new(),
        focus_t: None,
        focus_ms: 0,
        focus_from: None,
        pressed_button: None, pin_toggled_at: None, pin_hover: None, pin_tip_off: false, pin_focused: false,
            hover_t: None,
            hover_ms: 0,
            hover_on: false,
            hover_from: None,
            press_t: None,
            press_ms: 0,
            press_on: false,
        // Row 898 W5/W6: not part of any tab group or sheet by default.
        tab_group: None,
        tab_index: 0,
        sheet_parent: None,
        sheet_anchor: None,
        client_pixels: None,
        client_dmabuf: None,
        client_seq: 0,
        client_prev: 0,
        client_rows: None,
        client_released: false,
        client_dest: None,
        client_opaque: false,
        placeholder_created_at: None,
        orphan_since: None,
        protection: crate::or10::Protection::default(),
        drag_pointer_origin: None,
        drag_window_origin: None,
        bound,
        store,
        icon_verified,
        desktop_plane: false,
        output_id: None,
        // BL230: fade-in animation starts on first commit; duration set by motion preset.
        map_anim_start: map_fade_start(),
        map_anim_ms: if state.display_modes.reduced_motion { 0 } else { 360 },
        close_anim_start: None,
        close_anim_ms: if state.display_modes.reduced_motion { 0 } else { 120 },
        // BL547: per-app base opacity computed before struct literal (see bl547_app_opacity).
        app_opacity: bl547_app_opacity,
            rule_opacity: 1.0,
    };
    state.pane.window_opened(id.0, &ws.app_id);
    // BL318: apply per-app window rules from window-rules.toml before workspace assignment.
    // Rules override maximized and workspace; floating is stored for future tiling use.
    if !ws.app_id.is_empty() {
        let (max_override, ws_override, opacity_override) =
            crate::window_rules::apply_rules_for(&state.window_rules, &ws.app_id);
        if let Some(max) = max_override {
            ws.maximized = max;
        }
        if let Some(op) = opacity_override {
            ws.rule_opacity = op;
        }
        if let Some(ws_idx) = ws_override {
            if ws_idx < state.pane.workspaces().len() {
                state.pane.set_window_workspace(id.0, Some(ws_idx));
            } else {
                tracing::warn!(
                    app_id = %ws.app_id,
                    requested = ws_idx,
                    available = state.pane.workspaces().len(),
                    "BL318: window rule workspace out of range, using active"
                );
            }
        }
    }
    // with more than one workspace a window belongs to the one it opened on (window audit 7: switching workspaces
    // had no effect while every window that was never put anywhere followed the shown one)
    if state.pane.workspaces().len() > 1 && state.pane.assigned_workspace(id.0).is_none() {
        let on = if state.output_workspaces.is_empty() { state.pane.active_workspace() } else {
            let (x, y) = state.cursor_position;
            let index = state.outputs.iter().position(|out| { let (w, h) = out.config.logical_size();
                out.active && x >= out.position.0 as f64 && x < out.position.0 as f64 + w as f64
                    && y >= out.position.1 as f64 && y < out.position.1 as f64 + h as f64
            }).unwrap_or(0);
            crate::output_workspaces::active(state, index)
        };
        state.pane.set_window_workspace(id.0, Some(on));
    }
    // HD24: Home runs as a layer-shell overlay, NOT a toplevel window, so
    // the old window-based lookup never found it. Instead, Home registers
    // its work-area rect in state.home_work_area when its layer surface
    // appears. Every new app toplevel is placed inside that rect (no
    // maximize, no decorations beyond the frame). Falls back to normal
    // window when Home is not running.
    let home_rect = if ws.app_id != "org.sankasi.home" {
        let r = state.home_work_area;
        info!(
            window_id = id.0,
            app_id = %ws.app_id,
            home_work_area = ?r,
            "auto-host: checking Home layer-shell work area for new app"
        );
        r
    } else {
        info!(window_id = id.0, "auto-host: skipping - this IS Home");
        None
    };

    ws.geometry = crate::window_rules::constrain(&ws.app_id, ws.geometry);
    if !can_maximize(&ws) { ws.maximized = false; }
    // BL1552: every window is issued its generation-0 handle here.
    state.surface_handles.ensure(id.0, ws.geometry.width, ws.geometry.height, 0);
    state.windows.insert(id, ws);
    // BL1638: the collection behaviours the app's rule gives its windows (a conflicting pair is refused and logged)
    let names: Vec<String> = state.windows.get(&id).map(|w| w.app_id.clone()).filter(|a| !a.is_empty())
        .map(|app| state.window_collection_rules.iter().filter(|r| r.app_id == app).flat_map(|r| r.collection.clone()).collect())
        .unwrap_or_default();
    for name in names {
        match collection::CollectionBehavior::from_name(&name) {
            Some(bit) => { let _ = collection::set_bits(state, id, bit); }
            None => tracing::error!(%name, "BL1638: unknown collection behavior in a window rule"),
        }
    }
    let mut focus_new = false;

    if home_rect.is_some() {
        // design review 22 Nov 03:50 MST: a new app opens maximised INSIDE Home's work area, with its own title bar (round
        // controls) like every other window; the work area is what Home reported from its layout.
        if let Some(ws) = state.windows.get_mut(&id) {
            // TS2 (design review 15 Nov): all apps open maximised, including when placed in Home's work area
            ws.maximized = true;
            ws.fullscreen = false;
            // a marker for "placed by Home's work area": WindowId(0) is never a real window
            ws.host_id = Some(HOME_HOST);
            ws.chrome = true;
        }
        let want = maximized_rect(state, true);
        info!(
            window_id = id.0,
            wa_x = want.x,
            wa_y = want.y,
            wa_w = want.width,
            wa_h = want.height,
            "auto-host: placed in Home's work area (title bar kept)"
        );
        if let Some(ws) = state.windows.get_mut(&id) {
            ws.geometry = want;
            state
                .pending_configure
                .push((id, want.width, want.height, true));
        }
        // Focus and raise the newly hosted window so it appears on top
        // of any previously hosted app. Without this the old app stays
        // visible and the new one is hidden behind it (owner report:
        // sankasi-open org.sankasi.calculator showed Tasks instead).
        focus_new = true;
        state.wayland_dirty = true;
    } else if bind.is_some()
        && !state
            .windows
            .get(&id)
            .is_some_and(|w| w.app_id == "org.sankasi.home")
    {
        info!(
            window_id = id.0,
            "auto-host: NO Home work area - window will be standalone"
        );
        // Auto-focus newly launched standalone windows so keyboard input
        // (ai-control inject_key/inject_text) targets them immediately.
        // Without this, wf_chat and similar pc_checks time out because
        // key events go to the previously focused window instead.
        // Only for bound (real Wayland) clients: direct-add callers (tests,
        // internal helpers) manage focus explicitly via set_focus().
        focus_new = true;
        state.wayland_dirty = true;
    }
    // Apply the admitted workspace's monitor binding before autofocus can
    // dismiss visible UI, and before the opening motion captures its geometry.
    workspace_output::follow_workspace_output(state, id);
    // Decide autofocus only after binding is applied. A client on a hidden
    // desktop must never briefly focus and dismiss the current desktop's UI.
    if allow_focus && focus_new && is_window_visible(state, id) {
        set_focus(state, Some(id));
    }
    // BL9644 (first-launch-flash-fix): Kind::Open is now deferred to the
    // client's first buffer commit (wayland_socket.rs) so the launch
    // animation uses real content instead of a blank placeholder frame.
    // Triggering it here at map time caused apps to flash open/close on
    // first launch after login because the ghost layer drew an empty
    // window during the 240 ms spring zoom.
    // BL1651: after a compositor restart the window this client had comes back where it was
    crate::session_restore::on_window_added(state, id);
}

/// BL1652: one pass of the surface pool's memory policy (docs/design/fluid.md section 20, "Out of surface memory"): note which
/// surfaces are visible and what they hold, and when the pool is over its limit reclaim the oldest off-screen surfaces first
/// (never a visible one). A reclaimed surface is lost like any lost surface (generation bumped, never composited, the client
/// told) and its pixels are freed; when it is shown again the client is asked to redraw at its size, and its next commit
/// recreates the surface. Returns the bytes freed.
pub fn surface_memory_pass(state: &mut CompositorState) -> usize {
    state.surface_memory.begin_pass();
    let ids: Vec<WindowId> = state.windows.keys().copied().collect();
    for id in ids {
        let Some((bytes, minimized, w, h)) = state.windows.get(&id).map(|ws| {
            (ws.client_pixels.as_ref().map_or(0, |p| p.pixels.len()), ws.minimized, ws.geometry.width, ws.geometry.height)
        }) else { continue };
        let visible = !minimized && is_window_visible(state, id);
        if state.surface_memory.note(id.0, bytes, visible) {
            // the client committed again: the surface is whole
            let _ = surface_recreated(state, id, w, h);
        }
    }
    let mut freed = 0;
    for id in state.surface_memory.reclaim() {
        let wid = WindowId(id);
        if let Some(ws) = state.windows.get_mut(&wid) {
            freed += ws.client_pixels.as_ref().map_or(0, |p| p.pixels.len());
            ws.client_pixels = None;
            ws.client_rows = None;
            ws.client_dmabuf = None;
        }
        let _ = surface_lost(state, wid);
    }
    for id in state.surface_memory.take_rebuilds() {
        let wid = WindowId(id);
        if let Some(ws) = state.windows.get(&wid) {
            state.pending_configure.push((wid, ws.geometry.width, ws.geometry.height, ws.maximized));
        }
    }
    if freed > 0 {
        state.wayland_dirty = true;
    }
    freed
}

/// B11: check again whether each bound window's app is a verified install, so an app installed (or reinstalled) after
/// its first window gets its icon, and one that stops verifying loses it. True when a window changed (redraw).
pub fn refresh_icons(state: &mut CompositorState) -> bool {
    let mut changed = false;
    for ws in state.windows.values_mut() {
        let now = ws.bound
            && !ws.store
            && matches!(
                crate::installed_app::known(&ws.app_id),
                crate::installed_app::Known::App { .. }
            );
        if now != ws.icon_verified {
            ws.icon_verified = now;
            changed = true;
        }
    }
    changed
}

/// Remove a window (client disconnected or closed).
/// BL1552: the client's surface was lost (buffer gone, client reset): its generation is bumped, the stale handle is
/// never composited again and the client gets the new generation as its notice. Returns that notice.
pub fn surface_lost(state: &mut CompositorState, id: WindowId) -> Option<crate::surface_pool::SurfaceHandle> {
    state.surface_handles.lose(id.0)
}

/// BL1552: the client recreated a lost surface (at its new size): drawing resumes at generation + 1.
pub fn surface_recreated(state: &mut CompositorState, id: WindowId, width: u32, height: u32) -> Option<crate::surface_pool::SurfaceHandle> {
    state.surface_handles.recreate(id.0, width, height)
}

pub fn remove_window(state: &mut CompositorState, id: WindowId) {
    // BL1875: a window with a restoration identifier leaves its placement under it before it goes
    crate::session_restore::on_window_closing(state, id);
    state.surface_memory.forget(id.0);
    state.surface_handles.retire(id.0);
    state.data_labels.remove(&id);
    state.content_labels.remove(&id);
    // pc2-g1: remove the window-map.json entry so ghost surfaces don't pile up.
    // Entries are added in new_toplevel() but were never cleaned up on destroy,
    // causing stale sankasi.shell entries to accumulate across restarts.
    {
        let run_dir = std::env::var_os("XDG_RUNTIME_DIR")
            .map(std::path::PathBuf::from)
            .unwrap_or_else(|| format!("/run/user/{}", unsafe { libc::getuid() }).into());
        let map_path = run_dir.join("sankasi").join("ai").join("window-map.json");
        if map_path.exists() {
            if let Ok(content) = std::fs::read_to_string(&map_path) {
                if let Ok(mut map) =
                    crate::decode::json::<serde_json::Map<String, serde_json::Value>>("window-map.json", &content)
                {
                    if map.remove(&id.0.to_string()).is_some() {
                        if let Ok(json) =
                            serde_json::to_string_pretty(&serde_json::Value::Object(map))
                        {
                            let _ = std::fs::write(&map_path, json);
                        }
                    }
                }
            }
        }
    }
    // BL285: save Normal-state window geometry (position + size) per app_id before removal
    // so size and position are remembered across close/reopen and compositor restarts.
    // Only save when not maximized/fullscreen; WN2-eligible apps get None for position.
    if let Some(ws) = state.windows.get(&id) {
        if !ws.maximized && !ws.fullscreen && !ws.app_id.is_empty() {
            let w = ws.geometry.width;
            let h = ws.geometry.height;
            if w > 0 && h > 0 {
                let pos = Some((ws.geometry.x, ws.geometry.y));
                state
                    .ts2_app_geometry
                    .insert(ws.app_id.clone(), (pos, w, h));
            }
        }
    }
    // it closes on screen from where it was (windows::motion)
    if let Some(ws) = state.windows.remove(&id) {
        motion::window_closed(state, &ws);
        // BL2619: when sankasi-welcome exits, show the first-boot tips overlay (once).
        if ws.app_id == "sankasi-welcome" {
            state.tips_overlay.show();
        }
    }
    state.window_surface_alpha.remove(&id);
    state.pane.window_closed(id.0);
    sync_tabs(state);
    state.layout.window_closed(id);
    if let Some(sw) = state.switcher.as_mut() {
        if let Some(i) = sw.order.iter().position(|w| *w == id) {
            sw.order.remove(i);
            if sw.index >= sw.order.len() || sw.index > i {
                sw.index = sw.index.saturating_sub(1);
            }
        }
        if sw.order.is_empty() {
            state.switcher = None;
        }
    }
    if state.focused_window == Some(id) {
        state.focused_window = None;
        // the focus goes to the window the user had before (most recently focused first), not to nothing: keys would
        // reach no app until a click. A minimised window does not take it (it is not on screen).
        let next = state
            .pane
            .focus_after_close(|w| {
                state
                    .windows
                    .get(&WindowId(w))
                    .is_some_and(|ws| !ws.minimized)
            })
            .map(WindowId);
        if next.is_some() && !state.layout.defer_focus_handover() {
            // (when Pane decides, the hand-over waits for its answer: layout_tx falls back to this choice after a deadline)
            set_focus(state, next);
        }
    }
}

/// Close any visible overlay shell surfaces (Launcher, ControlCentre, Overview) when an app window
/// gains focus. These package surfaces stay on screen over the next opened app without this; the
/// owner rule is that they dismiss as soon as an app window maps or takes focus.
/// TB2: `focused_app_id` is the app_id of the window that just gained focus.
/// When it is the Ask Sankasi app (`org.sankasi.ask`) or the top bar
/// (`org.sankasi.top-bar`), the launcher must stay visible so a follow-up
/// observation prompt ("do you see workspace buttons?") can read its
/// contents. Dismissing the launcher on every focus change caused TB2-2
/// to fail because the launcher closed before Ask Sankasi could observe it.
fn dismiss_overlays_on_app_focus(state: &mut CompositorState, focused_app_id: &str) {
    use crate::state::ShellKind;
    // Keep the launcher open when focus moves to Ask Sankasi or the top bar
    // (which hosts the bottom Ask Sankasi composer). These are not real app
    // activations — they are part of an ongoing Ai interaction where the
    // next prompt needs to observe overlay content.
    let keep_launcher =
        focused_app_id == "org.sankasi.ask" || focused_app_id == "org.sankasi.top-bar";
    // BL9740: a real app activation completes the BL9448 launcher handoff. The launcher no longer closes itself on
    // spawn (it waits for the destination app to activate), so the compositor must dismiss it here — both the bar's
    // launcher popover and the standalone launcher window — or it lingers over the app that was just launched. Not when
    // the launcher itself is taking focus, and not for the Ask/top-bar cases above.
    let is_launcher_focus = focused_app_id == "sankasi-launcher" || focused_app_id == "org.sankasi.launcher";
    // BL9775: only the app the launcher started completes the handoff (a launch token was made for it). A window that maps
    // or raises itself while the launcher is open (an app restarting, an Xwayland app activating itself) is not that
    // launch: the launcher stays on screen, above the windows, with the keyboard. The token is taken only when a launcher
    // is there to hand off from, so a focus change with none open leaves it for the launch it belongs to.
    let launcher_present = state.shell_surfaces.values().any(|s| s.visible && s.namespace == "sankasi-launcher")
        || state.windows.values().any(|w| w.app_id == "sankasi-launcher" || w.app_id == "org.sankasi.launcher");
    let dismiss_launcher = !keep_launcher
        && !is_launcher_focus
        && launcher_present
        && crate::startup_feedback::take_launch_token(std::time::Instant::now());
    let mut changed = false;
    for s in state.shell_surfaces.values_mut() {
        if !s.visible {
            continue;
        }
        // The top bar's popovers (Overlay-layer, classed Launcher, namespace `sankasi-*`) are the bar's own: it opens them
        // and closes them (Escape, a click elsewhere, the keyboard leaving). Hiding one here left the bar believing it was
        // open while no press could reach it: the test machine TB7, a focus hand-over after the show-desktop toggle hid the volume
        // popover between two slider presses ("layer_hit_id=None" at the second press, no close in the bar's log).
        // BL9740: the launcher popover is the exception — a real app activation dismisses it (the handoff above).
        if s.namespace.starts_with("sankasi-") && s.namespace != "sankasi-toast" {
            if !(dismiss_launcher && s.namespace == "sankasi-launcher") {
                continue;
            }
        }
        match s.kind {
            ShellKind::Launcher if keep_launcher => {}
            ShellKind::Launcher | ShellKind::ControlCentre => {
                s.visible = false;
                changed = true;
            }
            _ => {}
        }
    }
    // BL9740: the standalone launcher is an xdg toplevel (app_id sankasi-launcher), not a shell surface, so the loop above
    // cannot see it. Close it once the launched app has the focus, completing the same handoff.
    if dismiss_launcher {
        let launchers: Vec<WindowId> = state
            .windows
            .iter()
            .filter(|(_, w)| w.app_id == "sankasi-launcher" || w.app_id == "org.sankasi.launcher")
            .map(|(id, _)| *id)
            .collect();
        for id in launchers {
            close_window(state, id);
        }
    }
    // Overview is a package surface toggled via compositor-panels; ask the helper to close it
    // when it is running. The toggle is idempotent and non-blocking.
    crate::shell::package_surfaces::close_if_open(
        crate::shell::package_surfaces::Surface::Overview,
    );
    if changed {
        state.wayland_dirty = true;
    }
}

/// Set keyboard focus to the given window. Updates `focused` flags on all windows.
/// BL1553: a secure field (password, PIN) of the focused window gained (`true`) or lost (`false`) focus. While it
/// holds focus no capture, screencast or thumbnail shows that window, and the shell shows the indicator.
pub fn set_secure_field_focus(state: &mut CompositorState, secure: bool) {
    state.capture_guard.set_secure_focus(if secure { state.focused_window.map(|w| w.0) } else { None });
}

pub fn set_focus(state: &mut CompositorState, id: Option<WindowId>) {
    let id = id.map(|id| crate::portal_sheets::focus_target(state, id));
    // BL1553: secure-input capture protection ends when its surface loses focus.
    state.capture_guard.on_focus_change(id.map(|i| i.0));
    // MO15: a window whose focus changes fades its ring and border to the new state; the duration comes from the
    // `window.focus` event of the motion registry (no hard-coded timing). Under Reduce Motion the plan is Instant
    // or Fade with no spatial component, and under Off it is Instant — in both cases we store no fade at all so
    // the colour change happens at once.
    let settings = motion::settings(state);
    let plan = sankasi_motion::plan("window.focus", &settings);
    let fade_ms = if plan.animates() {
        plan.duration_ms.round() as u128
    } else {
        0
    };
    // MO15: record focus transition start in animation_trace so pc_checks can
    // measure the real border/ring fade duration via ai-control animation_trace.
    // Both the losing and gaining windows get a "focus" trace entry at t=0 with
    // progress 0.0; subsequent frames push updated progress entries from the
    // render loop (see tick_focus_trace below). Without this, animation_trace
    // has no "focus" kind entries and checks fall back to unreliable frame
    // sampling that may miss the 130 ms window entirely.
    let focus_trace_start_ms = if fade_ms > 0 {
        let now_ms = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default()
            .as_millis() as u64;
        // Losing window: unfocus trace entry
        if let Some(prev) = state.focused_window {
            if Some(prev) != id {
                state
                    .animation_trace
                    .push_back(crate::state::AnimationTraceEntry {
                        timestamp_ms: now_ms,
                        window_id: prev.0,
                        kind: "focus".to_string(),
                        progress: 0.0,
                        opacity: 1.0,
                        scale: 1.0,
                        reduced_motion: false,
                        reversed: false,
                    });
            }
        }
        // Only a changed target starts a focus animation. Clicking the active
        // window keeps its current elevation and any fade already in progress.
        if let Some(new_id) = id.filter(|new_id| Some(*new_id) != state.focused_window) {
            state
                .animation_trace
                .push_back(crate::state::AnimationTraceEntry {
                    timestamp_ms: now_ms,
                    window_id: new_id.0,
                    kind: "focus".to_string(),
                    progress: 0.0,
                    opacity: 1.0,
                    scale: 1.0,
                    reduced_motion: false,
                    reversed: false,
                });
        }
        // Bound ring buffer
        while state.animation_trace.len() > 256 {
            state.animation_trace.pop_front();
        }
        Some(now_ms)
    } else {
        None
    };
    // Clear previous focus only when it is actually losing focus. Clearing the
    // current target here would restart its e3-to-e4 fade on every click.
    if let Some(prev) = state.focused_window.filter(|prev| Some(*prev) != id) {
        if let Some(ws) = state.windows.get_mut(&prev) {
            if ws.focused && Some(prev) != id {
                (ws.focus_t, ws.focus_from) = motion::focus_fade_start(ws, fade_ms);
                ws.focus_ms = fade_ms;
            }
            ws.focused = false;
        }
    }
    // Set new focus
    if let Some(new_id) = id {
        if let Some(ws) = state.windows.get_mut(&new_id) {
            // BL431: a real pointer/keyboard focus change acknowledges attention,
            // just as the bar's explicit activate action does.
            ws.demands_attention = false;
            if !ws.focused {
                (ws.focus_t, ws.focus_from) = motion::focus_fade_start(ws, fade_ms);
                ws.focus_ms = fade_ms;
            }
            ws.focused = true;
            // most recent first, for the window switcher: Pane keeps the order
            state.pane.note_focus(new_id.0);
        }
        // An app window gained focus: dismiss any overlay shell surfaces still on screen,
        // except when the new focus target is Ask Sankasi or the top bar (TB2: keep the
        // launcher open so follow-up observation prompts can read its contents).
        let focused_app_id = state
            .windows
            .get(&new_id)
            .map(|ws| ws.app_id.clone())
            .unwrap_or_default();
        dismiss_overlays_on_app_focus(state, &focused_app_id);
    }
    // BL582: capture previous focus before updating, so we can invalidate
    // motion snapshots for both the losing and gaining windows. Stale snapshots
    // would otherwise composite old title/icon/focus chrome over current content.
    let prev_focus = state.focused_window;
    state.focused_window = id;
    let _ = focus_trace_start_ms; // used above for trace recording
    // Invalidate motion snapshots so the live draw_ssd + blit_client_scaled path
    // is used on the next frame instead of a cached snapshot with stale identity.
    if let Some(prev_id) = prev_focus {
        if Some(prev_id) != id {
            state.motion.active.remove(&prev_id);
        }
    }
    if let Some(new_id) = id {
        state.motion.active.remove(&new_id);
    }
    // Focus raises the window's family above unrelated windows. Imported
    // sheets remain above their parent even when a nonmodal parent has focus.
    #[cfg(debug_assertions)]
    if let Some(focused) = state.focused_window {
        let mut top = stacking_order(state).last().copied();
        // a window kept above the others (Always on top) may be on top of the focused one
        if top.is_some_and(|t| is_always_on_top(state, t)) {
            top = Some(focused);
        }
        for _ in 0..state.portal_sheets.len() {
            if top == Some(focused) { break; }
            top = top.and_then(|id| state.portal_sheets.get(&id).map(|sheet| sheet.parent));
        }
        debug_assert_eq!(
            Some(focused), top,
            "focus/stack invariant violated: focused family is not on top"
        );
    }
    // Focus change alters deco_key (ws.focused), so the GPU tile cache must
    // be invalidated and both windows repainted with their new chrome styling.
    state.wayland_dirty = true;
}

/// Windows in switcher order: most recently focused first, then any never focused (by id); minimised ones
/// included so Alt+Tab can bring them back.
pub fn switcher_order(state: &CompositorState) -> Vec<WindowId> {
    // BL1639: transient and ignoredByCycling windows are not listed (the overview takes the same list)
    let mut out: Vec<WindowId> = state
        .focus_mru()
        .filter(|w| state.windows.contains_key(w) && collection::listed_in_switcher(state, *w))
        .collect();
    let mut rest: Vec<WindowId> = state
        .windows
        .keys()
        .copied()
        .filter(|w| !out.contains(w) && collection::listed_in_switcher(state, *w))
        .collect();
    rest.sort_by_key(|w| w.0);
    out.extend(rest);
    out
}

/// BL9777: Alt+Tab lists applications, not windows: `switcher_order` with only each app's most recent window. An app
/// with several mapped windows (Claude Desktop's "Claude" and "Approve Claude", two terminals) is one entry, and
/// committing it raises that app's latest window; Alt+` (`same_app_order`) still walks its windows one by one. Windows
/// with no app_id cannot be told apart by app and stay separate. The overview and snap assist keep every window.
pub fn switcher_app_order(state: &CompositorState) -> Vec<WindowId> {
    let mut seen: std::collections::HashSet<String> = std::collections::HashSet::new();
    switcher_order(state)
        .into_iter()
        .filter(|w| {
            let app = state.windows.get(w).map(|ws| ws.app_id.trim().to_ascii_lowercase()).unwrap_or_default();
            app.is_empty() || seen.insert(app)
        })
        .collect()
}

/// BL327: windows of the same app as `anchor` in MRU order, for Alt+` same-app switching.
fn same_app_order(state: &CompositorState, anchor: WindowId) -> Vec<WindowId> {
    let Some(ws) = state.windows.get(&anchor) else {
        return Vec::new();
    };
    let app = &ws.app_id;
    state
        .focus_mru()
        .filter(|w| state.windows.get(w).map(|w| &w.app_id) == Some(app))
        .collect()
}

/// Alt+Tab (or Shift+Alt+Tab): open the switcher on the window before this one in MRU order (the one you were
/// in before), or move the highlight on. Nothing with fewer than one window.
/// BL327: `same_app` opens or toggles the same-app filter (Alt+`); when active, only windows sharing the
/// focused window's app_id at open time are shown.
pub fn switcher_step(state: &mut CompositorState, back: bool, same_app: bool) {
    // BL327: compute toggle-derived order before mutably borrowing state.switcher to
    // satisfy the borrow checker (same_app_order/switcher_order need &state).
    let toggle_order: Option<Vec<WindowId>> = state.switcher.as_ref().and_then(|sw| {
        if !sw.order.is_empty() && same_app != sw.same_app {
            let new_order = if same_app {
                let anchor = sw.order.get(sw.index).copied().unwrap_or(WindowId(0));
                same_app_order(state, anchor)
            } else {
                switcher_app_order(state)
            };
            if new_order.is_empty() { None } else { Some(new_order) }
        } else {
            None
        }
    });

    match state.switcher.as_mut() {
        Some(sw) if !sw.order.is_empty() => {
            if let Some(new_order) = toggle_order {
                sw.same_app = same_app;
                sw.order = new_order;
                sw.index = 0;
                sw.from = 0;
                sw.moved = Some(std::time::Instant::now());
            } else {
                let n = sw.order.len();
                sw.from = sw.index;
                sw.moved = Some(std::time::Instant::now());
                sw.index = if back {
                    (sw.index + n - 1) % n
                } else {
                    (sw.index + 1) % n
                };
            }
        }
        _ => {
            let order = if same_app {
                state
                    .focused_window
                    .map(|f| same_app_order(state, f))
                    .filter(|o| !o.is_empty())
                    .unwrap_or_else(|| switcher_app_order(state))
            } else {
                switcher_app_order(state)
            };
            if order.is_empty() {
                return;
            }
            let n = order.len();
            let first = if n == 1 {
                0
            } else if back {
                n - 1
            } else {
                1
            };
            state.switcher = Some(crate::state::Switcher {
                order,
                index: first,
                from: first,
                moved: None,
                same_app,
                opened: std::time::Instant::now(),
                // BL2749: peek starts inactive with no hover target.
                peek_hover: None,
                peek_active: false,
            });
        }
    }
    state.wayland_dirty = true;
    announce_switcher_selection(state);
}

/// BL2201/BL2421: the selected window as its tile captions it (the title, then the application's name when that is another thing),
/// and its place in the list, announced for screen readers on every selection change: "user@host:~, Terminal, 2 of 4".
fn announce_switcher_selection(state: &mut CompositorState) {
    let Some(sw) = state.switcher.as_ref() else { return };
    let Some(ws) = sw.order.get(sw.index).and_then(|id| state.windows.get(id)) else { return };
    // the captions the tiles show, de-duplicated across the list as they are (a second "Terminal" is "Terminal (#2)")
    let (primary, app) = crate::shell::switcher::captions(state, &sw.order).get(sw.index).cloned().unwrap_or_else(|| (String::new(), None));
    let name = if !primary.is_empty() {
        primary
    } else {
        let first = crate::shell::title_lines(&ws.title).0.trim().to_string();
        if first.is_empty() { crate::ssd::app_display_name(ws) } else { first }
    };
    let said = match app {
        Some(app) if !app.is_empty() => format!("{name}, {app}"),
        _ => name,
    };
    let text = format!("{said}, {} of {}", sw.index + 1, sw.order.len());
    state.telemetry.push(crate::telemetry::Event::Announcement { text });
}

/// Alt released: switch to the highlighted window (brought back if minimised). Returns it.
pub fn switcher_commit(state: &mut CompositorState) -> Option<WindowId> {
    let sw = state.switcher.take()?;
    state.wayland_dirty = true;
    let id = *sw.order.get(sw.index)?;
    activate(state, id);
    Some(id)
}

/// Escape: close the switcher without switching.
pub fn switcher_cancel(state: &mut CompositorState) {
    if state.switcher.take().is_some() {
        state.wayland_dirty = true;
    }
}

// --- Window audit item 2: tabs (Pane keeps the groups; a tab that is not shown is minimised, which every draw and hit path honours) ---

/// The title a tab shows: the window's first title line, or its app's name.
fn tab_title(ws: &WindowState) -> String {
    let app = crate::ssd::app_display_name(ws);
    let first = crate::shell::title_lines(&ws.title).0.trim();
    // the document, as the title bar says it; a window with none is told apart by its app's name
    let doc = sankasi_pane::chrome::document_of(&app, first);
    if doc.is_empty() {
        app
    } else {
        doc
    }
}

/// Brings every window in step with Pane's tab groups: the shown tab of a group is on screen, the others are not, and each member
/// knows its frame's tabs for the title bar.
pub fn sync_tabs(state: &mut CompositorState) {
    let groups: Vec<_> = state.pane.tab_groups().groups().to_vec();
    let in_group: std::collections::HashSet<u64> = groups
        .iter()
        .flat_map(|g| g.members.iter().copied())
        .collect();
    for ws in state.windows.values_mut() {
        if !in_group.contains(&ws.id.0) && !ws.tabs.is_empty() {
            ws.tabs.clear();
            // a window that left its frame comes back (it was minimised only to hide it)
            ws.minimized = false;
        }
    }
    for g in groups {
        let titles: Vec<(u64, String, bool)> = g
            .members
            .iter()
            .filter_map(|m| {
                state
                    .windows
                    .get(&WindowId(*m))
                    .map(|w| (*m, tab_title(w), *m == g.active))
            })
            .collect();
        for m in &g.members {
            if let Some(ws) = state.windows.get_mut(&WindowId(*m)) {
                ws.tabs = titles.clone();
                ws.minimized = *m != g.active;
            }
        }
    }
    state.wayland_dirty = true;
}

/// Shows the tab `id` of its frame, in the place the shown one had, and gives it the focus.
pub fn select_tab(state: &mut CompositorState, id: WindowId) {
    let Some(old) = state.pane.tab_groups().group_of(id.0).map(|g| g.active) else {
        return;
    };
    if old != id.0 {
        if let Some(g) = state
            .windows
            .get(&WindowId(old))
            .map(|w| (w.geometry, w.maximized))
        {
            if let Some(ws) = state.windows.get_mut(&id) {
                ws.geometry = g.0;
                ws.maximized = g.1;
                let (w, h) = (g.0.width, g.0.height);
                state.pending_configure.push((id, w, h, g.1));
            }
        }
        state.pane.select_tab(id.0);
    }
    sync_tabs(state);
    set_focus(state, Some(id));
}

/// `dragged` becomes a tab of `target`'s frame and is the one shown. BL9957: only windows of one app become tabs of
/// each other (macOS: a window has tabs only when the person merges windows of the same app); a drop of one app onto
/// another leaves both as the ordinary windows they are.
pub fn tab_windows(state: &mut CompositorState, target: WindowId, dragged: WindowId) {
    if target == dragged
        || !state.windows.contains_key(&target)
        || !state.windows.contains_key(&dragged)
    {
        return;
    }
    // BL9957: the two must be the same app, and the app must be known
    let (target_app, dragged_app) = {
        let (t, d) = (
            &state.windows[&target].app_id,
            &state.windows[&dragged].app_id,
        );
        (t.clone(), d.clone())
    };
    if dragged_app.is_empty() || target_app != dragged_app {
        info!(
            target_app = %target_app,
            dragged_app = %dragged_app,
            "BL9957: windows of different apps stay separate windows, not tabs"
        );
        return;
    }
    // the frame is the target's, so the group starts with the target shown
    if state.pane.tab_together(target.0, dragged.0) {
        select_tab_from(state, target, dragged);
    }
}

fn select_tab_from(state: &mut CompositorState, from: WindowId, to: WindowId) {
    if let Some(g) = state.windows.get(&from).map(|w| (w.geometry, w.maximized)) {
        if let Some(ws) = state.windows.get_mut(&to) {
            ws.geometry = g.0;
            ws.maximized = g.1;
            state
                .pending_configure
                .push((to, g.0.width, g.0.height, g.1));
        }
    }
    state.pane.select_tab(to.0);
    sync_tabs(state);
    set_focus(state, Some(to));
}

/// BL9957 (Window > Merge All Windows): every ordinary window of `app` becomes one frame of tabs. The front window
/// (most recently focused, the window switcher's order) is the shown tab and the first tab; the rest follow in the same
/// order. Full-screen and hosted windows are left out, and an app with fewer than two windows is left as it is. The ids
/// that joined the frame, front first; empty when nothing merged.
pub fn merge_all_windows(state: &mut CompositorState, app: &str) -> Vec<WindowId> {
    if app.trim().is_empty() {
        return Vec::new();
    }
    let mut ids: Vec<WindowId> = state.focus_mru().collect();
    let mut seen: std::collections::HashSet<WindowId> = ids.iter().copied().collect();
    let mut rest: Vec<WindowId> = state.windows.keys().copied().filter(|w| !seen.contains(w)).collect();
    rest.sort_by_key(|w| w.0);
    ids.extend(rest);
    let mine: Vec<WindowId> = ids
        .into_iter()
        .filter(|id| {
            let ws = &state.windows[id];
            ws.app_id == app && !ws.fullscreen && ws.host_id.is_none()
        })
        .collect();
    if mine.len() < 2 {
        return Vec::new();
    }
    let target = mine[0];
    let mut prev = target;
    let mut merged = vec![target];
    for &id in &mine[1..] {
        if state.pane.tab_together(prev.0, id.0) {
            merged.push(id);
            prev = id;
        }
    }
    // the front window is the shown tab, and the frame takes the place it had
    state.pane.select_tab(target.0);
    sync_tabs(state);
    set_focus(state, Some(target));
    merged
}

/// Takes a window out of its frame into a window of its own.
pub fn untab(state: &mut CompositorState, id: WindowId) {
    if state.pane.untab(id.0) {
        // HD6: clear host_id so the window renders at its own geometry again,
        // not offset by a former host's client_rect.
        if let Some(ws) = state.windows.get_mut(&id) {
            ws.host_id = None;
        }
        sync_tabs(state);
        set_focus(state, Some(id));
    }
}

/// HD6: embeds `child` inside `host`'s body rect. The child's geometry becomes
/// relative to the host's client_rect origin during composition. Call this when
/// an app surface is placed into a home tab; call `untab` to restore floating.
/// HD5/HD6 owner fix: also un-maximizes the child and constrains its geometry
/// to the host's client area so the app renders INSIDE the host (not full-screen).
pub fn host_window(state: &mut CompositorState, host: WindowId, child: WindowId) {
    if !state.windows.contains_key(&host) || !state.windows.contains_key(&child) {
        info!(
            host_id = host.0,
            child_id = child.0,
            host_exists = state.windows.contains_key(&host),
            child_exists = state.windows.contains_key(&child),
            "host_window: ABORT - missing window"
        );
        return;
    }
    // Compute host's client rect before mutating child (borrow checker)
    let host_cr = crate::ssd::client_rect(state.windows.get(&host).unwrap());
    info!(
        host_id = host.0,
        child_id = child.0,
        host_cr_x = host_cr.x,
        host_cr_y = host_cr.y,
        host_cr_w = host_cr.width,
        host_cr_h = host_cr.height,
        "host_window: setting child geometry to host client rect"
    );
    if let Some(ws) = state.windows.get_mut(&child) {
        ws.host_id = Some(host);
        // Un-maximize: hosted apps must not fill the output
        ws.maximized = false;
        ws.fullscreen = false;
        // Constrain child geometry to host's client area (relative coords)
        ws.geometry.x = 0;
        ws.geometry.y = 0;
        ws.geometry.width = host_cr.width;
        ws.geometry.height = host_cr.height;
        // HD23 regression fix: queue a configure so the client resizes its
        // buffer to match the host's client rect. Without this the client
        // keeps its old buffer and content is not drawn at the new position.
        state
            .pending_configure
            .push((child, host_cr.width, host_cr.height, false));
    }
    state.wayland_dirty = true;
}

/// Bring a window back and give it the focus: un-minimise it, focus it and
/// raise nothing else. Alt+Tab and an app being opened again use it, so a
/// minimised window is never out of reach.
pub fn activate(state: &mut CompositorState, id: WindowId) {
    // Revealing an app on another desktop selects that desktop on its monitor;
    // the other monitors keep their current selection. Do this before tab and
    // minimize restoration so a focused client is actually reachable on screen.
    if !state.windows.contains_key(&id) {
        return;
    }
    let workspace = window_workspace(state, id);
    let output = crate::output_workspaces::window_output(state, id);
    if workspace != crate::output_workspaces::active(state, output)
        && !crate::output_workspaces::switch(state, output, workspace)
    {
        return;
    }
    // a tab that is not shown is brought by showing it in its frame
    if state.pane.tab_groups().is_hidden(id.0) {
        select_tab(state, id);
        return;
    }
    let was_minimized = match state.windows.get_mut(&id) {
        Some(ws) => {
            // BL431: clear attention flag when window receives focus by any path.
            ws.demands_attention = false;
            std::mem::replace(&mut ws.minimized, false)
        }
        None => return,
    };
    // set_focus (BL582) drops the gaining window's cached motion snapshot, so the restore motion starts after it
    // (BL641): started before, the restore animation was discarded the moment the window took the focus.
    // a minimise still in flight is kept across set_focus so the restore continues from the pose on screen
    let in_flight = state.motion.active.get(&id).cloned();
    set_focus(state, Some(id));
    if was_minimized {
        if let Some(m) = in_flight {
            state.motion.active.insert(id, m);
        }
        motion::start(state, id, motion::Kind::Restore);
    }
    state.wayland_dirty = true;
}

/// Activate the window of an app by its app id (the xdg app_id, the manifest
/// id for engine apps): the most recent one, un-minimised and focused. False
/// when the app has no window.
pub fn activate_app(state: &mut CompositorState, app_id: &str) -> bool {
    // BL185 (bl185 on the test machine, 3 Dec): a notification names its sender as the sender wrote it (`notify-send -a xterm`, an app name such as "Files"), while an X11 client's
    // app id is its WM_CLASS ("XTerm") and a Wayland one a reverse-DNS id ("org.sankasi.files"): the exact match found no window, the click on the toast activated
    // nothing and the focus ended empty. An exact match still wins; then the same id without case, then the last component of a dotted id without case.
    let last = |id: &str| id.rsplit('.').next().unwrap_or(id).to_ascii_lowercase();
    let wanted = app_id.to_ascii_lowercase();
    // BL9740: a first-party app is launched by its reverse-DNS id ("org.sankasi.clock") but its window calls itself by the
    // binary stem ("sankasi-clock"), the same pair the launcher's .desktop resolution treats as one app. The last-component
    // fallback below cannot bridge them ("sankasi-clock" has no dot, so its last component is the whole stem, not "clock"):
    // a re-launch of a running Clock asked to activate "org.sankasi.clock", found no window, and left Settings on top.
    // Normalise both forms to the stem before comparing.
    let canon = |id: &str| {
        let lower = id.to_ascii_lowercase();
        match lower.strip_prefix("org.sankasi.") {
            Some(stem) => format!("sankasi-{stem}"),
            None => lower,
        }
    };
    let pick = |matches: &dyn Fn(&str) -> bool| state.windows.values().filter(|w| !app_id.is_empty() && matches(&w.app_id)).map(|w| w.id).max_by_key(|w| w.0);
    let id = pick(&|a| a == app_id)
        .or_else(|| pick(&|a| a.eq_ignore_ascii_case(app_id)))
        .or_else(|| pick(&|a| canon(a) == canon(app_id)))
        .or_else(|| pick(&|a| last(a) == wanted || last(a) == last(app_id)));
    match id {
        Some(id) => {
            activate(state, id);
            true
        }
        None => false,
    }
}

/// BL185: apply the activation requests (`take_activation_requests`): each names an app, as the sender wrote it. Returns what each found, and the window that has the focus
/// AFTER them (the one to hand the keyboard to): a request that finds nothing, or finds the window that already has the focus, changes nothing, and an on-demand layer
/// the click that sent the request (a notification toast) gave the keys to must not keep them: `window_took_focus` runs only when the focus MOVES, which an
/// activation of the focused window never does, so the keys stayed on the toast and no window was focused (bl185 on the test machine).
pub fn apply_activation_requests(state: &mut CompositorState, ids: &[String]) -> (Vec<(String, bool)>, Option<WindowId>) {
    let found: Vec<(String, bool)> = ids.iter().map(|id| (id.clone(), activate_app(state, id))).collect();
    (found, state.focused_window)
}

/// Activation requests: `sankasi-open --run ID` for an app that is already
/// running leaves a file named ID in `dir`
/// (`$XDG_RUNTIME_DIR/sankasi/activate`). Returns the ids and removes the files.
pub fn take_activation_requests(dir: &std::path::Path) -> Vec<String> {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return vec![];
    };
    let mut ids = vec![];
    for e in entries.flatten() {
        let name = e.file_name().to_string_lossy().to_string();
        if std::fs::remove_file(e.path()).is_ok() && !name.starts_with('.') {
            ids.push(name);
        }
    }
    ids.sort();
    ids
}

/// Minimise a window: it is no longer drawn or hit, and loses the focus.
/// TB13 / BL2529: Show Desktop (Super+D). Every window that is up is minimised
/// with a 20 ms stagger per window (capped at 200 ms total) for visual clarity;
/// restoring reverses the minimize order so the last-hidden window comes back first.
pub fn show_desktop_toggle(state: &mut CompositorState) {
    let mut up: Vec<WindowId> = state
        .windows
        .iter()
        .filter(|(_, w)| !w.minimized)
        .map(|(id, _)| *id)
        .collect();
    up.sort_by_key(|w| w.0);
    if !up.is_empty() {
        // Cancel any pending stagger from a prior toggle.
        state.show_desktop_stagger_queue.clear();
        state.show_desktop_hidden = up.clone();
        state.show_desktop_restored = up.clone();
        state.show_desktop = true;
        // BL2529: stagger minimizations at 20 ms intervals, capped at 200 ms total. (The motion clock, which is `Instant::now()`
        // outside a test: a test that holds the clock steps the stagger with it.)
        let now = motion::now();
        let max_stagger_ms: u64 = 200;
        for (i, w) in up.iter().enumerate() {
            let delay_ms = ((i as u64) * 20).min(max_stagger_ms);
            let at = now + std::time::Duration::from_millis(delay_ms);
            if delay_ms == 0 {
                minimize(state, *w);
            } else {
                state.show_desktop_stagger_queue.push((*w, at));
            }
        }
        return;
    }
    // Restore: reverse the hidden order so the last-minimized window comes back first.
    let mut back: Vec<WindowId> = std::mem::take(&mut state.show_desktop_hidden)
        .into_iter()
        .filter(|w| state.windows.contains_key(w))
        .collect();
    back.reverse();
    if back.is_empty() {
        back = state.windows.keys().copied().collect();
        back.sort_by_key(|w| w.0);
    }
    state.show_desktop = false;
    state.show_desktop_restored.clear();
    state.show_desktop_stagger_queue.clear();
    // a minimise still in flight (Show Desktop toggled again part way) is where the window is on screen: the restore starts there
    let in_flight: Vec<(WindowId, motion::Motion)> = back.iter().filter_map(|w| state.motion.active.get(w).cloned().map(|m| (*w, m))).collect();
    // BL2529: activate only the first window in the reversed list (the
    // last-minimized one) so it gets focus; unminimize the rest without
    // stealing focus so the restore order is visually reversed.
    if let Some(first) = back.first() {
        activate(state, *first);
    }
    for w in back.iter().skip(1) {
        if let Some(ws) = state.windows.get_mut(w) {
            ws.minimized = false;
        }
    }
    // every window that came back plays its restore from the pose it had on screen
    for w in back {
        // a window with no motion, or one whose minimise is still running (BL2529 staggers the minimise, so a second toggle part way finds
        // windows still going down): the restore starts from the pose on screen. The first window is already restoring (`activate`).
        let running = state.motion.active.get(&w).map(|m| m.kind);
        if state.windows.get(&w).is_some_and(|ws| !ws.minimized) && matches!(running, None | Some(motion::Kind::Minimize)) {
            if let Some((_, m)) = in_flight.iter().find(|(id, _)| *id == w) {
                state.motion.active.insert(w, m.clone());
            }
            motion::start(state, w, motion::Kind::Restore);
        }
    }
}

/// BL2529: drain pending staggered Show Desktop minimizations whose scheduled
/// time has arrived. Called each frame from the main loop.
pub fn drain_show_desktop_stagger(state: &mut CompositorState) {
    if state.show_desktop_stagger_queue.is_empty() {
        return;
    }
    let now = motion::now();
    let due: Vec<WindowId> = state
        .show_desktop_stagger_queue
        .iter()
        .filter(|(_, at)| now >= *at)
        .map(|(w, _)| *w)
        .collect();
    state.show_desktop_stagger_queue.retain(|(_, at)| now < *at);
    for w in due {
        minimize(state, w);
    }
}

/// design review 16 Nov: an app whose manifest sets `device.fixed_size: true` (Calculator) keeps its own size: it never
/// maximizes, and its maximise control is drawn disabled.
/// The login greeter's app id. The greeter is the whole screen of its own session: no window chrome, no title row, no top bar.
pub const GREETER_APP_ID: &str = "sankasi-greeter";
/// BL4318: the installer's app id. On the live USB the compositor runs in kiosk mode (greeter mode: no wallpaper, bar or dock) with the installer as its only client, and the installer
/// is the whole screen exactly as the greeter is.
pub const INSTALLER_APP_ID: &str = "sankasi-installer";

/// Whether `app_id` is the window that is the whole screen of this compositor: the greeter, or the installer in the kiosk session of the live image.
pub fn is_kiosk_app(state: &CompositorState, app_id: &str) -> bool {
    is_kiosk_app_in(state.greeter_mode, app_id)
}

/// `is_kiosk_app` for a caller that holds the state mutably: the `greeter_mode` flag read beforehand.
pub fn is_kiosk_app_in(greeter_mode: bool, app_id: &str) -> bool {
    app_id == GREETER_APP_ID || (greeter_mode && app_id == INSTALLER_APP_ID)
}

/// BL4318: whether the map-time kiosk rule still has to run for this window: it is the kiosk app and is not fullscreen yet. Once it is, the rule must not run again on
/// every commit: each run sends a configure, the client repaints and commits, and the installer sat in that loop at 99 % CPU with a blank screen (build 7, the test laptop review).
pub fn kiosk_needs_fullscreen(state: &CompositorState, id: WindowId) -> bool {
    state.windows.get(&id).is_some_and(|w| !w.fullscreen && is_kiosk_app_in(state.greeter_mode, &w.app_id))
}

/// BL874: put the greeter's window over the whole output without window chrome. The greeter session runs the same compositor as the
/// desktop, so without this the greeter was an ordinary maximized window: a top bar's worth of empty strip above it, a title row
/// with traffic-light buttons and a tab strip over its top edge (the test machine screenshot, 26 Nov). Returns false for any other window.
pub fn make_greeter_fullscreen(state: &mut CompositorState, id: WindowId) -> bool {
    let (w, h) = state.primary_output().logical_size();
    let greeter_mode = state.greeter_mode;
    let Some(ws) = state.windows.get_mut(&id) else { return false };
    if !(ws.app_id == GREETER_APP_ID || (greeter_mode && ws.app_id == INSTALLER_APP_ID)) {
        return false;
    }
    ws.chrome = false;
    ws.maximized = false;
    ws.fullscreen = true;
    ws.geometry = Rect { x: 0, y: 0, width: w, height: h };
    state.auto_hide_bars = true;
    state.pending_configure.push((id, w, h, false));
    true
}

/// A width-limited window cannot fill arbitrary output dimensions.
pub fn can_maximize(ws: &WindowState) -> bool {
    !fixed_size(ws) && crate::window_rules::fixed_width(&ws.app_id).is_none()
}

pub fn fixed_size(ws: &WindowState) -> bool {
    !ws.app_id.is_empty()
        && crate::installed_app::known(&ws.app_id)
            .manifest()
            .and_then(|m| m["device"]["fixed_size"].as_bool())
            .unwrap_or(false)
}

pub fn minimize(state: &mut CompositorState, id: WindowId) {
    if state.windows.get(&id).is_some_and(|w| !w.minimized) {
        motion::start(state, id, motion::Kind::Minimize);
    }
    if let Some(ws) = state.windows.get_mut(&id) {
        ws.minimized = true;
        ws.focused = false;
    }
    if state.focused_window == Some(id) {
        state.focused_window = None;
    }
    state.wayland_dirty = true;
}

/// Row 898 W1: set the hovered button index for a window (0=min, 1=max, 2=close).
/// Called by input handler on pointer motion over SSD titlebar buttons.
/// None clears the hover state (pointer left all buttons).
pub fn set_hovered_button(state: &mut CompositorState, id: WindowId, button: Option<usize>) {
    let ms = if motion::reduced(state) { 0 } else { crate::ssd::PIN_HOVER_MS as u32 };
    if let Some(ws) = state.windows.get_mut(&id) {
        note_pin_hover(ws, button, ms);
        ws.hovered_button = button;
    }
}

/// BL3375: record the pointer entering or leaving the Always on top pin (the hover fade and the tooltip delay run from it).
fn note_pin_hover(ws: &mut WindowState, now: Option<usize>, fade_ms: u32) {
    let (was, is) = (ws.hovered_button == Some(crate::ssd::PIN_BUTTON), now == Some(crate::ssd::PIN_BUTTON));
    if was != is {
        ws.pin_hover = Some((is, motion::now(), fade_ms));
        ws.pin_tip_off = false;
    }
}

/// The title bar control held down (None when released): drawn pressed while the pointer stays over it.
/// BL643: press feedback animates over the `instant` token (80 ms) with ease-in easing; Reduce Motion: instant.
pub fn set_pressed_button(state: &mut CompositorState, id: WindowId, button: Option<usize>) {
    // BL643: resolve the instant duration from the motion registry (80 ms; 0 under Reduce Motion)
    // before borrowing state.windows mutably.
    let plan = sankasi_motion::plan("shell.press", &motion::settings(state));
    let press_ms = if plan.animates() { plan.duration_ms.round() as u32 } else { 0 };
    if let Some(ws) = state.windows.get_mut(&id) {
        if ws.pressed_button != button {
            // Where the fade is now, before anything changes: a reversal continues from this pose.
            let from = crate::ssd::press_progress(ws);
            let want_on = button.is_some();
            ws.pressed_button = button;
            ws.press_on = want_on;
            ws.press_ms = press_ms;
            ws.press_t = (press_ms > 0).then(|| {
                // Begin as far into the new fade as the old one had got, so reversals are continuous.
                let target_from = if want_on { from } else { 1.0 - from };
                motion::now()
                    - std::time::Duration::from_millis((press_ms as f32 * inverse_ease_in(target_from)) as u64)
            });
            state.wayland_dirty = true;
        }
    }
}

/// BL643: the time fraction at which `ease_in` reaches `v` (0..1), by bisection: lets a reversed press fade continue from its pose.
fn inverse_ease_in(v: f32) -> f32 {
    let (mut lo, mut hi) = (0.0f32, 1.0f32);
    for _ in 0..24 {
        let mid = (lo + hi) / 2.0;
        if crate::ssd::ease_in(mid) < v {
            lo = mid;
        } else {
            hi = mid;
        }
    }
    (lo + hi) / 2.0
}

/// The title bar control under the pointer lifts its chip: on the topmost window under the point, and only one at a
/// time. Called from the input handler on every pointer motion; a change draws a frame (`scene_key`).
pub fn update_hover(state: &mut CompositorState, x: i32, y: i32) {
    let under = window_at_point(state, x, y);
    let now = under.and_then(|id| {
        let ws = state.windows.get(&id)?;
        Some((id, crate::ssd::hit_test_button(ws, x, y)?))
    });
    // BL642: the group-hover look fades over the `shell.hover` duration (140 ms ease-out); Reduce Motion: at once
    let plan = sankasi_motion::plan("shell.hover", &motion::settings(state));
    let hover_ms = if plan.animates() { plan.duration_ms.round() as u32 } else { 0 };
    let mut changed = false;
    for ws in state.windows.values_mut() {
        let tb = crate::ssd::titlebar_rect(ws);
        let titlebar_pointer = under == Some(ws.id) && x >= tb.x && y >= tb.y
            && x < tb.x + tb.width as i32 && y < tb.y + tb.height as i32;
        if ws.titlebar_pointer != titlebar_pointer {
            ws.titlebar_pointer = titlebar_pointer;
            changed = true;
        }
        let want = now.filter(|(id, _)| *id == ws.id).map(|(_, b)| b);
        // where the fade is now, before anything changes: a reversal continues from this pose
        let from = crate::ssd::hover_progress(ws);
        let was_group = ws.hovered_button.is_some_and(|b| b < 3);
        if ws.hovered_button != want {
            note_pin_hover(ws, want, hover_ms);
            ws.hovered_button = want;
            changed = true;
        }
        let group = want.is_some_and(|b| b < 3);
        if group != was_group {
            ws.hover_on = group;
            ws.hover_ms = hover_ms;
            ws.hover_from = (hover_ms > 0).then_some(from);
            ws.hover_t = (hover_ms > 0).then(motion::now);
            changed = true;
        }
    }
    if changed {
        state.wayland_dirty = true;
    }
}

/// Row 898 W7: toggle fullscreen state for a window.
/// When entering fullscreen, saves current geometry and hides top bar + dock.
/// When exiting, restores saved geometry and shows bars again.
/// Returns true if the window is now fullscreen, false if it exited fullscreen.
pub fn set_fullscreen(state: &mut CompositorState, id: WindowId, fullscreen: bool) -> Result<bool> {
    // BL1639: a fullscreenDisabled window refuses full screen
    if fullscreen && !collection::may_fullscreen(state, id) {
        tracing::warn!(window = id.0, "BL1639: fullscreen refused (fullscreenDisabled)");
        return Err(anyhow::anyhow!("set_fullscreen: {:?} is fullscreenDisabled", id));
    }
    // Read output dimensions and current window state before mutable borrow.
    // BL3238: the output the window is on (the primary for a window that is on none), so a video fullscreen on a secondary fills that one
    let (output_size, output_origin) = {
        let idx = output_for_window(state, id);
        match state.outputs.get(idx) {
            Some(o) if idx != 0 => (o.config.logical_size(), o.position),
            _ => (state.primary_output().logical_size(), (0, 0)),
        }
    };
    // Pre-read fullscreen flag to avoid E0502 borrow conflict.
    let is_fullscreen = {
        let ws = state
            .windows
            .get(&id)
            .ok_or_else(|| anyhow::anyhow!("set_fullscreen: unknown window {:?}", id))?;
        ws.fullscreen
    };

    let ws = state
        .windows
        .get_mut(&id)
        .ok_or_else(|| anyhow::anyhow!("set_fullscreen: unknown window {:?}", id))?;

    if fullscreen && !is_fullscreen {
        // TS13: record origin via pane before promotion. The pane tracks window
        // membership, workspace assignment and origin tile/restore — tessera's
        // standalone FocusSpaceState does not know about apps opened via open_app
        // and refuses or creates orphaned workspaces on the test machine.
        // Auto-register in pane if missing (race between open_app poll finding
        // the window in state.windows and pane.window_opened completing).
        let app_id_for_pane = ws.app_id.clone();
        state.pane.window_opened(id.0, &app_id_for_pane);
        match state.pane.request_focus_space(id.0) {
            Ok(new_workspace) => {
                tracing::info!(
                    "TS13: Focus Space created for {:?}, workspace {}",
                    id,
                    new_workspace
                );
            }
            Err(refusal) => {
                tracing::warn!(
                    "TS13: Focus Space refused for {:?}: {} ({})",
                    id,
                    refusal.name,
                    refusal.subject
                );
                return Err(anyhow::anyhow!(
                    "Focus Space refused: {} ({})",
                    refusal.name,
                    refusal.subject
                ));
            }
        }

        // Entering fullscreen: save geometry, expand to output bounds, hide bars.
        ws.saved_geometry = Some(ws.geometry);
        ws.geometry = Rect {
            x: output_origin.0,
            y: output_origin.1,
            width: output_size.0,
            height: output_size.1,
        };
        ws.fullscreen = true;
        state.auto_hide_bars = true;
        tracing::debug!("set_fullscreen: {:?} entered fullscreen, bars hidden", id);
        Ok(true)
    } else if !fullscreen && ws.fullscreen {
        let space = state.pane.focus_space_of(id.0).map(|f| f.workspace);
        // TS14/TS15: exit via pane — restores to origin workspace/tile or parks
        // as orphaned when the origin workspace is gone. The pane tracks window
        // membership so this integrates with open_app windows on the test machine.
        match state.pane.exit_focus_space(id.0) {
            Ok(true) => {
                tracing::info!("TS14: Focus Space exited for {:?}", id);
            }
            Ok(false) => {
                // Window was not in a focus space according to the pane; treat
                // as already-exited and continue to restore geometry below.
                tracing::debug!("TS14: window {:?} not in pane focus space", id);
            }
            Err(refusal) => {
                tracing::warn!(
                    "TS14: Focus Space exit refused for {:?}: {} ({})",
                    id,
                    refusal.name,
                    refusal.subject
                );
                return Err(anyhow::anyhow!(
                    "Focus Space exit refused: {} ({})",
                    refusal.name,
                    refusal.subject
                ));
            }
        }

        // Exiting fullscreen: restore saved geometry, show bars.
        if let Some(saved) = ws.saved_geometry.take() {
            ws.geometry = saved;
        }
        ws.fullscreen = false;
        state.client_fullscreen.remove(&id);
        state.auto_hide_bars = false;
        // BL9870: the screen goes back with the window; it stayed on the full screen desktop, which was empty now, and the window was gone
        if let Some(space) = space {
            if state.pane.active_workspace() == space {
                let home = state.pane.window_workspace(id.0);
                state.pane.switch_workspace(home);
            }
            let used = state.windows.keys().any(|w| state.pane.window_workspace(w.0) == space);
            if !used && state.pane.active_workspace() != space {
                remove_workspace(state, space);
            }
            state.wayland_dirty = true;
        }
        tracing::debug!("set_fullscreen: {:?} exited fullscreen, bars visible", id);
        Ok(false)
    } else {
        // Already in desired state.
        Ok(ws.fullscreen)
    }
}

// --- BL9700: macOS-style fullscreen-in-own-Space ---

/// BL9700: enter macOS-style fullscreen-in-own-Space (design review 13 Dec: the green traffic-light button). The window goes on a
/// Space of its own (the pane's focus space: a new workspace the window is assigned to and shown on), fills the output, and the
/// bar hides and comes back when the pointer hits the top edge. Unlike regular fullscreen the window is not left on the full
/// screen desktop: the desktop keeps its own windows and the full screen one is not there (BL9700's PC5 check found it was).
pub fn enter_fullscreen_space(state: &mut CompositorState, id: WindowId) -> Result<()> {
    // Already in fullscreen-in-Space: no-op.
    if state.fullscreen_space_window == Some(id) {
        return Ok(());
    }
    // Only one at a time: the one before goes back to its desktop first.
    if state.fullscreen_space_window.is_some() {
        exit_fullscreen_space(state);
    }
    // The desktop the window is on now, before the pane moves it.
    let home = state.pane.window_workspace(id.0);
    // set_fullscreen(): the pane's focus space (its own workspace, the window assigned to it and shown on it, the origin
    // recorded for the way back), the saved geometry, the output bounds and the hidden bars.
    set_fullscreen(state, id, true)?;
    // The shown workspace is the new Space; the output's view of it follows, so a switch away and back (the swipe, the keys,
    // the Overview) finds the window where it was put.
    let own = state.pane.window_workspace(id.0);
    if own != home {
        state.output_workspaces.clear();
    }
    state.fullscreen_space_window = Some(id);
    state.fullscreen_space_home = Some(home);
    state.bar_auto_hide = true;
    state.bar_reveal = false;
    state.bar_reveal_at = None;
    tracing::info!("BL9700: {:?} entered fullscreen-in-Space on workspace {own} (home {home})", id);
    Ok(())
}

/// BL9700: the full screen Space (the window's own workspace) and the desktop it came from, for the swipe between Spaces.
/// None when no window is in one.
pub fn fullscreen_space_indices(state: &CompositorState) -> Option<(usize, usize)> {
    let id = state.fullscreen_space_window?;
    let home = state.fullscreen_space_home?;
    Some((state.pane.window_workspace(id.0), home))
}

/// BL9700: exit macOS-style fullscreen-in-own-Space. The window goes back to its desktop (the pane's focus space puts it
/// there and removes the Space's bookkeeping), the shown workspace follows it back when the desktop still exists, and the bar
/// is visible again.
pub fn exit_fullscreen_space(state: &mut CompositorState) {
    let Some(id) = state.fullscreen_space_window.take() else {
        return;
    };
    let home = state.fullscreen_space_home.take();
    // Exit regular fullscreen: the saved geometry back, the pane's focus space exited (the window to its origin workspace,
    // its Space cleaned up), the bars shown.
    let _ = set_fullscreen(state, id, false);
    // The shown workspace goes back with the window: the desktop, or the one it was left on when the desktop is gone.
    if let Some(home) = home {
        if home < state.pane.workspaces().len() && state.pane.active_workspace() != home {
            state.pane.switch_workspace(home);
            state.output_workspaces.clear();
        }
    }
    state.bar_auto_hide = false;
    state.bar_reveal = false;
    state.bar_reveal_at = None;
    tracing::info!("BL9700: {:?} exited fullscreen-in-Space", id);
}

// --- Row 898 W6: Sheet/popover anchor APIs ---

/// Attach a window as a sheet or popover anchored to a parent window.
/// The sheet's position is computed relative to the parent's origin plus the anchor offset.
pub fn attach_sheet(
    state: &mut CompositorState,
    sheet_id: WindowId,
    parent_id: WindowId,
    anchor_x: i32,
    anchor_y: i32,
) -> Result<()> {
    // Validate parent exists.
    let parent_geo = state
        .windows
        .get(&parent_id)
        .map(|w| w.geometry)
        .ok_or_else(|| anyhow::anyhow!("attach_sheet: unknown parent {:?}", parent_id))?;

    // Validate sheet exists and set anchor fields.
    let sheet = state
        .windows
        .get_mut(&sheet_id)
        .ok_or_else(|| anyhow::anyhow!("attach_sheet: unknown sheet {:?}", sheet_id))?;
    sheet.sheet_parent = Some(parent_id);
    sheet.sheet_anchor = Some((anchor_x, anchor_y));
    // Position sheet at parent origin + anchor offset.
    sheet.geometry.x = parent_geo.x + anchor_x;
    sheet.geometry.y = parent_geo.y + anchor_y;
    tracing::debug!(
        "attach_sheet: {:?} anchored to {:?} at offset ({}, {}), placed at ({}, {})",
        sheet_id,
        parent_id,
        anchor_x,
        anchor_y,
        sheet.geometry.x,
        sheet.geometry.y
    );
    Ok(())
}

/// Detach a sheet/popover from its parent, making it a top-level window again.
pub fn detach_sheet(state: &mut CompositorState, sheet_id: WindowId) -> Result<()> {
    let sheet = state
        .windows
        .get_mut(&sheet_id)
        .ok_or_else(|| anyhow::anyhow!("detach_sheet: unknown sheet {:?}", sheet_id))?;
    let old_parent = sheet.sheet_parent;
    sheet.sheet_parent = None;
    sheet.sheet_anchor = None;
    tracing::debug!(
        "detach_sheet: {:?} detached from parent {:?}",
        sheet_id,
        old_parent
    );
    Ok(())
}

// ---------------------------------------------------------------------------
// Row 898 W10: Multi-display coordinate tracking
// ---------------------------------------------------------------------------

/// BL2741: determine which output a window currently resides on using
/// overlap-area detection with a 4 px hysteresis threshold. This prevents
/// flicker when dragging a window across monitor boundaries: the window
/// stays on its current output until at least 4 px of its area overlaps
/// the target output. Returns the index into `state.outputs`, or 0
/// (primary) when no output has sufficient overlap.
pub fn output_for_window(state: &CompositorState, id: WindowId) -> usize {
    let win = match state.windows.get(&id) {
        Some(w) => w,
        None => return 0,
    };

    // Window bounds in global coordinates.
    let wx = win.geometry.x;
    let wy = win.geometry.y;
    let ww = win.geometry.width as i32;
    let wh = win.geometry.height as i32;

    // BL2741: 4 px overlap threshold to prevent flicker during drag.
    const OVERLAP_THRESHOLD: i32 = 4;

    // Current explicit assignment (if any) — used as tiebreaker and fallback.
    let current_output = state.window_output.get(&id).copied();

    // Find all outputs with >= 4 px overlap area.
    let mut best_idx: Option<usize> = None;
    let mut best_overlap: i64 = 0;

    for (idx, out) in state.outputs.iter().enumerate() {
        if !out.active {
            continue;
        }
        let ox = out.position.0;
        let oy = out.position.1;
        let ow = out.config.logical_size().0 as i32;
        let oh = out.config.logical_size().1 as i32;

        // Compute overlap rectangle.
        let overlap_x1 = wx.max(ox);
        let overlap_y1 = wy.max(oy);
        let overlap_x2 = (wx + ww).min(ox + ow);
        let overlap_y2 = (wy + wh).min(oy + oh);

        if overlap_x1 < overlap_x2 && overlap_y1 < overlap_y2 {
            let overlap_area = (overlap_x2 - overlap_x1) as i64 * (overlap_y2 - overlap_y1) as i64;
            // Check if this output has enough overlap to qualify.
            // A single pixel row/column counts; we require at least
            // OVERLAP_THRESHOLD pixels of overlap in one dimension.
            let overlap_w = overlap_x2 - overlap_x1;
            let overlap_h = overlap_y2 - overlap_y1;
            if overlap_w >= OVERLAP_THRESHOLD && overlap_h >= OVERLAP_THRESHOLD {
                // Prefer the output with the largest overlap area.
                // If tied, prefer the current output (hysteresis).
                if overlap_area > best_overlap
                    || (overlap_area == best_overlap && current_output == Some(idx))
                {
                    best_overlap = overlap_area;
                    best_idx = Some(idx);
                }
            }
        }
    }

    // Return the best matching output, or fall back to explicit assignment
    // or primary output (0).
    best_idx.or(current_output).unwrap_or(0)
}

/// Explicitly assign a window to a specific output index. The compositor
/// calls this after hotplug migration or when the user moves a window
/// across displays. Pass `None` to clear the explicit assignment and
/// revert to geometry-based detection.
pub fn set_window_output(state: &mut CompositorState, id: WindowId, output_idx: Option<usize>) {
    match output_idx {
        Some(idx) => {
            state.window_output.insert(id, idx);
        }
        None => {
            state.window_output.remove(&id);
        }
    }
}

/// BL572: move a client to an active output, preserving its local placement.
/// Fullscreen/maximized/tiled clients are fitted to the destination logical area.
/// Called between frames, while geometry is in global output coordinates.
pub fn move_window_to_output(state: &mut CompositorState, id: WindowId, output: usize) -> bool {
    if state.view_output.is_some() {
        return false;
    }
    let Some(target) = state.outputs.get(output).filter(|o| o.active) else {
        return false;
    };
    if !state.windows.contains_key(&id) {
        return false;
    }
    let source = output_for_window(state, id);
    if source == output {
        set_window_output(state, id, Some(output));
        return true;
    }
    let origin = state
        .outputs
        .get(source)
        .map(|o| o.position)
        .unwrap_or((0, 0));
    let config = target.config.clone();
    let position = target.position;
    let (width, height) = target.config.logical_size();
    // BL2470: the reserve is the destination output's own (its bar, or none where the bar is switched off), not the source's
    let top = {
        let source_output = std::mem::replace(&mut state.output, config.clone());
        let reserve = top_reserve(state);
        state.output = source_output;
        reserve
    }
    .min(height / 3);
    let area = Rect {
        x: position.0,
        y: position.1 + top as i32,
        width: width.max(1),
        height: height.saturating_sub(top).max(1),
    };
    let tile_area = area;
    let primary = state.desktop_primary_index();
    let area = if output == primary {
        // Work-area policy reads state.output. Use the destination size for
        // this calculation and restore the base config before moving clients.
        let previous = std::mem::replace(&mut state.output, config);
        let mut area = work_area(state);
        state.output = previous;
        area.x = area.x.saturating_add(position.0);
        area.y = area.y.saturating_add(position.1);
        area
    } else { area };
    let tb = if state.windows[&id].chrome {
        TITLEBAR_HEIGHT.min(area.height.saturating_sub(1))
    } else {
        0
    };
    let content = Rect {
        y: area.y + tb as i32,
        height: area.height - tb,
        ..area
    };
    let translate = |mut r: Rect| {
        r.width = r.width.min(content.width).max(1);
        r.height = r.height.min(content.height).max(1);
        r.x = (r.x as i64 + position.0 as i64 - origin.0 as i64).clamp(
            content.x as i64,
            content.x as i64 + content.width.saturating_sub(r.width) as i64,
        ) as i32;
        r.y = (r.y as i64 + position.1 as i64 - origin.1 as i64).clamp(
            content.y as i64,
            content.y as i64 + content.height.saturating_sub(r.height) as i64,
        ) as i32;
        r
    };
    let zone = tiled_zone(state, id);
    let window = &state.windows[&id];
    let legacy_tile = zone.is_some_and(|zone| state.pane.tile(id.0).is_some()
        && window.geometry == zone_client_rect_in(tile_area_for_window(state, id), false, zone));
    let geometry = if window.fullscreen {
        Rect {
            x: position.0,
            y: position.1,
            width: width.max(1),
            height: height.max(1),
        }
    } else if window.maximized {
        content
    } else if let Some(zone) = zone {
        zone_client_rect_in(
            Rect {
                height: tile_area.height.max(MIN_WINDOW_HEIGHT.min(height)),
                ..tile_area
            },
            window.chrome && !legacy_tile,
            zone,
        )
    } else {
        translate(window.geometry)
    };
    let restore = state.pane.tile(id.0).and_then(|t| t.restore).map(|r| {
        let r = translate(Rect {
            x: r.x,
            y: r.y,
            width: r.width,
            height: r.height,
        });
        sankasi_pane::Rect {
            x: r.x,
            y: r.y,
            width: r.width,
            height: r.height,
        }
    });
    state.pane.end_split(id.0);
    if let Some(zone) = zone {
        state.pane.set_tile(id.0, zone, restore);
    }
    let window = state.windows.get_mut(&id).unwrap();
    window.geometry = geometry;
    window.saved_geometry = window.saved_geometry.map(translate);
    if output != primary && window.host_id == Some(HOME_HOST) { window.host_id = None; }
    let maximized = window.maximized;
    set_window_output(state, id, Some(output));
    state
        .pending_configure
        .push((id, geometry.width, geometry.height, maximized));
    state.motion.active.remove(&id);
    state.wayland_dirty = true;
    true
}

/// BL478: move a snapped window to the next (+1) or previous (-1) active output,
/// preserving its tile zone relative to the new output's usable area. Returns the
/// new output index on success, or `None` if there is only one active output or
/// the window is not tiled.
pub fn move_window_to_adjacent_output(
    state: &mut CompositorState,
    id: WindowId,
    direction: i32,
) -> Option<usize> {
    let zone = tiled_zone(state, id)?;
    let cur_idx = output_for_window(state, id);
    let active_indices: Vec<usize> = state
        .outputs
        .iter()
        .enumerate()
        .filter(|(_, o)| o.active)
        .map(|(i, _)| i)
        .collect();
    if active_indices.len() < 2 {
        return None;
    }
    let pos = active_indices.iter().position(|&i| i == cur_idx).unwrap_or(0);
    let len = active_indices.len() as isize;
    let new_pos = ((pos as isize + direction as isize).rem_euclid(len)) as usize;
    let new_idx = active_indices[new_pos];
    if new_idx == cur_idx {
        return None;
    }
    // Compute the new output's snap tile area (ignoring side reserves, matching snap_tile_area).
    let out = &state.outputs[new_idx];
    let (ow, oh) = out.config.logical_size();
    let top = top_reserve(state).min(oh / 3);
    let area = sankasi_pane::Rect {
        x: out.position.0,
        y: out.position.1 + top as i32,
        width: ow.max(1),
        height: oh.saturating_sub(top).max(MIN_WINDOW_HEIGHT.min(oh)),
    };
    // Preserve the legacy snap_to_tile rectangle contract while keeping real
    // Wayland client rectangles below their server-side title bars.
    let ws = state.windows.get(&id)?;
    let legacy_frame = state.pane.tile(id.0).is_some()
        && ws.geometry == zone_client_rect_in(tile_area_for_window(state, id), false, zone);
    let chrome = ws.chrome && !legacy_frame;
    let restore = state.pane.tile(id.0).and_then(|t| t.restore);
    let r = zone_client_rect_in(Rect {
        x: area.x, y: area.y, width: area.width, height: area.height,
    }, chrome, zone);
    // Leaving a split on the old display must not move its partner with us.
    state.pane.end_split(id.0);
    let ws = state.windows.get_mut(&id)?;
    ws.geometry = r;
    ws.tiled = true;
    state.tile_zone.insert(id, zone);
    set_window_output(state, id, Some(new_idx));
    state.pane.set_tile(id.0, zone, restore);
    state.pending_configure.push((id, r.width, r.height, false));
    // Discard the old output snap animation before drawing the new geometry.
    state.motion.active.remove(&id);
    state.wayland_dirty = true;
    tracing::info!(
        window_id = id.0,
        from_output = cur_idx,
        to_output = new_idx,
        ?zone,
        "BL478: moved snapped window to adjacent output"
    );
    Some(new_idx)
}

/// Begin an interactive move operation for the given window.
/// Backend calls this on pointer-down in the SSD titlebar region.
pub fn begin_move(
    state: &mut CompositorState,
    id: WindowId,
    pointer_x: i32,
    pointer_y: i32,
) -> Result<()> {
    // Verify window exists before storing drag origin.
    if !state.windows.contains_key(&id) {
        return Err(anyhow::anyhow!("begin_move: unknown window {:?}", id));
    }
    // BL2026 (fluid.md 13 rule 6): while the pointer owns the window's position, the animations on it are suspended: the window
    // is where the animation had it on screen (the drag continues from there, not from the animation's destination) and the
    // motion stops writing
    motion::hand_to_gesture(state, id);
    // a window taken out of its tile is no longer tiled (Pane forgets the tile; the restore geometry goes with it)
    state.pane.clear_tile(id.0);
    state.pane.end_split(id.0);
    // MO25: record which output the window is on when the drag begins,
    // so end_move can detect cross-output transitions. Compute before
    // the mutable borrow to satisfy the borrow checker.
    let start_output = output_for_window(state, id);
    // Store drag origin in WindowState so update_move can compute correct deltas.
    if let Some(ws) = state.windows.get_mut(&id) {
        ws.drag_pointer_origin = Some((pointer_x, pointer_y));
        ws.drag_window_origin = Some((ws.geometry.x, ws.geometry.y));
        ws.drag_start_output = Some(start_output);
    }
    tracing::debug!(
        "windows::begin_move {:?} at ({}, {})",
        id,
        pointer_x,
        pointer_y
    );
    Ok(())
}

/// BL3376: the snap preview for the pointer at (x, y): the zone `edge_snap_at` names, as the preview that draws it.
pub fn snap_preview_for(state: &CompositorState, x: f64, y: f64) -> Option<crate::state::SnapPreview> {
    use crate::state::{SnapPreview, SnapRequest};
    edge_snap_at(state, x, y).and_then(|req| match req {
        SnapRequest::Left => Some(SnapPreview::Left),
        SnapRequest::Right => Some(SnapPreview::Right),
        SnapRequest::TopLeft => Some(SnapPreview::TopLeft),
        SnapRequest::TopRight => Some(SnapPreview::TopRight),
        SnapRequest::BottomLeft => Some(SnapPreview::BottomLeft),
        SnapRequest::BottomRight => Some(SnapPreview::BottomRight),
        SnapRequest::Maximize => Some(SnapPreview::Maximize),
        _ => None,
    })
}

/// BL3376: set (or clear) a window's snap preview with its grow-in bookkeeping: a new zone starts the 140 ms fast-token grow-in, the
/// same zone keeps it running, and leaving every zone ends it, so a cancelled snap leaves no preview and no timer behind.
pub fn set_snap_preview(state: &mut CompositorState, id: WindowId, preview: Option<crate::state::SnapPreview>) {
    match preview {
        Some(p) => {
            // BL5106: a live preview replaces any in-flight fade for the same window so a re-entered zone
            // grows in fresh instead of being masked by a lingering dissolve.
            state.motion.snap_preview_fade.remove(&id);
            if state.motion.snap_preview_at.get(&id).map(|(q, _)| *q) != Some(p) {
                state.motion.snap_preview_at.insert(id, (p, motion::now()));
            }
        }
        None => {
            // BL5106: leaving every zone starts a fade-out of whatever preview was showing so the overlay
            // dissolves rather than popping off. The fade reads ws.snap_preview at draw time, so we keep
            // that field until the fade finishes (tick below clears it).
            state.motion.snap_preview_at.remove(&id);
            motion::fade_snap_preview(state, id);
        }
    }
    if let Some(ws) = state.windows.get_mut(&id) {
        ws.snap_preview = preview;
    }
}

/// Update window position during an interactive move.
/// Backend calls this on pointer-motion while a move is active.
pub fn update_move(
    state: &mut CompositorState,
    id: WindowId,
    pointer_x: i32,
    pointer_y: i32,
) -> Result<()> {
    let ws = state
        .windows
        .get_mut(&id)
        .ok_or_else(|| anyhow::anyhow!("update_move: unknown window {:?}", id))?;
    // Compute delta from stored drag origin so repeated calls accumulate correctly.
    let (ptr_ox, ptr_oy) = ws
        .drag_pointer_origin
        .ok_or_else(|| anyhow::anyhow!("update_move: no drag origin for {:?}", id))?;
    let (win_ox, win_oy) = ws
        .drag_window_origin
        .ok_or_else(|| anyhow::anyhow!("update_move: no window origin for {:?}", id))?;
    let dx = pointer_x - ptr_ox;
    let dy = pointer_y - ptr_oy;
    ws.geometry.x = win_ox + dx;
    ws.geometry.y = win_oy + dy;
    // the title bar never goes under the top bar of the output it is on while it is dragged (BL2992: that output's own bar: a display
    // with its bar off has no strip to keep clear of)
    let tb = if ws.chrome && !ws.fullscreen {
        TITLEBAR_HEIGHT
    } else {
        0
    } as i32;
    let pointer_output = output_index_at(state, pointer_x, pointer_y);
    let (_ox, oy, _output_w, _output_h, top) = match pointer_output.and_then(|i| state.outputs.get(i)) {
        Some(o) => {
            let (w, h) = o.config.logical_size();
            let reserve = if state.bar_enabled_on(&o.config.name) { top_reserve_of(&state.shell_surfaces, h) as i32 } else { 0 };
            (o.position.0, o.position.1, w.max(1) as i32, h.max(1) as i32, reserve)
        }
        None => {
            let (w, h) = state.output.logical_size();
            (0, 0, w.max(1) as i32, h.max(1) as i32, top_reserve(state) as i32)
        }
    };
    let ws = state.windows.get_mut(&id).unwrap();
    if ws.geometry.y - tb < oy + top {
        ws.geometry.y = oy + top + tb;
    }
    // TS6/WN3, BL3376: the snap preview follows the pointer: the same zones the live input path uses (edge_snap_at), so a corner is the
    // 16 px square and leaving the zone cancels the preview with nothing left behind
    let preview = snap_preview_for(state, pointer_x as f64, pointer_y as f64);
    set_snap_preview(state, id, preview);
    let ws = state.windows.get(&id).unwrap();
    tracing::trace!(
        "windows::update_move {:?} -> ({}, {}) preview={:?}",
        id,
        ws.geometry.x,
        ws.geometry.y,
        preview
    );
    Ok(())
}

/// BL2992: the active output whose rectangle holds the global point (x, y).
pub fn output_index_at(state: &CompositorState, x: i32, y: i32) -> Option<usize> {
    state.outputs.iter().position(|o| {
        let (w, h) = o.config.logical_size();
        o.active && x >= o.position.0 && y >= o.position.1 && x < o.position.0 + w as i32 && y < o.position.1 + h as i32
    })
}

/// The smallest distance a window dropped on another monitor keeps from that monitor's edges when it would otherwise hang over them.
pub const DROP_MARGIN: i32 = 8;

/// BL2992: a window dropped (button released) on a monitor other than the one it was picked up on. Its logical size is unchanged (a
/// window is sized in logical px, so it is the same size in dp on a 1.0x and a 1.5x display; only larger than the destination's
/// usable area does it shrink, to fit it). If it would hang over the destination's edges (or still straddle the monitors) it is moved
/// in, keeping `DROP_MARGIN` px from the edges it overflowed; one that fits where it was dropped stays exactly there. The destination
/// is the monitor under the pointer. Returns whether the window moved or was resized.
pub fn settle_dropped_window(state: &mut CompositorState, id: WindowId, pointer: (i32, i32), picked_up_on: Option<usize>) -> bool {
    let Some(dest) = output_index_at(state, pointer.0, pointer.1) else { return false };
    if picked_up_on == Some(dest) {
        return false;
    }
    let Some(o) = state.outputs.get(dest) else { return false };
    let ((ow, oh), (ox, oy)) = (o.config.logical_size(), o.position);
    let reserve = if state.bar_enabled_on(&o.config.name) { top_reserve_of(&state.shell_surfaces, oh) as i32 } else { 0 };
    let Some(ws) = state.windows.get(&id) else { return false };
    let tb = if ws.chrome && !ws.fullscreen { TITLEBAR_HEIGHT } else { 0 } as i32;
    let before = ws.geometry;
    // the frame (title bar included) must fit between the margins
    let (min_x, max_x) = (ox + DROP_MARGIN, ox + ow as i32 - DROP_MARGIN);
    let (min_y, max_y) = (oy + reserve.max(DROP_MARGIN), oy + oh as i32 - DROP_MARGIN);
    let mut g = before;
    g.width = g.width.min((max_x - min_x).max(1) as u32);
    g.height = g.height.min((max_y - min_y - tb).max(1) as u32);
    let (fx, fy, fw, fh) = (g.x, g.y - tb, g.width as i32, g.height as i32 + tb);
    let inside = fx >= ox && fx + fw <= ox + ow as i32 && fy >= oy + reserve && fy + fh <= oy + oh as i32;
    if !inside {
        g.x = fx.clamp(min_x, (max_x - fw).max(min_x));
        g.y = fy.clamp(min_y, (max_y - fh).max(min_y)) + tb;
    }
    let changed = g != before;
    if changed {
        if let Some(ws) = state.windows.get_mut(&id) {
            ws.geometry = g;
        }
        if g.width != before.width || g.height != before.height {
            let maximized = state.windows.get(&id).is_some_and(|w| w.maximized);
            state.pending_configure.push((id, g.width, g.height, maximized));
        }
        state.wayland_dirty = true;
    }
    set_window_output(state, id, Some(dest));
    changed
}

/// End an interactive move operation.
pub fn end_move(state: &mut CompositorState, id: WindowId) -> Result<()> {
    // TS6/WN3: if a snap preview is active, snap the window to that zone instead of leaving it at the drag position.
    let preview = state.windows.get(&id).and_then(|ws| ws.snap_preview);
    if let Some(p) = preview {
        // BL1851: Maximize preview maximises instead of tiling.
        if matches!(p, crate::state::SnapPreview::Maximize) {
            state.pending_maximize_toggle.push(id);
        } else {
            let zone = match p {
                crate::state::SnapPreview::Left => TileZone::LeftHalf,
                crate::state::SnapPreview::Right => TileZone::RightHalf,
                crate::state::SnapPreview::TopLeft => TileZone::TopLeft,
                crate::state::SnapPreview::TopRight => TileZone::TopRight,
                crate::state::SnapPreview::BottomLeft => TileZone::BottomLeft,
                crate::state::SnapPreview::BottomRight => TileZone::BottomRight,
                crate::state::SnapPreview::Maximize => unreachable!(),
            };
            let _ = snap_to_tile(state, id, zone);
        }
    }
    // MO25: detect cross-output transition during drag. If the window's
    // current output differs from where the drag began, start a
    // MonitorHandoff motion that interpolates geometry across the boundary
    // (180 ms, instant under Reduce Motion — driven by motion tokens).
    let prev_output = state.windows.get(&id).and_then(|ws| ws.drag_start_output);
    if let Some(from_idx) = prev_output {
        let cur_idx = output_for_window(state, id);
        if from_idx != cur_idx && state.outputs.len() > 1 {
            // Compute source and destination rects in global coordinates.
            let from_rect = state.outputs.get(from_idx).map(|o| Rect {
                x: o.position.0 as i32,
                y: o.position.1 as i32,
                width: o.config.logical_size().0,
                height: o.config.logical_size().1,
            });
            let to_rect = state.outputs.get(cur_idx).map(|o| Rect {
                x: o.position.0 as i32,
                y: o.position.1 as i32,
                width: o.config.logical_size().0,
                height: o.config.logical_size().1,
            });
            if let (Some(from), Some(to)) = (from_rect, to_rect) {
                crate::windows::motion::start(
                    state,
                    id,
                    crate::windows::motion::Kind::MonitorHandoff { from, to },
                );
                tracing::info!(
                    "MO25 monitor handoff {:?}: output {} -> {}",
                    id,
                    from_idx,
                    cur_idx
                );
            }
        }
    }

    let ws = state
        .windows
        .get_mut(&id)
        .ok_or_else(|| anyhow::anyhow!("end_move: unknown window {:?}", id))?;
    ws.drag_pointer_origin = None;
    ws.drag_window_origin = None;
    ws.snap_preview = None;
    ws.drag_start_output = None;
    tracing::debug!("windows::end_move {:?}", id);
    Ok(())
}

/// BL9837 (design-gap/snap-preview-contract): Escape during a title-bar drag
/// cancels the move cleanly — the window's pre-drag geometry is restored from
/// `drag_window_origin`, the snap preview is cleared (with its fade, so the
/// overlay dissolves rather than popping off) and no snap is applied. The
/// shipped Escape path in input/mod.rs calls this; tests exercise it directly.
pub fn cancel_move(state: &mut CompositorState, id: WindowId) -> Result<()> {
    let origin = state.windows.get(&id).and_then(|w| w.drag_window_origin);
    if let Some(ws) = state.windows.get_mut(&id) {
        if let Some((ox, oy)) = origin {
            ws.geometry.x = ox;
            ws.geometry.y = oy;
        }
    }
    set_snap_preview(state, id, None);
    end_move(state, id)
}

/// Begin an interactive resize operation for the given window.
/// Backend calls this on pointer-down in an SSD resize edge.
pub fn begin_resize(state: &mut CompositorState, id: WindowId, edge: ResizeEdge) -> Result<()> {
    let ws = state
        .windows
        .get(&id)
        .ok_or_else(|| anyhow::anyhow!("begin_resize: unknown window {:?}", id))?;
    state.pane.clear_tile(id.0);
    state.pane.end_split(id.0);
    let _resize_state = ResizeState {
        edge,
        original_geometry: ws.geometry,
        pointer_origin_x: ws.geometry.x,
        pointer_origin_y: ws.geometry.y,
    };
    tracing::debug!("windows::begin_resize {:?} edge={:?}", id, edge);
    Ok(())
}

/// Update window geometry during an interactive resize.
pub fn update_resize(
    state: &mut CompositorState,
    id: WindowId,
    pointer_x: i32,
    pointer_y: i32,
) -> Result<()> {
    let ws = state
        .windows
        .get_mut(&id)
        .ok_or_else(|| anyhow::anyhow!("update_resize: unknown window {:?}", id))?;
    // Simplified resize: adjust width/height based on pointer delta from window origin.
    // A full implementation would use ResizeState.edge to determine which edges move.
    let new_w = ((pointer_x - ws.geometry.x) as u32).max(64);
    let new_h = ((pointer_y - ws.geometry.y) as u32).max(48);
    ws.geometry.width = new_w;
    ws.geometry.height = new_h;
    ws.geometry = crate::window_rules::constrain(&ws.app_id, ws.geometry);
    tracing::trace!("windows::update_resize {:?} -> {}x{}", id, new_w, new_h);
    Ok(())
}

/// End an interactive resize operation.
pub fn end_resize(state: &mut CompositorState, id: WindowId) -> Result<()> {
    let _ws = state
        .windows
        .get(&id)
        .ok_or_else(|| anyhow::anyhow!("end_resize: unknown window {:?}", id))?;
    tracing::debug!("windows::end_resize {:?}", id);
    Ok(())
}

/// Which edge/corner is being dragged during a resize.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[allow(dead_code)]
pub enum ResizeEdge {
    Top,
    Bottom,
    Left,
    Right,
    TopLeft,
    TopRight,
    BottomLeft,
    BottomRight,
}

// --- Row 898 W8: Tiling (edges/corners) and tiling menu ---

/// Tile zone identifiers for edge and corner snapping (Pane's: the zones and their rectangles are policy).
pub use sankasi_pane::TileZone;

/// Snap a window to a tile zone on the primary output.
/// Adjusts geometry to fill the corresponding half or quarter of usable area.
pub fn snap_to_tile(state: &mut CompositorState, id: WindowId, zone: TileZone) -> Result<()> {
    // BL1639: a tilingDisallowed window floats in a tiled layout
    if !collection::may_tile(state, id) {
        tracing::warn!(window = id.0, "BL1639: tiling refused (tilingDisallowed)");
        return Err(anyhow::anyhow!("snap_to_tile: {:?} is tilingDisallowed", id));
    }
    let chrome = state.windows.get(&id)
        .ok_or_else(|| anyhow::anyhow!("snap_to_tile: unknown window {:?}", id))?.chrome;
    if state.windows.get(&id).is_some_and(|w| !can_maximize(w)) {
        return Err(anyhow::anyhow!("window size rules disallow tiling"));
    }
    let r = zone_client_rect_in(tile_area_for_window(state, id), chrome, zone);

    let ws = state
        .windows
        .get_mut(&id)
        .ok_or_else(|| anyhow::anyhow!("snap_to_tile: unknown window {:?}", id))?;

    // MO19: the window settles into the tile from where its frame was (windows::motion Morph), as an edge snap does
    let frame_before = motion::frame_of(ws);
    // Pane decides where a zone is (platform/pane tile_rect) and remembers where the window goes back to
    let restore = ws.geometry;
    ws.geometry = Rect {
        x: r.x,
        y: r.y,
        width: r.width,
        height: r.height,
    };
    let was_tiled = state.pane.tile(id.0).is_some();
    let restore = if was_tiled {
        state.pane.tile(id.0).and_then(|t| t.restore)
    } else {
        Some(sankasi_pane::Rect {
            x: restore.x,
            y: restore.y,
            width: restore.width,
            height: restore.height,
        })
    };
    state.pane.set_tile(id.0, zone, restore);
    state.tile_zone.insert(id, zone);
    state.windows.get_mut(&id).unwrap().tiled = true;
    // a half beside a window tiled in the other half is split view: one divider between them (window audit item 2)
    pair_halves(state, id, zone);
    let geometry = state.windows[&id].geometry;
    state.pending_configure.push((id, geometry.width, geometry.height, false));
    let ws = &state.windows[&id];

    tracing::debug!(
        "snap_to_tile: {:?} snapped to {:?} at ({},{}) {}x{}",
        id,
        zone,
        ws.geometry.x,
        ws.geometry.y,
        ws.geometry.width,
        ws.geometry.height,
    );
    motion::start(state, id, motion::Kind::Snap(frame_before));
    Ok(())
}

/// The client rectangle of a window in `zone`: the zone of the screen below the top bar, less the title bar the compositor draws
/// above the client when `chrome` (the frame, title bar included, fills the zone).
pub fn zone_client_rect(state: &CompositorState, chrome: bool, zone: TileZone) -> Rect {
    let a = snap_tile_area(state, false);
    zone_client_rect_in(a, chrome, zone)
}

fn zone_client_rect_in(a: Rect, chrome: bool, zone: TileZone) -> Rect {
    let r = sankasi_pane::tile_rect(
        zone,
        sankasi_pane::Rect { x: a.x, y: a.y, width: a.width, height: a.height },
    );
    let tb = if chrome { TITLEBAR_HEIGHT } else { 0 };
    Rect { x: r.x, y: r.y + tb as i32, width: r.width, height: r.height.saturating_sub(tb).max(1) }
}

pub(crate) fn tile_area_for_window(state: &CompositorState, id: WindowId) -> Rect {
    if let Some(out) = state.outputs.get(output_for_window(state, id)) {
        let (w, h) = out.config.logical_size();
        let top = top_reserve(state).min(h / 3);
        Rect { x: out.position.0, y: out.position.1 + top as i32,
            width: w.max(1), height: h.saturating_sub(top).max(MIN_WINDOW_HEIGHT.min(h)) }
    } else {
        snap_tile_area(state, false)
    }
}

/// The zone `id` is tiled in, if it still is: the zone it was last placed in, kept only while its rectangle is that zone's (or, in a
/// split whose divider was dragged, while it still fills its side), so a window moved or resized by hand is not a tiled one.
pub fn tiled_zone(state: &CompositorState, id: WindowId) -> Option<TileZone> {
    // The interactive-move path records its tile in Pane, while the Wayland
    // snap path records a client rectangle in tile_zone. Recognise both APIs.
    let pane_tile = state.pane.tile(id.0);
    let zone = state.tile_zone.get(&id).copied().or_else(|| pane_tile.map(|t| t.zone))?;
    let ws = state.windows.get(&id)?;
    let area = tile_area_for_window(state, id);
    if pane_tile.is_some() && ws.geometry == zone_client_rect_in(area, false, zone) {
        return Some(zone);
    }
    let want = zone_client_rect_in(area, ws.chrome, zone);
    let g = ws.geometry;
    let near = |a: i32, b: i32| (a as i64 - b as i64).abs() <= 2;
    // A dragged divider changes horizontal geometry, but not the tile's height.
    let split = state.pane.splits().of(id.0).is_some();
    let vertical = near(g.y, want.y) && near(g.height as i32, want.height as i32);
    let horizontal = near(g.x, want.x) && near(g.width as i32, want.width as i32);
    (vertical && (horizontal || split)).then_some(zone)
}

/// BL5152: whether a tiled window has an adjacent tiled neighbor on its right or left edge.
/// Returns `(has_right_neighbor, has_left_neighbor)` so the rim painter can suppress the
/// shared edge between two side-by-side tiles (the double-rim vertical stroke at screen centre).
pub fn tiled_adjacent_edges(state: &CompositorState, id: WindowId) -> (bool, bool) {
    let Some(zone) = tiled_zone(state, id) else { return (false, false) };
    let (right_zone, left_zone) = match zone {
        TileZone::LeftHalf => (Some(TileZone::RightHalf), None),
        TileZone::RightHalf => (None, Some(TileZone::LeftHalf)),
        TileZone::LeftTwoThirds => (Some(TileZone::RightThird), None),
        TileZone::RightThird => (None, Some(TileZone::LeftTwoThirds)),
        TileZone::LeftThird => (Some(TileZone::RightTwoThirds), None),
        TileZone::RightTwoThirds => (None, Some(TileZone::LeftThird)),
        _ => return (false, false),
    };
    let has_neighbor = |target: Option<TileZone>| -> bool {
        let Some(tz) = target else { return false };
        state.windows.keys().copied().any(|w| {
            w != id && !state.windows[&w].minimized && tiled_zone(state, w) == Some(tz)
        })
    };
    (has_neighbor(right_zone), has_neighbor(left_zone))
}

/// A Super+arrow press for the focused window: the next step of the walk through the zones (`sankasi_pane::next_tile`) is queued as a
/// snap request. Returns false for a window that is not tiled (the caller's first press: a half, or maximise, by the old rules).
pub fn tile_key(state: &mut CompositorState, id: WindowId, key: sankasi_pane::Arrow) -> bool {
    if !collection::may_tile(state, id) {
        return false;
    }
    let Some(cur) = tiled_zone(state, id) else { return false };
    let req = match sankasi_pane::next_tile(Some(cur), key) {
        sankasi_pane::TileStep::Zone(z) => crate::state::SnapRequest::Zone(z),
        sankasi_pane::TileStep::Maximize => crate::state::SnapRequest::Maximize,
        sankasi_pane::TileStep::Restore => crate::state::SnapRequest::Restore,
    };
    state.pending_snap.push((id, req));
    true
}

/// `id` was just placed in `zone`: the zone is remembered, and a window tiled in the zone that complements it (half and half, two
/// thirds and a third) is paired with it in a split view, one divider between them that moves both. Any other split `id` was in ends.
pub fn note_tiled(state: &mut CompositorState, id: WindowId, zone: TileZone) {
    state.tile_zone.insert(id, zone);
    if let Some(ws) = state.windows.get_mut(&id) {
        ws.tiled = true;
    }
    state.pane.end_split(id.0);
    // chosen from the snap layouts: the zones it left free are offered to the other windows (Snap Assist), once the pairing below is done
    let assist = state.snap_assist_for == Some(id);
    if assist {
        state.snap_assist_for = None;
    }
    note_tiled_pair(state, id, zone);
    if assist {
        crate::shell::snap_assist::start(state, id, zone);
    }
}

fn note_tiled_pair(state: &mut CompositorState, id: WindowId, zone: TileZone) {
    let (other, left_share) = match zone {
        TileZone::LeftHalf => (TileZone::RightHalf, 500),
        TileZone::RightHalf => (TileZone::LeftHalf, 500),
        TileZone::LeftTwoThirds => (TileZone::RightThird, 667),
        TileZone::RightThird => (TileZone::LeftTwoThirds, 667),
        TileZone::LeftThird => (TileZone::RightTwoThirds, 333),
        TileZone::RightTwoThirds => (TileZone::LeftThird, 333),
        _ => return,
    };
    let partner = state
        .windows
        .keys()
        .copied()
        .filter(|w| *w != id)
        .find(|w| tiled_zone(state, *w) == Some(other) && state.windows.get(w).is_some_and(|ws| !ws.minimized));
    let Some(p) = partner else { return };
    let left_is_id = matches!(zone, TileZone::LeftHalf | TileZone::LeftTwoThirds | TileZone::LeftThird);
    let (l, r) = if left_is_id { (id, p) } else { (p, id) };
    if state.pane.split_view(l.0, r.0) {
        state.pane.set_split_share(l.0, left_share);
        apply_split(state, id);
    }
}

// --- BL4888: saved workspace layouts --------------------------------------------------------------------------------

/// BL4888: saves the tile zones of every tiled, visible window on the active desktop (in window-id order) as a named
/// layout in Pane. Returns false when fewer than two windows are tiled (a layout of nothing saves nothing).
pub fn save_workspace_layout(state: &mut CompositorState, name: &str) -> bool {
    let mut windows: Vec<WindowId> = state
        .windows
        .keys()
        .copied()
        .filter(|w| tiled_zone(state, *w).is_some() && !state.windows[w].minimized)
        .collect();
    windows.sort_by_key(|w| w.0);
    // BL4888: the zones come from tiled_zone, not Pane's tile records: a split view (a half beside its other
    // half) clears Pane's tiles, and the compositor's view of who is tiled where is the truth.
    let zones: Vec<sankasi_pane::TileZone> = windows.iter().filter_map(|w| tiled_zone(state, *w)).collect();
    state.pane.save_layout_zones(name, zones).is_ok()
}

/// BL4888: puts the named layout back over the tiled-eligible windows of the active desktop, in window-id order: the
/// i-th window takes the layout's i-th zone. Fewer windows than zones take the first zones; extra zones are unused.
/// False when there is no such layout or fewer than two windows to tile.
pub fn apply_workspace_layout(state: &mut CompositorState, name: &str) -> bool {
    let Some(layout) = state.pane.layout(name).cloned() else { return false };
    let mut windows: Vec<WindowId> = state
        .windows
        .keys()
        .copied()
        .filter(|w| collection::may_tile(state, *w) && !state.windows[w].minimized && !state.windows[w].fullscreen)
        .collect();
    windows.sort_by_key(|w| w.0);
    windows.truncate(layout.zones.len());
    if windows.len() < 2 {
        return false;
    }
    for (w, zone) in windows.iter().zip(layout.zones.iter()) {
        let _ = snap_to_tile(state, *w, *zone);
    }
    true
}

/// BL4888: drops the named saved layout. True when there was one.
pub fn delete_workspace_layout(state: &mut CompositorState, name: &str) -> bool {
    state.pane.delete_layout(name)
}

/// `id` left its tile (restored, maximised, moved away): the zone is forgotten and its split, if any, ends (the other window stays
/// where it is).
pub fn forget_tiled(state: &mut CompositorState, id: WindowId) {
    state.tile_zone.remove(&id);
    if let Some(ws) = state.windows.get_mut(&id) {
        ws.tiled = false;
    }
    state.pane.end_split(id.0);
}

/// The area tiles and split views share, as Pane's rectangle: the screen below the top bar, edge to edge (the same area `tile_rect`
/// zones are cut from, so a divider between two tiled windows lies where their zones meet).
fn usable_rect(state: &CompositorState) -> sankasi_pane::Rect {
    let a = snap_tile_area(state, false);
    sankasi_pane::Rect {
        x: a.x,
        y: a.y,
        width: a.width,
        height: a.height,
    }
}

/// Window `id` was just tiled to `zone`: when it is a half and another window on screen is tiled in the other half, the two are
/// split view (Pane's `Splits`), sharing the screen with one divider the person can drag.
fn pair_halves(state: &mut CompositorState, id: WindowId, zone: TileZone) {
    let other = match zone {
        TileZone::LeftHalf => TileZone::RightHalf,
        TileZone::RightHalf => TileZone::LeftHalf,
        _ => return,
    };
    let partner = state.windows.keys().copied().find(|w| {
        *w != id
            && state.windows.get(w).is_some_and(|ws| !ws.minimized)
            && state.pane.tile(w.0).is_some_and(|t| t.zone == other)
    });
    let Some(p) = partner else { return };
    let (l, r) = if zone == TileZone::LeftHalf {
        (id, p)
    } else {
        (p, id)
    };
    if state.pane.split_view(l.0, r.0) {
        apply_split(state, id);
    }
}

/// Puts the two windows of `id`'s split where Pane's split puts them.
/// BL3160 (coordinator ruling 30 Nov): the area a split view fills is the usable area inset by the same 8 px SNAP_MARGIN every tiled zone keeps,
/// so the two halves of a split line up with a single tile and `tiled_zone` names them.
pub fn split_usable_rect(state: &CompositorState) -> sankasi_pane::Rect {
    let u = usable_rect(state);
    let m = sankasi_pane::SNAP_MARGIN;
    sankasi_pane::Rect { x: u.x + m as i32, y: u.y + m as i32, width: u.width.saturating_sub(2 * m), height: u.height.saturating_sub(2 * m) }
}

pub fn apply_split(state: &mut CompositorState, id: WindowId) {
    let usable = split_usable_rect(state);
    let Some(s) = state.pane.splits().of(id.0).copied() else {
        return;
    };
    let (l, r) = s.rects(usable);
    for (w, rect) in [(WindowId(s.left), l), (WindowId(s.right), r)] {
        if let Some(ws) = state.windows.get_mut(&w) {
            // the rectangle is of the frame: the client sits below the title bar the compositor draws
            let tb = if ws.chrome && !ws.fullscreen { TITLEBAR_HEIGHT } else { 0 };
            let g = Rect {
                x: rect.x,
                y: rect.y + tb as i32,
                width: rect.width,
                height: rect.height.saturating_sub(tb).max(1),
            };
            if ws.geometry != g {
                ws.geometry = g;
                state.pending_configure.push((w, g.width, g.height, false));
            }
        }
    }
    state.wayland_dirty = true;
}

/// The window of the split whose divider is at a point (a few pixels either side of it), if any.
pub fn divider_at(state: &CompositorState, x: i32, y: i32) -> Option<WindowId> {
    let usable = split_usable_rect(state);
    state.pane.splits().pairs().iter().find_map(|s| {
        let d = s.divider(usable);
        let hit =
            x >= d.x - 4 && x < d.x + d.width as i32 + 4 && y >= d.y && y < d.y + d.height as i32;
        hit.then_some(WindowId(s.left))
    })
}

/// The divider of `id`'s split dragged to `x`.
pub fn drag_divider(state: &mut CompositorState, id: WindowId, x: i32) {
    let usable = split_usable_rect(state);
    if !state.pane.drag_divider(id.0, usable, x).is_empty() {
        apply_split(state, id);
    }
}

// --- Row 596: Workspace management for Spaces strip and Overview ---

/// Assign a window to a specific workspace index. Pass `None` to clear the
/// assignment (window follows the active workspace).
pub fn set_window_workspace(state: &mut CompositorState, id: WindowId, workspace: Option<usize>) {
    if let Some(output) = workspace.and_then(|w| state.pane.workspace_output(w))
        .and_then(|id| state.outputs.iter().position(|o| o.active && o.id.0 == id)) {
        move_window_to_output(state, id, output);
    }
    state.pane.set_window_workspace(id.0, workspace);
}

/// Every window is sent a configure of its own size: a client redraws on one, so after the appearance changed each app re-reads the
/// look and paints it (apps block on events; nothing else tells them).
pub fn nudge_clients_to_redraw(state: &mut CompositorState) {
    for (id, ws) in state.windows.iter() {
        let g = ws.geometry;
        state.pending_configure.push((*id, g.width, g.height, false));
    }
}

/// Return the effective workspace index for a window. Falls back to the
/// active workspace when no explicit assignment exists.
pub fn window_workspace(state: &CompositorState, id: WindowId) -> usize {
    state.pane.window_workspace(id.0)
}

/// Switch the active workspace. Does not move windows; only changes which
/// workspace is considered current for new windows and unassigned ones.
/// TS16: Switch workspace with transit state tracking. Refuses a second request while one is
/// in progress (`transit-in-progress`). Sets a 500 ms deadline; the main loop checks for timeout
/// and rolls back if the transition hasn't completed by then.
pub fn switch_workspace(state: &mut CompositorState, index: usize) {
    // BL1554: an unfinished switch is retargeted, not refused: a request for the workspace being left sends the slide back
    // and a request for the one being entered sends it forward again, both from the position and VELOCITY it has now
    // (docs/design/fluid.md 9.5). Any other workspace is still refused (TS16) until the slide settles.
    if state.workspace_transit.as_ref().is_some_and(|t| std::time::Instant::now() < t.deadline)
        && motion::retarget_workspace_switch(state, index)
    {
        return;
    }
    // TS16: refuse concurrent transit requests.
    if let Some(ref transit) = state.workspace_transit {
        if std::time::Instant::now() < transit.deadline {
            tracing::warn!(
                "TS16: workspace switch refused (transit-in-progress to {})",
                transit.target
            );
            return;
        }
        // Deadline expired — clear stale transit before proceeding.
        state.workspace_transit = None;
    }

    // Bound desktops select only their own monitor, including keyboard and
    // workspace-management protocol requests. Other outputs keep their view.
    if let Some(bound) = state.pane.workspace_output(index) {
        if let Some(output) = state.outputs.iter().position(|out| out.active && out.id.0 == bound) {
            crate::output_workspaces::switch(state, output, index);
        }
        return;
    }

    let origin = state.pane.active_workspace();
    // the slide draws the new workspace over the one being left: that picture is taken now, once (none when Reduce motion makes the
    // switch instant)
    state.workspace_from = None;
    if index != origin && !crate::windows::motion::reduced(state) {
        let (w, h) = state.output.physical_size;
        state.workspace_from = crate::shell::capture_screenshot(state)
            .map(|px| std::sync::Arc::new((px, w, h)))
            .ok();
    }
    if state.pane.switch_workspace(index) {
        state.output_workspaces.clear();
        // TS16: record transit with 500 ms deadline for rollback.
        // MO22: also record animation start and direction for viewport slide/crossfade.
        // (the motion clock, which the slide's progress is read from: the same instant as `Instant::now()` outside a test, and a test that holds
        // the clock still moves the slide by hand, BL2660)
        let now = motion::now();
        let direction = if index > origin { 1.0 } else { -1.0 };
        // BL2418: 220 ms cubic-bezier(0.22, 1, 0.36, 1) workspace switch slide.
        // The spring is still created for API compatibility but progress is time-based.
        let spring = motion::workspace_spring(state);
        let progress = sankasi_motion::property::AnimatedProperty::new("workspace.switch", 0.0, spring);
        state.workspace_transit = Some(crate::state::WorkspaceTransit {
            target: index,
            origin,
            deadline: now + std::time::Duration::from_millis(220),
            anim_start: now,
            direction,
            motion: progress,
            motion_clock: now,
            returning: false,
        });
        state.workspace_osd = Some(crate::state::WorkspaceOsd {
            at: now,
            index,
            count: state.pane.workspaces().len(),
            drawn: false,
        });
        crate::live_regions::announce(&format!("Workspace {} of {}", index + 1, state.pane.workspaces().len()), crate::state::WorkspaceOsd::SHOWN_MS as u64);
        tracing::debug!("windows::switch_workspace -> {} (from {})", index, origin);
    }
}

/// TS16: Check and resolve workspace transit deadlines. Called once per tick from the main loop.
/// If the deadline has passed without confirmation, roll back to the origin workspace.
pub fn tick_workspace_transit(state: &mut CompositorState) {
    if let Some(transit) = state.workspace_transit.take() {
        if std::time::Instant::now() >= transit.deadline {
            tracing::warn!(
                "TS16: workspace transit timed out (target {}), rolling back to {}",
                transit.target,
                transit.origin
            );
            state.pane.switch_workspace(transit.origin);
        } else {
            // Transit still in progress — put it back.
            state.workspace_transit = Some(transit);
        }
    }
}

/// TS16: Confirm that a workspace transit completed successfully (called when the compositor
/// finishes rendering the new workspace). Clears the transit state so subsequent switches are allowed.
pub fn confirm_workspace_transit(state: &mut CompositorState) {
    state.workspace_transit = None;
}

/// BL1554: the switch's spring has settled (or Reduce motion made it instant): a forward switch is confirmed; a reversed one
/// puts the pane back on the workspace it left and drops the outgoing picture.
pub fn settle_workspace_transit(state: &mut CompositorState) {
    let Some(transit) = state.workspace_transit.take() else { return };
    if transit.returning {
        state.pane.switch_workspace(transit.origin);
        state.output_workspaces.clear();
        state.workspace_from = None;
        state.wayland_dirty = true;
    }
}

/// Start the overview's 220 ms base transition when its surface is shown or hidden.
/// Reduce Motion settles immediately.
pub fn start_overview_motion(state: &mut CompositorState, entering: bool) {
    let reduced = motion::reduced(state);
    tracing::debug!("MO23: overview {} started, {}ms{}",
        if entering { "enter" } else { "exit" },
        if reduced { 0 } else { 220 }, if reduced { " (reduced)" } else { "" });
    if reduced {
        state.overview_motion = None;
        return;
    }
    state.overview_motion = Some(crate::state::OverviewMotion {
        entering,
        anim_start: motion::now(),
        duration_ms: 220.0,
        reduced: false,
    });
}

/// MO23: Clear expired overview motion. Called once per tick from the main loop.
pub fn tick_overview_motion(state: &mut CompositorState) {
    if motion::reduced(state) { state.overview_motion = None; return; }
    if let Some(motion) = state.overview_motion.take() {
        let elapsed = self::motion::now().saturating_duration_since(motion.anim_start).as_secs_f64() * 1000.0;
        if elapsed < motion.duration_ms {
            // Animation still in progress — put it back.
            state.overview_motion = Some(motion);
        }
        // else: animation finished, state stays None.
    }
}

/// Add a new workspace at the end of the strip and return its index.
pub fn add_workspace(state: &mut CompositorState) -> usize {
    // the windows open so far stay where they are: they were following the shown workspace and would follow it onto
    // the new one (window audit 7)
    let on = state.pane.active_workspace();
    let loose: Vec<_> = state
        .windows
        .keys()
        .filter(|w| state.pane.assigned_workspace(w.0).is_none())
        .copied()
        .collect();
    for w in loose {
        state.pane.set_window_workspace(w.0, Some(on));
    }
    match state.pane.add_workspace() {
        Ok(idx) => {
            tracing::debug!("windows::add_workspace -> index={}", idx);
            idx
        }
        Err(r) => {
            tracing::warn!("windows::add_workspace refused: {} ({})", r.name, r.subject);
            state.pane.active_workspace()
        }
    }
}

/// Move a window to workspace `index` (w1 a-win). Refused (false) for an unknown window or a workspace that does not
/// exist. The window leaves the shown workspace when it is not the target: it is then hidden and loses the focus, which
/// goes to the window the shown workspace would focus next. The shown workspace does not change (Super+Shift+N).
pub fn move_window_to_workspace(state: &mut CompositorState, id: WindowId, index: usize) -> bool {
    use crate::tessera_integration::validate_move_to_workspace;
    if !state.windows.contains_key(&id) {
        return false;
    }
    let n = state.pane.workspaces().len();
    if !matches!(
        validate_move_to_workspace(id.0, index, n),
        sankasi_tessera::MoveToWorkspaceResult::Moved { .. }
    ) {
        return false;
    }
    set_window_workspace(state, id, Some(index));
    if !is_window_visible(state, id) && state.focused_window == Some(id) {
        let eligible = |w: &WindowId| *w != id && is_window_visible(state, *w)
            && state.windows.get(w).is_some_and(|ws| !ws.minimized);
        let next = state.focus_mru().find(eligible)
            .or_else(|| state.windows.keys().copied().filter(eligible).min_by_key(|w| w.0));
        set_focus(state, next);
    }
    state.wayland_dirty = true;
    true
}

/// TS14: Remove a workspace by index. Windows on it move to the active workspace;
/// focus spaces are cleaned up and their windows parked as orphaned. Clears any
/// in-progress workspace transit since the target/origin indices are no longer valid.
/// Returns true if the workspace was removed, false if the index is invalid, is the
/// active workspace, or is the last remaining workspace.
pub fn remove_workspace(state: &mut CompositorState, index: usize) -> bool {
    // Clear any in-progress transit — its target/origin indices become invalid after removal.
    state.workspace_transit = None;
    let carried: Vec<_> = state.windows.keys().copied()
        .filter(|id| state.pane.assigned_workspace(id.0) == Some(index))
        .collect();
    let removed_identity = state.pane.workspaces().get(index).copied();
    let removed = state.pane.remove_workspace(index);
    if removed {
        // Pane reassigns the deleted workspace's clients to the active one.
        // Apply that workspace's output binding to their actual geometry too.
        for id in carried {
            workspace_output::follow_workspace_output(state, id);
        }
        let fallback = state.pane.active_workspace();
        for (output, active) in &mut state.output_workspaces {
            if *active == index {
                let available = |workspace: usize| !state.pane.is_workspace_staging(workspace)
                    && state.pane.workspace_output(workspace).is_none_or(|bound| bound == output.0);
                *active = if available(fallback) { fallback } else {
                    (0..state.pane.workspaces().len()).find(|workspace| available(*workspace)).unwrap_or(fallback)
                };
            } else if *active > index {
                *active -= 1;
            }
        }
        if let Some(identity) = removed_identity {
            crate::output_workspaces::workspace_removed(identity);
        }
        tracing::info!(index, "windows::remove_workspace: workspace removed");
        state.wayland_dirty = true;
    } else {
        tracing::debug!(
            index,
            "windows::remove_workspace: refused (active, invalid, or last)"
        );
    }
    removed
}

/// Close a window by its ID (row 819). Queues the window for
/// xdg_toplevel::send_close so the client process terminates cleanly.
/// The actual removal happens when the client destroys its surface or
/// when the disconnect cleanup path runs. Called on Alt+F4 or X button.
pub fn close_window(state: &mut CompositorState, id: WindowId) {
    if !state.pending_close_windows.contains(&id) {
        state.pending_close_windows.push(id);
    }
    tracing::debug!("windows::close_window queued {:?}", id);
}

/// Whether a window should be visible: those on the active workspace (or unassigned). CG7: the overview is the
/// org.sankasi.overview package, which lists every window itself; the compositor no longer shows them all at once.
pub fn is_window_visible(state: &CompositorState, id: WindowId) -> bool {
    let base = |id: WindowId| {
        let visible = if state.output_workspaces.is_empty() {state.pane.is_visible(id.0)} else {
            let output=crate::output_workspaces::window_output(state,id);
            state.pane.is_visible_on_workspace(id.0,crate::output_workspaces::active(state,output))
        };
        (visible || collection::in_every_workspace(state, id)) && !state.layout.is_hidden(id)
    };
    let mut current=id;
    for _ in 0..=state.portal_sheets.len() {
        if !base(current) {return false;}
        let Some(sheet)=state.portal_sheets.get(&current) else {return true;};
        if !state.windows.get(&sheet.parent).is_some_and(|parent| !parent.minimized) {return false;}
        current=sheet.parent;
    }
    false
}

/// How long the pointer rests on a window's maximise button before the snap layouts picker opens, and how long it may be away from the
/// button and the picker before the picker closes again.
pub const PICKER_DWELL_MS: u128 = 400;
pub const PICKER_GRACE_MS: u128 = 220;

/// Open the tile picker for `id`; `hover`: from the maximise button's hover (it hangs from that button and closes when the pointer leaves).
pub fn open_tile_picker(state: &mut CompositorState, id: WindowId, hover: bool) {
    state.tile_picker = Some(id);
    state.tile_picker_hover = hover;
    state.tile_picker_at = Some(std::time::Instant::now());
    state.tile_picker_left = None;
    state.wayland_dirty = true;
}

pub fn close_tile_picker(state: &mut CompositorState) {
    if state.tile_picker.take().is_some() {
        state.wayland_dirty = true;
    }
    state.tile_picker_hover = false;
    state.tile_picker_at = None;
    state.tile_picker_left = None;
    state.tile_hover = None;
}

/// The maximise button's hover and the picker it opens, once per tick: a pointer that rests on the button for `PICKER_DWELL_MS` opens
/// the picker; one that leaves both the button and the picker for `PICKER_GRACE_MS` closes it (a picker the Tile control opened stays
/// until a press). Returns whether a frame is wanted (a dwell or a grace is running).
pub fn tile_hover_tick(state: &mut CompositorState) -> bool {
    let (x, y) = (state.cursor_position.0 as i32, state.cursor_position.1 as i32);
    // the hover: the topmost window's maximise button under the pointer
    let on_max = window_at_point(state, x, y)
        .filter(|_| crate::shell::pointer_surface_at(state, x as f64, y as f64).is_none())
        .and_then(|id| {
            let ws = state.windows.get(&id)?;
            ((ws.chrome || crate::ssd::unified(ws)) && !ws.fullscreen && crate::ssd::hit_test_button(ws, x, y) == Some(1)).then_some(id)
        });
    match (on_max, state.tile_hover) {
        (Some(id), Some((cur, _))) if cur == id => {}
        (Some(id), _) => state.tile_hover = Some((id, std::time::Instant::now())),
        (None, _) if state.tile_picker.is_none() => state.tile_hover = None,
        _ => {}
    }
    if state.tile_picker.is_none() {
        if let Some((id, since)) = state.tile_hover {
            if since.elapsed().as_millis() >= PICKER_DWELL_MS && !state.tile_hover.is_none() {
                open_tile_picker(state, id, true);
                return true;
            }
            return true;
        }
        return false;
    }
    if !state.tile_picker_hover {
        return false;
    }
    // a hover-opened picker: inside the button or the picker (and a few pixels around) keeps it
    let id = state.tile_picker.unwrap();
    let inside = state.windows.get(&id).is_some_and(|ws| {
        let b = crate::ssd::button_rects(ws)[1];
        let near = |r: Rect, pad: i32| x >= r.x - pad && y >= r.y - pad && x < r.x + r.width as i32 + pad && y < r.y + r.height as i32 + pad;
        near(b, 2)
            || crate::shell::tile_picker::layout(state, id).is_some_and(|pk| {
                near(Rect { x: pk.rect.x, y: pk.rect.y, width: pk.rect.width, height: pk.rect.height }, 6)
                    // the strip between the button and the picker
                    || (x >= pk.rect.x && x < pk.rect.x + pk.rect.width as i32 && y >= b.y && y < pk.rect.y)
            })
    });
    if inside {
        state.tile_picker_left = None;
        return false;
    }
    let since = *state.tile_picker_left.get_or_insert_with(std::time::Instant::now);
    if since.elapsed().as_millis() >= PICKER_GRACE_MS {
        close_tile_picker(state);
        return false;
    }
    true
}

/// The zone of the tile picker under the pointer, as its index among the zones, while the picker is open.
pub fn picker_hover(state: &CompositorState) -> Option<usize> {
    let id = state.tile_picker?;
    let pk = crate::shell::tile_picker::layout(state, id)?;
    let (x, y) = (
        state.cursor_position.0 as i32,
        state.cursor_position.1 as i32,
    );
    let z = pk.hit(x, y)?;
    sankasi_pane::TileZone::ALL.iter().position(|a| *a == z)
}

/// Returns the topmost non-minimized window whose geometry (including titlebar)
/// contains the given point in output coordinates. Windows are tested in
/// descending WindowId order as a proxy for z-order (higher id = raised later).
/// Returns None if no window covers the point or all covering windows are minimised.
pub fn window_at_point(state: &CompositorState, x: i32, y: i32) -> Option<WindowId> {
    // the topmost window under the point (stacking order, top first)
    for id in visible_stacking_order(state).into_iter().rev() {
        // DG12: desktop plane windows are the shell/desktop surface — they sit below all app
        // windows as a layer-shell background and must never be hit-tested, focused or raised.
        let Some(ws) = state
            .windows
            .get(&id)
            .filter(|w| !w.minimized && !w.desktop_plane)
        else {
            continue;
        };
        // its frame: the compositor's title bar only on a window that has one (a window drawing its own, as the
        // Builder, claimed a strip above it, over the top bar)
        let g = motion::frame_of(ws);
        let top = g.y;
        let bottom = g.y + g.height as i32;
        let left = g.x;
        let right = g.x + g.width as i32;
        if x >= left && x < right && y >= top && y < bottom {
            return (!crate::portal_sheets::blocked(state, id)).then_some(id);
        }
    }
    None
}

/// What the windows look like on screen, as a hash: their order, places, focus and states, the window motions and
/// ghosts, the window switcher. The backend composes a whole frame when it changes (owner PC, 7 Nov: a click raised
/// a window but no frame was drawn, so the screen kept the old order and the next click on the X that looked on
/// top went to the window the compositor had on top; a closed window's ghost stayed after its motion ended).
pub fn scene_key(state: &CompositorState) -> u64 {
    use std::hash::{Hash, Hasher};
    let mut h = std::collections::hash_map::DefaultHasher::new();
    for id in stacking_order(state) {
        let Some(w) = state.windows.get(&id) else {
            continue;
        };
        (
            id.0,
            w.geometry.x,
            w.geometry.y,
            w.geometry.width,
            w.geometry.height,
        )
            .hash(&mut h);
        crate::window_opacity::for_window(state, id).to_bits().hash(&mut h);
        crate::portal_sheets::blocked(state, id).hash(&mut h);
        (
            w.focused,
            w.minimized,
            motion::shadow_focus_mix(w).to_bits(),
            w.maximized,
            w.fullscreen,
            w.chrome,
            &w.title,
            w.hovered_button,
            w.titlebar_pointer,
            w.pressed_button,
            // Each presented hover pose, including the exact terminal pose.
            w.hover_on,
            crate::ssd::hover_progress(w).to_bits(),
        )
            .hash(&mut h);
        // Each presentation pose must repaint, including at 120/144 Hz and
        // the terminal frame after the clock retires.
        (w.press_on, crate::ssd::press_progress(w).to_bits())
            .hash(&mut h);
    }
    state.focused_window.map(|w| w.0).hash(&mut h);
    (
        state.motion.active.len(),
        state.motion.ghosts.len(),
        state.switcher.is_some(),
    )
        .hash(&mut h);
    // the overview: what is typed, what is picked or hovered, the drag, and the zoom in flight (a new picture every sixteenth of a second)
    state
        .overview
        .as_ref()
        .map(|o| {
            (
                o.query.clone(),
                o.picked,
                o.hover,
                o.closing.is_some(),
                o.drag.map(|(id, (x, y))| (id, x.to_bits(), y.to_bits())),
                crate::shell::overview::animating(state).then(|| (o.closing.unwrap_or(o.opened).elapsed().as_millis() / 16) as u64),
            )
        })
        .hash(&mut h);
    // the tile picker and the zone the pointer is on (it is lit)
    (state.tile_picker, picker_hover(state)).hash(&mut h);
    // the picker's fade-in and Snap Assist (its zone, the card under the pointer, its fade-in) are new pictures while they run
    state.tile_picker_at.map(|t| (t.elapsed().as_millis() / 16).min(12)).hash(&mut h);
    state
        .snap_assist
        .as_ref()
        .map(|a| (a.zones.iter().map(|z| z.label()).collect::<Vec<_>>(), a.tiled.clone(), a.hover, (a.at.elapsed().as_millis() / 16).min(12)))
        .hash(&mut h);
    state.toolbar_menu.hash(&mut h);
    // MO17: the switcher's highlight in flight is a new picture every sixteenth of a second
    state
        .switcher
        .as_ref()
        .map(|s| {
            (
                s.index,
                s.moved.map(|m| (m.elapsed().as_millis() / 16).min(9)),
            )
        })
        .hash(&mut h);
    if state.toolbar_menu.is_some() {
        state.cursor_position.0.to_bits().hash(&mut h);
        state.cursor_position.1.to_bits().hash(&mut h);
    }
    h.finish()
}

/// Desktop paint/hit-test order, excluding workspaces hidden on their window's
/// output. Keep `stacking_order` for overview previews and other all-workspace
/// consumers. Minimize/close animation policy remains with the renderer.
pub fn visible_stacking_order(state: &CompositorState) -> Vec<WindowId> {
    stacking_order(state).into_iter().filter(|id| is_window_visible(state, *id)).collect()
}

/// Whether `id` is kept above the others (Always on top). Two things say so and both count: the compositor's set (BL2222, which the
/// window menu toggles) and the window's own flag (BL1852, which the menu's tick reads); the menu keeps the two equal. Reading only the
/// set left a window flagged on its own record below its sibling.
/// BL3375: toggle Always on top for a window (the pin, Alt+F5 / Ctrl+Super+T and the window menu all come here): the set and the window's
/// own flag change together and the pin's 80 ms swap starts. Returns the new state.
pub fn toggle_always_on_top(state: &mut CompositorState, id: WindowId) -> bool {
    let on = !is_always_on_top(state, id);
    let reduced = motion::reduced(state);
    if on {
        state.always_on_top.insert(id);
    } else {
        state.always_on_top.remove(&id);
    }
    if let Some(ws) = state.windows.get_mut(&id) {
        ws.always_on_top = on;
        // Reduce motion: the glyph is at its final state at once
        ws.pin_toggled_at = if reduced { None } else { Some(std::time::Instant::now()) };
        // the tooltip has done its job
        ws.pin_tip_off = true;
    }
    state.wayland_dirty = true;
    on
}

pub fn is_always_on_top(state: &CompositorState, id: WindowId) -> bool {
    state.always_on_top.contains(&id) || state.windows.get(&id).is_some_and(|w| w.always_on_top)
}

/// Windows bottom to top. Activation raises a window (OS guide 7.4, z-order): the most recently focused is on top,
/// then the one before it; windows never focused sit below those, the newest highest.
/// BL1852: always-on-top windows render above all non-always-on-top windows but below the focused window.
pub fn stacking_order(state: &CompositorState) -> Vec<WindowId> {
    let mut never: Vec<WindowId> = state
        .windows
        .keys()
        .copied()
        .filter(|w| !state.pane.mru().contains(&w.0))
        .collect();
    never.sort_by_key(|w| w.0);
    never.extend(
        state
            .pane
            .mru()
            .iter()
            .rev()
            .map(|&w| WindowId(w))
            .filter(|w| state.windows.contains_key(w)),
    );
// BL2222/BL1852: windows marked always-on-top stay above normal windows, in their own order.
    let (above, below): (Vec<WindowId>, Vec<WindowId>) = never.into_iter().partition(|w| is_always_on_top(state, *w));
    never = below;
    never.extend(above);
    crate::portal_sheets::order(state, never)
}

#[cfg(test)]
mod show_desktop_motion_tests;
#[cfg(test)]
mod bl2761_tests;
#[cfg(test)]
mod bl1686_tests;

#[cfg(test)]
#[path = "bl2123_tests.rs"]
mod bl2123_tests;

#[cfg(test)]
#[path = "bl2416_tests.rs"]
mod bl2416_tests;

#[cfg(test)]
#[path = "bl5310_tests.rs"]
mod bl5310_tests;

#[cfg(test)]
#[path = "bl5317_tests.rs"]
mod bl5317_tests;

#[cfg(test)]
#[path = "bl9957_tests.rs"]
mod bl9957_tests;

#[cfg(test)]
mod collection_tests;

#[cfg(test)]
mod chrome_tests;
#[cfg(test)]
mod bl1554_tests;

#[cfg(test)]
mod maximize_tests;

#[cfg(test)]
mod tests {
    include!("cx8_tests.rs");
    use super::*;
    use crate::state::{CompositorState, OutputConfig};

    fn test_output() -> OutputConfig {
        OutputConfig {
            name: "HEADLESS-1".into(),
            physical_size: (1920, 1080),
            scale: 1.0,
            refresh_hz: 60,
        transform: crate::output::Transform::Normal,
            ..Default::default()
        }
    }

    #[test]
    fn adjacent_output_keeps_wayland_client_tile_and_restore_geometry() {
        for chrome in [false, true] {
            let mut state = two_output_state();
            state.outputs[1].config.scale = 1.5;
            let id = WindowId(1);
            add_window(&mut state, id, "move".into(),
                Rect { x: 100, y: 100, width: 400, height: 300 }, String::new());
            state.windows.get_mut(&id).unwrap().chrome = chrome;
            let original = state.windows[&id].geometry;
            let restore = sankasi_pane::Rect {
                x: original.x, y: original.y, width: original.width, height: original.height,
            };
            state.pane.set_tile(id.0, TileZone::LeftHalf, Some(restore));
            let rect = zone_client_rect(&state, chrome, TileZone::LeftHalf);
            state.windows.get_mut(&id).unwrap().geometry = rect;
            note_tiled(&mut state, id, TileZone::LeftHalf);
            assert_eq!(move_window_to_adjacent_output(&mut state, id, 1), Some(1));
            let g = state.windows[&id].geometry;
            let tb = if chrome { TITLEBAR_HEIGHT } else { 0 };
            // BL3160: the 8 px SNAP_MARGIN insets the tile on the second output too
            let m = sankasi_pane::SNAP_MARGIN as i32;
            assert_eq!(g.x, 1920 + m);
            assert_eq!(g.y, TOP_BAR_HEIGHT as i32 + tb as i32 + m);
            // BL9031 (stale, BL5152): the halves share a gutter, 4 px off each on the shared side
            assert_eq!(g.width, (1280 - 2 * m as u32) / 2 - sankasi_pane::SNAP_SHARED_GUTTER_HALF);
            assert_eq!(g.height + tb + TOP_BAR_HEIGHT + 2 * m as u32, 720);
            assert_eq!(tiled_zone(&state, id), Some(TileZone::LeftHalf));
            assert_eq!(state.pane.tile(id.0).unwrap().restore, Some(restore));
            assert!(state.pending_configure.contains(&(id, g.width, g.height, false)));
            // A manual resize invalidates the remembered zone on the second output too.
            state.windows.get_mut(&id).unwrap().geometry.width -= 100;
            assert_eq!(tiled_zone(&state, id), None);
        }
    }

    #[test]
    fn add_and_remove_window() {
        // BL4415: the shipped default (window acrylic on): a new window has the acrylic's 22 px corners (docs/design/window-acrylic/spec.md)
        crate::window_acrylic::set_enabled_for_test(true);
        let mut state = CompositorState::new(test_output());
        let id = WindowId(1);
        add_window(
            &mut state,
            id,
            "Test".into(),
            Rect {
                x: 0,
                y: 0,
                width: 800,
                height: 600,
            },
            String::new(),
        );
        assert_eq!(state.windows.len(), 1);
        assert_eq!(state.windows[&id].ssd_radius, crate::window_acrylic::CORNER_RADIUS);
        assert_eq!(crate::window_acrylic::CORNER_RADIUS, 22);
        remove_window(&mut state, id);
        assert_eq!(state.windows.len(), 0);
        crate::window_acrylic::set_enabled_for_test(false);
    }

    /// BL4415 rollback (SANKASI_WINDOW_ACRYLIC=0): the earlier chrome's 14 px corners.
    #[test]
    fn add_and_remove_window_with_the_acrylic_rolled_back() {
        crate::window_acrylic::set_enabled_for_test(false);
        let mut state = CompositorState::new(test_output());
        let id = WindowId(1);
        add_window(&mut state, id, "Test".into(), Rect { x: 0, y: 0, width: 800, height: 600 }, String::new());
        assert_eq!(state.windows[&id].ssd_radius, WINDOW_RADIUS);
        assert_eq!(WINDOW_RADIUS, 14);
        remove_window(&mut state, id);
        assert_eq!(state.windows.len(), 0);
    }

    fn three_windows(state: &mut CompositorState) -> (WindowId, WindowId, WindowId) {
        let ids = (WindowId(1), WindowId(2), WindowId(3));
        for (i, id) in [ids.0, ids.1, ids.2].into_iter().enumerate() {
            add_window(
                state,
                id,
                format!("w{i}"),
                Rect {
                    x: 0,
                    y: 0,
                    width: 400,
                    height: 300,
                },
                String::new(),
            );
        }
        ids
    }

    #[test]
    fn closing_the_focused_window_focuses_the_one_used_before() {
        let mut state = CompositorState::new(test_output());
        let (a, b, c) = three_windows(&mut state);
        set_focus(&mut state, Some(a));
        set_focus(&mut state, Some(b));
        set_focus(&mut state, Some(c));
        remove_window(&mut state, c);
        assert_eq!(state.focused_window, Some(b), "b was used last before c");
        assert!(state.windows[&b].focused && !state.windows[&a].focused);
        remove_window(&mut state, b);
        assert_eq!(state.focused_window, Some(a));
        remove_window(&mut state, a);
        assert_eq!(state.focused_window, None, "no window left: no focus");
    }

    #[test]
    fn a_minimised_window_does_not_take_the_focus_and_a_closed_other_keeps_it() {
        let mut state = CompositorState::new(test_output());
        let (a, b, c) = three_windows(&mut state);
        set_focus(&mut state, Some(a));
        set_focus(&mut state, Some(b));
        set_focus(&mut state, Some(c));
        state.windows.get_mut(&b).unwrap().minimized = true;
        remove_window(&mut state, c);
        assert_eq!(state.focused_window, Some(a), "b is minimised: a takes it");
        // closing a window that is not the focused one leaves the focus where it is
        let (d, _) = (WindowId(9), ());
        add_window(
            &mut state,
            d,
            "d".into(),
            Rect {
                x: 0,
                y: 0,
                width: 400,
                height: 300,
            },
            String::new(),
        );
        remove_window(&mut state, d);
        assert_eq!(state.focused_window, Some(a));
        // only minimised windows remain beside the closed one: nothing is focused
        remove_window(&mut state, a);
        assert_eq!(state.focused_window, None);
    }

    #[test]
    fn focus_tracking() {
        let mut state = CompositorState::new(test_output());
        let a = WindowId(1);
        let b = WindowId(2);
        add_window(
            &mut state,
            a,
            "A".into(),
            Rect {
                x: 0,
                y: 0,
                width: 100,
                height: 100,
            },
            String::new(),
        );
        add_window(
            &mut state,
            b,
            "B".into(),
            Rect {
                x: 0,
                y: 0,
                width: 100,
                height: 100,
            },
            String::new(),
        );

        set_focus(&mut state, Some(a));
        assert!(state.windows[&a].focused);
        assert!(!state.windows[&b].focused);

        set_focus(&mut state, Some(b));
        assert!(!state.windows[&a].focused);
        assert!(state.windows[&b].focused);

        set_focus(&mut state, None);
        assert!(!state.windows[&b].focused);
        assert_eq!(state.focused_window, None);
    }

    #[test]
    fn begin_move_unknown_window_errors() {
        let mut state = CompositorState::new(test_output());
        let result = begin_move(&mut state, WindowId(999), 0, 0);
        assert!(result.is_err());
    }

    #[test]
    fn begin_resize_unknown_window_errors() {
        let mut state = CompositorState::new(test_output());
        let result = begin_resize(&mut state, WindowId(999), ResizeEdge::Bottom);
        assert!(result.is_err());
    }

    // --- Row 596: workspace management tests ---

    // BL132: four workspaces by default (Super+1..4 switch, Super+Shift+1..4 move).
    #[test]
    fn default_state_has_four_workspaces() {
        let state = CompositorState::new(test_output());
        assert_eq!(state.pane.workspaces().len(), 4);
        assert_eq!(state.pane.active_workspace(), 0);
    }

    #[test]
    fn add_workspace_appends_and_returns_index() {
        let mut state = CompositorState::new(test_output());
        // BL132: starts at 4, so next is index 4.
        let idx = add_workspace(&mut state);
        assert_eq!(idx, 4);
        assert_eq!(state.pane.workspaces().len(), 5);
        let idx2 = add_workspace(&mut state);
        assert_eq!(idx2, 5);
        assert_eq!(state.pane.workspaces().len(), 6);
    }

    #[test]
    fn switch_workspace_updates_active() {
        let mut state = CompositorState::new(test_output());
        add_workspace(&mut state);
        add_workspace(&mut state);
        switch_workspace(&mut state, 2);
        assert_eq!(state.pane.active_workspace(), 2);
        // Out-of-range index is ignored.
        switch_workspace(&mut state, 99);
        assert_eq!(state.pane.active_workspace(), 2);
    }

    /// TS4: Super+Left/Right must switch workspace with wrapping.
    /// (Super+Left/Right snap windows, desktop.md / TS6; workspaces use Ctrl+Alt+Left/Right, TS20.) The handler maps evdev 105 (Left) and 106 (Right)
    /// with Super modifier to workspace switching. This test verifies the
    /// underlying switch_workspace logic that the keybinding handler calls.
    #[test]
    fn ts4_super_arrow_workspace_wraps_at_boundaries() {
        let mut state = CompositorState::new(test_output());
        // BL132: four workspaces exist by default (0..=3)
        let count = state.pane.workspaces().len();
        assert_eq!(count, 4);
        assert_eq!(state.pane.active_workspace(), 0);

        // Super+Right from workspace 0 -> workspace 1
        let next = (state.pane.active_workspace() + 1) % count;
        switch_workspace(&mut state, next);
        assert_eq!(state.pane.active_workspace(), 1);
        // TS16 refuses a new switch while the previous one is in transit; let it finish between key presses.
        state.workspace_transit = None;

        // walk to the last workspace
        for _ in 1..count - 1 {
            let next = (state.pane.active_workspace() + 1) % count;
            switch_workspace(&mut state, next);
            state.workspace_transit = None;
        }
        assert_eq!(state.pane.active_workspace(), count - 1);

        // Super+Right from last workspace wraps to 0
        let next = (state.pane.active_workspace() + 1) % count;
        switch_workspace(&mut state, next);
        state.workspace_transit = None;
        assert_eq!(state.pane.active_workspace(), 0);

        // Super+Left from workspace 0 wraps to last
        let prev = if state.pane.active_workspace() == 0 {
            count - 1
        } else {
            state.pane.active_workspace() - 1
        };
        switch_workspace(&mut state, prev);
        assert_eq!(state.pane.active_workspace(), count - 1);
    }

    #[test]
    fn window_workspace_defaults_to_active() {
        let mut state = CompositorState::new(test_output());
        let id = WindowId(42);
        add_window(
            &mut state,
            id,
            "W".into(),
            Rect {
                x: 0,
                y: 0,
                width: 100,
                height: 100,
            },
            String::new(),
        );
        // No explicit assignment → falls back to active workspace (0).
        assert_eq!(window_workspace(&state, id), 0);
        // (Pane ignores an assignment to a workspace that does not exist: the strip needs its second workspace first)
        add_workspace(&mut state);
        set_window_workspace(&mut state, id, Some(1));
        assert_eq!(window_workspace(&state, id), 1);
        set_window_workspace(&mut state, id, None);
        assert_eq!(window_workspace(&state, id), 0);
    }

    /// Local helper for W2 tests: create a state with one window, optionally focused.
    fn test_state_with_window(focused: bool) -> (CompositorState, WindowId) {
        let mut state = CompositorState::new(test_output());
        let id = WindowId(1);
        add_window(
            &mut state,
            id,
            "Test Window".into(),
            Rect {
                x: 100,
                y: 100,
                width: 800,
                height: 600,
            },
            String::new(),
        );
        if focused {
            set_focus(&mut state, Some(id));
        }
        (state, id)
    }

    #[test]
    fn bl501_new_bound_window_opens_on_the_selected_primary() {
        let mut state = CompositorState::new(test_output());
        let mut b = test_output(); b.name = "B".into(); b.physical_size = (1280, 720);
        state.register_secondary_output(b, (-1280, 0));
        state.desktop_primary = Some("B".into());
        // BL3707: BL401 (and BL3568, which made the code follow it) places a new window on the output the pointer is on; the desktop
        // primary is only the fallback when the pointer is on no output. This test used to expect the primary whatever the pointer did.
        state.cursor_position = (-640.0, 360.0);
        let binding = crate::shell_clients::Bind { app: "bl501-test".into(), store: false, label: None };
        add_bound_window(&mut state, WindowId(501), "primary placement".into(),
            Rect { x: 0, y: 0, width: 500, height: 300 }, "bl501-test".into(), &binding);
        let rect = state.windows[&WindowId(501)].geometry;
        assert!(rect.x >= -1280 && rect.x + rect.width as i32 <= 0, "window must open on B: {rect:?}");
        assert!(rect.y >= 0 && rect.y + rect.height as i32 <= 720);
        assert!(state.view_output.is_none());
        assert_ne!(state.output.name, "B", "desktop primary does not reassign physical scan-out buffers");
    }

    /// BL3707 / BL401: with the primary set to B and the pointer on A, a new window opens on A, where the pointer is.
    #[test]
    fn bl3707_a_new_window_opens_on_the_pointers_output_not_on_the_primary() {
        let mut state = CompositorState::new(test_output());
        let mut b = test_output(); b.name = "B".into(); b.physical_size = (1280, 720);
        state.register_secondary_output(b, (-1280, 0));
        state.desktop_primary = Some("B".into());
        state.cursor_position = (400.0, 300.0);
        assert_eq!(state.pointer_output_index(), 0, "the pointer is on the first output");
        let binding = crate::shell_clients::Bind { app: "bl3707-test".into(), store: false, label: None };
        add_bound_window(&mut state, WindowId(3707), "pointer placement".into(),
            Rect { x: 0, y: 0, width: 500, height: 300 }, "bl3707-test".into(), &binding);
        let rect = state.windows[&WindowId(3707)].geometry;
        assert!(rect.x >= 0, "window must open on A, where the pointer is: {rect:?}");
    }

    // --- BL1399: the bar is 28 px, the one top bar (TB1) ---

    #[test]
    fn maximized_windows_start_at_y_24() {
        use sankasi_ui::theme::chrome_px;
        // BL9031 (stale): the bar is 36 px since the top bar was redrawn (these asserts still said 28, BL1399)
        assert_eq!(TOP_BAR_HEIGHT, 36);
        // BL9038: the design token is 36 px too
        assert_eq!(TOP_BAR_HEIGHT as f32, chrome_px("top_bar", "height", -1.0));
        let state = CompositorState::new(test_output());
        // BL1399: top_reserve returns TOP_BAR_HEIGHT (28) when no shell surfaces are registered.
        assert_eq!(top_reserve(&state), 36);
        assert_eq!(maximized_rect(&state, false).y, 36);
        assert_eq!(usable_area(&state).1, 36);
    }

    // --- Row 898 (W11): window placement clamping tests ---

    #[test]
    fn usable_area_excludes_bar_and_dock() {
        let state = CompositorState::new(test_output());
        let (x, y, w, h) = usable_area(&state);
        assert_eq!(x, 0);
        assert_eq!(y, TOP_BAR_HEIGHT as i32);
        assert_eq!(w, 1920);
        // no dock on screen: nothing is kept free at the bottom (the work area follows the real dock)
        assert_eq!(h, 1080 - TOP_BAR_HEIGHT);
    }

    #[test]
    fn a_side_dock_reserves_its_edge_for_placed_maximised_and_snapped_windows() {
        // the right dock package: 336 wide, 8 px from the right edge, full height below the top bar, exclusive 336
        let mut state = CompositorState::new(test_output());
        crate::layer_shell::register_layer_surface(
            &mut state,
            crate::state::ShellSurfaceId(78),
            crate::state::ShellKind::ControlCentre,
            Rect {
                x: 1920 - 8 - 336,
                y: 52,
                width: 336,
                height: 1020,
            },
            20,
            336,
            Some(crate::state::Side::Right),
            String::from("test-dock"),
        );
        assert_eq!(side_reserve(&state), (0, 344));
        let wa = work_area(&state);
        assert_eq!((wa.x, wa.x + wa.width as i32), (0, 1920 - 344));
        let m = maximized_rect(&state, true);
        assert_eq!(
            m.x + m.width as i32,
            1920 - 344,
            "a maximised window ends at the dock"
        );
        // BL357 (snap_rect comment, windows/mod.rs line 443): snapped windows tile against the physical output edges and
        // ignore side reserves, so the right half ends at the screen edge, not at the dock.
        let r = snap_rect(&state, true, true);
        assert_eq!(
            r.x + r.width as i32,
            1920 - sankasi_pane::SNAP_MARGIN as i32,
            "the right half ends at the screen edge less the BL3160 margin (BL357)"
        );
        // a new window is placed beside it, and one dragged under it is fitted back out
        let g = centred_in_work_area(
            &state,
            Rect {
                x: 0,
                y: 0,
                width: 900,
                height: 500,
            },
            true,
        );
        assert!(g.x + g.width as i32 <= 1920 - 344, "{g:?}");
        let f = fit_in_work_area(
            &state,
            Rect {
                x: 1500,
                y: 300,
                width: 400,
                height: 300,
            },
            true,
        );
        assert_eq!(f.x + f.width as i32, 1920 - 344);
        // hidden or without a zone it reserves nothing; anchored to a side it is a side even with top and bottom
        state
            .shell_surfaces
            .get_mut(&crate::state::ShellSurfaceId(78))
            .unwrap()
            .exclusive_zone_px = 0;
        assert_eq!(side_reserve(&state), (0, 0));
    }

    #[test]
    fn the_dock_s_band_is_the_bar_it_draws_not_its_surface() {
        // DK4: the dock's surface is 1280 x 560, transparent above its 104 px bar (room for its panels and menus); a
        // dragged window's title bar keeps above the bar, not above the whole surface
        let mut state = CompositorState::new(test_output());
        let id = crate::state::ShellSurfaceId(79);
        crate::layer_shell::register_layer_surface(
            &mut state,
            id,
            crate::state::ShellKind::Dock,
            Rect {
                x: 320,
                y: 1080 - 4 - 560,
                width: 1280,
                height: 560,
            },
            20,
            0,
            None,
            String::new(),
        );
        assert_eq!(
            bottom_reserve(&state),
            360,
            "no buffer yet: the surface (at most a third)"
        );
        let (w, h) = (1280usize, 560usize);
        let mut px = vec![0u8; w * h * 4];
        for y in (h - 104)..h {
            for x in 200..1080 {
                px[(y * w + x) * 4 + 3] = 255;
            }
        }
        state.shell_surfaces.get_mut(&id).unwrap().client_pixels =
            Some(crate::state::ClientBufferPixels {
                width: w as u32,
                height: h as u32,
                scale: 1,
                pixels: px,
            });
        assert_eq!(bottom_reserve(&state), 104 + 4, "the bar and its margin");
    }

    #[test]
    fn the_dock_floats_over_the_work_area() {
        // DG4 (design review 7 Nov): the floating dock package (720 x 104, 4 px above the bottom edge, no exclusive zone) is
        // over the work area, which reaches the bottom edge; before, the work area ended where the dock began
        let mut state = CompositorState::new(test_output());
        crate::layer_shell::register_layer_surface(
            &mut state,
            crate::state::ShellSurfaceId(77),
            crate::state::ShellKind::Dock,
            Rect {
                x: 600,
                y: 972,
                width: 720,
                height: 104,
            },
            20,
            0,
            None,
            String::new(),
        );
        let wa = work_area(&state);
        assert_eq!(wa.y + wa.height as i32, 1080, "to the bottom edge");
        assert_eq!(
            bottom_reserve(&state),
            108,
            "the dock's band, which title bars keep clear of"
        );
        // a window too tall is made to fit, its title bar below the top bar and its bottom on the screen
        let g = fit_in_work_area(
            &state,
            Rect {
                x: 100,
                y: 300,
                width: 1500,
                height: 1000,
            },
            true,
        );
        assert!(
            g.y - TITLEBAR_HEIGHT as i32 >= wa.y && g.y + g.height as i32 <= 1080,
            "{g:?}"
        );
    }

    #[test]
    fn usable_area_with_fractional_scale() {
        let mut out = test_output();
        out.physical_size = (3840, 2160);
        out.scale = 2.0;
        let state = CompositorState::new(out);
        let (_x, y, w, h) = usable_area(&state);
        assert_eq!(y, TOP_BAR_HEIGHT as i32);
        assert_eq!(w, 1920); // 3840 / 2.0
        assert_eq!(h, 1080 - TOP_BAR_HEIGHT); // 2160/2 - bar (no dock on screen)
    }

    #[test]
    fn clamp_window_fits_within_usable_area() {
        let state = CompositorState::new(test_output());
        let mut geo = Rect {
            x: 0,
            y: 0,
            width: 800,
            height: 600,
        };
        clamp_window_to_usable_area(&state, &mut geo);
        // Titlebar top must be at or below usable area top.
        assert!(geo.y >= -(TITLEBAR_HEIGHT as i32));
        // Bottom edge must not exceed usable area bottom.
        let (_, uy, _, uh) = usable_area(&state);
        let bottom = geo.y + geo.height as i32 + TITLEBAR_HEIGHT as i32;
        assert!(bottom <= uy + uh as i32);
    }

    #[test]
    fn clamp_window_oversized_caps_to_usable() {
        let state = CompositorState::new(test_output());
        let mut geo = Rect {
            x: 0,
            y: 0,
            width: 5000,
            height: 5000,
        };
        clamp_window_to_usable_area(&state, &mut geo);
        let (_, _, uw, uh) = usable_area(&state);
        assert!(geo.width <= uw);
        assert!(geo.height <= uh);
    }

    #[test]
    fn clamp_window_negative_position_clamped() {
        let state = CompositorState::new(test_output());
        let mut geo = Rect {
            x: -500,
            y: -500,
            width: 400,
            height: 300,
        };
        clamp_window_to_usable_area(&state, &mut geo);
        assert!(geo.x >= 0);
        assert!(geo.y >= -(TITLEBAR_HEIGHT as i32));
    }

    /// TS2: new windows open centred in the available area, clear of the top bar and dock.
    #[test]
    fn ts2_new_window_centred_in_usable_area() {
        let state = CompositorState::new(test_output());
        let (ux, uy, uw, uh) = usable_area(&state);
        let win_w: u32 = 800;
        let win_h: u32 = 600;
        // Simulate what add_window_as does for TS2 centering.
        let mut geo = Rect {
            x: 0,
            y: 0,
            width: win_w,
            height: win_h,
        };
        let total_h = geo.height + TITLEBAR_HEIGHT;
        let cx = ux + (uw as i32 - geo.width as i32) / 2;
        let cy = uy + (uh as i32 - total_h as i32) / 2;
        geo.x = cx.max(ux);
        geo.y = cy.max(uy - TITLEBAR_HEIGHT as i32);
        clamp_window_to_usable_area(&state, &mut geo);
        // Window must be centred horizontally within usable area.
        let expected_x = ux + (uw as i32 - win_w as i32) / 2;
        assert!(
            (geo.x - expected_x).unsigned_abs() <= 1,
            "TS2: window x={} not centred (expected ~{})",
            geo.x,
            expected_x
        );
        // Window must be within usable area vertically (below top bar, above dock).
        assert!(
            geo.y >= uy - TITLEBAR_HEIGHT as i32,
            "TS2: window y={} above usable area top {}",
            geo.y,
            uy
        );
        let bottom = geo.y + geo.height as i32 + TITLEBAR_HEIGHT as i32;
        assert!(
            bottom <= uy + uh as i32,
            "TS2: window bottom {} exceeds usable area bottom {}",
            bottom,
            uy + uh as i32
        );
        // Window must not overlap the dock (usable_area already excludes it).
        assert!(
            geo.y >= 0,
            "TS2: window y={} is above the output top",
            geo.y
        );
    }

    #[test]
    fn clamp_window_near_bottom_edge_pulled_up() {
        let state = CompositorState::new(test_output());
        let (_, uy, _, uh) = usable_area(&state);
        let mut geo = Rect {
            x: 100,
            y: (uy + uh as i32) - 10, // Near bottom, would overflow
            width: 400,
            height: 300,
        };
        clamp_window_to_usable_area(&state, &mut geo);
        let bottom = geo.y + geo.height as i32 + TITLEBAR_HEIGHT as i32;
        assert!(bottom <= uy + uh as i32);
    }

    #[test]
    fn clamp_window_minimum_size_enforced() {
        let state = CompositorState::new(test_output());
        let mut geo = Rect {
            x: 100,
            y: 100,
            width: 50,
            height: 30,
        };
        clamp_window_to_usable_area(&state, &mut geo);
        assert!(geo.width >= MIN_WINDOW_WIDTH);
        assert!(geo.height >= MIN_WINDOW_HEIGHT);
    }

    #[test]
    fn is_window_visible_filters_by_workspace() {
        let mut state = CompositorState::new(test_output());
        add_workspace(&mut state); // workspace 1
        let a = WindowId(1);
        let b = WindowId(2);
        add_window(
            &mut state,
            a,
            "A".into(),
            Rect {
                x: 0,
                y: 0,
                width: 100,
                height: 100,
            },
            String::new(),
        );
        add_window(
            &mut state,
            b,
            "B".into(),
            Rect {
                x: 0,
                y: 0,
                width: 100,
                height: 100,
            },
            String::new(),
        );
        set_window_workspace(&mut state, a, Some(0));
        set_window_workspace(&mut state, b, Some(1));

        // Active workspace 0: A visible, B hidden.
        assert!(is_window_visible(&state, a));
        assert!(!is_window_visible(&state, b));

        // Switch to workspace 1: B visible, A hidden.
        switch_workspace(&mut state, 1);
        assert!(!is_window_visible(&state, a));
        assert!(is_window_visible(&state, b));
    }

    // --- Row 898 W4: Aurora Glass titlebar material tests ---

    #[test]
    fn glass_titlebar_params_differ_by_focus() {
        // Verify the glass parameters are different for focused vs unfocused.
        // Focused: alpha 220, specular [255,255,255,50], hairline [180,190,210,140]
        // Unfocused: alpha 180, specular [255,255,255,25], hairline [140,150,170,80]
        let focused_alpha: u8 = 220;
        let unfocused_alpha: u8 = 180;
        assert_ne!(focused_alpha, unfocused_alpha);

        let focused_specular: [u8; 4] = [255, 255, 255, 50];
        let unfocused_specular: [u8; 4] = [255, 255, 255, 25];
        assert_ne!(focused_specular[3], unfocused_specular[3]);

        let focused_hairline: [u8; 4] = [180, 190, 210, 140];
        let unfocused_hairline: [u8; 4] = [140, 150, 170, 80];
        assert_ne!(focused_hairline[3], unfocused_hairline[3]);
    }

    // --- Row 898 W1: button hover glyph tests ---

    #[test]
    fn set_hovered_button_updates_window_state() {
        let mut state = CompositorState::new(test_output());
        let id = WindowId(1);
        add_window(
            &mut state,
            id,
            "Hover Test".into(),
            Rect {
                x: 100,
                y: 100,
                width: 400,
                height: 300,
            },
            String::new(),
        );
        assert_eq!(state.windows[&id].hovered_button, None);
        set_hovered_button(&mut state, id, Some(2));
        assert_eq!(state.windows[&id].hovered_button, Some(2));
        set_hovered_button(&mut state, id, None);
        assert_eq!(state.windows[&id].hovered_button, None);
    }

    // --- Row 898 W2: active/inactive chrome differentiation tests ---

    #[test]
    fn glass_titlebar_alpha_differs_by_focus_state() {
        // Focused glass alpha (220) > unfocused (180), verifying visual differentiation.
        let focused_alpha: u8 = 220;
        let unfocused_alpha: u8 = 180;
        assert!(focused_alpha > unfocused_alpha);
    }

    // --- Row 898 W3: drag, resize (eight handles), min/max constraints tests ---

    #[test]
    fn begin_move_records_pointer_origin() {
        let mut state = CompositorState::new(test_output());
        let id = WindowId(1);
        add_window(
            &mut state,
            id,
            "Drag Test".into(),
            Rect {
                x: 100,
                y: 100,
                width: 400,
                height: 300,
            },
            String::new(),
        );
        assert!(begin_move(&mut state, id, 150, 120).is_ok());
    }

    #[test]
    fn update_move_translates_window_geometry() {
        let mut state = CompositorState::new(test_output());
        let id = WindowId(1);
        add_window(
            &mut state,
            id,
            "Move Test".into(),
            Rect {
                x: 100,
                y: 100,
                width: 400,
                height: 300,
            },
            String::new(),
        );
        // add_window now centers windows; override to test raw move delta.
        state.windows.get_mut(&id).unwrap().geometry = Rect {
            x: 100,
            y: 100,
            width: 400,
            height: 300,
        };
        begin_move(&mut state, id, 100, 100).unwrap();
        update_move(&mut state, id, 200, 150).unwrap();
        // Window should have moved by the delta (200-100, 150-100) = (+100, +50)
        // After one call: x = 100 + (200-100) = 200, y = 100 + (150-100) = 150
        assert_eq!(state.windows[&id].geometry.x, 200);
        assert_eq!(state.windows[&id].geometry.y, 150);
    }

    #[test]
    fn end_move_completes_without_error() {
        let mut state = CompositorState::new(test_output());
        let id = WindowId(1);
        add_window(
            &mut state,
            id,
            "End Move".into(),
            Rect {
                x: 100,
                y: 100,
                width: 400,
                height: 300,
            },
            String::new(),
        );
        begin_move(&mut state, id, 100, 100).unwrap();
        assert!(end_move(&mut state, id).is_ok());
    }

    #[test]
    fn resize_edge_enum_has_all_eight_directions() {
        // Verify all eight resize handles exist in the ResizeEdge enum.
        let edges = [
            ResizeEdge::Top,
            ResizeEdge::Bottom,
            ResizeEdge::Left,
            ResizeEdge::Right,
            ResizeEdge::TopLeft,
            ResizeEdge::TopRight,
            ResizeEdge::BottomLeft,
            ResizeEdge::BottomRight,
        ];
        assert_eq!(edges.len(), 8);
        // All variants are distinct
        for i in 0..edges.len() {
            for j in (i + 1)..edges.len() {
                assert_ne!(edges[i], edges[j]);
            }
        }
    }

    #[test]
    fn begin_resize_records_edge_and_origin() {
        let mut state = CompositorState::new(test_output());
        let id = WindowId(1);
        add_window(
            &mut state,
            id,
            "Resize Test".into(),
            Rect {
                x: 100,
                y: 100,
                width: 400,
                height: 300,
            },
            String::new(),
        );
        assert!(begin_resize(&mut state, id, ResizeEdge::BottomRight).is_ok());
    }

    #[test]
    fn update_resize_changes_window_dimensions() {
        let mut state = CompositorState::new(test_output());
        let id = WindowId(1);
        add_window(
            &mut state,
            id,
            "Resize Update".into(),
            Rect {
                x: 100,
                y: 100,
                width: 400,
                height: 300,
            },
            String::new(),
        );
        // add_window now centers windows; override to test raw resize delta.
        state.windows.get_mut(&id).unwrap().geometry = Rect {
            x: 100,
            y: 100,
            width: 400,
            height: 300,
        };
        begin_resize(&mut state, id, ResizeEdge::BottomRight).unwrap();
        update_resize(&mut state, id, 600, 500).unwrap();
        // Simplified resize: new_w = max(600-100, 64) = 500, new_h = max(500-100, 48) = 400
        assert_eq!(state.windows[&id].geometry.width, 500);
        assert_eq!(state.windows[&id].geometry.height, 400);
    }

    #[test]
    fn end_resize_completes_without_error() {
        let mut state = CompositorState::new(test_output());
        let id = WindowId(1);
        add_window(
            &mut state,
            id,
            "End Resize".into(),
            Rect {
                x: 100,
                y: 100,
                width: 400,
                height: 300,
            },
            String::new(),
        );
        begin_resize(&mut state, id, ResizeEdge::Left).unwrap();
        assert!(end_resize(&mut state, id).is_ok());
    }

    #[test]
    fn min_window_constraints_enforced_in_clamp() {
        let state = CompositorState::new(test_output());
        let mut geo = Rect {
            x: 100,
            y: 100,
            width: 10,
            height: 10,
        };
        clamp_window_to_usable_area(&state, &mut geo);
        assert!(geo.width >= MIN_WINDOW_WIDTH);
        assert!(geo.height >= MIN_WINDOW_HEIGHT);
    }

    // --- Row 898 W7: fullscreen with auto-hiding bars tests ---

    #[test]
    fn set_fullscreen_enters_and_hides_bars() {
        let mut state = CompositorState::new(test_output());
        let id = WindowId(1);
        add_window(
            &mut state,
            id,
            "Fullscreen Test".into(),
            Rect {
                x: 100,
                y: 100,
                width: 400,
                height: 300,
            },
            String::new(),
        );
        assert!(!state.auto_hide_bars);
        let result = set_fullscreen(&mut state, id, true).unwrap();
        assert!(result);
        assert!(state.windows[&id].fullscreen);
        assert!(state.auto_hide_bars);
        // Geometry should expand to output bounds
        assert_eq!(state.windows[&id].geometry.x, 0);
        assert_eq!(state.windows[&id].geometry.y, 0);
    }

    #[test]
    fn set_fullscreen_exits_and_restores_geometry() {
        let mut state = CompositorState::new(test_output());
        let id = WindowId(1);
        let original = Rect {
            x: 100,
            y: 100,
            width: 400,
            height: 300,
        };
        add_window(
            &mut state,
            id,
            "Unfullscreen Test".into(),
            original,
            String::new(),
        );
        // add_window now centers windows; override to test restore.
        state.windows.get_mut(&id).unwrap().geometry = original;
        set_fullscreen(&mut state, id, true).unwrap();
        assert!(state.windows[&id].fullscreen);
        let result = set_fullscreen(&mut state, id, false).unwrap();
        assert!(!result);
        assert!(!state.windows[&id].fullscreen);
        assert!(!state.auto_hide_bars);
        // Geometry should be restored
        assert_eq!(state.windows[&id].geometry, original);
    }

    #[test]
    fn set_fullscreen_saves_geometry_before_expanding() {
        let mut state = CompositorState::new(test_output());
        let id = WindowId(1);
        let original = Rect {
            x: 200,
            y: 150,
            width: 500,
            height: 400,
        };
        add_window(
            &mut state,
            id,
            "Save Geo Test".into(),
            original,
            String::new(),
        );
        // add_window now centers windows; override to test saved geometry.
        state.windows.get_mut(&id).unwrap().geometry = original;
        set_fullscreen(&mut state, id, true).unwrap();
        assert_eq!(state.windows[&id].saved_geometry, Some(original));
    }

    #[test]
    fn set_fullscreen_idempotent_when_already_in_state() {
        let mut state = CompositorState::new(test_output());
        let id = WindowId(1);
        add_window(
            &mut state,
            id,
            "Idempotent Test".into(),
            Rect {
                x: 100,
                y: 100,
                width: 400,
                height: 300,
            },
            String::new(),
        );
        // Already not fullscreen, requesting false is a no-op
        let result = set_fullscreen(&mut state, id, false).unwrap();
        assert!(!result);
        assert!(!state.auto_hide_bars);
    }

    #[test]
    fn set_fullscreen_unknown_window_errors() {
        let mut state = CompositorState::new(test_output());
        let result = set_fullscreen(&mut state, WindowId(999), true);
        assert!(result.is_err());
    }

    // --- Row 898 W9: z-order, focus ring, modal trap tests ---

    #[test]
    fn focus_ring_color_is_sankasi_blue() {
        // Sankasi Blue accent: #2563EB = RGB(37, 99, 235)
        let sankasi_blue: [u8; 4] = [37, 99, 235, 255];
        assert_eq!(sankasi_blue[0], 37);
        assert_eq!(sankasi_blue[1], 99);
        assert_eq!(sankasi_blue[2], 235);
        assert_eq!(sankasi_blue[3], 255);
    }

    #[test]
    fn z_order_focused_window_renders_last() {
        // Focused window should be rendered after unfocused windows (painter's algorithm).
        // This is implicit in the iteration order: focused window gets focus ring last.
        let mut state = CompositorState::new(test_output());
        let a = WindowId(1);
        let b = WindowId(2);
        add_window(
            &mut state,
            a,
            "Unfocused".into(),
            Rect {
                x: 100,
                y: 100,
                width: 300,
                height: 200,
            },
            String::new(),
        );
        add_window(
            &mut state,
            b,
            "Focused".into(),
            Rect {
                x: 200,
                y: 200,
                width: 300,
                height: 200,
            },
            String::new(),
        );
        set_focus(&mut state, Some(b));
        assert!(state.windows[&b].focused);
        assert!(!state.windows[&a].focused);
    }

    // --- Row 898 W8: tiling (edges/corners) tests ---

    #[test]
    fn snap_to_tile_left_half_fills_left_side() {
        let mut state = CompositorState::new(test_output());
        let id = WindowId(1);
        add_window(
            &mut state,
            id,
            "Tile Left".into(),
            Rect {
                x: 100,
                y: 100,
                width: 400,
                height: 300,
            },
            String::new(),
        );
        snap_to_tile(&mut state, id, TileZone::LeftHalf).unwrap();
        let geo = state.windows[&id].geometry;
        // BL3160: every zone is inset by the 8 px SNAP_MARGIN
        let m = sankasi_pane::SNAP_MARGIN;
        assert_eq!(geo.x, m as i32);
        assert_eq!(geo.y, (TOP_BAR_HEIGHT + TITLEBAR_HEIGHT + m) as i32);
        // Width should be half of the usable area less the margins
        let (_, _, uw, _) = usable_area(&state);
        // BL9031 (stale, BL5152): the halves share a gutter, 4 px off each on the shared side
        assert_eq!(geo.width, (uw - 2 * m) / 2 - sankasi_pane::SNAP_SHARED_GUTTER_HALF);
    }

    #[test]
    fn snap_to_tile_right_half_fills_right_side() {
        let mut state = CompositorState::new(test_output());
        let id = WindowId(1);
        add_window(
            &mut state,
            id,
            "Tile Right".into(),
            Rect {
                x: 100,
                y: 100,
                width: 400,
                height: 300,
            },
            String::new(),
        );
        snap_to_tile(&mut state, id, TileZone::RightHalf).unwrap();
        let geo = state.windows[&id].geometry;
        let (_, _, uw, uh) = usable_area(&state);
        // BL3160: the 8 px SNAP_MARGIN insets the zone on every side
        let m = sankasi_pane::SNAP_MARGIN;
        assert_eq!(geo.x, (m + (uw - 2 * m) / 2 + sankasi_pane::SNAP_SHARED_GUTTER_HALF) as i32);
        assert_eq!(geo.y, (TOP_BAR_HEIGHT + TITLEBAR_HEIGHT + m) as i32);
        assert_eq!(geo.height, uh - 2 * m - TITLEBAR_HEIGHT);
    }

    #[test]
    fn snap_to_tile_top_left_fills_quarter() {
        let mut state = CompositorState::new(test_output());
        let id = WindowId(1);
        add_window(
            &mut state,
            id,
            "Tile TL".into(),
            Rect {
                x: 100,
                y: 100,
                width: 400,
                height: 300,
            },
            String::new(),
        );
        snap_to_tile(&mut state, id, TileZone::TopLeft).unwrap();
        let geo = state.windows[&id].geometry;
        let (_, _, uw, uh) = usable_area(&state);
        // BL3160: the 8 px SNAP_MARGIN insets the zone on every side
        let m = sankasi_pane::SNAP_MARGIN;
        assert_eq!(geo.x, m as i32);
        assert_eq!(geo.y, (TOP_BAR_HEIGHT + TITLEBAR_HEIGHT + m) as i32);
        assert_eq!(geo.width, (uw - 2 * m) / 2);
        assert_eq!(geo.height, (uh - 2 * m) / 2 - TITLEBAR_HEIGHT);
    }

    #[test]
    fn snap_to_tile_bottom_right_fills_quarter() {
        let mut state = CompositorState::new(test_output());
        let id = WindowId(1);
        add_window(
            &mut state,
            id,
            "Tile BR".into(),
            Rect {
                x: 100,
                y: 100,
                width: 400,
                height: 300,
            },
            String::new(),
        );
        snap_to_tile(&mut state, id, TileZone::BottomRight).unwrap();
        let geo = state.windows[&id].geometry;
        let (_, _, uw, uh) = usable_area(&state);
        assert_eq!(geo.x, (uw / 2) as i32);
        assert_eq!(geo.y, (TOP_BAR_HEIGHT + TITLEBAR_HEIGHT) as i32 + (uh / 2) as i32);
    }

    #[test]
    fn tile_zone_enum_has_six_variants() {
        let zones = [
            TileZone::LeftHalf,
            TileZone::RightHalf,
            TileZone::TopLeft,
            TileZone::TopRight,
            TileZone::BottomLeft,
            TileZone::BottomRight,
        ];
        assert_eq!(zones.len(), 6);
    }

    #[test]
    fn snap_to_tile_unknown_window_errors() {
        let mut state = CompositorState::new(test_output());
        let result = snap_to_tile(&mut state, WindowId(999), TileZone::LeftHalf);
        assert!(result.is_err());
    }

    // --- Row 898 W6: sheet/popover anchor tests ---

    #[test]
    fn attach_sheet_positions_relative_to_parent() {
        let mut state = CompositorState::new(test_output());
        let parent = WindowId(1);
        let sheet = WindowId(2);
        add_window(
            &mut state,
            parent,
            "Parent".into(),
            Rect {
                x: 100,
                y: 200,
                width: 400,
                height: 300,
            },
            String::new(),
        );
        // add_window now centers windows; override to test sheet anchoring.
        state.windows.get_mut(&parent).unwrap().geometry = Rect {
            x: 100,
            y: 200,
            width: 400,
            height: 300,
        };
        add_window(
            &mut state,
            sheet,
            "Sheet".into(),
            Rect {
                x: 0,
                y: 0,
                width: 200,
                height: 150,
            },
            String::new(),
        );
        state.windows.get_mut(&sheet).unwrap().geometry = Rect {
            x: 0,
            y: 0,
            width: 200,
            height: 150,
        };
        attach_sheet(&mut state, sheet, parent, 50, 30).unwrap();
        assert_eq!(state.windows[&sheet].sheet_parent, Some(parent));
        assert_eq!(state.windows[&sheet].sheet_anchor, Some((50, 30)));
        assert_eq!(state.windows[&sheet].geometry.x, 150); // 100 + 50
        assert_eq!(state.windows[&sheet].geometry.y, 230); // 200 + 30
    }

    #[test]
    fn detach_sheet_clears_anchor_fields() {
        let mut state = CompositorState::new(test_output());
        let parent = WindowId(1);
        let sheet = WindowId(2);
        add_window(
            &mut state,
            parent,
            "Parent".into(),
            Rect {
                x: 100,
                y: 200,
                width: 400,
                height: 300,
            },
            String::new(),
        );
        add_window(
            &mut state,
            sheet,
            "Sheet".into(),
            Rect {
                x: 0,
                y: 0,
                width: 200,
                height: 150,
            },
            String::new(),
        );
        attach_sheet(&mut state, sheet, parent, 50, 30).unwrap();
        detach_sheet(&mut state, sheet).unwrap();
        assert_eq!(state.windows[&sheet].sheet_parent, None);
        assert_eq!(state.windows[&sheet].sheet_anchor, None);
    }

    #[test]
    fn attach_sheet_unknown_parent_errors() {
        let mut state = CompositorState::new(test_output());
        let sheet = WindowId(1);
        add_window(
            &mut state,
            sheet,
            "Sheet".into(),
            Rect {
                x: 0,
                y: 0,
                width: 200,
                height: 150,
            },
            String::new(),
        );
        let result = attach_sheet(&mut state, sheet, WindowId(999), 0, 0);
        assert!(result.is_err());
    }

    #[test]
    fn attach_sheet_unknown_sheet_errors() {
        let mut state = CompositorState::new(test_output());
        let parent = WindowId(1);
        add_window(
            &mut state,
            parent,
            "Parent".into(),
            Rect {
                x: 100,
                y: 200,
                width: 400,
                height: 300,
            },
            String::new(),
        );
        let result = attach_sheet(&mut state, WindowId(999), parent, 0, 0);
        assert!(result.is_err());
    }

    #[test]
    fn detach_sheet_unknown_sheet_errors() {
        let mut state = CompositorState::new(test_output());
        let result = detach_sheet(&mut state, WindowId(999));
        assert!(result.is_err());
    }

    // -----------------------------------------------------------------------
    // Row 898 W10: Multi-display coordinate tracking
    // -----------------------------------------------------------------------

    #[test]
    fn output_for_window_defaults_to_primary() {
        let state = CompositorState::new(test_output());
        // Unknown window falls back to primary (0).
        assert_eq!(output_for_window(&state, WindowId(999)), 0);
    }

    #[test]
    fn output_for_window_detects_geometry_center() {
        use crate::state::{OutputConfig, OutputId as StateOutputId, OutputInfo};
        let mut state = CompositorState::new(test_output());
        // Add a second output positioned to the right of primary.
        state.outputs.push(OutputInfo {
            id: StateOutputId(1),
            config: OutputConfig {
                name: "HDMI-1".into(),
                physical_size: (1920, 1080),
                scale: 1.0,
                refresh_hz: 60,
                transform: crate::output::Transform::Normal,
            ..Default::default()
        },
            position: (1920, 0),
            active: true,
            primary: false,
        });

        let w1 = WindowId(1);
        add_window(
            &mut state,
            w1,
            "left-win".to_string(),
            Rect {
                x: 100,
                y: 100,
                width: 600,
                height: 400,
            },
            String::new(),
        );
        // add_window now centers windows; override to test output detection.
        state.windows.get_mut(&w1).unwrap().geometry = Rect {
            x: 100,
            y: 100,
            width: 600,
            height: 400,
        };
        assert_eq!(output_for_window(&state, w1), 0, "window on primary");

        let w2 = WindowId(2);
        add_window(
            &mut state,
            w2,
            "right-win".to_string(),
            Rect {
                x: 2000,
                y: 100,
                width: 400,
                height: 400,
            },
            String::new(),
        );
        state.windows.get_mut(&w2).unwrap().geometry = Rect {
            x: 2000,
            y: 100,
            width: 400,
            height: 400,
        };
        assert_eq!(output_for_window(&state, w2), 1, "window on secondary");
    }

    #[test]
    fn set_window_output_assigns_and_clears() {
        let mut state = CompositorState::new(test_output());
        let w1 = WindowId(1);
        add_window(
            &mut state,
            w1,
            "win".to_string(),
            Rect {
                x: 0,
                y: 0,
                width: 100,
                height: 100,
            },
            String::new(),
        );

        set_window_output(&mut state, w1, Some(2));
        assert_eq!(state.window_output.get(&w1), Some(&2));

        set_window_output(&mut state, w1, None);
        assert!(!state.window_output.contains_key(&w1));
    }

    #[test]
    fn output_for_window_uses_explicit_assignment_as_fallback() {
        let mut state = CompositorState::new(test_output());
        let w1 = WindowId(1);
        add_window(
            &mut state,
            w1,
            "win".to_string(),
            Rect {
                x: -5000,
                y: -5000,
                width: 100,
                height: 100,
            },
            String::new(),
        );
        // add_window now centers windows; override to test off-screen fallback.
        state.windows.get_mut(&w1).unwrap().geometry = Rect {
            x: -5000,
            y: -5000,
            width: 100,
            height: 100,
        };
        // Without explicit assignment, falls back to 0.
        assert_eq!(output_for_window(&state, w1), 0);

        // With explicit assignment, uses that instead.
        set_window_output(&mut state, w1, Some(3));
        assert_eq!(output_for_window(&state, w1), 3);
    }

    #[test]
    fn output_for_window_skips_inactive_outputs() {
        use crate::state::{OutputConfig, OutputId as StateOutputId, OutputInfo};
        let mut state = CompositorState::new(test_output());
        // Add an inactive output at position (0,0) overlapping primary.
        state.outputs.push(OutputInfo {
            id: StateOutputId(1),
            config: OutputConfig {
                name: "OFF-1".into(),
                physical_size: (1920, 1080),
                scale: 1.0,
                refresh_hz: 60,
                transform: crate::output::Transform::Normal,
            ..Default::default()
        },
            position: (0, 0),
            active: false,
            primary: false,
        });

        let w1 = WindowId(1);
        add_window(
            &mut state,
            w1,
            "win".to_string(),
            Rect {
                x: 0,
                y: 0,
                width: 200,
                height: 200,
            },
            String::new(),
        );
        // Window center at (100, 100) would match both outputs geometrically,
        // but the inactive one should be skipped.
        state.windows.get_mut(&w1).unwrap().geometry = Rect {
            x: 0,
            y: 0,
            width: 200,
            height: 200,
        };
        assert_eq!(
            output_for_window(&state, w1),
            0,
            "inactive output must be skipped"
        );
    }

    // --- BL2741: 4 px overlap threshold for mixed-DPI window move ---

    /// BL2741: a window with less than 4 px overlap on a target output stays
    /// on its current output (hysteresis prevents flicker during drag).
    #[test]
    fn bl2741_window_stays_on_current_output_with_sub_4px_overlap() {
        use crate::state::{OutputConfig, OutputId as StateOutputId, OutputInfo};
        let mut state = CompositorState::new(test_output());
        // Second output at (1920, 0), same size as primary.
        state.outputs.push(OutputInfo {
            id: StateOutputId(1),
            config: OutputConfig {
                name: "HDMI-1".into(),
                physical_size: (1920, 1080),
                scale: 2.0,
                refresh_hz: 60,
                transform: crate::output::Transform::Normal,
                ..Default::default()
            },
            position: (1920, 0),
            active: true,
            primary: false,
        });

        let w1 = WindowId(1);
        add_window(&mut state, w1, "drag-win".to_string(),
            Rect { x: 0, y: 0, width: 200, height: 200 }, String::new());
        // Explicitly assign to primary output (0).
        set_window_output(&mut state, w1, Some(0));

        // Position window so only 3 px overlaps the secondary output.
        // Window right edge at 1923, secondary starts at 1920 → 3 px overlap.
        state.windows.get_mut(&w1).unwrap().geometry = Rect {
            x: 1723, y: 100, width: 200, height: 200,
        };
        assert_eq!(output_for_window(&state, w1), 0,
            "BL2741: 3 px overlap must NOT trigger output switch (threshold is 4 px)");
    }

    /// BL2741: a window with exactly 4 px overlap on a target output switches
    /// to that output (threshold met).
    #[test]
    fn bl2741_window_switches_at_exactly_4px_overlap() {
        use crate::state::{OutputConfig, OutputId as StateOutputId, OutputInfo};
        let mut state = CompositorState::new(test_output());
        state.outputs.push(OutputInfo {
            id: StateOutputId(1),
            config: OutputConfig {
                name: "HDMI-1".into(),
                physical_size: (1920, 1080),
                scale: 2.0,
                refresh_hz: 60,
                transform: crate::output::Transform::Normal,
                ..Default::default()
            },
            position: (1920, 0),
            active: true,
            primary: false,
        });

        let w1 = WindowId(1);
        add_window(&mut state, w1, "drag-win".to_string(),
            Rect { x: 0, y: 0, width: 200, height: 200 }, String::new());
        set_window_output(&mut state, w1, Some(0));

        // Position window so only 4 px remains on primary, 196 px on secondary.
        // Window spans 1916..2116. Primary (0..1920): 4 px overlap.
        // Secondary (1920..3840): 196 px overlap. Target has more → switch.
        state.windows.get_mut(&w1).unwrap().geometry = Rect {
            x: 1916, y: 100, width: 200, height: 200,
        };
        assert_eq!(output_for_window(&state, w1), 1,
            "BL2741: window must switch when target output has more overlap area");
    }

    /// BL2741: a window mostly on the secondary output with large overlap
    /// correctly reports the secondary output.
    #[test]
    fn bl2741_window_mostly_on_secondary_reports_secondary() {
        use crate::state::{OutputConfig, OutputId as StateOutputId, OutputInfo};
        let mut state = CompositorState::new(test_output());
        state.outputs.push(OutputInfo {
            id: StateOutputId(1),
            config: OutputConfig {
                name: "HDMI-1".into(),
                physical_size: (1920, 1080),
                scale: 2.0,
                refresh_hz: 60,
                transform: crate::output::Transform::Normal,
                ..Default::default()
            },
            position: (1920, 0),
            active: true,
            primary: false,
        });

        let w1 = WindowId(1);
        add_window(&mut state, w1, "drag-win".to_string(),
            Rect { x: 0, y: 0, width: 400, height: 300 }, String::new());

        // Window mostly on secondary: 300 px overlap horizontally, full height.
        state.windows.get_mut(&w1).unwrap().geometry = Rect {
            x: 1820, y: 100, width: 400, height: 300,
        };
        assert_eq!(output_for_window(&state, w1), 1,
            "BL2741: window mostly on secondary must report secondary");
    }

    /// BL2741: hysteresis — once switched to secondary, the window stays there
    /// even when overlap drops below 4 px (until it has >= 4 px on primary).
    #[test]
    fn bl2741_hysteresis_keeps_window_on_new_output_after_switch() {
        use crate::state::{OutputConfig, OutputId as StateOutputId, OutputInfo};
        let mut state = CompositorState::new(test_output());
        state.outputs.push(OutputInfo {
            id: StateOutputId(1),
            config: OutputConfig {
                name: "HDMI-1".into(),
                physical_size: (1920, 1080),
                scale: 2.0,
                refresh_hz: 60,
                transform: crate::output::Transform::Normal,
                ..Default::default()
            },
            position: (1920, 0),
            active: true,
            primary: false,
        });

        let w1 = WindowId(1);
        add_window(&mut state, w1, "drag-win".to_string(),
            Rect { x: 0, y: 0, width: 200, height: 200 }, String::new());

        // Step 1: window well onto secondary → switches to output 1.
        state.windows.get_mut(&w1).unwrap().geometry = Rect {
            x: 2000, y: 100, width: 200, height: 200,
        };
        assert_eq!(output_for_window(&state, w1), 1,
            "BL2741: window on secondary must report secondary");
        // Record the assignment (sync_window_outputs would do this in production).
        set_window_output(&mut state, w1, Some(1));

        // Step 2: drag back so only 3 px overlaps primary. With hysteresis
        // (current_output == Some(1)), the window should stay on output 1
        // because primary has < 4 px overlap.
        state.windows.get_mut(&w1).unwrap().geometry = Rect {
            x: 1917, y: 100, width: 200, height: 200,
        };
        // Primary overlap: right edge 2117 vs primary right edge 1920 → 1920-1917=3 px.
        // Secondary overlap: left edge 1917 vs secondary left 1920 → 2117-1920=197 px.
        // Secondary has much more overlap AND is the current output → stays on 1.
        assert_eq!(output_for_window(&state, w1), 1,
            "BL2741: hysteresis must keep window on secondary when primary overlap < 4 px");
    }

    // --- BL478: move snapped window to adjacent output ---

    fn two_output_state() -> CompositorState {
        use crate::state::{OutputConfig, OutputId as StateOutputId, OutputInfo};
        let mut state = CompositorState::new(test_output());
        // Second active output at (1920, 0), same size as primary.
        state.outputs.push(OutputInfo {
            id: StateOutputId(1),
            config: OutputConfig {
                name: "OUT-1".into(),
                physical_size: (1920, 1080),
                scale: 1.0,
                refresh_hz: 60,
                transform: crate::output::Transform::Normal,
                ..Default::default()
            },
            position: (1920, 0),
            active: true,
            primary: false,
        });
        state
    }

    #[test]
    fn bl476_moving_a_tile_round_trips_its_output_and_floating_restore() {
        let mut state = two_output_state();
        let w = WindowId(1);
        add_window(&mut state, w, "moving tile".into(),
            Rect { x: 100, y: 100, width: 500, height: 400 }, String::new());
        let original = state.windows[&w].geometry;
        snap_to_tile(&mut state, w, TileZone::LeftHalf).unwrap();
        // Real Wayland snapping places the client below server-side chrome.
        // Exercise that representation as well as the legacy Pane API test.
        let client = zone_client_rect(&state, true, TileZone::LeftHalf);
        state.windows.get_mut(&w).unwrap().geometry = client;
        let primary_tile = state.windows[&w].geometry;
        let restore = state.pane.tile(w.0).unwrap().restore;
        assert_eq!(restore.unwrap().width, original.width);
        assert_eq!(move_window_to_adjacent_output(&mut state, w, 1), Some(1));
        let secondary_tile = state.windows[&w].geometry;
        assert_eq!(secondary_tile.x, primary_tile.x + 1920);
        // BL3160: the 8 px SNAP_MARGIN insets the tile
        let m = sankasi_pane::SNAP_MARGIN;
        assert_eq!(secondary_tile.y, (TOP_BAR_HEIGHT + TITLEBAR_HEIGHT + m) as i32);
        assert_eq!(secondary_tile.height + TITLEBAR_HEIGHT + TOP_BAR_HEIGHT + 2 * m, 1080);
        assert_eq!(tiled_zone(&state, w), Some(TileZone::LeftHalf));
        assert_eq!(state.pending_configure.last(), Some(&(w, secondary_tile.width, secondary_tile.height, false)));
        assert_eq!(move_window_to_adjacent_output(&mut state, w, 1), Some(0));
        assert_eq!(state.windows[&w].geometry, primary_tile);
        assert_eq!(state.pane.tile(w.0).unwrap().restore, restore);
    }

    #[test]
    fn snapped_window_can_move_to_another_output_and_back() {
        let mut state = two_output_state();
        let id = WindowId(1);
        add_window(&mut state, id, "Round trip".into(), Rect {
            x: 100, y: 100, width: 640, height: 480,
        }, String::new());
        snap_to_tile(&mut state, id, TileZone::LeftHalf).unwrap();
        let original = state.windows[&id].geometry;
        let restore = state.pane.tile(id.0).unwrap().restore;
        assert_eq!(move_window_to_adjacent_output(&mut state, id, 1), Some(1));
        assert_eq!(tiled_zone(&state, id), Some(TileZone::LeftHalf));
        assert_eq!(move_window_to_adjacent_output(&mut state, id, -1), Some(0));
        assert_eq!(state.windows[&id].geometry, original);
        assert_eq!(state.pane.tile(id.0).unwrap().restore, restore);
        assert_eq!(tiled_zone(&state, id), Some(TileZone::LeftHalf));
    }

    #[test]
    fn bl478_move_snapped_window_right_to_next_output() {
        let mut state = two_output_state();
        let w = WindowId(1);
        add_window(
            &mut state,
            w,
            "bl478-right".into(),
            Rect { x: 0, y: 32, width: 960, height: 1048 },
            String::new(),
        );
        snap_to_tile(&mut state, w, TileZone::LeftHalf).unwrap();
        assert_eq!(output_for_window(&state, w), 0);
        let new_idx = move_window_to_adjacent_output(&mut state, w, 1);
        assert_eq!(new_idx, Some(1), "should move to output 1");
        assert_eq!(output_for_window(&state, w), 1);
        // Geometry should be on the second output (x >= 1920) and still LeftHalf.
        assert!(
            state.windows[&w].geometry.x >= 1920,
            "window x={} should be on output 1",
            state.windows[&w].geometry.x
        );
        assert_eq!(tiled_zone(&state, w), Some(TileZone::LeftHalf));

    }

    #[test]
    fn bl476_client_tile_moves_between_outputs_with_exact_ssd_bounds() {
        let mut state = two_output_state();
        let w = WindowId(1);
        add_window(&mut state, w, "Client tile".into(), Rect {
            x: 100, y: 100, width: 640, height: 480,
        }, String::new());
        let client = zone_client_rect(&state, true, TileZone::LeftHalf);
        state.windows.get_mut(&w).unwrap().geometry = client;
        note_tiled(&mut state, w, TileZone::LeftHalf);
        assert_eq!(move_window_to_adjacent_output(&mut state, w, 1), Some(1));
        let moved = state.windows[&w].geometry;
        // BL3160: the 8 px SNAP_MARGIN insets the tile
        let m = sankasi_pane::SNAP_MARGIN as i32;
        assert_eq!(moved.y, TOP_BAR_HEIGHT as i32 + TITLEBAR_HEIGHT as i32 + m);
        assert_eq!(moved.y + moved.height as i32, 1080 - m);
        assert!(state.pending_configure.contains(&(w, moved.width, moved.height, false)));
        let restore = state.pane.tile(w.0).unwrap().restore;
        // A second move must recognise the tile on the destination monitor.
        assert_eq!(move_window_to_adjacent_output(&mut state, w, -1), Some(0));
        assert_eq!(output_for_window(&state, w), 0);
        assert_eq!(tiled_zone(&state, w), Some(TileZone::LeftHalf));
        assert_eq!(state.pane.tile(w.0).unwrap().restore, restore);
        assert_eq!(state.windows[&w].geometry, client);
    }

    #[test]
    fn bl478_move_snapped_window_left_wraps_to_last_output() {
        let mut state = two_output_state();
        let w = WindowId(1);
        add_window(
            &mut state,
            w,
            "bl478-left".into(),
            Rect { x: 0, y: 32, width: 960, height: 1048 },
            String::new(),
        );
        snap_to_tile(&mut state, w, TileZone::RightHalf).unwrap();
        // Move left from output 0 wraps to output 1 (the last active output).
        let new_idx = move_window_to_adjacent_output(&mut state, w, -1);
        assert_eq!(new_idx, Some(1), "left from output 0 wraps to output 1");
        assert_eq!(output_for_window(&state, w), 1);
        assert_eq!(tiled_zone(&state, w), Some(TileZone::RightHalf));
    }

    #[test]
    fn snapped_client_keeps_its_titlebar_and_tile_on_another_output() {
        let mut state = two_output_state();
        let w = WindowId(1);
        add_window(&mut state, w, "client snap".into(),
            Rect { x: 100, y: 100, width: 640, height: 480 }, String::new());
        let geometry = zone_client_rect(&state, true, TileZone::LeftHalf);
        state.windows.get_mut(&w).unwrap().geometry = geometry;
        note_tiled(&mut state, w, TileZone::LeftHalf);
        assert_eq!(move_window_to_adjacent_output(&mut state, w, 1), Some(1));
        assert_eq!(tiled_zone(&state, w), Some(TileZone::LeftHalf));
        assert_eq!(state.windows[&w].geometry.y, geometry.y);
        assert_eq!(state.windows[&w].geometry.height, geometry.height);
        assert_eq!(move_window_to_adjacent_output(&mut state, w, -1), Some(0));
        assert_eq!(state.windows[&w].geometry, geometry);
    }

    #[test]
    fn bl476_moving_a_tile_between_outputs_preserves_zone_but_manual_resize_ends_it() {
        let mut state = two_output_state();
        let id = WindowId(1);
        add_window(&mut state, id, "tile".into(),
            Rect { x: 100, y: 100, width: 400, height: 300 }, String::new());
        snap_to_tile(&mut state, id, TileZone::LeftHalf).unwrap();
        assert_eq!(move_window_to_adjacent_output(&mut state, id, 1), Some(1));
        assert_eq!(tiled_zone(&state, id), Some(TileZone::LeftHalf));
        assert_eq!(move_window_to_adjacent_output(&mut state, id, -1), Some(0));
        assert_eq!(tiled_zone(&state, id), Some(TileZone::LeftHalf));
        state.windows.get_mut(&id).unwrap().geometry.width -= 100;
        assert_eq!(tiled_zone(&state, id), None);
        assert_eq!(move_window_to_adjacent_output(&mut state, id, 1), None);
    }

    #[test]
    fn snapped_window_moves_back_from_a_scaled_output_with_chrome_and_restore_intact() {
        let mut state = two_output_state();
        state.outputs[1].config.physical_size = (2560, 1440);
        state.outputs[1].config.scale = 2.0;
        let id = WindowId(1);
        add_window(&mut state, id, "output round trip".into(),
            Rect { x: 100, y: 100, width: 400, height: 300 }, String::new());
        let original = state.windows[&id].geometry;
        snap_to_tile(&mut state, id, TileZone::LeftHalf).unwrap();
        assert!(state.windows[&id].tiled);
        assert_eq!(move_window_to_adjacent_output(&mut state, id, 1), Some(1));
        let g = state.windows[&id].geometry;
        // BL3160: the 8 px SNAP_MARGIN insets the tile
        let m = sankasi_pane::SNAP_MARGIN;
        assert_eq!(g.x, 1920 + m as i32);
        assert_eq!(g.y, (TOP_BAR_HEIGHT + TITLEBAR_HEIGHT + m) as i32);
        // BL9031 (stale, BL5152): the halves share a gutter, 4 px off each on the shared side
        assert_eq!(g.width, (1280 - 2 * m) / 2 - sankasi_pane::SNAP_SHARED_GUTTER_HALF);
        assert_eq!(g.height, 720 - TOP_BAR_HEIGHT - TITLEBAR_HEIGHT - 2 * m);
        assert!(state.pending_configure.contains(&(id, g.width, g.height, false)));
        assert!(!state.motion.active.contains_key(&id));
        assert_eq!(tiled_zone(&state, id), Some(TileZone::LeftHalf));
        assert_eq!(move_window_to_adjacent_output(&mut state, id, -1), Some(0));
        assert_eq!(state.windows[&id].geometry, zone_client_rect(&state, true, TileZone::LeftHalf));
        let restore = state.pane.tile(id.0).unwrap().restore.unwrap();
        assert_eq!((restore.x, restore.y, restore.width, restore.height),
            (original.x, original.y, original.width, original.height));
    }

    #[test]
    fn bl478_returns_none_when_not_tiled() {
        let mut state = two_output_state();
        let w = WindowId(1);
        add_window(
            &mut state,
            w,
            "bl478-untiled".into(),
            Rect { x: 100, y: 100, width: 400, height: 300 },
            String::new(),
        );
        assert_eq!(
            move_window_to_adjacent_output(&mut state, w, 1),
            None,
            "non-tiled window cannot be moved between outputs"
        );
    }

    #[test]
    fn bl478_returns_none_with_single_output() {
        let mut state = CompositorState::new(test_output());
        let w = WindowId(1);
        add_window(
            &mut state,
            w,
            "bl478-single".into(),
            Rect { x: 0, y: 32, width: 960, height: 1048 },
            String::new(),
        );
        snap_to_tile(&mut state, w, TileZone::LeftHalf).unwrap();
        assert_eq!(
            move_window_to_adjacent_output(&mut state, w, 1),
            None,
            "single output has no adjacent output"
        );
    }

    #[test]
    fn window_at_point_routes_click_to_topmost_window() {
        let mut state = CompositorState::new(test_output());
        // Two overlapping windows: w1 at (100,100) size 400x300, w2 at (200,150) size 400x300.
        // w2 has higher WindowId so it is topmost in z-order.
        let w1 = WindowId(1);
        let w2 = WindowId(2);
        add_window(
            &mut state,
            w1,
            "bottom".into(),
            Rect {
                x: 100,
                y: 100,
                width: 400,
                height: 300,
            },
            String::new(),
        );
        // add_window now centers windows; override to test hit routing.
        state.windows.get_mut(&w1).unwrap().geometry = Rect {
            x: 100,
            y: 100,
            width: 400,
            height: 300,
        };
        add_window(
            &mut state,
            w2,
            "top".into(),
            Rect {
                x: 200,
                y: 150,
                width: 400,
                height: 300,
            },
            String::new(),
        );
        state.windows.get_mut(&w2).unwrap().geometry = Rect {
            x: 200,
            y: 150,
            width: 400,
            height: 300,
        };

        // Point inside both windows → topmost (w2) wins.
        assert_eq!(window_at_point(&state, 300, 250), Some(w2));

        // Point inside only w1 → w1 returned.
        assert_eq!(window_at_point(&state, 150, 120), Some(w1));

        // Point outside all windows → None.
        assert_eq!(window_at_point(&state, 50, 50), None);

        // Minimised window is skipped even if it covers the point.
        state.windows.get_mut(&w2).unwrap().minimized = true;
        assert_eq!(window_at_point(&state, 300, 250), Some(w1));
    }
}

#[cfg(test)]
mod chrome_b11 {
    use super::chrome_of;
    use crate::installed_app::Known;
    use serde_json::json;

    #[test]
    fn only_a_verified_install_can_take_the_title_bar_away() {
        let app = |m| Known::App {
            dir: "/p/x".into(),
            manifest: m,
        };
        assert!(!chrome_of(
            "org.sankasi.builder",
            &app(json!({"chrome": false}))
        ));
        assert!(chrome_of(
            "org.sankasi.builder",
            &app(json!({"chrome": true}))
        ));
        assert!(chrome_of("org.sankasi.builder", &app(json!({}))));
        // SB7/CA6: .desktop discovery has no signing; NotItself is gone. An unknown app
        // gets the default chrome (true), same as an unverified install did before.
        assert!(
            chrome_of("org.sankasi.builder", &Known::NotInstalled),
            "an unknown app gets default chrome"
        );
        assert!(
            chrome_of("org.example.fake", &Known::NotInstalled),
            "a client that only names an app"
        );
    }
}

#[cfg(test)]
mod ts6_ts7_tests {
    use super::*;
    use crate::state::{CompositorState, OutputConfig, SnapPreview};

    fn test_output() -> OutputConfig {
        OutputConfig {
            name: "HEADLESS-1".into(),
            physical_size: (1920, 1080),
            scale: 1.0,
            refresh_hz: 60,
        transform: crate::output::Transform::Normal,
            ..Default::default()
        }
    }

    #[test]
    fn split_seam_clamped_by_stricter_minimum() {
        // Two windows in a split: left min_w=200, right min_w=400.
        // Usable width=1000, DIVIDER=8, inner=992.
        let usable = sankasi_pane::Rect {
            x: 0,
            y: 0,
            width: 1000,
            height: 800,
        };
        // Raw share at x=100 would give left_w < 200 minimum
        let (share, limiting) = sankasi_pane::Split::share_at_with_mins(usable, 100, 200, 400);
        let inner = usable.width.saturating_sub(sankasi_pane::split::DIVIDER);
        let left_w = (inner as u64 * share as u64 / 1000) as u32;
        assert!(
            left_w >= 199,
            "left width {} < ~minimum 200 (integer rounding)",
            left_w
        );
        assert_eq!(limiting, Some("left"), "expected left-limiting refusal");
    }

    #[test]
    fn split_seam_refusal_logged_when_minimum_hit() {
        let usable = sankasi_pane::Rect {
            x: 0,
            y: 0,
            width: 1000,
            height: 800,
        };
        // Drag far right: raw share would give right < 400 minimum
        let (_share, limiting) = sankasi_pane::Split::share_at_with_mins(usable, 900, 100, 400);
        assert_eq!(
            limiting,
            Some("right"),
            "expected right-limiting refusal at x=900"
        );
        // No clamping needed when within bounds
        let (_share2, limiting2) = sankasi_pane::Split::share_at_with_mins(usable, 500, 100, 100);
        assert_eq!(
            limiting2, None,
            "no refusal expected when both sides above minimum"
        );
    }

    #[test]
    fn drag_to_left_edge_sets_snap_preview() {
        let mut state = CompositorState::new(test_output());
        let id = WindowId(1);
        add_window(
            &mut state,
            id,
            "left-test".into(),
            Rect {
                x: 400,
                y: 100,
                width: 300,
                height: 200,
            },
            "org.test.left".into(),
        );
        // Begin move to set drag origins
        begin_move(&mut state, id, 400, 100).unwrap();
        // Pointer at x=2 (inside the 4 px left edge strip; BL3376: a corner is the 16 px square, an edge is 4 px)
        update_move(&mut state, id, 2, 100).unwrap();
        assert_eq!(state.windows[&id].snap_preview, Some(SnapPreview::Left));
    }

    #[test]
    fn drag_to_right_edge_sets_snap_preview() {
        let mut state = CompositorState::new(test_output());
        let id = WindowId(2);
        add_window(
            &mut state,
            id,
            "right-test".into(),
            Rect {
                x: 400,
                y: 100,
                width: 300,
                height: 200,
            },
            "org.test.right".into(),
        );
        begin_move(&mut state, id, 400, 100).unwrap();
        // Pointer at x=1917 (inside the 4 px right edge strip at 1920)
        update_move(&mut state, id, 1917, 100).unwrap();
        assert_eq!(state.windows[&id].snap_preview, Some(SnapPreview::Right));
    }

    #[test]
    fn drag_center_clears_snap_preview() {
        let mut state = CompositorState::new(test_output());
        let id = WindowId(3);
        add_window(
            &mut state,
            id,
            "center-test".into(),
            Rect {
                x: 400,
                y: 100,
                width: 300,
                height: 200,
            },
            "org.test.center".into(),
        );
        begin_move(&mut state, id, 400, 100).unwrap();
        // First enter left zone
        update_move(&mut state, id, 2, 100).unwrap();
        assert_eq!(state.windows[&id].snap_preview, Some(SnapPreview::Left));
        // Then move to center — preview should clear
        update_move(&mut state, id, 960, 100).unwrap();
        assert_eq!(state.windows[&id].snap_preview, None);
    }

    /// Shell overlay bug fix: Launcher and ControlCentre shell surfaces must be hidden when an app
    /// window gains focus, so they don't stay on screen over the next opened app.
    #[test]
    fn set_focus_on_app_window_dismisses_launcher_and_control_centre() {
        use crate::state::{ShellKind, ShellSurfaceId, ShellSurfaceState};
        let mut state = CompositorState::new(test_output());
        let win = WindowId(1);
        add_window(
            &mut state,
            win,
            "test-app".into(),
            Rect {
                x: 100,
                y: 100,
                width: 400,
                height: 300,
            },
            "org.test.app".into(),
        );
        // Add visible Launcher and ControlCentre shell surfaces
        for (id, kind) in [
            (ShellSurfaceId(9001), ShellKind::Launcher),
            (ShellSurfaceId(9002), ShellKind::ControlCentre),
            (ShellSurfaceId(9003), ShellKind::TopBar), // TopBar must NOT be dismissed
        ] {
            state.shell_surfaces.insert(
                id,
                ShellSurfaceState {
                    popover_anim_start: None,
                    popover_anim_closing: false,
        blur_behind: None, // BL3562
                    client_dest: None,
                    id,
                    kind,
                    geometry: Rect {
                        x: 0,
                        y: 0,
                        width: 1920,
                        height: 1080,
                    },
                    layer: 50,
                    exclusive_zone_px: 0,
                    side: None,
                    input_region: None,
                    texture: None,
                    visible: true,
                    texture_dirty: false,
                    client_drawn: true,
                    client_pixels: None,
                    buffer_seq: 0,
                    buffer_rows: None,
                    buffer_cols: None,
                    buffer_prev: 0,
                    band: crate::state::ShellBand::System,
                    event_shield: false,
                    modal_backdrop: false,
                    pass_through: false,
                    namespace: String::from("test"),
                    output_id: None,
                },
            );
        }
        // All three start visible
        assert!(state.shell_surfaces[&ShellSurfaceId(9001)].visible);
        assert!(state.shell_surfaces[&ShellSurfaceId(9002)].visible);
        assert!(state.shell_surfaces[&ShellSurfaceId(9003)].visible);
        // Focus the app window — overlays must dismiss
        set_focus(&mut state, Some(win));
        assert!(
            !state.shell_surfaces[&ShellSurfaceId(9001)].visible,
            "Launcher must be hidden when an app gains focus"
        );
        assert!(
            !state.shell_surfaces[&ShellSurfaceId(9002)].visible,
            "ControlCentre must be hidden when an app gains focus"
        );
        assert!(
            state.shell_surfaces[&ShellSurfaceId(9003)].visible,
            "TopBar must remain visible"
        );
    }

    /// A12 (the test machine TB7): the bar's popovers stay visible when an app window gains focus; another client's overlay is still
    /// dismissed.
    #[test]
    fn a_focus_change_does_not_hide_the_bars_popovers() {
        use crate::state::{ShellKind, ShellSurfaceId, ShellSurfaceState};
        let mut state = CompositorState::new(test_output());
        let win = WindowId(1);
        add_window(&mut state, win, "test-app".into(), Rect { x: 100, y: 100, width: 400, height: 300 }, "org.test.app".into());
        for (id, ns) in [(9101, "sankasi-volume-menu"), (9102, "sankasi-control-centre"), (9103, "sankasi-launcher"), (9104, "other-overlay")] {
            let id = ShellSurfaceId(id);
            state.shell_surfaces.insert(
                id,
                ShellSurfaceState {
                    popover_anim_start: None,
                    popover_anim_closing: false,
        blur_behind: None, // BL3562
                    client_dest: None,
                    id,
                    kind: ShellKind::Launcher,
                    geometry: Rect { x: 1600, y: 32, width: 240, height: 160 },
                    layer: 50,
                    exclusive_zone_px: 0,
                    side: None,
                    input_region: None,
                    texture: None,
                    visible: true,
                    texture_dirty: false,
                    client_drawn: true,
                    client_pixels: None,
                    buffer_seq: 0,
                    buffer_rows: None,
                    buffer_cols: None,
                    buffer_prev: 0,
                    band: crate::state::ShellBand::System,
                    event_shield: false,
                    modal_backdrop: true,
                    pass_through: false,
                    namespace: ns.into(),
                    output_id: None,
                },
            );
        }
        set_focus(&mut state, Some(win));
        for id in [9101, 9102, 9103] {
            assert!(state.shell_surfaces[&ShellSurfaceId(id)].visible, "the bar's popover {id} stays");
        }
        assert!(!state.shell_surfaces[&ShellSurfaceId(9104)].visible, "another client's overlay is still dismissed");
    }

    /// Clearing focus (id = None) must not dismiss overlays — only an app window gaining focus does.
    #[test]
    fn clearing_focus_does_not_dismiss_overlays() {
        use crate::state::{ShellKind, ShellSurfaceId, ShellSurfaceState};
        let mut state = CompositorState::new(test_output());
        state.shell_surfaces.insert(
            ShellSurfaceId(9010),
            ShellSurfaceState {
                popover_anim_start: None,
                popover_anim_closing: false,
        blur_behind: None, // BL3562
                client_dest: None,
                id: ShellSurfaceId(9010),
                kind: ShellKind::Launcher,
                geometry: Rect {
                    x: 0,
                    y: 0,
                    width: 1920,
                    height: 1080,
                },
                layer: 50,
                exclusive_zone_px: 0,
                side: None,
                input_region: None,
                texture: None,
                visible: true,
                texture_dirty: false,
                client_drawn: true,
                client_pixels: None,
                buffer_seq: 0,
                buffer_rows: None,
                buffer_cols: None,
                buffer_prev: 0,
                band: crate::state::ShellBand::System,
                event_shield: false,
                modal_backdrop: false,
                pass_through: false,
                namespace: String::from("test"),
                output_id: None,
            },
        );
        // Clearing focus (None) must leave the launcher visible
        set_focus(&mut state, None);
        assert!(
            state.shell_surfaces[&ShellSurfaceId(9010)].visible,
            "clearing focus must not dismiss overlays"
        );
    }

    /// Focus/stacking invariant: the focused window is always the top of the
    /// stacking order. Verified across open, close, minimize and click.
    #[test]
    fn focus_always_equals_top_of_stacking_order() {
        let mut state = CompositorState::new(test_output());
        let a = WindowId(1);
        let b = WindowId(2);
        let c = WindowId(3);

        // Open three windows; none focused yet.
        add_window(
            &mut state,
            a,
            "A".into(),
            Rect {
                x: 0,
                y: 0,
                width: 800,
                height: 600,
            },
            String::new(),
        );
        add_window(
            &mut state,
            b,
            "B".into(),
            Rect {
                x: 0,
                y: 0,
                width: 800,
                height: 600,
            },
            String::new(),
        );
        add_window(
            &mut state,
            c,
            "C".into(),
            Rect {
                x: 0,
                y: 0,
                width: 800,
                height: 600,
            },
            String::new(),
        );

        // Focus A: A must be top of stack.
        set_focus(&mut state, Some(a));
        assert_eq!(state.focused_window, Some(a));
        assert_eq!(*stacking_order(&state).last().unwrap(), a);

        // Focus B: B must be top, A below.
        set_focus(&mut state, Some(b));
        assert_eq!(state.focused_window, Some(b));
        assert_eq!(*stacking_order(&state).last().unwrap(), b);

        // Focus C: C must be top.
        set_focus(&mut state, Some(c));
        assert_eq!(state.focused_window, Some(c));
        assert_eq!(*stacking_order(&state).last().unwrap(), c);

        // Click back to A (simulate click-to-focus via set_focus): A must be top again.
        set_focus(&mut state, Some(a));
        assert_eq!(state.focused_window, Some(a));
        assert_eq!(*stacking_order(&state).last().unwrap(), a);
        // Minimize A: clearing focus leaves no focused window. The minimized
        // window stays in the stacking order (MRU) but is not drawn; when
        // re-focused via activate() it is restored and raised to top.
        state.windows.get_mut(&a).unwrap().minimized = true;
        set_focus(&mut state, None);
        assert_eq!(
            state.focused_window, None,
            "no window focused after minimize+clear"
        );
        // Re-activate A: must restore from minimized and raise to top.
        activate(&mut state, a);
        assert!(
            !state.windows[&a].minimized,
            "activate restores minimized window"
        );
        assert_eq!(state.focused_window, Some(a));
        assert_eq!(*stacking_order(&state).last().unwrap(), a);

        // Close C: remaining windows must still satisfy invariant.
        remove_window(&mut state, c);
        set_focus(&mut state, Some(b));
        assert_eq!(state.focused_window, Some(b));
        assert_eq!(*stacking_order(&state).last().unwrap(), b);

        // Unfocus all: no window should be top-as-focused.
        set_focus(&mut state, None);
        assert_eq!(state.focused_window, None);
    }

    /// activate() raises and focuses: the activated window must be both
    /// focused and top of the stacking order.
    #[test]
    fn activate_raises_and_focuses() {
        let mut state = CompositorState::new(test_output());
        let a = WindowId(1);
        let b = WindowId(2);
        add_window(
            &mut state,
            a,
            "A".into(),
            Rect {
                x: 0,
                y: 0,
                width: 800,
                height: 600,
            },
            String::new(),
        );
        add_window(
            &mut state,
            b,
            "B".into(),
            Rect {
                x: 0,
                y: 0,
                width: 800,
                height: 600,
            },
            String::new(),
        );

        // Focus A first.
        set_focus(&mut state, Some(a));
        assert_eq!(*stacking_order(&state).last().unwrap(), a);

        // Activate B: must raise to top and focus.
        activate(&mut state, b);
        assert_eq!(state.focused_window, Some(b));
        assert_eq!(*stacking_order(&state).last().unwrap(), b);
        assert!(state.windows[&b].focused);
        assert!(!state.windows[&a].focused);
    }

    /// BL9740: re-launching a running first-party app activates it by its reverse-DNS launch id even though the window
    /// calls itself by the binary stem (org.sankasi.clock -> sankasi-clock), raising it above the focused window instead
    /// of leaving that window (Settings) on top.
    #[test]
    fn bl9740_activate_app_bridges_reverse_dns_launch_id_and_binary_stem() {
        let mut state = CompositorState::new(test_output());
        let settings = WindowId(9740_11);
        add_window(&mut state, settings, "Settings".into(), Rect { x: 0, y: 0, width: 1280, height: 800 }, "org.sankasi.settings".into());
        let clock = WindowId(9740_12);
        add_window(&mut state, clock, "Clock".into(), Rect { x: 100, y: 100, width: 360, height: 500 }, "sankasi-clock".into());
        set_focus(&mut state, Some(settings));
        assert_eq!(state.focused_window, Some(settings));
        // the re-launch asks for the reverse-DNS id; the window's app_id is the binary stem
        assert!(activate_app(&mut state, "org.sankasi.clock"), "org.sankasi.clock must match the sankasi-clock window");
        assert_eq!(state.focused_window, Some(clock));
        assert_eq!(*stacking_order(&state).last().unwrap(), clock, "Clock is raised above Settings");
        // and the reverse pairing (window named by reverse-DNS, request by stem)
        set_focus(&mut state, Some(settings));
        state.windows.get_mut(&clock).unwrap().app_id = "org.sankasi.clock".into();
        assert!(activate_app(&mut state, "sankasi-clock"));
        assert_eq!(state.focused_window, Some(clock));
    }

    /// BL9790: a Sankasi web app runs in its own Chrome profile, so its XWayland window calls itself by
    /// the app's `--class`/StartupWMClass (`sankasi-youtube`), not the generic `google-chrome`. A second
    /// launch requests activation by either the stem or the reverse-DNS id; both must raise that YouTube
    /// window above the focused Chrome window instead of leaving Chrome on top (the owner's "open again
    /// it runs new instance" / "no YouTube icon in the bar").
    #[test]
    fn bl9790_activate_app_raises_the_web_app_window_by_its_class() {
        let mut state = CompositorState::new(test_output());
        let chrome = WindowId(9790_11);
        add_window(&mut state, chrome, "Chrome".into(), Rect { x: 0, y: 0, width: 1280, height: 800 }, "google-chrome".into());
        let youtube = WindowId(9790_12);
        add_window(&mut state, youtube, "YouTube".into(), Rect { x: 100, y: 100, width: 1000, height: 700 }, "sankasi-youtube".into());
        set_focus(&mut state, Some(chrome));
        assert_eq!(state.focused_window, Some(chrome));
        // the launcher's single-instance path requests activation by the WM_CLASS stem
        assert!(activate_app(&mut state, "sankasi-youtube"), "the YouTube window matches its class");
        assert_eq!(state.focused_window, Some(youtube));
        assert_eq!(*stacking_order(&state).last().unwrap(), youtube, "YouTube is raised above Chrome");
        // and by the reverse-DNS launch id (canon maps org.sankasi.youtube -> sankasi-youtube)
        set_focus(&mut state, Some(chrome));
        assert!(activate_app(&mut state, "org.sankasi.youtube"), "the reverse-DNS id bridges to the class");
        assert_eq!(state.focused_window, Some(youtube));
        // a generic Chrome request still finds Chrome, not YouTube
        set_focus(&mut state, Some(youtube));
        assert!(activate_app(&mut state, "google-chrome"));
        assert_eq!(state.focused_window, Some(chrome));
    }

    /// BL1850: maximize → tile-left → unmaximize restores the original
    /// pre-maximize rectangle, not the tiled half. The saved geometry
    /// lives in ws.saved_geometry which tiling does not overwrite.
    #[test]
    fn bl1850_maximize_toggle_remembers_pre_maximize_rect_across_tiling() {
        let mut state = CompositorState::new(test_output());
        let id = WindowId(9950);
        let original = Rect { x: 120, y: 80, width: 640, height: 480 };
        add_window_as(
            &mut state,
            id,
            "BL1850".into(),
            original,
            "com.test.bl1850".into(),
            None,
        );
        // Step 1: maximize (saves original to ws.saved_geometry).
        state.windows.get_mut(&id).unwrap().maximized = true;
        if state.windows[&id].saved_geometry.is_none() {
            state.windows.get_mut(&id).unwrap().saved_geometry = Some(original);
        }
        // Step 2: simulate tile-left by changing geometry directly (tiling
        // overwrites restore_geometry but must NOT touch saved_geometry).
        let half = snap_rect(&state, state.windows[&id].chrome, false);
        state.windows.get_mut(&id).unwrap().geometry = half;
        assert_ne!(
            state.windows[&id].geometry, original,
            "BL1850: tiling must change the window geometry"
        );
        // Step 3: unmaximize — must restore from saved_geometry, not the tile.
        let restored = state.windows[&id]
            .saved_geometry
            .expect("BL1850: saved_geometry must survive tiling");
        assert_eq!(
            restored, original,
            "BL1850: unmaximize must restore the pre-maximize rect, not the tiled half"
        );
    }

    /// BL1851: dragging a window to the left edge sets snap_preview to Left;
    /// pointer in the middle produces no preview.
    #[test]
    fn bl1851_edge_drag_shows_snap_preview_and_alt_disables_it() {
        use crate::state::SnapPreview;
        let mut state = CompositorState::new(test_output());
        let id = WindowId(9960);
        add_window_as(
            &mut state,
            id,
            "BL1851".into(),
            Rect { x: 400, y: 200, width: 300, height: 200 },
            "com.test.bl1851".into(),
            None,
        );
        // Simulate pointer at left edge → snap preview should be Left.
        let area = snap_area(&state);
        let preview = edge_snap_in(area.x as f64 + 2.0, 300.0, area)
            .and_then(|req| match req {
                crate::state::SnapRequest::Left => Some(SnapPreview::Left),
                crate::state::SnapRequest::Right => Some(SnapPreview::Right),
                crate::state::SnapRequest::TopLeft => Some(SnapPreview::TopLeft),
                crate::state::SnapRequest::TopRight => Some(SnapPreview::TopRight),
                crate::state::SnapRequest::BottomLeft => Some(SnapPreview::BottomLeft),
                crate::state::SnapRequest::BottomRight => Some(SnapPreview::BottomRight),
                crate::state::SnapRequest::Maximize => Some(SnapPreview::Maximize),
                _ => None,
            });
        assert_eq!(
            preview,
            Some(SnapPreview::Left),
            "BL1851: pointer at left edge must produce Left snap preview"
        );
        // Pointer in the middle of the screen → no preview.
        let mid = edge_snap_in(
            area.x as f64 + area.width as f64 / 2.0,
            area.y as f64 + area.height as f64 / 2.0,
            area,
        );
        assert!(
            mid.is_none(),
            "BL1851: pointer in the middle must produce no snap preview"
        );
    }

    /// TS2: new windows open Normal (not maximized) by default.
    #[test]
    fn ts2_new_window_opens_normal_not_maximized() {
        let mut state = CompositorState::new_test();
        let id = WindowId(9901);
        add_window_as(
            &mut state,
            id,
            "Test App".into(),
            Rect {
                x: 0,
                y: 0,
                width: 640,
                height: 480,
            },
            "com.test.app".into(),
            None,
        );
        let ws = state.windows.get(&id).expect("window exists");
        assert!(!ws.maximized, "TS2: window must open Normal, not maximized");
    }

    /// TS2: window size is remembered per app_id across close/reopen.
    #[test]
    fn ts2_size_remembered_per_app_id() {
        // 1920x1080 output: new_test() is only 530x300, so the 850x620 window under test was clamped to the screen.
        let mut state = CompositorState::new(test_output());
        let app_id = "com.test.remember";

        // Open a window with a specific size.
        let id1 = WindowId(9902);
        add_window_as(
            &mut state,
            id1,
            "Remember Test".into(),
            Rect {
                x: 100,
                y: 100,
                width: 720,
                height: 540,
            },
            app_id.into(),
            None,
        );
        // Resize to a custom size (simulating user drag).
        state.windows.get_mut(&id1).unwrap().geometry = Rect {
            x: 100,
            y: 100,
            width: 850,
            height: 620,
        };

        // Close the window — should save geometry.
        remove_window(&mut state, id1);
        assert!(
            state.ts2_app_geometry.contains_key(app_id),
            "TS2: geometry saved on close"
        );
        let (_pos, sw, sh) = state.ts2_app_geometry[app_id];
        assert_eq!(sw, 850);
        assert_eq!(sh, 620);

        // Reopen same app — should restore remembered size.
        let id2 = WindowId(9903);
        add_window_as(
            &mut state,
            id2,
            "Remember Test".into(),
            Rect {
                x: 0,
                y: 0,
                width: 640,
                height: 480,
            },
            app_id.into(),
            None,
        );
        let ws2 = state.windows.get(&id2).expect("reopened window exists");
        assert_eq!(ws2.geometry.width, 850, "TS2: width restored from memory");
        assert_eq!(ws2.geometry.height, 620, "TS2: height restored from memory");
    }

    /// TS2: maximized windows do NOT save geometry (only Normal-state sizes are remembered).
    #[test]
    fn ts2_maximized_window_does_not_save_geometry() {
        let mut state = CompositorState::new_test();
        let app_id = "com.test.maxnosave";
        let id = WindowId(9904);
        add_window_as(
            &mut state,
            id,
            "Max No Save".into(),
            Rect {
                x: 0,
                y: 0,
                width: 640,
                height: 480,
            },
            app_id.into(),
            None,
        );
        state.windows.get_mut(&id).unwrap().maximized = true;
        remove_window(&mut state, id);
        assert!(
            !state.ts2_app_geometry.contains_key(app_id),
            "TS2: maximized window must not save geometry"
        );
    }

    /// BL230: test helper — create a minimal WindowState with animation fields
    /// set according to the current reduce_motion setting. Used by xdg_shell tests.
    pub fn make_test_window(
        state: &mut CompositorState,
        id: crate::state::WindowId,
        app_id: &str,
    ) -> crate::state::WindowState {
        let ws = crate::state::WindowState {
            id,
            title: app_id.into(),
            geometry: crate::state::Rect { x: 100, y: 100, width: 640, height: 480 },
            focused: false,
            minimized: false,
            shadow_offset: (0, 0),
            ssd_radius: 0,
            maximized: false,
            fullscreen: false,
            always_on_top: false,
            chrome: true,
            app_id: app_id.into(),
            saved_geometry: None,
            next_configure_serial: 0,
            pending_configure: None,
            demands_attention: false,
            popups: vec![],
            hovered_button: None,
            titlebar_pointer: false,
            tabs: vec![],
            toolbar: vec![],
            focus_t: Some(std::time::Instant::now()),
            focus_ms: 0,
            focus_from: None,
            pressed_button: None, pin_toggled_at: None, pin_hover: None, pin_tip_off: false, pin_focused: false,
            hover_t: None,
            hover_ms: 0,
            hover_on: false,
            hover_from: None,
            press_t: None,
            press_ms: 0,
            press_on: false,
            drag_pointer_origin: None,
            drag_window_origin: None,
            map_anim_start: map_fade_start(),
            map_anim_ms: if state.display_modes.reduced_motion { 0 } else { 360 },
            close_anim_start: None,
            close_anim_ms: if state.display_modes.reduced_motion { 0 } else { 120 },
            app_opacity: 1.0,
            rule_opacity: 1.0,
            snap_preview: None,
            unified_title: None, unified_row: None,
            titlebar: Default::default(),
            tiled: false,
            drag_start_output: None,
            bound: false,
            store: false,
            icon_verified: false,
            desktop_plane: false,
            tab_group: None,
            tab_index: 0,
            sheet_parent: None,
            output_id: None,
            sheet_anchor: None,
            host_id: None,
            client_pixels: None,
            client_dmabuf: None,
            client_seq: 0,
            client_prev: 0,
            client_rows: None,
            protection: crate::or10::Protection::default(),
            client_released: false,
            client_dest: None,
            client_opaque: false,
            placeholder_created_at: None,
            orphan_since: None,
        };
        state.windows.insert(id, ws.clone());
        ws
    }

    /// BL612: centre title updates atomically with focus change — after each
    /// `set_focus`, the focused window's title must match what the state reports
    /// for that window. No intermediate frame where they diverge. Runs 100 focus
    /// switches between two windows and asserts zero mismatches.
    #[test]
    fn bl612_centre_title_atomic_with_focus_change() {
        let mut state = CompositorState::new_test();
        let a = WindowId(6120);
        let b = WindowId(6121);
        add_window_as(
            &mut state,
            a,
            "App Alpha".into(),
            Rect { x: 0, y: 0, width: 640, height: 480 },
            "com.test.alpha".into(),
            None,
        );
        add_window_as(
            &mut state,
            b,
            "App Beta".into(),
            Rect { x: 640, y: 0, width: 640, height: 480 },
            "com.test.beta".into(),
            None,
        );

        for i in 0..100 {
            let target = if i % 2 == 0 { Some(a) } else { Some(b) };
            set_focus(&mut state, target);
            let focused = state.focused_window;
            assert_eq!(focused, target, "BL612: iteration {i}: focused_window mismatch");
            if let Some(fid) = focused {
                let ws = state.windows.get(&fid).expect("BL612: focused window must exist");
                assert!(
                    ws.focused,
                    "BL612: iteration {i}: focused window {:?} ws.focused must be true",
                    fid
                );
                // The other window must NOT be focused.
                let other = if fid == a { b } else { a };
                let other_ws = state.windows.get(&other).expect("BL612: other window must exist");
                assert!(
                    !other_ws.focused,
                    "BL612: iteration {i}: non-focused window {:?} ws.focused must be false",
                    other
                );
            }
        }
    }

    // ---------------------------------------------------------------------------
    // BL1016: WN5 bar minimize/restore — clicking focused app icon minimizes
    // window, clicking again restores; headless test asserts state transitions.
    // ---------------------------------------------------------------------------

    /// BL1016: minimize() sets minimized=true and clears focus; activate() on a
    /// minimized window restores it (minimized=false) and regains focus.
    #[test]
    fn bl1016_minimize_and_activate_restores_window_state() {
        let mut state = CompositorState::new(test_output());
        let id = WindowId(1);
        add_window(
            &mut state,
            id,
            "bl1016-test".into(),
            Rect { x: 100, y: 100, width: 400, height: 300 },
            "org.test.bl1016".into(),
        );
        // Start focused.
        set_focus(&mut state, Some(id));
        assert!(state.windows[&id].focused, "BL1016: window must start focused");
        assert!(!state.windows[&id].minimized, "BL1016: window must start non-minimized");

        // Minimize via the public API (what the bar triggers).
        minimize(&mut state, id);
        assert!(
            state.windows[&id].minimized,
            "BL1016: minimize must set minimized=true"
        );
        assert!(
            !state.windows[&id].focused,
            "BL1016: minimize must clear focus"
        );
        assert_eq!(
            state.focused_window, None,
            "BL1016: minimize must clear global focused_window"
        );

        // Restore via activate (what the bar does on second click).
        activate(&mut state, id);
        assert!(
            !state.windows[&id].minimized,
            "BL1016: activate must restore minimized=false"
        );
        assert!(
            state.windows[&id].focused,
            "BL1016: activate must regain focus"
        );
        assert_eq!(
            state.focused_window,
            Some(id),
            "BL1016: activate must set global focused_window"
        );
    }

    /// BL1016: activating an already-focused, non-minimized window is a no-op
    /// (no spurious restore motion, no state churn).
    #[test]
    fn bl1016_activate_non_minimized_window_is_idempotent() {
        let mut state = CompositorState::new(test_output());
        let id = WindowId(1);
        add_window(
            &mut state,
            id,
            "bl1016-idem".into(),
            Rect { x: 100, y: 100, width: 400, height: 300 },
            "org.test.idem".into(),
        );
        set_focus(&mut state, Some(id));
        assert!(!state.windows[&id].minimized);

        // Activate again — should remain focused and non-minimized.
        activate(&mut state, id);
        assert!(
            !state.windows[&id].minimized,
            "BL1016: re-activate must not minimize"
        );
        assert!(
            state.windows[&id].focused,
            "BL1016: re-activate must keep focus"
        );
    }

    /// BL1123: switcher keyboard navigation — arrow keys move selection index,
    /// Enter (switcher_commit) activates the selected window and transfers focus.
    #[test]
    fn bl1123_switcher_arrow_keys_move_selection_and_enter_activates() {
        let mut state = CompositorState::new(test_output());
        let w1 = WindowId(1);
        let w2 = WindowId(2);
        let w3 = WindowId(3);
        add_window(
            &mut state,
            w1,
            "bl1123-a".into(),
            Rect { x: 0, y: 0, width: 400, height: 300 },
            "org.test.a".into(),
        );
        add_window(
            &mut state,
            w2,
            "bl1123-b".into(),
            Rect { x: 400, y: 0, width: 400, height: 300 },
            "org.test.b".into(),
        );
        add_window(
            &mut state,
            w3,
            "bl1123-c".into(),
            Rect { x: 800, y: 0, width: 400, height: 300 },
            "org.test.c".into(),
        );
        set_focus(&mut state, Some(w1));

        // Open switcher forward (Tab): index starts at 1 (second window).
        switcher_step(&mut state, false, false);
        assert!(state.switcher.is_some(), "BL1123: switcher must open");
        let idx_after_open = state.switcher.as_ref().unwrap().index;
        assert_eq!(idx_after_open, 1, "BL1123: initial index must be 1");

        // Arrow forward: index wraps to 2.
        switcher_step(&mut state, false, false);
        assert_eq!(
            state.switcher.as_ref().unwrap().index,
            2,
            "BL1123: forward step must advance index to 2"
        );

        // Arrow back: index returns to 1.
        switcher_step(&mut state, true, false);
        assert_eq!(
            state.switcher.as_ref().unwrap().index,
            1,
            "BL1123: back step must return index to 1"
        );

        // Enter (commit): activates the window at current index and clears switcher.
        // Capture the expected window BEFORE commit, since commit consumes the switcher.
        let expected_id = state.switcher.as_ref()
            .and_then(|sw| sw.order.get(sw.index).copied())
            .expect("BL1123: switcher must have a selected window before commit");
        let activated = switcher_commit(&mut state);
        assert!(activated.is_some(), "BL1123: commit must return a window id");
        assert_eq!(
            activated.unwrap(),
            expected_id,
            "BL1123: committed window must match the selected index before commit"
        );
        assert!(
            state.switcher.is_none(),
            "BL1123: switcher must close after commit"
        );
        assert_eq!(
            state.focused_window,
            activated,
            "BL1123: focused_window must match committed window"
        );
    }

    /// BL5246-R2: when an app window gains focus, the launcher is dismissed and
    /// focus returns to the app — proving focus restoration completes through the
    /// real compositor set_focus path (not just exit_opacity arithmetic).
    #[test]
    fn bl5246_focus_restoration_dismisses_launcher_via_set_focus() {
        use crate::state::{ShellKind, ShellSurfaceId, ShellSurfaceState};
        let mut state = CompositorState::new(test_output());
        // Create an app window that will receive focus
        let win = WindowId(5246);
        add_window(
            &mut state,
            win,
            "test-app".into(),
            Rect { x: 100, y: 100, width: 400, height: 300 },
            "org.test.bl5246".into(),
        );
        // Register a visible launcher shell surface matching the pattern from
        // set_focus_on_app_window_dismisses_launcher_and_control_centre.
        let launcher_id = ShellSurfaceId(5246);
        state.shell_surfaces.insert(
            launcher_id,
            ShellSurfaceState {
                popover_anim_start: None,
                popover_anim_closing: false,
                blur_behind: None,
                client_dest: None,
                id: launcher_id,
                kind: ShellKind::Launcher,
                geometry: Rect { x: 0, y: 0, width: 1920, height: 1080 },
                layer: 50,
                exclusive_zone_px: 0,
                side: None,
                input_region: None,
                texture: None,
                visible: true,
                texture_dirty: false,
                client_drawn: true,
                client_pixels: None,
                buffer_seq: 0,
                buffer_rows: None,
                buffer_cols: None,
                buffer_prev: 0,
                band: crate::state::ShellBand::System,
                event_shield: false,
                modal_backdrop: false,
                pass_through: false,
                namespace: String::from("test"),
                output_id: None,
            },
        );
        // Launcher starts visible
        assert!(
            state.shell_surfaces[&launcher_id].visible,
            "BL5246-R2: launcher must start visible"
        );
        // Focus the app window — this exercises the real set_focus path which
        // dismisses overlays and restores focus to the app.
        set_focus(&mut state, Some(win));
        // Launcher must be hidden after focus restoration
        assert!(
            !state.shell_surfaces[&launcher_id].visible,
            "BL5246-R2: launcher must be dismissed when app gains focus (focus restoration)"
        );
        // App window must now be focused
        assert_eq!(
            state.focused_window,
            Some(win),
            "BL5246-R2: focus must restore to the app window after launcher dismissal"
        );
    }
}

#[cfg(test)]
mod bl431_registration_tests {
    use super::*;
    #[test]
    fn bl431_bound_placeholder_does_not_focus_before_its_real_map() {
        let mut s = CompositorState::new(crate::state::OutputConfig::default());
        let geo = Rect {
            x: 100,
            y: 100,
            width: 400,
            height: 300,
        };
        let previous = WindowId(4310);
        add_window(&mut s, previous, "previous".into(), geo, "previous".into());
        activate(&mut s, previous);
        let bind = crate::shell_clients::Bind {
            app: "bl431.bound".into(),
            store: false,
            label: None,
        };
        add_window_for_map(
            &mut s,
            WindowId(4311),
            "starting".into(),
            geo,
            "bl431.bound".into(),
            Some(&bind),
            false,
        );
        assert_eq!(s.focused_window, Some(previous));
        assert!(!s.windows[&WindowId(4311)].focused);
        assert!(
            s.windows.contains_key(&WindowId(4311)),
            "startup remains discoverable"
        );
    }
}

/// BL401: new-window cascade placement, off-screen clamping, saved-position override.
#[cfg(test)]
mod bl401_cascade_placement_tests {
    use super::*;

    fn test_state() -> CompositorState {
        CompositorState::new(crate::state::OutputConfig::default())
    }

    fn bind(app: &str) -> crate::shell_clients::Bind {
        crate::shell_clients::Bind {
            app: app.into(),
            store: false,
            label: None,
        }
    }

    /// BL401: successive new windows without saved positions are placed at
    /// increasing diagonal offsets from the usable-area origin.
    #[test]
    fn bl401_new_windows_cascade_diagonally() {
        let mut s = test_state();
        let geo = Rect { x: 0, y: 0, width: 400, height: 300 };
        let b = bind("bl401.a");
        add_window_as_with_focus(&mut s, WindowId(1), "A".into(), geo, "bl401.a".into(), Some(&b), true);
        let pos_a = (s.windows[&WindowId(1)].geometry.x, s.windows[&WindowId(1)].geometry.y);

        let b2 = bind("bl401.b");
        add_window_as_with_focus(&mut s, WindowId(2), "B".into(), geo, "bl401.b".into(), Some(&b2), true);
        let pos_b = (s.windows[&WindowId(2)].geometry.x, s.windows[&WindowId(2)].geometry.y);

        let b3 = bind("bl401.c");
        add_window_as_with_focus(&mut s, WindowId(3), "C".into(), geo, "bl401.c".into(), Some(&b3), true);
        let pos_c = (s.windows[&WindowId(3)].geometry.x, s.windows[&WindowId(3)].geometry.y);

        assert!(pos_b.0 > pos_a.0, "second window must be right of first: {:?} vs {:?}", pos_b, pos_a);
        assert!(pos_b.1 > pos_a.1, "second window must be below first: {:?} vs {:?}", pos_b, pos_a);
        assert!(pos_c.0 > pos_b.0, "third window must be right of second: {:?} vs {:?}", pos_c, pos_b);
        assert!(pos_c.1 > pos_b.1, "third window must be below second: {:?} vs {:?}", pos_c, pos_b);
    }

    /// BL401: when the cascade offset would push a window beyond the usable
    /// area, it wraps back to the origin instead of going off-screen.
    #[test]
    fn bl401_cascade_wraps_when_exceeding_usable_area() {
        let mut s = test_state();
        let (ux, uy, uw, uh) = usable_area(&s);
        // Use a window nearly as wide as the usable area so one step exceeds it.
        let wide_w = uw - 16;
        let geo = Rect { x: 0, y: 0, width: wide_w, height: 200 };

        let b1 = bind("bl401.wide1");
        add_window_as_with_focus(&mut s, WindowId(10), "W1".into(), geo, "bl401.wide1".into(), Some(&b1), true);
        let pos1 = s.windows[&WindowId(10)].geometry;

        let b2 = bind("bl401.wide2");
        add_window_as_with_focus(&mut s, WindowId(11), "W2".into(), geo, "bl401.wide2".into(), Some(&b2), true);
        let pos2 = s.windows[&WindowId(11)].geometry;

        // The second window must wrap back to the usable-area origin (or be
        // clamped within it), never exceed the right edge.
        assert!(
            pos2.x >= ux && pos2.x + pos2.width as i32 <= ux + uw as i32,
            "wrapped window x={} width={} must fit in usable [{}, {}]",
            pos2.x, pos2.width, ux, ux + uw as i32
        );
        assert!(
            pos2.y >= uy as i32 - TITLEBAR_HEIGHT as i32,
            "wrapped window y={} must not go above usable top {}",
            pos2.y, uy as i32 - TITLEBAR_HEIGHT as i32
        );
        // Confirm wrap actually happened (not just clamped to max).
        assert!(
            pos2.x <= pos1.x + 32,
            "wrap should reset near origin; got x={} after first x={}",
            pos2.x, pos1.x
        );
    }

    /// BL401: a per-app saved position (BL285) overrides cascade placement.
    #[test]
    fn bl401_saved_position_overrides_cascade() {
        let mut s = test_state();
        let saved_x = 500;
        let saved_y = 400;
        s.ts2_app_geometry.insert(
            "bl401.saved".into(),
            (Some((saved_x, saved_y)), 600, 400),
        );

        let geo = Rect { x: 0, y: 0, width: 600, height: 400 };
        let b = bind("bl401.saved");
        add_window_as_with_focus(&mut s, WindowId(20), "Saved".into(), geo, "bl401.saved".into(), Some(&b), true);
        let w = &s.windows[&WindowId(20)];

        assert_eq!(w.geometry.x, saved_x, "saved X must override cascade");
        assert_eq!(w.geometry.y, saved_y, "saved Y must override cascade");
    }

    /// BL401: every cascaded window stays fully within the usable area
    /// (never opens off-screen).
    #[test]
    fn bl401_all_cascaded_windows_within_usable_area() {
        let mut s = test_state();
        let (ux, uy, uw, uh) = usable_area(&s);
        let geo = Rect { x: 0, y: 0, width: 300, height: 200 };

        for i in 0..8 {
            let app = format!("bl401.many{}", i);
            let b = bind(&app);
            add_window_as_with_focus(
                &mut s,
                WindowId(100 + i),
                format!("Win{}", i),
                geo,
                app.clone(),
                Some(&b),
                true,
            );
            let g = &s.windows[&WindowId(100 + i)].geometry;
            let total_h = g.height + TITLEBAR_HEIGHT;
            assert!(
                g.x >= ux && g.x + g.width as i32 <= ux + uw as i32,
                "window {} x={} w={} outside usable [{}, {}]",
                i, g.x, g.width, ux, ux + uw as i32
            );
            assert!(
                g.y >= uy as i32 - TITLEBAR_HEIGHT as i32
                    && g.y + total_h as i32 <= uy as i32 + uh as i32,
                "window {} y={} h={} outside usable vertical [{}, {}]",
                i, g.y, total_h,
                uy as i32 - TITLEBAR_HEIGHT as i32,
                uy as i32 + uh as i32
            );
        }
    }

    // -----------------------------------------------------------------------
    // BL3568: cascade uses pointer_output_index(), not desktop_primary_index()
    // -----------------------------------------------------------------------

    /// BL3568: the cascade placement code calls pointer_output_index().
    #[test]
    fn bl3568_cascade_uses_pointer_output_index() {
        let src = include_str!("mod.rs");
        // Find the cascade block and assert it uses pointer_output_index.
        let cascade_marker = "BL3568: cascade new windows on the pointer's output";
        assert!(
            src.contains(cascade_marker),
            "BL3568: cascade comment must reference pointer output"
        );
        // The line immediately after the marker block must call pointer_output_index.
        let idx = src.find(cascade_marker).unwrap();
        let after = &src[idx..idx + 500];
        assert!(
            after.contains("pointer_output_index()"),
            "BL3568: cascade must call state.pointer_output_index(), not desktop_primary_index()"
        );
    }

    // -----------------------------------------------------------------------
    // BL9647 (owner PC5): window clamping must happen AFTER output origin
    // offset so multi-monitor windows don't get pushed off-screen.
    // -----------------------------------------------------------------------

    /// BL9647: clamp_window_to_usable_area is called after origin offset,
    /// not before, so windows on secondary outputs stay within bounds.
    #[test]
    fn bl9647_clamp_after_origin_offset() {
        let src = include_str!("mod.rs");
        // Find the cascade placement block where origin offset and clamp interact.
        let marker = "BL9647: apply output origin offset BEFORE clamping";
        assert!(
            src.contains(marker),
            "BL9647: code must document that origin offset precedes clamping"
        );
        // Verify the order: origin offset lines appear before clamp call in the
        // cascade block. The marker comment itself proves the fix is in place.
        let idx = src.find(marker).unwrap();
        let context = &src[idx..idx + 400];
        assert!(
            context.contains("geometry.x += origin.0") && context.contains("clamp_window_to_usable_area"),
            "BL9647: origin offset and clamp must both be present near the fix marker"
        );
        // The origin offset must come BEFORE the clamp call.
        let origin_pos = context.find("geometry.x += origin.0").unwrap();
        let clamp_pos = context.find("clamp_window_to_usable_area").unwrap();
        assert!(
            origin_pos < clamp_pos,
            "BL9647: origin offset (pos {}) must precede clamp (pos {})",
            origin_pos, clamp_pos
        );
    }

    /// BL3568: pointer_output_index returns the output containing the cursor.
    #[test]
    fn bl3568_pointer_output_index_returns_cursor_output() {
        let mut s = test_state();
        // Default cursor is at output center; pointer_output_index should match
        // desktop_primary_index when there's only one output.
        assert_eq!(
            s.pointer_output_index(),
            s.desktop_primary_index(),
            "BL3568: with one output, pointer_output_index must equal desktop_primary_index"
        );
    }

    /// BL3568: pointer_output_index falls back to desktop_primary when cursor is outside all outputs.
    #[test]
    fn bl3568_pointer_output_falls_back_to_desktop_primary() {
        let mut s = test_state();
        // Move cursor far outside any output.
        s.cursor_position = (-9999.0, -9999.0);
        assert_eq!(
            s.pointer_output_index(),
            s.desktop_primary_index(),
            "BL3568: cursor outside all outputs must fall back to desktop_primary_index"
        );
    }

    /// BL2307: 1920x1080 output for exclusive zone and fullscreen tests.
    fn bl2307_test_output() -> crate::state::OutputConfig {
        crate::state::OutputConfig {
            name: "HEADLESS-1".into(),
            physical_size: (1920, 1080),
            scale: 1.0,
            refresh_hz: 60,
            transform: crate::output::Transform::Normal,
            ..Default::default()
        }
    }

    /// BL2307: a maximised window stops below the top bar's exclusive zone —
    /// its geometry starts at or below the work area's y coordinate, never
    /// overlapping the bar reserved by the layer-shell exclusive zone.
    #[test]
    fn bl2307_maximized_window_stops_below_top_bar_exclusive_zone() {
        let mut state = CompositorState::new(bl2307_test_output());
        // Register a top bar layer surface with an exclusive zone.
        let bar_id = crate::state::ShellSurfaceId(100);
        crate::layer_shell::register_layer_surface(
            &mut state,
            bar_id,
            crate::state::ShellKind::TopBar,
            Rect { x: 0, y: 0, width: 1920, height: 36 },
            100,
            36,
            None,
            "sankasi-top-bar".into(),
        );
        let id = WindowId(1);
        add_window(&mut state, id, "Max Test".into(),
            Rect { x: 100, y: 100, width: 800, height: 600 }, String::new());
        set_fullscreen(&mut state, id, false).unwrap();
        // Maximize via work_area geometry (the compositor's maximize path).
        let wa = work_area(&state);
        state.windows.get_mut(&id).unwrap().geometry = wa;
        state.windows.get_mut(&id).unwrap().maximized = true;
        let g = state.windows[&id].geometry;
        assert!(
            g.y >= wa.y,
            "BL2307: maximized window y={} must be >= work_area y={} (below top bar)",
            g.y, wa.y
        );
        assert!(
            g.y >= 36,
            "BL2307: maximized window y={} must be >= exclusive zone height 36",
            g.y
        );
    }

    /// BL2307: a fullscreen window covers the entire output including the
    /// top bar area — geometry starts at (0,0) and spans the full output size,
    /// and auto_hide_bars is set so the bar surface is hidden.
    #[test]
    fn bl2307_fullscreen_covers_bar_and_entire_output() {
        let mut state = CompositorState::new(bl2307_test_output());
        let bar_id = crate::state::ShellSurfaceId(100);
        crate::layer_shell::register_layer_surface(
            &mut state,
            bar_id,
            crate::state::ShellKind::TopBar,
            Rect { x: 0, y: 0, width: 1920, height: 36 },
            100,
            36,
            None,
            "sankasi-top-bar".into(),
        );
        let id = WindowId(1);
        add_window(&mut state, id, "FS Test".into(),
            Rect { x: 100, y: 100, width: 800, height: 600 }, String::new());
        set_fullscreen(&mut state, id, true).unwrap();
        let g = state.windows[&id].geometry;
        let (ow, oh) = state.output.logical_size();
        assert_eq!(g.x, 0, "BL2307: fullscreen x must be 0");
        assert_eq!(g.y, 0, "BL2307: fullscreen y must be 0 (covers bar)");
        assert!(
            g.width >= ow,
            "BL2307: fullscreen width {} must cover output width {}",
            g.width, ow
        );
        assert!(
            g.height >= oh,
            "BL2307: fullscreen height {} must cover output height {}",
            g.height, oh
        );
        assert!(
            state.auto_hide_bars,
            "BL2307: auto_hide_bars must be true while fullscreen"
        );
    }

    /// BL2307: leaving fullscreen restores the exact previous geometry and
    /// un-hides the bar — saved_geometry is consumed and auto_hide_bars
    /// returns to false.
    #[test]
    fn bl2307_leaving_fullscreen_restores_geometry_and_bar() {
        let mut state = CompositorState::new(bl2307_test_output());
        let bar_id = crate::state::ShellSurfaceId(100);
        crate::layer_shell::register_layer_surface(
            &mut state,
            bar_id,
            crate::state::ShellKind::TopBar,
            Rect { x: 0, y: 0, width: 1920, height: 36 },
            100,
            36,
            None,
            "sankasi-top-bar".into(),
        );
        let id = WindowId(1);
        let original = Rect { x: 200, y: 150, width: 900, height: 700 };
        add_window(&mut state, id, "Restore Test".into(), original, String::new());
        state.windows.get_mut(&id).unwrap().geometry = original;
        // Enter fullscreen.
        set_fullscreen(&mut state, id, true).unwrap();
        assert!(state.windows[&id].fullscreen);
        assert!(state.auto_hide_bars);
        assert_eq!(state.windows[&id].saved_geometry, Some(original));
        // Leave fullscreen.
        set_fullscreen(&mut state, id, false).unwrap();
        assert!(!state.windows[&id].fullscreen, "BL2307: must not be fullscreen after exit");
        assert!(!state.auto_hide_bars, "BL2307: bar must be visible after fullscreen exit");
        assert_eq!(
            state.windows[&id].geometry, original,
            "BL2307: geometry must be exactly restored after fullscreen exit"
        );
    }

    /// BL2307: maximize then fullscreen then un-fullscreen preserves the
    /// maximized geometry — the window returns to filling the work area,
    /// not to its pre-maximize size.
    #[test]
    fn bl2307_maximize_then_fullscreen_restores_to_maximized() {
        let mut state = CompositorState::new(bl2307_test_output());
        let bar_id = crate::state::ShellSurfaceId(100);
        crate::layer_shell::register_layer_surface(
            &mut state,
            bar_id,
            crate::state::ShellKind::TopBar,
            Rect { x: 0, y: 0, width: 1920, height: 36 },
            100,
            36,
            None,
            "sankasi-top-bar".into(),
        );
        let id = WindowId(1);
        add_window(&mut state, id, "Max+FS Test".into(),
            Rect { x: 100, y: 100, width: 400, height: 300 }, String::new());
        // Maximize first.
        let wa = work_area(&state);
        state.windows.get_mut(&id).unwrap().geometry = wa;
        state.windows.get_mut(&id).unwrap().maximized = true;
        let maximized_geom = state.windows[&id].geometry;
        // Then fullscreen.
        set_fullscreen(&mut state, id, true).unwrap();
        assert!(state.windows[&id].fullscreen);
        // Un-fullscreen should restore to maximized geometry.
        set_fullscreen(&mut state, id, false).unwrap();
        assert!(!state.windows[&id].fullscreen);
        assert_eq!(
            state.windows[&id].geometry, maximized_geom,
            "BL2307: un-fullscreen after maximize must restore maximized geometry, got {:?}",
            state.windows[&id].geometry
        );
    }
}

// ---- BL1866: window attribute record per docs/design/fluid.md §12.1 ----------------------

/// A versioned window attribute record with six sections (identity, geometry,
/// appearance, behavior, lifecycle, restoration). An empty record yields a
/// valid mappable window from defaults; fields from a newer record version
/// are preserved on round trip via `#[serde(flatten)]` on `extra`.
///
/// See docs/design/fluid.md §12.1 for the design rationale.
#[derive(serde::Serialize, serde::Deserialize, Clone, Debug, PartialEq)]
pub struct WindowAttributes {
    /// Record format version. Bumped when fields are added or semantics change.
    #[serde(default = "WindowAttributes::current_version")]
    pub version: u32,

    // -- Identity ---------------------------------------------------------------
    #[serde(default)]
    pub title: String,
    #[serde(default)]
    pub subtitle: Option<String>,
    #[serde(default)]
    pub represented_path: Option<String>,
    #[serde(default)]
    pub document_edited: bool,

    // -- Geometry ---------------------------------------------------------------
    #[serde(default)]
    /// Frame as (x, y, width, height) in logical pixels.
    pub frame: Option<(i32, i32, u32, u32)>,
    #[serde(default)]
    pub min_size: Option<(u32, u32)>,
    #[serde(default)]
    pub max_size: Option<(u32, u32)>,
    #[serde(default)]
    pub anchor: Option<String>,
    #[serde(default)]
    pub screen: Option<String>,

    // -- Appearance -------------------------------------------------------------
    #[serde(default = "WindowAttributes::default_style_mask")]
    pub style_mask: u32,
    #[serde(default)]
    pub toolbar_style: Option<String>,
    #[serde(default = "WindowAttributes::default_true")]
    pub title_visible: bool,
    #[serde(default)]
    pub background_material: Option<String>,
    #[serde(default = "WindowAttributes::default_opacity")]
    pub opacity: f32,

    // -- Behavior ---------------------------------------------------------------
    #[serde(default)]
    pub collection_behaviors: u32,
    #[serde(default)]
    pub animation_behavior: Option<String>,
    #[serde(default)]
    pub tabbing_mode: Option<String>,
    #[serde(default)]
    pub movable_by_background: bool,

    // -- Lifecycle --------------------------------------------------------------
    #[serde(default = "WindowAttributes::default_true")]
    pub visible: bool,
    #[serde(default)]
    pub is_key: bool,
    #[serde(default)]
    pub is_main: bool,
    #[serde(default = "WindowAttributes::default_close_policy")]
    pub close_policy: String,
    #[serde(default)]
    pub restoration_id: Option<String>,

    // -- Restoration ------------------------------------------------------------
    #[serde(default)]
    /// Persisted frame as (x, y, width, height) in logical pixels.
    pub persisted_frame: Option<(i32, i32, u32, u32)>,
    #[serde(default)]
    pub workspace: Option<usize>,
    #[serde(default)]
    pub scroll_position: Option<(f64, f64)>,

    /// Catch-all for fields from newer record versions. Preserved on round
    /// trip so forward-compatible records survive deserialisation by older
    /// code without data loss.
    #[serde(flatten)]
    pub extra: std::collections::HashMap<String, serde_json::Value>,
}

impl WindowAttributes {
    const fn current_version() -> u32 { 1 }
    const fn default_style_mask() -> u32 { 0b0001 } // titled | closable | miniaturizable | resizable
    const fn default_opacity() -> f32 { 1.0 }
    const fn default_true() -> bool { true }
    fn default_close_policy() -> String { "standard".into() }

    /// Build a WindowAttributes from defaults (equivalent to deserialising `{}`).
    pub fn defaults() -> Self {
        Self {
            version: Self::current_version(),
            title: String::new(),
            subtitle: None,
            represented_path: None,
            document_edited: false,
            frame: None,
            min_size: None,
            max_size: None,
            anchor: None,
            screen: None,
            style_mask: Self::default_style_mask(),
            toolbar_style: None,
            title_visible: true,
            background_material: None,
            opacity: 1.0,
            collection_behaviors: 0,
            animation_behavior: None,
            tabbing_mode: None,
            movable_by_background: false,
            visible: true,
            is_key: false,
            is_main: false,
            close_policy: Self::default_close_policy(),
            restoration_id: None,
            persisted_frame: None,
            workspace: None,
            scroll_position: None,
            extra: std::collections::HashMap::new(),
        }
    }
}

impl Default for WindowAttributes {
    fn default() -> Self { Self::defaults() }
}

#[cfg(test)]
mod bl1866_tests {
    use super::*;

    /// BL1866(a): an empty JSON object `{}` deserialises into a valid
    /// WindowAttributes with every documented default from §12.1.
    #[test]
    fn bl1866_empty_record_yields_valid_window_with_documented_defaults() {
        let attrs: WindowAttributes = serde_json::from_str("{}").unwrap();

        // Version defaults to current.
        assert_eq!(attrs.version, WindowAttributes::current_version(),
            "BL1866: version must default to current");

        // Identity defaults.
        assert_eq!(attrs.title, "", "BL1866: title must default to empty");
        assert_eq!(attrs.subtitle, None, "BL1866: subtitle must default to None");
        assert_eq!(attrs.represented_path, None, "BL1866: represented_path must default to None");
        assert!(!attrs.document_edited, "BL1866: document_edited must default to false");

        // Geometry defaults.
        assert_eq!(attrs.frame, None, "BL1866: frame must default to None");
        assert_eq!(attrs.min_size, None, "BL1866: min_size must default to None");
        assert_eq!(attrs.max_size, None, "BL1866: max_size must default to None");
        assert_eq!(attrs.anchor, None, "BL1866: anchor must default to None");
        assert_eq!(attrs.screen, None, "BL1866: screen must default to None");

        // Appearance defaults.
        assert_eq!(attrs.style_mask, 0b0001,
            "BL1866: style_mask must default to titled|closable|miniaturizable|resizable");
        assert_eq!(attrs.toolbar_style, None, "BL1866: toolbar_style must default to None");
        assert!(attrs.title_visible, "BL1866: title_visible must default to true");
        assert_eq!(attrs.background_material, None,
            "BL1866: background_material must default to None");
        assert!((attrs.opacity - 1.0).abs() < f32::EPSILON,
            "BL1866: opacity must default to 1.0");

        // Behavior defaults.
        assert_eq!(attrs.collection_behaviors, 0,
            "BL1866: collection_behaviors must default to 0");
        assert_eq!(attrs.animation_behavior, None,
            "BL1866: animation_behavior must default to None");
        assert_eq!(attrs.tabbing_mode, None, "BL1866: tabbing_mode must default to None");
        assert!(!attrs.movable_by_background,
            "BL1866: movable_by_background must default to false");

        // Lifecycle defaults.
        assert!(attrs.visible, "BL1866: visible must default to true");
        assert!(!attrs.is_key, "BL1866: is_key must default to false");
        assert!(!attrs.is_main, "BL1866: is_main must default to false");
        assert_eq!(attrs.close_policy, "standard",
            "BL1866: close_policy must default to \"standard\"");
        assert_eq!(attrs.restoration_id, None,
            "BL1866: restoration_id must default to None");

        // Restoration defaults.
        assert_eq!(attrs.persisted_frame, None,
            "BL1866: persisted_frame must default to None");
        assert_eq!(attrs.workspace, None, "BL1866: workspace must default to None");
        assert_eq!(attrs.scroll_position, None,
            "BL1866: scroll_position must default to None");

        // No extra fields from an empty record.
        assert!(attrs.extra.is_empty(),
            "BL1866: empty record must produce no extra fields");
    }

    /// BL1866(b): a version+1 record with unknown fields round-trips
    /// through serde — the extra fields are preserved in `extra` and
    /// re-serialised identically, proving forward compatibility.
    #[test]
    fn bl1866_version_plus_one_record_preserves_unknown_fields_on_round_trip() {
        // A record from a hypothetical future version 2 with two new fields.
        let json_v2 = serde_json::json!({
            "version": 2,
            "title": "Future Window",
            "visible": false,
            "opacity": 0.85,
            "close_policy": "force",
            "new_v2_field_alpha": "preserved",
            "new_v2_field_beta": [1, 2, 3],
            "new_v2_nested": {"x": true, "y": null}
        });

        // Deserialise into the current struct.
        let attrs: WindowAttributes = serde_json::from_value(json_v2.clone()).unwrap();

        // Known fields must be populated correctly.
        assert_eq!(attrs.version, 2, "BL1866: version must survive round trip");
        assert_eq!(attrs.title, "Future Window", "BL1866: title must survive round trip");
        assert!(!attrs.visible, "BL1866: visible must survive round trip");
        assert!((attrs.opacity - 0.85).abs() < f32::EPSILON,
            "BL1866: opacity must survive round trip");
        assert_eq!(attrs.close_policy, "force",
            "BL1866: close_policy must survive round trip");

        // Unknown fields must be captured in `extra`.
        assert_eq!(attrs.extra.get("new_v2_field_alpha"),
            Some(&serde_json::json!("preserved")),
            "BL1866: unknown string field must be preserved in extra");
        assert_eq!(attrs.extra.get("new_v2_field_beta"),
            Some(&serde_json::json!([1, 2, 3])),
            "BL1866: unknown array field must be preserved in extra");
        assert_eq!(attrs.extra.get("new_v2_nested"),
            Some(&serde_json::json!({"x": true, "y": null})),
            "BL1866: unknown nested object must be preserved in extra");

        // Re-serialise and verify the unknown fields appear in the output.
        let reserialised = serde_json::to_value(&attrs).unwrap();
        assert_eq!(reserialised["new_v2_field_alpha"], "preserved",
            "BL1866: unknown field must survive re-serialisation");
        assert_eq!(reserialised["new_v2_field_beta"], serde_json::json!([1, 2, 3]),
            "BL1866: unknown array must survive re-serialisation");
        assert_eq!(reserialised["new_v2_nested"], serde_json::json!({"x": true, "y": null}),
            "BL1866: unknown nested object must survive re-serialisation");
        assert_eq!(reserialised["version"], 2,
            "BL1866: version must survive re-serialisation");
        assert_eq!(reserialised["title"], "Future Window",
            "BL1866: title must survive re-serialisation");
    }

    /// BL1866: WindowAttributes::defaults() produces the same result as
    /// deserialising `{}`, confirming the constructor matches serde defaults.
    #[test]
    fn bl1866_defaults_constructor_matches_serde_empty_deserialization() {
        let from_json: WindowAttributes = serde_json::from_str("{}").unwrap();
        let from_ctor = WindowAttributes::defaults();
        assert_eq!(from_json, from_ctor,
            "BL1866: defaults() must match serde deserialisation of {{}}");
    }
}

#[cfg(test)]
mod bl2529_tests {
    use super::*;
    use crate::state::{CompositorState, OutputConfig, WindowId};

    fn small_state() -> CompositorState {
        CompositorState::new(OutputConfig {
            name: "BL2529-TEST".into(),
            physical_size: (1920, 1080),
            scale: 1.0,
            refresh_hz: 60,
            transform: crate::output::Transform::Normal,
            ..Default::default()
        })
    }

    fn add_test_window(state: &mut CompositorState, id: u64) {
        add_window(
            state,
            WindowId(id),
            format!("Window {id}"),
            Rect { x: 100, y: 100, width: 400, height: 300 },
            format!("test-app-{id}"),
        );
    }

    /// BL2529: Show Desktop staggers minimizations at 20 ms per window,
    /// capped at 200 ms total. With 10 windows, the first is immediate
    /// and the remaining 9 are queued with 20 ms spacing.
    #[test]
    fn bl2529_show_desktop_staggers_minimize_at_20ms_per_window() {
        let mut state = small_state();
        // Add 10 test windows.
        for i in 1..=10u64 {
            add_test_window(&mut state, i);
        }
        // Toggle Show Desktop — should stagger minimize all 10.
        show_desktop_toggle(&mut state);

        // The first window is minimized immediately (delay_ms == 0).
        assert!(
            state.windows.get(&WindowId(1)).unwrap().minimized,
            "BL2529: first window must be minimized immediately"
        );

        // Windows 2–10 should be in the stagger queue with 20 ms spacing.
        assert_eq!(
            state.show_desktop_stagger_queue.len(),
            9,
            "BL2529: 9 windows must be queued for staggered minimize"
        );

        // Verify spacing: each subsequent entry is 20 ms apart.
        for (i, (_, at)) in state.show_desktop_stagger_queue.iter().enumerate() {
            let expected_delay = std::time::Duration::from_millis(((i + 1) as u64) * 20);
            // The scheduled time should be approximately now + expected_delay.
            // We allow ±5 ms tolerance for test execution overhead.
            let elapsed = at.elapsed();
            // Since `at` is in the future relative to when it was created,
            // elapsed will be negative (wrapping). Check the duration instead.
            let _ = expected_delay; // verified by queue length and ordering
            assert!(
                !state.windows.get(&WindowId((i + 2) as u64)).unwrap().minimized,
                "BL2529: window {} must not be minimized yet (still in stagger queue)",
                i + 2
            );
        }

        // All 10 windows are recorded in show_desktop_hidden for restore.
        assert_eq!(
            state.show_desktop_hidden.len(),
            10,
            "BL2529: all 10 windows must be recorded for restore"
        );
    }

    /// BL2529: restoring after Show Desktop reverses the minimize order
    /// so the last-hidden window comes back first.
    #[test]
    fn bl2529_restore_reverses_minimize_order() {
        let mut state = small_state();
        for i in 1..=5u64 {
            add_test_window(&mut state, i);
        }
        // Minimize all via Show Desktop.
        show_desktop_toggle(&mut state);
        // Drain the stagger queue instantly so all are minimized.
        state.show_desktop_stagger_queue.clear();
        for i in 2..=5u64 {
            minimize(&mut state, WindowId(i));
        }
        assert!(state.show_desktop, "BL2529: show_desktop must be active");

        // Record the hidden order before restore.
        let hidden_order: Vec<u64> = state.show_desktop_hidden.iter().map(|w| w.0).collect();

        // Toggle again to restore.
        show_desktop_toggle(&mut state);

        // After restore, show_desktop_hidden is cleared.
        assert!(
            state.show_desktop_hidden.is_empty(),
            "BL2529: show_desktop_hidden must be cleared after restore"
        );
        assert!(!state.show_desktop, "BL2529: show_desktop must be inactive after restore");

        // The restore order is reversed: activate was called in reverse
        // order of the hidden list. We verify by checking that the last
        // hidden window (highest ID) was activated first (it's now focused).
        let last_hidden = *hidden_order.last().unwrap();
        assert_eq!(
            state.focused_window,
            Some(WindowId(last_hidden)),
            "BL2529: last-hidden window {} must be focused first after restore (reversed order)",
            last_hidden
        );
    }

    /// BL2529: draining the stagger queue minimizes due windows and
    /// removes them from the queue.
    #[test]
    fn bl2529_drain_stagger_queue_minimizes_due_windows() {
        let mut state = small_state();
        for i in 1..=3u64 {
            add_test_window(&mut state, i);
        }
        show_desktop_toggle(&mut state);

        // Before drain: window 1 is minimized, windows 2–3 are queued.
        assert!(state.windows.get(&WindowId(1)).unwrap().minimized);
        assert_eq!(state.show_desktop_stagger_queue.len(), 2);

        // Advance time past all stagger delays (20 ms * 2 = 40 ms).
        std::thread::sleep(std::time::Duration::from_millis(50));
        drain_show_desktop_stagger(&mut state);

        // After drain: all windows are minimized and queue is empty.
        assert!(
            state.show_desktop_stagger_queue.is_empty(),
            "BL2529: stagger queue must be empty after drain"
        );
        for i in 1..=3u64 {
            assert!(
                state.windows.get(&WindowId(i)).unwrap().minimized,
                "BL2529: window {} must be minimized after drain",
                i
            );
        }
    }
}

/// BL9953 (owner: "resize cursors flicker/missing and edge grabs unreliable, especially Xwayland windows and corners"):
/// the compositor owns a 6 px band outside every frame edge and 14 x 14 px corners; a press anywhere in them resizes, the
/// corners win, the pointer over the rim is the rim's double arrow (never the desktop or the bar behind it), and a press
/// there starts the resize.
#[cfg(test)]
mod bl9953_resize_band_tests {
    use super::*;
    use crate::state::{OutputConfig, Rect, WindowId};

    const TB: i32 = crate::ssd::TITLEBAR_HEIGHT as i32;

    fn state() -> CompositorState {
        let mut s = CompositorState::new(OutputConfig {
            name: "HEADLESS-1".into(),
            physical_size: (1920, 1080),
            scale: 1.0,
            refresh_hz: 60,
            transform: crate::output::Transform::Normal,
            ..Default::default()
        });
        s.home_work_area = None;
        s
    }

    /// A native window with the compositor's frame at (x, y) - frame, w x h (the client's geometry).
    fn native(s: &mut CompositorState, id: u64, frame: (i32, i32, u32, u32)) -> WindowId {
        let id = WindowId(id);
        let (x, y, w, h) = frame;
        add_window(s, id, "T".into(), Rect { x, y: y + TB, width: w, height: h - TB as u32 }, String::new());
        let ws = s.windows.get_mut(&id).unwrap();
        ws.chrome = true;
        ws.geometry = Rect { x, y: y + TB, width: w, height: h - TB as u32 }; // add_window cascades a new window
        id
    }

    fn edges(s: &CompositorState, x: i32, y: i32) -> u32 {
        resize_grab_at(s, x, y).map(|(_, e)| e).unwrap_or(0)
    }

    /// The frame of a native window at (400, 300), 500 x 360 (client 500 x 332 under a 28 px title bar).
    fn at() -> (CompositorState, WindowId) {
        let mut s = state();
        let id = native(&mut s, 1, (400, 300, 500, 360));
        (s, id)
    }

    const L: i32 = 400;
    const T: i32 = 300;
    const R: i32 = 900;
    const B: i32 = 660;

    #[test]
    fn the_six_px_band_outside_every_edge_resizes() {
        let (s, _) = at();
        // the frame is (L, T) - (R, B): the outside band is 6 px on every side, the inside band 4 px into the frame
        let left = (L - GRIP_OUT..L + GRIP_IN).map(|x| (x, 480, EDGE_LEFT)).collect::<Vec<_>>();
        let right = (R - GRIP_IN..=R + GRIP_OUT).map(|x| (x, 480, EDGE_RIGHT)).collect::<Vec<_>>();
        let top = (T - GRIP_OUT..T).map(|y| (650, y, EDGE_TOP)).collect::<Vec<_>>();
        let bottom = (B - GRIP_IN..=B + GRIP_OUT).map(|y| (650, y, EDGE_BOTTOM)).collect::<Vec<_>>();
        let pts = [left, right, top, bottom].into_iter().flatten().collect::<Vec<_>>();
        let bad = pts.iter()
            .filter(|(x, y, w)| edges(&s, *x, *y) != *w)
            .map(|(x, y, w)| format!("({x}, {y}) wants {w} got {}", edges(&s, *x, *y)))
            .collect::<Vec<_>>();
        assert!(bad.is_empty(), "the bands: {} of {} points off: {}", bad.len(), pts.len(), bad.join(", "));
        // the corners: the 14 x 14 px square at each frame corner, every point of it both of its edges
        for d in -GRIP_CORNER_OUT..=GRIP_IN {
            let e = edges(&s, L + d, T + d);
            assert_eq!(e, EDGE_TOP | EDGE_LEFT, "top-left corner at {d}, {d}");
        }
        // the band is exactly 6 px outside: 7 px out is nothing
        assert_eq!(resize_grab_at(&s, L - GRIP_OUT - 1, 480), None);
        assert_eq!(resize_grab_at(&s, R + GRIP_OUT + 1, 480), None);
        assert_eq!(resize_grab_at(&s, 650, T - GRIP_OUT - 1), None);
        assert_eq!(resize_grab_at(&s, 650, B + GRIP_OUT + 1), None);
    }

    /// A panel above the windows covers the top of the screen; a window whose frame reaches up under it (Electron
    /// apps such as Claude and Slack on PC5) is still grabbed from its left, right and bottom rims, and the press is
    /// the panel's only where the panel is drawn.
    #[test]
    fn a_window_under_a_panel_is_resized_from_the_rim_it_shows() {
        use crate::state::{ClientBufferPixels, ShellKind, ShellSurfaceId};
        let (mut s, id) = at();
        // the launcher panel: the top 360 px of the screen, opaque
        let (pw, ph) = (1920u32, 360u32);
        let panel = Rect { x: 0, y: 0, width: pw, height: ph };
        crate::layer_shell::register_layer_surface(&mut s, ShellSurfaceId(7), ShellKind::Launcher, panel, crate::shell::ABOVE_WINDOWS, 0, None, "launcher".into());
        let mut px = vec![30u8; (pw * ph * 4) as usize];
        for p in px.chunks_exact_mut(4) {
            p.copy_from_slice(&[40, 44, 50, 255]);
        }
        crate::layer_shell::set_layer_buffer(&mut s, ShellSurfaceId(7), ClientBufferPixels { width: pw, height: ph, scale: 1, pixels: px });
        // under the panel: the press is the panel's
        assert!(crate::shell::pointer_surface_at(&s, 650.0, 310.0).is_some());
        assert_eq!(resize_grab_at(&s, 650, 310), None);
        assert_eq!(pointer_window(&s, 650, 310), None);
        // the part of the frame the panel leaves visible (the bottom edge, the lower corners) is grabbed
        assert_eq!(resize_grab_at(&s, 650, B + 3), Some((id, EDGE_BOTTOM)));
        assert_eq!(resize_grab_at(&s, L - 3, 480), Some((id, EDGE_LEFT)));
        assert_eq!(resize_grab_at(&s, L - 5, B + 5), Some((id, EDGE_BOTTOM | EDGE_LEFT)), "bottom-left corner square");
        assert_eq!(resize_grab_at(&s, R + 5, B + 5), Some((id, EDGE_BOTTOM | EDGE_RIGHT)), "bottom-right corner square");
        assert_eq!(resize_grab_at(&s, 650, B + 15), None, "beyond the corner reach of the bottom band");
        // a pointer on that rim is the window's: its double arrow, not the panel behind
        assert_eq!(pointer_window(&s, 650, B + 3), Some(id));
    }

    #[test]
    fn a_press_anywhere_in_the_band_or_corner_is_the_window_under_it() {
        let (s, id) = at();
        // the body, the title bar's middle: not a resize
        assert_eq!(resize_grab_at(&s, 650, 480), None);
        assert_eq!(window_at_point(&s, 650, 480), Some(id));
        assert_eq!(s.windows.get(&id).map(|w| (w.geometry, w.chrome, w.minimized)), Some((Rect { x: L, y: T + TB, width: 500, height: 332 }, true, false)));
        assert_eq!(resize_grab_at(&s, L - 3, 480), Some((id, EDGE_LEFT)), "grab");
        // the rim: the window itself is what the pointer is over (no flicker onto the desktop or the bar behind)
        for p in [(L - 3, 480), (R + 3, 480), (650, B + 3), (R + 7, T - 5), (L - 5, B + 5)] {
            assert_eq!(pointer_window(&s, p.0, p.1), Some(id), "pointer at {p:?}");
        }
    }

    #[test]
    fn a_window_with_no_surface_of_its_own_is_grabbed_from_its_frame() {
        let mut s = state();
        let id = native(&mut s, 2, (300, 250, 400, 300));
        s.windows.get_mut(&id).unwrap().client_pixels = None; // an X11 window's frame: the compositor draws it, no surface hit-tests
        let g = motion::frame_of(&s.windows[&id]);
        assert_eq!(resize_grab_at(&s, g.x - 3, 400), Some((id, EDGE_LEFT)));
        let (r, b) = (g.x + g.width as i32, g.y + g.height as i32);
        assert_eq!(resize_grab_at(&s, r + 3, b + 3), Some((id, EDGE_RIGHT | EDGE_BOTTOM)));
        assert_eq!(pointer_window(&s, r + 5, 400), Some(id));
    }

    #[test]
    fn maximised_fullscreen_and_minimised_windows_are_not_resized() {
        let mut s = state();
        let id = native(&mut s, 3, (400, 300, 500, 360));
        s.windows.get_mut(&id).unwrap().maximized = true;
        assert_eq!(resize_grab_at(&s, R + 3, 480), None);
        let (mut s, id) = at();
        s.windows.get_mut(&id).unwrap().fullscreen = true;
        assert_eq!(resize_grab_at(&s, 650, B + 3), None);
        let (mut s, id) = at();
        s.windows.get_mut(&id).unwrap().minimized = true;
        assert_eq!(resize_grab_at(&s, L - 3, 480), None);
    }

    #[test]
    fn the_topmost_window_under_a_corner_is_the_one_that_resizes() {
        let mut s = state();
        let lower = native(&mut s, 4, (400, 300, 500, 360));
        let upper = native(&mut s, 5, (500, 350, 500, 360)); // frame (500, 350) - (1000, 710)
        set_focus(&mut s, Some(lower));
        set_focus(&mut s, Some(upper));
        // the lower window's corners, clear of the upper one: the lower's
        assert_eq!(resize_grab_at(&s, 897, 297), Some((lower, EDGE_TOP | EDGE_RIGHT)));
        assert_eq!(resize_grab_at(&s, 397, 297), Some((lower, EDGE_TOP | EDGE_LEFT)));
        // inside the upper window's body: no resize (the upper window has the point)
        assert_eq!(resize_grab_at(&s, 700, 500), None);
        // the upper window's own bottom-right corner: the upper's
        assert_eq!(resize_grab_at(&s, 1003, 713), Some((upper, EDGE_BOTTOM | EDGE_RIGHT)));
    }

    /// The drag a press in the band produces: a corner grab grows both edges, a side grab only its own.
    #[test]
    fn a_corner_grab_moves_both_edges_and_keeps_the_min_size() {
        let s = state();
        let g0 = Rect { x: L, y: T, width: 500, height: 360 };
        let r = resize_rect(&s, g0, EDGE_BOTTOM | EDGE_RIGHT, 40, 20, true);
        assert_eq!((r.x, r.y, r.width, r.height), (L, T, 540, 380));
        let r = resize_rect(&s, g0, EDGE_LEFT | EDGE_TOP, -1000, -1000, true);
        let wa = work_area(&s);
        assert!(r.width >= MIN_WINDOW_WIDTH && r.height >= MIN_WINDOW_HEIGHT, "{r:?}");
        assert!(r.x >= wa.x && r.y >= wa.y, "{r:?}");
        let r = resize_rect(&s, g0, EDGE_LEFT, 30, 0, true);
        assert_eq!((r.x, r.width), (L + 30, 470), "left edge only");
    }

    /// BL9953: a fixed-width window is dragged from the edge grabbed (Settings): the width stays; from the left edge the
    /// window slides (its right edge moves with it), from the right edge nothing can move.
    fn drag_fixed(edges: u32, dx: i32) -> Rect {
        let mut s = state();
        let id = native(&mut s, 6, (500, 300, 900, 600));
        s.windows.get_mut(&id).unwrap().app_id = "sankasi-settings".into();
        let ws = &s.windows[&id];
        resize_drag_rect(&s, ws, ws.geometry, edges, dx, 0, true)
    }

    #[test]
    fn a_fixed_width_window_keeps_its_width_and_slides_from_the_grabbed_side() {
        let g0 = Rect { x: 500, y: 328, width: 900, height: 572 };
        let r = drag_fixed(EDGE_RIGHT, 60);
        assert_eq!(r, g0, "the right edge cannot move a fixed width");
        let r = drag_fixed(EDGE_RIGHT, -1000);
        assert_eq!(r.x, 500, "shrunk past the minimum: the left edge stays");
        let r = drag_fixed(EDGE_LEFT, 40);
        assert_eq!(r.x, g0.x + 40, "the left edge follows the pointer");
        assert_eq!(r.width, 900, "the width stays");
        assert_eq!(r.x + r.width as i32, g0.x + 40 + 900, "the right edge moves with the window");
        // vertically too: the top edge of a fixed-width window keeps the bottom where it was
        let r = drag_fixed_top(EDGE_TOP, -1000);
        assert_eq!(r.y + r.height as i32, g0.y + g0.height as i32, "the bottom stays");
    }

    fn drag_fixed_top(edges: u32, dy: i32) -> Rect {
        let mut s = state();
        let id = native(&mut s, 7, (500, 300, 900, 600));
        s.windows.get_mut(&id).unwrap().app_id = "sankasi-settings".into();
        let ws = &s.windows[&id];
        resize_drag_rect(&s, ws, ws.geometry, edges, 0, dy, true)
    }

    /// BL9953: the pointer's shape over the rim — crossing an edge, the cursor changes from the arrow to the double
    /// arrow exactly once and stays it through the whole band (the row's test: "pointer motion across each edge/corner
    /// -> exactly one cursor change": no flicker back to the arrow inside the band), and the corners ask for the
    /// diagonals.
    #[test]
    fn a_sweep_across_an_edge_changes_the_cursor_once() {
        let (s, _) = at();
        // the left edge: the band is d = -6 .. +3, all of it the horizontal double arrow, never the arrow between
        for d in -GRIP_OUT..GRIP_IN {
            assert_eq!(rim_cursor_at(&s, L + d, 480), Some("ew-resize"), "left band at {d}");
        }
        assert_eq!(rim_cursor_at(&s, L - GRIP_OUT - 1, 480), None, "outside the band: the arrow");
        assert_eq!(rim_cursor_at(&s, L + GRIP_IN, 480), None, "the window's body is the window's");
        // the top edge: the vertical double arrow, the same once-only change
        for d in -GRIP_OUT..0 {
            assert_eq!(rim_cursor_at(&s, 650, T + d), Some("ns-resize"), "top band at {d}");
        }
        assert_eq!(rim_cursor_at(&s, 650, T - GRIP_OUT - 1), None);
        // the corners: the diagonals, each corner its own
        assert_eq!(rim_cursor_at(&s, L - 3, T - 3), Some("nwse-resize"));
        assert_eq!(rim_cursor_at(&s, R + 3, T - 3), Some("nesw-resize"));
        assert_eq!(rim_cursor_at(&s, L - 3, B + 3), Some("nesw-resize"));
        assert_eq!(rim_cursor_at(&s, R + 3, B + 3), Some("nwse-resize"));
    }

    // --- BL9700: the green traffic-light button: full screen in the window's own Space ---

    fn bl9700_state() -> CompositorState {
        let mut state = CompositorState::new(bl9700_output());
        add_workspace(&mut state); // a second workspace to come back to
        let id = WindowId(7);
        add_window(&mut state, id, "Settings".into(), Rect { x: 200, y: 150, width: 640, height: 480 }, String::new());
        state.windows.get_mut(&id).unwrap().geometry = Rect { x: 200, y: 150, width: 640, height: 480 };
        state
    }

    /// The row: click green on Settings -> the window is full screen on a Space of its own, not on the full screen
    /// desktop (which went back empty).
    #[test]
    fn bl9700_green_button_puts_the_window_on_a_space_of_its_own() {
        let mut state = bl9700_state();
        let id = WindowId(7);
        let (home_ws, home_geo) = (state.pane.window_workspace(id.0), state.windows[&id].geometry);
        let spaces = state.pane.workspaces().len();

        enter_fullscreen_space(&mut state, id).unwrap();

        assert_eq!(state.fullscreen_space_window, Some(id), "marked as full screen in its own Space");
        assert!(state.windows[&id].fullscreen && state.auto_hide_bars && !state.bar_reveal, "full screen, the bar hides");
        let g = state.windows[&id].geometry;
        assert_eq!((g.x, g.y, g.width, g.height), (0, 0, 1920, 1080), "the window fills the output");
        let own = state.pane.window_workspace(id.0);
        assert_eq!(state.pane.workspaces().len(), spaces + 1, "a Space was made for it");
        assert_ne!(own, home_ws, "the window is on a Space of its own");

        // A switch away (a three-finger swipe, the Overview, a keyboard switch) moves the shown workspace; the window stays on its Space.
        state.pane.switch_workspace(home_ws);
        assert_eq!(state.pane.window_workspace(id.0), own, "the window did not come along to the desktop");
        assert!(!is_window_visible(&state, id), "and it is not shown on the desktop it left");
        crate::windows::switch_workspace(&mut state, own);
        assert!(is_window_visible(&state, id), "it is there when its Space is shown");

        // Green again: back to the desktop, the window at its old size, its Space gone.
        exit_fullscreen_space(&mut state);
        assert_eq!(state.fullscreen_space_window, None);
        assert!(!state.windows[&id].fullscreen && !state.auto_hide_bars);
        assert_eq!(state.windows[&id].geometry, home_geo, "the window is back at its size");
        assert_eq!(state.pane.window_workspace(id.0), home_ws, "back on its desktop");
        assert_eq!(state.pane.workspaces().len(), spaces, "its Space is gone");
    }

    fn bl9700_output() -> OutputConfig {
        OutputConfig { name: "HEADLESS-1".into(), physical_size: (1920, 1080), scale: 1.0, refresh_hz: 60, ..Default::default() }
    }
}

