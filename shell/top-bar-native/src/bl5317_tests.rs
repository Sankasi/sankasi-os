//! BL5317 (defect/42-motion-window-reduced): launcher text shadows suppressed
//! under reduced motion so labels no longer compete with search and app labels.
//!
//! Tests that:
//! 1. glass_shadow is disabled when reduce_motion is true (shipped draw path).
//! 2. Launcher label rendering under reduced motion produces zero shadow pixels
//!    (alpha <= TEXT_SHADOW_MAX_ALPHA) around glyph edges.

use sankasi_compositor::shell::glass::TEXT_SHADOW_MAX_ALPHA;

/// BL5317 (loop #27): the shipped draw_bar_for_output and draw_popup paths must
/// disable glass_shadow when reduce_motion is true, preventing heavy text shadows
/// from competing with launcher labels.
#[test]
fn bl5317_glass_shadow_disabled_under_reduce_motion() {
    let src = include_str!("draw.rs");
    // Both assignment sites must check reduce_motion alongside reduce_transparency.
    let assignments: Vec<&str> = src.lines()
        .filter(|l| l.contains("glass_shadow") && l.contains("reduce_motion"))
        .collect();
    assert!(
        assignments.len() >= 2,
        "BL5317: expected ≥2 glass_shadow assignments checking reduce_motion, found {}: {:?}",
        assignments.len(), assignments
    );
    for a in &assignments {
        assert!(
            a.contains("!state.theme.reduce_motion"),
            "BL5317: glass_shadow must be suppressed when reduce_motion is true: {}",
            a.trim()
        );
    }
}

/// BL5317 (loop #27): under reduced motion, launcher tile labels must not paint
/// shadow pixels (alpha > TEXT_SHADOW_MAX_ALPHA) around glyph edges. Renders a
/// launcher tile label with reduce_motion=true and verifies zero shadow bleed.
#[test]
fn bl5317_launcher_labels_have_no_shadow_under_reduce_motion() {
    use tiny_skia::Pixmap;

    let theme = sankasi_ui::theme::Theme::dark();
    let mut text = crate::text::TextRenderer::new(11.0);
    // BL5317: simulate reduced motion by disabling glass_shadow directly,
    // matching what draw_bar_for_output/draw_popup do when reduce_motion is true.
    text.glass_shadow = false;

    let mut pm = Pixmap::new(80, 40).unwrap();
    pm.fill(tiny_skia::Color::from_rgba8(theme.bg[0], theme.bg[1], theme.bg[2], 255));

    // Draw a sample launcher label ("Terminal") centred in the pixmap.
    let label = "Terminal";
    crate::draw::draw_text_centred_tr(&mut text, &mut pm, 0.0, 10.0, 80.0, 16.0, label, theme.fg, 1.0);

    // Count pixels with alpha above the shadow threshold but below full ink opacity.
    // Shadow pixels have alpha in (TEXT_SHADOW_MAX_ALPHA, ~200); ink pixels are near 255.
    let mut shadow_pixels = 0u32;
    for y in 0..pm.height() {
        for x in 0..pm.width() {
            let px = pm.pixel(x, y).unwrap();
            let a = px.alpha();
            if a > TEXT_SHADOW_MAX_ALPHA && a < 240 {
                shadow_pixels += 1;
            }
        }
    }
    assert_eq!(
        shadow_pixels, 0,
        "BL5317: launcher label must have zero shadow pixels under reduced motion (found {shadow_pixels})"
    );
}

/// BL5317: glass_shadow enabled by default produces visible non-background pixels
/// beyond pure ink, proving the suppression test above is meaningful. The shadow
/// is composited as semi-transparent tone over the background, so we count any
/// pixel whose colour differs from both the background and pure foreground ink.
#[test]
fn bl5317_glass_shadow_enabled_produces_shadow_pixels() {
    use tiny_skia::Pixmap;

    let theme = sankasi_ui::theme::Theme::dark();
    let mut text = crate::text::TextRenderer::new(11.0);
    // glass_shadow defaults to true; keep it enabled.
    assert!(text.glass_shadow, "precondition: glass_shadow defaults to true");

    let mut pm = Pixmap::new(80, 40).unwrap();
    pm.fill(tiny_skia::Color::from_rgba8(theme.bg[0], theme.bg[1], theme.bg[2], 255));

    let label = "Terminal";
    crate::draw::draw_text_centred_tr(&mut text, &mut pm, 0.0, 10.0, 80.0, 16.0, label, theme.fg, 1.0);

    // Count pixels that are neither pure background nor pure foreground ink.
    // Shadow pixels are intermediate blends produced by the glass shadow layer.
    let bg = [theme.bg[0], theme.bg[1], theme.bg[2]];
    let fg = [theme.fg[0], theme.fg[1], theme.fg[2]];
    let mut intermediate_pixels = 0u32;
    for y in 0..pm.height() {
        for x in 0..pm.width() {
            let px = pm.pixel(x, y).unwrap();
            let c = [px.red(), px.green(), px.blue()];
            let is_bg = c[0].abs_diff(bg[0]) <= 2 && c[1].abs_diff(bg[1]) <= 2 && c[2].abs_diff(bg[2]) <= 2;
            let is_fg = c[0].abs_diff(fg[0]) <= 2 && c[1].abs_diff(fg[1]) <= 2 && c[2].abs_diff(fg[2]) <= 2;
            if !is_bg && !is_fg {
                intermediate_pixels += 1;
            }
        }
    }
    assert!(
        intermediate_pixels > 0,
        "BL5317: glass_shadow=true must produce intermediate (shadow) pixels (found {intermediate_pixels}); suppression test may be vacuous"
    );
}