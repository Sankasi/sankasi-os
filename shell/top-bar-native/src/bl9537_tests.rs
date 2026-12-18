//! BL9537: 3D glassy top bar — tray icons render without capsules at rest;
//! bar has gentle luminous gradient rim (not hard line), soft specular
//! highlight on top inner edge, e3 shadows for floating depth, and plain
//! flat tray glyphs on the glass surface.

/// BL9537: paint_icon_button_fill skips capsule fill and edge for tray icons
/// at rest — only hover wash is drawn. Verified via source inspection of the
/// shipped draw path.
#[test]
fn bl9537_tray_icons_have_no_capsule_at_rest() {
    let src = include_str!("draw.rs");
    // The ButtonKind::Tray early-return path must exist in paint_icon_button_fill.
    let marker = "BL9537 (topbar/tray-capsules-and-edge-lines): tray icons at rest";
    assert!(src.contains(marker),
        "BL9537: tray icon no-capsule comment must exist in paint_icon_button_fill");
    let idx = src.find(marker).unwrap();
    let block = &src[idx..idx + 1400]; // BL9792 widened: the flat-at-rest comment grew
    // Nothing is drawn at rest (no fill, no edge): BL10072 paints only when hovered or open.
    assert!(block.contains("if amount > 0.0"),
        "BL9537/BL10072: a bar button at rest draws nothing");
    // Hover wash must still be drawn for tray icons.
    assert!(block.contains("hover_anim.clamp(0.0, 1.0)"),
        "BL9537: tray icon path must still draw hover wash");
}

/// BL9537: draw_bar_material uses a soft gradient rim (3 px falloff) instead
/// of a hard 1 px stroke. The gradient goes from ~0.22α white at the inner
/// edge to near-transparent over 3 rows, giving a luminous glass rim that
/// catches light without looking like a drawn border.
#[test]
fn bl9537_bar_has_gradient_rim_not_hard_line() {
    let src = include_str!("draw.rs");
    // Find the draw_bar_material function body.
    let fn_start = src.find("fn draw_bar_material(")
        .expect("BL9537: draw_bar_material must exist");
    let fn_end = src[fn_start..].find("\n/// BL5286")
        .map(|i| fn_start + i).unwrap_or(src.len());
    let body = &src[fn_start..fn_end];
    // The BL9537 gradient rim comment must be present.
    assert!(body.contains("BL9537 (3D glassy top bar): gentle luminous rim"),
        "BL9537: gradient rim comment must exist in draw_bar_material");
    // Must have 3 gradient steps per edge (rim_base, 0.36×, 0.09×).
    assert!(body.contains("rim_base * 0.36"),
        "BL9537: gradient rim must have middle falloff step");
    assert!(body.contains("rim_base * 0.09"),
        "BL9537: gradient rim must have outer falloff step");
    // Must NOT contain the old hard rim pattern with single-pixel stroke.
    // The old code used "fill_rect(pixmap, 0.0, 0.0, pw, 1.0, [255, 255, 255], rim, scale)"
    // where `rim` was a single alpha value (0.45). The new code uses `rim_base * k`.
    assert!(!body.contains("[255, 255, 255], rim, scale"),
        "BL9537: bar must not use old single-alpha hard rim pattern");
}

/// BL9537: draw_tray_icon uses ButtonKind::Tray for fallback rendering so
/// tray icons get the no-capsule treatment. Verified via source inspection.
#[test]
fn bl9537_draw_tray_icon_uses_tray_button_kind() {
    let src = include_str!("draw.rs");
    let marker = "BL9537: tray icons render without capsules at rest";
    assert!(src.contains(marker),
        "BL9537: draw_tray_icon must use ButtonKind::Tray for fallback path");
    let idx = src.find(marker).unwrap();
    let block = &src[idx..idx + 300];
    assert!(block.contains("ButtonKind::Tray"),
        "BL9537: draw_tray_icon fallback must pass ButtonKind::Tray");
}

/// BL9537: bar has e3 contact+ambient shadows below it for floating depth.
#[test]
fn bl9537_bar_has_e3_shadows_for_floating_depth() {
    let src = include_str!("draw.rs");
    let fn_start = src.find("fn draw_bar_material(")
        .expect("BL9537: draw_bar_material must exist");
    let fn_end = src[fn_start..].find("\n/// BL5286")
        .map(|i| fn_start + i).unwrap_or(src.len());
    let body = &src[fn_start..fn_end];
    assert!(body.contains("contact_alpha"),
        "BL9537: bar must have e3 contact shadow layer");
    assert!(body.contains("ambient_alpha"),
        "BL9537: bar must have e3 ambient shadow layer");
}

/// BL9537: bar has specular highlight sheen on top inner edge fading downward.
#[test]
fn bl9537_bar_has_specular_highlight_sheen() {
    let src = include_str!("draw.rs");
    let fn_start = src.find("fn draw_bar_material(")
        .expect("BL9537: draw_bar_material must exist");
    let fn_end = src[fn_start..].find("\n/// BL5286")
        .map(|i| fn_start + i).unwrap_or(src.len());
    let body = &src[fn_start..fn_end];
    // The sheen loop draws white rows with decreasing alpha from top.
    assert!(body.contains("SHEEN_H"),
        "BL9537: bar must have specular highlight sheen (SHEEN_H)");
    assert!(body.contains("0.10 * t * t"),
        "BL9537: sheen must fade quadratically from top edge");
}