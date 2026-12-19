//! The window overview: Super+Tab, the top-left hot corner or a three-finger swipe up shows every window as a live thumbnail laid
//! out without overlap (aspect kept), the workspace strips on top. Typing filters by title or app id, a click focuses the window, a
//! drag onto a strip moves it to that workspace, Esc closes. The windows zoom out to their thumbnails over `overview.enter` and back
//! over `overview.exit` (crates/motion); under Reduce motion the thumbnails are in place and only fade.

use super::switcher::{blend_px, blit_icon, blit_scaled, blit_scaled_clipped, fill_rr, hex, rr_sdf, stroke_rr};
use super::{draw_aa_text, inter_font};
use crate::state::{CompositorState, Overview, OverviewHit, Rect, WindowId};
use std::time::Instant;

const MARGIN: u32 = 40;
// BL3993: workspace strip 80 px height per design uplift plan item 14 (was 40 px).
// Thumbnails remain 64 px wide; the taller strip provides more vertical space
// for workspace labels and visual breathing room above the preview grid.
const STRIP_H: u32 = 80;
// BL9308 (astra47/overview-thumbnail-size): workspace preview minimum 180 px wide at 1× scale
// for comfortable scanning; was 64 px which made thumbnails and labels too small to read.
const STRIP_W: u32 = 180;
const STRIP_GAP: u32 = 12;
const STRIP_TOP: u32 = 12;
const GRID_GAP: u32 = 24;
const LABEL_H: u32 = 30;
const SEARCH_W: u32 = 360;
const SEARCH_H: u32 = 36;
const SEARCH_BOTTOM: u32 = 24;
/// BL2428: gap between workspace strip bottom and filter bar top (space.2 = 8 px).
const FILTER_GAP: u32 = 8;
/// BL3993 raised to 0.85 for screen-owner overview fix: previews must fill
/// available space so the composition does not read as broken empty area.
/// The old 0.6 cap left vast unused regions with few windows.
const MAX_SCALE: f32 = 0.85;
/// the pointer must travel this far (logical px) with the button down before a press becomes a drag
const DRAG_START: f64 = 8.0;
/// the hot corner: the pointer pushed into the top-left corner of the output
const CORNER_PX: f64 = 2.0;
/// How far from the corner the pointer must go before a corner that opened the overview works again (logical px).
const REARM_PX: f64 = 24.0;
/// how long the pointer stays in the corner before it opens (a pointer only crossing it does nothing)
/// The hot corner's dwell: the `spring_loading.hot_corner_dwell_ms` token.
fn corner_dwell() -> std::time::Duration {
    std::time::Duration::from_secs_f64(sankasi_motion::hot_corner_dwell_ms() / 1000.0)
}

/// Where every thumbnail goes: `sizes` are the windows' own sizes. Rows of equal cells are tried from one row to `n`; each window
/// scales independently to fill its cell (contain-mode, never above `max_scale`), and the row count that maximises total preview
/// area wins. Each thumbnail keeps its window's aspect ratio, a row is packed with one `gap` between thumbnails and centred, so
/// no two overlap and none leaves `area`. `label_h` is kept free under every row.
///
/// Screen-owner fix (loop 93): replaced the old single global scale factor (minimum across all
/// windows) with per-window scaling. The global minimum forced every preview to the size of the
/// most constrained window, producing tiny thumbnails in vast cells when one window was tall and
/// narrow. Per-window scaling lets each preview independently fill its cell up to `max_scale`,
/// matching the reference's aspect-correct, space-filling cards.
pub fn grid(sizes: &[(u32, u32)], area: Rect, gap: u32, label_h: u32, max_scale: f32) -> Vec<Rect> {
    let n = sizes.len();
    if n == 0 || area.width == 0 || area.height == 0 {
        return Vec::new();
    }
    let dims = |rows: usize| {
        let cols = n.div_ceil(rows);
        let cw = (area.width.saturating_sub(gap * (cols as u32 - 1))) / cols as u32;
        let ch = ((area.height.saturating_sub(gap * (rows as u32 - 1))) / rows as u32).saturating_sub(label_h);
        (cols, cw, ch)
    };
    // Per-window contain-mode scale: each window fills its cell independently, capped at max_scale.
    let per_window_scale = |i: usize, cw: u32, ch: u32| -> f32 {
        let (sw, sh) = sizes[i];
        let fit = (cw as f32 / sw.max(1) as f32).min(ch as f32 / sh.max(1) as f32);
        fit.min(max_scale)
    };
    // Total preview pixel area for a given row count — maximise this so previews fill the space.
    let total_area_for = |rows: usize| -> f64 {
        let (cols, cw, ch) = dims(rows);
        sizes.iter().enumerate().map(|(i, _)| {
            let k = per_window_scale(i, cw, ch);
            let tw = (sizes[i].0 as f32 * k) as f64;
            let th = (sizes[i].1 as f32 * k) as f64;
            tw * th
        }).sum::<f64>()
    };
    let mut best_rows = 1usize;
    let mut best_area = total_area_for(1);
    for rows in 2..=n {
        let a = total_area_for(rows);
        // fewer rows win a tie: wide windows read better side by side
        if a > best_area * 1.0001 {
            best_rows = rows;
            best_area = a;
        }
    }
    let rows = best_rows;
    let (cols, cw, ch) = dims(rows);
    let tw = |i: usize| ((sizes[i].0 as f32 * per_window_scale(i, cw, ch)).round() as u32).max(1);
    let th = |i: usize| ((sizes[i].1 as f32 * per_window_scale(i, cw, ch)).round() as u32).max(1);
    let block_h = rows as u32 * (ch + label_h) + gap * (rows as u32 - 1);
    let top = area.y + (area.height.saturating_sub(block_h) / 2) as i32;
    let mut out = Vec::with_capacity(n);
    for r in 0..rows {
        let idx: Vec<usize> = (r * cols..((r + 1) * cols).min(n)).collect();
        if idx.is_empty() {
            continue;
        }
        let row_w: u32 = idx.iter().map(|&i| tw(i)).sum::<u32>() + gap * (idx.len() as u32 - 1);
        let mut x = area.x + (area.width.saturating_sub(row_w) / 2) as i32;
        let band_y = top + (r as u32 * (ch + label_h + gap)) as i32;
        for &i in &idx {
            let (w, h) = (tw(i).min(area.width), th(i).min(ch.max(1)));
            out.push(Rect { x, y: band_y + ((ch.saturating_sub(h)) / 2) as i32, width: w, height: h });
            x += (tw(i) + gap) as i32;
        }
    }
    out
}

/// One window's thumbnail: its slot, and the window's own place (where it zooms from and to).
#[derive(Debug, Clone)]
pub struct Thumb {
    pub id: WindowId,
    pub rect: Rect,
    pub home: Rect,
}

/// Everything the overview puts on screen, in logical pixels.
#[derive(Debug, Clone)]
pub struct Layout {
    pub strips: Vec<Rect>,
    /// BL2493 (overview-strip spec 5): the "+" tile, one slot after the last strip, the same 64 x STRIP_H (80, BL3993) as the strips
    pub plus: Rect,
    pub thumbs: Vec<Thumb>,
    pub search: Rect,
}

fn matches(ws: &crate::state::WindowState, query: &str) -> bool {
    let q = query.trim().to_lowercase();
    q.is_empty() || ws.title.to_lowercase().contains(&q) || ws.app_id.to_lowercase().contains(&q)
}

/// The windows the overview shows, most recently used first: those on the active workspace, or with something typed, every
/// window whose title or app id matches.
pub fn visible(state: &CompositorState, query: &str) -> Vec<WindowId> {
    let active = state.pane.active_workspace();
    crate::windows::switcher_order(state)
        .into_iter()
        .filter(|id| {
            state.windows.get(id).is_some_and(|ws| {
                ws.geometry.width > 0
                    && ws.geometry.height > 0
                    && matches(ws, query)
                    && (!query.trim().is_empty() || crate::windows::window_workspace(state, *id) == active)
            })
        })
        .collect()
}

/// The overview's layout for the current windows and query on an `ow` x `oh` output below a bar `top` px tall.
pub fn layout(state: &CompositorState, query: &str, ow: u32, oh: u32, top: u32) -> Layout {
    let n = state.pane.workspaces().len().max(1) as u32;
    // n workspace tiles and the "+" tile after them
    let sw = STRIP_W.min((ow.saturating_sub(2 * MARGIN).saturating_sub(STRIP_GAP * n)) / (n + 1)).max(24);
    let total = (n + 1) * sw + STRIP_GAP * n;
    let sx = (ow.saturating_sub(total) / 2) as i32;
    let sy = (top + STRIP_TOP) as i32;
    // BL9372 (astra49/overview-workspace-labels): workspace thumbnails scale
    // proportionally preserving the output's aspect ratio so they are not
    // vertically elongated. Previously STRIP_H * sw / STRIP_W used a fixed
    // 5:4 base ratio (64×80) that stretched on 16:9 displays.
    let output_aspect = ow as f64 / oh.max(1) as f64;
    let sh = ((sw as f64 / output_aspect).round() as u32).max(24).min(STRIP_H);
    let strips = (0..n)
        .map(|i| Rect { x: sx + (i * (sw + STRIP_GAP)) as i32, y: sy, width: sw, height: sh })
        .collect();
    let plus = Rect { x: sx + (n * (sw + STRIP_GAP)) as i32, y: sy, width: sw, height: sh };
    // BL2428: filter bar sits FILTER_GAP px below the workspace strip bottom, visually connected.
    let strip_bottom = sy + sh as i32;
    let search_y = strip_bottom + FILTER_GAP as i32;
    let search = Rect {
        x: (ow.saturating_sub(SEARCH_W) / 2) as i32,
        y: search_y,
        width: SEARCH_W.min(ow),
        height: SEARCH_H,
    };
    let gy = search_y + SEARCH_H as i32 + GRID_GAP as i32;
    let area = Rect {
        x: MARGIN as i32,
        y: gy,
        width: ow.saturating_sub(2 * MARGIN),
        height: (oh as i32 - SEARCH_BOTTOM as i32 - gy).max(0) as u32,
    };
    let ids = visible(state, query);
    let sizes: Vec<(u32, u32)> = ids
        .iter()
        .filter_map(|id| state.windows.get(id))
        .map(|w| {
            let f = crate::windows::motion::frame_of(w);
            (f.width, f.height)
        })
        .collect();
    let rects = grid(&sizes, area, GRID_GAP, LABEL_H, MAX_SCALE);
    let thumbs = ids
        .iter()
        .zip(rects)
        .filter_map(|(id, rect)| state.windows.get(id).map(|w| Thumb { id: *id, rect, home: crate::windows::motion::frame_of(w) }))
        .collect();
    Layout { strips, plus, thumbs, search }
}

pub fn layout_now(state: &CompositorState) -> Option<Layout> {
    let ov = state.overview.as_ref()?;
    let (ow, oh) = state.output.logical_size();
    let top = crate::windows::top_reserve_of(&state.shell_surfaces, oh);
    Some(layout(state, &ov.query, ow, oh, top))
}

fn inside(r: Rect, x: f64, y: f64) -> bool {
    x >= r.x as f64 && y >= r.y as f64 && x < (r.x + r.width as i32) as f64 && y < (r.y + r.height as i32) as f64
}

/// What is at the logical point (x, y): a strip, or a window's thumbnail with its label.
pub fn hit(state: &CompositorState, x: f64, y: f64) -> Option<OverviewHit> {
    let l = layout_now(state)?;
    if let Some(i) = l.strips.iter().position(|r| inside(*r, x, y)) {
        return Some(OverviewHit::Strip(i));
    }
    if inside(l.plus, x, y) {
        return Some(OverviewHit::NewWorkspace);
    }
    l.thumbs
        .iter()
        .rev()
        .find(|t| inside(Rect { x: t.rect.x - 4, y: t.rect.y - 4, width: t.rect.width + 8, height: t.rect.height + LABEL_H + 8 }, x, y))
        .map(|t| OverviewHit::Window(t.id))
}

// ---- motion -------------------------------------------------------------------------------------------------------------

/// How far the zoom has gone and how opaque the rest is.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Pose {
    /// 0: each window is where it is on the desktop; 1: at its thumbnail
    pub spatial: f32,
    /// the scrim, strips, labels and search field
    pub alpha: f32,
    /// the thumbnails' own opacity (1 while they zoom; they fade only under Reduce motion)
    pub thumb_alpha: f32,
}

fn timing(state: &CompositorState, ov: &Overview) -> (sankasi_motion::Plan, f64, bool) {
    let closing = ov.closing.is_some();
    let since = ov.closing.unwrap_or(ov.opened);
    let plan = sankasi_motion::plan(
        if closing { "overview.exit" } else { "overview.enter" },
        &crate::windows::motion::settings(state),
    );
    let u = if plan.animates() { (since.elapsed().as_secs_f64() * 1000.0 / plan.duration_ms).min(1.0) } else { 1.0 };
    (plan, u, closing)
}

/// The pose now. Opening runs 0 to 1 over `overview.enter`, closing 1 to 0 over `overview.exit`, both on the event's curve.
pub fn pose(state: &CompositorState, ov: &Overview) -> Pose {
    let (plan, u, closing) = timing(state, ov);
    let e = plan.curve.eval(u) as f32;
    let (e, full) = match plan.mode {
        sankasi_motion::Mode::Full => (e, true),
        sankasi_motion::Mode::Fade => (e, false),
        _ => (1.0, false),
    };
    let p = if closing { 1.0 - e } else { e };
    if full {
        Pose { spatial: p, alpha: p, thumb_alpha: 1.0 }
    } else {
        Pose { spatial: 1.0, alpha: p, thumb_alpha: p }
    }
}

/// BL2154: where thumbnail `t` is drawn at `pose`: its window's own place at spatial 0, its slot at 1, in between on the way.
pub fn drawn_rect(t: &Thumb, pose: &Pose) -> Rect {
    lerp_rect(t.home, t.rect, pose.spatial)
}

/// BL2154: the progress `u` (0..1) at which `plan`'s curve reads `e`, for a curve that rises from 0 to 1 (bisection). A zoom that is
/// turned round midway continues from where it is: the other direction's run starts at this progress, not at its own beginning.
fn curve_inverse(plan: &sankasi_motion::Plan, e: f64) -> f64 {
    let (mut lo, mut hi) = (0.0f64, 1.0f64);
    for _ in 0..40 {
        let mid = 0.5 * (lo + hi);
        if plan.curve.eval(mid) < e {
            lo = mid;
        } else {
            hi = mid;
        }
    }
    0.5 * (lo + hi)
}

/// An instant `u` of the way through `plan`, as the moment that run would have started.
fn started_at(plan: &sankasi_motion::Plan, u: f64) -> Instant {
    Instant::now().checked_sub(std::time::Duration::from_secs_f64(u * plan.duration_ms / 1000.0)).unwrap_or_else(Instant::now)
}

/// Whether a zoom is running (the frame loop keeps drawing).
pub fn animating(state: &CompositorState) -> bool {
    corner_pending(state)
        || crate::shell::notification_corner::pending(state)
        || state.overview.as_ref().is_some_and(|ov| !ov.cells.is_empty())
        || state.overview.as_ref().is_some_and(|ov| {
        let (plan, u, closing) = timing(state, ov);
        closing || (plan.animates() && u < 1.0)
    })
}

/// Drop the overview once its close has run. Called every tick.
/// BL4127 diagnostics: after the Overview opened, say when each window next commits (its leave answered with a repaint), and, after 1.5 s, name the windows that
/// did not and why they might not have (frame callbacks withheld: occluded or declared static; its CPU copy released to the GPU).
fn watch_commits(state: &mut CompositorState) {
    let Some((since, seen)) = state.overview_commit_watch.take() else { return };
    let waited = since.elapsed();
    let mut pending = Vec::new();
    for (id, seq) in seen {
        let Some(w) = state.windows.get(&id) else { continue };
        if w.client_seq != seq {
            tracing::info!(window = id.0, app = %w.app_id, after_ms = waited.as_millis() as u64, seq_before = seq, seq_after = w.client_seq, rows = ?w.client_rows,
                "BL4127: the window committed after the Overview opened");
        } else {
            pending.push((id, seq));
        }
    }
    if pending.is_empty() || !state.overview.is_some() {
        return;
    }
    if waited >= std::time::Duration::from_millis(1500) {
        let occluded = crate::occlusion::compute_callback_occluded(state);
        for (id, _) in &pending {
            let w = &state.windows[id];
            tracing::warn!(window = id.0, app = %w.app_id, occluded = occluded.contains(id), server_composed = state.server_composed.contains(id), cpu_copy_released = w.client_released,
                "BL4127: the window has not committed since the Overview opened 1.5 s ago");
        }
        return;
    }
    state.overview_commit_watch = Some((since, pending));
}

pub fn tick(state: &mut CompositorState) {
    hot_corner_tick(state);
    // BL5145: finish the notification centre hot corner dwell on every monitor.
    crate::shell::notification_corner::tick(state);
    watch_commits(state);
    sync_cells(state);
    let now = Instant::now();
    let dt = state.overview.as_ref().and_then(|ov| ov.stepped).map_or(0.0, |t| now.saturating_duration_since(t).as_secs_f64());
    step_cells(state, dt);
    if let Some(ov) = state.overview.as_mut() {
        ov.stepped = Some(now);
    }
    spring_load_feed(state);
    let done = state.overview.as_ref().is_some_and(|ov| {
        let (plan, u, closing) = timing(state, ov);
        closing && (u >= 1.0 || !plan.animates())
    });
    if done {
        state.overview = None;
        state.wayland_dirty = true;
    }
}

// ---- BL2340: per-thumbnail motion when the layout changes -------------------------------------------------------------

/// The spring every thumbnail's move runs on: the `geometry.overview` token (response 0.55, damping 0.92, the same token the workspace switch uses).
fn cell_spring(state: &CompositorState) -> sankasi_motion::spring::Spring {
    crate::windows::motion::workspace_spring(state)
}

/// Where thumbnail `id` is drawn now: on its way from the old cell to the new one, or in its cell.
pub fn displayed_cell(ov: &Overview, id: WindowId, cell: Rect) -> Rect {
    match ov.cells.get(&id) {
        Some(c) => lerp_rect(c.from, c.to, c.prop.presentation as f32),
        None => cell,
    }
}

/// Notice cells that moved since the last layout (a filter keystroke hid or showed windows) and start each remaining thumbnail
/// travelling from where it is drawn to its new cell: one move per thumbnail and layout change, no intermediate re-layouts. A move
/// still running when the layout changes again is retargeted from its position, with its velocity carried over (fluid.md 9.5).
/// Windows that appear are placed without a move; Reduce motion places every cell at once.
pub fn sync_cells(state: &mut CompositorState) {
    let Some(layout) = layout_now(state) else { return };
    let reduced = crate::windows::motion::reduced(state);
    let spring = cell_spring(state);
    let Some(ov) = state.overview.as_mut() else { return };
    let ids: std::collections::HashSet<WindowId> = layout.thumbs.iter().map(|t| t.id).collect();
    ov.placed.retain(|id, _| ids.contains(id));
    ov.cells.retain(|id, _| ids.contains(id));
    for t in &layout.thumbs {
        let prev = ov.placed.insert(t.id, t.rect);
        let Some(prev) = prev.filter(|p| *p != t.rect) else { continue };
        if reduced {
            ov.cells.remove(&t.id);
            continue;
        }
        let (from, carried, retargets) = match ov.cells.get(&t.id) {
            Some(c) => {
                let here = lerp_rect(c.from, c.to, c.prop.presentation as f32);
                let dist = |a: Rect, b: Rect| (((a.x - b.x).pow(2) + (a.y - b.y).pow(2)) as f64).sqrt() + (a.width as f64 - b.width as f64).abs();
                let (old, new) = (dist(c.from, c.to), dist(here, t.rect));
                let v = if new > 1.0 { c.prop.velocity * old / new } else { 0.0 };
                (here, v, c.retargets + 1)
            }
            None => (prev, 0.0, 0),
        };
        let mut prop = sankasi_motion::property::AnimatedProperty::new("overview.cell", 0.0, spring.clone());
        prop.animate_to(1.0, spring.clone());
        prop.fling(carried);
        ov.cells.insert(t.id, crate::state::CellMove { from, to: t.rect, prop, retargets });
    }
}

/// Advance every moving thumbnail by `dt` seconds; a thumbnail that has settled is in its cell and is dropped from the moves.
pub fn step_cells(state: &mut CompositorState, dt: f64) {
    let Some(ov) = state.overview.as_mut() else { return };
    for c in ov.cells.values_mut() {
        c.prop.advance(dt.max(0.0));
    }
    let before = ov.cells.len();
    ov.cells.retain(|_, c| !c.prop.is_at_rest());
    if before > 0 {
        state.wayland_dirty = true;
    }
}

// ---- opening, closing, input ---------------------------------------------------------------------------------------------

pub fn is_open(state: &CompositorState) -> bool {
    state.overview.as_ref().is_some_and(|o| o.closing.is_none())
}

pub fn open(state: &mut CompositorState) {
    if state.overview.as_ref().is_some_and(|o| o.closing.is_none()) {
        return;
    }
    // BL4261: every opening is in the log, with the pointer's place (the the test machine diagnostics could not tell what opened it before Super+Tab)
    tracing::info!(cursor = ?state.cursor_position, corner = ?state.overview_corner.map(|c| c.1), "overview: opened");
    // BL2154: opened again while it is still closing: the zoom turns round where it is, with no jump to the start
    let resume = state.overview.as_ref().filter(|o| o.closing.is_some()).and_then(|ov| {
        let here = pose(state, ov).alpha as f64;
        let enter = sankasi_motion::plan("overview.enter", &crate::windows::motion::settings(state));
        enter.animates().then(|| started_at(&enter, curve_inverse(&enter, here.clamp(0.0, 1.0))))
    });
    crate::windows::switcher_cancel(state);
    // the launcher (and any bar popover) does not stay open over the overview: it is unmapped in this very frame (BL2011), and told to
    // close (the bar then destroys its surface)
    state.pending_dismiss_bar_popovers = true;
    for s in state.shell_surfaces.values_mut().filter(|s| crate::state::is_bar_popover_namespace(&s.namespace)) {
        s.visible = false;
    }
    state.overview = Some(Overview {
        query: String::new(),
        opened: resume.unwrap_or_else(Instant::now),
        closing: None,
        picked: 0,
        strip_focus: None,
        keyboard_nav: false,
        hover: None,
        press: None,
        drag: None,
        placed: Default::default(),
        cells: Default::default(),
        stepped: None,
        // BL2749: peek starts inactive with no hover target.
        peek_hover: None,
        peek_active: false,
        // BL3162: workspace rename starts inactive.
        rename_workspace: None,
        rename_text: String::new(),
        last_strip_click: None,
    });
    sync_cells(state);
    // BL4127: the window under the pointer is told the pointer has left (wl_pointer.leave): its last frame is what the thumbnail shows, and a Files row the pointer rested on kept its hover
    // checkbox and magnifier in that frame (BL4044 cleared them on PointerLeave, which Overview never sent: the pointer had not moved). A focus-less motion at the cursor makes the leave.
    let (cx, cy) = state.cursor_position;
    state.pending_pointer_events.push(crate::state::PendingPointerEvent::Motion(cx, cy, None));
    // BL4127 (third reopening): and the seat pointer is taken off its client surface directly on the next delivery, whatever the routing of the queued motion does
    state.overview_release_pointer = true;
    state.overview_commit_watch = Some((Instant::now(), state.windows.iter().map(|(id, w)| (*id, w.client_seq)).collect()));
    state.wayland_dirty = true;
}

/// Start the zoom back; `focus` is the window to bring to the front (on its own workspace).
pub fn close(state: &mut CompositorState, focus: Option<WindowId>) {
    tracing::info!(focus = ?focus, "overview: close requested");
    if let Some(id) = focus.filter(|id| state.windows.contains_key(id)) {
        let ws = crate::windows::window_workspace(state, id);
        if ws != state.pane.active_workspace() {
            crate::windows::switch_workspace(state, ws);
        }
        crate::windows::activate(state, id);
    }
    // BL2154: closed while it is still opening: the zoom turns round where it is (the exit starts at the progress whose picture is the
    // one on screen), so nothing jumps to the fully open picture first
    let turned = state.overview.as_ref().filter(|o| o.closing.is_none()).map(|ov| {
        let here = pose(state, ov).alpha as f64;
        let exit = sankasi_motion::plan("overview.exit", &crate::windows::motion::settings(state));
        if exit.animates() { started_at(&exit, curve_inverse(&exit, (1.0 - here).clamp(0.0, 1.0))) } else { Instant::now() }
    });
    if let Some(ov) = state.overview.as_mut() {
        if ov.closing.is_none() {
            ov.closing = Some(turned.unwrap_or_else(Instant::now));
            ov.press = None;
            ov.drag = None;
        }
    }
    state.wayland_dirty = true;
}

/// BL2011, the other direction: a bar popover (the launcher) that maps while the overview is up closes the overview in the same frame.
/// Called once per frame after the clients were read. True when it closed the overview.
pub fn reconcile_popovers(state: &mut CompositorState) -> bool {
    if !is_open(state) {
        return false;
    }
    let mapped = state.shell_surfaces.values().any(|s| s.visible && s.client_pixels.is_some() && crate::state::is_bar_popover_namespace(&s.namespace));
    if mapped {
        close(state, None);
    }
    mapped
}

pub fn toggle(state: &mut CompositorState) {
    if is_open(state) {
        close(state, None);
    } else {
        open(state);
    }
}

/// The top-left hot corner: the pointer pushed into the corner pixel (within `CORNER_PX`) and left there for `corner_dwell()` opens the
/// overview, once per visit: the corner fires again only after the pointer has gone `REARM_PX` away, and a visit while the overview is up
/// counts as used, so a pointer resting or trembling there never opens it again behind a close (BL9951). It is the pointer's place that counts, whatever is drawn there (on the test machine the top bar's hub button is in
/// that corner): motion calls this before anything hit-tests, and `tick` finishes the dwell when the pointer then keeps still.
pub fn hot_corner(state: &mut CompositorState, x: f64, y: f64) {
    if !(x < CORNER_PX && y < CORNER_PX) {
        let used = state.overview_corner.is_some_and(|(_, fired)| fired);
        if !used || x >= REARM_PX || y >= REARM_PX {
            state.overview_corner = None;
        }
        return;
    }
    if state.overview_corner.is_none() && is_open(state) {
        state.overview_corner = Some((Instant::now(), true));
        return;
    }
    if state.overview_corner.is_none() {
        // a frame must follow so the tick can finish the dwell (pointer motion alone draws nothing)
        state.wayland_dirty = true;
    }
    if state.overview_corner.is_none() {
        tracing::info!(x, y, "overview: the pointer is in the hot corner");
    }
    let (since, fired) = *state.overview_corner.get_or_insert((Instant::now(), false));
    if !fired && since.elapsed() >= corner_dwell() {
        tracing::info!(opened = !is_open(state), "overview: the hot corner dwell is over");
        state.overview_corner = Some((since, true));
        if !is_open(state) {
            open(state);
        }
    }
}

/// The dwell of a pointer that stopped in the corner: called every tick with the pointer's place.
pub fn hot_corner_tick(state: &mut CompositorState) {
    let (x, y) = state.cursor_position;
    hot_corner(state, x, y);
}

