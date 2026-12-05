//! BL3920: calendar popover gap and nav arrow sizing per design strict review.
//! - Vertical gap between grid and full-date text is 12 px (look-and-feel §6 section_gap)
//! - Nav arrow hit target is 28×28 px with visible glyph (look-and-feel §1.3 pointer target)

/// BL3920: SPACE_STEP is 12 px per look-and-feel §6 section_gap.
#[test]
fn bl3920_space_step_is_12() {
    let src = include_str!("../src/popover_data.rs");
    assert!(
        src.contains("pub const SPACE_STEP: f32 = 12.0"),
        "BL3920: SPACE_STEP must be 12.0 px (was 8.0)"
    );
}

/// BL3920: SPACE_STEP documents BL3920 reference.
#[test]
fn bl3920_space_step_documented() {
    let src = include_str!("../src/popover_data.rs");
    let idx = src.find("SPACE_STEP").expect("SPACE_STEP must exist");
    let doc_start = idx.saturating_sub(300);
    let context = &src[doc_start..idx + 50];
    assert!(
        context.contains("BL3920"),
        "BL3920: SPACE_STEP must document BL3920"
    );
}

/// BL3920: CAL_NAV_H is 28 px per look-and-feel §1.3 pointer target.
#[test]
fn bl3920_nav_hit_target_is_28() {
    let src = include_str!("../src/popover_data.rs");
    assert!(
        src.contains("pub const CAL_NAV_H: f32 = 28.0"),
        "BL3920: CAL_NAV_H must be 28.0 px for pointer target"
    );
}

/// BL3920: cal_nav_rects uses CAL_NAV_H for both width and height (square hit target).
#[test]
fn bl3920_nav_rects_are_square() {
    let src = include_str!("../src/popover_data.rs");
    let idx = src.find("pub fn cal_nav_rects").expect("cal_nav_rects must exist");
    let end = src[idx..].find("\n}").unwrap_or(300);
    let body = &src[idx..idx + end];
    assert!(
        body.contains("CAL_NAV_H, CAL_NAV_H"),
        "BL3920: cal_nav_rects must use CAL_NAV_H for both w and h (28x28 square)"
    );
}

/// BL3920: nav arrows use visible Unicode glyphs (‹ and ›).
#[test]
fn bl3920_nav_arrows_have_visible_glyphs() {
    let src = include_str!("../src/calendar_panel.rs");
    assert!(
        src.contains("\\u{2039}") && src.contains("\\u{203A}"),
        "BL3920: nav arrows must use visible Unicode glyphs ‹ (U+2039) and › (U+203A)"
    );
}

/// BL3920: nav arrows are drawn with SEMIBOLD weight for visibility.
#[test]
fn bl3920_nav_arrows_semibold() {
    let src = include_str!("../src/calendar_panel.rs");
    let idx = src.find("\\u{2039}").expect("nav glyph must exist");
    let context_end = (idx + 200).min(src.len());
    let context = &src[idx..context_end];
    assert!(
        context.contains("SEMIBOLD"),
        "BL3920: nav arrows must be drawn with SEMIBOLD weight"
    );
}

/// BL3920: calendar_rhythm uses SPACE_STEP for date_top offset.
#[test]
fn bl3920_calendar_rhythm_uses_space_step() {
    let src = include_str!("../src/popover_data.rs");
    let idx = src.find("pub fn calendar_rhythm").expect("calendar_rhythm must exist");
    let end = src[idx..].find("\n}").unwrap_or(300);
    let body = &src[idx..idx + end];
    assert!(
        body.contains("SPACE_STEP"),
        "BL3920: calendar_rhythm must use SPACE_STEP for grid-to-date gap"
    );
}

/// BL3920: cal_nav_hit provides ±4 px slack around the 28x28 target.
#[test]
fn bl3920_nav_hit_has_slack() {
    let src = include_str!("../src/popover_data.rs");
    let idx = src.find("pub fn cal_nav_hit").expect("cal_nav_hit must exist");
    let end = src[idx..].find("\n}").unwrap_or(300);
    let body = &src[idx..idx + end];
    assert!(
        body.contains("4.0"),
        "BL3920: cal_nav_hit must provide slack around the hit target"
    );
}