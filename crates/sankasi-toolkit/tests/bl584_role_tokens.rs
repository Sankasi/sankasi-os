//! Render role provenance, not just the absence of four legacy RGB values.
use sankasi_toolkit::{
    controls,
    render::{rgb_to_u32, Renderer},
    text::FontCache,
    widgets::InputField,
    Theme,
};
fn pixel(image: &Renderer, x: i32, y: i32) -> u32 {
    image.pixels()[(image.px(y) as u32 * image.size_px().0 + image.px(x) as u32) as usize]
}
#[test]
fn bl584_shared_input_controls_render_input_not_window_or_raised() {
    for mut theme in [
        Theme::dark(),
        Theme::light(),
        Theme::named("obsidian-black"),
        Theme::named("sankasi-silver"),
    ] {
        // Deliberately separate every role. A default palette can conceal use
        // of the wrong role when two surface values happen to be equal.
        let input = [47, 66, 83];
        theme.x.insert("input".into(), input);
        theme.x.insert("surface".into(), [91, 101, 111]);
        theme.x.insert("raised".into(), [114, 123, 132]);
        for scale in [1.0, 1.25, 2.0] {
            let mut image = Renderer::new_scaled_f(260, 170, scale);
            image.clear(theme.panel);
            let mut font = FontCache::new(13.0);
            controls::draw_field_body(&mut image, &theme, 20, 10, 200, 36, false);
            controls::draw_dropdown(&mut image, &theme, &mut font, 20, 55, 200, "", false, false);
            InputField::new("", 20, 95, 200).draw(&mut image, &theme, &mut font);
            for y in [28, 73, 140] {
                assert_eq!(
                    pixel(&image, 150, y),
                    rgb_to_u32(input),
                    "all input widgets must resolve input, scale={scale}"
                );
            }
        }
    }
}
#[test]
fn bl584_atlas_semantic_aliases_resolve_live_roles_and_honor_overrides() {
    for mut theme in [
        Theme::dark(),
        Theme::light(),
        Theme::named("obsidian-black"),
        Theme::named("sankasi-silver"),
    ] {
        for (alias, canonical) in [
            ("surface", "panel"),
            ("title_bar", "titlebar"),
            ("popover", "menu"),
            ("divider", "separator"),
            ("input_bg", "input"),
            ("text_muted", "faint"),
            ("button", "button_primary"),
            ("button_text", "accent_fg"),
        ] {
            assert_eq!(
                theme.token(alias),
                theme.token(canonical),
                "{alias} must resolve {canonical}"
            );
            let custom = [47, 71, 103];
            theme.x.insert(alias.into(), custom);
            assert_eq!(
                theme.token(alias),
                Some(custom),
                "explicit live override takes precedence"
            );
            assert_eq!(theme.token_a(&format!("{alias}/40")), Some((custom, 0.4)));
            theme.x.remove(alias);
        }
    }
}
#[test]
fn bl584_dark_primary_derived_palette_is_blue_and_uses_the_same_label_role() {
    let theme = Theme::dark();
    assert_eq!(theme.accent, [53, 105, 189]);
    assert_eq!(theme.token("accent_fill"), Some(theme.accent));
    assert_eq!(theme.token("accent_on"), Some(theme.accent_fg));
    for name in ["accent_hover", "accent_press", "accent_soft", "accent_text"] {
        let color = theme.token(name).unwrap();
        assert!(
            color[2] > color[0],
            "{name} must remain in the Obsidian blue hue: {color:?}"
        );
    }
}

#[test]
fn bl584_persistent_device_selection_is_opaque_and_keeps_card_insets() {
    for theme in [Theme::dark(), Theme::light()] {
        for scale in [1.0, 1.25, 2.0] {
            for bar in [false, true] {
                let mut image = Renderer::new_scaled_f(260, 80, scale);
                image.clear(theme.panel);
                controls::draw_selected_row_surface_in_card(
                    &mut image, &theme, 20, 20, 200, 44, true, true, bar,
                );
                // BL4883: the selected face is the shared selected_row_solid_bg
                // resolver (deepened when the token sits within 30 units of the
                // idle raised face), not the raw token.
                assert_eq!(
                    pixel(&image, 150, 42),
                    rgb_to_u32(controls::selected_row_solid_bg(&theme))
                );
                assert_eq!(
                    pixel(&image, 22, 42),
                    rgb_to_u32(theme.panel),
                    "keep four-pixel card inset"
                );
                assert_eq!(
                    pixel(&image, 100, 22),
                    rgb_to_u32(theme.panel),
                    "keep top card inset"
                );
            }
        }
    }
}