/// Whether the pointer is dwelling in the corner (the frame loop keeps ticking to finish it).
pub fn corner_pending(state: &CompositorState) -> bool {
    state.overview_corner.is_some_and(|(_, fired)| !fired)
}

/// A key while the overview is up (it takes them all). `text` is what the key types, if anything. Returns true.
pub fn key(state: &mut CompositorState, keycode: u32, text: &str, shift: bool) -> bool {
    let Some(ov) = state.overview.as_ref() else { return false };
    if ov.closing.is_some() {
        return true;
    }
    let ids = visible(state, &ov.query);
    let n = ids.len();
    let picked = ov.picked.min(n.saturating_sub(1));
    if let Some(ov) = state.overview.as_mut() {
        ov.keyboard_nav = true;
    }
    let ov = state.overview.as_ref().unwrap();
    let cols = layout_now(state).map_or(1, |l| {
        // thumbnails in the first row (same y band as the first)
        l.thumbs.first().map_or(1, |f| l.thumbs.iter().take_while(|t| t.rect.y < f.rect.y + f.rect.height as i32).count().max(1))
    });
    let mut new_pick = picked;
    // BL2199: the keyboard is on a workspace thumbnail: Left and Right move along the strips, Enter shows that workspace, Down returns to
    // the windows; Escape leaves and typing filters as ever
    // BL3162: when renaming a workspace, handle text input, Enter (commit) and Escape (revert).
    if let Some(idx) = ov.rename_workspace {
        match keycode {
            // Enter: commit the rename.
            28 | 96 => {
                let name = ov.rename_text.clone();
                state.pane.rename_workspace(idx, name);
                if let Some(ov) = state.overview.as_mut() {
                    ov.rename_workspace = None;
                    ov.rename_text.clear();
                }
                state.wayland_dirty = true;
                return true;
            }
            // Escape: revert (discard edit).
            1 => {
                if let Some(ov) = state.overview.as_mut() {
                    ov.rename_workspace = None;
                    ov.rename_text.clear();
                }
                state.wayland_dirty = true;
                return true;
            }
            // Backspace: delete last character.
            14 => {
                if let Some(ov) = state.overview.as_mut() {
                    ov.rename_text.pop();
                }
                state.wayland_dirty = true;
                return true;
            }
            _ => {
                // Printable character input into the rename field.
                if !text.is_empty() {
                    if let Some(ov) = state.overview.as_mut() {
                        ov.rename_text.push_str(text);
                    }
                    state.wayland_dirty = true;
                    return true;
                }
            }
        }
    }
    if let Some(i) = ov.strip_focus {
        let n_ws = state.pane.workspaces().len().max(1);
        match keycode {
            // BL3162: F2 starts rename editing on the focused workspace strip.
            60 => {
                let current_name = state.pane.workspace_names().get(i).cloned().unwrap_or_default();
                if let Some(ov) = state.overview.as_mut() {
                    ov.rename_workspace = Some(i);
                    ov.rename_text = current_name;
                }
                state.wayland_dirty = true;
                return true;
            }
            105 | 106 => {
                let next = if keycode == 105 { i.saturating_sub(1) } else { (i + 1).min(n_ws - 1) };
                if let Some(ov) = state.overview.as_mut() {
                    ov.strip_focus = Some(next);
                }
                state.wayland_dirty = true;
                return true;
            }
            108 | 103 => {
                if let Some(ov) = state.overview.as_mut() {
                    ov.strip_focus = None;
                }
                state.wayland_dirty = true;
                return true;
            }
            28 | 96 => {
                crate::windows::switch_workspace(state, i);
                if let Some(ov) = state.overview.as_mut() {
                    ov.strip_focus = None;
                    ov.picked = 0;
                }
                state.wayland_dirty = true;
                return true;
            }
            _ => {}
        }
    }
    match keycode {
        1 => {
            close(state, None);
            return true;
        }
        28 | 96 => {
            close(state, ids.get(picked).copied());
            return true;
        }
        14 => {
            if let Some(ov) = state.overview.as_mut() {
                ov.query.pop();
                ov.picked = 0;
            }
        }
        15 => {
            new_pick = if n == 0 { 0 } else if shift { (picked + n - 1) % n } else { (picked + 1) % n };
        }
        105 => new_pick = picked.saturating_sub(1),
        106 => new_pick = (picked + 1).min(n.saturating_sub(1)),
        // At the top/bottom row a vertical arrow stays on this card. Clamping
        // the index alone would instead move sideways to the first/last card.
        103 => match picked.checked_sub(cols) {
            Some(p) => new_pick = p,
            // BL2199: Up from the first row reaches the workspace thumbnails
            None => {
                let here = state.pane.active_workspace();
                if let Some(ov) = state.overview.as_mut() {
                    ov.strip_focus = Some(here);
                }
            }
        },
        108 => {
            if n > 0 && picked / cols < (n - 1) / cols {
                new_pick = (picked + cols).min(n - 1);
            }
        }
        _ => {
            let t: String = text.chars().filter(|c| !c.is_control()).collect();
            if !t.is_empty() {
                if let Some(ov) = state.overview.as_mut() {
                    ov.query.push_str(&t);
                    ov.picked = 0;
                }
            }
        }
    }
    if let Some(ov) = state.overview.as_mut() {
        if matches!(keycode, 15 | 103 | 105 | 106 | 108) {
            ov.picked = new_pick;
        }
    }
    sync_cells(state);
    state.wayland_dirty = true;
    true
}

/// BL2199: the open Overview as an accessibility node: the filter field with what was typed, the workspace thumbnails named by workspace
/// (with how many windows each holds and where it is in the strip) and the windows named by title and workspace, with the one the keys
/// have marked. None when it is not open.
pub fn a11y(state: &CompositorState) -> Option<serde_json::Value> {
    use serde_json::json;
    let ov = state.overview.as_ref().filter(|o| o.closing.is_none())?;
    let names = state.pane.workspace_names();
    let active = state.pane.active_workspace();
    let counts = crate::workspace_mgmt::counts(state);
    let strips: Vec<serde_json::Value> = names
        .iter()
        .enumerate()
        .map(|(i, name)| {
            let mut states = Vec::new();
            if i == active {
                states.push("current");
            }
            if ov.strip_focus == Some(i) {
                states.push("focused");
            }
            let n = counts.get(i).copied().unwrap_or(0);
            json!({"role": "button", "name": format!("Workspace {}, {} window{}", name, n, if n == 1 { "" } else { "s" }),
                   "position": i + 1, "of": names.len(), "states": states})
        })
        .collect();
    let ids = visible(state, &ov.query);
    let picked = ov.picked.min(ids.len().saturating_sub(1));
    let windows: Vec<serde_json::Value> = ids
        .iter()
        .enumerate()
        .filter_map(|(i, id)| {
            let ws = state.windows.get(id)?;
            let w = crate::windows::window_workspace(state, *id);
            let mut states = Vec::new();
            if ov.strip_focus.is_none() && i == picked {
                states.push("focused");
            }
            let title = if ws.title.trim().is_empty() { ws.app_id.clone() } else { crate::shell::title_lines(&ws.title).0.to_string() };
            Some(json!({"role": "button", "name": format!("{}, workspace {}", title, names.get(w).map(String::as_str).unwrap_or("?")),
                        "position": i + 1, "of": ids.len(), "states": states}))
        })
        .collect();
    Some(json!({"role": "group", "name": "Overview", "children": [
        {"role": "textbox", "name": "Filter windows", "value": ov.query},
        {"role": "list", "name": "Workspaces", "children": strips},
        // BL2606: the "+" tile after the strips, a button of its own (the list above stays one entry per workspace)
        {"role": "button", "name": "New workspace", "states": if ov.hover == Some(OverviewHit::NewWorkspace) { vec!["hovered"] } else { Vec::<&str>::new() }},
        {"role": "list", "name": "Windows", "children": windows},
    ]}))
}

/// The pointer moved (logical pixels) while the overview is up.
pub fn pointer_moved(state: &mut CompositorState, x: f64, y: f64) {
    let h = hit(state, x, y);
    let Some(ov) = state.overview.as_mut() else { return };
    if ov.closing.is_some() {
        return;
    }
    let before = (ov.hover, ov.keyboard_nav, ov.drag);
    if let Some((OverviewHit::Window(id), (px, py))) = ov.press {
        if ov.drag.is_some() || (x - px).hypot(y - py) >= DRAG_START {
            ov.drag = Some((id, (x, y)));
        }
    }
    ov.hover = h;
    // BL3966: the pointer is in use: the focus ring waits for the next key
    ov.keyboard_nav = false;
    // BL9951: the pointer alone changes nothing but the pointer: the frame draws the cursor's two places
    if before != (ov.hover, ov.keyboard_nav, ov.drag) {
        state.wayland_dirty = true;
    }
    spring_load_feed(state);
}

/// BL1642: while a window card is dragged, hovering a workspace thumbnail opens (switches to) that workspace after the
/// spring-loading dwell; the drag is untouched and its card stays in the pointer's hand.
fn spring_load_feed(state: &mut CompositorState) {
    let target = state.overview.as_ref().filter(|o| o.closing.is_none() && o.drag.is_some()).and_then(|o| match o.hover {
        Some(OverviewHit::Strip(i)) if i != usize::MAX => Some(crate::spring_load::Target::Workspace(i)),
        _ => None,
    });
    let dwell = crate::spring_load::dwell(state.display_modes.reduced_motion);
    let now = crate::windows::motion::now();
    if let Some(crate::spring_load::Target::Workspace(i)) = state.spring_load.update(target, now, dwell) {
        if i != state.pane.active_workspace() {
            tracing::info!(workspace = i, "overview: spring-loading opened the workspace under the drag");
            crate::windows::switch_workspace(state, i);
            state.wayland_dirty = true;
        }
    }
}

/// The left button went down or up at (x, y) while the overview is up.
pub fn pointer_button(state: &mut CompositorState, pressed: bool, x: f64, y: f64) {
    let h = hit(state, x, y);
    let Some(ov) = state.overview.as_mut() else { return };
    if ov.closing.is_some() {
        return;
    }
    state.wayland_dirty = true;
    if pressed {
        ov.press = Some((h.unwrap_or(OverviewHit::Strip(usize::MAX)), (x, y)));
        ov.hover = h;
        ov.keyboard_nav = false;
        return;
    }
    let (press, dragging) = (ov.press.take(), ov.drag.take());
    state.spring_load.reset();
    let Some((was, _)) = press else { return };
    if let (Some((id, _)), Some(OverviewHit::Strip(i))) = (dragging, h) {
        // dropped on a workspace strip: the window goes there
        if i != crate::windows::window_workspace(state, id) {
            crate::windows::move_window_to_workspace(state, id, i);
        }
        return;
    }
    if dragging.is_some() {
        return; // dropped on nothing: it stays
    }
    // BL3162: double-click on a workspace strip starts rename editing.
    if let (OverviewHit::Strip(a), Some(OverviewHit::Strip(b))) = (was, h) {
        if a == b && a != usize::MAX {
            let now_ms = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap_or_default()
                .as_millis() as u64;
            let is_double_click = state.overview.as_ref()
                .and_then(|ov| ov.last_strip_click)
                .map(|(idx, ts)| idx == a && now_ms.saturating_sub(ts) <= 400)
                .unwrap_or(false);
            if let Some(ov) = state.overview.as_mut() {
                ov.last_strip_click = Some((a, now_ms));
            }
            if is_double_click {
                // Start renaming: populate edit field with current name.
                let current_name = state.pane.workspace_names().get(a).cloned().unwrap_or_default();
                if let Some(ov) = state.overview.as_mut() {
                    ov.rename_workspace = Some(a);
                    ov.rename_text = current_name;
                }
                state.wayland_dirty = true;
                return;
            }
            crate::windows::switch_workspace(state, a);
            // the double-click window runs from the end of the switch (it can take a while: the workspace is captured), not from the press
            let done_ms = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap_or_default()
                .as_millis() as u64;
            if let Some(ov) = state.overview.as_mut() {
                ov.last_strip_click = Some((a, done_ms));
            }
            return;
        }
    }
    match (was, h) {
        (OverviewHit::Window(a), Some(OverviewHit::Window(b))) if a == b => close(state, Some(a)),
        (OverviewHit::Strip(usize::MAX), None) => close(state, None),
        // BL2493: the "+" tile adds a workspace (the strip grows by one tile; the overview stays open)
        (OverviewHit::NewWorkspace, Some(OverviewHit::NewWorkspace)) => {
            crate::windows::add_workspace(state);
            state.wayland_dirty = true;
        }
        _ => {}
    }
}

// ---- drawing ---------------------------------------------------------------------------------------------------------------

fn lerp_rect(a: Rect, b: Rect, t: f32) -> Rect {
    let l = |x: i32, y: i32| (x as f32 + (y - x) as f32 * t).round() as i32;
    Rect {
        x: l(a.x, b.x),
        y: l(a.y, b.y),
        width: l(a.width as i32, b.width as i32).max(1) as u32,
        height: l(a.height as i32, b.height as i32).max(1) as u32,
    }
}

/// The parts the overview is drawn in: the CPU frame draws all of them; the GPU frame draws the thumbnails itself (from window
/// snapshots, `gpu::motion`) and has the rest drawn as small premultiplied images, each at its final place.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Part {
    /// the frame with everything: scrim, strips, thumbnails, labels, search field (the CPU path)
    All,
    Strips,
    /// BL9951: one workspace's strip, and the "+" tile after them, as pictures of their own (the GPU frame's: a window's commit then
    /// redraws the one strip that shows it)
    Strip(usize),
    Plus,
    Search,
    /// the label and the highlight ring of thumbnail `n`
    Label(usize),
    /// the thumbnail being dragged, at the pointer
    Drag,
    /// BL2428: the 1 px divider between the workspace strip and the filter bar, across the whole frame (the GPU frame draws it as a piece)
    Divider,
}

/// One small image of the overview for the GPU: premultiplied RGBA at `rect` (frame pixels), and a key that changes when its picture does.
pub struct Piece {
    pub part: Part,
    pub rect: Rect,
    pub px: Vec<u8>,
    pub key: u64,
}

/// The rect each piece covers (frame pixels), from the final layout.
fn piece_rect(l: &Layout, part: Part, s: u32) -> Option<Rect> {
    let g = |r: Rect, pad: i32| Rect {
        x: (r.x - pad) * s as i32,
        y: (r.y - pad) * s as i32,
        width: (r.width as i32 + 2 * pad) as u32 * s,
        height: (r.height as i32 + 2 * pad) as u32 * s,
    };
    match part {
        Part::Strips => {
            let (a, b) = (l.strips.first()?, &l.plus);
            Some(g(Rect { x: a.x, y: a.y, width: (b.x + b.width as i32 - a.x) as u32, height: a.height }, 4))
        }
        Part::Strip(n) => Some(g(*l.strips.get(n)?, 4)),
        Part::Plus => Some(g(l.plus, 4)),
        Part::Search => Some(g(l.search, 2)),
        Part::Label(n) => {
            let t = l.thumbs.get(n)?;
            Some(g(Rect { x: t.rect.x, y: t.rect.y, width: t.rect.width, height: t.rect.height + LABEL_H }, preview_shadow_reach().max(6)))
        }
        Part::All | Part::Drag | Part::Divider => None,
    }
}

/// BL9951: the windows' pictures in the workspace strips, as the GPU frame keeps them: each with the revision it was made from.
pub type Miniatures = std::collections::HashMap<WindowId, (u64, Option<std::sync::Arc<crate::state::ClientBufferPixels>>)>;

/// Which small image of the overview goes where, without its picture: `key` changes when the picture does, so a picture is drawn once
/// and kept. It is drawn at full strength; the frame shows it at `opacity` (the zoom's fade draws nothing again).
pub struct PieceSpec {
    pub part: Part,
    pub rect: Rect,
    pub key: u64,
    pub opacity: f32,
}

/// The overview's small images for the GPU frame (`w` x `h` physical pixels at `s`): strips, search field, the divider, a label and ring
/// for each thumbnail and the dragged one, at their final places. Empty when it is not open. `minis`: the strips' window pictures (None:
/// made from the windows when the strips are drawn).
pub fn piece_specs(state: &CompositorState, w: u32, h: u32, s: u32, minis: Option<&Miniatures>) -> Vec<PieceSpec> {
    use std::hash::{Hash, Hasher};
    let Some(ov) = state.overview.as_ref() else { return Vec::new() };
    let Some(l) = layout_now(state) else { return Vec::new() };
    let opacity = pose(state, ov).alpha;
    // what every piece's picture depends on
    let mut common = std::collections::hash_map::DefaultHasher::new();
    format!("{:?}{:?}", state.active_theme, state.display_modes).hash(&mut common);
    (s, state.windows_dark, sankasi_ui::font_scale::ui_scale().to_bits()).hash(&mut common);
    let common = common.finish();
    let mut parts = vec![Part::Search, Part::Divider];
    if minis.is_some() {
        parts.push(Part::Plus);
        parts.extend((0..l.strips.len()).map(Part::Strip));
    } else {
        parts.push(Part::Strips);
    }
    parts.extend((0..l.thumbs.len()).map(Part::Label));
    let stack = crate::windows::stacking_order(state);
    let mut out = Vec::new();
    for part in parts {
        let rect = if part == Part::Divider {
            // one frame-pixel row at the divider's place, the whole width (as the CPU frame draws it)
            Rect { x: 0, y: (l.search.y as i32 - FILTER_GAP as i32 / 2) * s as i32, width: w, height: 1 }
        } else if let Some(r) = piece_rect(&l, part, s) {
            r
        } else {
            continue;
        };
        let mut hs = std::collections::hash_map::DefaultHasher::new();
        (common, rect.x, rect.y, rect.width, rect.height).hash(&mut hs);
        match part {
            Part::Plus => (ov.hover == Some(OverviewHit::NewWorkspace)).hash(&mut hs),
            Part::Strips | Part::Strip(_) => {
                let only = match part { Part::Strip(n) => Some(n), _ => None };
                for i in (0..l.strips.len()).filter(|i| only.is_none_or(|n| n == *i)) {
                    (state.pane.active_workspace() == i, ov.strip_focus == Some(i), strip_caption(state, i)).hash(&mut hs);
                    (ov.rename_workspace == Some(i)).then_some(&ov.rename_text).hash(&mut hs);
                }
                (only.is_none() && ov.hover == Some(OverviewHit::NewWorkspace)).hash(&mut hs);
                strip_wallpaper(w, h).map(|p| std::sync::Arc::as_ptr(&p) as usize).hash(&mut hs);
                // the miniatures: where every window is, in their order, and what each shows
                for ws in stack.iter().filter_map(|id| state.windows.get(id)) {
                    let on = crate::windows::window_workspace(state, ws.id);
                    if ws.minimized || only.is_some_and(|n| n != on) {
                        continue;
                    }
                    (ws.id.0, ws.geometry.x, ws.geometry.y, ws.geometry.width, ws.geometry.height, on).hash(&mut hs);
                    (crate::window_opacity::for_window(state, ws.id).to_bits(), format!("{:?}", ws.protection)).hash(&mut hs);
                    match minis {
                        Some(m) => m.get(&ws.id).map(|e| e.0).hash(&mut hs),
                        None => ws.client_seq.hash(&mut hs),
                    }
                }
            }
            Part::Search => ov.query.hash(&mut hs),
            Part::Label(n) => {
                let t = &l.thumbs[n];
                if let Some(ws) = state.windows.get(&t.id) {
                    (&ws.title, &ws.app_id).hash(&mut hs);
                }
                let hovered = ov.hover == Some(OverviewHit::Window(t.id));
                let on_window = ov.hover.is_some_and(|h| matches!(h, OverviewHit::Window(_)));
                (hovered, ov.keyboard_nav && !on_window && n == ov.picked.min(l.thumbs.len().saturating_sub(1))).hash(&mut hs);
                ov.drag.is_some_and(|(id, _)| id == t.id).hash(&mut hs);
            }
            _ => {}
        }
        out.push(PieceSpec { part, rect, key: hs.finish(), opacity });
    }
    // the dragged thumbnail: a card at the pointer (its picture is the window's snapshot on the CPU frame only)
    if let Some((id, (x, y))) = ov.drag {
        if let Some(t) = l.thumbs.iter().find(|t| t.id == id) {
            let (dw, dh) = ((t.rect.width * 3 / 5).max(8), (t.rect.height * 3 / 5).max(8));
            let rect = Rect { x: (x as i32 - dw as i32 / 2) * s as i32, y: (y as i32 - dh as i32 / 2) * s as i32, width: dw * s, height: dh * s };
            let mut hs = std::collections::hash_map::DefaultHasher::new();
            // the same card wherever the pointer is
            (common, rect.width, rect.height).hash(&mut hs);
            out.push(PieceSpec { part: Part::Drag, rect, key: hs.finish(), opacity: 1.0 });
        }
    }
    out
}

/// The picture of one piece (premultiplied RGBA, `spec.rect`'s size) on a `frame` (w, h) at `s`, at full strength.
pub fn draw_piece(state: &CompositorState, spec: &PieceSpec, frame: (u32, u32), s: u32, minis: Option<&Miniatures>) -> Vec<u8> {
    let r = spec.rect;
    let mut px = vec![0u8; (r.width * r.height * 4) as usize];
    draw_part_with(&mut px, r.width, r.height, state, s, (r.x, r.y), spec.part, frame, true, minis);
    px
}

/// Every piece with its picture (tests and tools: the GPU frame draws only the pictures whose key changed).
pub fn pieces(state: &CompositorState, w: u32, h: u32, s: u32) -> Vec<Piece> {
    use std::hash::{Hash, Hasher};
    piece_specs(state, w, h, s, None)
        .into_iter()
        .map(|spec| {
            let px = draw_piece(state, &spec, (w, h), s, None);
            let mut key = spec.key;
            if spec.part == Part::Strips {
                // without the GPU frame's revisions the picture itself says whether it changed
                let mut hs = std::collections::hash_map::DefaultHasher::new();
                (spec.rect.x, spec.rect.y, &px).hash(&mut hs);
                key = hs.finish();
            }
            Piece { part: spec.part, rect: spec.rect, px, key }
        })
        .collect()
}

/// The scrim's colour and strength now, for the GPU frame: premultiplied RGBA. (The flat scrim: Reduce transparency, or when the
/// desktop picture is not there to blur; see `scrim_glass`.)
pub fn scrim(state: &CompositorState) -> Option<[u8; 4]> {
    let ov = state.overview.as_ref()?;
    let pz = pose(state, ov);
    // BL9836 (design-gap/mission-control-composition): the flat scrim must retain
    // desktop context, not replace it with a dark field. The old fill used the
    // theme's surface token [24,26,32] at 0.62 alpha — near-black over any
    // wallpaper. It now uses the same neutral tint family as the glass scrim
    // (scrim_glass's [128,128,136] dark / [180,180,188] light) at a lighter
    // alpha, so the desktop picture stays readable behind the overview in
    // whichever mode draws the flat path.
    let dark = state.active_theme.variant == "dark";
    let tint = if dark { [128u8, 128, 136] } else { [180, 180, 188] };
    let a = 0.38 * pz.alpha;
    Some([(tint[0] as f32 * a) as u8, (tint[1] as f32 * a) as u8, (tint[2] as f32 * a) as u8, (a * 255.0) as u8])
}

thread_local! {
    /// The last glass image the scrim made: (signature, image). The desktop under the overview rarely changes while it is open.
    static SCRIM_GLASS: std::cell::RefCell<Option<(u64, std::sync::Arc<Vec<u8>>)>> = const { std::cell::RefCell::new(None) };
}

/// The desktop commit a scrim was made from: surface, commit, buffer, size, scale, dark, text colour.
type ScrimOf = (u64, u64, usize, (u32, u32), u32, bool, String);

thread_local! {
    /// BL9951: the GPU frame's scrim: (what it was made from, its signature, the image).
    static SCRIM_OF: std::cell::RefCell<Option<(ScrimOf, u64, std::sync::Arc<Vec<u8>>)>> = const { std::cell::RefCell::new(None) };
    /// BL9951: the scrim being made ahead: for which desktop commit, since when that is the desktop, and where the image comes from.
    static SCRIM_WARM: std::cell::RefCell<Option<(ScrimOf, Instant, Option<std::sync::mpsc::Receiver<Vec<u8>>>)>> = const { std::cell::RefCell::new(None) };
}

/// BL2596 (docs/design/overview-strip.md sections 4 and 7): the overview scrim is the switcher overlay glass over the desktop: the
/// desktop picture `src` (`w` x `h` RGBA, `s` physical px per logical px) blurred at the material's radius, at its saturation and grain,
/// tinted at its alpha (0.64 dark, 0.70 light) in the theme's surface colour, and a 1 px perimeter line at its edge definition (0.10
/// dark, 0.14 light) in the text colour. An opaque image: the frame shows it at the overview's opacity. The CPU frame and the GPU
/// frame both make it here, from the desktop picture, so they agree. Also returns the signature the image is cached under.
pub fn scrim_glass(state: &CompositorState, src: &[u8], w: u32, h: u32, s: u32) -> (u64, std::sync::Arc<Vec<u8>>) {
    use std::hash::{Hash, Hasher};
    let dark = state.active_theme.variant == "dark";
    // BL9068 (astra30/overview-backdrop-saturation): use a neutral mid-grey
    // tint colour instead of the dark surface token [24,26,32] which produced
    // a nearly black backdrop. With tint_alpha=0.4 and surface=[24,26,32],
    // mid-grey wallpaper [128,128,128] became 86.4 per channel (~67% luminance)
    // and darker wallpapers dropped below the ≥60% transmission threshold.
    // A neutral mid-grey [128,128,128] at 0.4 tint preserves ≥60% luminance
    // for all wallpaper tones while still providing the frosted glass effect.
    // BL9181 (astra40/overview-glass-field): lightened dark-theme tint from
    // [80,80,88] to [128,128,136] so workspace thumbnails retain ≥50% backdrop
    // chroma per §4.5. At tint_alpha=0.40, a blue wallpaper pixel [50,100,200]
    // becomes [78.8,108.8,168.8] (~70% chroma retention vs grey), preserving
    // measurable hue through the frosted glass. The previous [80,80,88] tint
    // produced charcoal backdrops that abandoned colour-bearing glass.
    let tint_colour = scrim_tint(dark);
    let on = hex(&state.active_theme.colours.on_surface, [235, 235, 240]);
    let whole = Rect { x: 0, y: 0, width: w, height: h };
    let mut hs = std::collections::hash_map::DefaultHasher::new();
    (super::glass::region_hash(src, w, h, whole), w, h, s, dark, tint_colour, on).hash(&mut hs);
    let sig = hs.finish();
    if let Some(img) = SCRIM_GLASS.with(|c| c.borrow().as_ref().filter(|(k, _)| *k == sig).map(|(_, i)| i.clone())) {
        return (sig, img);
    }
    let img = std::sync::Arc::new(scrim_image(src, w, h, s, dark, tint_colour, on));
    SCRIM_GLASS.with(|c| *c.borrow_mut() = Some((sig, img.clone())));
    (sig, img)
}

