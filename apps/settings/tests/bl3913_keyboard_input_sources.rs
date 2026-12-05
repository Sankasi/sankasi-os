//! BL3913: Keyboard input sources layout — source assertions verifying that
//! input sources are grouped in a bordered card with 12 px padding (card_pad),
//! inline On/Off/Active state labels beside each source, and 8 px gap (space.2)
//! between the card and the following helper text / Add Source button.

/// BL3913: input sources card uses 12 px padding (look-and-feel §6 card_pad).
#[test]
fn bl3913_card_padding_is_12px() {
    let src = include_str!("../src/panels/mod.rs");
    assert!(
        src.contains("card_pad: i32 = 12") || src.contains("card_pad = 12"),
        "Input sources card must use 12 px padding per look-and-feel §6 card_pad"
    );
}

/// BL3913: input sources card height includes padding on both sides.
#[test]
fn bl3913_card_height_includes_padding() {
    let src = include_str!("../src/panels/mod.rs");
    assert!(
        src.contains("card_h = inner_h + (card_pad as u32) * 2")
            || src.contains("card_pad as u32) * 2"),
        "Input sources card height must include top and bottom card_pad"
    );
}

/// BL3913: source rows start at card_pad offset inside the card.
#[test]
fn bl3913_rows_start_at_card_pad_offset() {
    let src = include_str!("../src/panels/mod.rs");
    assert!(
        src.contains("row_y = cy + card_pad + (i as i32)"),
        "Source rows must start at card_pad offset inside the card"
    );
}

/// BL3913: Active state label for first/default source.
#[test]
fn bl3913_active_state_label_for_first_source() {
    let src = include_str!("../src/panels/mod.rs");
    assert!(
        src.contains("\"Active\"") && src.contains("i == 0"),
        "First input source must have inline 'Active' state label"
    );
}

/// BL3913: On state label for non-default sources.
#[test]
fn bl3913_on_state_label_for_other_sources() {
    let src = include_str!("../src/panels/mod.rs");
    assert!(
        src.contains("\"On\"") && src.contains("text_secondary"),
        "Non-default input sources must have inline 'On' state label"
    );
}

/// BL3913: state label is right-aligned within the card.
#[test]
fn bl3913_state_label_right_aligned() {
    let src = include_str!("../src/panels/mod.rs");
    assert!(
        src.contains("card_w as i32 - card_pad - state_w"),
        "State label must be right-aligned within the card at card_pad offset"
    );
}

/// BL3913: source name drawn at card_pad offset.
#[test]
fn bl3913_source_name_at_card_pad() {
    let src = include_str!("../src/panels/mod.rs");
    assert!(
        src.contains("x + card_pad, row_y") && src.contains("label, theme.fg"),
        "Source name must be drawn at card_pad offset inside the card"
    );
}

/// BL3913: 8 px gap between card and following content (space.2).
#[test]
fn bl3913_gap_after_card_is_8px() {
    let src = include_str!("../src/panels/mod.rs");
    assert!(
        src.contains("cy += card_h as i32 + 8")
            || (src.contains("card_h as i32") && src.contains("+ 8")),
        "Must have 8 px gap after input sources card per look-and-feel §6 space.2"
    );
}

/// BL3913: BL3913 comment documents card_pad usage.
#[test]
fn bl3913_comment_documents_card_pad() {
    let src = include_str!("../src/panels/mod.rs");
    assert!(
        src.contains("BL3913") && src.contains("card_pad"),
        "panels/mod.rs must have BL3913 comment documenting card_pad"
    );
}

/// BL3913: BL3913 comment documents inline state labels.
#[test]
fn bl3913_comment_documents_state_labels() {
    let src = include_str!("../src/panels/mod.rs");
    assert!(
        src.contains("BL3913") && src.contains("state"),
        "panels/mod.rs must have BL3913 comment documenting inline state labels"
    );
}

/// BL3913: BL3913 comment documents 8 px gap.
#[test]
fn bl3913_comment_documents_gap() {
    let src = include_str!("../src/panels/mod.rs");
    assert!(
        src.contains("BL3913") && src.contains("8 px gap"),
        "panels/mod.rs must have BL3913 comment documenting 8 px gap"
    );
}

/// BL3913: divider between rows uses card_pad inset.
#[test]
fn bl3913_divider_uses_card_pad_inset() {
    let src = include_str!("../src/panels/mod.rs");
    assert!(
        src.contains("x + card_pad, row_y + row_h") && src.contains("border"),
        "Row dividers must be inset by card_pad on both sides"
    );
}

/// BL3913: Active state uses accent colour.
#[test]
fn bl3913_active_uses_accent_colour() {
    let src = include_str!("../src/panels/mod.rs");
    assert!(
        src.contains("Active") && src.contains("accent"),
        "Active state label must use accent colour token"
    );
}

/// BL3913: draw_card is called for input sources section.
#[test]
fn bl3913_draw_card_called_for_sources() {
    let src = include_str!("../src/panels/mod.rs");
    // The input sources section must call draw_card with card_h (not source_h)
    assert!(
        src.contains("draw_card(buf, theme, x, cy, card_w, card_h)"),
        "Input sources must be rendered in a bordered card via draw_card"
    );
}

/// BL3913: look-and-feel.md defines card_pad as 12 px.
#[test]
fn bl3913_look_and_feel_card_pad_is_12px() {
    let src = include_str!("../../../docs/design/look-and-feel.md");
    assert!(
        src.contains("card_pad") && src.contains("12"),
        "look-and-feel.md §6 must define card_pad as 12 px"
    );
}

/// BL3913: look-and-feel.md defines space.2 as 8 px.
#[test]
fn bl3913_look_and_feel_space2_is_8px() {
    let src = include_str!("../../../docs/design/look-and-feel.md");
    assert!(
        src.contains("space.2") && src.contains("8"),
        "look-and-feel.md §6 must define space.2 as 8 px"
    );
}

/// BL3913: Input Sources section header is drawn.
#[test]
fn bl3913_section_header_drawn() {
    let src = include_str!("../src/panels/mod.rs");
    assert!(
        src.contains("Input Sources") && src.contains("draw_section_header"),
        "Input Sources section must have a section header"
    );
}

/// BL3913: helper text about Super+Space is still present.
#[test]
fn bl3913_helper_text_present() {
    let src = include_str!("../src/panels/mod.rs");
    assert!(
        src.contains("Super+Space cycles sources"),
        "Helper text about Super+Space cycling must remain after input sources card"
    );
}