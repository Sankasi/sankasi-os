//! BL3974: Power menu profile checkmark adjacency — source assertions verifying
//! the shipped checkmark placement. BL3738 first moved the check beside its
//! label (8 px after the measured label width); BL4193 later moved the power
//! profiles' check into ONE trailing column at w - 16 - glyph_width, aligned
//! by ink via draw_glyph_ink_left. The mode rows keep the BL3738 label-adjacent
//! placement (check_x = label_end + 8 px). These oracles follow the shipped
//! draw.rs on both points; the rendered geometry itself is checked by the
//! ignored bl1708/bl4041/bl3974 tests in src/bl1708_tests.rs.

/// BL3974: draw_power_row_ex places the check in the BL4193 trailing column.
#[test]
fn bl3974_power_row_check_uses_trailing_column() {
    let src = include_str!("../src/draw.rs");
    let fn_start = src.find("fn draw_power_row_ex(").unwrap_or(0);
    let fn_end = src[fn_start..].find("\nfn ").unwrap_or(2000) + fn_start;
    let fn_body = &src[fn_start..fn_end];
    assert!(
        fn_body.contains("w - 16.0 - check_glyph_w"),
        "draw_power_row_ex must place the check in the BL4193 trailing column at w - 16 - glyph_width"
    );
}

/// BL3974: draw_mode_row computes check_x 8 px after the measured label end.
#[test]
fn bl3974_mode_row_check_uses_label_width() {
    let src = include_str!("../src/draw.rs");
    let fn_start = src.find("fn draw_mode_row(").unwrap_or(0);
    let fn_end = src[fn_start..].find("\nfn ").unwrap_or(2000) + fn_start;
    let fn_body = &src[fn_start..fn_end];
    assert!(
        fn_body.contains("state.text.measure_width(label)") && fn_body.contains("check_x = label_end + check_gap"),
        "draw_mode_row must compute check_x from the measured label end plus the gap"
    );
}

/// BL3974: draw_power_row_ex carries the BL4193 comment documenting the
/// trailing-column placement that superseded the per-label adjacency.
#[test]
fn bl3974_comment_in_power_row_ex() {
    let src = include_str!("../src/draw.rs");
    let fn_start = src.find("fn draw_power_row_ex(").unwrap_or(0);
    let fn_end = src[fn_start..].find("\nfn ").unwrap_or(2000) + fn_start;
    let fn_body = &src[fn_start..fn_end];
    assert!(
        fn_body.contains("BL4193") && fn_body.contains("draw_glyph_ink_left"),
        "draw_power_row_ex must carry the BL4193 comment and align the check by ink"
    );
}

/// BL3974: draw_mode_row has the BL3738 comment documenting the 8 px
/// label-adjacent check.
#[test]
fn bl3974_comment_in_mode_row() {
    let src = include_str!("../src/draw.rs");
    let fn_start = src.find("fn draw_mode_row(").unwrap_or(0);
    let fn_end = src[fn_start..].find("\nfn ").unwrap_or(2000) + fn_start;
    let fn_body = &src[fn_start..fn_end];
    assert!(
        fn_body.contains("BL3738") && fn_body.contains("8 px"),
        "draw_mode_row must have the BL3738 comment documenting the 8 px label-adjacent check"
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

/// BL3974: check glyph draw call uses the computed check_x in draw_power_row_ex.
#[test]
fn bl3974_power_row_draws_check_at_computed_x() {
    let src = include_str!("../src/draw.rs");
    let fn_start = src.find("fn draw_power_row_ex(").unwrap_or(0);
    let fn_end = src[fn_start..].find("\nfn ").unwrap_or(2000) + fn_start;
    let fn_body = &src[fn_start..fn_end];
    assert!(
        fn_body.contains("glyphs::draw_glyph_ink_left(pm, \"check\", x + check_x"),
        "draw_power_row_ex must draw the check glyph by ink at the computed check_x"
    );
}

/// BL3974: check glyph draw call uses the computed check_x in draw_mode_row.
#[test]
fn bl3974_mode_row_draws_check_at_computed_x() {
    let src = include_str!("../src/draw.rs");
    let fn_start = src.find("fn draw_mode_row(").unwrap_or(0);
    let fn_end = src[fn_start..].find("\nfn ").unwrap_or(2000) + fn_start;
    let fn_body = &src[fn_start..fn_end];
    assert!(
        fn_body.contains("glyphs::draw_glyph_ink_left(pm, \"check\", x + check_x"),
        "draw_mode_row must draw the check glyph by ink at the computed check_x"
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

/// BL3974: the power row's reserved check slot keeps the 8 px gap constant.
#[test]
fn bl3974_gap_is_8px() {
    let src = include_str!("../src/draw.rs");
    let power_fn = src.find("fn draw_power_row_ex(").unwrap_or(0);
    let power_end = src[power_fn..].find("\nfn ").unwrap_or(2000) + power_fn;
    let power_body = &src[power_fn..power_end];
    assert!(
        power_body.contains("check_gap = 8.0_f32"),
        "draw_power_row_ex must reserve the 8 px check gap (label_right_pad)"
    );
}

/// BL3974: draw_power_profiles still passes the check alpha. BL4955 drew the
/// power rows as capsules and inlined the check mark, so the shipped pin is
/// the per-row check alpha reaching the glyph painter.
#[test]
fn bl3974_draw_power_profiles_passes_check() {
    let src = include_str!("../src/draw.rs");
    assert!(
        src.contains("checks[i]") && src.contains("draw_glyph_ink_left") && src.contains("draw_power_row_ex"),
        "draw_power_profiles must still pass the check alpha to the row painter"
    );
}

/// BL3974: draw_mode_row still bases its check_x on label_x from mode_row_columns.
#[test]
fn bl3974_check_x_based_on_label_x() {
    let src = include_str!("../src/draw.rs");
    let fn_start = src.find("fn draw_mode_row(").unwrap_or(0);
    let fn_end = src[fn_start..].find("\nfn ").unwrap_or(2000) + fn_start;
    let fn_body = &src[fn_start..fn_end];
    assert!(
        fn_body.contains("let label_end = label_x + label_tw;"),
        "draw_mode_row's check_x must be based on label_x plus the measured label width"
    );
}

/// BL3974: comments document the check's association with its row.
#[test]
fn bl3974_comment_references_association() {
    let src = include_str!("../src/draw.rs");
    assert!(
        src.contains("BL3738") && src.contains("BL4193"),
        "draw.rs comments must document both the BL3738 adjacency and the BL4193 trailing column"
    );
}
