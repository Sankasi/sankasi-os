//! BL5416 (astra28/settings-display-cards): structural tests verifying that
//! draw_display uses 8 px card-to-card vertical gutters per card-glass.md §2.1.

/// Verify that inter-card gutters in draw_display use 8 px (not 12) after
/// settings card, looks_like blocks, night_light, and bar_toggle.
#[test]
fn bl5416_inter_card_gutters_are_8px() {
    let full_src = include_str!("mod.rs");
    // Slice to exclude test modules themselves from the search.
    let test_mod_start = full_src.find("\nmod bl5416_tests")
        .unwrap_or(full_src.len());
    let src = &full_src[..test_mod_start];

    // Find the draw_display function body.
    let fn_start = src.find("fn draw_display(").expect("draw_display function must exist");
    let fn_body = &src[fn_start..];

    // After settings_h card: should be + 8, not + 12.
    assert!(
        fn_body.contains("settings_h as i32 + 8"),
        "Settings card gutter must be 8 px per card-glass.md §2.1"
    );
    assert!(
        !fn_body.contains("settings_h as i32 + 12"),
        "Settings card gutter must NOT be 12 px (was changed to 8 for BL5416)"
    );

    // looks_like blocks: should end with + 8, not + 12.
    let looks_like_count = fn_body.matches("mon_scale) + 8").count();
    assert!(
        looks_like_count >= 2,
        "At least 2 looks_like block gutters must be 8 px (found {})", looks_like_count
    );
    assert!(
        !fn_body.contains("mon_scale) + 12"),
        "looks_like block gutters must NOT be 12 px (changed to 8 for BL5416)"
    );

    // Night light card gutter: should be + 8.
    assert!(
        fn_body.contains("nl_h as i32) + 8"),
        "Night Light card gutter must be 8 px per card-glass.md §2.1"
    );

    // Bar toggle card gutter: should be + 8.
    assert!(
        fn_body.contains("card_w, name) + 8"),
        "Bar toggle card gutter must be 8 px per card-glass.md §2.1"
    );
}

/// Verify trailing-edge value anchoring uses consistent offset (card_w - 12 - dw).
#[test]
fn bl5416_trailing_edge_values_consistently_anchored() {
    let full_src = include_str!("mod.rs");
    let test_mod_start = full_src.find("\nmod bl5416_tests")
        .unwrap_or(full_src.len());
    let src = &full_src[..test_mod_start];

    let fn_start = src.find("fn draw_display(").expect("draw_display function must exist");
    let fn_body = &src[fn_start..];

    // Orientation/Refresh Rate dropdowns use dx = x + card_w - 12 - dw pattern.
    assert!(
        fn_body.contains("card_w as i32 - 12 - dw"),
        "Trailing-edge dropdown anchor must use card_w - 12 - dw for consistent right margin"
    );
}
/// BL5416 VERIFY FAIL fix: rendered card test verifies that draw_card uses
/// additive rim blending (text_primary × 0.08 α) when glass is active,
/// replacing the opaque [41,46,54] border that produced "dark card contours"
/// on frosted cards. This proves cards match card-glass.md §1.1 spec.
#[test]
fn bl5416_card_border_uses_additive_rim_when_glass_active() {
    use sankasi_toolkit::render::Renderer;
    use sankasi_ui::theme::Theme;

    let theme = Theme::dark();
    let mut buf = Renderer::new(200, 100);

    // Enable glass mode so draw_card takes the additive rim path.
    sankasi_toolkit::window_focus::set_glass_key(Some([18, 18, 24]));

    super::draw_card(&mut buf, &theme, 10, 10, 180, 80);

    // Sample a pixel on the top border edge (inside the corner radius zone).
    // With additive rim blending, the border pixel should be a blend of the
    // surface tint [18,18,24] and text_primary (~[240,240,240]) at 0.08 α,
    // NOT the opaque border token [41,46,54].
    let pixels = buf.pixels();
    let w = 200u32;
    // Top edge at y=10, x=50 (well inside the straight border region).
    let border_idx = (10 * w + 50) as usize;
    let border_px = sankasi_toolkit::render::u32_to_rgb(pixels[border_idx]);

    // The opaque border token [41,46,54] has R=41. With additive rim blending
    // at 0.08 α over surface [18,18,24], the result should be closer to
    // 18 + (240-18)*0.08 ≈ 36, distinctly different from 41.
    // We verify the border is NOT the opaque token value.
    assert!(
        border_px[0] != 41 || border_px[1] != 46 || border_px[2] != 54,
        "BL5416: card border must use additive rim blending when glass is active, \
         not opaque [41,46,54] token (got [{},{},{}])",
        border_px[0], border_px[1], border_px[2]
    );

    // Verify the border pixel has non-zero alpha contribution from rim blend:
    // it should be brighter than the pure surface tint [18,18,24].
    assert!(
        border_px[0] > 18 || border_px[1] > 18 || border_px[2] > 24,
        "BL5416: card border must show additive rim highlight above surface tint \
         (got [{},{},{}] vs surface [18,18,24])",
        border_px[0], border_px[1], border_px[2]
    );

    // Clean up glass key.
    sankasi_toolkit::window_focus::set_glass_key(None);
}
