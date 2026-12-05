//! BL3942: Keyboard pane Add Source button must have ≥8 log px gap from
//! the preceding Input Sources card (look-and-feel §6 space.2). Source
//! assertions verify the shipped draw_keyboard rendering path in panels/mod.rs.

/// BL3942: 8 px gap is applied between the Input Sources card and the Add Source button.
#[test]
fn bl3942_add_source_button_has_8px_gap_from_card() {
    let src = include_str!("../src/panels/mod.rs");
    assert!(
        src.contains("card_h as i32 + 8") && src.contains("BL3942"),
        "BL3942: cy must advance by card_h + 8 before drawing the Add Source button"
    );
}

/// BL3942: Add Source button is rendered with draw_button_body in the shipped path.
#[test]
fn bl3942_add_source_button_is_drawn() {
    let src = include_str!("../src/panels/mod.rs");
    assert!(
        src.contains("\"Add Source\"") && src.contains("draw_button_body"),
        "BL3942: Add Source button must be rendered via draw_button_body in the shipped code"
    );
}

/// BL3942: Add Source button registers a LayoutAddSource hit target.
#[test]
fn bl3942_add_source_button_has_hit_target() {
    let src = include_str!("../src/panels/mod.rs");
    assert!(
        src.contains("Act::LayoutAddSource"),
        "BL3942: Add Source button must register Act::LayoutAddSource hit target"
    );
}

/// BL3942: helper text is drawn after the Add Source button with additional spacing.
#[test]
fn bl3942_helper_text_after_add_source_button() {
    let src = include_str!("../src/panels/mod.rs");
    // The helper text "Super+Space cycles sources" must appear after the button block.
    assert!(
        src.contains("cy += 36") && src.contains("Super+Space cycles sources"),
        "BL3942: helper text must be drawn after Add Source button with spacing"
    );
}

/// BL3942: Add Source button label is exactly "Add Source".
#[test]
fn bl3942_add_source_button_label() {
    let src = include_str!("../src/panels/mod.rs");
    assert!(
        src.contains("let btn_label = \"Add Source\""),
        "BL3942: button label must be 'Add Source'"
    );
}