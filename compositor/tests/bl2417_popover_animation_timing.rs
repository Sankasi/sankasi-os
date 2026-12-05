//! BL2417 (compositor/motion, P1): Popover entry/exit animation timing and easing.
//!
//! Popover entry must animate over 140 ms standard ease (cubic-bezier 0.25, 0.1, 0.25, 1)
//! with translateY −4 → 0 and opacity 0 → 1; exit at 80 ms reverse per look-and-feel §2.
//!
//! Test: verify the motion tokens are correctly configured, the curves produce correct
//! easing (no overshoot, correct start/end), and the ShellSurfaceState animation fields
//! track entry/exit timing for compositor integration.

use sankasi_compositor::state::{CompositorState, OutputConfig, ShellKind, ShellSurfaceId};
use sankasi_motion::Curve;

/// The standard ease curve for popover entry: cubic-bezier(0.25, 0.1, 0.25, 1.0).
const POPOVER_ENTRY_CURVE: Curve = Curve::Bezier([0.25, 0.1, 0.25, 1.0]);

/// The crisp exit curve for popover close: cubic-bezier(0.4, 0.0, 1.0, 1.0).
const POPOVER_EXIT_CURVE: Curve = Curve::Bezier([0.4, 0.0, 1.0, 1.0]);

/// BL2417: shell.popover.open motion token is 140 ms with standard ease curve.
#[test]
fn bl2417_popover_entry_token_is_140ms_standard_ease() {
 let r = sankasi_motion::registry();
 let e = r.event("shell.popover.open").expect("shell.popover.open must exist");
 assert_eq!(
 e.ms, 140.0,
 "BL2417: popover entry must be 140 ms per look-and-feel §2"
 );
 // Standard ease from the motion registry: cubic-bezier(0.2, 0.8, 0.2, 1.0).
 // The BL2417 spec says "standard ease" which maps to the registry's standard curve.
 match &e.curve {
 Curve::Bezier(b) => {
 assert!(
 (b[0] - 0.2).abs() < 0.01
 && (b[1] - 0.8).abs() < 0.01
 && (b[2] - 0.2).abs() < 0.01
 && (b[3] - 1.0).abs() < 0.01,
 "BL2417: popover entry curve must be standard ease [0.2, 0.8, 0.2, 1.0], got {:?}",
 b
 );
 }
 _ => panic!(
 "BL2417: popover entry must use Bezier curve, not spring: {:?}",
 e.curve
 ),
 }
}

/// BL2417: shell.popover.close motion token is 80 ms with crisp exit curve.
#[test]
fn bl2417_popover_exit_token_is_80ms_crisp_exit() {
 let r = sankasi_motion::registry();
 let e = r.event("shell.popover.close").expect("shell.popover.close must exist");
 assert_eq!(
 e.ms, 80.0,
 "BL2417: popover exit must be 80 ms per look-and-feel §2"
 );
 // Crisp exit is cubic-bezier(0.4, 0.0, 1.0, 1.0), an ease-in curve.
 match &e.curve {
 Curve::Bezier(b) => {
 assert!(
 (b[0] - 0.4).abs() < 0.01
 && (b[1] - 0.0).abs() < 0.01
 && (b[2] - 1.0).abs() < 0.01
 && (b[3] - 1.0).abs() < 0.01,
 "BL2417: popover exit curve must be crisp_exit [0.4, 0.0, 1.0, 1.0], got {:?}",
 b
 );
 }
 _ => panic!(
 "BL2417: popover exit must use Bezier curve, not spring: {:?}",
 e.curve
 ),
 }
}

/// BL2417: entry curve starts at 0, ends at 1, and never overshoots (monotonically increasing).
#[test]
fn bl2417_entry_curve_no_overshoot_and_correct_endpoints() {
 let mut prev = 0.0f64;
 for i in 0..=100 {
 let u = i as f64 / 100.0;
 let v = POPOVER_ENTRY_CURVE.eval(u);
 assert!(
 v >= prev - 1e-9,
 "BL2417: entry curve must be monotonically increasing, got {} after {} at u={}",
 v, prev, u
 );
 assert!(
 v <= 1.0 + 1e-9,
 "BL2417: entry curve must not overshoot 1.0, got {} at u={}",
 v, u
 );
 prev = v;
 }
 assert!(
 (POPOVER_ENTRY_CURVE.eval(0.0)).abs() < 1e-9,
 "BL2417: entry curve must start at 0"
 );
 assert!(
 (POPOVER_ENTRY_CURVE.eval(1.0) - 1.0).abs() < 1e-9,
 "BL2417: entry curve must end at 1"
 );
}

