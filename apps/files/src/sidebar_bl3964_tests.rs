//! BL3964 (design defect-hunt review of g039e6d70e): the Files sidebar leads each group of built-in rows with an overline label
//! (11 / 14 px, weight 600, +8 % tracking, from the toolkit overline role) and keeps 12 px above the label from the group above.

use super::*;
#[test]
fn bl3964_history_and_utilities_labels_head_their_groups_with_a_12px_top_margin() {
    // BL4401: tools start collapsed; expand them so the UTILITIES header is visible.
    let mut s = Sidebar::new();
    s.tools_expanded = true;
    let heads = s.group_headers();
    let names: Vec<&str> = heads.iter().map(|h| h.1).collect();
    assert_eq!(names, ["HISTORY", "UTILITIES"], "the built-in rows are grouped under HISTORY and UTILITIES");
    assert_eq!(s.places[heads[0].0].label, "Recent");
    assert_eq!(s.places[heads[1].0].label, "Overview");
    // 12 top margin + 14 label line + 4 to the rows
    assert_eq!(GROUP_HEADER_H, 12 + 14 + 4);
    // the row slot below a label moves down by one label height per label above it
    assert_eq!(s.group_offset(heads[0].0 - 1), 0);
    assert_eq!(s.group_offset(heads[0].0), GROUP_HEADER_H);
    assert_eq!(s.group_offset(heads[1].0), 2 * GROUP_HEADER_H);
    assert_eq!(s.places_card_h(), card_height(s.collections_start() as u32) as i32 + 2 * GROUP_HEADER_H);
}

#[test]
fn bl3964_row_hit_testing_follows_the_labels() {
    let mut s = Sidebar::new();
    let heads = s.group_headers();
    for i in 0..s.collections_start() {
        let top = i as i32 * 36 + s.group_offset(i);
        assert_eq!(s.place_row_at(top), Some(i), "row {i} top");
        assert_eq!(s.place_row_at(top + 35), Some(i), "row {i} bottom");
    }
    // a label strip belongs to no row
    let strip = heads[0].0 as i32 * 36 + s.group_offset(heads[0].0 - 1);
    assert_eq!(s.place_row_at(strip), None);
    assert_eq!(s.place_row_at(strip + GROUP_HEADER_H - 1), None);
    assert_eq!(s.place_row_at(strip + GROUP_HEADER_H), Some(heads[0].0));
    // clicking the middle of Recent selects Recent
    let y = 24 + 12 + heads[0].0 as i32 * 36 + s.group_offset(heads[0].0) + 18;
    let p = s.click(y);
    assert_eq!(p.as_deref(), Some("sankasi://recent"));
}

#[test]
fn bl3964_labels_are_painted_in_the_overline_role() {
    let theme = Theme::dark();
    let s = Sidebar::new();
    let mut buf = Renderer::new(232, 1000);
    buf.clear(theme.bg);
    s.draw(&mut buf, &theme, &mut FontCache::new(13.0), &mut sankasi_toolkit::icons::IconCache::new(), 0, 232, None);
    let heads = s.group_headers();
    // BL4837: the muted ink the labels paint is tuned to 4.5:1 against the
    // sidebar card backing, so the expectation uses the same tune as draw.
    let surface = theme.token("sidebar_card").unwrap_or_else(|| sidebar_card_fallback(&theme));
    let muted = sankasi_toolkit::render::rgb_to_u32(sankasi_ui::theme::tune_contrast(theme.token("mut").unwrap_or(theme.mut_), surface, 4.5));
    for (k, (idx, _)) in heads.iter().enumerate() {
        let label_y = 24 + 12 + *idx as i32 * 36 + k as i32 * GROUP_HEADER_H + 12;
        let n = (label_y..label_y + 14).flat_map(|y| (24..120).map(move |x| (x, y))).filter(|&(x, y)| buf.pixels()[(y as u32 * 232 + x as u32) as usize] == muted).count();
        assert!(n > 20, "label {k} paints muted ink in its 14 px line ({n})");
    }
    let r = sankasi_toolkit::typography::Role::Overline;
    assert_eq!((r.size(), r.line(), r.weight()), (11.0, 14.0, 600), "overline role: 11/14, weight 600");
}
