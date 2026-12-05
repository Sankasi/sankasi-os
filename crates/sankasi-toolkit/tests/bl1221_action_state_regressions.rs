//! Real renderer checks for BL1221's persistent selection/action distinction.
use sankasi_toolkit::{
    controls,
    render::{u32_to_rgb, Renderer},
    Theme,
};

#[test]
fn bl1221_persistent_selection_uses_its_role_instead_of_primary_action_fill() {
    for name in ["obsidian-black", "sankasi-silver"] {
        let theme = Theme::named(name);
        for scale in [1.0, 1.25, 2.0] {
            let mut frame = Renderer::new_scaled_f(240, 80, scale);
            frame.clear(theme.side);
            controls::draw_selected_row_solid(&mut frame, &theme, 12, 12, 200, 36);
            let (width, _) = frame.size_px();
            let x = frame.px(120) as usize;
            let y = frame.px(30) as usize;
            let fill = u32_to_rgb(frame.pixels()[y * width as usize + x]);
            assert_eq!(
                fill,
                theme.token("selected").expect("theme has a selected role"),
                "{name} at {scale}: persistent selection must use the selected surface"
            );
            assert_ne!(
                fill, theme.accent,
                "{name} at {scale}: selection cannot be a primary action's full accent fill"
            );
        }
    }
}

fn rgb(frame: &Renderer, x: i32, y: i32) -> [u8; 3] {
    let (width, _) = frame.size_px();
    u32_to_rgb(frame.pixels()[frame.px(y) as usize * width as usize + frame.px(x) as usize])
}

#[test]
fn bl1221_action_states_render_distinctly_and_disabled_buttons_are_inert() {
    use sankasi_toolkit::{
        interaction::{State as ActionState},
        widgets::Button,
    };
    for name in ["obsidian-black", "sankasi-silver"] {
        let theme = Theme::named(name);
        for scale in [1.0, 1.25, 2.0] {
            let render = |primary, state| {
                let mut frame = Renderer::new_scaled_f(240, 80, scale);
                frame.clear(theme.panel);
                let ink = draw_action_body(&mut frame, &theme, (12, 12, 200, 36), primary, state);
                (frame, ink)
            };
            let (idle, _) = render(false, ActionState::default());
            let (hover, _) = render(
                false,
                ActionState {
                    hovered: true,
                    ..Default::default()
                },
            );
            let (focus, _) = render(
                false,
                ActionState {
                    focus_visible: true,
                    ..Default::default()
                },
            );
            let (primary, primary_ink) = render(true, ActionState::default());
            let (disabled, _) = render(
                true,
                ActionState {
                    disabled: true,
                    ..Default::default()
                },
            );
            let (disabled_hot, _) = render(
                true,
                ActionState {
                    hovered: true,
                    pressed: true,
                    focus_visible: true,
                    disabled: true,
                },
            );
            assert_ne!(
                idle.pixels(),
                hover.pixels(),
                "{name}: hover has a visible neutral wash"
            );
            assert_ne!(
                idle.pixels(),
                focus.pixels(),
                "{name}: keyboard focus has a ring"
            );
            assert_eq!(
                rgb(&idle, 120, 30),
                rgb(&focus, 120, 30),
                "focus does not select or fill the control"
            );
            // BL1349: the ring is inset 2 px into the control (drawn at y 12): its top stroke is at y 14 and 15
            assert_ne!(
                rgb(&idle, 120, 15),
                rgb(&focus, 120, 15),
                "focus is on the edge"
            );
            assert_ne!(
                rgb(&hover, 120, 30),
                theme.accent,
                "hover must not appear selected/primary"
            );
            assert_eq!(
                rgb(&primary, 120, 30),
                theme.accent,
                "primary actions retain full accent"
            );
            assert!(sankasi_toolkit::theme::contrast(primary_ink, rgb(&primary, 120, 30)) >= 4.5);
            assert!(
                sankasi_toolkit::theme::contrast(controls::focus_ring_outer(&theme), theme.accent)
                    >= 3.0
            );
            // FocusManager and non-button controls use the shared ring directly,
            // independently of the button renderer's per-face fallback.
            let mut shared_focus = Renderer::new_scaled_f(240, 80, scale);
            shared_focus.clear(theme.panel);
            controls::draw_button_body(&mut shared_focus, &theme, 12, 12, 200, 36);
            controls::draw_focus_ring_for(&mut shared_focus, &theme, 12, 12, 200, 36, "control");
            // (BL1349: the ring's top stroke of a control drawn at y 12 is at y 14 and 15)
            let shared_ring = rgb(&shared_focus, 120, 15);
            assert_eq!(shared_ring, controls::focus_ring_outer(&theme));
            let ring = rgb(&focus, 120, 15);
            for surface in [rgb(&idle, 120, 30), rgb(&hover, 120, 30), theme.panel] {
                assert!(sankasi_toolkit::theme::contrast(shared_ring, surface) >= 3.0,
                    "{name}: shared focus {shared_ring:?} must stay visible on neutral surface {surface:?}");
                assert!(sankasi_toolkit::theme::contrast(ring, surface) >= 3.0,
                    "{name}: rendered focus {ring:?} must stay visible on neutral surface {surface:?}");
            }
            assert_ne!(
                primary.pixels(),
                disabled.pixels(),
                "disabled primary action loses emphasis"
            );
            assert_eq!(
                disabled.pixels(),
                disabled_hot.pixels(),
                "disabled ignores hover, press and focus"
            );
            for state in [
                ActionState {
                    hovered: true,
                    ..Default::default()
                },
                ActionState {
                    pressed: true,
                    ..Default::default()
                },
            ] {
                let (frame, ink) = render(true, state);
                assert!(
                    sankasi_toolkit::theme::contrast(ink, rgb(&frame, 120, 30)) >= 4.5,
                    "{name}: action label remains readable on hover and press"
                );
            }
            let mut button = Button::new("Apply", 12, 12, 200, 36);
            assert!(button.contains(30, 30));
            button.disabled = true;
            assert!(
                !button.contains(30, 30),
                "disabled buttons must not accept pointer activation"
            );
        }
    }
}

