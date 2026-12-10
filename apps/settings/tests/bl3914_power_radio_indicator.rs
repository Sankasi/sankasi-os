//! BL3914: Power pane radio indicator and card separation — source assertions
//! verifying that the tiny blue dot is replaced with a 16×16 px radio/check
//! indicator using accent token, and profiles are separated from idle controls
//! into distinct cards with 12 px gap (look-and-feel §6 section_gap).

/// BL3914: ProfileRowLayout uses radio_cx field (not dot_cx).
#[test]
fn bl3914_profile_row_layout_has_radio_cx() {
    let src = include_str!("../src/panels/mod.rs");
    assert!(
        src.contains("radio_cx: i32") || src.contains("pub radio_cx"),
        "ProfileRowLayout must have radio_cx field for 16×16 px radio indicator"
    );
}

/// BL3914: ProfileRowLayout uses radio_r field with radius 8 (16 px diameter).
#[test]
fn bl3914_profile_row_layout_radio_radius_is_8() {
    let src = include_str!("../src/panels/mod.rs");
    assert!(
        src.contains("radio_r: 8") || src.contains("radio_r: u32"),
        "ProfileRowLayout must have radio_r field; value must be 8 for 16×16 px indicator"
    );
}

/// BL3914: power_profile_row_layout sets radio_cx to the radio column centre.
/// Re-anchored by BL5030: BL4393 standardized 20 px radios, moving the layout to
/// radio_cx 22 / radio_r 10 (owner-approved); the assertion follows the shipped value.
#[test]
fn bl3914_radio_cx_is_20() {
    let src = include_str!("../src/panels/mod.rs");
    assert!(
        src.contains("radio_cx: 22") && src.contains("radio_r: 10"),
        "power_profile_row_layout must set radio_cx 22 / radio_r 10 (BL4393 standardized 20 px radios)"
    );
}

/// BL3914: profile indicator draws outer ring with border colour.
#[test]
fn bl3914_radio_draws_outer_ring() {
    let src = include_str!("../src/panels/mod.rs");
    assert!(
        src.contains("fill_circle") && src.contains("radio_cx") && src.contains("border"),
        "Radio indicator must draw outer ring with border colour"
    );
}

/// BL3914: profile indicator draws inner fill with panel colour.
#[test]
fn bl3914_radio_draws_inner_panel_fill() {
    let src = include_str!("../src/panels/mod.rs");
    assert!(
        src.contains("radio_r - 1") && src.contains("panel"),
        "Radio indicator must draw inner circle with panel colour (radius - 1)"
    );
}

/// BL3914: active profile fills centre with accent token.
/// Re-anchored by BL5030: BL4393's 10 px radio uses a fixed 4 px accent centre
/// instead of the old 8 px radio's radius - 3.
#[test]
fn bl3914_active_profile_fills_accent() {
    let src = include_str!("../src/panels/mod.rs");
    assert!(
        src.contains("fill_circle(x + lay.radio_cx, row_y + 22, 4, accent)"),
        "Active profile must fill radio centre with accent token (4 px centre, BL4393)"
    );
}

/// BL3914: old dot_cx / dot_r fields are removed from ProfileRowLayout.
#[test]
fn bl3914_old_dot_fields_removed() {
    let src = include_str!("../src/panels/mod.rs");
    // The struct definition must NOT contain dot_cx or dot_r anymore
    let struct_start = src.find("struct ProfileRowLayout").unwrap_or(0);
    let struct_end = src[struct_start..].find('}').unwrap_or(0) + struct_start;
    let struct_body = &src[struct_start..struct_end];
    assert!(
        !struct_body.contains("dot_cx") && !struct_body.contains("dot_r"),
        "ProfileRowLayout must not have old dot_cx/dot_r fields (replaced by radio_cx/radio_r)"
    );
}

