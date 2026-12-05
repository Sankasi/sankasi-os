//! BL3965: About panel Copy full version button must sit within 8 px (space.2) of the
//! build version text. Design defect-hunt found ~40 px right-aligned gap detached the
//! inline action from its referent.

/// BL3965: Copy button is positioned relative to build text, not right-aligned.
#[test]
fn bl3965_copy_button_not_right_aligned() {
    let src = include_str!("../src/panels/mod.rs");
    let idx = src.find("BL3965").expect("BL3965 marker must exist");
    let context_end = (idx + 500).min(src.len());
    let context = &src[idx..context_end];
    assert!(
        !context.contains("x + w as i32 - 24 - cb_w"),
        "BL3965: Copy button must NOT be right-aligned (was x + w - 24 - cb_w)"
    );
}

/// BL4105 (ux-audit-2dec.md #17): Copy button uses 8 px gap (space.2) after shown_w.
#[test]
fn bl3965_copy_button_8px_gap() {
    let src = include_str!("../src/panels/mod.rs");
    // Search from the copy-gap BL4105 marker (not the hanging-indent one which appears earlier).
    let idx = src.find("Copy button sits 8 px").expect("BL4105 copy-gap marker must exist");
    let context_end = (idx + 500).min(src.len());
    let context = &src[idx..context_end];
    assert!(
        context.contains("shown_w + 8"),
        "BL4105: Copy button must use shown_w + 8 for the 8 px gap (space.2)"
    );
}

/// BL3965: Copy button position includes label_w offset.
#[test]
fn bl3965_copy_button_includes_label_offset() {
    let src = include_str!("../src/panels/mod.rs");
    let idx = src.find("BL3965").expect("BL3965 marker must exist");
    let context_end = (idx + 500).min(src.len());
    let context = &src[idx..context_end];
    assert!(
        context.contains("tx + label_w + shown_w"),
        "BL3965: Copy button must start at tx + label_w + shown_w"
    );
}

/// BL3965: BL3965 documentation present in code.
#[test]
fn bl3965_documented() {
    let src = include_str!("../src/panels/mod.rs");
    assert!(
        src.contains("BL3965"),
        "BL3965: code must document BL3965"
    );
}

/// BL3965: design defect-hunt reference in comment.
#[test]
fn bl3965_astra_reference() {
    let src = include_str!("../src/panels/mod.rs");
    let idx = src.find("BL3965").expect("BL3965 marker must exist");
    let context_end = (idx + 500).min(src.len());
    let context = &src[idx..context_end];
    assert!(
        context.contains("design") || context.contains("space.2"),
        "BL3965: comment must reference design review or space.2"
    );
}

/// BL3965: old right-alignment code is removed.
#[test]
fn bl3965_old_code_removed() {
    let src = include_str!("../src/panels/mod.rs");
    // The old line was: let cb_x = x + w as i32 - 24 - cb_w;
    // Search near the BL3965 marker to ensure it's gone
    let idx = src.find("BL3965").expect("BL3965 marker must exist");
    let context_start = idx.saturating_sub(100);
    let context_end = (idx + 600).min(src.len());
    let context = &src[context_start..context_end];
    assert!(
        !context.contains("w as i32 - 24 - cb_w"),
        "BL3965: old right-alignment formula must be removed"
    );
}

/// BL3965: Copy button still uses copy_w for width.
#[test]
fn bl3965_copy_button_width_preserved() {
    let src = include_str!("../src/panels/mod.rs");
    let idx = src.find("BL3965").expect("BL3965 marker must exist");
    let context_end = (idx + 500).min(src.len());
    let context = &src[idx..context_end];
    assert!(
        context.contains("let cb_w = copy_w"),
        "BL3965: Copy button width must still use copy_w"
    );
}

/// BL3965: shown_w variable is used (not discarded with let _ = shown_w).
#[test]
fn bl3965_shown_w_used() {
    let src = include_str!("../src/panels/mod.rs");
    let idx = src.find("BL3965").expect("BL3965 marker must exist");
    let context_end = (idx + 500).min(src.len());
    let context = &src[idx..context_end];
    assert!(
        !context.contains("let _ = shown_w"),
        "BL3965: shown_w must be used, not discarded"
    );
}

// ---------------------------------------------------------------------------
// BL4105 (ux-audit-2dec.md #17): 8 px copy-button gap; hanging indent for
// long hardware values. No gloss, glare or specular highlights.
// ---------------------------------------------------------------------------

/// BL4105: Build value continuation lines use hanging indent (8 px past value column).
#[test]
fn bl4105_hanging_indent_for_build_continuation_lines() {
    let src = include_str!("../src/panels/mod.rs");
    let idx = src.find("BL4105").expect("BL4105 marker must exist in panels/mod.rs");
    // Search a wider window to capture both the copy-gap and hanging-indent markers.
    let context_end = (idx + 1200).min(src.len());
    let context = &src[idx..context_end];
    assert!(
        context.contains("hang_indent"),
        "BL4105: code must define hang_indent for Build continuation lines"
    );
    assert!(
        context.contains("value_x + hang_indent"),
        "BL4105: continuation lines must offset by hang_indent from value_x"
    );
}

/// BL4105: hanging indent is 8 px (space.2).
#[test]
fn bl4105_hanging_indent_is_8px() {
    let src = include_str!("../src/panels/mod.rs");
    let idx = src.find("hang_indent").expect("hang_indent must exist");
    let context_end = (idx + 100).min(src.len());
    let context = &src[idx..context_end];
    assert!(
        context.contains("= 8"),
        "BL4105: hang_indent must be 8 px (space.2)"
    );
}

/// BL4105: first Build line has no extra indent (only continuation lines are indented).
#[test]
fn bl4105_first_build_line_not_indented() {
    let src = include_str!("../src/panels/mod.rs");
    let idx = src.find("hang_indent").expect("hang_indent must exist");
    let context_start = idx.saturating_sub(200);
    let context_end = (idx + 300).min(src.len());
    let context = &src[context_start..context_end];
    assert!(
        context.contains("if k == 0"),
        "BL4105: first line (k==0) must use value_x without indent"
    );
}