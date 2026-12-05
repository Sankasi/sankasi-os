use super::*;
fn pixel(image: &Renderer, x: i32, y: i32) -> u32 {
    image.pixels()[(image.px(y) as u32 * image.size_px().0 + image.px(x) as u32) as usize]
}
#[test]
fn bl584_actual_settings_sidebar_window_and_inputs_follow_distinct_roles() {
    for mut theme in [
        Theme::dark(),
        Theme::light(),
        Theme::named("obsidian-black"),
        Theme::named("sankasi-silver"),
    ] {
        theme.x.insert("sidebar".into(), [22, 42, 62]);
        theme.x.insert("window".into(), [56, 76, 96]);
        theme.x.insert("input".into(), [91, 111, 131]);
        for scale in [1.0, 1.25, 2.0] {
            for unified in [false, true] {
                layout::set_unified(unified);
                let mut frame = Renderer::new_scaled_f(1040, 720, scale);
                let state = SettingsState::new();
                let mut font = FontCache::new(13.0);
                let mut icons = IconCache::new();
                let mut focus = FocusManager::new();
                if unified {
                    paint_unified(
                        &mut frame,
                        &mut Renderer::new(1, 1),
                        &theme,
                        &mut font,
                        &mut icons,
                        &state,
                        &mut focus,
                        None,
                        std::time::Instant::now(),
                    );
                } else {
                    draw_frame(
                        &mut frame, &theme, &mut font, &mut icons, &state, &mut focus,
                    );
                }
                assert_eq!(
                    pixel(&frame, 2, 719),
                    sankasi_toolkit::render::rgb_to_u32([22, 42, 62]),
                    "sidebar role scale={scale} unified={unified}"
                );
                assert_eq!(
                    pixel(&frame, 244, 600),
                    sankasi_toolkit::render::rgb_to_u32([56, 76, 96]),
                    "window role scale={scale} unified={unified}"
                );
                let (x, y) = if unified {
                    let (x, y, w, h) = layout::search_field();
                    (x + w - 10, y + h / 2)
                } else {
                    (220, 26)
                };
                assert_eq!(
                    pixel(&frame, x, y),
                    sankasi_toolkit::render::rgb_to_u32([91, 111, 131]),
                    "input role scale={scale} unified={unified}"
                );
            }
        }
    }
    layout::set_unified(false);
}
#[test]
fn bl584_actual_settings_search_selection_uses_selected_not_accent_wash() {
    let mut theme = Theme::dark();
    let selected = [36, 62, 99];
    theme.x.insert("selected".into(), selected);
    for scale in [1.0, 1.25, 2.0] {
        let mut state = SettingsState::new();
        for ch in "sound".chars() {
            state.search_append_char(ch);
        }
        let mut frame = Renderer::new_scaled_f(1040, 720, scale);
        frame.clear(theme.panel);
        search_view::draw(
            &mut frame,
            &theme,
            &mut FontCache::new(13.0),
            "sound",
            state.search_results(),
            0,
            None,
        );
        let y = search_view::row_top(0) + 30;
        assert_eq!(
            pixel(&frame, 900, y),
            sankasi_toolkit::render::rgb_to_u32(selected),
            "persistent selection must use the opaque role at {scale}"
        );
    }
}
