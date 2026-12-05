//! BL3974: Power menu profile checkmark adjacency — source assertions verifying
//! that the checkmark is positioned adjacent to the label with max 8 px logical
//! gap instead of at the far-right column, strengthening indicator-to-label
//! association per design defect-hunt review.

/// BL3974: draw_power_row_ex computes check_x from label width + 8 px gap.
#[test]
fn bl3974_power_row_check_uses_label_width() {
    let src = include_str!("../src/draw.rs");
    assert!(
        src.contains("text.measure_width(label) + 8.0"),
        "draw_power_row_ex must compute check_x as label_x + measure_width(label) + 8.0"
    );
}

/// BL3974: draw_mode_row computes check_x from label width + 8 px gap.
#[test]
fn bl3974_mode_row_check_uses_label_width() {
    let src = include_str!("../src/draw.rs");
    assert!(
        src.contains("state.text.measure_width(label) + 8.0"),
        "draw_mode_row must compute check_x as label_x + state.text.measure_width(label) + 8.0"
    );
}

/// BL3974: draw_power_row_ex has BL3974 comment documenting adjacency fix.
#[test]
fn bl3974_comment_in_power_row_ex() {
    let src = include_str!("../src/draw.rs");
    let fn_start = src.find("fn draw_power_row_ex(").unwrap_or(0);
    let fn_end = src[fn_start..].find("\nfn ").unwrap_or(2000) + fn_start;
    let fn_body = &src[fn_start..fn_end];
    assert!(
        fn_body.contains("BL3974") && fn_body.contains("adjacent"),
        "draw_power_row_ex must have BL3974 comment documenting checkmark adjacency"
    );
}

/// BL3974: draw_mode_row has BL3974 comment documenting adjacency fix.
#[test]
fn bl3974_comment_in_mode_row() {
    let src = include_str!("../src/draw.rs");
    let fn_start = src.find("fn draw_mode_row(").unwrap_or(0);
    let fn_end = src[fn_start..].find("\nfn ").unwrap_or(2000) + fn_start;
    let fn_body = &src[fn_start..fn_end];
    assert!(
        fn_body.contains("BL3974") && fn_body.contains("adjacent"),
        "draw_mode_row must have BL3974 comment documenting checkmark adjacency"
    );
}

/// BL3974: mode_row_columns still exists (used for icon_x and label_x).
#[test]
fn bl3974_mode_row_columns_preserved() {
    let src = include_str!("../src/draw.rs");
    assert!(
        src.contains("pub fn mode_row_columns(w: f32) -> (f32, f32, f32)"),
        "mode_row_columns must still exist for icon_x and label_x values"
    );
}

/// BL3974: check glyph draw call uses computed check_x in draw_power_row_ex.
#[test]
fn bl3974_power_row_draws_check_at_computed_x() {
    let src = include_str!("../src/draw.rs");
    let fn_start = src.find("fn draw_power_row_ex(").unwrap_or(0);
    let fn_end = src[fn_start..].find("\nfn ").unwrap_or(2000) + fn_start;
    let fn_body = &src[fn_start..fn_end];
    assert!(
        fn_body.contains("glyphs::draw_glyph(pm, \"check\", x + check_x"),
        "draw_power_row_ex must draw check glyph at computed check_x"
    );
}

/// BL3974: check glyph draw call uses computed check_x in draw_mode_row.
#[test]
fn bl3974_mode_row_draws_check_at_computed_x() {
    let src = include_str!("../src/draw.rs");
    let fn_start = src.find("fn draw_mode_row(").unwrap_or(0);
    let fn_end = src[fn_start..].find("\nfn ").unwrap_or(2000) + fn_start;
    let fn_body = &src[fn_start..fn_end];
    assert!(
        fn_body.contains("glyphs::draw_glyph(pm, \"check\", x + check_x"),
        "draw_mode_row must draw check glyph at computed check_x"
    );
}

/// BL3974: fixed check_x from mode_row_columns is renamed to _fixed_check_x.
#[test]
fn bl3974_fixed_check_x_renamed() {
    let src = include_str!("../src/draw.rs");
    assert!(
        src.contains("_fixed_check_x"),
        "Unused fixed check_x from mode_row_columns must be renamed to _fixed_check_x"
    );
}

/// BL3974: gap value is exactly 8.0 px.
#[test]
fn bl3974_gap_is_8px() {
    let src = include_str!("../src/draw.rs");
    // Both functions should use + 8.0 for the gap
    let power_fn = src.find("fn draw_power_row_ex(").unwrap_or(0);
    let power_end = src[power_fn..].find("\nfn ").unwrap_or(2000) + power_fn;
    let power_body = &src[power_fn..power_end];
    assert!(
        power_body.contains("+ 8.0"),
        "draw_power_row_ex must use exactly 8.0 px gap"
    );
}

/// BL3974: draw_power_profiles still calls draw_power_row_ex with check alpha.
#[test]
fn bl3974_draw_power_profiles_passes_check() {
    let src = include_str!("../src/draw.rs");
    assert!(
        src.contains("Some(checks[i])") && src.contains("draw_power_row_ex"),
        "draw_power_profiles must still pass check alpha to draw_power_row_ex"
    );
}

/// BL3974: label_x from mode_row_columns is still used as base for check_x.
#[test]
fn bl3974_check_x_based_on_label_x() {
    let src = include_str!("../src/draw.rs");
    assert!(
        src.contains("label_x + text.measure_width(label) + 8.0")
            || src.contains("label_x + state.text.measure_width(label) + 8.0"),
        "check_x must be computed from label_x + measured label width + gap"
    );
}

/// BL3974: comment references profile indicator-to-label association.
#[test]
fn bl3974_comment_references_association() {
    let src = include_str!("../src/draw.rs");
    assert!(
        src.contains("BL3974") && src.contains("association"),
        "BL3974 comment must reference indicator-to-label association"
    );
}