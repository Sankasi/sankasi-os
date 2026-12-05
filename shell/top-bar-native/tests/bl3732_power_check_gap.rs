//! BL3732 / BL3738: Power popover check mark left-edge gap — source assertions
//! verifying that draw_mode_row and draw_power_row_ex place the check glyph's
//! centre 8 px after the label end. draw_glyph centres on (cx, cy), so the ink
//! starts at label_end + 8. BL3732 originally added half the fit box which
//! over-corrected by ~5 px; BL3738 removed that extra offset.

/// BL3732 / BL3738: draw_mode_row has comment documenting the centre-based placement.
#[test]
fn bl3732_draw_mode_row_comment_present() {
    let src = include_str!("../src/draw.rs");
    let fn_start = src.find("fn draw_mode_row(").unwrap_or(0);
    let fn_end = src[fn_start..].find("\nfn ").unwrap_or(2000) + fn_start;
    let fn_body = &src[fn_start..fn_end];
    assert!(
        fn_body.contains("BL3732") && fn_body.contains("BL3738"),
        "draw_mode_row must have BL3732/BL3738 comment about check centre placement"
    );
}

/// BL3738: draw_mode_row check_x uses label_w + check_gap without adding check_half as a variable.
#[test]
fn bl3738_draw_mode_row_check_x_no_half() {
    let src = include_str!("../src/draw.rs");
    let fn_start = src.find("fn draw_mode_row(").unwrap_or(0);
    let fn_end = src[fn_start..].find("\nfn ").unwrap_or(2000) + fn_start;
    let fn_body = &src[fn_start..fn_end];
    // The formula must not add check_half; comments mentioning it are fine.
    assert!(
        fn_body.contains("label_w + check_gap") && !fn_body.contains("+ check_half"),
        "draw_mode_row check_x must be label_w + check_gap without adding check_half (BL3738 fix)"
    );
}

/// BL3732 / BL3738: draw_power_row_ex has comment documenting the centre-based placement.
#[test]
fn bl3732_draw_power_row_ex_comment_present() {
    let src = include_str!("../src/draw.rs");
    let fn_start = src.find("fn draw_power_row_ex(").unwrap_or(0);
    let fn_end = src[fn_start..].find("\nfn ").unwrap_or(3000) + fn_start;
    let fn_body = &src[fn_start..fn_end];
    assert!(
        fn_body.contains("BL3732") && fn_body.contains("BL3738"),
        "draw_power_row_ex must have BL3732/BL3738 comment about check centre placement"
    );
}

/// BL3738: draw_power_row_ex check_x uses label width + check_gap without adding check_half.
#[test]
fn bl3738_draw_power_row_ex_check_x_no_half() {
    let src = include_str!("../src/draw.rs");
    let fn_start = src.find("fn draw_power_row_ex(").unwrap_or(0);
    let fn_end = src[fn_start..].find("\nfn ").unwrap_or(3000) + fn_start;
    let fn_body = &src[fn_start..fn_end];
    // The formula must not add check_half; comments mentioning it are fine.
    assert!(
        fn_body.contains("check_gap") && !fn_body.contains("+ check_half"),
        "draw_power_row_ex check_x must not add check_half (BL3738 fix)"
    );
}

/// BL3732: glyphs::fit returns (box_px, stroke) so .0 is the glyph width.
#[test]
fn bl3732_fit_returns_box_px() {
    let src = include_str!("../src/glyphs.rs");
    assert!(
        src.contains("pub fn fit(name: &str) -> (f32, f32)"),
        "glyphs::fit must return (box_px, stroke) tuple"
    );
}

/// BL3738: old formula with check_half is removed from draw_mode_row.
#[test]
fn bl3738_old_check_half_removed_from_mode_row() {
    let src = include_str!("../src/draw.rs");
    let fn_start = src.find("fn draw_mode_row(").unwrap_or(0);
    let fn_end = src[fn_start..].find("\nfn ").unwrap_or(2000) + fn_start;
    let fn_body = &src[fn_start..fn_end];
    assert!(
        !fn_body.contains("check_gap + check_half"),
        "old check_x formula with check_half must be removed from draw_mode_row (BL3738)"
    );
}

/// BL3738: old formula with check_half is removed from draw_power_row_ex.
#[test]
fn bl3738_old_check_half_removed_from_power_row() {
    let src = include_str!("../src/draw.rs");
    let fn_start = src.find("fn draw_power_row_ex(").unwrap_or(0);
    let fn_end = src[fn_start..].find("\nfn ").unwrap_or(3000) + fn_start;
    let fn_body = &src[fn_start..fn_end];
    assert!(
        !fn_body.contains("check_gap + check_half"),
        "old check_x formula with check_half must be removed from draw_power_row_ex (BL3738)"
    );
}