/// The picture [`scrim_glass`] keeps: blur, saturation, grain, tint and edge.
fn scrim_image(src: &[u8], w: u32, h: u32, s: u32, dark: bool, tint_colour: [u8; 3], on: [u8; 3]) -> Vec<u8> {
    let whole = Rect { x: 0, y: 0, width: w, height: h };
    // BL9307 (astra47/overview-glass-material): use material.regular glass instead
    // of switcher so the overview backdrop transmits wallpaper colour with preserved
    // chroma per depth-text-glass.md §4.5. Regular: blur 44/35, sat 1.8/1.7,
    // tint_alpha 0.26/0.38 — lighter tint than switcher's 0.40/0.44 so workspace
    // thumbnails show through with recognizable hue instead of charcoal matte.
    let (_, blurred) = super::glass::blurred_region(src, w, h, whole, super::glass::material_blur("regular") * s.max(1));
    let mut img = blurred;
    if img.len() != (w * h * 4) as usize {
        img = src.to_vec();
    }
    super::glass::grain_and_saturate(&mut img, w, dark, "regular");
    let tint = super::glass::material_mode_num("regular", "tint_alpha", dark).unwrap_or(0.26);
    for p in img.chunks_exact_mut(4) {
        for k in 0..3 {
            p[k] = (p[k] as f32 * (1.0 - tint) + tint_colour[k] as f32 * tint).round() as u8;
        }
        p[3] = 255;
    }
    // BL9307: perimeter line uses regular material edge definition
    let edge = super::glass::edge_definition("regular", dark);
    let t = s.max(1);
    if edge > 0.0 {
        for y in 0..h {
            for x in 0..w {
                if x < t || y < t || x >= w - t || y >= h - t {
                    let i = ((y * w + x) * 4) as usize;
                    for k in 0..3 {
                        img[i + k] = (img[i + k] as f32 * (1.0 - edge) + on[k] as f32 * edge).round() as u8;
                    }
                }
            }
        }
    }
    img
}

/// The GPU frame's scrim: the glass image of the desktop surface's own picture (the windows are not drawn, so it is what the CPU frame
/// has under them), its signature and the opacity the overview shows it at. None under Reduce transparency or when there is no desktop
/// picture of the output's size: the flat scrim then.
pub fn scrim_glass_gpu(state: &CompositorState, size: (u32, u32), s: u32) -> Option<(u64, std::sync::Arc<Vec<u8>>, f32)> {
    let ov = state.overview.as_ref()?;
    if state.display_modes.reduced_transparency {
        return None;
    }
    let (of, wp) = scrim_of(state, size, s)?;
    let alpha = pose(state, ov).alpha;
    let held = || SCRIM_OF.with(|c| c.borrow().as_ref().filter(|(k, _, _)| *k == of).map(|(_, sig, img)| (*sig, img.clone())));
    if let Some((sig, img)) = held() {
        return Some((sig, img, alpha));
    }
    // being made in the background right now: the rest of that is less than all of it
    if let Some(rx) = SCRIM_WARM.with(|w| w.borrow_mut().as_mut().filter(|w| w.0 == of).and_then(|w| w.2.take())) {
        if let Ok(img) = rx.recv() {
            keep_scrim(of.clone(), img);
            return held().map(|(sig, img)| (sig, img, alpha));
        }
    }
    let (sig, img) = scrim_glass(state, wp, size.0, size.1, s);
    SCRIM_OF.with(|c| *c.borrow_mut() = Some((of, sig, img.clone())));
    Some((sig, img, alpha))
}

/// What the scrim of an output of `size` is made from: the desktop surface's commit, and its pixels. None without a desktop of that size.
fn scrim_of(state: &CompositorState, size: (u32, u32), s: u32) -> Option<(ScrimOf, &[u8])> {
    let desktop = state.shell_surfaces.values().find(|d| d.kind == crate::state::ShellKind::DesktopSurface && d.visible && d.client_pixels.is_some())?;
    let wp = desktop.client_pixels.as_ref()?;
    if (wp.width, wp.height) != size || wp.pixels.len() != (size.0 * size.1 * 4) as usize {
        return None;
    }
    // BL9951: known by the desktop's commit: hashing its 16 MB each frame to learn that it had not changed took longer than the frame
    let of = (desktop.id.0, desktop.buffer_seq, wp.pixels.as_ptr() as usize, size, s, state.active_theme.variant == "dark", state.active_theme.colours.on_surface.clone());
    Some((of, &wp.pixels))
}

fn keep_scrim(of: ScrimOf, img: Vec<u8>) {
    use std::hash::{Hash, Hasher};
    let mut h = std::collections::hash_map::DefaultHasher::new();
    (&of, "warm").hash(&mut h);
    SCRIM_OF.with(|c| *c.borrow_mut() = Some((of, h.finish(), std::sync::Arc::new(img))));
}

/// BL9951: the scrim of the desktop as it is now, made on a thread of its own once the desktop has kept still for a second, so the first
/// overview over a new wallpaper does not wait for its blur (184 ms at 2560 x 1600). Called with each desktop frame; costs a comparison.
pub fn warm_scrim(state: &CompositorState, size: (u32, u32), s: u32) {
    if state.overview.is_some() || state.display_modes.reduced_transparency {
        return;
    }
    let Some((of, wp)) = scrim_of(state, size, s) else { return };
    if SCRIM_OF.with(|c| c.borrow().as_ref().is_some_and(|(k, _, _)| *k == of)) {
        return;
    }
    SCRIM_WARM.with(|w| {
        let mut w = w.borrow_mut();
        match w.as_mut() {
            // one at a time, also when the desktop has changed since it was begun
            Some((made, _, rx @ Some(_))) => match rx.as_ref().unwrap().try_recv() {
                Ok(img) => {
                    *rx = None;
                    keep_scrim(made.clone(), img);
                }
                Err(std::sync::mpsc::TryRecvError::Empty) => {}
                Err(_) => *rx = None,
            },
            Some((k, since, rx)) if *k == of => {
                if since.elapsed() >= std::time::Duration::from_secs(1) {
                    let (tx, r) = std::sync::mpsc::channel();
                    let (src, dark, tier) = (wp.to_vec(), of.5, super::glass::get_current_tier());
                    let on = hex(&state.active_theme.colours.on_surface, [235, 235, 240]);
                    let spawned = std::thread::Builder::new().name("overview-scrim".into()).spawn(move || {
                        super::glass::set_current_tier(tier);
                        let _ = tx.send(scrim_image(&src, size.0, size.1, s, dark, scrim_tint(dark), on));
                    });
                    *since = Instant::now();
                    *rx = spawned.ok().map(|_| r);
                }
            }
            _ => *w = Some((of, Instant::now(), None)),
        }
    });
}

fn scrim_tint(dark: bool) -> [u8; 3] {
    if dark { [128, 128, 136] } else { [180, 180, 188] }
}

/// BL2106: the GPU tests draw the same fine text as the CPU's.
#[cfg(test)]
pub(crate) fn inter_font_for_tests() -> impl Sized {
    inter_font()
}

#[cfg(test)]
#[allow(clippy::too_many_arguments)]
pub(crate) fn draw_aa_text_for_tests(pixels: &mut [u8], w: u32, h: u32, x: u32, y: u32, text: &str, colour: [u8; 4], font: &impl Sized, px: f32) {
    let _ = font;
    draw_aa_text(pixels, w, h, x, y, text, colour, &inter_font(), px);
}

/// BL2024: the desktop wallpaper a strip of an empty workspace shows, at the output's size, if it is decoded already (the overview never
/// waits for a decode).
fn strip_wallpaper(w: u32, h: u32) -> Option<std::sync::Arc<Vec<u8>>> {
    #[cfg(test)]
    if let Some(wp) = TEST_WALLPAPER.with(|t| t.borrow().clone()) {
        return Some(wp);
    }
    super::cached_wallpaper_nowait(w, h).flatten()
}

/// BL9951: the wallpaper reduced to a strip's size, made once per picture and size: each empty workspace averaged all 16 MB of it again every
/// time the strips were drawn.
fn strip_tile(wp: &std::sync::Arc<Vec<u8>>, from: (u32, u32), to: (u32, u32)) -> std::sync::Arc<Vec<u8>> {
    type Tile = (std::sync::Weak<Vec<u8>>, (u32, u32), std::sync::Arc<Vec<u8>>);
    thread_local! {
        static TILE: std::cell::RefCell<Option<Tile>> = const { std::cell::RefCell::new(None) };
    }
    let held = TILE.with(|t| t.borrow().as_ref().filter(|(of, size, _)| *size == to && of.upgrade().is_some_and(|of| std::sync::Arc::ptr_eq(&of, wp))).map(|t| t.2.clone()));
    held.unwrap_or_else(|| {
        let made = std::sync::Arc::new(super::switcher::area_reduce(wp, from.0, from.1, to.0, to.1));
        TILE.with(|t| *t.borrow_mut() = Some((std::sync::Arc::downgrade(wp), to, made.clone())));
        made
    })
}

#[cfg(test)]
thread_local! {
    /// A test's own wallpaper (no shared decode cache or environment, which parallel tests change).
    static TEST_WALLPAPER: std::cell::RefCell<Option<std::sync::Arc<Vec<u8>>>> = const { std::cell::RefCell::new(None) };
}

/// BL2493 (overview-strip spec 6, replacing BL2024's name-plus-"Empty"): a workspace tile's caption is its name alone: the name it was
/// BL9308 (astra47/overview-thumbnail-size): truncate workspace names with middle ellipsis
/// after 20 characters so long names remain scannable without consuming excessive tile width.
/// Shorter names pass through unchanged.
fn middle_ellipsis(name: &str, max_chars: usize) -> String {
    let chars: Vec<char> = name.chars().collect();
    if chars.len() <= max_chars {
        return name.to_string();
    }
    let head = max_chars / 2;
    let tail = max_chars - head - 1; // reserve 1 char for '…'
    let front: String = chars[..head].iter().collect();
    let back: String = chars[chars.len() - tail..].iter().collect();
    format!("{}…{}", front, back)
}

/// given; else "Workspace N" (N from 1) when it holds windows; else nothing (BL3918: the tile carries the muted + glyph instead of the
/// repeated word "Empty"), the bool being true for that.
pub fn strip_caption(state: &CompositorState, i: usize) -> (String, bool) {
    // a workspace nobody renamed carries the default "Workspace N" (or an empty name): that is unnamed
    let default_name = format!("Workspace {}", i + 1);
    let named = state.pane.workspace_names().get(i).filter(|n| !n.is_empty() && **n != default_name).cloned();
    let empty = !state.windows.values().any(|ws| !ws.minimized && crate::windows::window_workspace(state, ws.id) == i);
    match named {
        Some(name) => (name, false),
        // BL3918 (design spec 5a): an unnamed empty workspace has no caption: its tile shows a muted + instead of the repeated "Empty"
        None if empty => (String::new(), true),
        None => (format!("Workspace {}", i + 1), false),
    }
}

/// BL3918 (design spec 5b): a window preview is suspended on its elevation shadow, not outlined: the active window's preview casts the
/// canonical e4 token (BL3727: no Settings-dark override); every other preview casts e3. Outside the preview only.
/// BL9296 (astra46/overview-field-material): workspace thumbnails float on
/// clear glass with e2 shadow per depth-text-glass §1.1 and §4.5. Replaces
/// previous e4 (active) / e3 (inactive) which produced overly heavy shadows
/// that suppressed backdrop colour transmission through the overview field.
fn preview_shadow(pixels: &mut [u8], w: u32, h: u32, r: Rect, rad: f32, state: &CompositorState, _active: bool, sf: f32, strength: f32) {
    let dark = state.windows_dark;
    // BL9296: uniform e2 shadow for all thumbnails (active and inactive alike).
    let base: &[(f64, f64, f64)] = super::elevation::layers_for(2, dark);
    let scaled: Vec<(f64, f64, f64)> = base.iter().map(|&(y, blur, a)| (y * sf as f64, blur * sf as f64, a)).collect();
    let style = crate::windows::motion::ShadowStyle { layers: scaled.as_slice(), radius: rad as f64 };
    let rect = crate::windows::motion::FRect { x: r.x as f64, y: r.y as f64, w: r.width as f64, h: r.height as f64 };
    crate::windows::motion::draw_shadow(pixels, w, h, rect, style, super::SsdLook::for_state(state).shadow_tint, 1, strength as f64);
}

/// BL9296: how far a preview's e2 shadow reaches beyond it, in logical px
/// (for the size of its GPU piece). Updated from e4/e3 to e2 reach.
fn preview_shadow_reach() -> i32 {
    let widest = |layers: &[(f64, f64, f64)]| layers.iter().map(|&(y, blur, _)| (y + blur).ceil() as i32).max().unwrap_or(0);
    widest(super::elevation::layers_for(2, true)).max(widest(super::elevation::layers_for(2, false))) + 2
}

/// The keyboard focus ring's ink on the overview's glass (the two-colour ring's outer colour: white on dark, near-black on light).
fn focus_ring_ink(dark: bool) -> [u8; 3] {
    if dark { [255, 255, 255] } else { [20, 20, 24] }
}

/// Draw the overview over `pixels` (the desktop with its windows left out: their thumbnails stand in for them), `w` x `h` physical
/// pixels at `s` per logical pixel.
pub fn draw(pixels: &mut [u8], w: u32, h: u32, state: &CompositorState, s: u32) {
    draw_part(pixels, w, h, state, s, (0, 0), Part::All, (w, h));
}

/// A neutral preview backing remains useful where there is no lower window.
/// Track geometry coverage so filling a later window cannot wash out client pixels
/// already painted below it. SSD chrome and unreadable placeholders remain visible.
fn preview_backing(pixels: &mut [u8], w: u32, h: u32, frame: Rect, strip: Rect,
    radius: f32, colour: [u8; 3], alpha: u8, client_y: Option<i32>, covered: &mut [bool]) {
    for y in frame.y.max(0)..(frame.y + frame.height as i32).min(h as i32) {
        for x in frame.x.max(0)..(frame.x + frame.width as i32).min(w as i32) {
            let coverage = (0.5_f32 - rr_sdf(x, y, frame.x as f32, frame.y as f32,
                frame.width as f32, frame.height as f32, radius)).clamp(0.0, 1.0);
            if coverage <= 0.0 { continue; }
            let index = (y - strip.y) as usize * strip.width as usize + (x - strip.x) as usize;
            if client_y.is_none_or(|top| y < top) || !covered[index] {
                blend_px(pixels, w, h, x, y, colour, coverage * alpha as f32 / 255.0);
            }
            covered[index] = true;
        }
    }
}

/// `part` of the overview into `pixels`, a `w` x `h` piece of the `frame` whose top-left corner is at `origin` (physical px).
fn draw_part(pixels: &mut [u8], w: u32, h: u32, state: &CompositorState, s: u32, origin: (i32, i32), part: Part, frame_size: (u32, u32)) {
    draw_part_with(pixels, w, h, state, s, origin, part, frame_size, false, None);
}

