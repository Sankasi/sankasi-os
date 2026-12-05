//! OR3: Occlusion culling and no-damage idle.
//!
//! Implements the Orbit design §4.4 requirements:
//! - A fully occluded surface is not sampled; its client is told it is occluded and may throttle.
//! - A frame with no damage and no display event produces no present at all. Idle is genuinely idle.
//!
//! The occlusion test walks the stacking order front-to-back, accumulating opaque coverage.
//! Each window is checked against the accumulated opaque region before drawing; if fully covered,
//! it is skipped entirely (no blit, no shadow, no SSD). This is the single largest GPU power
//! lever on a desktop with stacked windows.

use crate::state::{CompositorState, Rect, WindowId};
use crate::windows;

/// Whether a window's client buffer is treated as opaque for occlusion purposes.
///
/// A window is opaque when it has no alpha channel, no rounded corners that expose
/// background, and no translucency effect. Fullscreen windows are always opaque.
pub fn is_window_opaque(state: &CompositorState, id: WindowId) -> bool {
    let Some(ws) = state.windows.get(&id) else {
        return false;
    };
    if crate::window_opacity::for_window(state, id) < 1.0 { return false; }
    if !crate::window_opacity::client_is_opaque(ws) { return false; }
    // Fullscreen windows cover everything beneath them.
    if ws.fullscreen {
        return true;
    }
    // Minimized windows are invisible but don't occlude.
    if ws.minimized {
        return false;
    }
    // Windows with server-side chrome are opaque: the SSD fills corners and edges,
    // so the bounding box is fully covered even with rounded corners.
    if ws.chrome {
        return true;
    }
    // A window without chrome is opaque only if it has no rounded corners.
    if ws.ssd_radius == 0 {
        return true;
    }
    false
}

/// Compute which windows are fully occluded by opaque windows above them in stacking order.
///
/// Returns a set of `WindowId`s that should be skipped during composition because they are
/// entirely hidden behind opaque surfaces. The algorithm walks the stacking order from front
/// to back (topmost first), maintaining an accumulated opaque region. Each window is tested
/// against this region before being added to it.
///
/// This is O(n²) in the number of visible windows, which is acceptable for typical desktop
/// workloads (< 50 windows). A production implementation would use a spatial index, but the
/// simple approach is correct and fast enough for the current scale.
pub fn compute_occluded(state: &CompositorState) -> Vec<WindowId> {
    let order = windows::visible_stacking_order(state);
    if order.is_empty() {
        return Vec::new();
    }

    // Walk front-to-back (reverse of stacking_order which is back-to-front).
    let mut opaque_rects: Vec<Rect> = Vec::with_capacity(order.len());
    let mut occluded: Vec<WindowId> = Vec::new();

    for &id in order.iter().rev() {
        let Some(ws) = state.windows.get(&id) else {
            continue;
        };
        if ws.minimized {
            continue;
        }

        let geom = ws.geometry;
        if geom.width == 0 || geom.height == 0 {
            continue;
        }

        // Check if this window is fully covered by accumulated opaque rects.
        if is_fully_covered(geom, &opaque_rects) {
            occluded.push(id);
        }

        // If this window is opaque, add it to the coverage set.
        if is_window_opaque(state, id) {
            opaque_rects.push(geom);
        }
    }

    occluded
}

/// Windows whose buffers are not sampled by the desktop or a live preview.
/// Keep desktop culling separate from frame-callback eligibility.
pub fn compute_callback_occluded(state: &CompositorState) -> Vec<WindowId> {
    let mut occluded = compute_occluded(state);
    let Some(switcher) = state.switcher.as_ref().filter(|s| !s.order.is_empty()) else {
        return occluded;
    };
    if crate::session::idle_lock::is_locked(state) {
        return occluded;
    }
    let mut previews = std::collections::HashSet::new();
    let mut include = |(width, height): (u32, u32)| {
        if width == 0 || height == 0 { return; }
        let (_, cards, first) = crate::shell::switcher::layout_state(state, switcher, width, height);
        previews.extend(switcher.order[first..first + cards.len()].iter().copied());
    };
    if state.outputs.is_empty() {
        include(state.output.logical_size());
    } else {
        for (index, output) in state.outputs.iter().enumerate() {
            if output.active && !state.output_is_mirrored(index) {
                include(output.config.logical_size());
            }
        }
    }
    // Their desktop surfaces remain culled, but these buffers are sampled by
    // visible thumbnails. Only the rendered cards can drive another client frame.
    occluded.retain(|id| !previews.contains(id));
    occluded
}

