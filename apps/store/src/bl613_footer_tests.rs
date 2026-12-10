use super::*;
use sankasi_toolkit::titlebar::Buttons;

/// BL613 (moved by BL1959): the last-updated time is painted in the title row, in the Refresh group on its left, and never covers the
/// Refresh control; a new timestamp changes its actual pixels.
#[test]
fn bl613_last_updated_time_is_painted_in_the_refresh_group_and_does_not_cover_refresh() {
    let theme = Theme::dark();
    let mut font = FontCache::new(13.0);
    let mut state = StoreState::new_for_test();
    state.active_tab = state::Tab::Installed;
    // BL5114: the stamp is relative wording in the local zone ("today at …"), so the test
    // anchors on now and shifts the fetch by an hour — the label and its pixels change.
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_secs();
    state.catalog_status.fetched_at = Some(std::time::UNIX_EPOCH + std::time::Duration::from_secs(now - 3_600));
    let b = Buttons::default();
    let label = state.last_updated_label();
    assert!(label.starts_with("Updated "), "{label}");
    let mut actual = Renderer::new(720, 480);
    actual.clear([1, 2, 3]);
    ui_titlebar::draw(&mut actual, &theme, &mut font, &state, b);
    let right = ui_titlebar::last_updated_right(&state, 720, b);
    let width = font.measure(&label).ceil() as i32;
    let refresh = ui_titlebar::actions(&state, 720, b).into_iter().find(|(a, _)| *a == ui_titlebar::Action::Refresh).unwrap().1;
    assert!(right <= ui_titlebar::actions(&state, 720, b).last().unwrap().1 .0, "the text ends before the actions begin");
    assert!(right <= refresh.0, "and before Refresh");
    // the same text drawn on its own matches the title row's pixels where it is
    let mut expected = Renderer::new(720, 480);
    expected.clear(theme.token("panel").unwrap_or(theme.panel));
    sankasi_toolkit::text::draw_text_baseline(&mut expected, &mut font, right - width, 19, &label, theme.mut_);
    for y in 6..24usize {
        let (a, e) = (&actual.pixels()[y * 720 + (right - width) as usize..y * 720 + right as usize], &expected.pixels()[y * 720 + (right - width) as usize..y * 720 + right as usize]);
        assert_eq!(a, e, "last-updated glyphs at row {y}");
    }
    let before = actual.pixels().to_vec();
    state.catalog_status.fetched_at = Some(std::time::UNIX_EPOCH + std::time::Duration::from_secs(now - 7_200));
    let mut later = Renderer::new(720, 480);
    later.clear([1, 2, 3]);
    ui_titlebar::draw(&mut later, &theme, &mut font, &state, b);
    assert!(before != later.pixels().to_vec(), "changing the timestamp must change its pixels");
}