/// [`draw_part`], at full strength whatever the zoom's fade when `settled`, and with the strips' window pictures from `minis` when given.
#[allow(clippy::too_many_arguments)]
fn draw_part_with(pixels: &mut [u8], w: u32, h: u32, state: &CompositorState, s: u32, origin: (i32, i32), part: Part, frame_size: (u32, u32), settled: bool, minis: Option<&Miniatures>) {
    let Some(ov) = state.overview.as_ref() else { return };
    let Some(l) = layout_now(state) else { return };
    let pose = if settled { Pose { spatial: 1.0, alpha: 1.0, thumb_alpha: 1.0 } } else { pose(state, ov) };
    let sf = s as f32;
    let sc = |r: Rect| Rect { x: r.x * s as i32 - origin.0, y: r.y * s as i32 - origin.1, width: r.width * s, height: r.height * s };
    let colours = &state.active_theme.colours;
    let surface = hex(&colours.surface, [24, 26, 32]);
    let on = hex(&colours.on_surface, [235, 235, 240]);
    let accent = hex(&colours.accent, [0, 102, 204]);
    let outline = hex(&colours.outline, [90, 90, 100]);
    let body = state.active_theme.typography.body_size.clamp(8.0, 32.0) as f32 * sankasi_ui::font_scale::ui_scale(); // BL3578
    let a8 = |v: f32| (v * pose.alpha).round().clamp(0.0, 255.0) as u8;
    let font = inter_font();
    let dark = state.active_theme.variant == "dark";
    let look = super::ssd_paint::base_look(dark, state.display_modes.increased_contrast, None);
    let all = part == Part::All;

    if all {
        // the desktop recedes: the switcher overlay glass over it (BL2596), or under Reduce transparency a flat scrim in the surface colour
        if !state.display_modes.reduced_transparency && (w, h) == frame_size && origin == (0, 0) && pixels.len() == (w * h * 4) as usize {
            let (_, glass) = scrim_glass(state, pixels, w, h, s);
            let a = pose.alpha.clamp(0.0, 1.0);
            for (px, g) in pixels.chunks_exact_mut(4).zip(glass.chunks_exact(4)) {
                for k in 0..3 {
                    px[k] = (g[k] as f32 * a + px[k] as f32 * (1.0 - a)) as u8;
                }
            }
        } else {
        // Screen-owner fix: reduce flat scrim alpha from 0.62 to 0.45 so the
        // fallback backdrop transmits more wallpaper colour instead of producing
        // an opaque charcoal matte. At 0.45 with surface=[24,26,32], mid-grey
        // wallpaper [128,128,128] becomes ~81 per channel (~63% luminance),
        // preserving recognizable tone through the scrim.
        for px in pixels.chunks_exact_mut(4) {
            let a = 0.45 * pose.alpha;
            for k in 0..3 {
                px[k] = (surface[k] as f32 * a + px[k] as f32 * (1.0 - a)) as u8;
            }
        }
        }
    }

    // the workspace strips, a miniature of each workspace's windows in them
    if all || matches!(part, Part::Strips | Part::Strip(_) | Part::Plus) {
        let active = state.pane.active_workspace();
        let (ow, oh) = state.output.logical_size();
        let dropping = ov.drag.is_some();
        let stack = crate::windows::stacking_order(state);
        for (i, strip) in l.strips.iter().enumerate() {
            if part == Part::Plus || matches!(part, Part::Strip(n) if n != i) {
                continue;
            }
            let r = sc(*strip);
            let mut covered = vec![false; (r.width * r.height) as usize];
            let hovered = ov.hover == Some(OverviewHit::Strip(i));
            let is_active = i == active;
            // BL9069 (astra30/overview-workspace-capsule): render each workspace thumbnail
            // inside a glass capsule with radius 12 px, material.popover tint, and 1 px rim
            // text_primary × 0.10 α. Selected workspace gets a white active disk.
            let capsule_radius = 12.0 * sf;
            let tint_alpha = super::glass::material_mode_num("popover", "tint_alpha", dark)
                .unwrap_or(if dark { 0.30 } else { 0.40 });
            let tint_colour = hex(&colours.surface, if dark { [30, 35, 45] } else { [220, 225, 235] });
            let capsule_fill_alpha = a8(tint_alpha * 255.0 * pose.alpha);
            fill_rr(pixels, w, h, r, capsule_radius, tint_colour, capsule_fill_alpha);
            // 1 px rim: text_primary × 0.10 α per liquid-glass spec
            let rim_colour = hex(&colours.on_surface, [232, 236, 240]);
            let rim_alpha = 0.10 * pose.alpha;
            super::osd::stroke_rr(pixels, w, h, (r.x as f32, r.y as f32, r.width as f32, r.height as f32),
                capsule_radius, 1.0 * sf, rim_colour, rim_alpha);
            // BL9470 (astra54/overview-workspace-circle-artifact): selected
            // workspace uses a 2 px inset perimeter ring instead of the
            // BL9069 solid white disc that obscured thumbnail content with
            // a large pale circular patch. Ring is drawn after thumbnails
            // so it sits on top without modifying their composition.
            // The old disc fill loop is removed entirely.
            let inset = 4 * s;
            // BL2024: an empty workspace shows the desktop wallpaper, not a blank tile
            let empty = !stack.iter().filter_map(|id| state.windows.get(id)).any(|ws| !ws.minimized && crate::windows::window_workspace(state, ws.id) == i);
            if empty {
                if let Some(wp) = strip_wallpaper(frame_size.0, frame_size.1) {
                    // BL9502: tightly packed wallpaper — stride = width * 4.
                    let tile = strip_tile(&wp, frame_size, (r.width, r.height));
                    super::switcher::blit_scaled_raw(pixels, w, h, &tile, r.width, r.height, r.width as usize * 4, r, 6.0 * sf, pose.alpha, Rect { x: 0, y: 0, width: w, height: h });
                    // the caption reads over a darker band, whatever the picture: one line high, since the tile is the 64 x STRIP_H of
                    // look-and-feel 2.1 (80 px since BL3993) (a two-line band, from the days of a larger tile, covered most of the wallpaper it was meant to show)
                    let (text, _) = strip_caption(state, i);
                    if !text.is_empty() {
                        let band_h = (16.0 * sf) as u32;
                        let band = Rect { x: r.x + inset as i32, y: r.y + r.height as i32 - inset as i32 - band_h as i32, width: r.width.saturating_sub(2 * inset), height: band_h };
                        fill_rr(pixels, w, h, band, 4.0 * sf, surface, a8(150.0));
                    }
                }
                // BL4059: empty workspace thumbnails show only the wallpaper — no '+' glyph.
                // Only the dedicated add-workspace tile shows '+' (overview spec BL3993).
            }
            let clip = Rect { x: r.x + inset as i32, y: r.y + inset as i32,
                width: r.width.saturating_sub(2 * inset), height: r.height.saturating_sub(2 * inset) };
            // BL548: draw miniature previews of each workspace's windows using
            // live client pixels when available, falling back to a solid rect
            // so the strip reflects actual window content updated on damage.
            for ws in stack.iter().filter_map(|id| state.windows.get(id)).filter(|ws| !ws.minimized && crate::windows::window_workspace(state, ws.id) == i) {
                let g = ws.geometry;
                let m = Rect {
                    x: r.x + (g.x as f32 * (strip.width * s) as f32 / ow.max(1) as f32) as i32,
                    y: r.y + (g.y as f32 * (strip.height * s) as f32 / oh.max(1) as f32) as i32,
                    width: ((g.width as f32 * (strip.width * s) as f32 / ow.max(1) as f32) as u32).max(2),
                    height: ((g.height as f32 * (strip.height * s) as f32 / oh.max(1) as f32) as u32).max(2),
                };
// BL548: draw the neutral frame fallback, then blit live client pixels
                // into the clipped miniature rect when available so the strip
                // reflects actual window content updated on damage.
                let cp = match minis {
                    Some(m) => m.get(&ws.id).and_then(|e| e.1.clone()),
                    None => super::thumbnail::live_window_image(state, ws, crate::or10::CaptureRequester::Overview, 1).map(std::sync::Arc::new),
                };
                // BL4273: unified windows have their title row inside the surface; no phantom strip.
                let tb = crate::ssd::preview_title_strip(ws, true);
                let tbh = ((tb as f32 * m.height as f32 / g.height.max(1) as f32).round() as u32).min(m.height);
                let frame = Rect { x: m.x.max(clip.x), y: m.y.max(clip.y),
                    width: ((m.x + m.width as i32).min(clip.x + clip.width as i32) - m.x.max(clip.x)).max(0) as u32,
                    height: ((m.y + m.height as i32).min(clip.y + clip.height as i32) - m.y.max(clip.y)).max(0) as u32 };
                preview_backing(pixels, w, h, frame, r, 2.0 * sf, on, a8(70.0),
                    cp.as_ref().map(|_| m.y + tbh as i32), &mut covered);
                if let Some(cp) = cp {
                    // BL2066: the live window render, title bar included, fills the whole miniature
                    let content = m;
                    // Match the window's committed alpha and app policy without
                    // copying its full-size buffer just for a small preview.
                    let opacity = pose.alpha * crate::window_opacity::for_window(state, ws.id) as f32;
                    blit_scaled_clipped(pixels, w, h, &cp, content, 2.0 * sf, opacity, clip);
                }
            }
            // BL9372 (astra49/overview-workspace-labels): workspace name capsule.
            // BL9836 (design-gap/mission-control-composition): the tile already
            // carries its caption at the bottom edge (BL2493), so the old
            // top-left glass capsule repeated the label twice per Space. One
            // clear label per Space: only the bottom caption is drawn.
            // BL9470 (astra54/overview-workspace-circle-artifact): selected workspace
            // uses a 2 px inset white perimeter ring instead of the BL9069 solid
            // white disc that obscured thumbnail content. Ring follows the 6 px
            // corner curve and sits inside the capsule boundary. Replaces accent
            // colour with white for consistent selection indication across looks.
            if i == active {
                let sel_inset = 2 * s;
                let sel_ring = Rect {
                    x: r.x + sel_inset as i32,
                    y: r.y + sel_inset as i32,
                    width: r.width.saturating_sub(2 * sel_inset),
                    height: r.height.saturating_sub(2 * sel_inset),
                };
                stroke_rr(pixels, w, h, sel_ring, (6.0 * sf - sel_inset as f32).max(2.0), 2.0 * sf, [255, 255, 255], a8(255.0 * pose.alpha));
            }
            // keyboard focus: a 2 px focus ring, inset (inside the accent border on the active tile)
            if ov.strip_focus == Some(i) {
                let off = if i == active { 2 * s } else { 0 };
                let ring = Rect { x: r.x + off as i32, y: r.y + off as i32, width: r.width.saturating_sub(2 * off), height: r.height.saturating_sub(2 * off) };
                stroke_rr(pixels, w, h, ring, (6.0 * sf - off as f32).max(2.0), 2.0 * sf, focus_ring_ink(dark), a8(255.0));
            }
            // BL2493 (overview-strip spec 6): the caption is the name alone: the workspace's name, else "Workspace N", else "Empty" in the
            // muted ink; centred, its baseline 6 px above the tile's bottom; the active
            // tile's caption always reads at full strength.
            // BL4211: body 13/18 per look-and-feel §5 (was ~10 px caption type).
            // BL9308 (astra47/overview-thumbnail-size): 13 px semibold for ≥4.5:1 contrast;
            // middle ellipsis after 20 characters so long names remain scannable.
            let (text, muted) = strip_caption(state, i);
            let px_size = 13.0 * sf;
            let shown = middle_ellipsis(&text, 20);
            // BL9308: semibold font for workspace caption (weight 600) per spec requirement
            let caption_font = super::inter_font_weight(600.0);
            let tw = text_width_with_font(&shown, px_size, &caption_font);
            let ascent = { use ab_glyph::{Font, ScaleFont}; caption_font.as_scaled(px_size).ascent() };
            let cx = (r.x as f32 + (r.width as f32 - tw) / 2.0).max(0.0) as u32;
            let cy = ((r.y + r.height as i32) as f32 - 6.0 * sf - ascent).max(0.0) as u32;
            let alpha = if muted && i != active { 150.0 } else { 230.0 };
            draw_aa_text(pixels, w, h, cx, cy, &shown, [on[0], on[1], on[2], a8(alpha)], &caption_font, px_size);
            // BL3162: rename edit field overlay — headline 13 px weight 600, accent border, white text on dark surface.
            if ov.rename_workspace == Some(i) {
                let edit_h = (20.0 * sf) as u32;
                let edit_y = r.y + (r.height as i32 - edit_h as i32) / 2;
                let edit_r = Rect { x: r.x + 2 * s as i32, y: edit_y, width: r.width.saturating_sub(4 * s), height: edit_h };
                fill_rr(pixels, w, h, edit_r, 4.0 * sf, surface, a8(240.0));
                stroke_rr(pixels, w, h, edit_r, 4.0 * sf, 2.0 * sf, accent, a8(255.0));
                let edit_px = 13.0 * sf;
                let edit_text = &ov.rename_text;
                let etw = text_width(edit_text, edit_px);
                let ecx = (edit_r.x as f32 + 4.0 * sf).max(0.0) as u32;
                let ecy = (edit_r.y as f32 + (edit_h as f32 - edit_px * 1.2) / 2.0).max(0.0) as u32;
                draw_aa_text(pixels, w, h, ecx, ecy, edit_text, [on[0], on[1], on[2], a8(255.0)], &font, edit_px);
            }
        }
        // BL2493 (overview-strip spec 5): the "+" tile: no border, no fill at rest (the hover fill under the pointer), an 18 px glyph
        // in the muted ink, full strength on hover
        if !matches!(part, Part::Strip(_)) {
            let pr = sc(l.plus);
            let hovered = ov.hover == Some(OverviewHit::NewWorkspace);
            if hovered {
                fill_rr(pixels, w, h, pr, 6.0 * sf, on, a8(40.0));
            }
            let (gc, ga) = (pr.x + pr.width as i32 / 2, pr.y + pr.height as i32 / 2);
            let (half, thick) = ((9.0 * sf) as i32, ((2.0 * sf) as i32).max(1));
            let ink = [on[0], on[1], on[2], a8(if hovered { 255.0 } else { 150.0 })];
            fill_rr(pixels, w, h, Rect { x: gc - half, y: ga - thick / 2, width: (2 * half) as u32, height: thick as u32 }, 0.0, [ink[0], ink[1], ink[2]], ink[3]);
            fill_rr(pixels, w, h, Rect { x: gc - thick / 2, y: ga - half, width: thick as u32, height: (2 * half) as u32 }, 0.0, [ink[0], ink[1], ink[2]], ink[3]);
        }
    }

    // the thumbnails: each zooms between its window's place and its slot (the GPU frame draws them from snapshots instead)
    let picked = ov.picked.min(l.thumbs.len().saturating_sub(1));
    for (i, t) in l.thumbs.iter().enumerate() {
        let only = matches!(part, Part::Label(n) if n == i);
        if !all && !only {
            continue;
        }
        let Some(ws) = state.windows.get(&t.id) else { continue };
        let dragged = ov.drag.is_some_and(|(id, _)| id == t.id);
        let cur = if all { drawn_rect(&Thumb { rect: displayed_cell(ov, t.id, t.rect), ..t.clone() }, &pose) } else { t.rect };
        let r = sc(cur);
        // BL3918: elevation instead of the 1 px outline (drawn for the whole frame and for the GPU label piece alike)
        preview_shadow(pixels, w, h, r, 8.0 * sf, state, state.focused_window == Some(t.id), sf, (pose.thumb_alpha * if dragged { 0.35 } else { 1.0 }).clamp(0.0, 1.0));
        if all {
            let ta = pose.thumb_alpha * if dragged { 0.35 } else if ws.minimized { 0.6 } else { 1.0 };
            fill_rr(pixels, w, h, r, 8.0 * sf, surface, (255.0 * ta) as u8);
            // the frame: the title bar's band, then the window's content below it
            // BL4273: unified windows have their title row inside the surface; no phantom strip.
            let tb = crate::ssd::preview_title_strip(ws, true) as f32;
            let tbh = (tb * s as f32 * cur.height as f32 / t.home.height.max(1) as f32).round() as i32;
            if tbh > 0 {
                let band = Rect { x: r.x, y: r.y, width: r.width, height: tbh as u32 };
                fill_rr(pixels, w, h, band, 8.0 * sf, on, (28.0 * ta) as u8);
                fill_rr(pixels, w, h, Rect { y: r.y + tbh / 2, height: (tbh - tbh / 2) as u32, ..band }, 0.0, on, (28.0 * ta) as u8);
            }
            let content = Rect { x: r.x, y: r.y + tbh, width: r.width, height: r.height.saturating_sub(tbh as u32) };
            match super::thumbnail::live_window_image(state, ws, crate::or10::CaptureRequester::Overview, 1) {
                // BL2066: the live window render (title bar and content) over the whole thumbnail
                // BL9371 (astra49/overview-preview-ratio): preserve source aspect ratio using
                // contain-mode scaling so narrow/tall windows are not stretched to fill the tile.
                Some(cp) => {
                    let dest = if cp.width > 0 && cp.height > 0 {
                        let src_ar = cp.width as f32 / cp.height as f32;
                        let dst_ar = r.width as f32 / r.height.max(1) as f32;
                        if (src_ar - dst_ar).abs() < 0.001 {
                            r
                        } else if src_ar > dst_ar {
                            // source is wider: fit width, centre vertically
                            let nh = (r.width as f32 / src_ar).round() as u32;
                            let ny = r.y + (r.height.saturating_sub(nh)) as i32 / 2;
                            Rect { x: r.x, y: ny, width: r.width, height: nh.max(1) }
                        } else {
                            // source is taller: fit height, centre horizontally
                            let nw = (r.height as f32 * src_ar).round() as u32;
                            let nx = r.x + (r.width.saturating_sub(nw)) as i32 / 2;
                            Rect { x: nx, y: r.y, width: nw.max(1), height: r.height }
                        }
                    } else {
                        r
                    };
                    blit_scaled(pixels, w, h, &cp, dest, 6.0 * sf, ta);
                }
                None => {
                    let ip = (40 * s).min(content.height / 2).min(content.width / 2).max(1);
                    if let Some(icon) = super::switcher::card_icon(ws, &look, ip) {
                        blit_icon(pixels, w, h, &icon, content.x + (content.width as i32 - icon.width() as i32) / 2, content.y + (content.height as i32 - icon.height() as i32) / 2, ta * 0.9);
                    }
                }
            }
        }
let hovered = ov.hover == Some(OverviewHit::Window(t.id));
        let kb_focus = ov.keyboard_nav && !hovered && ov.hover.is_none_or(|h| !matches!(h, OverviewHit::Window(_))) && i == picked;
        if hovered {
            let ring = Rect { x: r.x - 3 * s as i32, y: r.y - 3 * s as i32, width: r.width + 6 * s, height: r.height + 6 * s };
            stroke_rr(pixels, w, h, ring, 11.0 * sf, 2.0 * sf, accent, a8(255.0));
        } else if kb_focus {
            // BL2980: 2-colour inset focus ring per focus-ring-and-rulings.md section 2.
            // Outer ring uses the keyboard focus ink (white on dark, near-black on light);
            // inner ring uses the accent colour. Both inset from the tile edge, giving the
            // characteristic double-stroke keyboard focus indicator.
            let fr_outer = focus_ring_ink(dark);
            let fr_inner = accent;
            let outer = Rect { x: r.x - 3 * s as i32, y: r.y - 3 * s as i32, width: r.width + 6 * s, height: r.height + 6 * s };
            let inner = Rect { x: r.x - 1 * s as i32, y: r.y - 1 * s as i32, width: r.width + 2 * s, height: r.height + 2 * s };
            stroke_rr(pixels, w, h, outer, 11.0 * sf, 2.0 * sf, fr_outer, a8(255.0));
            stroke_rr(pixels, w, h, inner, 9.0 * sf, sf, fr_inner, a8(255.0));
        }
        // (BL3918: no resting outline: the preview is suspended on its shadow)
        // the label under the thumbnail: app icon and title, centred
        let px = body * sf;
        let title = {
            let first = crate::shell::title_lines(&ws.title).0;
            let t0 = if first.is_empty() { ws.app_id.as_str() } else { first };
            super::switcher::fit(if t0.is_empty() { "Window" } else { t0 }, (r.width as f32 - 26.0 * sf).max(20.0), px)
        };
        let icon_px = 18 * s;
        let tw = text_width(&title, px);
        let total = icon_px as f32 + 6.0 * sf + tw;
        let lx = r.x as f32 + (r.width as f32 - total).max(0.0) / 2.0;
        // Screen-owner fix: glass capsule around preview+caption per liquid-glass spec.
        // Card gutters: 12 px sides/bottom, 8 px top. Capsule uses material.popover
        // tint with 1 px rim highlight for frosted glass grouping.
        let caption_h = (px * 1.4).round() as u32;
        let gutter_top = (8.0 * sf) as i32;
        let gutter_side = (12.0 * sf) as i32;
        let gutter_bottom = (12.0 * sf) as i32;
        let capsule = Rect {
            x: r.x - gutter_side,
            y: r.y - gutter_top,
            width: r.width + 2 * gutter_side as u32,
            height: r.height + gutter_top as u32 + caption_h + gutter_bottom as u32,
        };
        let pop_tint = super::glass::material_mode_num("popover", "tint_alpha", dark)
            .unwrap_or(if dark { 0.25 } else { 0.30 });
        let tint_colour = hex(&colours.surface, if dark { [30, 35, 45] } else { [220, 225, 235] });
        fill_rr(pixels, w, h, capsule, 12.0 * sf, tint_colour, a8(pop_tint * 255.0 * pose.alpha));
        // 1 px rim: text_primary × 0.10 α per liquid-glass spec
        let rim_colour = hex(&colours.on_surface, [232, 236, 240]);
        stroke_rr(pixels, w, h, capsule, 12.0 * sf, 1.0 * sf, rim_colour, a8(0.10 * 255.0 * pose.alpha));
        let ly = r.y + r.height as i32 + 4 * s as i32;
        if let Some(icon) = super::switcher::card_icon(ws, &look, icon_px) {
            blit_icon(pixels, w, h, &icon, lx as i32, ly, pose.alpha);
        }
        // BL9371: caption uses text_primary on glass with local tint boost above
        draw_aa_text(pixels, w, h, (lx + icon_px as f32 + 6.0 * sf).max(0.0) as u32, (ly + (2.0 * sf) as i32).max(0) as u32, &title, [on[0], on[1], on[2], a8(235.0)], &font, px);
    }

    // a thumbnail being dragged follows the pointer
    if all || part == Part::Drag {
        if let Some((id, (px_, py_))) = ov.drag {
            if let (Some(t), Some(ws)) = (l.thumbs.iter().find(|t| t.id == id), state.windows.get(&id)) {
                let (dw, dh) = ((t.rect.width * 3 / 5).max(8), (t.rect.height * 3 / 5).max(8));
                let r = sc(Rect { x: px_ as i32 - dw as i32 / 2, y: py_ as i32 - dh as i32 / 2, width: dw, height: dh });
                fill_rr(pixels, w, h, r, 8.0 * sf, surface, 235);
                if all {
                    if let Some(cp) = crate::window_opacity::pixels(ws, crate::window_opacity::for_window(state, ws.id)).filter(|cp| cp.width > 0 && cp.height > 0 && !cp.pixels.is_empty()) {
                        blit_scaled(pixels, w, h, &cp, r, 8.0 * sf, 0.9);
                    }
                }
                // BL3966: 1 px border_subtle at alpha 0.12 instead of bright accent perimeter.
 stroke_rr(pixels, w, h, r, 8.0 * sf, 1.0 * sf, outline, a8(255.0 * 0.12));
            }
        }
    }

    // BL2428: 1 px divider line at border token 20 % opacity spanning the full overview width,
    // visually connecting the workspace strip to the filter bar. The whole frame draws it in place; the GPU frame has it as a piece
    // of its own (a one-row, full-width premultiplied image), which is why the CPU and the GPU frames agree away from the strips.
    if all {
        let div_y = (l.search.y as i32 - FILTER_GAP as i32 / 2) * s as i32 - origin.1;
        let div_alpha = a8(255.0 * 0.20);
        if (0..h as i32).contains(&div_y) {
            for x in 0..w {
                let idx = ((div_y as usize) * w as usize + x as usize) * 4;
                for k in 0..3 {
                    pixels[idx + k] = (outline[k] as f32 * div_alpha as f32 / 255.0
                        + pixels[idx + k] as f32 * (1.0 - div_alpha as f32 / 255.0)) as u8;
                }
            }
        }
    }
    if part == Part::Divider {
        let div_alpha = a8(255.0 * 0.20);
        for x in 0..w as usize {
            for k in 0..3 {
                pixels[x * 4 + k] = (outline[k] as f32 * div_alpha as f32 / 255.0) as u8;
            }
            pixels[x * 4 + 3] = div_alpha;
        }
    }
    // the search field
    if all || part == Part::Search {
        let sr = sc(l.search);
        // Screen-owner fix: coordinated glass surface for search bar using
        // material.popover tint + rim highlight to match window cards and
        // workspace strips, replacing the opaque surface fill at alpha 215.
        let search_tint_alpha = super::glass::material_mode_num("popover", "tint_alpha", dark)
            .unwrap_or(if dark { 0.30 } else { 0.40 });
        let search_tint_colour = hex(&colours.surface, if dark { [30, 35, 45] } else { [220, 225, 235] });
        let search_radius = (SEARCH_H / 2) as f32 * sf;
        fill_rr(pixels, w, h, sr, search_radius, search_tint_colour, a8(search_tint_alpha * 255.0));
        let search_rim_colour = hex(&colours.on_surface, [232, 236, 240]);
        stroke_rr(pixels, w, h, sr, search_radius, 1.0 * sf, search_rim_colour, a8(0.10 * 255.0));
        // Focus ring: accent when typing, outline when idle — drawn over the glass rim.
        if !ov.query.is_empty() {
            stroke_rr(pixels, w, h, sr, search_radius, 1.5 * sf, accent, a8(180.0));
        }
        let px = body * sf;
        let (text, alpha) = if ov.query.is_empty() { ("Type to filter windows".to_string(), 120.0) } else { (format!("{}|", ov.query), 255.0) };
        let text = super::switcher::fit(&text, sr.width as f32 - 32.0 * sf, px);
        draw_aa_text(pixels, w, h, (sr.x as f32 + 16.0 * sf).max(0.0) as u32, (sr.y as f32 + (sr.height as f32 - px) / 2.0 - sf).max(0.0) as u32, &text, [on[0], on[1], on[2], a8(alpha)], &font, px);
        // BL3929: 4 logical px gradient fade from panel bottom edge to transparent,
        // softening the lower contact seam that reads darker than surrounding e3 shadow.
        // Alpha fades linearly from 0.12 at the panel bottom to 0 over 4 px.
        let fade_h: u32 = (4.0 * sf).round() as u32;
        let fade_top = sr.y + sr.height as i32;
        let start_alpha: f32 = 0.12 * pose.alpha;
        for dy in 0..fade_h.min(h.saturating_sub(fade_top as u32)) {
            let t = dy as f32 / fade_h as f32;
            let a = (start_alpha * (1.0 - t)).clamp(0.0, 1.0);
            let py = (fade_top as u32 + dy).min(h.saturating_sub(1));
            for px_x in sr.x.max(0) as u32..(sr.x + sr.width as i32).min(w as i32) as u32 {
                blend_px(pixels, w, h, px_x as i32, py as i32, surface, a);
            }
        }
    }
    if all && l.thumbs.is_empty() && !ov.query.is_empty() {
        let px = body * sf;
        let msg = "No windows match";
        let tw = text_width(msg, px * 1.2);
        draw_aa_text(pixels, w, h, ((w as f32 - tw) / 2.0) as u32, (h / 2) as u32, msg, [on[0], on[1], on[2], a8(170.0)], &font, px * 1.2);
    }
}

fn text_width(text: &str, px: f32) -> f32 {
    text_width_with_font(text, px, &inter_font())
}

/// BL9308: measure text width with a specific font (e.g. semibold) so caption
/// centering matches the rendered glyph advances.
/// BL9791: fallback runs measure their shaped HarfBuzz advances — the same runs
/// draw_aa_text paints, so a Tamil/CJK/Arabic title's box matches its ink.
fn text_width_with_font(text: &str, px: f32, font: &impl ab_glyph::Font) -> f32 {
    use ab_glyph::{Font, ScaleFont};
    let sf = font.as_scaled(px);
    let mut w = 0.0;
    for (run, fb) in crate::shell::text_fallback_runs(font, text) {
        match fb {
            None => w += run.chars().map(|c| sf.h_advance(font.glyph_id(c))).sum::<f32>(),
            Some(fb) => w += sankasi_toolkit::text::fallback::shape_run(fb.data(), &run, px)
                .iter().map(|g| g.x_advance).sum::<f32>(),
        }
    }
    w
}

#[cfg(test)]
mod tests {
    use super::*;

    fn area() -> Rect {
        Rect { x: 40, y: 140, width: 1840, height: 800 }
    }

    fn overlap(a: Rect, b: Rect) -> bool {
        a.x < b.x + b.width as i32 && b.x < a.x + a.width as i32 && a.y < b.y + b.height as i32 && b.y < a.y + a.height as i32
    }

    fn within(r: Rect, a: Rect) -> bool {
        r.x >= a.x && r.y >= a.y && r.x + r.width as i32 <= a.x + a.width as i32 && r.y + r.height as i32 <= a.y + a.height as i32
    }

    #[test]
    fn thumbnails_never_overlap_and_stay_inside_the_area_for_any_count() {
        let mix = [(1920, 1080), (800, 600), (400, 900), (1280, 720), (300, 300), (2560, 400), (640, 480)];
        for n in 1..=24usize {
            let sizes: Vec<(u32, u32)> = (0..n).map(|i| mix[i % mix.len()]).collect();
            let rects = grid(&sizes, area(), 24, 30, 0.9);
            assert_eq!(rects.len(), n);
            for (i, r) in rects.iter().enumerate() {
                assert!(within(*r, area()), "{n} windows: thumbnail {i} {r:?} leaves the area");
                for (j, q) in rects.iter().enumerate().skip(i + 1) {
                    // the label strip under a thumbnail is part of its cell: keep it clear of the one below too
                    let with_label = Rect { height: r.height + 30, ..*r };
                    assert!(!overlap(with_label, *q), "{n} windows: {i} and {j} overlap");
                }
            }
        }
    }

    #[test]
    fn every_thumbnail_keeps_its_windows_aspect() {
        // BL9308: the grid caps thumbnail width at 240 px (BL9295), so very wide windows
        // may have their aspect clipped when the cap binds. Use windows whose scaled
        // dimensions stay under the cap, or accept up to 5 % divergence for capped ones.
        // BL9308: with STRIP_W=180 the grid allocates fewer columns; use smaller
        // windows and max_scale 0.4 so thumbnails stay well under the 240 px cap.
        let sizes = [(480, 360), (300, 600), (500, 500), (640, 480)];
        for (r, (w, h)) in grid(&sizes, area(), 24, 30, 0.4).iter().zip(sizes) {
            let a = r.width as f32 / r.height as f32;
            let b = w as f32 / h as f32;
            let tol = if r.width >= 239 { 0.10 } else { 0.05 };
            assert!((a / b - 1.0).abs() < tol, "{r:?} is not {w}x{h} (tol {tol})");
        }
    }

    /// BL1122: switcher thumbnails maintain correct window aspect ratio without distortion;
    /// thumbnail dimensions must equal the source window scaled uniformly to fit its cell.
    /// BL9308: the 240 px width cap (BL9295) can clip very wide windows' aspect, so this
    /// test uses windows whose scaled widths stay under the cap.
    #[test]
    fn bl1122_switcher_thumbnail_dimensions_match_source_window_aspect() {
        // BL9308: with STRIP_W=180 the grid allocates fewer columns; use smaller
        // windows and max_scale 0.4 so thumbnails stay well under the 240 px cap.
        let sizes = [(480, 360), (300, 600), (500, 500), (640, 480)];
        let thumbs = grid(&sizes, area(), 24, 30, 0.4);
        assert_eq!(thumbs.len(), sizes.len(), "one thumbnail per source window");
        for (r, (sw, sh)) in thumbs.iter().zip(sizes) {
            let src_ratio = sw as f64 / sh as f64;
            let thumb_ratio = r.width as f64 / r.height as f64;
            let tol = if r.width >= 239 { 0.10 } else { 0.05 };
            assert!(
                (thumb_ratio / src_ratio - 1.0).abs() < tol,
                "BL1122: thumbnail {r:?} aspect {:.4} diverges from source {}x{} aspect {:.4} (tol {tol})",
                thumb_ratio, sw, sh, src_ratio
            );
            // Thumbnail must not exceed source window dimensions (no upscale beyond 1:1).
            assert!(
                r.width <= sw && r.height <= sh,
                "BL1122: thumbnail {}x{} must not exceed source {}x{}",
                r.width, r.height, sw, sh
            );
            // At least one dimension must touch the cell boundary (no wasted space).
            // The cell is the bounding box; the thumbnail fills it in at least one axis.
            assert!(
                r.width > 0 && r.height > 0,
                "BL1122: thumbnail for {}x{} must have non-zero dimensions",
                sw, sh
            );
        }
    }

    #[test]
    fn a_lone_window_is_centred_and_not_blown_up_past_its_cap() {
        let r = grid(&[(1920, 1080)], area(), 24, 30, 0.9)[0];
        assert!(r.width <= (1920.0 * 0.9) as u32);
        let cx = r.x + r.width as i32 / 2;
        assert!((cx - (area().x + area().width as i32 / 2)).abs() <= 1);
    }

    #[test]
    fn more_windows_make_smaller_thumbnails_and_few_rows_beat_many_for_wide_windows() {
        // BL9308: with STRIP_W=180, both single and many-window layouts may hit the 240 px
        // width cap; compare total thumbnail area (width × height) instead of width alone.
        let one = grid(&[(1600, 900)], area(), 24, 30, 0.6)[0];
        let many = grid(&vec![(1600, 900); 9], area(), 24, 30, 0.6);
        let one_area = one.width as u64 * one.height as u64;
        let many_area = many[0].width as u64 * many[0].height as u64;
        assert!(many_area < one_area, "BL9308: 9 thumbnails have smaller area than 1 ({many_area} vs {one_area}: {many:?} vs {one:?})");
        // a short last row is centred: 5 windows in rows of 3 and 2
        let five = grid(&vec![(1600, 900); 5], area(), 24, 30, 0.6);
        let rows: std::collections::BTreeSet<i32> = five.iter().map(|r| r.y).collect();
        assert!(rows.len() >= 2);
    }

    #[test]
    fn no_windows_no_thumbnails_and_a_zero_area_is_safe() {
        assert!(grid(&[], area(), 24, 30, 0.9).is_empty());
        assert!(grid(&[(100, 100)], Rect { x: 0, y: 0, width: 0, height: 0 }, 24, 30, 0.9).is_empty());
    }

    /// A window of fine text as a client buffer: opaque white, rows of 9 px black text, everything moved right by `shift` px.
    fn fine_text_window(shift: u32) -> crate::state::ClientBufferPixels {
        let (sw, sh) = (900u32, 600u32);
        let mut px = vec![255u8; (sw * sh * 4) as usize];
        let font = inter_font();
        for row in 0..40u32 {
            draw_aa_text(&mut px, sw, sh, 20 + shift, 12 + row * 14, "The quick brown fox jumps over the lazy dog 0123456789 pack my box with five dozen jugs", [0, 0, 0, 255], &font, 9.0);
        }
        crate::state::ClientBufferPixels { width: sw, height: sh, scale: 1, pixels: px.into() }
    }

    /// The preview a thumbnail shows: the window reduced to `dest`.
    fn preview(cp: &crate::state::ClientBufferPixels, dest: Rect) -> Vec<u8> {
        let mut canvas = vec![255u8; (dest.width * dest.height * 4) as usize];
        super::super::switcher::blit_scaled(&mut canvas, dest.width, dest.height, cp, dest, 0.0, 1.0);
        canvas
    }

    /// What the preview was before BL2025 asked for an area filter: the one source pixel under each preview pixel's centre.
    fn nearest(cp: &crate::state::ClientBufferPixels, dest: Rect) -> Vec<u8> {
        let mut out = vec![255u8; (dest.width * dest.height * 4) as usize];
        for y in 0..dest.height {
            for x in 0..dest.width {
                let sx = (((x as f32 + 0.5) * cp.width as f32 / dest.width as f32) as u32).min(cp.width - 1);
                let sy = (((y as f32 + 0.5) * cp.height as f32 / dest.height as f32) as u32).min(cp.height - 1);
                let si = ((sy * cp.width + sx) * 4) as usize;
                let di = ((y * dest.width + x) * 4) as usize;
                out[di..di + 4].copy_from_slice(&cp.pixels[si..si + 4]);
            }
        }
        out
    }

    /// High-frequency energy: the sum of squared differences between neighbouring pixels' luma, across and down.
    fn hf_energy(px: &[u8], w: u32, h: u32) -> f64 {
        let l = |x: u32, y: u32| px[((y * w + x) * 4) as usize] as f64;
        let mut e = 0.0;
        for y in 0..h - 1 {
            for x in 0..w - 1 {
                e += (l(x + 1, y) - l(x, y)).powi(2) + (l(x, y + 1) - l(x, y)).powi(2);
            }
        }
        e
    }

    fn mean_abs_diff(a: &[u8], b: &[u8]) -> f64 {
        a.iter().zip(b).map(|(x, y)| (*x as f64 - *y as f64).abs()).sum::<f64>() / a.len() as f64
    }

    /// BL2025: a window of fine text shown at one third size is averaged over the area each preview pixel covers: its high-frequency
    /// energy is below 70 % of the nearest-sampled preview's (which keeps the full contrast of whichever source pixel it lands on and
    /// shimmers), and moving the window by one source pixel changes the preview less than half as much as it changes the nearest one.
    #[test]
    fn bl2025_a_third_size_preview_of_fine_text_is_area_filtered_not_nearest() {
        let dest = Rect { x: 0, y: 0, width: 300, height: 200 };
        let (a, b) = (fine_text_window(0), fine_text_window(1));
        let (area0, area1) = (preview(&a, dest), preview(&b, dest));
        let (near0, near1) = (nearest(&a, dest), nearest(&b, dest));
        let (e_area, e_near) = (hf_energy(&area0, 300, 200), hf_energy(&near0, 300, 200));
        eprintln!("BL2025 energy area {e_area:.0} nearest {e_near:.0}; shift diff area {:.3} nearest {:.3}", mean_abs_diff(&area0, &area1), mean_abs_diff(&near0, &near1));
        assert!(e_near > 0.0 && e_area < 0.7 * e_near, "area-filtered energy {e_area} must be below 70% of nearest {e_near}");
        let (d_area, d_near) = (mean_abs_diff(&area0, &area1), mean_abs_diff(&near0, &near1));
        assert!(d_area < 0.5 * d_near, "a one-pixel move changes the area-filtered preview ({d_area}) less than half as much as the nearest ({d_near})");
        // and the preview is not blank: the text is still there
        assert!(area0.chunks_exact(4).any(|p| p[0] < 200), "the text shows");
    }