/// Check whether a rectangle is fully covered by a set of opaque rectangles.
///
/// Uses a simple clipping approach: start with the target rect and subtract each opaque
/// rect. If nothing remains, the target is fully occluded. This is exact for axis-aligned
/// rectangles and handles overlapping occluders correctly.
fn is_fully_covered(target: Rect, opaque_rects: &[Rect]) -> bool {
    if opaque_rects.is_empty() {
        return false;
    }

    // Clip the target against each opaque rect. We track remaining uncovered sub-rects.
    // Start with the target itself.
    let mut remaining: Vec<Rect> = vec![target];

    for &occ in opaque_rects {
        if remaining.is_empty() {
            return true;
        }
        let mut next: Vec<Rect> = Vec::with_capacity(remaining.len() * 4);
        for r in &remaining {
            subtract_rect(*r, occ, &mut next);
        }
        remaining = next;
    }

    remaining.is_empty()
}

/// Subtract `clip` from `src`, pushing any remaining uncovered sub-rectangles into `out`.
///
/// If `clip` does not intersect `src`, `src` is pushed unchanged. Otherwise, up to four
/// sub-rectangles are produced (the parts of `src` above, below, left of, and right of `clip`).
fn subtract_rect(src: Rect, clip: Rect, out: &mut Vec<Rect>) {
    // No intersection: src is unchanged.
    let ix = src.x.max(clip.x);
    let iy = src.y.max(clip.y);
    let ix2 = (src.x + src.width as i32).min(clip.x + clip.width as i32);
    let iy2 = (src.y + src.height as i32).min(clip.y + clip.height as i32);
    if ix >= ix2 || iy >= iy2 {
        out.push(src);
        return;
    }

    // Left strip
    if src.x < ix {
        out.push(Rect {
            x: src.x,
            y: src.y,
            width: (ix - src.x) as u32,
            height: src.height,
        });
    }
    // Right strip
    let src_right = src.x + src.width as i32;
    if src_right > ix2 {
        out.push(Rect {
            x: ix2,
            y: src.y,
            width: (src_right - ix2) as u32,
            height: src.height,
        });
    }
    // Top strip (only the part horizontally overlapping clip)
    if src.y < iy {
        out.push(Rect {
            x: ix,
            y: src.y,
            width: (ix2 - ix) as u32,
            height: (iy - src.y) as u32,
        });
    }
    // Bottom strip (only the part horizontally overlapping clip)
    let src_bottom = src.y + src.height as i32;
    if src_bottom > iy2 {
        out.push(Rect {
            x: ix,
            y: iy2,
            width: (ix2 - ix) as u32,
            height: (src_bottom - iy2) as u32,
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::state::{CompositorState, OutputConfig};
    use crate::windows;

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

    fn add_test_window(
        state: &mut CompositorState,
        id: u64,
        x: i32,
        y: i32,
        w: u32,
        h: u32,
    ) -> WindowId {
        let wid = WindowId(id);
        windows::add_window(
            state,
            wid,
            format!("win{}", id),
            Rect {
                x,
                y,
                width: w,
                height: h,
            },
            String::new(),
        );
        // add_window now centers windows; override to honour the caller's rect.
        state.windows.get_mut(&wid).unwrap().geometry = Rect {
            x,
            y,
            width: w,
            height: h,
        };
        wid
    }

    #[test]
    fn no_windows_means_no_occlusion() {
        let state = CompositorState::new(test_output());
        assert!(compute_occluded(&state).is_empty());
    }

    #[test]
    fn single_window_is_not_occluded() {
        let mut state = CompositorState::new(test_output());
        add_test_window(&mut state, 1, 0, 0, 800, 600);
        assert!(compute_occluded(&state).is_empty());
    }

    #[test]
    fn fully_covered_window_is_occluded() {
        let mut state = CompositorState::new(test_output());
        // Back window (smaller)
        let a = add_test_window(&mut state, 1, 100, 100, 200, 200);
        // Front window (larger, covers a completely)
        let b = add_test_window(&mut state, 2, 50, 50, 400, 400);

        let occ = compute_occluded(&state);
        assert!(occ.contains(&a), "back window should be occluded");
        assert!(!occ.contains(&b), "front window should not be occluded");
    }

    #[test]
    fn partially_covered_window_is_not_occluded() {
        let mut state = CompositorState::new(test_output());
        let a = add_test_window(&mut state, 1, 0, 0, 400, 400);
        // Overlaps only the top-left quadrant
        add_test_window(&mut state, 2, 0, 0, 200, 200);

        let occ = compute_occluded(&state);
        assert!(
            !occ.contains(&a),
            "partially covered window should not be occluded"
        );
    }

    #[test]
    fn two_adjacent_occluders_fully_cover_target() {
        let mut state = CompositorState::new(test_output());
        // Target window
        let t = add_test_window(&mut state, 1, 0, 0, 400, 200);
        // Left occluder covers left half
        add_test_window(&mut state, 2, 0, 0, 200, 200);
        // Right occluder covers right half
        add_test_window(&mut state, 3, 200, 0, 200, 200);

        let occ = compute_occluded(&state);
        assert!(
            occ.contains(&t),
            "window covered by two adjacent occluders should be occluded"
        );
    }

    #[test]
    fn minimized_window_does_not_occlude() {
        let mut state = CompositorState::new(test_output());
        let a = add_test_window(&mut state, 1, 0, 0, 400, 400);
        // Minimized window on top — should not occlude a
        let b = add_test_window(&mut state, 2, 0, 0, 800, 800);
        state.windows.get_mut(&b).unwrap().minimized = true;

        let occ = compute_occluded(&state);
        assert!(
            !occ.contains(&a),
            "minimized window should not occlude anything"
        );
    }

    #[test]
    fn fullscreen_window_occludes_everything_below() {
        let mut state = CompositorState::new(test_output());
        let a = add_test_window(&mut state, 1, 0, 0, 400, 400);
        // Fullscreen window on top
        let b = add_test_window(&mut state, 2, 0, 0, 1920, 1080);
        state.windows.get_mut(&b).unwrap().fullscreen = true;

        let occ = compute_occluded(&state);
        assert!(
            occ.contains(&a),
            "fullscreen should occlude everything below"
        );
    }

    #[test]
    fn non_overlapping_windows_are_not_occluded() {
        let mut state = CompositorState::new(test_output());
        add_test_window(&mut state, 1, 0, 0, 400, 400);
        add_test_window(&mut state, 2, 500, 500, 400, 400);

        let occ = compute_occluded(&state);
        assert!(
            occ.is_empty(),
            "non-overlapping windows should not be occluded"
        );
    }

    #[test]
    fn subtract_rect_no_overlap_preserves_source() {
        let src = Rect {
            x: 0,
            y: 0,
            width: 100,
            height: 100,
        };
        let clip = Rect {
            x: 200,
            y: 200,
            width: 50,
            height: 50,
        };
        let mut out = Vec::new();
        subtract_rect(src, clip, &mut out);
        assert_eq!(out.len(), 1);
        assert_eq!(out[0], src);
    }

    #[test]
    fn subtract_rect_full_overlap_removes_source() {
        let src = Rect {
            x: 10,
            y: 10,
            width: 50,
            height: 50,
        };
        let clip = Rect {
            x: 0,
            y: 0,
            width: 100,
            height: 100,
        };
        let mut out = Vec::new();
        subtract_rect(src, clip, &mut out);
        assert!(out.is_empty(), "full overlap should remove source entirely");
    }

    #[test]
    fn subtract_rect_partial_overlap_produces_sub_rects() {
        let src = Rect {
            x: 0,
            y: 0,
            width: 100,
            height: 100,
        };
        // Clip removes the center
        let clip = Rect {
            x: 25,
            y: 25,
            width: 50,
            height: 50,
        };
        let mut out = Vec::new();
        subtract_rect(src, clip, &mut out);
        // Should produce 4 strips (left, right, top-center, bottom-center)
        assert_eq!(out.len(), 4);
        // Total area of sub-rects should equal src area minus clip intersection
        let total: u64 = out.iter().map(|r| r.width as u64 * r.height as u64).sum();
        assert_eq!(total, 100 * 100 - 50 * 50);
    }

    #[test]
    fn is_window_opaque_chrome_no_radius() {
        let mut state = CompositorState::new(test_output());
        let id = add_test_window(&mut state, 1, 0, 0, 400, 400);
        // add_window creates chrome=true, ssd_radius=0 by default
        assert!(is_window_opaque(&state, id));
    }

    #[test]
    fn is_window_opaque_non_chrome_with_radius_is_not_opaque() {
        let mut state = CompositorState::new(test_output());
        let id = add_test_window(&mut state, 1, 0, 0, 400, 400);
        // Non-chrome window with rounded corners is not opaque (no SSD fill).
        state.windows.get_mut(&id).unwrap().chrome = false;
        state.windows.get_mut(&id).unwrap().ssd_radius = 8;
        assert!(!is_window_opaque(&state, id));
    }

    /// OR3: a fully covered surface must not receive frame callbacks because its
    /// buffer is never sampled. This test verifies that compute_occluded returns
    /// exactly the back window when it is entirely behind an opaque front window,
    /// so send_frame_callbacks can skip it. Without this guarantee the client
    /// would draw a buffer that is never presented, wasting GPU work and power.
    #[test]
    fn occluded_window_excluded_from_frame_callback_set() {
        let mut state = CompositorState::new(test_output());
        let back = add_test_window(&mut state, 1, 100, 100, 200, 200);
        let _front = add_test_window(&mut state, 2, 50, 50, 400, 400);
        let occluded = compute_occluded(&state);
        assert!(
            occluded.contains(&back),
            "fully covered window must be in the occluded set"
        );
        assert_eq!(
            occluded.len(),
            1,
            "only the fully covered window should be occluded"
        );
    }
}

/// D09: check whether a window's shadow region is fully covered by opaque windows above it.
/// The shadow extends beyond the window geometry by up to 48 logical pixels on each side
/// (the maximum blur reach across all themes at scale 1). When fully covered, draw_shadow
/// can be skipped entirely, saving significant CPU time during full-frame composition at 4K.
#[allow(clippy::items_after_test_module)]
pub fn is_shadow_occluded(geom: Rect, opaque_rects: &[Rect], scale: u32) -> bool {
    if opaque_rects.is_empty() {
        return false;
    }
    // Conservative shadow extent: 48 logical pixels covers the largest blur * 1.5 reach
    // across all themes. At scale 2 this is 96 physical pixels, still well within the
    // shadow mask's computed bounds.
    let margin = 48 * scale.max(1) as i32;
    let shadow_rect = Rect {
        x: geom.x - margin,
        y: geom.y - margin,
        width: geom.width + 2 * margin as u32,
        height: geom.height + 2 * margin as u32,
    };
    is_fully_covered(shadow_rect, opaque_rects)
}

/// BL2146: for every visible window, the opaque window rectangles ABOVE it in the stacking order. A window's shadow is hidden only by
/// what is above it: the accumulated rectangles `compute_occluded_with_opaque` returns end up holding every window, including the ones
/// below, which made a floating window over a larger one look "fully covered" and lose its shadow altogether.
pub fn opaque_above_map(state: &CompositorState) -> std::collections::HashMap<WindowId, Vec<Rect>> {
    let order = windows::visible_stacking_order(state);
    let mut above: Vec<Rect> = Vec::with_capacity(order.len());
    let mut map = std::collections::HashMap::with_capacity(order.len());
    for &id in order.iter().rev() {
        let Some(ws) = state.windows.get(&id) else { continue };
        if ws.minimized || ws.geometry.width == 0 || ws.geometry.height == 0 {
            continue;
        }
        map.insert(id, above.clone());
        if is_window_opaque(state, id) {
            above.push(ws.geometry);
        }
    }
    map
}

/// D09: compute the set of opaque rectangles accumulated front-to-back through the stacking
/// order, for use by draw_windows to skip shadow drawing on windows whose shadow region is
/// fully covered. Returns (occluded_window_ids, opaque_rects).
#[allow(clippy::items_after_test_module)]
pub fn compute_occluded_with_opaque(state: &CompositorState) -> (Vec<WindowId>, Vec<Rect>) {
    let order = windows::visible_stacking_order(state);
    if order.is_empty() {
        return (Vec::new(), Vec::new());
    }

    let mut opaque_rects: Vec<Rect> = Vec::with_capacity(order.len());
    let mut occluded: Vec<WindowId> = Vec::new();

    for &id in order.iter().rev() {
        let Some(ws) = state.windows.get(&id) else {
            continue;
        };
        if ws.minimized {
            continue;
        }

        let geom = ws.geometry;
        if geom.width == 0 || geom.height == 0 {
            continue;
        }

        if is_fully_covered(geom, &opaque_rects) {
            occluded.push(id);
        }

        if is_window_opaque(state, id) {
            opaque_rects.push(geom);
        }
    }

    (occluded, opaque_rects)
}
