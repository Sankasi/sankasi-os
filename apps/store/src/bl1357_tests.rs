use super::*;

/// BL1357 asked for 28 px category rows in the legacy sidebar. BL5597 put the v3 sidebar on every page: its rows are 36 px capsules on an 8 px gutter
/// (browse_model::v3_nav_rows), and the selected row paints exactly its capsule, which is exactly where its clicks land.
#[test]
fn bl1357_real_store_category_pill_and_click_rows_are_28px() {
    use crate::browse_model::{v3_nav_at, v3_nav_rows, V3Nav, V3_NAV_GUTTER, V3_NAV_ROW_H};
    for theme in [Theme::dark(), Theme::light()] {
        for scale in [1., 1.25, 2.] {
            let mut state = state::StoreState::new_for_test();
            state.active_tab = state::Tab::Updates;
            let mut frame = Renderer::new_scaled_f(1200, 800, scale);
            ui_updates::draw(&mut frame, &theme, &mut FontCache::new(13.), 0, 0, 1200, 800, &state);
            let (_, r) = *v3_nav_rows().iter().find(|(n, _)| *n == V3Nav::Updates).unwrap();
            let px = |x: i32, y: i32| {
                frame.pixels()[frame.px(y) as usize * frame.size_px().0 as usize + frame.px(x) as usize]
            };
            let painted = (r.1 - 8..r.1 + r.3 + 8).filter(|y| px(r.0 + r.2 / 2, *y) != px(4, *y)).count();
            assert!(painted >= (V3_NAV_ROW_H - 2) as usize, "the selected row paints only {painted} rows at {scale}");
            let hit = (r.1 - 12..r.1 + r.3 + 12).filter(|y| v3_nav_at(r.0 + r.2 / 2, *y) == Some(V3Nav::Updates)).count();
            assert_eq!(hit as i32, V3_NAV_ROW_H, "the Updates row has exactly its capsule as clickable rows");
            let gutter = (r.1 - V3_NAV_GUTTER..r.1).filter(|y| v3_nav_at(r.0 + r.2 / 2, *y).is_none()).count();
            assert_eq!(gutter as i32, V3_NAV_GUTTER - 0, "an 8 px gutter above it takes no click");
        }
    }
}
