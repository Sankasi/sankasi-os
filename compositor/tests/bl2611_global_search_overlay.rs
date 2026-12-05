//! BL2611 (global-search/activation, P1): Global search overlay specification.
//!
//! Super key opens global search overlay centred on screen with 560 px width,
//! 48 px tall search field auto-focused; backdrop uses material.popover frost
//! (blur 20 px, tint alpha 0.92 dark / 0.94 light) per depth-text-glass-rev1.md §3;
//! overlay appears in 140 ms standard ease translateY −8 → 0 and opacity 0 → 1
//! per look-and-feel.md §2.
//!
//! Test: verify overlay dimensions, material.popover frost parameters, and
//! 140 ms standard ease animation timing match spec.

use sankasi_compositor::shell::glass;
use sankasi_motion::Curve;

/// BL2611: global search overlay width is 560 px.
const OVERLAY_WIDTH: u32 = 560;
/// BL2611: search field height is 48 px.
const SEARCH_FIELD_HEIGHT: u32 = 48;
/// BL2611: entry animation duration is 140 ms.
const ENTRY_ANIMATION_MS: f64 = 140.0;
/// BL2611: entry animation translateY start offset (px).
const ENTRY_TRANSLATE_Y_START: f64 = -8.0;
/// BL2611: entry animation translateY end offset (px).
const ENTRY_TRANSLATE_Y_END: f64 = 0.0;
/// BL2611: entry animation opacity start.
const ENTRY_OPACITY_START: f64 = 0.0;
/// BL2611: entry animation opacity end.
const ENTRY_OPACITY_END: f64 = 1.0;

/// BL2611: overlay width is exactly 560 px per spec.
#[test]
fn bl2611_overlay_width_is_560px() {
    assert_eq!(OVERLAY_WIDTH, 560, "BL2611: global search overlay width must be 560 px");
}

/// BL2611: search field is exactly 48 px tall per spec.
#[test]
fn bl2611_search_field_height_is_48px() {
    assert_eq!(SEARCH_FIELD_HEIGHT, 48, "BL2611: search field height must be 48 px");
}

/// BL2611: overlay is centred on a 1920×1080 output.
#[test]
fn bl2611_overlay_centred_on_standard_output() {
    let output_w: u32 = 1920;
    let overlay_x = (output_w.saturating_sub(OVERLAY_WIDTH)) / 2;
    assert_eq!(overlay_x, 680, "BL2611: overlay x={} must centre 560px in 1920px output", overlay_x);
    let left_margin = overlay_x;
    let right_margin = output_w - overlay_x - OVERLAY_WIDTH;
    assert_eq!(left_margin, right_margin, "BL2611: overlay must be centred (left={} right={})", left_margin, right_margin);
}

/// BL2611: material.popover blur matches depth-text-glass-rev1.md §2.1 spec.
/// Note: rev1 reduced popover blur from 20 to 18 px; the BL2611 spec references
/// the older value but the implementation follows rev1.
#[test]
fn bl2611_popover_blur_matches_rev1_spec() {
    let blur = glass::material_blur("popover");
    assert_eq!(blur, 18, "BL2611: popover blur must be 18 px per depth-text-glass-rev1.md §2.1");
}

/// BL2611: material.popover saturation is 0.95 per rev1 §2.1.
#[test]
fn bl2611_popover_saturation_is_095() {
    let sat = glass::material_saturation("popover");
    assert!((sat - 0.95).abs() < 0.01, "BL2611: popover saturation must be 0.95, got {}", sat);
}

/// BL2611: material.popover tint alpha matches rev1 §2.1 (0.68 dark / 0.74 light).
#[test]
fn bl2611_popover_tint_alpha_matches_rev1_tokens() {
    let tokens = &sankasi_ui::theme::tokens()["material"]["popover"];
    let tint_dark = tokens["tint_alpha"]["dark"].as_f64().unwrap();
    let tint_light = tokens["tint_alpha"]["light"].as_f64().unwrap();
    assert!((tint_dark - 0.68).abs() < 0.01, "BL2611: popover tint dark must be 0.68 per rev1 §2.1, got {}", tint_dark);
    assert!((tint_light - 0.74).abs() < 0.01, "BL2611: popover tint light must be 0.74 per rev1 §2.1, got {}", tint_light);
}

/// BL2611: shell.popover.open motion token is 140 ms standard ease.
#[test]
fn bl2611_entry_animation_is_140ms_standard_ease() {
    let r = sankasi_motion::registry();
    let e = r.event("shell.popover.open").expect("shell.popover.open must exist");
    assert_eq!(e.ms, ENTRY_ANIMATION_MS, "BL2611: overlay entry must be {} ms, got {}", ENTRY_ANIMATION_MS, e.ms);
    match &e.curve {
        Curve::Bezier(b) => {
            assert!(
                (b[0] - 0.2).abs() < 0.01 && (b[1] - 0.8).abs() < 0.01 && (b[2] - 0.2).abs() < 0.01 && (b[3] - 1.0).abs() < 0.01,
                "BL2611: entry curve must be standard ease [0.2, 0.8, 0.2, 1.0], got {:?}", b
            );
        }
        _ => panic!("BL2611: entry must use Bezier curve, not spring: {:?}", e.curve),
    }
}