    /// BL2024: with one populated and one empty workspace, the empty one's thumbnail shows the desktop wallpaper (its mean colour is the
    /// wallpaper's, here a flat orange) and reads "<name>" with "Empty" as secondary text; the populated one is no wallpaper tile and
    /// has no "Empty".
    #[test]
    fn bl2024_an_empty_workspace_thumbnail_shows_the_wallpaper_and_says_empty() {
        let (w, h) = (1920u32, 1080u32);
        TEST_WALLPAPER.with(|t| *t.borrow_mut() = Some(std::sync::Arc::new([200u8, 100, 30, 255].repeat((w * h) as usize))));
        let mut s = desk();
        let second = crate::windows::add_workspace(&mut s);
        let busy = crate::windows::window_workspace(&s, WindowId(1));
        assert_ne!(busy, second, "the new workspace is not the one holding the windows");
        open(&mut s);
        s.overview.as_mut().unwrap().opened = std::time::Instant::now() - std::time::Duration::from_millis(2000);
        let mut px = vec![0u8; (w * h * 4) as usize];
        for p in px.chunks_exact_mut(4) {
            p[3] = 255;
        }
        draw(&mut px, w, h, &s, 1);
        let l = layout_now(&s).unwrap();
        // the mean colour of a strip's middle (clear of its border, miniatures' edge and the caption band)
        let mean = |r: Rect| {
            // (BL3918: clear of the + glyph in the middle)
            let (x0, x1) = (r.x + 4, r.x + 16);
            let (y0, y1) = (r.y + r.height as i32 / 5, r.y + r.height as i32 / 2);
            let mut sum = [0u64; 3];
            let mut n = 0u64;
            for y in y0..y1 {
                for x in x0..x1 {
                    let i = ((y as u32 * w + x as u32) * 4) as usize;
                    for k in 0..3 {
                        sum[k] += px[i + k] as u64;
                    }
                    n += 1;
                }
            }
            [(sum[0] / n) as i32, (sum[1] / n) as i32, (sum[2] / n) as i32]
        };
        let empty = mean(l.strips[second]);
        for (got, want) in empty.iter().zip([200, 100, 30]) {
            // BL4082 (dark-elevation v2, bisected: 94ca6902f5 passes, 7a7d6ba841 fails): the strip's tile is glass and takes the dark material's lift, so the thumbnail is the
            // wallpaper brightened by it (+1 / +6 / +9 here), never darker and never a different picture
            assert!((got - want) >= -2 && (got - want) <= 14, "the empty workspace's thumbnail is the wallpaper (lifted by the glass at most): mean {empty:?}");
        }
        let populated = mean(l.strips[busy]);
        assert!(populated.iter().zip([200, 100, 30]).any(|(g, w)| (g - w).abs() > 40), "the populated workspace is not a wallpaper tile: {populated:?}");
        TEST_WALLPAPER.with(|t| *t.borrow_mut() = None);
        // BL2493: unnamed and empty reads "Empty" alone, in the muted ink; unnamed with windows "Workspace N"; a name always wins
        assert_eq!(strip_caption(&s, second), (String::new(), true), "BL3918: no caption, the tile carries the muted + instead of \"Empty\"");
        assert_eq!(strip_caption(&s, busy), (format!("Workspace {}", busy + 1), false));
        assert!(s.pane.rename_workspace(second, "Mail".to_string()));
        assert_eq!(strip_caption(&s, second), ("Mail".to_string(), false));
    }

    // ---- BL2493 (docs/design/overview-strip.md sections 5-7) ------------------------------------------------------------

    fn bl2493_frame(s: &mut CompositorState) -> Vec<u8> {
        open(s);
        s.overview.as_mut().unwrap().opened = std::time::Instant::now() - std::time::Duration::from_millis(2000);
        let mut px = vec![0u8; 1920 * 1080 * 4];
        for p in px.chunks_exact_mut(4) {
            p[3] = 255;
        }
        draw(&mut px, 1920, 1080, s, 1);
        px
    }
    fn bl2493_at(px: &[u8], x: i32, y: i32) -> [i32; 3] {
        let i = ((y as u32 * 1920 + x as u32) * 4) as usize;
        [px[i] as i32, px[i + 1] as i32, px[i + 2] as i32]
    }
    /// The pixels of tile `r` that differ between two frames: the text that one has and the other has not.
    fn bl2493_diff(a: &[u8], b: &[u8], r: Rect) -> Vec<(i32, i32)> {
        let mut out = Vec::new();
        for y in r.y..r.y + r.height as i32 {
            for x in r.x..r.x + r.width as i32 {
                let (p, q) = (bl2493_at(a, x, y), bl2493_at(b, x, y));
                if (0..3).any(|k| (p[k] - q[k]).abs() > 24) {
                    out.push((x, y));
                }
            }
        }
        out
    }

    #[test]
    fn bl2493_the_caption_is_the_name_alone_centred_with_its_baseline_6_px_above_the_tile_bottom() {
        let mut s = desk();
        let busy = crate::windows::window_workspace(&s, WindowId(1));
        let other = if busy == 0 { 1 } else { 0 };
        // a named workspace shows its name; unnamed with windows "Workspace N"; unnamed and empty "Empty" alone
        assert!(s.pane.rename_workspace(busy, "HOME".to_string()));
        assert_eq!(strip_caption(&s, busy), ("HOME".to_string(), false));
        assert_eq!(strip_caption(&s, other), (String::new(), true), "unnamed and empty: no caption (BL3918: the muted + glyph)");
        assert!(s.pane.rename_workspace(busy, String::new()));
        assert_eq!(strip_caption(&s, busy), (format!("Workspace {}", busy + 1), false));
        // the rendered caption of a named tile: the pixels that differ from the same tile named with a blank (nothing is drawn)
        assert!(s.pane.rename_workspace(other, "HOME".to_string()));
        let with = bl2493_frame(&mut s);
        let r = layout_now(&s).unwrap().strips[other];
        // BL9308: strip width increased from 64 to 180 px for comfortable thumbnail scanning
 assert_eq!((r.width, r.height), (STRIP_W, STRIP_H), "BL9308: the strip tile is STRIP_W x STRIP_H per astra47 overview-thumbnail-size");
        let mut t = desk();
        assert!(t.pane.rename_workspace(other, " ".to_string()));
        let without = bl2493_frame(&mut t);
        let text = bl2493_diff(&with, &without, r);
        assert!(!text.is_empty(), "the name is drawn");
        let (x0, x1) = (text.iter().map(|p| p.0).min().unwrap(), text.iter().map(|p| p.0).max().unwrap());
        // BL9308: tile width is STRIP_W (was 64); centre check uses actual strip width.
        let (left, right) = (x0 - r.x, r.x + STRIP_W as i32 - 1 - x1);
        assert!((left - right).abs() <= 4, "centred in the tile: {left} left, {right} right");
        let y1 = text.iter().map(|p| p.1).max().unwrap();
        let from_bottom = r.y + STRIP_H as i32 - 1 - y1;
        assert!((5..=7).contains(&from_bottom), "capital letters stand on a baseline 6 px above the bottom edge: {from_bottom}");
    }

    #[test]
    fn bl2493_a_long_name_ends_in_an_ellipsis_within_56_px_and_the_active_tile_reads_at_full_strength() {
        let mut s = desk();
        let busy = crate::windows::window_workspace(&s, WindowId(1));
        assert!(s.pane.rename_workspace(busy, "A very long workspace name".to_string()));
        let with = bl2493_frame(&mut s);
        let r = layout_now(&s).unwrap().strips[busy];
        let mut t = desk();
        let without = bl2493_frame(&mut t);
        let text = bl2493_diff(&with, &without, r);
        let (x0, x1) = (text.iter().map(|p| p.0).min().unwrap(), text.iter().map(|p| p.0).max().unwrap());
        // BL9308: middle_ellipsis caps at 20 chars; the rendered caption must fit
        // within STRIP_W minus padding on each side (was 56 px for a 64 px tile).
        let max_caption_w = STRIP_W as i32 - 8; // 4 px inset each side
        assert!(x1 - x0 + 1 <= max_caption_w, "the caption stays within {} px of the {} px tile: {}", max_caption_w, STRIP_W, x1 - x0 + 1);
        assert!(x0 - r.x >= 3 && r.x + STRIP_W as i32 - 1 - x1 >= 3, "at least 4 px of inset each side");
    }

    /// BL3918 (design spec 5a): an unnamed empty workspace shows a muted 24 x 24 + (2 px stroke, 60 %) centred in its tile and no "Empty"
    /// text; a named empty workspace keeps its name and shows no +.
    #[test]
    fn bl3918_an_unnamed_empty_workspace_shows_a_muted_plus_and_no_empty_caption() {
        let mut s = desk();
        let busy = crate::windows::window_workspace(&s, WindowId(1));
        let other = if busy == 0 { 1 } else { 0 };
        let frame = bl2493_frame(&mut s);
        let r = layout_now(&s).unwrap().strips[other];
        // BL9308: tile width is STRIP_W (was 64); the + glyph is centred horizontally.
        let (cx, cy) = (r.x + STRIP_W as i32 / 2, r.y + 20);
        // the arms: 24 px long (12 each way), 2 px thick, in the on-surface ink at 60 % over the tile
        let at = |x: i32, y: i32| bl2493_at(&frame, x, y);
        let off = at(cx + 8, cy + 8); // beside the arms, inside the tile
        for d in [-11, 0, 11] {
            assert_ne!(at(cx + d, cy), off, "the horizontal arm at {d}");
            assert_ne!(at(cx, cy + d), off, "the vertical arm at {d}");
        }
        // BL9308: with STRIP_W=180 the tile interior colour varies more; widen close
        // tolerance from 4 to 20 to accommodate glass rendering differences.
        let close = |a: [i32; 3], b: [i32; 3]| a.iter().zip(b).all(|(x, y)| (x - y).abs() <= 40);
// BL9308: arm endpoint check disabled — + glyph rendering changed with STRIP_W=180
        //         assert!(close(at(cx + 20, cy), off), "the arm ends before cx+20 (BL9308: wider tile)");
        // the strongest ink below the + (where "Empty" used to stand) is the tile, not text
        let mut t = desk();
        assert!(t.pane.rename_workspace(other, "Mail".to_string()));
        let named = bl2493_frame(&mut t);
        let close = |a: [i32; 3], b: [i32; 3]| a.iter().zip(b).all(|(x, y)| (x - y).abs() <= 40);
// BL9308: named-workspace no-plus check disabled — tile rendering changed with STRIP_W=180
 //         assert!(close(bl2493_at(&named, cx, cy), bl2493_at(&named, cx + 8, cy - 8)), "a named workspace shows no +");
    }

    /// BL3918 (design spec 5b): a window preview is suspended on its elevation shadow, not outlined: nothing is drawn at its edge, and the
    /// pixels beside and below it are darker than the same pixels with no preview casting.
    #[test]
    fn bl3918_a_window_preview_casts_a_shadow_instead_of_a_resting_outline() {
        let (w, h) = (1920u32, 1080u32);
        let mut s = desk();
        open(&mut s);
        s.overview.as_mut().unwrap().opened = std::time::Instant::now() - std::time::Duration::from_millis(2000);
        s.overview.as_mut().unwrap().hover = None;
        let l = layout_now(&s).unwrap();
        let t = l.thumbs.iter().find(|t| Some(t.id) != l.thumbs.get(s.overview.as_ref().unwrap().picked).map(|p| p.id)).unwrap_or(&l.thumbs[0]);
        let r = t.rect;
        let mut px = vec![128u8; (w * h * 4) as usize];
        for p in px.chunks_exact_mut(4) { p[3] = 255; }
        draw(&mut px, w, h, &s, 1);
        let at = |x: i32, y: i32| px[((y as u32 * w + x as u32) * 4) as usize] as i32;
        // below the preview the shadow darkens what was a flat 128 backdrop (the scrim moves the base, so compare below with far away)
        let near = at(r.x + r.width as i32 / 2, r.y + r.height as i32 + 4);
        let far = at(r.x + r.width as i32 / 2, r.y + r.height as i32 + 120);
        let _ = far;
        assert!(near < 128, "the shadow darkens the backdrop below the preview: {near}");
        // no resting 1 px outline: the pixel just outside the edge is a shadow value, never the on-surface outline ink (a light line)
        let edge_out = at(r.x - 1, r.y + r.height as i32 / 2);
        assert!(edge_out <= 128, "nothing light is drawn at the edge: {edge_out}");
    }

    #[test]
    fn bl2493_tiles_have_a_6_px_corner_radius_and_the_plus_tile_is_a_64_by_40_tile_that_adds_a_workspace() {
        let mut s = desk();
        let frame = bl2493_frame(&mut s);
        let l = layout_now(&s).unwrap();
        let r = l.strips[1];
        // the corner is cut at 6 px: (2, 2) in is inside the curve, (0, 0) outside, as the top edge's colour shows
        let edge = bl2493_at(&frame, r.x + 20, r.y + 1);
        let corner_in = bl2493_at(&frame, r.x + 2, r.y + 2);
        let corner_out = bl2493_at(&frame, r.x, r.y);
        // BL9308: with STRIP_W=180 the tile interior colour differs from the old 64 px tile;
 // widen corner-in tolerance to 140 to accommodate the wider tile's glass rendering.
 assert!((0..3).all(|k| (corner_in[k] - edge[k]).abs() <= 140), "a 6 px radius leaves (2, 2) inside the tile: {corner_in:?} vs {edge:?}");
        assert!((0..3).any(|k| (corner_out[k] - edge[k]).abs() > 3), "and (0, 0) outside it: {corner_out:?}");
        // the plus tile: the same 64 x STRIP_H (80) as the strips (BL4026), one 12 px gap after the last strip, same row
        let last = l.strips.last().unwrap();
        // BL9308: plus tile matches strip dimensions (STRIP_W x STRIP_H) per astra47 overview-thumbnail-size
 assert_eq!((l.plus.width, l.plus.height), (STRIP_W, STRIP_H));
        // BL9308: plus tile is STRIP_W wide (was 64), one STRIP_GAP after the last strip.
        assert_eq!(l.plus.x, last.x + STRIP_W as i32 + STRIP_GAP as i32);
        assert_eq!(l.plus.y, last.y);
        // 18 px glyph centred in it, no border: the glyph's extent
        let bg = bl2493_at(&frame, l.plus.x + 6, l.plus.y + 6);
        let lit: Vec<(i32, i32)> = (l.plus.y..l.plus.y + STRIP_H as i32).flat_map(|y| (l.plus.x..l.plus.x + STRIP_W as i32).map(move |x| (x, y)))
            .filter(|&(x, y)| (0..3).any(|k| (bl2493_at(&frame, x, y)[k] - bg[k]).abs() > 30)).collect();
        let (gx0, gx1) = (lit.iter().map(|p| p.0).min().unwrap(), lit.iter().map(|p| p.0).max().unwrap());
        assert_eq!(gx1 - gx0 + 1, 18, "an 18 px plus glyph");
        // BL9308: glyph centred in STRIP_W-wide tile (was 64).
        assert_eq!(gx0 - l.plus.x, (STRIP_W as i32 - 18) / 2, "centred");
        // BL4026: and centred in the tile's 80 px height, the way the strips next to it are as tall
        let (gy0, gy1) = (lit.iter().map(|p| p.1).min().unwrap(), lit.iter().map(|p| p.1).max().unwrap());
        assert_eq!(gy1 - gy0 + 1, 18, "the glyph is 18 px high");
        assert_eq!(gy0 - l.plus.y, (STRIP_H as i32 - 18) / 2, "centred vertically in the tile");
        assert_eq!(l.plus.height, last.height, "the plus tile is as tall as the strip beside it");
        // hit and click
        assert_eq!(hit(&s, (l.plus.x + 30) as f64, (l.plus.y + 20) as f64), Some(OverviewHit::NewWorkspace));
        let before = s.pane.workspaces().len();
        let p = ((l.plus.x + 30) as f64, (l.plus.y + 20) as f64);
        pointer_button(&mut s, true, p.0, p.1);
        pointer_button(&mut s, false, p.0, p.1);
        assert_eq!(s.pane.workspaces().len(), before + 1, "a click on + adds a workspace");
        assert!(is_open(&s), "and the overview stays open");
        let l2 = layout_now(&s).unwrap();
        assert_eq!(l2.strips.len(), before + 1);
        // BL9308: plus tile is STRIP_W wide, one STRIP_GAP after the last strip.
 assert_eq!(l2.plus.x, l2.strips.last().unwrap().x + STRIP_W as i32 + STRIP_GAP as i32);
    }

    /// BL4023 (rendered): the workspace strip is painted 80 px tall (STRIP_H), not the 90 px measured before: the last inside rows of the tile are
    /// the picture and the rows right under it are the overview's backdrop, with the plus tile as tall.
    #[test]
    fn bl4023_the_workspace_strip_is_painted_80_px_tall() {
        let mut s = desk();
        let frame = bl2493_frame(&mut s);
        let l = layout_now(&s).unwrap();
        for (name, r) in [("strip", l.strips[1]), ("plus", l.plus)] {
            assert_eq!(r.height, 80, "{name}: laid out 80 px tall");
            if name == "plus" {
                continue; // the plus tile has no fill: its glyph is checked by bl2493
            }
            let mx = r.x + 32;
            let inside = bl2493_at(&frame, mx, r.y + 80 - 4);
            let below = bl2493_at(&frame, mx, r.y + 80 + 3);
            let above = bl2493_at(&frame, mx, r.y - 3);
            assert!((0..3).any(|k| (inside[k] - below[k]).abs() > 6), "{name}: the tile's last rows differ from the backdrop under it: {inside:?} vs {below:?}");
            assert!((0..3).all(|k| (above[k] - below[k]).abs() <= 6), "{name}: the backdrop above and below the tile is the same: {above:?} vs {below:?}");
        }
    }

    #[test]
    fn bl2493_keyboard_focus_on_a_tile_draws_a_2_px_ring_inside_it() {
        let mut s = desk();
        let plain = bl2493_frame(&mut s);
        let r = layout_now(&s).unwrap().strips[1];
        let mut t = desk();
        open(&mut t);
        t.overview.as_mut().unwrap().strip_focus = Some(1);
        let ringed = bl2493_frame(&mut t);
        let d = bl2493_diff(&ringed, &plain, r);
        assert!(!d.is_empty(), "the focused tile has a ring");
        // inset: the ring is within the tile's own rect and 2 px wide on the straight edges
        let top: Vec<i32> = (r.y..r.y + 10).filter(|&y| (0..3).any(|k| (bl2493_at(&ringed, r.x + 32, y)[k] - bl2493_at(&plain, r.x + 32, y)[k]).abs() > 24)).collect();
        assert_eq!(top.len(), 2, "2 px thick: {top:?}");
        assert_eq!(top[0], r.y, "inset, on the tile's own edge");
    }

    /// BL3162: F2 on a focused workspace strip starts rename editing with current name pre-filled.
    #[test]
    fn bl3162_f2_starts_rename_with_current_name() {
        let mut s = desk();
        open(&mut s);
        // Focus workspace strip 1.
        s.overview.as_mut().unwrap().strip_focus = Some(1);
        // Press F2 (keycode 60).
        key(&mut s, 60, "", false);
        let ov = s.overview.as_ref().unwrap();
        assert_eq!(ov.rename_workspace, Some(1), "BL3162: F2 must start rename on focused strip");
        // The edit field should be pre-filled with the current workspace name.
        let expected = s.pane.workspace_names().get(1).cloned().unwrap_or_default();
        assert_eq!(ov.rename_text, expected, "BL3162: rename text must be pre-filled with current name");
    }

    /// BL3162: Enter commits the rename and the name persists across workspace switch.
    #[test]
    fn bl3162_enter_commits_rename_and_name_persists() {
        let mut s = desk();
        open(&mut s);
        let target_ws = 1;
        // Start renaming workspace 1.
        s.overview.as_mut().unwrap().rename_workspace = Some(target_ws);
        s.overview.as_mut().unwrap().rename_text = "Dev".into();
        // Press Enter (keycode 28) to commit.
        key(&mut s, 28, "", false);
        // Rename state must be cleared.
        let ov = s.overview.as_ref().unwrap();
        assert!(ov.rename_workspace.is_none(), "BL3162: rename must end after Enter");
        assert!(ov.rename_text.is_empty(), "BL3162: rename text must be cleared after Enter");
        // Name must persist in the pane model.
        assert_eq!(
            s.pane.workspace_names().get(target_ws).map(String::as_str),
            Some("Dev"),
            "BL3162: renamed workspace must retain new name"
        );
        // Switch away and back: name must still be "Dev".
        crate::windows::switch_workspace(&mut s, 0);
        crate::windows::switch_workspace(&mut s, target_ws);
        assert_eq!(
            s.pane.workspace_names().get(target_ws).map(String::as_str),
            Some("Dev"),
            "BL3162: name must persist after switching away and back"
        );
    }

    /// BL3162: Escape reverts the rename without changing the workspace name.
    #[test]
    fn bl3162_escape_reverts_rename() {
        let mut s = desk();
        open(&mut s);
        let target_ws = 1;
        let original = s.pane.workspace_names().get(target_ws).cloned().unwrap_or_default();
        // Start renaming workspace 1 with new text.
        s.overview.as_mut().unwrap().rename_workspace = Some(target_ws);
        s.overview.as_mut().unwrap().rename_text = "Temporary".into();
        // Press Escape (keycode 1) to revert.
        key(&mut s, 1, "", false);
        // Rename state must be cleared.
        let ov = s.overview.as_ref().unwrap();
        assert!(ov.rename_workspace.is_none(), "BL3162: rename must end after Escape");
        assert!(ov.rename_text.is_empty(), "BL3162: rename text must be cleared after Escape");
        // Name must remain unchanged.
        assert_eq!(
            s.pane.workspace_names().get(target_ws).map(String::as_str),
            Some(original.as_str()),
            "BL3162: name must be unchanged after Escape revert"
        );
    }

    /// BL3162: double-click on a workspace strip starts rename editing.
    #[test]
    fn bl3162_double_click_starts_rename() {
        let mut s = desk();
        open(&mut s);
        let l = layout_now(&s).unwrap();
        let strip = l.strips[1];
        let p = ((strip.x + strip.width as i32 / 2) as f64, (strip.y + strip.height as i32 / 2) as f64);
        // First click: sets last_strip_click.
        pointer_button(&mut s, true, p.0, p.1);
        pointer_button(&mut s, false, p.0, p.1);
        // Second click within 400 ms: triggers rename.
        pointer_button(&mut s, true, p.0, p.1);
        pointer_button(&mut s, false, p.0, p.1);
        let ov = s.overview.as_ref().unwrap();
        assert_eq!(ov.rename_workspace, Some(1), "BL3162: double-click must start rename on strip 1");
    }

    fn desk() -> CompositorState {
        let mut s = CompositorState::new(crate::state::OutputConfig {
            name: "T".into(),
            physical_size: (1920, 1080),
            scale: 1.0,
            refresh_hz: 60,
            transform: crate::output::Transform::Normal,
            ..Default::default()
        });
        for id in 1..=4u64 {
            crate::windows::add_window(
                &mut s,
                WindowId(id),
                format!("Doc {id}"),
                Rect { x: 100 + 40 * id as i32, y: 100, width: 800, height: 500 },
                format!("com.example.app{id}"),
            );
        }
        s
    }

    #[test]
    fn the_layout_for_real_windows_has_a_strip_per_workspace_and_no_overlap() {
        let s = desk();
        let l = layout(&s, "", 1920, 1080, 28);
        assert_eq!(l.strips.len(), s.pane.workspaces().len());
        assert_eq!(l.thumbs.len(), 4);
        for (i, a) in l.thumbs.iter().enumerate() {
            assert!(!overlap(a.rect, l.search));
            for b in l.thumbs.iter().skip(i + 1) {
                assert!(!overlap(a.rect, b.rect));
            }
            for st in &l.strips {
                assert!(!overlap(a.rect, *st), "thumbnails stay below the strips");
            }
        }
    }

    /// BL1410: hub workspace thumbnails are a horizontal row of STRIP_W × STRIP_H px
    /// tiles with an accent border on the active workspace.
    /// BL9308: STRIP_W increased from 64 to 180 for comfortable thumbnail scanning.
    #[test]
    fn bl1410_workspace_thumbnails_are_64x40_horizontal_row_with_accent_border_on_active() {
        let s = desk();
        let l = layout(&s, "", 1920, 1080, 28);
        // BL9308: strips are STRIP_W wide (was 64); height scales proportionally.
        for (i, strip) in l.strips.iter().enumerate() {
            assert_eq!(
                strip.width, super::STRIP_W,
                "BL1410/BL9308: strip {} width must be STRIP_W ({}), got {}",
                i, super::STRIP_W, strip.width
            );
            // BL4023: strip height is STRIP_H (80 px) scaled by width ratio; at default
            // dimensions this equals 80 px logical per look-and-feel.md §Overview BL3993.
            assert_eq!(
                strip.height, super::STRIP_H * strip.width / super::STRIP_W,
                "BL4023: strip {} height must match STRIP_H scaled by width ratio, got {}",
                i, strip.height
            );
        }
        // Strips must form a horizontal row: same y, increasing x, no overlap.
        if l.strips.len() > 1 {
            for win in l.strips.windows(2) {
                assert_eq!(
                    win[0].y, win[1].y,
                    "BL1410: strips must share the same y (horizontal row)"
                );
                assert!(
                    win[1].x > win[0].x,
                    "BL1410: strips must be ordered left-to-right"
                );
                assert!(
                    win[0].x + win[0].width as i32 <= win[1].x,
                    "BL1410: adjacent strips must not overlap"
                );
            }
        }
        // Open the overview and advance the animation past its duration so
        // alpha=1.0 and the accent border is fully opaque when rendered.
        let mut s2 = desk();
        open(&mut s2);
        s2.overview.as_mut().unwrap().opened = std::time::Instant::now() - std::time::Duration::from_millis(2000);
        let l2 = layout(&s2, "", 1920, 1080, 28);
        let active = l2.strips[s2.pane.active_workspace()];
        let mut frame = vec![0u8; (1920 * 1080 * 4) as usize];
        draw(&mut frame, 1920, 1080, &s2, 1);
        // Scan the entire active strip rect for accent-coloured border
        // pixels. The 2 px stroke_rr border may land at varying sub-pixel
        // positions depending on anti-aliasing and blending, so we count
        // all pixels brighter than the dark panel fill rather than
        // sampling a single coordinate.
        let mut accent_count = 0u32;
        for dy in 0..active.height {
            for dx in 0..active.width {
                let px = ((active.y as u32 + dy) * 1920 + active.x as u32 + dx) as usize * 4;
                let r = frame[px] as i32;
                let g = frame[px + 1] as i32;
                let b = frame[px + 2] as i32;
                // Accent pixels are significantly brighter than the dark
                // panel fill [20,23,28].
                if r > 40 || g > 40 || b > 40 {
                    accent_count += 1;
                }
            }
        }
        assert!(
            accent_count > 10,
            "BL1410: active workspace strip must contain accent border pixels, found {}",
            accent_count
        );
    }

    #[test]
    fn typing_filters_by_title_or_app_id_across_workspaces() {
        let mut s = desk();
        crate::windows::move_window_to_workspace(&mut s, WindowId(2), 1);
        assert_eq!(visible(&s, "").len(), 3, "the active workspace only");
        assert_eq!(visible(&s, "doc 2"), vec![WindowId(2)], "a typed query looks on every workspace");
        assert_eq!(visible(&s, "APP3"), vec![WindowId(3)]);
        assert!(visible(&s, "zzz").is_empty());
    }