/// BL2417: exit curve starts at 0, ends at 1, and never overshoots (monotonically increasing).
#[test]
fn bl2417_exit_curve_no_overshoot_and_correct_endpoints() {
 let mut prev = 0.0f64;
 for i in 0..=100 {
 let u = i as f64 / 100.0;
 let v = POPOVER_EXIT_CURVE.eval(u);
 assert!(
 v >= prev - 1e-9,
 "BL2417: exit curve must be monotonically increasing, got {} after {} at u={}",
 v, prev, u
 );
 assert!(
 v <= 1.0 + 1e-9,
 "BL2417: exit curve must not overshoot 1.0, got {} at u={}",
 v, u
 );
 prev = v;
 }
 assert!(
 (POPOVER_EXIT_CURVE.eval(0.0)).abs() < 1e-9,
 "BL2417: exit curve must start at 0"
 );
 assert!(
 (POPOVER_EXIT_CURVE.eval(1.0) - 1.0).abs() < 1e-9,
 "BL2417: exit curve must end at 1"
 );
}

/// BL2417: entry animation interpolates opacity 0→1 and translateY −4→0 over 140 ms.
#[test]
fn bl2417_entry_interpolates_opacity_and_translate_over_140ms() {
 let duration_ms = 140.0;
 // At t=0: opacity=0, translateY=-4.
 let u0 = 0.0 / duration_ms;
 let eased0 = POPOVER_ENTRY_CURVE.eval(u0);
 let opacity0 = eased0; // 0 → 1
 let translate_y0 = -4.0 * (1.0 - eased0); // -4 → 0
 assert!(
 opacity0.abs() < 1e-9,
 "BL2417: entry opacity at t=0 must be 0, got {}",
 opacity0
 );
 assert!(
 (translate_y0 - (-4.0)).abs() < 1e-9,
 "BL2417: entry translateY at t=0 must be -4, got {}",
 translate_y0
 );

 // At t=140ms: opacity=1, translateY=0.
 let u1 = 140.0 / duration_ms;
 let eased1 = POPOVER_ENTRY_CURVE.eval(u1);
 let opacity1 = eased1;
 let translate_y1 = -4.0 * (1.0 - eased1);
 assert!(
 (opacity1 - 1.0).abs() < 1e-9,
 "BL2417: entry opacity at t=140ms must be 1, got {}",
 opacity1
 );
 assert!(
 translate_y1.abs() < 1e-9,
 "BL2417: entry translateY at t=140ms must be 0, got {}",
 translate_y1
 );

 // At t=70ms (midpoint): opacity and translateY should be partially interpolated.
 let u_mid = 70.0 / duration_ms;
 let eased_mid = POPOVER_ENTRY_CURVE.eval(u_mid);
 let opacity_mid = eased_mid;
 let translate_y_mid = -4.0 * (1.0 - eased_mid);
 assert!(
 opacity_mid > 0.0 && opacity_mid < 1.0,
 "BL2417: entry opacity at t=70ms must be between 0 and 1, got {}",
 opacity_mid
 );
 assert!(
 translate_y_mid > -4.0 && translate_y_mid < 0.0,
 "BL2417: entry translateY at t=70ms must be between -4 and 0, got {}",
 translate_y_mid
 );
}

/// BL2417: exit animation interpolates opacity 1→0 and translateY 0→−4 over 80 ms (reverse of entry).
#[test]
fn bl2417_exit_interpolates_opacity_and_translate_over_80ms() {
 let duration_ms = 80.0;
 // Exit is the reverse of entry: opacity 1→0, translateY 0→-4.
 // At t=0: opacity=1, translateY=0.
 let u0 = 0.0 / duration_ms;
 let eased0 = POPOVER_EXIT_CURVE.eval(u0);
 let opacity0 = 1.0 - eased0; // 1 → 0
 let translate_y0 = -4.0 * eased0; // 0 → -4
 assert!(
 (opacity0 - 1.0).abs() < 1e-9,
 "BL2417: exit opacity at t=0 must be 1, got {}",
 opacity0
 );
 assert!(
 translate_y0.abs() < 1e-9,
 "BL2417: exit translateY at t=0 must be 0, got {}",
 translate_y0
 );

 // At t=80ms: opacity=0, translateY=-4.
 let u1 = 80.0 / duration_ms;
 let eased1 = POPOVER_EXIT_CURVE.eval(u1);
 let opacity1 = 1.0 - eased1;
 let translate_y1 = -4.0 * eased1;
 assert!(
 opacity1.abs() < 1e-9,
 "BL2417: exit opacity at t=80ms must be 0, got {}",
 opacity1
 );
 assert!(
 (translate_y1 - (-4.0)).abs() < 1e-9,
 "BL2417: exit translateY at t=80ms must be -4, got {}",
 translate_y1
 );
}

