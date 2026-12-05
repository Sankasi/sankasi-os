//! Render regressions from review 2026-11-27-0302: one selection hue and rounded outlines.
use sankasi_toolkit::{
    controls, controls_skia,
    render::{u32_to_rgb, Renderer},
    text::FontCache,
    widgets::InputField,
};
use sankasi_ui::theme::{contrast, Theme};
fn pixel(frame: &Renderer, x: i32, y: i32) -> [u8; 3] {
    u32_to_rgb(
        frame.pixels()[(frame.px(y) as u32 * frame.size_px().0 + frame.px(x) as u32) as usize],
    )
}
fn save_review(theme: &Theme, name: &str) {
    let mut frame = Renderer::new_scaled_f(650, 240, 2.0);
    frame.clear(theme.panel);
    let mut font = FontCache::new(13.0);
    for (y, focused, label) in [
        (30, false, "Selected row"),
        (90, true, "Selected + keyboard focus"),
    ] {
        controls::draw_selected_row_solid(&mut frame, theme, 20, y, 280, 36);
        if focused {
            controls::draw_focus_ring_for(&mut frame, theme, 20, y, 280, 36, "selection");
        }
        sankasi_toolkit::text::draw_text_baseline(
            &mut frame,
            &mut font,
            42,
            y + 23,
            label,
            controls::selected_row_solid_fg(theme),
        );
    }
    let field = InputField::new("Rounded outlined field", 330, 30, 280).with_value("Review dialog");
    field.draw(&mut frame, theme, &mut font);
    let mut focus = InputField::new("Focused field", 330, 110, 280).with_value("Keyboard focus");
    focus.focused = true;
    focus.draw(&mut frame, theme, &mut font);
    let ink = sankasi_toolkit::interaction::draw_button(
        &mut frame,
        theme,
        (20, 150, 280, 36),
        sankasi_toolkit::interaction::ButtonRole::Primary,
        Default::default(),
    );
    sankasi_toolkit::text::draw_text_baseline(
        &mut frame,
        &mut font,
        42,
        173,
        "Primary action",
        ink,
    );
    let (w, h) = frame.size_px();
    let mut image = tiny_skia::Pixmap::new(w, h).unwrap();
    for (rgba, &value) in image.data_mut().chunks_exact_mut(4).zip(frame.pixels()) {
        let rgb = u32_to_rgb(value);
        rgba.copy_from_slice(&[rgb[0], rgb[1], rgb[2], 255]);
    }
    let directory = std::env::temp_dir().join("sankasi-bl1221-0302");
    std::fs::create_dir_all(&directory).unwrap();
    image
        .save_png(directory.join(format!("{name}.png")))
        .unwrap();
}