#[test]
fn bl1221_frosted_selection_is_opaque_readable_and_matches_both_renderers() {
    use sankasi_toolkit::controls_skia;
    for name in ["obsidian-black", "sankasi-silver"] {
        let theme = Theme::named(name);
        for backdrop in [theme.bg, theme.fg, theme.accent] {
            let mut frame = Renderer::new(240, 80);
            frame.clear(backdrop);
            controls::draw_selected_row_solid(&mut frame, &theme, 12, 12, 200, 36);
            let fill = rgb(&frame, 120, 30);
            assert_eq!(
                fill,
                theme.token("selected").unwrap(),
                "backdrop must not change the selected surface"
            );
            assert!(
                sankasi_toolkit::theme::contrast(controls::selected_row_solid_fg(&theme), fill)
                    >= 4.5
            );
            let edge = rgb(&frame, 12, 30);
            assert!(
                sankasi_toolkit::theme::contrast(edge, fill) >= 3.0,
                "persistent selection edge is visible"
            );
            assert_ne!(edge, fill);
            let mut pixmap = tiny_skia::Pixmap::new(240, 80).unwrap();
            pixmap.fill(tiny_skia::Color::from_rgba8(
                backdrop[0],
                backdrop[1],
                backdrop[2],
                255,
            ));
            controls_skia::draw_selected_row_solid(
                &mut pixmap,
                1.0,
                &theme,
                12.0,
                12.0,
                200.0,
                36.0,
            );
            for (x, y) in [(120, 30), (12, 30), (12, 12), (230, 30)] {
                let skia = pixmap.pixel(x, y).unwrap();
                let cpu = rgb(&frame, x as i32, y as i32);
                assert_eq!(
                    cpu,
                    [skia.red(), skia.green(), skia.blue()],
                    "{name}: renderer parity at ({x},{y})"
                );
            }
        }
    }
}

