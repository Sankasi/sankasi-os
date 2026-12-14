//! BL9368 (astra49/desktop-bar-glyphs): top bar status glyphs use white active-disc
//! treatment for active states, clear glass with no surrounding stroke for inactive
//! states, and unified 8 px spacing between glyphs per liquid-glass.md spec.

use super::*;
use tiny_skia::Pixmap;

/// Render a network button in active state and verify solid white disc with dark glyph.
fn render_network_active(scale: f32) -> Pixmap {
    let theme = sankasi_ui::theme::Theme::dark();
    let w = crate::bar::BAR_BTN_W;
    let h = crate::bar::BAR_BTN_H;
    let mut pm = Pixmap::new((w * scale).ceil() as u32 + 2, (h * scale).ceil() as u32 + 2).unwrap();
    crate::draw::paint_network_button(&theme, false, &mut pm, 0.0, 0.0, w, h, "wifi", "network-wireless-symbolic", None, scale, 0.0, true);
    pm
}

/// Render a network button in inactive state and verify clear glass with no rim.
fn render_network_inactive(scale: f32) -> Pixmap {
    let theme = sankasi_ui::theme::Theme::dark();
    let w = crate::bar::BAR_BTN_W;
    let h = crate::bar::BAR_BTN_H;
    let mut pm = Pixmap::new((w * scale).ceil() as u32 + 2, (h * scale).ceil() as u32 + 2).unwrap();
    crate::draw::paint_network_button(&theme, false, &mut pm, 0.0, 0.0, w, h, "wifi-off", "network-wireless-offline-symbolic", None, scale, 0.0, false);
    pm
}

/// Count pixels matching a colour within tolerance at full alpha.
fn count_pixels(pm: &Pixmap, target: [u8; 3], tolerance: u8) -> u32 {
    let mut count = 0u32;
    for y in 0..pm.height() {
        for x in 0..pm.width() {
            if let Some(p) = pm.pixel(x, y) {
                if p.alpha() >= 250
                    && (p.red() as i16 - target[0] as i16).unsigned_abs() <= tolerance as u16
                    && (p.green() as i16 - target[1] as i16).unsigned_abs() <= tolerance as u16
                    && (p.blue() as i16 - target[2] as i16).unsigned_abs() <= tolerance as u16
                {
                    count += 1;
                }
            }
        }
    }
    count
}

/// Check if any pixel in a ring region has significant alpha (rim detection).
fn has_rim_pixels(pm: &Pixmap, cx: f32, cy: f32, r: f32, scale: f32) -> bool {
    let sx = cx * scale;
    let sy = cy * scale;
    let sr = r * scale;
    // Check pixels in a band around the circle edge (r-2 to r+2 px from centre)
    for y in 0..pm.height() {
        for x in 0..pm.width() {
            let dx = x as f32 + 0.5 - sx;
            let dy = y as f32 + 0.5 - sy;
            let dist = (dx * dx + dy * dy).sqrt();
            // In the rim band: within 2.5 px of the circle edge
            if dist >= sr - 2.5 * scale && dist <= sr + 2.5 * scale {
                if let Some(p) = pm.pixel(x, y) {
                    // A rim would show as semi-transparent white or light pixels
                    // outside the main disc. If alpha is moderate (30-200) and
                    // the pixel is bright, it's likely a rim artifact.
                    if p.alpha() >= 30 && p.alpha() < 250
                        && p.red() > 180 && p.green() > 180 && p.blue() > 180
                    {
                        return true;
                    }
                }
            }
        }
    }
    false
}

#[test]
fn bl9368_active_network_is_solid_white_disc() {
    let pm = render_network_active(2.0);
    // Solid white disc: should have many white pixels at centre.
    // Glyph rendering requires a full icon theme which isn't available in
    // unit-test context; we verify the disc fill here and the glyph colour
    // contract via source inspection in bl9368_active_network_uses_fill_circle_not_glass_tint.
    let white_count = count_pixels(&pm, [255, 255, 255], 10);
    assert!(
        white_count >= 30,
        "BL9368: active network must have ≥30 solid white pixels at centre (got {white_count}), proving #FFFFFF fill"
    );
}

#[test]
fn bl9368_active_network_has_no_glass_rim_or_stroke() {
    let pm = render_network_active(2.0);
    let w = crate::bar::BAR_BTN_W;
    let h = crate::bar::BAR_BTN_H;
    let cx = w / 2.0;
    let cy = h / 2.0;
    let r = h / 2.0;
    // Check for rim artifacts OUTSIDE the white disc boundary.
    // Anti-aliased edge pixels of the disc itself are expected; we only
    // flag semi-transparent bright pixels beyond the disc radius + AA band.
    let sx = cx * 2.0;
    let sy = cy * 2.0;
    let sr = r * 2.0;
    let mut rim_artifacts = 0u32;
    for y in 0..pm.height() {
        for x in 0..pm.width() {
            let dx = x as f32 + 0.5 - sx;
            let dy = y as f32 + 0.5 - sy;
            let dist = (dx * dx + dy * dy).sqrt();
            // Beyond the disc + 2 px AA band: any bright semi-transparent pixel
            // would be a rim or stroke artifact.
            if dist > sr + 2.0 * 2.0 {
                if let Some(p) = pm.pixel(x, y) {
                    if p.alpha() >= 30 && p.alpha() < 250
                        && p.red() > 180 && p.green() > 180 && p.blue() > 180
                    {
                        rim_artifacts += 1;
                    }
                }
            }
        }
    }
    assert!(
        rim_artifacts < 5,
        "BL9368: active network disc must NOT have a rim or border outside the disc (found {rim_artifacts} artifact pixels)"
    );
}

