//! BL3925 (the Install button beside the summary) was superseded by BL3962 and then BL3720 (design uplift plan section 8 item 2): the pill is inline
//! with the title row at the banner's right, a fixed 96 x 32 rect that no longer depends on the summary text. The source-text checks of the old
//! placement are gone; the geometry is measured by apps/store/src/bl2410_tests.rs and browse_model::tests::bl3995_*.

const BROWSE_MODEL: &str = include_str!("../src/browse_model.rs");
const UI_BROWSE: &str = include_str!("../src/ui_browse.rs");

/// The summary-relative button of BL3925 is gone: no `featured_button_gap` and no summary width in the button position.
#[test]
fn bl3925_the_button_does_not_depend_on_the_summary_width() {
    assert!(!BROWSE_MODEL.contains("featured_button_gap"), "no summary-relative gap");
    assert!(!UI_BROWSE.contains("base_bx + summary_w"), "no summary-relative x");
}

/// The pill is the 96 x 32 `featured_button_rect_w` rect, the one the drawing and the click handler share.
#[test]
fn bl3925_draw_featured_and_the_click_use_the_same_button_rect() {
    assert!(BROWSE_MODEL.contains("(x + w - 16 - 96, y + 34, 96, btn_h)"), "96 wide, 32 tall (btn_h)");
    assert!(UI_BROWSE.contains("featured_button_rect_w(win_w)"), "the drawing takes the shared rect");
}