#[test]
fn bl1221_render_state_review_images() {
    use sankasi_toolkit::{
        interaction::{State as ActionState},
        text::{draw_text_baseline, FontCache},
    };
    for name in ["obsidian-black", "sankasi-silver"] {
        let theme = Theme::named(name);
        let mut frame = Renderer::new(390, 340);
        frame.clear(theme.bg);
        let mut font = FontCache::new(13.0);
        for (row, label) in [
            "Neutral",
            "Hover",
            "Keyboard focus",
            "Selected",
            "Disabled",
            "Primary action",
        ]
        .iter()
        .enumerate()
        {
            let y = 12 + row as i32 * 52;
            draw_text_baseline(&mut frame, &mut font, 12, y + 23, label, theme.fg);
            let ink = if row == 3 {
                controls::draw_selected_row_solid(&mut frame, &theme, 160, y, 210, 36);
                controls::selected_row_solid_fg(&theme)
            } else {
                draw_action_body(
                    &mut frame,
                    &theme,
                    (160, y, 210, 36),
                    row >= 4,
                    ActionState {
                        hovered: row == 1,
                        focus_visible: row == 2,
                        disabled: row == 4,
                        ..Default::default()
                    },
                )
            };
            draw_text_baseline(&mut frame, &mut font, 176, y + 23, "Control", ink);
        }
        let states: Vec<Vec<u32>> = (0..6)
            .map(|row| {
                let top = 12 + row * 52;
                (top..top + 36)
                    .flat_map(|y| (160..370).map(move |x| (x, y)))
                    .map(|(x, y)| frame.pixels()[y * 390 + x])
                    .collect()
            })
            .collect();
        for first in 0..states.len() {
            for second in first + 1..states.len() {
                let different = states[first]
                    .iter()
                    .zip(&states[second])
                    .filter(|(a, b)| a != b)
                    .count();
                assert!(different > 30,
                    "{name}: interaction states {first} and {second} must differ in the actual rendered controls ({different} pixels)");
            }
        }
        let mut pixmap = tiny_skia::Pixmap::new(390, 340).unwrap();
        for (pixel, rgba) in frame
            .pixels()
            .iter()
            .zip(pixmap.data_mut().chunks_exact_mut(4))
        {
            let color = u32_to_rgb(*pixel);
            rgba.copy_from_slice(&[color[0], color[1], color[2], 255]);
        }
        let path = std::env::temp_dir().join(format!("bl1221-{name}-{}.png", std::process::id()));
        pixmap.save_png(&path).unwrap();
        println!("BL1221 review image: {}", path.display());
    }
}

#[test]
fn bl1221_disabled_veil_matches_between_cpu_and_skia() {
    use sankasi_toolkit::controls_skia;
    for name in ["obsidian-black", "sankasi-silver"] {
        let theme = Theme::named(name);
        let mut cpu = Renderer::new(240, 80);
        cpu.clear(theme.panel);
        controls::aa_round_rect(&mut cpu, 12.0, 12.0, 200.0, 36.0, 8.0, theme.accent);
        controls::draw_disabled_veil(&mut cpu, &theme, 12, 12, 200, 36, 8.0);
        let mut skia = tiny_skia::Pixmap::new(240, 80).unwrap();
        skia.fill(tiny_skia::Color::from_rgba8(
            theme.panel[0],
            theme.panel[1],
            theme.panel[2],
            255,
        ));
        controls_skia::fill_round_rect(
            &mut skia,
            1.0,
            12.0,
            12.0,
            200.0,
            36.0,
            8.0,
            theme.accent,
            1.0,
        );
        controls_skia::draw_disabled_veil(&mut skia, 1.0, &theme, 12.0, 12.0, 200.0, 36.0, 8.0);
        let pixel = skia.pixel(120, 30).unwrap();
        let actual = [pixel.red(), pixel.green(), pixel.blue()];
        let expected = rgb(&cpu, 120, 30);
        assert!((0..3).all(|k| actual[k].abs_diff(expected[k]) <= 1),
            "{name}: both renderers must retain 40% of disabled control ink: {actual:?} vs {expected:?}");
    }
}

#[test]
fn bl1221_default_theme_marker_uses_active_selection_role_not_legacy_accent_text() {
    let theme = Theme::dark();
    let mut frame = Renderer::new(240, 80);
    frame.clear(theme.panel);
    controls::draw_selected_row_solid(&mut frame, &theme, 12, 12, 200, 36);
    let marker = rgb(&frame, 17, 30);
    assert_eq!(marker, controls::selection_indicator_color(&theme));
    assert!(
        marker[2] > marker[0],
        "the default Obsidian selection marker is blue, not warm"
    );
    assert!(sankasi_toolkit::theme::contrast(marker, rgb(&frame, 120, 30)) >= 3.0);
    assert!(sankasi_toolkit::theme::contrast(rgb(&frame, 12, 30), rgb(&frame, 120, 30)) >= 3.0);
}

// Adapt these independent renderer regressions to the shared production API.
fn draw_action_body(buffer: &mut Renderer, theme: &Theme, rect: (i32, i32, u32, u32), primary: bool, state: sankasi_toolkit::interaction::State) -> [u8; 3] {
    use sankasi_toolkit::interaction::{draw_button, ButtonRole};
    draw_button(buffer, theme, (rect.0, rect.1, rect.2 as i32, rect.3 as i32), if primary { ButtonRole::Primary } else { ButtonRole::Secondary }, state)
}