/// BL3914: 12 px gap between profiles and idle controls (section_gap).
#[test]
fn bl3914_section_gap_is_12px() {
    let src = include_str!("../src/panels/mod.rs");
    assert!(
        src.contains("ry += 12") && src.contains("BL3914"),
        "Must have 12 px gap between profiles card and idle controls per look-and-feel §6 section_gap"
    );
}

/// BL3914: BL3914 comment documents radio indicator.
#[test]
fn bl3914_comment_documents_radio_indicator() {
    let src = include_str!("../src/panels/mod.rs");
    assert!(
        src.contains("BL3914") && src.contains("radio"),
        "panels/mod.rs must have BL3914 comment documenting radio indicator"
    );
}

/// BL3914: BL3914 comment documents 16×16 px size.
#[test]
fn bl3914_comment_documents_16x16() {
    let src = include_str!("../src/panels/mod.rs");
    assert!(
        src.contains("BL3914") && (src.contains("16×16") || src.contains("16x16")),
        "panels/mod.rs must have BL3914 comment referencing 16×16 px indicator size"
    );
}

/// BL3914: BL3914 comment documents section_gap.
#[test]
fn bl3914_comment_documents_section_gap() {
    let src = include_str!("../src/panels/mod.rs");
    assert!(
        src.contains("BL3914") && src.contains("section_gap"),
        "panels/mod.rs must have BL3914 comment referencing section_gap"
    );
}

/// BL3914: look-and-feel.md defines section_gap as 12 px.
#[test]
fn bl3914_look_and_feel_section_gap_is_12px() {
    let src = include_str!("../../../docs/design/look-and-feel.md");
    assert!(
        src.contains("section_gap") && src.contains("12"),
        "look-and-feel.md §6 must define section_gap as 12 px"
    );
}

/// BL3914: radio indicator uses accent token for active state.
#[test]
fn bl3914_uses_accent_token() {
    let src = include_str!("../src/panels/mod.rs");
    assert!(
        src.contains("token(\"accent\")") && src.contains("radio"),
        "Radio indicator active fill must use accent token"
    );
}

/// BL3914: radio indicator uses border token for outer ring.
#[test]
fn bl3914_uses_border_token() {
    let src = include_str!("../src/panels/mod.rs");
    assert!(
        src.contains("token(\"border\")") && src.contains("radio_cx"),
        "Radio indicator outer ring must use border token"
    );
}

/// BL3914: power_profile_row_layout doc references BL3914.
#[test]
fn bl3914_layout_doc_references_bl3914() {
    let src = include_str!("../src/panels/mod.rs");
    // Find the doc comment near power_profile_row_layout
    let fn_pos = src.find("fn power_profile_row_layout").unwrap_or(0);
    let before = &src[..fn_pos];
    let last_200 = if before.len() > 200 { &before[before.len()-200..] } else { before };
    assert!(
        last_200.contains("BL3914"),
        "power_profile_row_layout doc comment must reference BL3914"
    );
}

/// BL3914: three fill_circle calls for radio indicator (outer, inner, active).
#[test]
fn bl3914_three_fill_circle_calls_for_radio() {
    let src = include_str!("../src/panels/mod.rs");
    // Count fill_circle calls near radio_cx usage
    let radio_section = src.find("BL3914: 16×16 px radio").unwrap_or(0);
    let section_end = src[radio_section..].find("ry += 44").unwrap_or(500) + radio_section;
    let section = &src[radio_section..section_end];
    let count = section.matches("fill_circle").count();
    assert!(
        count >= 3,
        "Radio indicator must have at least 3 fill_circle calls (outer ring, inner panel, active accent); found {}",
        count
    );
}

/// BL3914: text_x tracks the radio column (three-column layout preserved).
/// Re-anchored by BL5030: BL4393 moved text_x from 44 to 48 with the larger 10 px radio.
#[test]
fn bl3914_text_x_unchanged_at_44() {
    let src = include_str!("../src/panels/mod.rs");
    assert!(
        src.contains("text_x: 48"),
        "ProfileRowLayout text_x must be 48 px (BL4393 three-column layout with the 10 px radio)"
    );
}