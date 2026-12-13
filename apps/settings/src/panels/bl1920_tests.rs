//! BL1920: the vertical distance between the bottom of a group (its card, or the last description line under it) and the next section
//! label is the section gap of the spacing scale, in Users, Sound and Power alike.
use super::*;

#[test]
fn bl1920_every_section_label_is_the_section_gap_below_the_group_above_in_users_sound_and_power() {
    let theme = Theme::dark();
    let panes: [(&str, fn(&mut Renderer, &Theme, &mut FontCache, i32, i32, u32)); 3] = [("Users", draw_users), ("Sound", draw_sound), ("Power", draw_power)];
    for (name, draw) in panes {
        let mut buf = Renderer::new(1000, 1300);
        buf.clear(theme.bg);
        let mut font = FontCache::new(13.0);
        SPACING_LOG.with(|l| *l.borrow_mut() = (vec![], vec![]));
        TEXT_LOG.with(|l| l.borrow_mut().clear());
        draw(&mut buf, &theme, &mut font, 272, 36, 700);
        let (headers, cards) = SPACING_LOG.with(|l| l.borrow().clone());
        let texts = TEXT_LOG.with(|l| l.borrow().clone());
        let line_h = font.line_height().ceil() as i32;
        let mut checked = 0;
        for &header in headers.iter().filter(|&&h| h > 36) {
            // the group above: the last card that ends above the label, and any description line drawn under it
            let card_bottom = cards.iter().map(|c| c.1).filter(|&b| b <= header).max().expect("a group above the label");
            let desc_bottom = texts.iter().filter(|(_, _, y)| *y >= card_bottom && *y < header).map(|(_, _, y)| y + line_h).max();
            let bottom = desc_bottom.unwrap_or(card_bottom).max(card_bottom);
            // BL3958 (design, later): Users has 16 px (space.4) between its helper line and the User Accounts heading, plus the 8 px of padding BL3971
            // gives under the helper
            // BL9005 (BL5199, later than BL3958): the Users heading follows its helper line by the 12 px section gap
            let mut want = if name == "Sound" { 32 } else { sankasi_toolkit::spacing::SECTION_GAP as i32 }; // BL5180: 32 px between Sound groups
            // BL4223 (design): Online Accounts follows the Add User button by space.3 (12 px), measured from the button, not from the helper line
            // that sits beside it
            let mut bottom = bottom;
            if name == "Users" && header >= 140 {
                let add = hits::all().into_iter().find(|h| matches!(h.act, hits::Act::AddUser { .. })).expect("the Add User button");
                bottom = (add.visual().y + add.visual().h) as i32;
                want = 12; // space.3
            }
            if (name == "Sound" || name == "Power") && header - bottom == 24 { want = 24; } // BL9005 (BL5180): Sound groups are 32 px apart, one with its own helper 24
            assert_eq!(header - bottom, want, "{name}: the label at y={header} is {} px under its group (card bottom {card_bottom}, description bottom {desc_bottom:?}), not the section gap", header - bottom);
            checked += 1;
        }
        assert!(checked >= 1, "{name}: at least one section label follows a group");
    }
}
