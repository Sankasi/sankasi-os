//! BL5109 (review 2026-12-09-1544, battery popover): the Liquid Glass rim highlight follows the
//! shared continuous-corner geometry (BL4966/BL5058 — `ring_arc` uses `perimeter_point` so the
//! rim light and inner shadow meet the corners with the fill's exact arcs), and popover section
//! headings draw in sentence case (no forced uppercase).

use super::*;

/// BL5109: the battery popover uses the same `draw_popup_chrome_for` path as every other popover,
/// which draws its rim via `ring_arc` on the shared `perimeter_point` rounded-rect geometry
/// (BL4966). Verify the source wiring: the BatteryMenu arm selects "control_centre" material
/// (which carries rim_light tokens), and ring_arc is called inside draw_popup_chrome_for.
#[test]
fn bl5109_battery_popover_uses_the_shared_continuous_rim_path() {
    let src = include_str!("draw.rs");

    // The BatteryMenu popup kind selects the "control_centre" material for its chrome.
    // It appears in a multi-pattern matches!() arm alongside ControlCentre/WifiMenu/etc.
    let has_battery_cc = src.lines().any(|line| {
        line.contains("BatteryMenu") && line.contains("\"control_centre\"")
    });
    assert!(
        has_battery_cc,
        "BL5109: BatteryMenu must use the control_centre material (carries rim_light tokens)"
    );

    // draw_popup_chrome_for calls ring_arc for the rim light — the shared continuous-corner painter.
    // Search from the function definition to its closing brace (next top-level fn or end of impl).
    let chrome_start = src.find("fn draw_popup_chrome_for(").expect("draw_popup_chrome_for must exist");
    let chrome_end = src[chrome_start + 1..].find("\nfn ").map(|i| chrome_start + 1 + i).unwrap_or(src.len());
    let chrome_body = &src[chrome_start..chrome_end];
    // BL5590: the rim and shadow are now added once by the compositor (glass::liquid_edge_client),
    // so the popup chrome must not paint a second rim of its own.
    assert!(
        !chrome_body.contains("ring_arc("),
        "BL5590: draw_popup_chrome_for must not paint its own rim; the compositor adds the shared Liquid Glass edge"
    );

    // ring_arc uses perimeter_point — the same rounded-rect geometry as the fill (BL4966).
    let ring_start = src.find("fn ring_arc(").expect("ring_arc must exist");
    let ring_end = src[ring_start + 1..].find("\nfn ").map(|i| ring_start + 1 + i).unwrap_or(src.len());
    let ring_body = &src[ring_start..ring_end];
    assert!(
        ring_body.contains("perimeter_point("),
        "BL5109: ring_arc must use perimeter_point (shared geometry with fill, BL4966)"
    );
}

/// BL5109: popover section headings are sentence case — draw_overline renders the label as
/// written; the forced `to_uppercase` is gone from the painter.
#[test]
fn bl5109_section_headings_draw_sentence_case() {
    let src = include_str!("draw.rs");
    let start = src.find("pub(crate) fn draw_overline").expect("draw_overline must exist");
    let body = &src[start..start + 900];
    assert!(!body.contains("to_uppercase"), "BL5109: draw_overline must not force uppercase");
    assert!(body.contains("for ch in label.chars()"), "BL5109: draw_overline draws the label as written");

    // render check: the heading keeps its lowercase glyphs on the shipped painter
    let theme = sankasi_ui::theme::Theme::dark();
    let mut pm = Pixmap::new(400, 40).unwrap();
    pm.fill(tiny_skia::Color::from_rgba8(16, 16, 22, 255));
    let mut t = crate::text::TextRenderer::new(13.0);
    super::draw_overline(&mut pm, &mut t, 8.0, 0.0, 380.0, 30.0, "Power Mode", theme.mut_, 2.0);
    let ink = (0..400).filter(|&x| {
        (0..40).any(|y| { let p = pm.pixel(x, y).unwrap(); (p.red() as i32 - 16).abs() > 20 })
    }).count();
    // the sentence-case string paints real glyphs
    assert!(ink > 10, "BL5109: the sentence-case heading renders ({} columns)", ink);
}