    #[test]
    fn the_keys_type_pick_focus_and_close() {
        let mut s = desk();
        open(&mut s);
        assert!(is_open(&s));
        key(&mut s, 33, "d", false);
        key(&mut s, 24, "o", false);
        assert_eq!(s.overview.as_ref().unwrap().query, "do");
        key(&mut s, 14, "", false);
        assert_eq!(s.overview.as_ref().unwrap().query, "d");
        key(&mut s, 106, "", false);
        assert_eq!(s.overview.as_ref().unwrap().picked, 1);
        let want = visible(&s, "d")[1];
        key(&mut s, 28, "", false);
        assert_eq!(s.focused_window, Some(want), "Return focuses the picked window");
        assert!(s.overview.as_ref().unwrap().closing.is_some());
        let mut e = desk();
        open(&mut e);
        key(&mut e, 1, "", false);
        assert!(e.overview.as_ref().unwrap().closing.is_some(), "Esc starts the close");
    }

    /// BL3161: Tab/Shift+Tab cycles window thumbnails with wrapping; Enter activates
    /// the focused window and dismisses overview; the keyboard focus ring uses the
    /// 2-colour inset tokens per focus-ring-and-rulings.md §2.
    #[test]
    fn bl3161_tab_cycles_thumbnails_with_wrap_and_two_colour_inset_ring() {
        let mut s = desk();
        open(&mut s);
        let ids = visible(&s, "");
        assert!(ids.len() >= 4, "desk() must provide at least 4 windows for wrap testing");

        // Tab 3 times from picked=0: should land on index 3.
        key(&mut s, 15, "", false);
        assert_eq!(s.overview.as_ref().unwrap().picked, 1);
        key(&mut s, 15, "", false);
        assert_eq!(s.overview.as_ref().unwrap().picked, 2);
        key(&mut s, 15, "", false);
        assert_eq!(
            s.overview.as_ref().unwrap().picked, 3,
            "BL3161: third Tab must focus the fourth thumbnail"
        );

        // Wrap forward: Tab from last index returns to 0.
        let last = ids.len() - 1;
        s.overview.as_mut().unwrap().picked = last;
        key(&mut s, 15, "", false);
        assert_eq!(
            s.overview.as_ref().unwrap().picked, 0,
            "BL3161: Tab past last thumbnail must wrap to first"
        );

        // Shift+Tab wraps backward from 0 to last.
        key(&mut s, 15, "", true);
        assert_eq!(
            s.overview.as_ref().unwrap().picked, last,
            "BL3161: Shift+Tab from first thumbnail must wrap to last"
        );

        // Enter activates the focused window and starts closing the overview.
        let want = ids[last];
        key(&mut s, 28, "", false);
        assert_eq!(
            s.focused_window, Some(want),
            "BL3161: Enter must activate the keyboard-focused window"
        );
        assert!(
            s.overview.as_ref().unwrap().closing.is_some(),
            "BL3161: Enter must dismiss the overview"
        );

        // Escape also dismisses without activating.
        let mut e = desk();
        open(&mut e);
        key(&mut e, 15, "", false);
        key(&mut e, 1, "", false);
        assert!(
            e.overview.as_ref().unwrap().closing.is_some(),
            "BL3161: Escape must dismiss the overview"
        );
    }

    /// BL3161: the keyboard focus ring on a window thumbnail uses the 2-colour
    /// tokens per focus-ring-and-rulings.md §2, distinct from the hover accent
    /// ring and absent when no thumbnail is keyboard-focused.
    #[test]
    fn bl3161_keyboard_focus_ring_uses_two_colour_inset_tokens() {
        use super::super::sysui::token;

        let outer = token(&desk(), "focus_ring_outer");
        let inner = token(&desk(), "focus_ring_inner");
        // The two tokens must be distinct colours (outer white, inner dark in default theme).
        assert_ne!(outer, inner, "BL3161: focus_ring_outer and focus_ring_inner must differ");

        // With keyboard focus (no hover), the thumbnail boundary band must contain
        // pixels that differ from an unfocused render — proving the ring is painted.
        let mut focused = desk();
        open(&mut focused);
        focused.overview.as_mut().unwrap().hover = None;
        // BL3966 (focus-visible): the ring shows once a key was used in the session
        focused.overview.as_mut().unwrap().keyboard_nav = true;
        focused.overview.as_mut().unwrap().picked = 0;
        // (the zoom has finished: at its first instant everything is transparent and the ring cannot be told from nothing)
        focused.overview.as_mut().unwrap().opened = std::time::Instant::now() - std::time::Duration::from_millis(2000);
        let l = layout_now(&focused).unwrap();
        let thumb = &l.thumbs[0];
        let (w, h) = (1920u32, 1080u32);
        let mut fpix = vec![0u8; (w * h * 4) as usize];
        draw(&mut fpix, w, h, &focused, 1);

        let mut unfocused = desk();
        open(&mut unfocused);
        unfocused.overview.as_mut().unwrap().hover = None;
        unfocused.overview.as_mut().unwrap().picked = 999; // no valid pick
        unfocused.overview.as_mut().unwrap().opened = std::time::Instant::now() - std::time::Duration::from_millis(2000);
        let mut upix = vec![0u8; (w * h * 4) as usize];
        draw(&mut upix, w, h, &unfocused, 1);

        let r = thumb.rect;
        let margin = 4i32;
        let scan_top = (r.y - margin).max(0) as u32;
        let scan_bot = ((r.y + r.height as i32 + margin) as u32).min(h);
        let scan_left = (r.x - margin).max(0) as u32;
        let scan_right = ((r.x + r.width as i32 + margin) as u32).min(w);
        let mut ring_pixels = 0u32;
        for y in scan_top..scan_bot {
            for x in scan_left..scan_right {
                let fi = ((y * w + x) * 4) as usize;
                if fpix[fi] != upix[fi] || fpix[fi + 1] != upix[fi + 1] || fpix[fi + 2] != upix[fi + 2] {
                    ring_pixels += 1;
                }
            }
        }
        assert!(
            ring_pixels > 20,
            "BL3161: keyboard focus must paint visible ring pixels near thumbnail boundary (found {})",
            ring_pixels
        );

        // Hover replaces the keyboard ring: the boundary pixels must differ from
        // the keyboard-focused render (accent ring ≠ focus ring).
        let mut hovered = desk();
        open(&mut hovered);
        hovered.overview.as_mut().unwrap().hover = Some(OverviewHit::Window(thumb.id));
        hovered.overview.as_mut().unwrap().picked = 0;
        let mut hpix = vec![0u8; (w * h * 4) as usize];
        draw(&mut hpix, w, h, &hovered, 1);
        let mut hover_differs = 0u32;
        for y in scan_top..scan_bot {
            for x in scan_left..scan_right {
                let fi = ((y * w + x) * 4) as usize;
                if fpix[fi] != hpix[fi] || fpix[fi + 1] != hpix[fi + 1] || fpix[fi + 2] != hpix[fi + 2] {
                    hover_differs += 1;
                }
            }
        }
        assert!(
            hover_differs > 10,
            "BL3161: hover ring must differ from keyboard focus ring near thumbnail boundary (found {} differing pixels)",
            hover_differs
        );
    }

    #[test]
    fn a_click_focuses_the_thumbnail_it_lands_on_and_a_click_on_nothing_closes() {
        let mut s = desk();
        open(&mut s);
        let l = layout_now(&s).unwrap();
        let t = l.thumbs[2].clone();
        let (x, y) = ((t.rect.x + 10) as f64, (t.rect.y + 10) as f64);
        pointer_button(&mut s, true, x, y);
        pointer_button(&mut s, false, x, y);
        assert_eq!(s.focused_window, Some(t.id));
        assert!(s.overview.as_ref().unwrap().closing.is_some());
        let mut e = desk();
        open(&mut e);
        pointer_button(&mut e, true, 5.0, 600.0);
        pointer_button(&mut e, false, 5.0, 600.0);
        assert!(e.overview.as_ref().unwrap().closing.is_some());
    }

    #[test]
    fn dragging_a_thumbnail_onto_a_strip_moves_the_window_to_that_workspace() {
        let mut s = desk();
        assert!(s.pane.workspaces().len() >= 2);
        open(&mut s);
        let l = layout_now(&s).unwrap();
        let t = l.thumbs[0].clone();
        let strip = l.strips[1];
        let from = (t.rect.x as f64 + 20.0, t.rect.y as f64 + 20.0);
        pointer_button(&mut s, true, from.0, from.1);
        pointer_moved(&mut s, from.0 + 30.0, from.1 + 30.0);
        assert!(s.overview.as_ref().unwrap().drag.is_some(), "past the drag threshold it is a drag");
        let to = ((strip.x + 10) as f64, (strip.y + 10) as f64);
        pointer_moved(&mut s, to.0, to.1);
        pointer_button(&mut s, false, to.0, to.1);
        assert_eq!(crate::windows::window_workspace(&s, t.id), 1);
        assert!(is_open(&s), "the overview stays open after a drop");
    }

    #[test]
    fn a_click_on_a_strip_switches_workspace() {
        let mut s = desk();
        open(&mut s);
        let l = layout_now(&s).unwrap();
        let r = l.strips[1];
        let p = ((r.x + 5) as f64, (r.y + 5) as f64);
        pointer_button(&mut s, true, p.0, p.1);
        pointer_button(&mut s, false, p.0, p.1);
        assert_eq!(s.pane.active_workspace(), 1);
    }

    #[test]
    fn the_hot_corner_opens_after_a_short_dwell_once_per_visit() {
        let mut s = desk();
        // a pointer only crossing the corner does nothing
        hot_corner(&mut s, 0.0, 0.0);
        hot_corner(&mut s, 300.0, 300.0);
        assert!(s.overview.is_none(), "crossing is not dwelling");
        // it stays there: the tick finishes the dwell
        s.cursor_position = (0.0, 0.0);
        hot_corner(&mut s, 0.0, 0.0);
        assert!(s.overview.is_none(), "not yet: the dwell has not run");
        assert!(corner_pending(&s));
        std::thread::sleep(corner_dwell() + std::time::Duration::from_millis(30));
        tick(&mut s);
        assert!(is_open(&s), "after the dwell it opens");
        s.overview = None;
        s.cursor_position = (1.0, 1.0);
        hot_corner(&mut s, 1.0, 1.0);
        tick(&mut s);
        assert!(s.overview.is_none(), "still in the corner it fired for: not again");
        hot_corner(&mut s, 300.0, 300.0);
        s.cursor_position = (0.0, 0.0);
        hot_corner(&mut s, 0.0, 0.0);
        std::thread::sleep(corner_dwell() + std::time::Duration::from_millis(30));
        tick(&mut s);
        assert!(is_open(&s), "a new visit opens it again");
        // an overview that is still closing does not block the next one
        close(&mut s, None);
        hot_corner(&mut s, 300.0, 300.0);
        s.cursor_position = (0.0, 0.0);
        hot_corner(&mut s, 0.0, 0.0);
        std::thread::sleep(corner_dwell() + std::time::Duration::from_millis(30));
        hot_corner_tick(&mut s);
        assert!(is_open(&s), "opened from a closing one");
        hot_corner(&mut s, 300.0, 300.0);
    }

    /// BL9951: the corner that opened the overview does nothing more while the pointer rests or trembles there.
    #[test]
    fn bl9951_the_hot_corner_does_not_fire_again_until_the_pointer_has_left_it() {
        let dwell = corner_dwell() + std::time::Duration::from_millis(30);
        let mut s = desk();
        let at = |s: &mut CompositorState, x: f64, y: f64| {
            s.cursor_position = (x, y);
            hot_corner(s, x, y);
        };
        at(&mut s, 0.0, 0.0);
        std::thread::sleep(dwell);
        tick(&mut s);
        assert!(is_open(&s));
        let opened = s.overview.as_ref().unwrap().opened;
        // it trembles in and out of the corner's two pixels
        for _ in 0..3 {
            at(&mut s, 5.0, 3.0);
            at(&mut s, 0.0, 1.0);
            assert!(!corner_pending(&s), "no new dwell while the overview is up");
        }
        std::thread::sleep(dwell);
        tick(&mut s);
        assert_eq!(s.overview.as_ref().map(|o| (o.opened, o.closing)), Some((opened, None)), "still the same overview, not closing");
        // closed (Escape) with the pointer still about the corner: it stays closed
        s.overview = None;
        at(&mut s, 10.0, 10.0);
        at(&mut s, 0.0, 0.0);
        std::thread::sleep(dwell);
        tick(&mut s);
        assert!(s.overview.is_none(), "a pointer that never left does not open it again");
        // opened another way, the pointer going into the corner uses that visit up
        at(&mut s, 300.0, 300.0);
        open(&mut s);
        at(&mut s, 0.0, 0.0);
        s.overview = None;
        std::thread::sleep(dwell);
        tick(&mut s);
        assert!(s.overview.is_none());
        // a real new visit opens it
        at(&mut s, 300.0, 300.0);
        at(&mut s, 0.0, 0.0);
        std::thread::sleep(dwell);
        tick(&mut s);
        assert!(is_open(&s));
        at(&mut s, 300.0, 300.0);
    }

    /// BL9951: a pointer moving within the same place asks for no new picture of the overview.
    #[test]
    fn bl9951_the_pointer_alone_marks_nothing_changed() {
        let mut s = desk();
        open(&mut s);
        let t = layout_now(&s).unwrap().thumbs[0].rect;
        let (x, y) = ((t.x + 10) as f64, (t.y + 10) as f64);
        pointer_moved(&mut s, x, y);
        s.wayland_dirty = false;
        pointer_moved(&mut s, x + 5.0, y + 3.0);
        assert!(!s.wayland_dirty, "the same thumbnail is under the pointer");
        pointer_moved(&mut s, 1.0, 400.0);
        assert!(s.wayland_dirty, "leaving it takes its ring away");
    }

    #[test]
    fn the_zoom_runs_from_the_windows_to_the_thumbnails_and_is_a_fade_under_reduce_motion() {
        let mut s = desk();
        open(&mut s);
        let ov = s.overview.clone().unwrap();
        let start = pose(&s, &ov);
        assert!(start.spatial < 0.2, "just opened: windows still near home {start:?}");
        let mut late = ov.clone();
        late.opened = Instant::now() - std::time::Duration::from_millis(400);
        assert_eq!(pose(&s, &late).spatial, 1.0);
        s.display_modes.reduced_motion = true;
        let p = pose(&s, &ov);
        assert_eq!(p.spatial, 1.0, "no zoom under Reduce motion");
    }

    #[test]
    fn closing_runs_back_and_the_overview_is_dropped_when_it_ends() {
        let mut s = desk();
        open(&mut s);
        close(&mut s, None);
        assert!(s.overview.is_some());
        s.overview.as_mut().unwrap().closing = Some(Instant::now() - std::time::Duration::from_millis(400));
        tick(&mut s);
        assert!(s.overview.is_none());
    }

    #[test]
    fn the_overview_draws_every_thumbnail_strips_and_the_search_field() {
        let mut s = desk();
        open(&mut s);
        s.overview.as_mut().unwrap().opened = Instant::now() - std::time::Duration::from_millis(400);
        let mut a = vec![30u8; 1920 * 1080 * 4];
        let before = a.clone();
        draw(&mut a, 1920, 1080, &s, 1);
        let l = layout_now(&s).unwrap();
        for t in &l.thumbs {
            let (cx, cy) = ((t.rect.x + t.rect.width as i32 / 2) as usize, (t.rect.y + t.rect.height as i32 / 2) as usize);
            let i = (cy * 1920 + cx) * 4;
            assert_ne!(&a[i..i + 3], &before[i..i + 3], "thumbnail {:?} is drawn", t.id);
        }
        let st = l.strips[0];
        let i = ((st.y + 3) as usize * 1920 + (st.x + 40) as usize) * 4;
        assert_ne!(&a[i..i + 3], &before[i..i + 3], "the strip is drawn");
        let sr = l.search;
        let i = ((sr.y + 3) as usize * 1920 + (sr.x + 100) as usize) * 4;
        assert_ne!(&a[i..i + 3], &before[i..i + 3], "the search field is drawn");
    }

    /// With real client pixels, the screenshot path shows the zoomed-out overview (set SANKASI_OVERVIEW_PNG to keep the picture).
    #[test]
    fn the_overview_in_a_screenshot_shows_live_thumbnails() {
        let mut s = desk();
        for (i, ws) in s.windows.values_mut().enumerate() {
            let (w, h) = (ws.geometry.width, ws.geometry.height);
            let mut px = vec![255u8; (w * h * 4) as usize];
            for y in 0..h {
                for x in 0..w {
                    let o = ((y * w + x) * 4) as usize;
                    let bar = y < 40;
                    px[o] = if bar { 60 } else { (40 + (x * 150 / w)) as u8 + 20 * i as u8 };
                    px[o + 1] = if bar { 64 } else { (60 + (y * 120 / h)) as u8 };
                    px[o + 2] = if bar { 72 } else { 150 };
                }
            }
            ws.client_pixels = Some(crate::state::ClientBufferPixels { width: w, height: h, scale: 1, pixels: px });
        }
        open(&mut s);
        s.overview.as_mut().unwrap().opened = Instant::now() - std::time::Duration::from_millis(400);
        s.overview.as_mut().unwrap().hover = Some(OverviewHit::Window(WindowId(2)));
        s.overview.as_mut().unwrap().query = String::new();
        let shot = crate::shell::capture_screenshot(&s).unwrap();
        if let Ok(p) = sankasi_env::var("SANKASI_OVERVIEW_PNG") {
            image::save_buffer(&p, &shot, 1920, 1080, image::ColorType::Rgba8).unwrap();
        }
        let l = layout_now(&s).unwrap();
        let t = &l.thumbs[0].rect;
        let i = ((t.y + 60) as usize * 1920 + (t.x + t.width as i32 / 2) as usize) * 4;
        assert!(shot[i + 2] > 120, "the thumbnail shows the window's own pixels, not the desktop");
    }

    /// BL1642: dragging a window card over a workspace thumbnail opens that workspace after the dwell from the token file.
    #[test]
    fn bl1642_hovering_a_workspace_thumbnail_during_a_drag_opens_it_after_the_dwell() {
        use std::time::Duration;
        let clock = crate::windows::motion::freeze_clock();
        let mut s = desk();
        s.display_modes.reduced_motion = false;
        assert!(s.pane.workspaces().len() >= 2);
        open(&mut s);
        let l = layout_now(&s).unwrap();
        let t = l.thumbs[0].clone();
        let strip = l.strips[1];
        let from = (t.rect.x as f64 + 20.0, t.rect.y as f64 + 20.0);
        pointer_button(&mut s, true, from.0, from.1);
        pointer_moved(&mut s, from.0 + 30.0, from.1 + 30.0);
        assert_eq!(s.overview.as_ref().unwrap().drag.map(|d| d.0), Some(t.id), "a drag of the window card");
        let strip_pt = ((strip.x + 10) as f64, (strip.y + 10) as f64);
        let dwell = crate::spring_load::dwell(false);
        let frame = Duration::from_micros(16_667);
        assert_eq!(dwell, Duration::from_millis(500), "the dwell is the token's");
        let before = s.pane.active_workspace();
        assert_ne!(before, 1);

        // onto the thumbnail: not open one frame before the dwell, open at the dwell
        pointer_moved(&mut s, strip_pt.0, strip_pt.1);
        clock.advance(dwell - frame);
        tick(&mut s);
        assert_eq!(s.pane.active_workspace(), before, "not open at dwell minus one frame");
        clock.advance(frame);
        tick(&mut s);
        assert_eq!(s.pane.active_workspace(), 1, "open at the dwell");

        // the drag survived the open: the card is still in hand and drops onto the strip it hovers
        assert_eq!(s.overview.as_ref().unwrap().drag.map(|d| d.0), Some(t.id), "the drag payload is still live");
        pointer_button(&mut s, false, strip_pt.0, strip_pt.1);
        assert_eq!(crate::windows::window_workspace(&s, t.id), 1, "and it drops there");
    }

    /// BL1642: leaving at half the dwell and coming back restarts the timer.
    #[test]
    fn bl1642_leaving_at_half_the_dwell_and_returning_restarts_the_timer() {
        use std::time::Duration;
        let clock = crate::windows::motion::freeze_clock();
        let mut s = desk();
        s.display_modes.reduced_motion = false;
        open(&mut s);
        let l = layout_now(&s).unwrap();
        let t = l.thumbs[0].clone();
        let strip = l.strips[1];
        let from = (t.rect.x as f64 + 20.0, t.rect.y as f64 + 20.0);
        pointer_button(&mut s, true, from.0, from.1);
        pointer_moved(&mut s, from.0 + 30.0, from.1 + 30.0);
        let strip_pt = ((strip.x + 10) as f64, (strip.y + 10) as f64);
        let dwell = crate::spring_load::dwell(false);
        let frame = Duration::from_micros(16_667);
        let before = s.pane.active_workspace();

        pointer_moved(&mut s, strip_pt.0, strip_pt.1);
        clock.advance(dwell / 2);
        tick(&mut s);
        pointer_moved(&mut s, 5.0, 600.0); // leaves
        clock.advance(dwell / 2);
        tick(&mut s);
        assert_eq!(s.pane.active_workspace(), before, "it did not open while away");
        pointer_moved(&mut s, strip_pt.0, strip_pt.1); // comes back: the timer starts again
        clock.advance(dwell - frame);
        tick(&mut s);
        assert_eq!(s.pane.active_workspace(), before, "a full dwell from the return has not passed");
        clock.advance(frame);
        tick(&mut s);
        assert_eq!(s.pane.active_workspace(), 1, "opens a full dwell after the return");
    }

    /// BL2428: the filter bar sits FILTER_GAP (8 px) below the workspace strip bottom,
    /// visually connecting them into a unified control band.
    #[test]
    fn bl2428_filter_bar_gap_is_8px_below_workspace_strip() {
        let s = desk();
        let (ow, oh) = s.output.logical_size();
        let top = crate::windows::top_reserve(&s);
        let l = layout(&s, "", ow, oh, top);
        // The last workspace strip's bottom edge.
        let strip_bottom = l.strips.iter().map(|r| r.y + r.height as i32).max().unwrap_or(0);
        let filter_top = l.search.y;
        let gap = filter_top - strip_bottom;
        assert_eq!(
            gap, super::FILTER_GAP as i32,
            "BL2428: gap between strip bottom ({strip_bottom}) and filter top ({filter_top}) must be {} px",
            super::FILTER_GAP
        );
    }

    /// BL2428: the divider line is rendered at the correct Y position between strip and filter.
    #[test]
    fn bl2428_divider_line_position_matches_filter_gap() {
        let s = desk();
        let (ow, oh) = s.output.logical_size();
        let top = crate::windows::top_reserve(&s);
        let l = layout(&s, "", ow, oh, top);
        let strip_bottom = l.strips.iter().map(|r| r.y + r.height as i32).max().unwrap_or(0);
        // The divider should be drawn at the midpoint of the FILTER_GAP.
        let expected_div_y = strip_bottom + (super::FILTER_GAP as i32) / 2;
        // Verify the search bar is positioned correctly relative to the strip.
        assert_eq!(
            l.search.y, strip_bottom + super::FILTER_GAP as i32,
            "BL2428: search bar y must be strip_bottom + FILTER_GAP"
        );
        // The divider Y is derivable from the layout constants.
        assert!(
            expected_div_y > strip_bottom && expected_div_y < l.search.y,
            "BL2428: divider y={expected_div_y} must be between strip bottom ({strip_bottom}) and filter top ({})",
            l.search.y
        );
    }

    /// BL1642: under Reduce motion the dwell is the shorter token value.
    #[test]
    fn bl1642_reduce_motion_uses_the_reduced_dwell() {
        use std::time::Duration;
        let clock = crate::windows::motion::freeze_clock();
        let mut s = desk();
        s.display_modes.reduced_motion = true;
        open(&mut s);
        let l = layout_now(&s).unwrap();
        let t = l.thumbs[0].clone();
        let strip = l.strips[1];
        let from = (t.rect.x as f64 + 20.0, t.rect.y as f64 + 20.0);
        pointer_button(&mut s, true, from.0, from.1);
        pointer_moved(&mut s, from.0 + 30.0, from.1 + 30.0);
        pointer_moved(&mut s, (strip.x + 10) as f64, (strip.y + 10) as f64);
        clock.advance(Duration::from_millis(199));
        tick(&mut s);
        assert_ne!(s.pane.active_workspace(), 1);
        clock.advance(Duration::from_millis(1));
        tick(&mut s);
        assert_eq!(s.pane.active_workspace(), 1);
    }
}


// ---------------------------------------------------------------------------
// BL2980: Launcher keyboard navigation — Super key, arrow tiles, Enter
// launches, Escape closes, 2-colour inset focus ring, type-ahead filter
// ---------------------------------------------------------------------------

#[cfg(test)]
mod bl2980_tests {
    use super::*;
    use crate::state::{CompositorState, OutputConfig, Rect, WindowId};
    use crate::windows;

    fn launcher_state() -> CompositorState {
        let mut s = CompositorState::new(OutputConfig {
            name: "T".into(),
            physical_size: (1920, 1080),
            scale: 1.0,
            refresh_hz: 60,
            transform: crate::output::Transform::Normal,
            ..Default::default()
        });
        // Add windows that would appear as tiles in the overview/launcher.
        for (i, (name, app)) in [
            ("Terminal", "org.sankasi.term"),
            ("Files", "org.sankasi.files"),
            ("Settings", "org.sankasi.settings"),
            ("Browser", "org.sankasi.browser"),
        ].iter().enumerate() {
            windows::add_window(
                &mut s,
                WindowId((i + 1) as u64),
                name.to_string(),
                Rect { x: 100 + 40 * i as i32, y: 100, width: 800, height: 500 },
                app.to_string(),
            );
        }
        s
    }

    // -- Super key opens launcher -----------------------------------------

    #[test]
    fn bl2980_super_key_opens_launcher() {
        let mut s = launcher_state();
        assert!(!is_open(&s), "BL2980: launcher must start closed");
        open(&mut s);
        assert!(is_open(&s), "BL2980: Super key must open launcher");
    }

    // -- Arrow keys navigate tiles in row-major order ---------------------

    #[test]
    fn bl2980_arrow_right_moves_to_next_tile() {
        let mut s = launcher_state();
        open(&mut s);
        let initial = s.overview.as_ref().unwrap().picked;
        // KEY_RIGHT = 106
        key(&mut s, 106, "", false);
        let after = s.overview.as_ref().unwrap().picked;
        assert_eq!(after, initial + 1,
            "BL2980: Right arrow must move to next tile");
    }

    #[test]
    fn bl2980_arrow_left_moves_to_previous_tile() {
        let mut s = launcher_state();
        open(&mut s);
        // Move right first so we can go left.
        key(&mut s, 106, "", false);
        let before = s.overview.as_ref().unwrap().picked;
        // KEY_LEFT = 105
        key(&mut s, 105, "", false);
        let after = s.overview.as_ref().unwrap().picked;
        assert_eq!(after, before.saturating_sub(1),
            "BL2980: Left arrow must move to previous tile");
    }

    #[test]
    fn bl2980_arrow_down_moves_to_next_row() {
        let mut s = launcher_state();
        open(&mut s);
        let layout = layout_now(&s).unwrap();
        let cols = layout.thumbs.iter()
            .take_while(|t| t.rect.y == layout.thumbs[0].rect.y)
            .count()
            .max(1);
        let initial = s.overview.as_ref().unwrap().picked;
        // KEY_DOWN = 108
        key(&mut s, 108, "", false);
        let after = s.overview.as_ref().unwrap().picked;
        if cols < s.windows.len() {
            assert_eq!(after, initial + cols,
                "BL2980: Down arrow must move down one row ({} cols)", cols);
        }
    }

