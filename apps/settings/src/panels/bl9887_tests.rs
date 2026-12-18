//! BL9887 (owner/settings-mac-accessibility): the Accessibility pane opens with the macOS landing page - the
//! information card and the Vision / Physical and Motor / Hearing rows - each row a drill-down to the pane holding the
//! Linux-supported equivalent, and Sankasi's own controls stay reachable under the same headings.
use super::*;

fn draw(theme: &Theme) -> Vec<(String, i32, i32)> {
    TEXT_BOXES.with(|l| l.borrow_mut().clear());
    SECTION_TOPS.with(|t| t.borrow_mut().clear());
    crate::panels::clear_section_tops_for_test();
    hits::clear();
    let mut pane = Renderer::new(900, 2400);
    pane.clear(theme.bg);
    draw_accessibility_for_test(&mut pane, theme, &mut FontCache::new(13.0), 272, 16, 596);
    TEXT_BOXES.with(|l| l.borrow().iter().map(|(t, x, y, _, _)| (t.to_string(), *x, *y)).collect())
}

/// The y of the first drawn occurrence of `needle`.
fn y_of(texts: &[(String, i32, i32)], needle: &str) -> i32 {
    texts
        .iter()
        .find(|(t, ..)| t == needle)
        .map(|(_, _, y)| *y)
        .unwrap_or_else(|| panic!("{needle:?} is not drawn: {:?}", texts.iter().map(|(t, ..)| t).collect::<Vec<_>>()))
}

#[test]
fn bl9887_the_information_card_starts_the_page() {
    for theme in [Theme::dark(), Theme::light()] {
        let texts = draw(&theme);
        let title = y_of(&texts, "Accessibility");
        // the description covers the five abilities and the Learn more… link follows it in the card
        assert!(y_of(&texts, "Personalize Sankasi in ways that work best for you with accessibility features for") < y_of(&texts, "Learn more\u{2026}"),
            "the description comes before the link");
        assert!(texts.iter().any(|(t, ..)| t.starts_with("vision, hearing, motor, speech, and cognition")), "the description's continuation");
        assert!(title < y_of(&texts, "Vision") && title < 100, "the information card is at the top of the page");
        // the link is the pane's help topic
        assert!(hits::all().iter().any(|h| matches!(h.act, Act::LearnMore(ref p) if p == "accessibility")), "the card's Learn more\u{2026} opens the pane's help");
    }
}

#[test]
fn bl9887_the_vision_and_motor_rows_are_in_the_macos_order() {
    let texts = draw(&Theme::dark());
    let rows = accessibility_mac::VISION.iter().chain(accessibility_mac::MOTOR.iter()).map(|r| r.label);
    let mut last = y_of(&texts, "Accessibility");
    for row in rows {
        let y = y_of(&texts, row);
        assert!(y > last, "{row:?} is not in order after {last}");
        last = y;
    }
    assert!(y_of(&texts, "Physical and Motor") > y_of(&texts, "Vision"), "the groups are in order");
    // the chevron of every row is a control that opens a destination
    let acts = hits::all();
    for row in accessibility_mac::VISION.iter().chain(accessibility_mac::MOTOR.iter()).chain(accessibility_mac::HEARING.iter()) {
        let hit = acts.iter().find(|h| matches!(h.act, Act::A11yOpen(p, sec) if p == row.pane && sec == row.section))
            .unwrap_or_else(|| panic!("{} has no row target to {}", row.label, row.pane));
        assert!(hit.x + hit.w >= 272 + 596 - 20, "{}'s row target reaches the right end of the card, where the chevron is", row.label);
    }
}

#[test]
fn bl9887_every_row_icon_resolves() {
    // a blank tile (BL10006) is a defect: every icon of every row must exist in the theme
    for (icon, found) in accessibility_mac::row_icons_resolve() {
        assert!(found, "the icon {icon:?} of a macOS row does not resolve in the theme");
    }
    assert!(sankasi_toolkit::icon_theme::render_scaled("chevron-right-symbolic", 14, 1, [100, 100, 100]).is_some(), "the disclosure chevron must exist");
}

#[test]
fn bl9887_a_row_click_opens_its_destination() {
    let _texts = draw(&Theme::dark());
    let row = hits::all().into_iter().find(|h| matches!(h.act, Act::A11yOpen("Mouse", None))).expect("the Pointer Control row's target");
    assert_eq!(row.h, 44, "the row is a 44 px target");
    let hit = hits::at(row.x + 300, row.y + row.h / 2).expect("a click in the row's own band lands on it");
    let row_hit = hit.clone();
    assert!(matches!(row_hit, Act::A11yOpen("Mouse", None)), "{row_hit:?}");
    hits::perform(&hit).unwrap();
    // the host's route: the pane label, then the section within it
    assert_eq!(crate::panels::take_pending_a11y_row(), Some(("Mouse", None)));
    // every row's destination pane exists in the shipped pane list
    for r in accessibility_mac::VISION.iter().chain(accessibility_mac::MOTOR.iter()).chain(accessibility_mac::HEARING.iter()) {
        let pane = crate::state::PANELS.iter().find(|p| p.label() == r.pane);
        assert!(pane.is_some(), "{}: the pane {:?} does not exist", r.label, r.pane);
    }
}

#[test]
fn bl9887_sankasi_controls_stay_under_their_heading() {
    let texts = draw(&Theme::dark());
    // the landing rows come first, Sankasi's own controls follow the same headings
    let zoom_row = hits::all().into_iter().find(|h| matches!(h.act, Act::A11yOpen("Accessibility", Some("Vision"))) && h.y > 200).map(|h| h.y).expect("the Zoom row");
    let screen_reader_setting = hits::all().into_iter().find(|h| h.act == Act::ScreenReader).map(|h| h.y).expect("the Screen reader switch");
    let _ = &texts;
    assert!(screen_reader_setting > zoom_row + 400, "the switch follows the rows (row {zoom_row}, switch {screen_reader_setting})");
    // the deep link of a row that has an equivalent lands on a heading the pane really draws: a section no draw
    // paints would be held forever by BL5030's hold, so every named section is checked against a drawn pane
    let (groups, tops) = crate::panels::a11y_order();
    assert_eq!(groups, ["Vision", "Physical and Motor", "Hearing"]);
    for (row, _heading) in [("Screen Reader", "Screen reader"), ("Zoom", "Zoom"), ("Motion", "Reduce motion")] {
        let r = accessibility_mac::VISION.iter().find(|r| r.label == row).unwrap();
        assert!(r.ours.is_some(), "{row} names the control it consolidates");
    }
    let named: Vec<&str> = accessibility_mac::VISION.iter()
        .chain(accessibility_mac::MOTOR.iter())
        .chain(accessibility_mac::HEARING.iter())
        .filter_map(|r| r.section)
        .collect();
    assert!(!named.is_empty(), "the rows deep link into the pane");
    for section in &named {
        assert!(crate::panels::section_top(section).is_some(), "the row's deep link to {section:?} has no heading in the drawn pane: {tops:?}");
    }
}