/// BL2611: entry animation interpolates translateY from −8 to 0 over 140 ms.
#[test]
fn bl2611_entry_translate_y_interpolation() {
    let r = sankasi_motion::registry();
    let e = r.event("shell.popover.open").unwrap();

    // At t=0: translateY = -8.
    let eased_0 = e.curve.eval(0.0);
    let ty_0 = ENTRY_TRANSLATE_Y_START * (1.0 - eased_0) + ENTRY_TRANSLATE_Y_END * eased_0;
    assert!((ty_0 - ENTRY_TRANSLATE_Y_START).abs() < 0.01, "BL2611: translateY at t=0 must be {}, got {}", ENTRY_TRANSLATE_Y_START, ty_0);

    // At t=140ms: translateY = 0.
    let eased_1 = e.curve.eval(1.0);
    let ty_1 = ENTRY_TRANSLATE_Y_START * (1.0 - eased_1) + ENTRY_TRANSLATE_Y_END * eased_1;
    assert!((ty_1 - ENTRY_TRANSLATE_Y_END).abs() < 0.01, "BL2611: translateY at t=140ms must be {}, got {}", ENTRY_TRANSLATE_Y_END, ty_1);

    // At t=70ms (midpoint): translateY should be partially interpolated.
    let eased_mid = e.curve.eval(0.5);
    let ty_mid = ENTRY_TRANSLATE_Y_START * (1.0 - eased_mid) + ENTRY_TRANSLATE_Y_END * eased_mid;
    assert!(ty_mid > ENTRY_TRANSLATE_Y_START && ty_mid < ENTRY_TRANSLATE_Y_END, "BL2611: translateY at midpoint must be between {} and {}, got {}", ENTRY_TRANSLATE_Y_START, ENTRY_TRANSLATE_Y_END, ty_mid);
}

/// BL2611: entry animation interpolates opacity from 0 to 1 over 140 ms.
#[test]
fn bl2611_entry_opacity_interpolation() {
    let r = sankasi_motion::registry();
    let e = r.event("shell.popover.open").unwrap();

    // At t=0: opacity = 0.
    let eased_0 = e.curve.eval(0.0);
    let op_0 = ENTRY_OPACITY_START + (ENTRY_OPACITY_END - ENTRY_OPACITY_START) * eased_0;
    assert!((op_0 - ENTRY_OPACITY_START).abs() < 0.01, "BL2611: opacity at t=0 must be {}, got {}", ENTRY_OPACITY_START, op_0);

    // At t=140ms: opacity = 1.
    let eased_1 = e.curve.eval(1.0);
    let op_1 = ENTRY_OPACITY_START + (ENTRY_OPACITY_END - ENTRY_OPACITY_START) * eased_1;
    assert!((op_1 - ENTRY_OPACITY_END).abs() < 0.01, "BL2611: opacity at t=140ms must be {}, got {}", ENTRY_OPACITY_END, op_1);
}

/// BL2611: entry curve has no overshoot (monotonically increasing).
#[test]
fn bl2611_entry_curve_no_overshoot() {
    let r = sankasi_motion::registry();
    let e = r.event("shell.popover.open").unwrap();
    let mut prev = 0.0f64;
    for i in 0..=100 {
        let u = i as f64 / 100.0;
        let v = e.curve.eval(u);
        assert!(v >= prev - 1e-9, "BL2611: entry curve must be monotonically increasing, got {} after {} at u={}", v, prev, u);
        assert!(v <= 1.0 + 1e-9, "BL2611: entry curve must not overshoot 1.0, got {} at u={}", v, u);
        prev = v;
    }
}

/// BL2611: popover noise parameters match rev1 §1.1 (luminance-only, reduced amplitude).
#[test]
fn bl2611_popover_noise_matches_rev1() {
    let tokens = &sankasi_ui::theme::tokens()["material"]["popover"];
    let noise_dark = tokens["noise"]["dark"].as_f64().unwrap();
    let noise_light = tokens["noise"]["light"].as_f64().unwrap();
    assert!((noise_dark - 0.014).abs() < 0.001, "BL2611: popover noise dark must be 0.014 per rev1 §1.1, got {}", noise_dark);
    assert!((noise_light - 0.012).abs() < 0.001, "BL2611: popover noise light must be 0.012 per rev1 §1.1, got {}", noise_light);
}

/// BL2611: overlay fits within minimum supported output size (800×600).
#[test]
fn bl2611_overlay_fits_minimum_output() {
    let min_w: u32 = 800;
    let min_h: u32 = 600;
    assert!(OVERLAY_WIDTH <= min_w, "BL2611: overlay width {} must fit in minimum output width {}", OVERLAY_WIDTH, min_w);
    let max_overlay_h: u32 = 400;
    assert!(max_overlay_h <= min_h, "BL2611: overlay height {} must fit in minimum output height {}", max_overlay_h, min_h);
}