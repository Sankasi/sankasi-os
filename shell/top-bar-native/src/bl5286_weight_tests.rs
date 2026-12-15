//! BL5286: the bar's status glyphs read at one visual weight: the same size box (18 px) and the same stroke weight, whichever icon it is.
use super::*;
use crate::glyphs;

/// (vector name, theme name): the glyphs of the bar's status cluster and left controls.
const PAIRS: &[(&str, &str)] = &[
    ("volume-2", "audio-volume-high-symbolic"),
    ("volume-x", "audio-volume-muted-symbolic"),
    ("bell", "notifications-symbolic"),
    ("plug", "battery-full-charging-symbolic"),
    ("battery", "battery-level-80-symbolic"),
    ("battery-charging", "battery-level-80-charging-symbolic"),
    ("wifi", "network-wireless-signal-excellent-symbolic"),
    ("wifi-1", "network-wireless-signal-ok-symbolic"),
    ("sliders", "sliders"),
    ("app-menu", "app-menu"),
];

/// Ink box (alpha >= 128) and mean stroke width of a white glyph drawn the way the bar draws it.
fn measure(vector: &str, theme_name: &str, scale: f32) -> Option<(u32, u32, f32)> {
    let side = (40.0 * scale) as u32;
    let mut pm = Pixmap::new(side, side).unwrap();
    let (cx, cy) = (20.0, 20.0);
    if !glyphs::draw_bar_theme_glyph(&mut pm, theme_name, cx, cy, [255, 255, 255], 1.0, scale)
        && !glyphs::draw_bar_glyph(&mut pm, vector, cx, cy, [255, 255, 255], 1.0, scale) {
        return None;
    }
    let (mut x0, mut y0, mut x1, mut y1) = (u32::MAX, u32::MAX, 0u32, 0u32);
    let mut mass = 0.0f32;
    let ink = |x: i64, y: i64| x >= 0 && y >= 0 && (x as u32) < side && (y as u32) < side && pm.pixel(x as u32, y as u32).unwrap().alpha() >= 128;
    let mut edge = 0u32;
    for y in 0..side { for x in 0..side {
        let a = pm.pixel(x, y).unwrap().alpha();
        mass += a as f32 / 255.0;
        if a >= 128 {
            x0 = x0.min(x); y0 = y0.min(y); x1 = x1.max(x + 1); y1 = y1.max(y + 1);
            let (xi, yi) = (x as i64, y as i64);
            if !(ink(xi - 1, yi) && ink(xi + 1, yi) && ink(xi, yi - 1) && ink(xi, yi + 1)) { edge += 1; }
        }
    } }
    if x1 <= x0 || edge == 0 { return None; }
    let (w, h) = (x1 - x0, y1 - y0);
    // the mean stroke width (logical px): a stroke of width t has area t * length and two edges of that length, so t = 2 * mass / edge
    Some((w, h, 2.0 * mass / edge as f32 / scale))
}

#[test]
fn bl5286_bar_glyphs_share_one_size_box_and_ink_weight() {
    for scale in [1.0f32, 2.0] {
        let rows: Vec<(&str, u32, u32, f32)> = PAIRS.iter().filter_map(|(v, t)| measure(v, t, scale).map(|(w, h, c)| (*v, w, h, c))).collect();
        for r in &rows { eprintln!("WEIGHT|x{scale}|{}|{}x{}|stroke {:.2} px", r.0, r.1, r.2, r.3); }
        assert!(rows.len() >= 6, "most glyphs resolve ({} of {})", rows.len(), PAIRS.len());
        // BL9792 (over BL9365): every glyph is 18 px tall; wide glyphs are capped
        // at TRAY_GLYPH_MAX_W wide, so the long side is one of those two boxes.
        for (name, w, h, _) in &rows {
            let (w, h) = (*w as f32 / scale, *h as f32 / scale);
            assert!(
                (h - glyphs::BAR_ICON_PX).abs() <= 1.0 || (w - glyphs::TRAY_GLYPH_MAX_W).abs() <= 1.0,
                "{name} x{scale}: ink box {w}x{h} is neither 18 px tall nor at the width cap"
            );
        }
        // one ink weight: the mean stroke width of every glyph is within 30 % of the median
        let mut cov: Vec<f32> = rows.iter().map(|r| r.3).collect();
        cov.sort_by(|a, b| a.partial_cmp(b).unwrap());
        let median = cov[cov.len() / 2];
        for (name, _, _, c) in &rows {
            assert!((c / median - 1.0).abs() <= 0.30, "{name} x{scale}: stroke {c:.2} px vs median {median:.2} px (uneven optical weight)");
        }
    }
}

/// BL9292 (astra46/desktop-status-rim-fineness): superseded by BL9368 which
/// changed the active network button to a solid white disc with dark glyph
/// per liquid-glass.md active-disc language. The earlier glass-tint + rim
/// treatment no longer applies; this test now verifies the BL9368 spec.
#[test]
fn bl9292_status_circle_uses_clear_glass_with_fine_rim() {
    let src = include_str!("draw.rs");
    let fn_start = src.find("fn paint_network_button(")
        .expect("paint_network_button must exist");
    let after = &src[fn_start..];
    let mut depth = 0i32;
    let mut fn_end = 0;
    for (i, ch) in after.char_indices() {
        if ch == '{' { depth += 1; }
        if ch == '}' { depth -= 1; if depth == 0 { fn_end = i + 1; break; } }
    }
    let fn_body = &after[..fn_end];
    // BL9368: solid white disc at full opacity replaces glass-tint fill.
    assert!(fn_body.contains("fill_circle(pm, cx, cy, r, [255, 255, 255], 1.0"),
        "BL9292/BL9368: active circle must be solid white disc at full opacity");
    // Dark glyph ink via selected_row_solid_fg ensures contrast on white.
    assert!(fn_body.contains("selected_row_solid_fg"),
        "BL9292/BL9368: active glyph must use dark ink for contrast on white disc");
    // Must not use the old thick-outline bar_capsule_edge path.
    assert!(!fn_body.contains("bar_capsule_edge(pm, theme.dark, cx - r"),
        "BL9292: active circle must not use bar_capsule_edge (thick outline)");
}
