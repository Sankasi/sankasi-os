use super::*;

#[test]
fn bl1357_real_toast_actions_and_dismiss_targets_are_at_least_28px() {
    let store = NotificationStore::new_ephemeral();
    store.add_full(
        "Firefox".into(),
        "Download complete".into(),
        "file.pdf saved".into(),
        String::new(),
        model::Urgency::Normal,
        vec!["open".into(), "Open file".into()],
        -1,
    );
    for theme in [Theme::dark(), Theme::light()] {
        let mut frame = Renderer::new(layer_ui::SURFACE_W, layer_ui::SURFACE_H);
        let mut font = FontCache::new(13.);
        draw_toasts_at(
            &mut frame,
            &theme,
            &mut font,
            &store,
            &std::collections::HashMap::new(),
        );
        let card = layer_ui::card_rects_full(1, layer_ui::SURFACE_W, &[1000], false, &[], &[ACTION_EXTRA_H])[0];
        let (x, y, w, h) = toast_action_rects(card, &[font.measure("Open file") as i32])[0];
        assert!(w >= 28 && h >= 28);
        let stride = frame.size().0;
        let baseline =
            frame.pixels()[((card.1 + 40) as u32 * stride + card.0 as u32 + card.2 / 2) as usize];
        let painted_rows = (y..y + h as i32)
            .filter(|py| {
                frame.pixels()[(*py as u32 * stride + x as u32 + w / 2) as usize] != baseline
            })
            .count();
        // BL2555: a ghost button paints only its label (no fill), inside a 28 px tall hit rectangle
        assert!(h >= 28 && w >= 28, "the action's hit rectangle is {w}x{h}");
        assert!(
            painted_rows >= 8,
            "the action label only paints {painted_rows} rows"
        );
        let (cx, cy, cw, ch) = toast_close_rect(card);
        let xs: Vec<_> = (cx - 10..cx + cw as i32 + 10)
            .filter(|px| layer_ui::hit_card(*px, cy + ch as i32 / 2, &[card]) == Some((0, true)))
            .collect();
        let ys: Vec<_> = (cy - 10..cy + ch as i32 + 10)
            .filter(|py| layer_ui::hit_card(cx + cw as i32 / 2, *py, &[card]) == Some((0, true)))
            .collect();
        assert!(
            xs.len() >= 28 && ys.len() >= 28,
            "actual dismiss dispatch is {}x{}",
            xs.len(),
            ys.len()
        );
    }
}
