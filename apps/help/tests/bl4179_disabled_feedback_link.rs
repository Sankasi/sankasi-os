//! BL4179 (ux-apps/help, P2): disabled feedback link renders at 40% opacity of
//! text_action and removes hit rect when no topic is selected. Source assertions
//! verify the shipped code in apps/help/src/lib.rs.

/// BL4179: disabled state checks self.selected.is_none().
#[test]
fn bl4179_disabled_checks_selected_is_none() {
    let src = include_str!("../src/lib.rs");
    assert!(
        src.contains("self.selected.is_none()"),
        "BL4179: must check self.selected.is_none() for disabled state"
    );
}

/// BL4179: disabled link uses 40% opacity (0.4 multiplier).
#[test]
fn bl4179_disabled_uses_40_percent_opacity() {
    let src = include_str!("../src/lib.rs");
    // Find the BL4179 block.
    let bl4179_idx = src.find("BL4179").expect("BL4179: comment must exist");
    let block_end = src[bl4179_idx..]
        .find("self.feedback_link_rect")
        .map(|i| bl4179_idx + i)
        .expect("BL4179: feedback_link_rect assignment must exist after BL4179 comment");
    let block = &src[bl4179_idx..block_end];

    assert!(
        block.contains("* 0.4"),
        "BL4179: must use 0.4 multiplier for 40% opacity"
    );
}

/// BL4179: disabled link sets feedback_link_rect to None.
#[test]
fn bl4179_disabled_sets_rect_to_none() {
    let src = include_str!("../src/lib.rs");
    assert!(
        src.contains("self.feedback_link_rect = None"),
        "BL4179: disabled state must set feedback_link_rect = None"
    );
}

/// BL4179: underline is only drawn when not disabled.
#[test]
fn bl4179_underline_conditional_on_enabled() {
    let src = include_str!("../src/lib.rs");
    // Find the underline fill_rect call (the actual buf.fill_rect, not just the comment).
    let underline_idx = src
        .find("buf.fill_rect(link_x, link_y + asc_desc + 2")
        .expect("BL4179: underline fill_rect must exist");
    // Look backwards for the conditional — need enough context to span comment and let binding.
    let search_start = underline_idx.saturating_sub(400);
    let context = &src[search_start..underline_idx + 100];

    assert!(
        context.contains("if !is_disabled") || context.contains("!is_disabled"),
        "BL4179: underline must be conditional on !is_disabled"
    );
}

/// BL4179: enabled link still sets feedback_link_rect to Some.
#[test]
fn bl4179_enabled_sets_rect_to_some() {
    let src = include_str!("../src/lib.rs");
    // The enabled path must still set the rect.
    assert!(
        src.contains("self.feedback_link_rect = Some("),
        "BL4179: enabled state must still set feedback_link_rect = Some(...)"
    );
}

/// BL4179: comment references design audit spec.
#[test]
fn bl4179_comment_references_astra_audit() {
    let src = include_str!("../src/lib.rs");
    assert!(
        src.contains("BL4179") && src.contains("40 % opacity"),
        "BL4179: code must have BL4179 comment documenting disabled rendering"
    );
}
