//! Real native and tiny-skia paints: selection is a readable opaque surface,
//! primary actions retain accent, and disabled widgets cannot acquire hover.
use sankasi_toolkit::{
    controls, controls_skia,
    render::{u32_to_rgb, Renderer},
    text::FontCache,
    theme::{contrast, Theme},
    widgets::Button,
};
use tiny_skia::{Color, Pixmap};

#[test]
fn bl1221_selected_surface_and_marker_match_across_backends_and_scales() {
    let mut custom_dark = Theme::named("obsidian-black");
    custom_dark.set_accent([30, 50, 75]);
    let mut custom_light = Theme::named("sankasi-silver");
    custom_light.set_accent([230, 235, 240]);
    for theme in [
        Theme::named("obsidian-black"),
        Theme::named("sankasi-silver"),
        custom_dark,
        custom_light,
    ] {
        for scale in [1.0, 1.25, 2.0] {
            for backdrop in [theme.bg, theme.panel, theme.accent] {
                let mut native = Renderer::new_scaled_f(240, 80, scale);
                native.clear(backdrop);
                controls::draw_selected_row_solid(&mut native, &theme, 20, 20, 200, 36);
                let (w, h) = native.size_px();
                let mut skia = Pixmap::new(w, h).unwrap();
                skia.fill(Color::from_rgba8(
                    backdrop[0],
                    backdrop[1],
                    backdrop[2],
                    255,
                ));
                controls_skia::draw_selected_row_solid(
                    &mut skia, scale, &theme, 20.0, 20.0, 200.0, 36.0,
                );
                let sample = |x: i32, y: i32| {
                    let (px, py) = (native.px(x) as u32, native.px(y) as u32);
                    let a = u32_to_rgb(native.pixels()[(py * w + px) as usize]);
                    let b = skia.pixel(px, py).unwrap();
                    assert_eq!(
                        b.alpha(),
                        255,
                        "the selected material stays opaque over {backdrop:?}"
                    );
                    assert_eq!(
                        a,
                        [b.red(), b.green(), b.blue()],
                        "native/skia at {scale}x ({x},{y})"
                    );
                    a
                };
                let body = sample(180, 38);
                assert_eq!(body, sankasi_toolkit::controls::selected_row_solid_bg(&theme));
                assert_ne!(
                    body, theme.accent,
                    "the selected surface must differ from a primary action"
                );
                assert!(contrast(body, controls::selected_row_solid_fg(&theme)) >= 4.5);
                let mark = sample(20, 38);
                let indicator = sample(25, 38);
                assert_eq!(indicator, controls::selection_indicator_color(&theme),
                    "both renderers retain the shared contrast-checked marker role");
                assert!(contrast(indicator, body) >= 3.0,
                    "the actual marker must remain visible on the selected surface");
                if contrast(theme.accent, body) >= 3.0 {
                    assert_eq!(indicator, theme.accent, "a readable accent must remain unchanged");
                }
                assert_eq!(sample(23, 38), body, "the marker must not widen to the left");
                assert_eq!(sample(27, 38), body, "the marker must remain three logical pixels wide");
                assert!(
                    contrast(mark, body) >= 3.0,
                    "persistent selection edge is readable at {scale}x"
                );
                assert_eq!(
                    sample(20, 20),
                    backdrop,
                    "the existing rounded corner is preserved"
                );
                controls::draw_focus_ring_for(&mut native, &theme, 16, 16, 208, 44, "selection");
                let at = |x: i32, y: i32| {
                    u32_to_rgb(
                        native.pixels()[(native.px(y) as u32 * w + native.px(x) as u32) as usize],
                    )
                };
                assert_eq!(
                    at(180, 38),
                    body,
                    "keyboard focus retains persistent selection"
                );
                assert_eq!(
                    at(20, 38),
                    mark,
                    "keyboard focus does not erase the state marker"
                );
                // BL1349: the ring is inset 2 px into the row (drawn at y 16): its top stroke is at y 18 and 19
                assert_ne!(
                    at(120, 19),
                    body,
                    "a separate keyboard ring is visible inside the row's edge"
                );
            }
        }
    }
}

#[test]
fn bl1221_disabled_real_widget_cannot_gain_hover_paint() {
    for theme in [
        Theme::named("obsidian-black"),
        Theme::named("sankasi-silver"),
    ] {
        let render = |disabled, hovered| {
            let mut frame = Renderer::new(240, 80);
            frame.clear(theme.panel);
            let mut button = Button::new("Continue", 20, 20, 200, 36);
            button.disabled = disabled;
            button.hovered = hovered;
            button.draw(&mut frame, &theme, &mut FontCache::new(13.0));
            frame
        };
        assert_eq!(
            render(true, false).pixels(),
            render(true, true).pixels(),
            "disabled widgets ignore pointer hover"
        );
        assert_ne!(
            render(false, false).pixels(),
            render(false, true).pixels(),
            "enabled widgets visibly respond to hover"
        );
        assert_ne!(
            render(true, false).pixels(),
            render(false, false).pixels(),
            "disabled foreground is visibly quieter"
        );
    }
}

#[test]
fn bl1221_disabled_veil_matches_native_and_skia() {
    for theme in [
        Theme::named("obsidian-black"),
        Theme::named("sankasi-silver"),
    ] {
        let mut native = Renderer::new(240, 80);
        native.clear(theme.panel);
        controls::aa_round_rect(&mut native, 20.0, 20.0, 200.0, 36.0, 10.0, theme.accent);
        controls::draw_disabled_veil(&mut native, &theme, 20, 20, 200, 36, 10.0);
        let mut skia = Pixmap::new(240, 80).unwrap();
        skia.fill(Color::from_rgba8(
            theme.panel[0],
            theme.panel[1],
            theme.panel[2],
            255,
        ));
        controls_skia::fill_round_rect(
            &mut skia,
            1.0,
            20.0,
            20.0,
            200.0,
            36.0,
            10.0,
            theme.accent,
            1.0,
        );
        controls_skia::draw_disabled_veil(&mut skia, 1.0, &theme, 20.0, 20.0, 200.0, 36.0, 10.0);
        let a = u32_to_rgb(native.pixels()[38 * 240 + 180]);
        let b = skia.pixel(180, 38).unwrap();
        let b = [b.red(), b.green(), b.blue()];
        assert!(
            (0..3).all(|c| a[c].abs_diff(b[c]) <= 1),
            "disabled opacity must match across native and skia: {a:?} vs {b:?}"
        );
        let card = controls::raised(&theme);
        let distance = |rgb: [u8; 3]| {
            (0..3)
                .map(|c| (rgb[c] as i32 - card[c] as i32).abs())
                .sum::<i32>()
        };
        assert!(
            distance(a) < distance(theme.accent) / 2,
            "disabled content retains less than half of its enabled colour strength"
        );
    }
}