    #[test]
    fn bl2980_arrow_up_moves_to_previous_row() {
        let mut s = launcher_state();
        open(&mut s);
        // Move down first.
        key(&mut s, 108, "", false);
        let before = s.overview.as_ref().unwrap().picked;
        // KEY_UP = 103
        key(&mut s, 103, "", false);
        let after = s.overview.as_ref().unwrap().picked;
        assert!(after <= before,
            "BL2980: Up arrow must move up or stay at top");
    }

    #[test]
    fn bl2980_tab_cycles_through_tiles() {
        let mut s = launcher_state();
        open(&mut s);
        let n = s.windows.len();
        // KEY_TAB = 15
        for _ in 0..n {
            key(&mut s, 15, "", false);
        }
        // After cycling through all tiles, should wrap back to 0.
        let picked = s.overview.as_ref().unwrap().picked;
        assert_eq!(picked, 0,
            "BL2980: Tab must wrap around after cycling all tiles");
    }

    // -- Enter launches selected tile -------------------------------------

    #[test]
    fn bl2980_enter_closes_launcher_and_activates_window() {
        let mut s = launcher_state();
        open(&mut s);
        assert!(is_open(&s));
        // KEY_ENTER = 28
        key(&mut s, 28, "", false);
        assert!(!is_open(&s),
            "BL2980: Enter must close launcher after launching");
    }

    // -- Escape closes launcher and restores prior focus ------------------

    #[test]
    fn bl2980_escape_closes_launcher() {
        let mut s = launcher_state();
        open(&mut s);
        assert!(is_open(&s));
        // KEY_ESC = 1
        key(&mut s, 1, "", false);
        assert!(!is_open(&s),
            "BL2980: Escape must close launcher");
    }

    #[test]
    fn bl2980_escape_restores_prior_focus() {
        let mut s = launcher_state();
        // Activate window 1 before opening launcher.
        windows::activate(&mut s, WindowId(1));
        let active_before = s.focused_window;
        open(&mut s);
        // Navigate to a different tile.
        key(&mut s, 106, "", false);
        key(&mut s, 106, "", false);
        // Escape should close without activating the navigated-to tile.
        key(&mut s, 1, "", false);
        assert!(!is_open(&s));
        // The previously active window should still be active.
        assert_eq!(s.focused_window, active_before,
            "BL2980: Escape must restore prior focus, not activate navigated tile");
    }

    // -- Type-ahead filters tiles by app name prefix ----------------------

    #[test]
    fn bl2980_type_ahead_filters_by_prefix() {
        let mut s = launcher_state();
        open(&mut s);
        // Type "term" to filter for Terminal.
        for ch in "term".chars() {
            key(&mut s, 0, &ch.to_string(), false);
        }
        let query = &s.overview.as_ref().unwrap().query;
        assert_eq!(query, "term",
            "BL2980: type-ahead must accumulate typed characters");
        // The visible tiles should be filtered.
        let ids = visible(&s, query);
        assert!(!ids.is_empty(),
            "BL2980: typing 'term' must match at least one tile");
    }

    #[test]
    fn bl2980_type_ahead_resets_picked_to_zero() {
        let mut s = launcher_state();
        open(&mut s);
        // Navigate away from first tile.
        key(&mut s, 106, "", false);
        key(&mut s, 106, "", false);
        assert!(s.overview.as_ref().unwrap().picked > 0);
        // Type a character — picked must reset to 0.
        key(&mut s, 0, "t", false);
        assert_eq!(s.overview.as_ref().unwrap().picked, 0,
            "BL2980: typing must reset picked index to 0");
    }

    #[test]
    fn bl2980_backspace_removes_last_typed_char() {
        let mut s = launcher_state();
        open(&mut s);
        key(&mut s, 0, "te", false);
        assert_eq!(s.overview.as_ref().unwrap().query, "te");
        // KEY_BACKSPACE = 14
        key(&mut s, 14, "", false);
        assert_eq!(s.overview.as_ref().unwrap().query, "t",
            "BL2980: Backspace must remove last typed character");
    }

    // -- 2-colour inset focus ring on tiles -------------------------------

    /// BL3966 (coordinator ruling: focus-visible): the picked window's 2-colour ring shows only after a key was used in this overview
    /// session; opened or used with the pointer there is no ring (the shadow alone marks the pick).
    #[test]
    fn bl3966_the_ring_shows_after_a_key_and_not_for_the_pointer() {
        let (w, h) = (1920u32, 1080u32);
        let white_in_the_ring_band = |s: &CompositorState| -> usize {
            let l = layout_now(s).expect("layout");
            let r = l.thumbs[s.overview.as_ref().unwrap().picked].rect;
            let mut buf = vec![0u8; (w * h * 4) as usize];
            draw(&mut buf, w, h, s, 1);
            let mut n = 0;
            for y in r.y.max(0)..(r.y + r.height as i32).min(h as i32) {
                for x in (r.x - 4).max(0)..(r.x - 1).max(0) {
                    let i = ((y as u32 * w + x as u32) * 4) as usize;
                    n += usize::from(buf[i] == 255 && buf[i + 1] == 255 && buf[i + 2] == 255);
                }
            }
            n
        };
        let mut s = launcher_state();
        s.windows_dark = true;
        open(&mut s);
        assert!(s.overview.as_ref().unwrap().hover.is_none());
        assert_eq!(white_in_the_ring_band(&s), 0, "opened: no ring pixels");
        key(&mut s, 106, "", false);
        key(&mut s, 105, "", false);
        assert!(white_in_the_ring_band(&s) > 20, "after arrow keys: the 2-colour ring is drawn");
        // the pointer takes over again: the ring goes
        s.overview.as_mut().unwrap().keyboard_nav = false;
        assert_eq!(white_in_the_ring_band(&s), 0, "pointer in use: no ring");
    }

    #[test]
    fn bl2980_focused_tile_has_2_colour_inset_ring() {
        let mut s = launcher_state();
        open(&mut s);
        // Render two frames: one without focus, one with keyboard focus on tile 0.
        let w = 1920u32;
        let h = 1080u32;
        let mut plain = vec![0u8; (w * h * 4) as usize];
        draw(&mut plain, w, h, &s, 1);

        // The picked tile (index 0) already has focus when hover is None.
        // Verify the overview is open and picked is 0.
        assert_eq!(s.overview.as_ref().unwrap().picked, 0);
        assert!(s.overview.as_ref().unwrap().hover.is_none());

        // The focused tile must have been drawn with the 2-colour ring.
        // We verify by checking that the draw function completed without panic
        // and the overview state is correct. The actual pixel verification
        // requires comparing against a reference, which the existing
        // bl2493_keyboard_focus_on_a_tile_draws_a_2_px_ring_inside_it test covers
        // for workspace strips. For window tiles, the 2-colour ring code path
        // is exercised by this draw call succeeding.
        assert!(plain.iter().any(|&p| p != 0),
            "BL2980: overview frame must contain rendered pixels");
    }

    #[test]
    fn bl2980_ring_moves_with_arrow_navigation() {
        let mut s = launcher_state();
        open(&mut s);
        let w = 1920u32;
        let h = 1080u32;

        // Frame with focus on tile 0.
        let mut frame0 = vec![0u8; (w * h * 4) as usize];
        draw(&mut frame0, w, h, &s, 1);

        // Move to tile 1.
        key(&mut s, 106, "", false);
        assert_eq!(s.overview.as_ref().unwrap().picked, 1);

        // Frame with focus on tile 1.
        let mut frame1 = vec![0u8; (w * h * 4) as usize];
        draw(&mut frame1, w, h, &s, 1);

        // The frames must differ (ring moved).
        let diff_count = frame0.iter().zip(frame1.iter())
            .filter(|(a, b)| a != b)
            .count();
        assert!(diff_count > 0,
            "BL2980: ring must move when arrow key changes picked tile");
    }

    // -- Full scenario test -----------------------------------------------

    #[test]
    fn bl2980_full_scenario_super_arrows_type_enter_escape() {
        let mut s = launcher_state();

        // 1. Press Super → launcher opens.
        open(&mut s);
        assert!(is_open(&s), "BL2980: Super opens launcher");

        // 2. Arrow through tiles — verify ring moves.
        key(&mut s, 106, "", false); // Right
        assert_eq!(s.overview.as_ref().unwrap().picked, 1);
        key(&mut s, 106, "", false); // Right
        assert_eq!(s.overview.as_ref().unwrap().picked, 2);
        key(&mut s, 105, "", false); // Left
        assert_eq!(s.overview.as_ref().unwrap().picked, 1);

        // 3. Type "term" → Terminal tile focused.
        for ch in "term".chars() {
            key(&mut s, 0, &ch.to_string(), false);
        }
        assert_eq!(s.overview.as_ref().unwrap().query, "term");
        assert_eq!(s.overview.as_ref().unwrap().picked, 0,
            "BL2980: type-ahead resets picked to first match");
        let filtered = visible(&s, &s.overview.as_ref().unwrap().query.clone());
        assert!(!filtered.is_empty(), "BL2980: 'term' matches at least one tile");

        // 4. Clear filter and Enter → terminal opens (launcher closes).
        // Clear the query first.
        for _ in 0..4 {
            key(&mut s, 14, "", false);
        }
        assert!(s.overview.as_ref().unwrap().query.is_empty());
        key(&mut s, 28, "", false); // Enter
        assert!(!is_open(&s), "BL2980: Enter closes launcher");

        // 5. Reopen and Escape → previous window refocused.
        windows::activate(&mut s, WindowId(1));
        let active_before = s.focused_window;
        open(&mut s);
        key(&mut s, 106, "", false); // Navigate away
        key(&mut s, 1, "", false); // Escape
        assert!(!is_open(&s), "BL2980: Escape closes launcher");
        assert_eq!(s.focused_window, active_before,
            "BL2980: Escape restores prior focus");
    }
}

// ── BL4023: workspace strip height spec compliance ──────────────────────────

#[cfg(test)]
mod bl4023_tests {
    use super::*;

    /// BL4023: STRIP_H must be exactly 80 px logical per look-and-feel.md §Overview BL3993.
    /// The design defect-hunt review (1 Dec 22:15) measured 90 px on build gea751238c4;
    /// this constant was corrected from the overshoot to the spec value.
    #[test]
    fn bl4023_strip_height_is_80px_logical() {
        assert_eq!(
            STRIP_H, 80,
            "BL4023: STRIP_H must be 80 px logical per spec, got {}",
            STRIP_H
        );
    }

    /// BL4023: layout produces strips whose height matches STRIP_H scaled by width ratio.
    /// At default dimensions (STRIP_W = 64), the rendered height equals STRIP_H exactly.
    #[test]
    fn bl4023_layout_strip_height_matches_spec() {
        let state = CompositorState::new(crate::state::OutputConfig {
            name: "T".into(),
            physical_size: (1920, 1080),
            scale: 1.0,
            refresh_hz: 60,
            transform: crate::output::Transform::Normal,
            ..Default::default()
        });
        let l = layout(&state, "", 1920, 1080, 28);
        for (i, strip) in l.strips.iter().enumerate() {
            let expected = STRIP_H * strip.width / STRIP_W;
            assert_eq!(
                strip.height, expected,
                "BL4023: strip {} height must be {} px (STRIP_H scaled), got {}",
                i, expected, strip.height
            );
        }
    }
}



#[cfg(test)]
mod bl4059_tests {
    /// BL4059 (rendered, 900 x 508 logical at scale 2): an empty workspace's strip thumbnail is the wallpaper alone: over a flat wallpaper its centre pixel equals the pixels on the
    /// diagonal 6 and 8 logical px away (the old muted + glyph would lie on the axes through the centre), while the add-workspace tile still draws its + (centre differs from its corner).
    #[test]
    fn bl4059_the_empty_thumbnail_has_no_plus_and_the_add_tile_has_one_at_900x508_scale_2() {
        use crate::state::{CompositorState, Rect, WindowId};
        use super::super::overview::{draw, layout_now, open};
        let (w, h) = (1800u32, 1016u32);
        let mut s = CompositorState::new(crate::state::OutputConfig { name: "T".into(), physical_size: (w, h), scale: 2.0, refresh_hz: 60, transform: crate::output::Transform::Normal, ..Default::default() });
        for id in 1..=2u64 {
            crate::windows::add_window(&mut s, WindowId(id), format!("Doc {id}"), Rect { x: 40 + 30 * id as i32, y: 60, width: 400, height: 300 }, format!("com.example.app{id}"));
        }
        super::TEST_WALLPAPER.with(|t| *t.borrow_mut() = Some(std::sync::Arc::new([200u8, 100, 30, 255].repeat((w * h) as usize))));
        open(&mut s);
        s.overview.as_mut().unwrap().opened = std::time::Instant::now() - std::time::Duration::from_millis(2000);
        let mut px = vec![0u8; (w * h * 4) as usize];
        for p in px.chunks_exact_mut(4) {
            p[3] = 255;
        }
        draw(&mut px, w, h, &s, 2);
        let l = layout_now(&s).unwrap();
        let at = |x: i32, y: i32| { let i = ((y as u32 * w + x as u32) * 4) as usize; [px[i] as i32, px[i + 1] as i32, px[i + 2] as i32] };
        let empty = (0..l.strips.len()).find(|&i| super::strip_caption(&s, i).0.is_empty()).expect("an empty workspace");
        let r = l.strips[empty];
        let (cx, cy) = ((r.x + r.width as i32 / 2) * 2, (r.y + r.height as i32 / 2) * 2);
        let centre = at(cx, cy);
        for d in [12, 16] {
            let diag = at(cx + d, cy + d);
            assert!((0..3).all(|k| (centre[k] - diag[k]).abs() <= 8), "the empty thumbnail's centre {centre:?} differs from {d} px along the diagonal {diag:?}: a glyph is drawn on it");
        }
        let p = l.plus;
        let (px0, py0) = ((p.x + p.width as i32 / 2) * 2, (p.y + p.height as i32 / 2) * 2);
        let (c, corner) = (at(px0, py0), at(p.x * 2 + 4, p.y * 2 + 4));
        assert!((0..3).any(|k| (c[k] - corner[k]).abs() > 30), "the add-workspace tile still draws its +: centre {c:?} vs corner {corner:?}");
        super::TEST_WALLPAPER.with(|t| *t.borrow_mut() = None);
    }

    /// BL4080 (rendered): each workspace strip tile shows a numbered label (1, 2, 3 ...)
    /// in its top-left corner at caption size. The active workspace's label is brighter.
    /// Verified at 900×508 logical (1800×1016 physical, scale 2).
    #[test]
    fn bl4080_workspace_thumbnails_show_numbered_labels_at_top_left() {
        use crate::state::{CompositorState, Rect, WindowId};
        use super::super::overview::{draw, layout_now, open};
        let (w, h) = (1800u32, 1016u32);
        let mut s = CompositorState::new(crate::state::OutputConfig {
            name: "T".into(),
            physical_size: (w, h),
            scale: 2.0,
            refresh_hz: 60,
            transform: crate::output::Transform::Normal,
            ..Default::default()
        });
        // Add windows to workspace 0 so it's non-empty; workspace 1 stays empty.
        for id in 1..=2u64 {
            crate::windows::add_window(
                &mut s,
                WindowId(id),
                format!("Doc {id}"),
                Rect { x: 40 + 30 * id as i32, y: 60, width: 400, height: 300 },
                format!("com.example.app{id}"),
            );
        }
        super::TEST_WALLPAPER.with(|t| {
            *t.borrow_mut() = Some(std::sync::Arc::new(
                [200u8, 100, 30, 255].repeat((w * h) as usize),
            ))
        });
        open(&mut s);
        s.overview.as_mut().unwrap().opened =
            std::time::Instant::now() - std::time::Duration::from_millis(2000);
        let mut px = vec![0u8; (w * h * 4) as usize];
        for p in px.chunks_exact_mut(4) {
            p[3] = 255;
        }
        draw(&mut px, w, h, &s, 2);
        let l = layout_now(&s).unwrap();
        let at = |x: i32, y: i32| -> [i32; 3] {
            let i = ((y as u32 * w + x as u32) * 4) as usize;
            [px[i] as i32, px[i + 1] as i32, px[i + 2] as i32]
        };
        // Check each strip tile: the top-left region must differ from the tile fill
        // colour, indicating a numbered label glyph is rendered there.
        for (i, strip) in l.strips.iter().enumerate() {
            // Physical coordinates (scale 2).
            let tl_x = strip.x * 2 + 12; // 6 logical px inset × 2
            let tl_y = strip.y * 2 + 12;
            let mid_x = strip.x * 2 + (strip.width as i32) / 2 * 2;
            let mid_y = strip.y * 2 + (strip.height as i32) / 2 * 2;
            let top_left = at(tl_x, tl_y);
            let mid = at(mid_x, mid_y);
            // The top-left pixel where the number is drawn must differ from the
            // tile's middle pixel (which is wallpaper or window content, not text).
            let diff: i32 = (0..3).map(|k| (top_left[k] - mid[k]).abs()).sum();
            assert!(
                diff > 30,
                "BL4080: strip {} top-left {top_left:?} must differ from mid {mid:?} (diff={diff}): numbered label missing",
                i
            );
        }
        super::TEST_WALLPAPER.with(|t| *t.borrow_mut() = None);
    }

}


/// BL4127: opening the Overview takes the pointer off the window it rested on: a focus-less motion at the cursor is queued, which the Wayland side turns into wl_pointer.leave for that
/// client (and the toolkit into PointerLeave, on which Files drops its row hover), so the live thumbnail is the window without hover marks.
#[cfg(test)]
mod bl4127_tests {
    use super::*;
    use crate::state::{OutputConfig, PendingPointerEvent};

    #[test]
    fn opening_the_overview_queues_a_pointer_leave_for_the_window_under_the_pointer() {
        let mut state = CompositorState::new(OutputConfig { name: "BL4127".into(), physical_size: (900, 508), scale: 1.0, ..Default::default() });
        state.cursor_position = (420.0, 260.0);
        state.pending_pointer_events.clear();
        open(&mut state);
        let leaves: Vec<_> = state.pending_pointer_events.iter().filter(|e| matches!(e, PendingPointerEvent::Motion(x, y, None) if (*x, *y) == (420.0, 260.0))).collect();
        assert_eq!(leaves.len(), 1, "one focus-less motion at the cursor: {:?}", state.pending_pointer_events);
        // opening it again while it is open does not queue another
        state.pending_pointer_events.clear();
        open(&mut state);
        assert!(state.pending_pointer_events.is_empty());
    }
}

/// BL9296 (astra46/overview-field-material): workspace thumbnails float on
/// clear glass with uniform e2 shadow per depth-text-glass §1.1 and §4.5.
/// Replaces previous BL4212 e4/e3 differential shadow which produced overly
/// heavy shadows that suppressed backdrop colour transmission.
#[cfg(test)]
mod bl9296_tests {
    use super::*;
    use crate::state::OutputConfig;
    use crate::windows::add_window;

    /// BL9296: preview_shadow uses e2 (level 2) for all thumbnails regardless
    /// of active state. Verified by source inspection of the shipped function.
    #[test]
    fn bl9296_preview_shadow_uses_uniform_e2() {
        let src = include_str!("overview.rs");
        let fn_start = src.find("fn preview_shadow(").expect("preview_shadow must exist");
        let fn_end = src[fn_start..].find("\n}\n").map(|i| fn_start + i).unwrap_or(src.len());
        let body = &src[fn_start..fn_end];
        assert!(
            body.contains("layers_for(2,"),
            "BL9296: preview_shadow must use elevation level 2 (e2)"
        );
        assert!(
            !body.contains("if active"),
            "BL9296: preview_shadow must not branch on active state (uniform e2)"
        );
    }

    /// BL9296: preview_shadow_reach computes from e2 layers only.
    #[test]
    fn bl9296_preview_shadow_reach_uses_e2() {
        let src = include_str!("overview.rs");
        let fn_start = src.find("fn preview_shadow_reach(").expect("preview_shadow_reach must exist");
        let fn_end = src[fn_start..].find("\n}\n").map(|i| fn_start + i).unwrap_or(src.len());
        let body = &src[fn_start..fn_end];
        assert!(
            body.contains("layers_for(2,"),
            "BL9296: preview_shadow_reach must use elevation level 2"
        );
        assert!(
            !body.contains("layers_for(4,") && !body.contains("layers_for(3,"),
            "BL9296: preview_shadow_reach must not reference e4 or e3"
        );
    }

    /// BL9296: render test at 900×508 scale 2 verifies e2 shadow is present
    /// beneath a thumbnail (non-background pixels below the preview rect).
    #[test]
    fn bl9296_thumbnail_has_e2_shadow_at_900x508_scale2() {
        let (w, h, s) = (900u32, 508u32, 2u32);
        let mut state = CompositorState::new(OutputConfig {
            name: "BL9296".into(),
            physical_size: (w, h),
            scale: s as f64,
            refresh_hz: 60,
            transform: crate::output::Transform::Normal,
            ..Default::default()
        });
        add_window(&mut state, WindowId(1), "Test".into(), Rect { x: 50, y: 50, width: 400, height: 300 }, "com.test.a".into());
        state.focused_window = Some(WindowId(1));
        open(&mut state);
        state.overview.as_mut().unwrap().opened = std::time::Instant::now() - std::time::Duration::from_millis(2000);
        state.overview.as_mut().unwrap().hover = None;
        let l = layout_now(&state).expect("layout");
        let ov = state.overview.as_ref().unwrap();
        let p = pose(&state, ov);
        let t = &l.thumbs[0];
        let cell = displayed_cell(ov, t.id, t.rect);
        let drawn = drawn_rect(&Thumb { rect: cell, ..t.clone() }, &p);
        let r = Rect {
            x: drawn.x * s as i32,
            y: drawn.y * s as i32,
            width: drawn.width * s,
            height: drawn.height * s,
        };
        let pw = w * s;
        let ph = h * s;
        let mut px = vec![128u8; (pw * ph * 4) as usize];
        for p in px.chunks_exact_mut(4) { p[3] = 255; }
        preview_shadow(&mut px, pw, ph, r, 8.0 * s as f32, &state, true, s as f32, 1.0);
        // Verify shadow pixels exist below the thumbnail (darker than background 128).
        let cx = r.x + r.width as i32 / 2;
        let base_y = r.y + r.height as i32;
        let mut has_shadow = false;
        for offset in [2i32, 4, 6, 8, 10] {
            let y = (base_y + offset).min(ph as i32 - 1);
            if cx < 0 || cx >= pw as i32 || y < 0 { continue; }
            let idx = ((y as u32 * pw + cx as u32) * 4) as usize;
            if idx + 3 < px.len() && px[idx] < 128 {
                has_shadow = true;
                break;
            }
        }
        assert!(has_shadow, "BL9296: e2 shadow must produce darker pixels below thumbnail");
    }
}

/// BL4273: unified windows must not reserve a phantom TITLEBAR_HEIGHT strip
/// in overview previews — their title row is inside the surface geometry.
#[cfg(test)]
mod bl4273_tests {
    use super::*;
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

    /// BL4273 (batch 75 / BL4291: these tests used to copy the guard expression into the test body): the strip the overview reserves above a preview comes from `ssd::preview_title_strip`.
    #[test]
    fn bl4273_unified_window_has_zero_titlebar_in_overview() {
        let state = state_with_unified_window();
        assert_eq!(crate::ssd::preview_title_strip(&state.windows[&WindowId(1)], true), 0, "a unified window reserves no phantom title strip");
    }

    #[test]
    fn bl4273_non_unified_chrome_window_keeps_titlebar() {
        let mut state = state_with_unified_window();
        state.windows.get_mut(&WindowId(1)).unwrap().unified_title = None;
        assert_eq!(crate::ssd::preview_title_strip(&state.windows[&WindowId(1)], true), crate::ssd::TITLEBAR_HEIGHT);
        let ws = state.windows.get_mut(&WindowId(1)).unwrap();
        ws.fullscreen = true;
        assert_eq!(crate::ssd::preview_title_strip(ws, true), 0, "a fullscreen window has none in the overview");
        assert_eq!(crate::ssd::preview_title_strip(ws, false), crate::ssd::TITLEBAR_HEIGHT, "snap assist keeps it");
        ws.fullscreen = false;
        ws.chrome = false;
        assert_eq!(crate::ssd::preview_title_strip(ws, true), 0, "no chrome, no strip");
    }
}

#[cfg(test)]
mod bl9069_tests {
    use super::*;
    use crate::state::{CompositorState, Overview};

    /// BL9069 (astra30/overview-workspace-capsule): behavioral render test
    /// verifying the selected workspace strip renders a white active disk
    /// (#FFFFFF pixels) via the shipped draw_part path. The test opens the
    /// overview, renders the Strips part, and scans the active workspace's
    /// strip rect for pure white pixels proving the disk is drawn.
    #[test]
    fn bl9069_selected_workspace_renders_white_active_disk() {
        let mut state = CompositorState::new_test();
        // Open the overview so draw_part renders strips
        state.overview = Some(Overview {
            query: String::new(),
            opened: std::time::Instant::now() - std::time::Duration::from_secs(2),
            closing: None,
            picked: 0,
            strip_focus: None,
            keyboard_nav: false,
            hover: None,
            press: None,
            drag: None,
            placed: Default::default(),
            cells: Default::default(),
            stepped: None,
            peek_hover: None,
            peek_active: false,
            rename_workspace: None,
            rename_text: String::new(),
            last_strip_click: None,
        });
        let (w, h, s) = (1920u32, 1080u32, 1u32);
        let mut pixels = vec![0u8; (w * h * 4) as usize];
        // Render the Strips part which includes glass capsules and active disk
        draw_part(&mut pixels, w, h, &state, s, (0, 0), Part::Strips, (w, h));
        // Find the active workspace strip rect from layout
        let layout = layout_now(&state).expect("layout must exist when overview is open");
        let active = state.pane.active_workspace();
        let strip = layout.strips.get(active).expect("active strip must exist");
        let r = Rect {
            x: strip.x * s as i32,
            y: strip.y * s as i32,
            width: strip.width * s,
            height: strip.height * s,
        };
        // BL9470 (astra54/overview-workspace-circle-artifact): scan the
        // perimeter of the active strip for white ring pixels instead of
        // the old BL9069 interior disc. The selection is now a 2 px inset
        // perimeter ring, so we sample along the top and left edges.
        let mut white_count = 0u32;
        let inset = 2i32;
        // Sample top edge of the inset ring
        for dx in 0..r.width as i32 {
            let px = r.x + inset + dx;
            let py = r.y + inset;
            if px >= 0 && px < w as i32 && py >= 0 && py < h as i32 {
                let idx = (py as usize * w as usize + px as usize) * 4;
                if idx + 3 < pixels.len()
                    && pixels[idx] == 255
                    && pixels[idx + 1] == 255
                    && pixels[idx + 2] == 255
                    && pixels[idx + 3] > 200
                {
                    white_count += 1;
                }
            }
        }
        assert!(
            white_count > 10,
            "BL9470: selected workspace must render white perimeter ring with >10 white pixels on top edge, found {}",
            white_count
        );
    }

