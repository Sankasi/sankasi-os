//! BL3952 (design a3q2 spec 5): 24 px (space.6) between the accent section's bottom (the "Selected: ..." label's line) and the TEXT SIZE heading.
use super::*;

#[test]
fn bl3952_the_text_size_heading_is_24_px_under_the_accent_label_line() {
    for theme in [Theme::dark(), Theme::light()] {
        TEXT_LOG.with(|l| l.borrow_mut().clear());
        SECTION_TOPS.with(|t| t.borrow_mut().clear());
        let mut buf = Renderer::new(900, 900);
        buf.clear(theme.bg);
        let mut font = FontCache::new(13.0);
        draw_appearance(&mut buf, &theme, &mut font, 272, 16, 596);
        let label_y = TEXT_LOG.with(|l| l.borrow().iter().find(|(t, _, _)| t.starts_with("Selected: ")).map(|r| r.2)).expect("the accent label");
        let heading_y = SECTION_TOPS.with(|t| t.borrow().iter().find(|(n, _)| n.eq_ignore_ascii_case("TEXT SIZE")).map(|r| r.1)).expect("the TEXT SIZE heading");
        let line = font.line_height().ceil() as i32;
        assert_eq!(heading_y - (label_y + line), 24, "24 px from the label line's bottom to the next heading");
    }
}
