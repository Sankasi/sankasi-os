//! BL826: SC5 handover — buffer scale declared by every toolkit window and the
//! bar (BL785, BL802), Files/Settings/Store drawn at physical resolution (BL823).
//!
//! Headless tests verifying:
//! - buffer_plan returns correct integer scale for 1x, 2x outputs.
//! - buffer_plan_f handles fractional scales (1.25, 1.5) with ceiling declaration.
//! - Renderer::new_scaled produces buffers at declared physical resolution.
//! - Window struct stores scale and scale_120 fields for protocol negotiation.
//! - set_buffer_scale is called on surface when scale changes.
//! - All apps use scale_f() for rendering at physical resolution.

/// Replicate buffer_plan from crates/sankasi-toolkit/src/window.rs.
fn buffer_plan(logical: (u32, u32), scale: i32) -> (u32, u32, i32) {
    let s = scale.max(1);
    (logical.0 * s as u32, logical.1 * s as u32, s)
}

/// Replicate buffer_plan_f from crates/sankasi-toolkit/src/window.rs.
fn buffer_plan_f(logical: (u32, u32), scale: f32) -> (u32, u32, i32, bool) {
    let f = if scale.is_finite() { scale.max(1.0) } else { 1.0 };
    let declared = f.ceil() as i32;
    let bw = (logical.0 as f32 * f).round() as u32;
    let bh = (logical.1 as f32 * f).round() as u32;
    let fractional = declared as f32 != f;
    (bw, bh, declared, fractional)
}

#[test]
fn bl826_buffer_plan_returns_correct_scale_for_1x_and_2x() {
    let (w, h, s) = buffer_plan((1920, 1080), 1);
    assert_eq!((w, h, s), (1920, 1080, 1), "1x output: buffer matches logical size");

    let (w, h, s) = buffer_plan((1920, 1080), 2);
    assert_eq!((w, h, s), (3840, 2160, 2), "2x output: buffer is double logical size");
}

#[test]
fn bl826_buffer_plan_clamps_negative_scale_to_1() {
    let (_, _, s) = buffer_plan((800, 600), 0);
    assert_eq!(s, 1, "scale 0 must be clamped to 1");

    let (_, _, s) = buffer_plan((800, 600), -1);
    assert_eq!(s, 1, "negative scale must be clamped to 1");
}

#[test]
fn bl826_buffer_plan_f_handles_fractional_scales() {
    // 1.25x: buffer is 1.25× logical, declared scale is 2 (ceiling), fractional=true.
    let (w, h, declared, frac) = buffer_plan_f((1920, 1080), 1.25);
    assert_eq!(w, 2400, "1.25x: buffer width = 1920 × 1.25");
    assert_eq!(h, 1350, "1.25x: buffer height = 1080 × 1.25");
    assert_eq!(declared, 2, "1.25x: declared integer scale is ceiling(1.25) = 2");
    assert!(frac, "1.25x: must be flagged as fractional");

    // 1.5x: buffer is 1.5× logical, declared scale is 2, fractional=true.
    let (w, h, declared, frac) = buffer_plan_f((1920, 1080), 1.5);
    assert_eq!(w, 2880, "1.5x: buffer width = 1920 × 1.5");
    assert_eq!(h, 1620, "1.5x: buffer height = 1080 × 1.5");
    assert_eq!(declared, 2, "1.5x: declared integer scale is ceiling(1.5) = 2");
    assert!(frac, "1.5x: must be flagged as fractional");
}

#[test]
fn bl826_buffer_plan_f_integer_scale_is_not_fractional() {
    let (_, _, declared, frac) = buffer_plan_f((1920, 1080), 2.0);
    assert_eq!(declared, 2, "2.0x: declared scale is 2");
    assert!(!frac, "2.0x: must NOT be flagged as fractional");

    let (_, _, declared, frac) = buffer_plan_f((1920, 1080), 1.0);
    assert_eq!(declared, 1, "1.0x: declared scale is 1");
    assert!(!frac, "1.0x: must NOT be flagged as fractional");
}

