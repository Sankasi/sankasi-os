//! BL5125 (loop25/menu-selection-consistency): the Power popover and Settings > Power
//! share the same radio-style selection control (outer ring + inner dot), the rim arc
//! is continuous (BL5009 already fixed the chord), and the session menu footer is compact.

use tiny_skia::Pixmap;

/// BL5125: the power popover's selected profile draws a radio indicator (ring + dot),
/// not a checkmark glyph — matching Settings > Power's treatment.
#[test]
fn bl5125_power_popover_uses_radio_not_checkmark() {
    let theme = sankasi_ui::theme::Theme::dark();
    // power_layout(true, false) places profile[1] at y=228, h=52 → bottom=280.
    // The pixmap must be tall enough to contain the active row.
    let mut pm = Pixmap::new(320, 340).unwrap();
    pm.fill(tiny_skia::Color::from_rgba8(
        theme.panel[0], theme.panel[1], theme.panel[2], 255));
    let mut text = crate::text::TextRenderer::new(13.0);
    let lay = crate::popover_data::power_layout(true, false);
    let checks = [0.0, 1.0, 0.0];
    super::draw_power_profiles(
        &mut pm, &mut text, &theme, &lay, crate::popover_data::PAD, 320.0,
        checks, None, -1, false,
        &|_| crate::power_feedback::RowFrame::default(),
        None, 1.0, None, None,
    );
    // Scan the ENTIRE active profile row for any non-panel ink.
    let ry = lay.profiles[1].top;
    let rh = lay.profiles[1].h;
    let panel = theme.panel;
    let mut total_ink = 0u32;
    for y in (ry as u32)..((ry + rh) as u32).min(pm.height()) {
        for x in 0..pm.width() {
            if let Some(p) = pm.pixel(x, y) {
                let c = [p.red(), p.green(), p.blue()];
                if p.alpha() > 10 && c != panel { total_ink += 1; }
            }
        }
    }
    assert!(total_ink > 100,
        "BL5125: the active profile row has {} non-panel ink pixels (expected >100 with radio + text + icon)", total_ink);
    // Verify the source uses radio geometry, not a checkmark glyph.
    let src = include_str!("draw.rs");
    let draw_fn = &src[src.find("fn draw_power_profiles").expect("draw_power_profiles exists")..];
    let draw_fn_end = draw_fn.find("\n// BL4398").unwrap_or(draw_fn.len());
    let body = &draw_fn[..draw_fn_end];
    assert!(body.contains("radio_r"), "BL5125: draw_power_profiles uses radio geometry");
    assert!(!body.contains("\"check\""), "BL5125: draw_power_profiles does NOT draw a checkmark glyph");
}

// BL3922 supersedes BL5125: USER_GROUP_GAP is now space.2 (8 px) for both
// popover user groups and session footer, per the unified spacing token.
#[test]
fn bl5125_session_footer_is_compact() {
    assert_eq!(crate::popover_data::USER_GROUP_GAP, 8.0,
        "BL3922: USER_GROUP_GAP is 8 px (space.2, supersedes BL5125 compact footer)");
    let h = crate::popover_data::user_height_with(0);
    assert!(h < 400, "BL5125: user menu height {} is reasonable", h);
}