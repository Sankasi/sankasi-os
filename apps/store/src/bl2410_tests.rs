//! BL2410 (as superseded by BL3962 and then BL3720, design uplift plan section 8 item 2): the Install pill of the featured banner is inline with
//! the title row, 16 px from the banner's right edge, a 96 x 32 pill; the banner is 120 px (BL3992) with 24 px of padding above its content.

use crate::browse_model;

/// The banner's layout from draw_featured(): overline y+24, title y+38 (24), subtitle y+62 (16), tagline y+78 (16, bottom y+94), bottom padding 26.
/// The pill is 32 px, centred on the title row (y+34 .. y+66), inside the banner and keeping its 24 px padding.
#[test]
fn bl2410_featured_install_button_is_inline_with_the_title_row_inside_the_banner() {
    assert_eq!(browse_model::FEATURED_H, 120, "BL3992: the compact banner");
    for win_w in [800u32, 1024, 1200, 1440, 1920] {
        let (fx, fy, fw, fh) = browse_model::featured_rect_w(win_w);
        let (bx, by, bw, bh) = browse_model::featured_button_rect_w(win_w);
        assert_eq!(by + bh / 2, fy + 38 + 12, "the pill is centred on the title row at {win_w}");
        assert_eq!(bx + bw, fx + fw - 16, "16 px from the right edge at {win_w}");
        assert!(by >= fy + 24 && by + bh <= fy + fh - 24, "the pill keeps the 24 px padding at {win_w}: {by}..{} in {fy}..{}", by + bh, fy + fh);
    }
}

/// The button rect is 96 x 32.
#[test]
fn bl2410_featured_button_has_correct_size() {
    let (bx, _by, bw, bh) = browse_model::featured_button_rect_w(1200);
    let (fx, _fy, fw, _fh) = browse_model::featured_rect_w(1200);
    assert_eq!((bw, bh), (96, 32), "Install pill size");
    assert!(bx > fx + 96 && bx + bw <= fx + fw, "right of the text column and inside the banner");
}

/// The content block (overline y+24 to tagline bottom y+94) keeps at least the 24 px padding above and below inside the 120 px banner.
#[test]
fn bl2410_featured_content_block_keeps_its_padding_in_the_banner() {
    let (_fx, _fy, _fw, fh) = browse_model::featured_rect_w(1200);
    let (top, bottom) = (24, fh - 94);
    assert!(top >= 24 && bottom >= 24, "padding above {top}, below {bottom}");
}
