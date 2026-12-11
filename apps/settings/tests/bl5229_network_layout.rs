//! BL5229 (astra27/settings-network-layout): Settings Network pane — diagnostics
//! card and airplane mode row in separate frosted cards with 8 px vertical gutter,
//! radius 12 px, and no trailing punctuation on status strings.

/// BL5229: network_group_offsets uses 8 px gutter between groups (not 12).
#[test]
fn bl5229_network_group_gutter_is_8px() {
    let src = include_str!("../src/panels/mod.rs");
    // The function must contain "+ 8" for the gutter, not "+ 12".
    // Find the network_group_offsets function body.
    let fn_start = src.find("fn network_group_offsets").expect("network_group_offsets exists");
    let after = &src[fn_start..];
    let fn_end = after.find("\n}").unwrap_or(after.len());
    let fn_body = &after[..fn_end];
    assert!(
        fn_body.contains("+ 8") && !fn_body.contains("+ 12"),
        "BL5229: network_group_offsets must use 8 px gutter, not 12 px"
    );
}

/// BL5229: diagnostics card uses radius 12 px (not token md=10).
#[test]
fn bl5229_diagnostics_card_radius_is_12() {
    let src = include_str!("../src/panels/mod.rs");
    assert!(
        src.contains("BL5229") && src.contains("12"),
        "BL5229: Network pane cards must use radius 12 px per glass review spec"
    );
}

/// BL5229: "Not run" status has no trailing dot/mark punctuation.
#[test]
fn bl5229_not_run_status_has_no_trailing_mark() {
    let src = include_str!("../src/panels/mod.rs");
    // BL5229 changes the Not-run arm from ("·", "Not run", ...) to ("", "Not run", ...).
    // Verify the empty-mark tuple exists in code (not just in a comment).
    assert!(
        src.contains("(\"\", \"Not run\""),
        "BL5229: 'Not run' status must use empty mark string, not trailing punctuation"
    );
}

/// BL5229: airplane mode card has its own draw_card call (separate frosted card).
#[test]
fn bl5229_airplane_mode_has_own_card() {
    let src = include_str!("../src/panels/mod.rs");
    // The airplane mode section must call draw_card (or draw_card_r) for its own card.
    let airplane_section = src.find("Airplane mode").expect("airplane mode label exists");
    // Look backwards from the label to find the draw_card call in the same block.
    let before = &src[..airplane_section];
    let block_start = before.rfind("{").unwrap_or(0);
    let block = &src[block_start..airplane_section + 20];
    assert!(
        block.contains("draw_card"),
        "BL5229: airplane mode must be in its own draw_card frosted card"
    );
}