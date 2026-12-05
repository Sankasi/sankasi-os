//! BL3578: the Interface Font Size setting (desktop.json font_size) is the top bar's text size: the bar shapes and draws its labels at the
//! theme's body size times the setting over 13 px, and a change of the setting is followed (`State::follow_font_size`, called each second
//! by the look timer, takes the same `body_px`).
use crate::state::body_px;
use crate::text::TextRenderer;
use sankasi_ui::font_scale::set_override;
use sankasi_ui::theme::Theme;
use tiny_skia::Pixmap;

/// The widest ink column of `text` drawn by a bar text renderer shaped at the body size the setting gives.
fn ink_right(text: &str) -> (f32, u32) {
    let theme = Theme::named("dark");
    let mut tr = TextRenderer::new(13.0);
    tr.set_body_size(body_px(&theme));
    let mut pm = Pixmap::new(400, 40).unwrap();
    pm.fill(tiny_skia::Color::from_rgba8(0, 0, 0, 255));
    let buffer = tr.shape_line(text);
    tr.draw_buffer(&mut pm, &buffer, 4, 8, [255, 255, 255]);
    let mut right = 0;
    for y in 0..40 {
        for x in 0..400 {
            let p = pm.pixel(x, y).unwrap();
            if p.red() > 40 { right = right.max(x); }
        }
    }
    (tr.body_size(), right)
}

#[test]
fn bl3578_the_bars_body_size_is_the_setting_and_its_text_is_drawn_at_that_size() {
    let theme = Theme::named("dark");
    set_override(Some(13.0));
    assert_eq!(body_px(&theme), 13.0, "Medium is the default");
    let (size13, right13) = ink_right("Network settings");
    set_override(Some(17.0));
    assert_eq!(body_px(&theme), 17.0, "Extra Large");
    let (size17, right17) = ink_right("Network settings");
    set_override(Some(12.0));
    let (size12, right12) = ink_right("Network settings");
    set_override(None);
    assert_eq!((size12, size13, size17), (12.0, 13.0, 17.0));
    assert!(right17 as f32 > right13 as f32 * 1.2, "the label is drawn wider at Extra Large: {right13} -> {right17} px");
    assert!(right12 < right13, "and narrower at Small: {right12} < {right13}");
}

#[test]
fn bl3578_the_bar_text_renderer_follows_a_new_body_size_and_keeps_the_line_in_proportion() {
    let mut tr = TextRenderer::new(13.0);
    let w13 = tr.measure_width("Today");
    tr.set_body_size(17.0);
    assert_eq!(tr.body_size(), 17.0);
    let w17 = tr.measure_width("Today");
    assert!((w17 / w13 - 17.0 / 13.0).abs() < 0.06, "{w13} -> {w17}");
    tr.set_body_size(13.0);
    assert!((tr.measure_width("Today") - w13).abs() < 0.01, "and back");
}