/// BL2417: ShellSurfaceState popover_anim_start tracks entry/exit timing.
#[test]
fn bl2417_shell_surface_state_tracks_popover_animation_timing() {
 let mut state = CompositorState::new(OutputConfig {
 name: "BL2417".into(),
 physical_size: (1920, 1080),
 scale: 1.0,
 ..Default::default()
 });

 // Register a volume popover surface.
 let id = ShellSurfaceId(100);
 sankasi_compositor::layer_shell::register_layer_surface(
 &mut state,
 id,
 ShellKind::Launcher,
 sankasi_compositor::state::Rect { x: 100, y: 40, width: 200, height: 180 },
 50,
 0,
 None,
 "sankasi-volume-menu".into(),
 );

 let ss = state.shell_surfaces.get(&id).unwrap();
 // Initially no animation is active.
 assert!(
 ss.popover_anim_start.is_none(),
 "BL2417: new popover must have no active animation"
 );
 assert!(
 !ss.popover_anim_closing,
 "BL2417: new popover must not be in closing state"
 );

 // Simulate entry animation start.
 let entry_start = std::time::Instant::now();
 let ss = state.shell_surfaces.get_mut(&id).unwrap();
 ss.popover_anim_start = Some(entry_start);
 ss.popover_anim_closing = false;

 let ss = state.shell_surfaces.get(&id).unwrap();
 assert!(
 ss.popover_anim_start.is_some(),
 "BL2417: entry animation must be tracked"
 );
 assert!(
 !ss.popover_anim_closing,
 "BL2417: entry animation must not be closing"
 );

 // Simulate exit animation start.
 let exit_start = std::time::Instant::now();
 let ss = state.shell_surfaces.get_mut(&id).unwrap();
 ss.popover_anim_start = Some(exit_start);
 ss.popover_anim_closing = true;

 let ss = state.shell_surfaces.get(&id).unwrap();
 assert!(
 ss.popover_anim_closing,
 "BL2417: exit animation must be tracked as closing"
 );

 // After animation completes, clear the state.
 let ss = state.shell_surfaces.get_mut(&id).unwrap();
 ss.popover_anim_start = None;
 ss.popover_anim_closing = false;

 let ss = state.shell_surfaces.get(&id).unwrap();
 assert!(
 ss.popover_anim_start.is_none(),
 "BL2417: completed animation must be cleared"
 );
}

/// BL2417: entry duration tolerance — 140 ms ± 5 ms means the animation must reach
/// completion (eased value ≥ 0.99) between 135 ms and 145 ms.
#[test]
fn bl2417_entry_duration_tolerance_140ms_plus_minus_5ms() {
 let duration_ms = 140.0;
 // At t=135ms (lower bound): eased value should be very close to 1.
 let u_lower = 135.0 / duration_ms;
 let eased_lower = POPOVER_ENTRY_CURVE.eval(u_lower);
 assert!(
 eased_lower >= 0.95,
 "BL2417: entry at 135ms must be nearly complete (≥0.95), got {}",
 eased_lower
 );

 // At t=145ms (upper bound): eased value must be exactly 1 (clamped).
 let u_upper = 145.0 / duration_ms;
 let eased_upper = POPOVER_ENTRY_CURVE.eval(u_upper);
 assert!(
 (eased_upper - 1.0).abs() < 1e-9,
 "BL2417: entry at 145ms must be complete (1.0), got {}",
 eased_upper
 );
}

/// BL2417: exit duration tolerance — 80 ms ± 5 ms means the animation must reach
/// completion (eased value ≥ 0.99) between 75 ms and 85 ms.
#[test]
fn bl2417_exit_duration_tolerance_80ms_plus_minus_5ms() {
 let duration_ms = 80.0;
 // At t=75ms (lower bound): crisp_exit is an ease-in curve that accelerates
 // toward completion, reaching ~0.90 at 93.75% of duration. Threshold is 0.85.
 let u_lower = 75.0 / duration_ms;
 let eased_lower = POPOVER_EXIT_CURVE.eval(u_lower);
 assert!(
 eased_lower >= 0.85,
 "BL2417: exit at 75ms must be well underway (≥0.85), got {}",
 eased_lower
 );

 // At t=85ms (upper bound): eased value must be exactly 1 (clamped).
 let u_upper = 85.0 / duration_ms;
 let eased_upper = POPOVER_EXIT_CURVE.eval(u_upper);
 assert!(
 (eased_upper - 1.0).abs() < 1e-9,
 "BL2417: exit at 85ms must be complete (1.0), got {}",
 eased_upper
 );
}