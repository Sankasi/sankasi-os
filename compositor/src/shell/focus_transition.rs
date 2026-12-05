//! BL4260 (low-screens-5of5.md §4): Focus transition cross-fade for shadow (e4↔e1),
//! frame lift (+0.018↔+0.000), and traffic-light saturation/opacity.
//!
//! The compositor's `shadow_focus_mix` already provides the eased 0→1 cross-fade
//! value with monotonic reversal handling via `focus_from`. This module exposes
//! the derived quantities that the spec requires to transition synchronously:
//!
//! - **Frame lift**: active window outer chrome gets +0.018 linear lift; inactive
//!   gets +0.000. Interpolated through the focus mix so the lift fades in/out
//!   over 140 ms std ease alongside the shadow.
//! - **Traffic-light saturation/opacity**: active traffic lights at full identity
//!   colours; inactive desaturated 40 % at opacity 0.6. The mix value drives
//!   both the desaturation amount and the opacity simultaneously so they stay
//!   synchronised with the shadow and lift transitions.
//!
//! Rapid reversals are handled monotonically: reversing an unfinished fade
//! samples the current displayed depth as the new `focus_from`, so the
//! transition continues smoothly without resetting or flashing.

use crate::state::WindowState;
// BL4268: re-export for callers that need the raw cross-fade value
// (e.g. ssd_paint.rs divider visibility, cache key hashing).
pub use crate::windows::motion::shadow_focus_mix;

/// The frame lift delta for a fully focused window, in linear-light luminance.
/// Per low-screens-5of5.md §4: active window outer chrome gets +0.018; inactive
/// gets +0.000. Content canvas stays at +0.000 regardless of focus state.
pub const FRAME_LIFT_FOCUSED: f64 = 0.018;

/// `c` lifted by `lift` in linear light (sRGB in, sRGB out): the one lift of the window's chrome (the title bar's gradient stops in `paint_bar`, and what the
/// title-bar tests expect of a focused window: `lifted(tint, FRAME_LIFT_FOCUSED)`).
pub fn lifted(c: [u8; 3], lift: f64) -> [u8; 3] {
    if lift <= 0.0 {
        return c;
    }
    let to_lin = |v: u8| -> f64 {
        let s = v as f64 / 255.0;
        if s <= 0.04045 { s / 12.92 } else { ((s + 0.055) / 1.055).powf(2.4) }
    };
    let from_lin = |l: f64| -> u8 {
        let s = if l <= 0.0031308 { l * 12.92 } else { 1.055 * l.powf(1.0 / 2.4) - 0.055 };
        (s.clamp(0.0, 1.0) * 255.0).round() as u8
    };
    [0, 1, 2].map(|i| from_lin(to_lin(c[i]) + lift))
}

/// Traffic-light opacity for a fully inactive window. Active is 1.0.
/// Per low-screens-5of5.md §4: inactive traffic lights at opacity 0.6.
pub const TRAFFIC_LIGHT_INACTIVE_OPACITY: f64 = 0.6;

/// Traffic-light desaturation factor for a fully inactive window.
/// Per low-screens-5of5.md §4: inactive traffic lights desaturated 40 %.
/// This is the fraction of saturation *removed* (0.4 = 40 % desaturated).
pub const TRAFFIC_LIGHT_INACTIVE_DESAT: f64 = 0.4;

/// BL4260: the current frame lift for a window, interpolated through the focus
/// cross-fade. Returns 0.0 for a fully inactive window and `FRAME_LIFT_FOCUSED`
/// for a fully focused one; during a transition it eases between them using the
/// same std curve and monotonic reversal as the shadow.
///
/// The caller applies this as an additive linear-light lift to the outer chrome
/// surface fill *before* encoding back to sRGB. Content canvas is never lifted.
pub fn frame_lift(ws: &WindowState) -> f64 {
    shadow_focus_mix(ws) * FRAME_LIFT_FOCUSED
}

/// BL4260: the current traffic-light opacity for a window, interpolated through
/// the focus cross-fade. Returns `TRAFFIC_LIGHT_INACTIVE_OPACITY` for a fully
/// inactive window and 1.0 for a fully focused one.
///
/// During a transition the opacity eases between these endpoints using the same
/// std curve as the shadow and lift, so all three properties stay synchronised.
pub fn traffic_light_opacity(ws: &WindowState) -> f64 {
    let t = shadow_focus_mix(ws);
    TRAFFIC_LIGHT_INACTIVE_OPACITY + (1.0 - TRAFFIC_LIGHT_INACTIVE_OPACITY) * t
}

