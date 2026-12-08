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