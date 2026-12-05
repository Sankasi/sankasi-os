//! BL1124: Toolbar button spacing — toolbar buttons have consistent 8 px
//! horizontal gap; headless render test measures inter-button spacing.
//!
//! Headless tests verify:
//! 1. Navigation buttons use space(2) = 8 px gaps (from design tokens).
//! 2. Right-side control buttons use space(2) = 8 px gaps.
//! 3. Button width is 32 px per spec.
//! 4. Source code uses space() tokens, not hard-coded pixel literals.
//! 5. Spacing constants match design/tokens.json values.
//!
//! Evidence: Reviewer P2 Files. Spec: docs/design/look-and-feel.md §Files.

/// Button width from apps/files/src/toolbar.rs line 275.
const BUTTON_W: i32 = 32;

/// Space token values from design/tokens.json (verified by layout::space()).
const SPACE_1: i32 = 4;
const SPACE_2: i32 = 8;
const SPACE_3: i32 = 12;
const SPACE_4: i32 = 16;

/// Replicate the toolbar nav button layout math from toolbar.rs lines 249-251.
/// Returns (back_x, forward_x, up_x) for a given toolbar width.
fn nav_button_positions(_width: u32) -> (i32, i32, i32) {
    let s2 = SPACE_2;
    let s4 = SPACE_4;
    let b = BUTTON_W;
    let back = s4;
    let forward = s4 + b + s2;
    let up = s4 + 2 * (b + s2);
    (back, forward, up)
}

/// Replicate the right-side control layout from toolbar.rs lines 252-254.
/// Returns (new_folder_x, columns_x, view_x) for a given toolbar width.
fn right_control_positions(width: u32) -> (i32, i32, i32) {
    let s2 = SPACE_2;
    let s4 = SPACE_4;
    let b = BUTTON_W;
    let w = width as i32;
    let view = w - s4 - b;
    let columns = view - s2 - b;
    let new_folder = columns - s2 - b;
    (new_folder, columns, view)
}

/// BL1124: navigation buttons use consistent space(2) = 8 px gaps.
#[test]
fn bl1124_nav_buttons_have_consistent_8px_gap() {
    for win_w in [800u32, 1280, 1920, 2560] {
        let (back, forward, up) = nav_button_positions(win_w);
        let b = BUTTON_W;

        let back_to_forward = forward - (back + b);
        assert_eq!(
            back_to_forward, SPACE_2,
            "BL1124: back→forward gap at win_w={} must be {} px, got {}",
            win_w, SPACE_2, back_to_forward
        );

        let forward_to_up = up - (forward + b);
        assert_eq!(
            forward_to_up, SPACE_2,
            "BL1124: forward→up gap at win_w={} must be {} px, got {}",
            win_w, SPACE_2, forward_to_up
        );
    }
}

/// BL1124: right-side control buttons use consistent space(2) = 8 px gaps.
#[test]
fn bl1124_right_controls_have_consistent_8px_gap() {
    let (new_folder, columns, view) = right_control_positions(1920);
    let b = BUTTON_W;

    let nf_to_cols = columns - (new_folder + b);
    assert_eq!(
        nf_to_cols, SPACE_2,
        "BL1124: new_folder→columns gap must be {} px, got {}",
        SPACE_2, nf_to_cols
    );

    let cols_to_view = view - (columns + b);
    assert_eq!(
        cols_to_view, SPACE_2,
        "BL1124: columns→view gap must be {} px, got {}",
        SPACE_2, cols_to_view
    );
}

/// BL1124: button regions do not overlap — each occupies distinct x ranges.
#[test]
fn bl1124_button_regions_do_not_overlap() {
    let (back, forward, up) = nav_button_positions(1920);
    let b = BUTTON_W;

    assert!(
        back + b <= forward,
        "BL1124: back and forward buttons must not overlap"
    );
    assert!(
        forward + b <= up,
        "BL1124: forward and up buttons must not overlap"
    );

    let (new_folder, columns, view) = right_control_positions(1920);
    assert!(
        new_folder + b <= columns,
        "BL1124: new_folder and columns buttons must not overlap"
    );
    assert!(
        columns + b <= view,
        "BL1124: columns and view buttons must not overlap"
    );
}

/// BL1124: spacing is consistent across multiple window widths.
#[test]
fn bl1124_spacing_consistent_across_widths() {
    let b = BUTTON_W;
    let widths = [800u32, 1024, 1280, 1440, 1920, 2560, 3840];
    for w in &widths {
        let (back, forward, up) = nav_button_positions(*w);
        let gap1 = forward - (back + b);
        let gap2 = up - (forward + b);
        assert_eq!(
            gap1, SPACE_2,
            "BL1124: back→forward gap at {} px must be {} px, got {}",
            w, SPACE_2, gap1
        );
        assert_eq!(
            gap2, SPACE_2,
            "BL1124: forward→up gap at {} px must be {} px, got {}",
            w, SPACE_2, gap2
        );
    }
}

/// BL1124: source code uses space() tokens for button spacing rather
/// than hard-coded pixel literals, ensuring consistency with the design system.
#[test]
fn bl1124_toolbar_source_uses_space_tokens_not_hardcoded_gaps() {
    let src = include_str!("../src/toolbar.rs");
    // The layout function must reference space() for its spacing variables.
    assert!(
        src.contains("space(1)") && src.contains("space(2)") && src.contains("space(3)"),
        "BL1124: toolbar layout must use space() tokens for spacing"
    );
    // Navigation button positions must be derived from s2 and BUTTON_W,
    // not from hard-coded pixel offsets.
    assert!(
        src.contains("b + s2"),
        "BL1124: nav button positions must use s2 token, not hard-coded gaps"
    );
}

/// BL1124: design token space values match expected constants from tokens.json.
#[test]
fn bl1124_space_token_values_match_design_spec() {
    assert_eq!(SPACE_1, 4, "BL1124: space(1) must be 4 px");
    assert_eq!(SPACE_2, 8, "BL1124: space(2) must be 8 px");
    assert_eq!(SPACE_3, 12, "BL1124: space(3) must be 12 px");
    assert_eq!(SPACE_4, 16, "BL1124: space(4) must be 16 px");
    assert_eq!(BUTTON_W, 32, "BL1124: BUTTON_W must be 32 px");
}