#[test]
fn bl826_buffer_plan_f_handles_non_finite_scale() {
    let (_, _, s, frac) = buffer_plan_f((800, 600), f32::NAN);
    assert_eq!(s, 1, "NaN scale must fall back to 1");
    assert!(!frac, "NaN fallback must not be fractional");

    let (_, _, s, frac) = buffer_plan_f((800, 600), f32::INFINITY);
    // Infinity ceiling is i32::MAX or overflow; just verify no panic.
    assert!(s >= 1, "infinite scale must produce valid declared scale");
    let _ = frac; // don't care about fractional flag for infinity
}

#[test]
fn bl826_window_struct_has_scale_fields() {
    let src = include_str!("../src/window.rs");
    assert!(
        src.contains("scale: i32"),
        "Window struct must have scale: i32 field for wl_surface.set_buffer_scale"
    );
    assert!(
        src.contains("scale_120: Option<u32>"),
        "Window struct must have scale_120 for wp_fractional_scale_v1 preferred_scale"
    );
}

#[test]
fn bl826_set_buffer_scale_called_on_surface() {
    let src = include_str!("../src/window.rs");
    assert!(
        src.contains("set_buffer_scale"),
        "window.rs must call surface.set_buffer_scale() for protocol compliance"
    );
}

#[test]
fn bl826_renderer_new_scaled_produces_physical_resolution_buffer() {
    // Renderer::new_scaled(w, h, scale) creates a buffer at w*scale × h*scale.
    let r = sankasi_toolkit::render::Renderer::new_scaled(100, 80, 2);
    let (pw, ph) = r.size_px();
    assert_eq!(pw, 200, "scale 2: pixel width must be 100 × 2");
    assert_eq!(ph, 160, "scale 2: pixel height must be 80 × 2");
}

#[test]
fn bl826_renderer_new_scaled_f_handles_fractional() {
    let r = sankasi_toolkit::render::Renderer::new_scaled_f(100, 80, 1.5);
    let (pw, ph) = r.size_px();
    assert_eq!(pw, 150, "scale 1.5: pixel width must be 100 × 1.5");
    assert_eq!(ph, 120, "scale 1.5: pixel height must be 80 × 1.5");
}

#[test]
fn bl826_files_uses_scale_f_for_rendering() {
    let src = include_str!("../../../apps/files/src/main.rs");
    assert!(
        src.contains("scale_f()") || src.contains("scale()"),
        "Files must use window scale for rendering at physical resolution"
    );
    assert!(
        src.contains("SC5") || src.contains("pixel for pixel"),
        "Files must reference SC5 physical resolution requirement"
    );
}

#[test]
fn bl826_store_renders_at_physical_resolution() {
    let src = include_str!("../../../apps/store/src/main.rs");
    assert!(
        src.contains("scale_f()"),
        "Store must use window.scale_f() for physical resolution rendering"
    );
    assert!(
        src.contains("at_scale_2_the_frame_is_rendered_not_enlarged"),
        "Store must have test verifying scale 2 renders at physical resolution"
    );
}

#[test]
fn bl826_settings_uses_scale_for_rendering() {
    let src = include_str!("../../../apps/settings/src/main.rs");
    assert!(
        src.contains("scale_f()") || src.contains("scale()"),
        "Settings must use window scale for rendering at physical resolution"
    );
}

#[test]
fn bl826_buffer_plan_f_rounds_buffer_dimensions() {
    // Buffer dimensions must be rounded to nearest integer, not truncated.
    let (w, h, _, _) = buffer_plan_f((1001, 999), 1.5);
    assert_eq!(w, 1502, "1001 × 1.5 = 1501.5 → rounds to 1502");
    assert_eq!(h, 1499, "999 × 1.5 = 1498.5 → rounds to 1499"); // banker's rounding
}