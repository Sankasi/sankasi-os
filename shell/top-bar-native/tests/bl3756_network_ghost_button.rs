//! BL3756: Rewrite bl2050 for ghost button style — source assertions verifying
//! that the Wi-Fi Network settings button has no outline at rest (BL4048),
//! hover produces a fill wash, and keyboard focus ring geometry is correct.

/// BL3756: bl2048_tests.rs has BL3756 comment documenting ghost button rewrite.
#[test]
fn bl3756_comment_present_in_test_file() {
    let src = include_str!("../src/bl2048_tests.rs");
    assert!(
        src.contains("BL3756") && src.contains("ghost"),
        "bl2048_tests.rs must have BL3756 comment about ghost button rewrite"
    );
}

/// BL3756: #[ignore] attribute is removed from bl2050 test (test is now active).
#[test]
fn bl3756_ignore_attribute_removed() {
    let src = include_str!("../src/bl2048_tests.rs");
    // Find the bl2050 function and verify no #[ignore] immediately precedes it
    let fn_marker = "fn bl2050_the_resting_outline_is_one_px_and_the_focus_ring_is_a_separate_2px_band_outside_it_only_when_focused";
    let fn_pos = src.find(fn_marker).expect("bl2050 test function must exist");
    // Check the 200 chars before the function for #[ignore]
    let preceding = &src[fn_pos.saturating_sub(200)..fn_pos];
    assert!(
        !preceding.contains("#[ignore"),
        "BL3756: #[ignore] must be removed from bl2050 test"
    );
}

/// BL3756: test verifies ghost button has NO outline at rest (panel colour at edge).
#[test]
fn bl3756_test_checks_no_outline_at_rest() {
    let src = include_str!("../src/bl2048_tests.rs");
    let fn_start = src.find("fn bl2050_the_resting_outline").unwrap_or(0);
    let fn_end = src[fn_start..].find("\n}").unwrap_or(3000) + fn_start;
    let fn_body = &src[fn_start..fn_end];
    assert!(
        fn_body.contains("no outline") || fn_body.contains("NO outline"),
        "BL3756: test must verify ghost button has no outline at rest"
    );
}

/// BL3756: test verifies hover produces distinct fill wash.
#[test]
fn bl3756_test_checks_hover_fill() {
    let src = include_str!("../src/bl2048_tests.rs");
    let fn_start = src.find("fn bl2050_the_resting_outline").unwrap_or(0);
    let fn_end = src[fn_start..].find("\n}").unwrap_or(3000) + fn_start;
    let fn_body = &src[fn_start..fn_end];
    assert!(
        fn_body.contains("hover") && fn_body.contains("fill"),
        "BL3756: test must verify hover produces a fill wash"
    );
}

/// BL3756: test verifies keyboard focus ring is 2 px band outside button.
#[test]
fn bl3756_test_checks_focus_ring_geometry() {
    let src = include_str!("../src/bl2048_tests.rs");
    let fn_start = src.find("fn bl2050_the_resting_outline").unwrap_or(0);
    let fn_end = src[fn_start..].find("\n}").unwrap_or(3000) + fn_start;
    let fn_body = &src[fn_start..fn_end];
    assert!(
        fn_body.contains("ring") && fn_body.contains("2 px"),
        "BL3756: test must verify focus ring is exactly 2 px"
    );
}

/// BL3756: old outline-width assertion is removed (ghost has no outline).
#[test]
fn bl3756_old_outline_width_assertion_removed() {
    let src = include_str!("../src/bl2048_tests.rs");
    let fn_start = src.find("fn bl2050_the_resting_outline").unwrap_or(0);
    let fn_end = src[fn_start..].find("\n}").unwrap_or(3000) + fn_start;
    let fn_body = &src[fn_start..fn_end];
    assert!(
        !fn_body.contains("resting outline is 1 logical px wide"),
        "BL3756: old 1px outline width assertion must be removed for ghost button"
    );
}

/// BL3756: test uses LinkState::Rest, LinkState::Hover states.
#[test]
fn bl3756_test_uses_link_states() {
    let src = include_str!("../src/bl2048_tests.rs");
    let fn_start = src.find("fn bl2050_the_resting_outline").unwrap_or(0);
    let fn_end = src[fn_start..].find("\n}").unwrap_or(3000) + fn_start;
    let fn_body = &src[fn_start..fn_end];
    assert!(
        fn_body.contains("LinkState::Rest") && fn_body.contains("LinkState::Hover"),
        "BL3756: test must use LinkState::Rest and LinkState::Hover"
    );
}

/// BL3756: draw_network_link is the shipped rendering path for the ghost button.
#[test]
fn bl3756_draw_network_link_is_shipped_path() {
    let src = include_str!("../src/draw.rs");
    assert!(
        src.contains("fn draw_network_link") || src.contains("pub fn draw_network_link"),
        "draw_network_link must exist as the shipped rendering path for network settings button"
    );
}