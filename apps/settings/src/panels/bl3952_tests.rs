//! BL3952 (design a3q2 spec 5): 24 px (space.6) between a section's last text line and the next section heading.
//! BL9881 (owner/settings-mac-appearance-pane) replaced the accent section and its "Selected: ..." label with
//! the macOS Theme / Windows sections: the colour caption's line bottom carries the 24 px gap into the Windows
//! heading, and the WINDOWS section's last row line into the TEXT SIZE heading.

use super::*;

/// BL3952 retargeted by BL9881 (owner/settings-mac-appearance-pane): the Theme section's last line is the colour
/// caption, 24 px (space.6) under the circles' card; the WINDOWS heading follows one section gap under the last
/// Theme card's bottom, so the heading is 24 px (space.6) below the section's last card.
#[test]
fn bl3952_the_windows_heading_follows_the_theme_section() {
    for theme in [Theme::dark(), Theme::light()] {
        let saved = crate::desktop_config::load().accent_multicolor;
        for multicolor in [false, true] {
            crate::desktop_config::update(|c| c.accent_multicolor = multicolor).unwrap();
            TEXT_LOG.with(|l| l.borrow_mut().clear());
            SECTION_TOPS.with(|t| t.borrow_mut().clear());
            let mut buf = Renderer::new(900, 900);
            buf.clear(theme.bg);
            let mut font = FontCache::new(13.0);
            draw_appearance(&mut buf, &theme, &mut font, 272, 16, 596);
            let caption = if multicolor { "Multicolor" } else { "Blue" };
            let line = |t: &str| TEXT_LOG.with(|l| l.borrow().iter().find(|(x, _, _)| x == t).map(|r| r.2)).unwrap_or_else(|| panic!("the {t} line"));
            // The circles' card holds the "Color" label and the circles; the caption names the colour 4 px under it.
            let color = line("Color");
            let caption_y = line(caption);
            assert!(caption_y > color, "the {caption} caption sits under the Color row ({color} -> {caption_y})");
            // The Theme section's last card is the Folder color row: WINDOWS follows 24 px (space.6) below it.
            let folder = line("Folder color");
            let windows = SECTION_TOPS.with(|t| t.borrow().iter().find(|(n, _)| n.eq_ignore_ascii_case("WINDOWS")).map(|r| r.1)).expect("the WINDOWS heading");
            assert_eq!(windows - (folder + CONTROL_ROW_HEIGHT as i32), 24, "24 px (space.6) from the Theme section's last card ({folder}) to WINDOWS {windows}");
        }
        crate::desktop_config::update(|c| c.accent_multicolor = saved).unwrap();
    }
}

/// BL9881 (owner/settings-mac-appearance-pane) retargeted: the WINDOWS section's card ends 24 px (space.6)
/// under the Sidebar icon size row, and the TEXT SIZE heading follows one section gap under the card.
#[test]
fn bl3952_the_windows_section_is_one_section_gap_tall() {
    for theme in [Theme::dark(), Theme::light()] {
        TEXT_LOG.with(|l| l.borrow_mut().clear());
        SECTION_TOPS.with(|t| t.borrow_mut().clear());
        let mut buf = Renderer::new(900, 900);
        buf.clear(theme.bg);
        let mut font = FontCache::new(13.0);
        draw_appearance(&mut buf, &theme, &mut font, 272, 16, 596);
        let top = |name: &str| SECTION_TOPS.with(|t| t.borrow().iter().find(|(n, _)| n.eq_ignore_ascii_case(name)).map(|r| r.1)).expect(name);
        let row_y = TEXT_LOG.with(|l| l.borrow().iter().find(|(t, _, _)| t == "Sidebar icon size").map(|r| r.2)).expect("the Sidebar icon size row");
        let windows = top("WINDOWS");
        let text_size = top("TEXT SIZE");
        // The heading sits section_h() above its card, and the row is the card's first line (its top).
        let card_top = windows + section_h();
        assert_eq!(card_top, row_y, "the WINDOWS card's first row sits section_h() under the heading");
        // The section ends 24 px (space.6) under the row's last pixel: the card's bottom is the row's bottom.
        assert_eq!(text_size - (card_top + CONTROL_ROW_HEIGHT as i32), 24, "24 px from the WINDOWS card's bottom to TEXT SIZE");
    }
}
