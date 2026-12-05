//! BL3997: Notification history/count no-overlap regression fix — source
//! assertions verifying that the History button and "+N more" count share one
//! row with space.3 (12 px) gap instead of overlapping vertically.

/// BL3997: draw.rs has BL3997 comment documenting the no-overlap fix.
#[test]
fn bl3997_comment_present() {
    let src = include_str!("../src/draw.rs");
    assert!(
        src.contains("BL3997") && src.contains("space.3"),
        "draw.rs must have BL3997 comment referencing space.3 gap"
    );
}

/// BL3997: the old separate "+N more in the history" draw call is removed.
#[test]
fn bl3997_old_separate_count_removed() {
    let src = include_str!("../src/draw.rs");
    assert!(
        !src.contains("+{} more in the history"),
        "old standalone '+N more in the history' draw must be removed"
    );
}

/// BL3997: count label uses shortened "+{} more" format (no "in the history").
#[test]
fn bl3997_count_label_shortened() {
    let src = include_str!("../src/draw.rs");
    assert!(
        src.contains("\"+{} more\""),
        "count label must be '+N more' without 'in the history'"
    );
}

/// BL3997: History button x-position is computed from count_w + 12.0 gap.
#[test]
fn bl3997_button_x_uses_gap() {
    let src = include_str!("../src/draw.rs");
    assert!(
        src.contains("count_w + 12.0"),
        "History button x must be hx + count_w + 12.0 (space.3 gap)"
    );
}

/// BL3997: History button width accounts for count label and gap.
#[test]
fn bl3997_button_width_accounts_for_count() {
    let src = include_str!("../src/draw.rs");
    assert!(
        src.contains("hw - count_w - 12.0"),
        "History button width must be hw - count_w - 12.0"
    );
}

/// BL3997: both count and button use same y (hy) — single row, no overlap.
#[test]
fn bl3997_single_row_same_y() {
    let src = include_str!("../src/draw.rs");
    // The count draw and button draw should both use `hy` from notif_history_rect
    let bl3997_start = src.find("BL3997").unwrap_or(0);
    let bl3997_block = &src[bl3997_start..bl3997_start.min(src.len()).saturating_add(1200)];
    // Count label drawn at hy
    assert!(
        bl3997_block.contains(", hy, count_w, hh,"),
        "count label must be drawn at hy (same row as History button)"
    );
    // Button drawn at hy too
    assert!(
        bl3997_block.contains(", hy, btn_w, hh,"),
        "History button must be drawn at hy (same row as count label)"
    );
}

/// BL3997: notif_history_rect is still called to get the shared row position.
#[test]
fn bl3997_uses_notif_history_rect() {
    let src = include_str!("../src/draw.rs");
    assert!(
        src.contains("notif_history_rect(pw, ph)"),
        "must still call notif_history_rect for the shared row position"
    );
}

/// BL3997: else branch draws full-width History button when no hidden items.
#[test]
fn bl3997_else_branch_full_width() {
    let src = include_str!("../src/draw.rs");
    // The else branch after the `if lay.hidden > 0` block draws History at full width.
    // Verify both the else keyword and the full-width draw call exist in draw.rs.
    assert!(
        src.contains("} else {") && src.contains("draw_text_centred_weight(state, &mut pixmap, hx, hy, hw, hh, \"History\""),
        "else branch must draw full-width History button when hidden == 0"
    );
}

/// BL3997: measure_width is used to size the count label.
#[test]
fn bl3997_measure_width_for_count() {
    let src = include_str!("../src/draw.rs");
    assert!(
        src.contains("measure_width(&count_label)"),
        "must measure count label width to compute button position"
    );
}

/// BL3997: comment references the BL3987 regression cause.
#[test]
fn bl3997_comment_references_regression() {
    let src = include_str!("../src/draw.rs");
    assert!(
        src.contains("BL3987") && src.contains("overlap"),
        "BL3997 comment must reference the BL3987 overlap regression"
    );
}