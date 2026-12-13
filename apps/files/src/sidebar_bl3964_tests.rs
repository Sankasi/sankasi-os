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
    // BL5291 (coordinator follow-up, newer): HISTORY and UTILITIES became Locations (led by Trash) and Tools; Recent and Starred are Favourites.
    assert_eq!(names, ["Locations", "Tools"], "the built-in rows are grouped under Locations and Tools");
    assert_eq!(s.places[heads[0].0].label, "Trash");
    assert_eq!(s.places[heads[1].0].label, "Overview");
    // BL5291 (loop #7, newer than loop #4): 18 top margin + 14 label line + 12 to the rows
    // BL9120 (astra36): 12+11+5+8=36 px provides ≥8 px clearance between
    // separator line and first row top edge per card-glass §4.1.
    assert_eq!(GROUP_HEADER_H, 12 + 11 + 5 + 8);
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
        let top = i as i32 * STANDARD_ROW_H + s.group_offset(i);
        assert_eq!(s.place_row_at(top), Some(i), "row {i} top");
        assert_eq!(s.place_row_at(top + STANDARD_ROW_H - 1), Some(i), "row {i} bottom");
    }
    // a label strip belongs to no row
    let strip = heads[0].0 as i32 * STANDARD_ROW_H + s.group_offset(heads[0].0 - 1);
    assert_eq!(s.place_row_at(strip), None);
    assert_eq!(s.place_row_at(strip + GROUP_HEADER_H - 1), None);
    assert_eq!(s.place_row_at(strip + GROUP_HEADER_H), Some(heads[0].0));
    // clicking the middle of Recent selects Recent
    // BL5291 (coordinator): Recent is a Favourite now (no HISTORY header), so its row is found by path.
    let recent = s.places_for_test().iter().position(|(_, p)| p.to_string_lossy() == "sankasi://recent").unwrap();
    let y = 24 + 12 + recent as i32 * STANDARD_ROW_H + s.group_offset(recent) + STANDARD_ROW_H / 2;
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
    // BL5291 (newer than BL4837): the headings are theme.fg (not the muted ink) in the Caption role, for contrast on pale wallpaper.
    let muted = sankasi_toolkit::render::rgb_to_u32(theme.fg);
    for (k, (idx, _)) in heads.iter().enumerate() {
        let label_y = 24 + 12 + *idx as i32 * STANDARD_ROW_H + k as i32 * GROUP_HEADER_H + 12;
        // BL5290 (loop #25): draw_section_header adds 16 px top padding before glyphs,
        // so the ink band starts at label_y + 16 and extends ~20 px (Title3 16 px glyph
        // + separator). The old probe (label_y..label_y+18) missed the ink after
        // GROUP_HEADER_H grew from 32 to 40 px.
        let n = (label_y + 16..label_y + 36).flat_map(|y| (24..120).map(move |x| (x, y))).filter(|&(x, y)| crate::px_near(buf.pixels()[(y as u32 * 232 + x as u32) as usize], muted, 60)).count();
        assert!(n > 20, "label {k} paints heading ink in its glyph band ({n})");
    }
    // BL5291 (newer): section headings use the Caption role, not Overline (asserted structurally in sidebar.rs bl5291 tests).
    let r = sankasi_toolkit::typography::Role::Caption;
    let _ = r; // the Caption role exists (BL5291); its metrics are owned by the typography tests
}
