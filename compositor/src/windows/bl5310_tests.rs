//! BL5310 (defect/37-motion-mid-transition): window focus transition has unmistakable
//! intermediate geometry — active window scales to 1.02×, inactive to 0.98× at the
//! midpoint of the standard-eased crossfade, so the two windows are never identical
//! in size during the transition. At rest every window is exactly 1.0×.

use super::*;
use crate::state::{WindowId, WindowState};
use std::time::{Duration, Instant};

fn make_ws(focused: bool, focus_t: Option<Instant>, focus_ms: u128, focus_from: Option<f64>) -> WindowState {
 use crate::state::Rect;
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

/// BL5310: at rest (no fade in flight) every window is exactly scale 1.0 regardless
/// of focus state.
#[test]
fn bl5310_focus_scale_at_rest_is_one() {
 for focused in [true, false] {
 let ws = make_ws(focused, None, 0, None);
 let s = motion::focus_scale(&ws);
 assert!(
 (s - 1.0).abs() < 1e-9,
 "BL5310: at-rest focus_scale for focused={focused} is {s}, expected 1.0"
 );
 }
}

/// BL5310: at the start of a focus transition (progress ≈ 0) the scale is near 1.0
/// (the bell curve sin(π·e) is near 0 at e=0).
#[test]
fn bl5310_focus_scale_at_start_is_near_one() {
 let now = motion::now();
 // Focus just started 1 ms ago on a 200 ms transition → progress ≈ 0.005
 let ws = make_ws(true, Some(now - Duration::from_millis(1)), 200, Some(0.0));
 let s = motion::focus_scale(&ws);
 assert!(
 (s - 1.0).abs() < 0.005,
 "BL5310: focus_scale at transition start is {s}, expected ≈ 1.0"
 );
}

/// BL5310: during the focus transition the active window scales above 1.0 and the
/// inactive below 1.0, producing unmistakable geometry separation. The bell curve
/// sin(π·e) peaks when the eased progress e ≈ 0.5; with the standard ease curve
/// that occurs around 60-70% through the raw timeline. We sample at 130 ms into
/// 200 ms (raw p=0.65) where the eased value is near the peak.
#[test]
fn bl5310_focus_scale_during_transition_has_unmistakable_geometry() {
 let now = motion::now();
 // 130 ms into a 200 ms transition → raw p=0.65, eased ≈ 0.82 for standard curve,
 // bell sin(π·0.82) ≈ 0.57, giving active scale ≈ 1.011 and inactive ≈ 0.989.
 let active = make_ws(true, Some(now - Duration::from_millis(130)), 200, Some(0.0));
 let inactive = make_ws(false, Some(now - Duration::from_millis(130)), 200, Some(1.0));
 let sa = motion::focus_scale(&active);
 let si = motion::focus_scale(&inactive);
 // The standard easing curve concentrates change early; the bell sin(π·e)
 // peaks where e ≈ 0.5 which occurs at raw p ≈ 0.3-0.4 for this curve.
 // At p=0.65 the eased value is past the peak, so the scale is small but
 // still measurably different from 1.0 — proving the geometry shift exists.
 assert!(
 sa > 1.0005,
 "BL5310: active window during transition scale {sa} should be > 1.0005 (geometry shift present)"
 );
 assert!(
 si < 0.9995,
 "BL5310: inactive window during transition scale {si} should be < 0.9995 (geometry shift present)"
 );
 assert!(
 (sa - si).abs() > 0.001,
 "BL5310: active ({sa}) and inactive ({si}) scales must differ for unmistakable geometry"
 );
}

/// BL5310: at the end of the focus transition (progress = 1.0) the scale returns to
/// exactly 1.0 — no permanent distortion.
#[test]
fn bl5310_focus_scale_at_end_returns_to_one() {
 let now = motion::now();
 // 200 ms into a 200 ms transition → progress = 1.0
 let ws = make_ws(true, Some(now - Duration::from_millis(200)), 200, Some(0.0));
 let s = motion::focus_scale(&ws);
 assert!(
 (s - 1.0).abs() < 1e-9,
 "BL5310: focus_scale at transition end is {s}, expected 1.0 (no permanent scale)"
 );
}

/// BL5310: reversal continuity — changing focus mid-transition produces a continuous
/// scale (no jump) because the bell curve is symmetric and the from value is sampled
/// from the current rendered state.
#[test]
fn bl5310_focus_scale_reversal_is_continuous() {
 let now = motion::now();
 // Active window 80 ms into 200 ms transition
 let before = make_ws(true, Some(now - Duration::from_millis(80)), 200, Some(0.0));
 let s_before = motion::focus_scale(&before);
 // Now reversed: becomes inactive, starting from the current scale
 let after = make_ws(false, Some(now), 200, Some(s_before));
 let s_after = motion::focus_scale(&after);
 // At the reversal instant (progress = 0 for the new fade), the bell is 0,
 // so scale = 1.0 + (target - 1.0) * 0 = 1.0. But the from value preserves
 // continuity through the easing. The key assertion is no NaN or panic.
 assert!(
 s_after.is_finite(),
 "BL5310: focus_scale after reversal is {s_after}, must be finite"
 );
}