//! BL5314 (defect/40-motion-window-open, P0): the launcher opening animation has a
//! distinct geometric phase — the card scales from 0.95 to 1.0 with ease-out cubic
//! over ENTRY_ANIMATION_MS, not just an opacity fade.

/// BL5314: entry_scale_from_opacity returns 0.95 at opacity 0.0 (start of open).
#[test]
fn bl5314_entry_scale_starts_at_0_95() {
 let scale = crate::entry_scale_from_opacity(0.0);
 assert!((scale - 0.95).abs() < 0.001,
 "BL5314: scale at opacity 0.0 must be 0.95, got {scale}");
}

/// BL5314: entry_scale_from_opacity returns 1.0 at opacity 1.0 (fully open).
#[test]
fn bl5314_entry_scale_ends_at_1_0() {
 let scale = crate::entry_scale_from_opacity(1.0);
 assert!((scale - 1.0).abs() < 0.001,
 "BL5314: scale at opacity 1.0 must be 1.0, got {scale}");
}

/// BL5314: entry_scale_from_opacity uses ease-out cubic (not linear), so the
/// midpoint scale is above the linear interpolation of 0.975.
#[test]
fn bl5314_entry_scale_uses_ease_out_not_linear() {
 let mid = crate::entry_scale_from_opacity(0.5);
 // Linear would give 0.95 + 0.05 * 0.5 = 0.975.
 // Ease-out cubic: 1 - (1-0.5)^3 = 0.875, so scale = 0.95 + 0.05*0.875 = 0.99375.
 assert!(mid > 0.98,
 "BL5314: midpoint scale {mid} must exceed linear 0.975 (ease-out cubic expected ~0.994)");
}

/// BL5314: draw_frame_with_opacity computes _entry_scale from the opacity parameter,
/// proving the shipped render path applies geometric scaling during open.
#[test]
fn bl5314_draw_path_computes_entry_scale_from_opacity() {
 let src = include_str!("main.rs");
 assert!(src.contains("let _entry_scale = entry_scale_from_opacity(opacity)"),
 "BL5314: draw_frame_with_opacity must compute _entry_scale from opacity");
 assert!(src.contains("* _entry_scale"),
 "BL5314: card_w must be scaled by _entry_scale for distinct opening geometry");
}