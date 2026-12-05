use super::*;

#[test]
fn bl1357_real_store_category_pill_and_click_rows_are_28px() {
    for theme in [Theme::dark(), Theme::light()] {
        for scale in [1., 1.25, 2.] {
            let state = state::StoreState::new_for_test();
            let mut frame = Renderer::new_scaled_f(1200, 800, scale);
            ui_browse::draw(std::time::Instant::now(),
                &mut frame,
                &theme,
                &mut FontCache::new(13.),
                0,
                0,
                1200,
                800,
                &state,
            );
            let top = browse_model::CAT_Y;
            let px = |x: i32, y: i32| {
                frame.pixels()
                    [frame.px(y) as usize * frame.size_px().0 as usize + frame.px(x) as usize]
            };
            let painted = (top - 8..top + 36)
                .filter(|y| px(104, *y) != px(4, *y))
                .count();
            assert!(
                painted >= 28,
                "selected category paints only {painted} rows at {scale}"
            );
            let hit = (top - 8..top + 36)
                .filter(|y| browse_model::category_at(104, *y, 5) == Some(0))
                .count();
            assert!(
                hit >= 28,
                "first category has only {hit} independently clickable rows"
            );
            let next = (top + 20..top + 70)
                .filter(|y| browse_model::category_at(104, *y, 5) == Some(1))
                .count();
            assert!(next >= 28, "next category has only {next} rows");
        }
    }
}
