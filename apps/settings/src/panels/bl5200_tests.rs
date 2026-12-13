//!​ BL5200 (loop47/settings-about): Settings About panel defect fixes.⁪
//!
//! Tests that:
//! 1. Identity card height accounts for expanded Technical details rows.
//! 2. Expanded Build rows do not overlap action buttons.
//! 3. Logo is flat (draw_mark_flat), not dimensional.
//! 4. Version summary wraps to 2 lines max (full build identity visible).
//! 5. Processor and Graphics wrap consistently at same column measure.

/// BL5200-1: identity card height grows when Technical details are expanded.
#[test]
fn bl5200_hero_height_accounts_for_expanded_details() {
    let src = include_str!("mod.rs");
    // Scope to draw_about_at function body only.
    let fn_start = src.find("pub(crate) fn draw_about_at(")
        .expect("draw_about_at exists");
    let fn_end = src[fn_start..].find("\npub(crate) fn ")
        .map(|i| fn_start + i)
        .unwrap_or(src.len());
    let body = &src[fn_start..fn_end];
    // Verify the hero_h calculation includes details_h.
    assert!(body.contains("details_h"),
        "BL5200: hero_h must compute details_h for expanded Technical details");
    // Verify hero_h uses details_h in its formula (not a fixed cap).
    assert!(body.contains("+ details_h"),
        "BL5200: hero_h formula must add details_h");
}

/// BL5200-2: expanded Build rows render below action buttons, not overlapping them.
#[test]
fn bl5200_expanded_build_rows_below_action_buttons() {
    let src = include_str!("mod.rs");
    // Scope to draw_about_at function body only.
    let fn_start = src.find("pub(crate) fn draw_about_at(")
        .expect("draw_about_at exists");
    let fn_end = src[fn_start..].find("\npub(crate) fn ")
        .map(|i| fn_start + i)
        .unwrap_or(src.len());
    let body = &src[fn_start..fn_end];
    // The Technical details *rendering* code (the block that draws the label)
    // must come after the CheckUpdates hit registration. Use the hit target
    // string which only appears in executable code, not comments.
    let action_pos = body.find("hits::add(tx, btn_y, 160, 36, Act::CheckUpdates)")
        .expect("CheckUpdates hit registration exists in draw_about_at");
    let details_draw_pos = body.find(r#"format!("{} Technical details""#)
        .expect("Technical details format string exists in draw_about_at");
    // BL5527 (newer than BL5200): the details are drawn ABOVE the buttons and the buttons sit at by + details_h + 8, below the expanded rows
    assert!(details_draw_pos < action_pos,
        "BL5200/BL5527: Technical details rendering comes BEFORE the CheckUpdates button, which sits below it (details={}, actions={})",
        details_draw_pos, action_pos);
}

/// BL5200-3: logo uses draw_mark_flat (flat ribbon knot), not a dimensional rendering.
#[test]
fn bl5200_logo_is_flat_not_dimensional() {
    let src = include_str!("mod.rs");
    assert!(src.contains("draw_mark_flat"),
        "BL5200: logo must use draw_mark_flat (flat ribbon knot)");
    // Verify no dimensional/glossy logo function is called in draw_about.
    let about_fn = src.find("pub(crate) fn draw_about(")
        .expect("draw_about exists");
    let about_end = src[about_fn..].find("\npub(crate) fn ")
        .unwrap_or(src.len() - about_fn);
    let about_body = &src[about_fn..about_fn + about_end];
    assert!(!about_body.contains("draw_mark_glossy"),
        "BL5200: draw_about must not use glossy/dimensional logo");
}

/// BL5200-4: version summary wraps to max 2 lines (full build identity visible).
#[test]
fn bl5200_version_summary_wraps_to_2_lines_max() {
    let src = include_str!("mod.rs");
    // The summary_lines call must limit to 2 lines.
    assert!(src.contains("text_lines_wrapped(font, &summary, max_vw, 2)"),
        "BL5200: version summary must wrap to max 2 lines");
}

/// BL5200-5: hardware values wrap consistently at same column measure.
#[test]
fn bl5200_hardware_values_wrap_consistently() {
    let src = include_str!("mod.rs");
    // All hardware values use the same cell_w - 2*pad measure for wrapping.
    assert!(src.contains("cell_w - 2 * pad"),
        "BL5200: hardware values must wrap at consistent column measure (cell_w - 2*pad)");
    // Wrapping capped at 2 lines for balanced information density.
    assert!(src.contains("text_lines_wrapped(font, val, cell_w - 2 * pad, 2)"),
        "BL5200: hardware values must cap wrapping at 2 lines");
}

/// BL5200-6: heading-to-logo and logo-to-card gaps are tight (8 px each).
#[test]
fn bl5200_heading_logo_card_gaps_are_tight() {
    let src = include_str!("mod.rs");
    let about_fn = src.find("pub(crate) fn draw_about(")
        .expect("draw_about exists");
    let about_end = src[about_fn..].find("\npub(crate) fn ")
        .unwrap_or(src.len() - about_fn);
    let about_body = &src[about_fn..about_fn + about_end];
    // The mark is drawn at y + 8, and below = 8 + mark + 8.
    assert!(about_body.contains("y + 8"),
        "BL5200: heading-to-logo gap must be 8 px");
    assert!(about_body.contains("8 + ABOUT_MARK_PX as i32 + 8"),
        "BL5200: logo-to-card gap must be 8 px");
}

/// BL5200-7: ABOUT_MARK_PX is 48 (flat icon size, not dimensional hero).
#[test]
fn bl5200_mark_size_is_48px() {
    assert_eq!(super::ABOUT_MARK_PX, 48,
        "BL5200: brand mark must be 48 px (flat icon size)");
}