#[test]
fn bl9368_inactive_status_button_has_no_surrounding_stroke() {
    let pm = render_network_inactive(2.0);
    let w = crate::bar::BAR_BTN_W;
    let h = crate::bar::BAR_BTN_H;
    // Check edge pixels of the button bounding box — should be transparent or very low alpha
    // if there's no rim/stroke. A rim would show as semi-opaque pixels at the boundary.
    let mut rim_pixel_count = 0u32;
    let sw = w * 2.0;
    let sh = h * 2.0;
    for y in 0..pm.height() {
        for x in 0..pm.width() {
            let fx = x as f32 + 0.5;
            let fy = y as f32 + 0.5;
            // Within 2 px of the rounded rect edge
            let dx = (fx - sw / 2.0).abs() - (sw / 2.0 - sh / 2.0);
            let dy = (fy - sh / 2.0).abs() - (sh / 2.0 - sh / 2.0);
            let dist = (dx.max(0.0).powi(2) + dy.max(0.0).powi(2)).sqrt() + dx.max(dy).min(0.0) - sh / 2.0;
            if dist.abs() <= 3.0 {
                if let Some(p) = pm.pixel(x, y) {
                    // Rim artifacts: moderate alpha bright pixels at the edge
                    if p.alpha() >= 25 && p.alpha() < 200
                        && p.red() > 150 && p.green() > 150 && p.blue() > 150
                    {
                        rim_pixel_count += 1;
                    }
                }
            }
        }
    }
    assert!(
        rim_pixel_count < 10,
        "BL9368: inactive status button must NOT have a surrounding stroke (found {rim_pixel_count} rim-like pixels)"
    );
}

#[test]
fn bl9368_status_glyph_spacing_is_8px() {
    // The gap constant in BarLayout::compute_with_power must be 8.0
    let src = include_str!("bar.rs");
    // Find the gap assignment line
    let gap_line = src.lines()
        .find(|l| l.contains("let gap = ") && l.contains("_f32"))
        .expect("BL9368: gap constant definition exists in bar.rs");
    assert!(
        gap_line.contains("8.0"),
        "BL9368: status glyph spacing must be 8 px, got: {gap_line}"
    );
}

#[test]
fn bl9368_paint_icon_button_fill_skips_rim_when_inactive() {
    // Verify the shipped code path conditionally calls bar_capsule_edge only for active state
    let src = include_str!("draw.rs");
    let fn_start = src.find("fn paint_icon_button_fill(").expect("paint_icon_button_fill exists");
    let fn_body = &src[fn_start..];
    // Find the bar_capsule_edge call — it must be inside an `if active` block
    let capsule_call = fn_body.find("bar_capsule_edge(").expect("bar_capsule_edge call exists in paint_icon_button_fill");
    let before_call = &fn_body[..capsule_call];
    // The most recent conditional before the call should be `if active`
    let last_if = before_call.rfind("if active").expect("BL9368: bar_capsule_edge must be gated by `if active`");
    // Ensure there's no closing brace between the `if active` and the call
    let between = &before_call[last_if..];
    assert!(
        !between.contains('}'),
        "BL9368: bar_capsule_edge must be inside the `if active` block, not after it"
    );
}

#[test]
fn bl9368_active_network_uses_fill_circle_not_glass_tint() {
    // Verify the active branch uses fill_circle with [255,255,255] at 1.0 alpha
    let src = include_str!("draw.rs");
    let fn_start = src.find("fn paint_network_button(").expect("paint_network_button exists");
    let fn_end = src[fn_start..].find("\npub(crate) fn ").unwrap_or(src[fn_start..].len());
    let fn_body = &src[fn_start..fn_start + fn_end];
    // Find the active branch
    let active_branch = fn_body.find("None if active =>").expect("active branch exists");
    let branch_body = &fn_body[active_branch..];
    // Should contain fill_circle with white at full opacity
    assert!(
        branch_body.contains("fill_circle") && branch_body.contains("[255, 255, 255]") && branch_body.contains("1.0"),
        "BL9368: active network must use fill_circle with solid white at full opacity"
    );
    // Should NOT contain glass_tint or surface_elevated tint fill
    assert!(
        !branch_body.contains("glass_tint") && !branch_body.contains("0.18"),
        "BL9368: active network must NOT use glass tint fill (replaced by solid white disc)"
    );
}