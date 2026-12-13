//! BL4753 (design loop 7, the test machine core review): the notification centre presents
//! counts, tabs and history unambiguously — the group heading spells its count
//! ("App · N notifications", not a bare "App · N"), the hidden-count label
//! beside the History button does not repeat the word "History", and the tab
//! labels are drawn at 14 px (up from 13) so they are not tiny.

#[test]
fn bl4753_the_group_heading_spells_its_count_and_the_hidden_label_says_where_older_ones_are() {
    let h = crate::popover_data::notif_group_heading("Tour", 50);
    assert_eq!(h, "Tour \u{b7} 50 notifications", "BL4753: the count must carry its unit so 'Tour · 50' is never ambiguous");
    let l = crate::popover_data::notif_hidden_label(150);
    assert_eq!(l, "150 older");
    assert!(!l.contains("History"), "BL4753: no competing 'History' word beside the History button");
    assert!(!l.starts_with('+'), "and never a bare +N");
}

#[test]
fn bl4753_the_tab_labels_are_drawn_at_14_px_not_13() {
    let src = include_str!("today_draw.rs");
    let start = src.find("pub fn draw_tabs_on(").expect("draw_tabs_on must exist");
    let body = &src[start..start + 3000];
    assert!(
        body.contains("14.0, Weight::MEDIUM"),
        "BL4753: the Notifications/Today tab labels must draw at 14 px Medium"
    );
    assert!(
        !body.contains("13.0, Weight::MEDIUM"),
        "BL4753: no 13 px tab label remains (the review called the tab text tiny)"
    );
}

#[test]
fn bl4753_the_shipped_group_row_draws_the_spelled_out_count_tail() {
    let src = include_str!("draw.rs");
    assert!(
        src.contains("notifications\", v.count);"),
        "BL4753: draw_notif_group_row must paint the spelled-out count tail"
    );
}
/// BL5103 (loop23/notif-history-layout): the footer is ONE expandable control - the hidden count
/// joined to the History header ("150 older · History") - so the count and the destination read
/// as a single thing to press, and the shipped painter draws it centred on one footer pill.
#[test]
fn bl5103_the_hidden_count_is_joined_to_the_history_header_as_one_control() {
    let l = crate::popover_data::notif_history_joined_label(150);
    // BL5289: separator changed from middle dot to em dash with double spaces for clearer typographic separation.
    assert_eq!(l, "150 older  \u{2014}  History");
    assert!(l.starts_with("150 older"), "the count leads: {l}");
    assert!(l.ends_with("History"), "the destination closes it: {l}");
    // the shipped painter draws the joined label on one footer pill (no separate count text)
    let src = include_str!("draw.rs");
    let start = src.find("BL5103: ONE expandable control").expect("the BL5103 footer branch must exist");
    let body = &src[start..start + 600];
    assert!(body.contains("notif_history_joined_label"), "the footer draws the joined label");
    assert!(!body[..400].contains("notif_history_row"), "no separate count + button row remains");
}
