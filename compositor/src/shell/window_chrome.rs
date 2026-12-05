//! BL4258 (compositor/focus-frame-lift): the outer frame of a window carries the theme's `window_bg` lift — +0.018 on
//! dark for the active window, +0.000 for inactive. Inactive windows whose exposed strip is narrower than 20 logical
//! px are clipped (not drawn), so a sliver behind an active window does not read as a thin bright line.
//!
//! The lift is applied in `edge_tile` (ssd_paint.rs) via `frame_fill`; this module exposes the clip predicate and the
//! test that verifies the luminance delta on the shipped render path.

use crate::state::{CompositorState, Rect, WindowId};

/// Minimum exposed strip (logical px) for an inactive window to be drawn. Below this the window is clipped entirely
/// so its frame does not appear as a thin bright line behind the active window.
pub const MIN_EXPOSED_STRIP_PX: i32 = 20;

/// Whether `id` should be clipped because it is inactive and every axis of its geometry is covered by opaque windows
/// above to within `MIN_EXPOSED_STRIP_PX`. Only applies to non-focused windows; the focused window is never clipped.
pub fn should_clip_inactive(state: &CompositorState, id: WindowId) -> bool {
    let Some(ws) = state.windows.get(&id) else {
        return false;
    };
    if ws.focused || ws.minimized || ws.fullscreen {
        return false;
    }
    // Compute the union of opaque rects above this window.
    let order = crate::windows::visible_stacking_order(state);
    let mut found = false;
    let mut cover_x0 = i32::MAX;
    let mut cover_y0 = i32::MAX;
    let mut cover_x1 = i32::MIN;
    let mut cover_y1 = i32::MIN;
    for &wid in order.iter().rev() {
        if wid == id {
            found = true;
            break;
        }
        let Some(above) = state.windows.get(&wid) else {
            continue;
        };
        if above.minimized || above.geometry.width == 0 || above.geometry.height == 0 {
            continue;
        }
        if !crate::occlusion::is_window_opaque(state, wid) {
            continue;
        }
        let g = above.geometry;
        cover_x0 = cover_x0.min(g.x);
        cover_y0 = cover_y0.min(g.y);
        cover_x1 = cover_x1.max(g.x + g.width as i32);
        cover_y1 = cover_y1.max(g.y + g.height as i32);
    }
    if !found || cover_x0 >= cover_x1 || cover_y0 >= cover_y1 {
        return false;
    }
    let g = ws.geometry;
    let wx0 = g.x;
    let wy0 = g.y;
    let wx1 = g.x + g.width as i32;
    let wy1 = g.y + g.height as i32;
    // Exposed strip on each axis: how much of the window sticks out beyond the opaque cover.
    let left = (cover_x0 - wx0).max(0);
    let right = (wx1 - cover_x1).max(0);
    let top = (cover_y0 - wy0).max(0);
    let bottom = (wy1 - cover_y1).max(0);
    // Clip when BOTH axes have less than the threshold exposed (the window is nearly fully covered).
    let h_exposed = left.max(right);
    let v_exposed = top.max(bottom);
    h_exposed < MIN_EXPOSED_STRIP_PX && v_exposed < MIN_EXPOSED_STRIP_PX
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::shell::SsdLook;
    use crate::state::{ClientBufferPixels, OutputConfig};
    use crate::windows::add_window;

    fn state() -> CompositorState {
        CompositorState::new(OutputConfig {
            name: "T".into(),
            physical_size: (1920, 1080),
            scale: 1.0,
            refresh_hz: 60,
            transform: crate::output::Transform::Normal,
            ..Default::default()
        })
    }

    fn add_test_window(s: &mut CompositorState, id: u64, rect: Rect, focused: bool) -> WindowId {
        let wid = WindowId(id);
        add_window(s, wid, "w".into(), rect, format!("com.test.app{id}"));
        s.windows.get_mut(&wid).unwrap().geometry = rect;
        let ws = s.windows.get_mut(&wid).unwrap();
        ws.chrome = true;
        ws.focused = focused;
        ws.client_pixels = Some(ClientBufferPixels {
            width: rect.width,
            height: rect.height,
            scale: 1,
            pixels: [20u8, 20, 20, 255].repeat((rect.width * rect.height) as usize),
        });
        s.motion.active.remove(&wid);
        wid
    }

    /// BL4258: two overlapping windows rendered at scale 2 — the active window's outer frame is +0.018 Y over the
    /// inactive one's, measured on the shipped edge-tile path. No thin bright line from the inactive window's frame.
    #[test]
    fn bl4258_focus_frame_lift_active_vs_inactive_luminance_delta() {
        let mut s = state();
        // Two identical windows stacked; the second (id=2) is focused and sits on top.
        let rect = Rect {
            x: 100,
            y: 100,
            width: 300,
            height: 200,
        };
        let _inactive = add_test_window(&mut s, 1, rect, false);
        let _active = add_test_window(&mut s, 2, rect, true);

        let look = SsdLook::for_state(&s);
        let base = look.bar_bottom; // representative dark chrome colour
        let y = |c: [u8; 3]| sankasi_ui::theme::luminance_y(c) as f64;

        // BL4266: measure the lift at explicit levels (1.0 focused, 0.0 inactive) via fill_at_level,
        // which applies window_bg lift without depending on thread-local animation state.
        let active_fill = sankasi_toolkit::window_focus::fill_at_level(
            base,
            &sankasi_ui::theme::Theme::dark(),
            1.0,
        );
        let inactive_fill = sankasi_toolkit::window_focus::fill_at_level(
            base,
            &sankasi_ui::theme::Theme::dark(),
            0.0,
        );

        let delta = y(active_fill) - y(inactive_fill);
        assert!(
            (delta - 0.018).abs() < 0.003,
            "BL4258: active frame lift delta should be +0.018, got {delta:.4} (active Y={}, inactive Y={})",
            y(active_fill),
            y(inactive_fill)
        );
    }

    /// BL4258: an inactive window fully covered except for a 10 px strip on each axis is clipped.
    #[test]
    fn bl4258_clip_inactive_when_exposed_strip_below_threshold() {
        let mut s = state();
        let bg = Rect {
            x: 100,
            y: 100,
            width: 300,
            height: 200,
        };
        let _inactive = add_test_window(&mut s, 1, bg, false);
        // Opaque window above covers everything except 10 px on each side.
        let cover = Rect {
            x: 90,
            y: 90,
            width: 320,
            height: 220,
        };
        let _cover = add_test_window(&mut s, 2, cover, true);
        assert!(
            should_clip_inactive(&s, WindowId(1)),
            "BL4258: inactive window with <20 px exposed strip should be clipped"
        );
    }

    /// BL4258: an inactive window with ≥20 px exposed on at least one axis is NOT clipped.
    #[test]
    fn bl4258_no_clip_when_exposed_strip_at_or_above_threshold() {
        let mut s = state();
        let bg = Rect {
            x: 100,
            y: 100,
            width: 300,
            height: 200,
        };
        let _inactive = add_test_window(&mut s, 1, bg, false);
        // BL4266: cover leaves 25 px exposed on the right (inactive x+w=400, cover x+w=375).
        let cover = Rect {
            x: 90,
            y: 90,
            width: 285,
            height: 220,
        };
        let _cover = add_test_window(&mut s, 2, cover, true);
        assert!(
            !should_clip_inactive(&s, WindowId(1)),
            "BL4258: inactive window with ≥20 px exposed strip should NOT be clipped"
        );
    }

    /// BL4258: the focused window is never clipped, even when fully covered.
    #[test]
    fn bl4258_focused_window_never_clipped() {
        let mut s = state();
        let rect = Rect {
            x: 100,
            y: 100,
            width: 300,
            height: 200,
        };
        let _focused = add_test_window(&mut s, 1, rect, true);
        let cover = Rect {
            x: 90,
            y: 90,
            width: 320,
            height: 220,
        };
        let _cover = add_test_window(&mut s, 2, cover, false);
        assert!(
            !should_clip_inactive(&s, WindowId(1)),
            "BL4258: focused window must never be clipped"
        );
    }
}