#[test]
fn bl1221_changing_accent_replaces_an_inherited_warm_selection() {
    for name in ["obsidian-black", "sankasi-silver"] {
        let mut theme = Theme::named(name);
        theme.x.insert("selected".into(), [110, 48, 30]);
        theme.x.insert("selected_fg".into(), [255, 138, 92]);
        theme.set_accent([53, 105, 189]);
        let mut frame = Renderer::new(240, 64);
        frame.clear(theme.panel);
        controls::draw_selected_row_solid(&mut frame, &theme, 10, 10, 200, 36);
        let body = pixel(&frame, 110, 28);
        assert!(
            body[2] > body[0],
            "{name}: blue selection must not retain a warm inherited fill: {body:?}"
        );
        assert!(contrast(controls::selected_row_solid_fg(&theme), body) >= 4.5);
        assert_ne!(
            body, theme.accent,
            "selection remains quieter than a primary action"
        );
        save_review(&theme, name);
    }
}
#[test]
fn bl1221_stale_warm_label_tokens_cannot_recolour_the_selection_marker() {
    for scale in [1.0, 1.25, 2.0] {
        let mut theme = Theme::named("obsidian-black");
        theme.set_accent([53, 105, 189]);
        // Palette remnants must never become a second selection accent.
        theme.x.insert("accent_text".into(), [255, 138, 92]);
        theme.x.insert("selected_fg".into(), [255, 138, 92]);
        let mut frame = Renderer::new_scaled_f(240, 64, scale);
        frame.clear(theme.panel);
        controls::draw_selected_row_solid(&mut frame, &theme, 10, 10, 200, 36);
        let marker = pixel(&frame, 15, 28);
        let body = pixel(&frame, 110, 28);
        assert!(
            marker[0] < marker[1] && marker[1] < marker[2],
            "scale={scale}: a blue accent must retain its hue, not become coral: {marker:?}"
        );
        assert!(
            contrast(marker, body) >= 3.0,
            "the accent marker must stay visible"
        );
        let mut glass = tiny_skia::Pixmap::new(frame.size_px().0, frame.size_px().1).unwrap();
        glass.fill(tiny_skia::Color::from_rgba8(
            theme.panel[0],
            theme.panel[1],
            theme.panel[2],
            255,
        ));
        controls_skia::draw_selected_row_solid(&mut glass, scale, &theme, 10.0, 10.0, 200.0, 36.0);
        let i = (frame.px(28) as u32 * glass.width() + frame.px(15) as u32) as usize * 4;
        assert_eq!(
            &glass.data()[i..i + 3],
            &marker,
            "both row renderers use the same accent"
        );
        let selected = frame.pixels().to_vec();
        controls::draw_focus_ring_for(&mut frame, &theme, 10, 10, 200, 36, "selection");
        assert_ne!(
            frame.pixels(),
            selected,
            "focus adds a distinct ring rather than another selection fill"
        );
        assert_eq!(
            pixel(&frame, 15, 28),
            marker,
            "focus must not repaint the selection marker"
        );
        assert_ne!(
            pixel(&frame, 11, 28),
            marker,
            "keyboard focus and selection have different ink"
        );
    }
}
#[test]
fn bl1221_real_outlined_input_has_rounded_corners_and_distinct_focus() {
    for name in ["obsidian-black", "sankasi-silver"] {
        let mut theme = Theme::named(name);
        theme.set_accent([53, 105, 189]);
        for scale in [1.0, 1.25, 2.0] {
            let mut font = FontCache::new(13.0);
            let mut field = InputField::new("Name", 10, 8, 200).with_value("Review dialog");
            let box_y = 8 + (font.line_height() + 4.0).round() as i32;
            let mut idle = Renderer::new_scaled_f(240, 100, scale);
            idle.clear(theme.panel);
            field.draw(&mut idle, &theme, &mut font);
            assert_eq!(
                pixel(&idle, 10, box_y),
                theme.panel,
                "{name} scale={scale}: pale outlined inputs must not have square corners"
            );
            assert_ne!(
                pixel(&idle, 110, box_y),
                theme.panel,
                "the rounded border must still be present along the edge"
            );
            let mut focused = Renderer::new_scaled_f(240, 100, scale);
            focused.clear(theme.panel);
            field.focused = true;
            field.draw(&mut focused, &theme, &mut font);
            // BL4446: the keyboard outline around the field is rounded too: the corner of its own bounds (6 px out) stays clear
            let e = sankasi_toolkit::focus::FOCUS_OUTLINE_EXTENT as i32;
            assert_eq!(pixel(&focused, 10 - e, box_y - e), theme.panel);
            assert_ne!(focused.pixels(), idle.pixels());
            assert_ne!(
                pixel(&focused, 11, box_y + 16),
                theme.accent,
                "focus is a ring role, not selection ink"
            );
            assert!(
                focused
                    .pixels()
                    .iter()
                    .filter(|&&p| u32_to_rgb(p) == theme.fg)
                    .count()
                    > 20,
                "actual glyphs remain sharp"
            );
        }
    }
}
#[test]
fn bl1221_small_outlined_selection_has_a_concentric_inner_corner() {
    let theme = Theme::named("obsidian-black");
    for scale in [1.0, 1.25, 2.0] {
        let mut actual =
            tiny_skia::Pixmap::new((120.0 * scale) as u32, (64.0 * scale) as u32).unwrap();
        actual.fill(tiny_skia::Color::from_rgba8(
            theme.panel[0],
            theme.panel[1],
            theme.panel[2],
            255,
        ));
        let mut expected = actual.clone();
        controls_skia::draw_selected_row_solid_with_radius(
            &mut actual,
            scale,
            &theme,
            10.0,
            10.0,
            100.0,
            36.0,
            2.0,
        );
        controls_skia::fill_round_rect(
            &mut expected,
            scale,
            10.0,
            10.0,
            100.0,
            36.0,
            2.0,
            controls::selected_row_solid_edge(&theme),
            1.0,
        );
        // Section 7 caps nested radii at a 2px minimum, including this small outline.
        controls_skia::fill_round_rect(
            &mut expected,
            scale,
            11.0,
            11.0,
            98.0,
            34.0,
            2.0,
            controls::selected_row_solid_bg(&theme),
            1.0,
        );
        for y in (10.0 * scale) as u32..(14.0 * scale) as u32 {
            for x in (10.0 * scale) as u32..(14.0 * scale) as u32 {
                let i = (y * actual.width() + x) as usize * 4;
                assert_eq!(
                    &actual.data()[i..i + 4],
                    &expected.data()[i..i + 4],
                    "scale={scale} pixel=({x},{y}): outlined row corners must be concentric"
                );
            }
        }
    }
}