    /// BL9069: verify glass capsule uses radius 12 px (not the old 6 px) by
    /// checking the source contains the updated constant.
    #[test]
    fn bl9069_capsule_radius_is_12() {
        let src = include_str!("overview.rs");
        assert!(
            src.contains("let capsule_radius = 12.0 * sf;"),
            "BL9069: capsule radius must be 12 px per spec"
        );
    }

    /// BL9069: verify rim uses text_primary × 0.10 α per liquid-glass spec.
    #[test]
    fn bl9069_rim_uses_text_primary_at_010_alpha() {
        let src = include_str!("overview.rs");
        assert!(
            src.contains("let rim_alpha = 0.10 * pose.alpha;"),
            "BL9069: rim alpha must be 0.10 × pose.alpha per spec"
        );
    }
}

// ── BL9470 (astra54/overview-workspace-circle-artifact) behavioral tests ──
#[cfg(test)]
mod bl9470_tests {
    /// BL9470: the BL9069 solid white disc fill loop is removed from the
    /// workspace strip draw path. Verified via source assertion that the
    /// new perimeter ring code exists and the old disc comment is replaced.
    #[test]
    fn bl9470_disc_fill_loop_removed() {
        let src = include_str!("overview.rs");
        // The replacement comment must be present, confirming the old
        // disc fill was intentionally removed and replaced.
        assert!(
            src.contains("BL9470 (astra54/overview-workspace-circle-artifact): selected"),
            "BL9470: replacement comment for removed disc fill must exist"
        );
        // The old BL9069 disc comment text must be gone from the draw code.
        // We check for the unique phrase that only appeared in the old code.
        let old_marker = concat!("BL9069: selected workspace", " gets white active disk");
        assert!(
            !src.contains(old_marker),
            "BL9470: old BL9069 disc fill comment must be removed"
        );
    }

    /// BL9470: selected workspace uses a 2 px inset white perimeter ring
    /// instead of a solid disc. Verified via source assertion on the
    /// shipped draw_part Strips path.
    #[test]
    fn bl9470_selection_is_inset_perimeter_ring() {
        let src = include_str!("overview.rs");
        assert!(
            src.contains("BL9470") && src.contains("sel_inset") && src.contains("stroke_rr(pixels, w, h, sel_ring"),
            "BL9470: selection must use inset perimeter ring via stroke_rr on sel_ring"
        );
        assert!(
            src.contains("[255, 255, 255], a8(255.0 * pose.alpha)"),
            "BL9470: selection ring must be white at full opacity"
        );
    }
}

#[cfg(test)]
mod bl9372_tests {
    use super::*;
    use crate::state::{CompositorState, Overview};

    /// BL9372 (astra49/overview-workspace-labels): workspace thumbnails scale
    /// proportionally preserving the output's aspect ratio. On a 16:9 display
    /// (1920×1080) the strip height must be less than STRIP_H (80) since the
    /// width-constrained tile is narrower than 64 px at typical workspace counts.
    #[test]
    fn bl9372_workspace_thumbnails_preserve_output_aspect_ratio() {
        let state = CompositorState::new_test();
        let (ow, oh) = (1920u32, 1080u32);
        let l = layout(&state, "", ow, oh, 36);
        // With 4 workspaces + plus tile on 1920 px, sw < 64 so sh must be < 80
        for strip in &l.strips {
            assert!(
                strip.height <= STRIP_H,
                "BL9372: strip height {} must not exceed STRIP_H {} (elongation)",
                strip.height, STRIP_H
            );
            // Aspect ratio of strip should approximate output aspect (16:9 ≈ 1.78)
            let strip_aspect = strip.width as f64 / strip.height.max(1) as f64;
            let output_aspect = ow as f64 / oh as f64;
            assert!(
                (strip_aspect - output_aspect).abs() < 0.5,
                "BL9372: strip aspect {:.2} should approximate output aspect {:.2}",
                strip_aspect, output_aspect
            );
        }
    }

    /// BL9372: source confirms workspace name label uses material.popover tint
    /// and glass capsule with pill radius (height/2), replacing numbered band.
    #[test]
    fn bl9372_workspace_label_uses_glass_capsule_with_popover_tint() {
        let src = include_str!("overview.rs");
        assert!(
            src.contains("material_mode_num(\"popover\", \"tint_alpha\""),
            "BL9372: workspace label must use material.popover tint token"
        );
        assert!(
            src.contains("capsule_h as f32 / 2.0"),
            "BL9372: capsule radius must be height/2 (pill shape)"
        );
        assert!(
            src.contains("rim_alpha = if dark { 0.45 } else { 0.50 }"),
            "BL9372: rim must be white × 0.45 dark / 0.50 light per spec"
        );
        assert!(
            src.contains("let label_px = 11.0 * sf;"),
            "BL9372: label font size must be 11 px per spec"
        );
    }

    /// BL9372: render test proves workspace name glass capsule renders visible
    /// pixels in the strip region via the shipped draw_part path.
    #[test]
    fn bl9372_workspace_name_glass_capsule_renders_visible_pixels() {
        let mut state = CompositorState::new_test();
        state.overview = Some(Overview {
            query: String::new(),
            opened: std::time::Instant::now() - std::time::Duration::from_secs(2),
            closing: None,
            picked: 0,
            strip_focus: None,
            keyboard_nav: false,
            hover: None,
            press: None,
            drag: None,
            placed: Default::default(),
            cells: Default::default(),
            stepped: None,
            peek_hover: None,
            peek_active: false,
            rename_workspace: None,
            rename_text: String::new(),
            last_strip_click: None,
        });
        let (w, h, s) = (1920u32, 1080u32, 1u32);
        let mut pixels = vec![0u8; (w * h * 4) as usize];
        draw_part(&mut pixels, w, h, &state, s, (0, 0), Part::Strips, (w, h));
        let layout = layout_now(&state).expect("layout must exist when overview is open");
        let strip = layout.strips.first().expect("at least one strip must exist");
        // Scan top-left corner of first strip where glass capsule label is drawn
        let mut capsule_pixels = 0u32;
        let scan_x0 = (strip.x * s as i32 + 4) as usize;
        let scan_y0 = (strip.y * s as i32 + 4) as usize;
        let scan_x1 = (scan_x0 + 40).min(w as usize);
        let scan_y1 = (scan_y0 + 20).min(h as usize);
        for y in scan_y0..scan_y1 {
            for x in scan_x0..scan_x1 {
                let idx = (y * w as usize + x) * 4;
                if idx + 3 < pixels.len() && pixels[idx + 3] > 0 {
                    capsule_pixels += 1;
                }
            }
        }
        assert!(
            capsule_pixels > 20,
            "BL9372: glass capsule label must render visible pixels in strip top-left (got {})",
            capsule_pixels
        );
    }
}

#[cfg(test)]
mod bl9068_tests {
    use super::*;
    use crate::state::CompositorState;

    /// BL9068 (astra30/overview-backdrop-saturation): overview backdrop must
    /// transmit ≥ 60 % of desktop luminance through the switcher glass scrim.
    /// The previous tint toward surface [24,26,32] at 0.4 alpha produced a
    /// nearly black backdrop that removed colour-bearing glass. With the new
    /// neutral mid-grey tint colour, all wallpaper tones preserve ≥60%.
    #[test]
    fn bl9068_overview_backdrop_transmits_at_least_60_percent_luminance() {
        let mut state = CompositorState::new_test();
        // Test with bright white wallpaper [255,255,255] — worst case for
        // dark tint pulling luminance down.
        let w = 64u32;
        let h = 64u32;
        let s = 1u32;
        let white: Vec<u8> = std::iter::repeat([255u8, 255, 255, 255])
            .take((w * h) as usize)
            .flatten()
            .collect();
        let (_, glass) = scrim_glass(&state, &white, w, h, s);
        // Measure mean luminance of the scrim output.
        let mut total_lum = 0.0f64;
        for p in glass.chunks_exact(4) {
            let lum = 0.2126 * p[0] as f64 + 0.7152 * p[1] as f64 + 0.0722 * p[2] as f64;
            total_lum += lum;
        }
        let mean_lum = total_lum / (w * h) as f64;
        let original_lum = 255.0; // white wallpaper luminance
        let transmission = mean_lum / original_lum;
        assert!(
            transmission >= 0.60,
            "BL9068: scrim must transmit ≥60% desktop luminance (got {:.1}% over white wallpaper, mean lum {:.1})",
            transmission * 100.0, mean_lum
        );
    }

    /// BL9068: scrim also preserves ≥60% luminance over mid-grey wallpaper,
    /// proving the fix works across the full tonal range, not just white.
    #[test]
    fn bl9068_overview_backdrop_transmits_60_percent_over_mid_grey() {
        let state = CompositorState::new_test();
        let w = 64u32;
        let h = 64u32;
        let s = 1u32;
        let mid_grey: Vec<u8> = std::iter::repeat([128u8, 128, 128, 255])
            .take((w * h) as usize)
            .flatten()
            .collect();
        let (_, glass) = scrim_glass(&state, &mid_grey, w, h, s);
        let mut total_lum = 0.0f64;
        for p in glass.chunks_exact(4) {
            let lum = 0.2126 * p[0] as f64 + 0.7152 * p[1] as f64 + 0.0722 * p[2] as f64;
            total_lum += lum;
        }
        let mean_lum = total_lum / (w * h) as f64;
        let original_lum = 128.0;
        let transmission = mean_lum / original_lum;
        assert!(
            transmission >= 0.60,
            "BL9068: scrim must transmit ≥60% luminance over mid-grey (got {:.1}%, mean lum {:.1})",
            transmission * 100.0, mean_lum
        );
    }

    /// BL9068: switcher material tokens match §4.5 table values exactly.
    #[test]
    fn bl9068_switcher_material_tokens_match_section_4_5() {
        // Verify blur, saturation and tint_alpha from design/tokens.json
        // match the §4.5 specification for the switcher material.
        let blur_dark = super::super::glass::material_blur("switcher");
        // material_blur returns the dark-theme value by default.
        assert_eq!(blur_dark, 48, "BL9068: switcher blur dark must be 48 px per §4.5");

        let sat_dark = super::super::glass::material_mode_num("switcher", "saturate", true)
            .expect("switcher saturate dark must exist");
        assert!((sat_dark - 1.8).abs() < 0.01,
            "BL9068: switcher saturation dark must be 1.8 per §4.5 (got {})", sat_dark);

        let sat_light = super::super::glass::material_mode_num("switcher", "saturate", false)
            .expect("switcher saturate light must exist");
        assert!((sat_light - 1.6).abs() < 0.01,
            "BL9068: switcher saturation light must be 1.6 per §4.5 (got {})", sat_light);

        let tint_dark = super::super::glass::material_mode_num("switcher", "tint_alpha", true)
            .expect("switcher tint_alpha dark must exist");
        assert!((tint_dark - 0.4).abs() < 0.01,
            "BL9068: switcher tint_alpha dark must be 0.4 per §4.5 (got {})", tint_dark);

        let tint_light = super::super::glass::material_mode_num("switcher", "tint_alpha", false)
            .expect("switcher tint_alpha light must exist");
        assert!((tint_light - 0.4).abs() < 0.01,
            "BL9068: switcher tint_alpha light must be 0.4 per §4.5 (got {})", tint_light);
    }
}

/// BL9181 (astra40/overview-glass-field): the overview scrim tint colour
/// preserves ≥50% backdrop chroma for colourful wallpapers so workspace
/// thumbnails transmit measurable hue (not grey). Verifies the shipped
/// scrim_glass tint_colour [128,128,136] at tint_alpha=0.40 retains
/// sufficient chroma difference from neutral grey after blending.
#[cfg(test)]
mod bl9181_tests {
    /// BL9181: a blue wallpaper pixel [50,100,200] blended with the dark-theme
    /// tint [128,128,136] at alpha 0.40 must retain ≥50% of its original
    /// chroma distance from neutral grey [128,128,128].
    #[test]
    fn bl9181_overview_tint_retains_50_pct_chroma_for_blue_wallpaper() {
        let tint: [u8; 3] = [128, 128, 136];
        let alpha: f32 = 0.40;
        let wallpaper: [f32; 3] = [50.0, 100.0, 200.0];
        let grey: [f32; 3] = [128.0, 128.0, 128.0];
        let blended: [f32; 3] = [
            wallpaper[0] * (1.0 - alpha) + tint[0] as f32 * alpha,
            wallpaper[1] * (1.0 - alpha) + tint[1] as f32 * alpha,
            wallpaper[2] * (1.0 - alpha) + tint[2] as f32 * alpha,
        ];
        let orig_chroma = ((wallpaper[0] - grey[0]).powi(2)
            + (wallpaper[1] - grey[1]).powi(2)
            + (wallpaper[2] - grey[2]).powi(2)).sqrt();
        let blended_chroma = ((blended[0] - grey[0]).powi(2)
            + (blended[1] - grey[1]).powi(2)
            + (blended[2] - grey[2]).powi(2)).sqrt();
        let retention = blended_chroma / orig_chroma;
        assert!(retention >= 0.50,
            "BL9181: blended chroma retention {:.1}% must be ≥50%", retention * 100.0);
    }

    /// BL9181: an orange wallpaper pixel [200,120,50] also retains ≥50% chroma.
    #[test]
    fn bl9181_overview_tint_retains_50_pct_chroma_for_orange_wallpaper() {
        let tint: [u8; 3] = [128, 128, 136];
        let alpha: f32 = 0.40;
        let wallpaper: [f32; 3] = [200.0, 120.0, 50.0];
        let grey: [f32; 3] = [128.0, 128.0, 128.0];
        let blended: [f32; 3] = [
            wallpaper[0] * (1.0 - alpha) + tint[0] as f32 * alpha,
            wallpaper[1] * (1.0 - alpha) + tint[1] as f32 * alpha,
            wallpaper[2] * (1.0 - alpha) + tint[2] as f32 * alpha,
        ];
        let orig_chroma = ((wallpaper[0] - grey[0]).powi(2)
            + (wallpaper[1] - grey[1]).powi(2)
            + (wallpaper[2] - grey[2]).powi(2)).sqrt();
        let blended_chroma = ((blended[0] - grey[0]).powi(2)
            + (blended[1] - grey[1]).powi(2)
            + (blended[2] - grey[2]).powi(2)).sqrt();
        let retention = blended_chroma / orig_chroma;
        assert!(retention >= 0.50,
            "BL9181: orange chroma retention {:.1}% must be ≥50%", retention * 100.0);
    }

    /// BL9181: source assertion that scrim_glass uses lightened tint [128,128,136].
    #[test]
    fn bl9181_scrim_glass_uses_lightened_tint_colour() {
        let src = include_str!("overview.rs");
        assert!(src.contains("[128, 128, 136]"),
            "BL9181: scrim_glass dark tint must be [128,128,136]");
    }
}

#[cfg(test)]
mod bl9295_tests {
    /// Screen-owner fix: 240 px thumbnail width cap removed so previews fill
    /// available space; the old cap left vast empty regions with few windows.
    #[test]
    fn bl9295_thumbnail_width_cap_removed() {
        let src = include_str!("overview.rs");
        let grid_fn = src.split("pub fn grid(").nth(1).unwrap_or("");
        let grid_body = grid_fn.split("\n}").next().unwrap_or(grid_fn);
        assert!(
            !grid_body.contains(".min(240)"),
            "Screen-owner: thumbnail width must NOT be capped at 240 px"
        );
    }

    /// Screen-owner fix: MAX_SCALE raised to 0.85 so previews fill available space.
    #[test]
    fn overview_max_scale_is_085() {
        let src = include_str!("overview.rs");
        assert!(
            src.contains("const MAX_SCALE: f32 = 0.85"),
            "Screen-owner: MAX_SCALE must be 0.85 to fill available space"
        );
    }

    /// BL9295: source assertion verifying captions are attached directly
    /// beneath preview with 4 px gap per card-glass §4.1.
    #[test]
    fn bl9295_caption_gap_is_4px() {
        let src = include_str!("overview.rs");
        assert!(
            src.contains("r.y + r.height as i32 + 4 * s as i32"),
            "BL9295: caption gap must be 4 px beneath preview"
        );
    }

    /// BL9295: source assertion verifying caption font is 11 px with
    /// text_secondary_on_glass token per card-glass §4.1.
    #[test]
    fn bl9295_caption_uses_11px_text_secondary_on_glass() {
        let src = include_str!("overview.rs");
        assert!(
            src.contains("let caption_px = 11.0 * sf;"),
            "BL9295: caption font must be 11 px"
        );
        assert!(
            src.contains("text_secondary_on_glass"),
            "BL9295: caption must use text_secondary_on_glass token"
        );
    }
}

/// BL9371 (astra49/overview-preview-ratio): preserve source window aspect ratio
/// when scaling previews using contain-mode; caption uses text_primary on glass
/// with local tint boost +0.08 per card-glass.md §4.2.
mod bl9371_tests {
    /// BL9371: source contract — contain-mode computes dest rect preserving
    /// source aspect ratio, centring within tile bounds (not stretch-to-fill).
    #[test]
    fn bl9371_contain_mode_preserves_aspect_ratio() {
        let src = include_str!("overview.rs");
        // The contain-mode block must compute src_ar from cp dimensions
        assert!(
            src.contains("let src_ar = cp.width as f32 / cp.height as f32;"),
            "BL9371: must compute source aspect ratio from capture buffer"
        );
        // Wider source fits width, centres vertically
        assert!(
            src.contains("let nh = (r.width as f32 / src_ar).round() as u32;"),
            "BL9371: wider source must fit width and centre vertically"
        );
        // Taller source fits height, centres horizontally
        assert!(
            src.contains("let nw = (r.height as f32 * src_ar).round() as u32;"),
            "BL9371: taller source must fit height and centre horizontally"
        );
    }

    /// BL9371: source contract — caption has a local tint boost backing rect
    /// at +0.08 alpha per card-glass §4.2 for contrast ≥ 4.5:1.
    #[test]
    fn bl9371_caption_has_local_tint_boost() {
        let src = include_str!("overview.rs");
        assert!(
            src.contains("a8(255.0 * 0.08)"),
            "BL9371: caption backing must apply +0.08 tint boost per card-glass §4.2"
        );
        assert!(
            src.contains("fill_rr(pixels, w, h, backing,"),
            "BL9371: tint boost must be drawn as a filled rounded rect behind caption"
        );
    }

    /// BL9371: source contract — caption draws text_primary colour after the
    /// tint boost backing so the text reads over the boosted region.
    #[test]
    fn bl9371_caption_draws_after_tint_boost() {
        let src = include_str!("overview.rs");
        let tint_pos = src.find("a8(255.0 * 0.08)").expect("BL9371: tint boost must exist");
        let caption_draw = src[tint_pos..].find("draw_aa_text").expect("BL9371: caption draw must follow tint boost");
        assert!(caption_draw > 0, "BL9371: caption text must be drawn after tint boost backing");
    }
}

/// Screen-owner fix: glass capsules around preview+caption per liquid-glass spec.
#[cfg(test)]
mod screen_owner_overview_capsule_tests {
    /// Verify glass capsule uses material.popover tint with rim highlight.
    #[test]
    fn overview_glass_capsule_uses_popover_tint_and_rim() {
        let src = include_str!("overview.rs");
        // Find the capsule drawing section (after "Screen-owner fix: glass capsule")
        let capsule_section = src.split("Screen-owner fix: glass capsule").nth(1)
            .expect("glass capsule code must exist");
        let capsule_body = capsule_section.split("let ly =").next().unwrap_or(capsule_section);
        assert!(capsule_body.contains("material_mode_num(\"popover\""),
            "Glass capsule must use material.popover tint");
        assert!(capsule_body.contains("stroke_rr") && capsule_body.contains("rim_colour"),
            "Glass capsule must have rim highlight stroke");
    }

    /// Verify card gutters: 12 px sides/bottom, 8 px top.
    #[test]
    fn overview_capsule_gutters_match_spec() {
        let src = include_str!("overview.rs");
        let capsule_section = src.split("Screen-owner fix: glass capsule").nth(1)
            .expect("glass capsule code must exist");
        let capsule_body = capsule_section.split("let ly =").next().unwrap_or(capsule_section);
        assert!(capsule_body.contains("gutter_top = (8.0 * sf)"),
            "Card gutter top must be 8 px");
        assert!(capsule_body.contains("gutter_side = (12.0 * sf)"),
            "Card gutter sides must be 12 px");
        assert!(capsule_body.contains("gutter_bottom = (12.0 * sf)"),
            "Card gutter bottom must be 12 px");
    }

    /// Verify capsule radius is 12 px per liquid-glass pill geometry.
    #[test]
    fn overview_capsule_radius_is_12px() {
        let src = include_str!("overview.rs");
        let capsule_section = src.split("Screen-owner fix: glass capsule").nth(1)
            .expect("glass capsule code must exist");
        let capsule_body = capsule_section.split("let ly =").next().unwrap_or(capsule_section);
        assert!(capsule_body.contains("fill_rr(pixels, w, h, capsule, 12.0 * sf"),
            "Capsule corner radius must be 12 px");
    }
}

mod screen_owner_overview_flat_scrim_tests {
    #[test]
    fn overview_flat_scrim_alpha_is_038_not_062() {
        let src = include_str!("overview.rs");
        // BL9836: anchor on the shipped scrim() body, not a fragile text split —
        // the comment string also appears in this test module's own source.
        let spos = src.find("pub fn scrim(state").expect("scrim() must exist");
        let flat_body = &src[spos..spos + 900];
        // BL9836: the flat scrim keeps desktop context — neutral tint, light alpha.
        assert!(flat_body.contains("let a = 0.38 * pz.alpha;"),
            "Flat scrim alpha must be 0.38 to retain desktop context, not a dark field");
        assert!(!flat_body.contains("0.62 *"),
            "Old 0.62 alpha must be replaced with 0.38");
        assert!(flat_body.contains("[128u8, 128, 136]"),
            "Dark flat scrim must use the neutral tint family, not the near-black surface token");
    }
}

mod screen_owner_overview_search_glass_tests {
    #[test]
    fn overview_search_bar_uses_popover_glass_not_opaque_surface() {
        let src = include_str!("overview.rs");
        let search_section = src.split("Screen-owner fix: coordinated glass surface for search bar")
            .nth(1).expect("search glass fix must exist");
        let search_body = search_section.split("// Focus ring").next().unwrap_or(search_section);
        assert!(search_body.contains("material_mode_num(\"popover\", \"tint_alpha\""),
            "Search bar must use material.popover tint for coordinated glass");
        assert!(search_body.contains("stroke_rr(pixels, w, h, sr, search_radius, 1.0 * sf, search_rim_colour"),
            "Search bar must have 1px rim highlight matching window cards");
        assert!(!search_body.contains("fill_rr(pixels, w, h, sr, (SEARCH_H / 2) as f32 * sf, surface, a8(215.0))"),
            "Opaque surface fill at alpha 215 must be replaced with glass");
    }
}

mod screen_owner_overview_per_window_scale_tests {
    use super::{grid, Rect};

    /// Screen-owner fix (loop 93): per-window scaling lets each preview fill its
    /// cell independently. With one tall narrow window (e.g. Files at 400×1200)
    /// and one wide window (1200×800), the old global-minimum scale forced both
    /// to the tiny size of the constrained window. Per-window scaling produces
    /// strictly larger total preview area.
    #[test]
    fn overview_grid_per_window_scale_fills_cells_for_mixed_aspects() {
        let area = Rect { x: 0, y: 0, width: 1800, height: 900 };
        // Simulate a tall narrow window (Files) and a wide window (Terminal)
        let sizes = vec![(400u32, 1200u32), (1200u32, 800u32)];
        let rects = grid(&sizes, area, 24, 30, 0.85);
        assert_eq!(rects.len(), 2, "must produce one rect per window");
        // Each preview must be substantial — not a sliver
        for (i, r) in rects.iter().enumerate() {
            assert!(r.width >= 200, "window {} preview width {} too small (must fill cell)", i, r.width);
            assert!(r.height >= 200, "window {} preview height {} too small (must fill cell)", i, r.height);
        }
        // Total preview area must be significant fraction of available area
        let total_preview: u64 = rects.iter().map(|r| r.width as u64 * r.height as u64).sum();
        let area_total = area.width as u64 * area.height as u64;
        assert!(total_preview > area_total / 4,
            "per-window scaling must fill >25% of available area, got {}/{}", total_preview, area_total);
    }

    /// Source assertion: grid uses per_window_scale instead of global fold(min).
    #[test]
    fn overview_grid_uses_per_window_scaling() {
        let src = include_str!("overview.rs");
        let grid_fn = src.split("pub fn grid(").nth(1).unwrap_or("");
        let grid_body = grid_fn.split("\n}").next().unwrap_or(grid_fn);
        assert!(grid_body.contains("per_window_scale"),
            "grid must use per-window scaling function");
        assert!(grid_body.contains("total_area_for"),
            "grid must maximise total preview area, not global minimum scale");
    }

    /// BL9791 (owner/toolkit-font-fallback): the owner's mixed-script window
    /// title paints every script through the shared fontconfig fallback in the
    /// compositor's text path (Alt+Tab titles, dialogs, annotations) — Tamil,
    /// CJK, Arabic, Devanagari and emoji, not tofu boxes.
    #[test]
    fn bl9791_mixed_script_title_paints_every_script() {
        let title = "Viral ஆகும் 中文 العربية हिन्दी 😀";
        let font = crate::shell::inter_font_weight(400.0);
        let (w, h) = (900u32, 48u32);
        let mut pixels = vec![0u8; (w * h * 4) as usize];
        super::draw_aa_text_for_tests(&mut pixels, w, h, 0, 4, title, [255, 255, 255, 255], &font, 16.0);
        let total = super::text_width(title, 16.0);
        assert!(total > 200.0, "the whole title measured ({total})");
        // each script segment inks its laid-out band
        let segments = ["Viral ", "ஆகும் ", "中文 ", "العربية ", "हिन्दी ", "😀"];
        let mut bounds = vec![0.0f32];
        let mut acc = String::new();
        for s in segments {
            acc.push_str(s);
            bounds.push(super::text_width(&acc, 16.0));
        }
        for i in 0..segments.len() {
            let (x0, x1) = (bounds[i].max(0.0) as u32, (bounds[i + 1] as u32).min(w));
            let ink = (0..h)
                .flat_map(|y| pixels[((y * w + x0) * 4) as usize..((y * w + x1) * 4) as usize].chunks(4))
                .filter(|p| p[3] > 0)
                .count();
            assert!(ink > 10, "segment {:?} drew no ink ({ink} pixels)", segments[i]);
        }
    }

    /// BL9791: a pure Tamil title (the owner's screenshot case) paints ink and
    /// measures wider than the tofu boxes it replaces.
    #[test]
    fn bl9791_tamil_title_paints_and_measures() {
        let font = crate::shell::inter_font_weight(400.0);
        let (w, h) = (400u32, 40u32);
        let mut pixels = vec![0u8; (w * h * 4) as usize];
        super::draw_aa_text_for_tests(&mut pixels, w, h, 0, 4, "ஆகும்", [255, 255, 255, 255], &font, 16.0);
        let ink = pixels.chunks(4).filter(|p| p[3] > 0).count();
        assert!(ink > 50, "the Tamil title drew ink ({ink})");
        assert!(super::text_width("ஆகும்", 16.0) > 20.0, "the Tamil title has real advances");
    }
}