/// BL4260: the current traffic-light desaturation factor for a window. Returns
/// `TRAFFIC_LIGHT_INACTIVE_DESAT` (0.4) for a fully inactive window and 0.0 for
/// a fully focused one. During a transition it eases between these endpoints.
///
/// The caller multiplies the colour's saturation component by `(1.0 - desat)`
/// before compositing, so 0.4 means 60 % of original saturation remains.
pub fn traffic_light_desaturation(ws: &WindowState) -> f64 {
    let t = shadow_focus_mix(ws);
    TRAFFIC_LIGHT_INACTIVE_DESAT * (1.0 - t)
}

/// BL4260: whether a focus transition is currently animating (the frame loop
/// must keep drawing until this returns false). Delegates to the existing
/// `focus_progress` check: a transition is in flight when `focus_t` is set
/// and the elapsed time is less than `focus_ms`.
pub fn focus_animating(ws: &WindowState) -> bool {
    ws.focus_t.is_some_and(|t| {
        ws.focus_ms > 0
            && crate::windows::motion::now()
                .saturating_duration_since(t)
                .as_millis()
                < ws.focus_ms
    })
}

// ---------------------------------------------------------------------------
// BL4260 tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod bl4260_tests {
    use super::*;
    use crate::state::WindowState;
    use std::time::{Duration, Instant};

    /// Helper: create a minimal WindowState with focus fields configured.
    /// Uses struct literal (all fields pub) because WindowState::new() and
    /// new_test() are not visible from this module's test scope.
    fn make_ws(focused: bool, focus_ms: u128, focus_t: Option<Instant>, focus_from: Option<f64>) -> WindowState {
        use crate::state::{Rect, WindowId};
        WindowState {
            id: WindowId(0),
            title: String::new(),
            geometry: Rect { x: 0, y: 0, width: 100, height: 100 },
            focused,
            minimized: false,
            shadow_offset: (0, 0),
            ssd_radius: 0,
            maximized: false,
            fullscreen: false,
            always_on_top: false,
            chrome: true,
            app_id: String::new(),
            saved_geometry: None,
            next_configure_serial: 0,
            pending_configure: None,
            demands_attention: false,
            popups: Vec::new(),
            hovered_button: None,
            titlebar_pointer: false,
            hover_t: None,
            press_t: None,
            press_ms: 0,
            press_on: false,
            hover_ms: 0,
            hover_on: false,
            hover_from: None,
            tabs: Vec::new(),
            toolbar: Vec::new(),
            focus_t,
            app_opacity: 1.0,
            pressed_button: None,
            pin_toggled_at: None,
            pin_hover: None,
            pin_tip_off: false,
            pin_focused: false,
            drag_pointer_origin: None,
            drag_window_origin: None,
            snap_preview: None,
            unified_title: None,
            unified_row: None,
            titlebar: Default::default(),
            tiled: false,
            drag_start_output: None,
            bound: true,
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
            client_seq: 1,
            client_prev: 0,
            client_rows: None,
            client_released: false,
            client_dest: None,
            client_opaque: false,
            protection: crate::or10::Protection::default(),
            focus_ms,
            focus_from,
            placeholder_created_at: None,
            orphan_since: None,
            map_anim_start: None,
            map_anim_ms: 0,
            close_anim_start: None,
            close_anim_ms: 0,
            rule_opacity: 1.0,
        }
    }

    /// BL4260: frame_lift returns FRAME_LIFT_FOCUSED for a settled focused window.
    #[test]
    fn bl4260_frame_lift_focused_at_rest() {
        let ws = make_ws(true, 140, None, None);
        let lift = frame_lift(&ws);
        assert!(
            (lift - FRAME_LIFT_FOCUSED).abs() < 1e-9,
            "BL4260: settled focused window must have lift {}, got {}",
            FRAME_LIFT_FOCUSED, lift
        );
    }

    /// BL4260: frame_lift returns 0.0 for a settled inactive window.
    #[test]
    fn bl4260_frame_lift_inactive_at_rest() {
        let ws = make_ws(false, 140, None, None);
        let lift = frame_lift(&ws);
        assert!(
            lift.abs() < 1e-9,
            "BL4260: settled inactive window must have lift 0.0, got {}",
            lift
        );
    }

    /// BL4260: frame_lift interpolates during transition (not snapped to endpoint).
    #[test]
    fn bl4260_frame_lift_interpolates_during_transition() {
        // Window becoming focused, halfway through 140 ms transition.
        let now = Instant::now();
        let start = now - Duration::from_millis(70); // 70 ms into 140 ms = ~50%
        let ws = make_ws(true, 140, Some(start), Some(0.0));
        let lift = frame_lift(&ws);
        // At ~50% through std ease, the value should be between 0 and FRAME_LIFT_FOCUSED.
        assert!(
            lift > 0.0 && lift < FRAME_LIFT_FOCUSED,
            "BL4260: mid-transition lift must be between 0 and {}, got {}",
            FRAME_LIFT_FOCUSED, lift
        );
    }

    /// BL4260: traffic_light_opacity returns 1.0 for settled focused, 0.6 for settled inactive.
    #[test]
    fn bl4260_traffic_light_opacity_endpoints() {
        let focused = make_ws(true, 140, None, None);
        let inactive = make_ws(false, 140, None, None);
        let op_focused = traffic_light_opacity(&focused);
        let op_inactive = traffic_light_opacity(&inactive);
        assert!(
            (op_focused - 1.0).abs() < 1e-9,
            "BL4260: focused traffic light opacity must be 1.0, got {}",
            op_focused
        );
        assert!(
            (op_inactive - TRAFFIC_LIGHT_INACTIVE_OPACITY).abs() < 1e-9,
            "BL4260: inactive traffic light opacity must be {}, got {}",
            TRAFFIC_LIGHT_INACTIVE_OPACITY, op_inactive
        );
    }

    /// BL4260: traffic_light_desaturation returns 0.0 for settled focused, 0.4 for settled inactive.
    #[test]
    fn bl4260_traffic_light_desaturation_endpoints() {
        let focused = make_ws(true, 140, None, None);
        let inactive = make_ws(false, 140, None, None);
        let ds_focused = traffic_light_desaturation(&focused);
        let ds_inactive = traffic_light_desaturation(&inactive);
        assert!(
            ds_focused.abs() < 1e-9,
            "BL4260: focused traffic light desaturation must be 0.0, got {}",
            ds_focused
        );
        assert!(
            (ds_inactive - TRAFFIC_LIGHT_INACTIVE_DESAT).abs() < 1e-9,
            "BL4260: inactive traffic light desaturation must be {}, got {}",
            TRAFFIC_LIGHT_INACTIVE_DESAT, ds_inactive
        );
    }

    /// BL4260: rapid reversal is monotonic — focus_from preserves displayed depth.
    /// A window that was becoming focused (focus_from=0.3) and is now losing focus
    /// should start its unfocus transition from 0.3, not snap to 1.0.
    #[test]
    fn bl4260_rapid_reversal_is_monotonic() {
        // Window was becoming focused, reached mix=0.3, then lost focus.
        let now = Instant::now();
        let start = now - Duration::from_millis(10); // just started unfocusing
        let ws = make_ws(false, 140, Some(start), Some(0.3));
        let mix = shadow_focus_mix(&ws);
        // The mix should be close to 0.3 (the from value), not 0.0 or 1.0.
        // It's decreasing towards 0.0 but hasn't gotten there yet.
        assert!(
            mix > 0.0 && mix <= 0.35,
            "BL4260: rapid reversal must preserve displayed depth (from=0.3), got mix={}",
            mix
        );
    }

    /// BL4260: focus_animating returns true during transition, false at rest.
    #[test]
    fn bl4260_focus_animating_state() {
        let now = Instant::now();
        let animating = make_ws(true, 140, Some(now - Duration::from_millis(50)), Some(0.0));
        let settled = make_ws(true, 140, None, None);
        let expired = make_ws(true, 140, Some(now - Duration::from_millis(200)), Some(0.0));
        assert!(
            focus_animating(&animating),
            "BL4260: mid-transition window must report animating"
        );
        assert!(
            !focus_animating(&settled),
            "BL4260: settled window must not report animating"
        );
        assert!(
            !focus_animating(&expired),
            "BL4260: expired transition must not report animating"
        );
    }

    // (BL4291: the source-text test of this module is gone: the pixel tests gpu bl1310 / bl1345 and the unit tests above measure the fade)

}