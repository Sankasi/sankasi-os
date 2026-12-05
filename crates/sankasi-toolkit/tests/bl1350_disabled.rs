use sankasi_toolkit::{
    controls, controls_skia,
    focus::{FocusAction, FocusItem, FocusManager, Role, KEY_ENTER, KEY_SPACE, KEY_TAB},
    interaction::ButtonRole,
    render::{u32_to_rgb, Renderer},
    text::FontCache,
    widgets::Button,
    window::{Modifiers, WindowEvent},
    Rect, Theme,
};

fn backdrop(theme: &Theme, scale: f32) -> Renderer {
    let mut b = Renderer::new_scaled_f(320, 96, scale);
    b.clear(theme.bg);
    for x in (0..320).step_by(8) {
        b.fill_rect(x, 0, 4, 96, theme.accent);
    }
    b
}
fn captured(b: &mut Renderer) {
    b.press
        .event(&WindowEvent::PointerMotion { x: 60., y: 32. });
    b.press.event(&WindowEvent::PointerButton {
        button: 0x110,
        pressed: true,
    });
}
fn forty(base: &Renderer, idle: &Renderer, disabled: &Renderer) {
    let mut changed = 0;
    for ((&b, &n), &d) in base
        .pixels()
        .iter()
        .zip(idle.pixels())
        .zip(disabled.pixels())
    {
        if b != n {
            changed += 1;
        }
        for ((b, n), d) in u32_to_rgb(b)
            .into_iter()
            .zip(u32_to_rgb(n))
            .zip(u32_to_rgb(d))
        {
            let expected = (b as f32 + (n as f32 - b as f32) * 0.4).round() as u8;
            assert!(d.abs_diff(expected)<=1,"real pixel must retain 40% of entire idle control over its actual backdrop: base={b}, idle={n}, disabled={d}, expected={expected}");
        }
    }
    assert!(changed > 100, "must measure substantial real control ink");
}
fn save(b: &Renderer, name: &str) {
    if let Some(dir) = std::env::var_os("BL1350_EVIDENCE_DIR") {
        let dir = std::path::PathBuf::from(dir);
        std::fs::create_dir_all(&dir).unwrap();
        let (w, h) = b.size_px();
        let mut png = tiny_skia::Pixmap::new(w, h).unwrap();
        for (&pixel, rgba) in b.pixels().iter().zip(png.data_mut().chunks_exact_mut(4)) {
            rgba[..3].copy_from_slice(&u32_to_rgb(pixel));
            rgba[3] = 255;
        }
        png.save_png(dir.join(format!("{name}.png"))).unwrap();
    }
}
#[test]
fn bl1350_whole_button_ink_is_forty_percent_and_ignores_captured_hover_focus() {
    for theme in [Theme::dark(), Theme::light()] {
        for scale in [1., 1.25, 1.5, 2.] {
            for (name, role) in [
                ("primary", ButtonRole::Primary),
                ("secondary", ButtonRole::Secondary),
            ] {
                for (x, label) in [
                    (18, "Apply settings"),
                    (-8, "Apply settings to all selected items"),
                ] {
                    let mut font = FontCache::new(13.);
                    let mut button = Button::new(label, x, 18, 160, 36);
                    button.role = role;
                    let base = backdrop(&theme, scale);
                    let mut idle = backdrop(&theme, scale);
                    button.draw(&mut idle, &theme, &mut font);
                    let mut disabled = backdrop(&theme, scale);
                    captured(&mut disabled);
                    button.disabled = true;
                    button.hovered = true;
                    button.pressed = true;
                    button.focus_visible = true;
                    button.draw(&mut disabled, &theme, &mut font);
                    forty(&base, &idle, &disabled);
                    assert!(
                        !button.contains(60, 32),
                        "disabled control cannot activate from pointer hit"
                    );
                    assert!(disabled.press.state((18,18,160,36)).pressed,"rendering a disabled control must not discard capture for its enabled neighbours");
                    let mut plain = backdrop(&theme, scale);
                    button.hovered = false;
                    button.pressed = false;
                    button.focus_visible = false;
                    button.draw(&mut plain, &theme, &mut font);
                    assert_eq!(
                        disabled.pixels(),
                        plain.pixels(),
                        "disabled hover, press and focus add no pixels"
                    );
                    if scale == 1. && x == 18 {
                        save(
                            &idle,
                            &format!("{}-{name}-idle", if theme.dark { "dark" } else { "light" }),
                        );
                        save(
                            &disabled,
                            &format!(
                                "{}-{name}-disabled",
                                if theme.dark { "dark" } else { "light" }
                            ),
                        );
                    }
                }
            }
        }
    }
}
#[test]
fn bl1350_controls_composite_over_patterned_backdrops_including_aa_edges() {
    // BL4446: the 40 % whole-control veil is high contrast's disabled treatment now; the standard looks use the design team's neutral disabled face
    // (standard::tests, bl4446_a_disabled_switch_is_the_neutral_face_on_cpu_and_skia)
    let hc = |mut t: Theme| { t.hc = true; t };
    for theme in [hc(Theme::dark()), hc(Theme::light())] {
        for scale in [1., 1.25, 1.5, 2.] {
            for control in 0..4 {
                let base = backdrop(&theme, scale);
                let mut normal = backdrop(&theme, scale);
                let mut disabled = backdrop(&theme, scale);
                let mut font = FontCache::new(13.);
                captured(&mut disabled);
                match control {
                    0 => {
                        controls::draw_switch(&mut normal, &theme, 24, 24, 1., false);
                        controls::draw_switch_disabled(&mut disabled, &theme, 24, 24, true);
                    }
                    1 => {
                        controls::draw_slider(&mut normal, &theme, 24, 32, 200, 0.6, false);
                        controls::draw_slider_disabled(&mut disabled, &theme, 24, 32, 200, 0.6);
                    }
                    2 => {
                        controls::draw_dropdown(
                            &mut normal,
                            &theme,
                            &mut font,
                            24,
                            24,
                            180,
                            "Display output",
                            false,
                            false,
                        );
                        controls::draw_dropdown_disabled(
                            &mut disabled,
                            &theme,
                            &mut font,
                            24,
                            24,
                            180,
                            "Display output",
                        );
                    }
                    _ => {
                        controls::draw_button_body(&mut normal, &theme, 24, 24, 180, 36);
                        controls::draw_button_disabled(&mut disabled, &theme, 24, 24, 180, 36);
                    }
                }
                forty(&base, &normal, &disabled);
            }
        }
    }
}
#[test]
fn bl1350_skia_disabled_preserves_backdrop_and_transparency() {
    // BL4446: the 40 % veil (and so the switch's) is high contrast's disabled treatment; the standard looks use the neutral face
    let hc = |mut t: Theme| { t.hc = true; t };
    for theme in [hc(Theme::dark()), hc(Theme::light())] {
        for scale in [1., 1.25, 1.5, 2.] {
            for slider in [false, true] {
                for alpha in [0, 96, 255] {
                    let mut base =
                        tiny_skia::Pixmap::new((260. * scale) as u32, (70. * scale) as u32)
                            .unwrap();
                    base.fill(tiny_skia::Color::from_rgba8(
                        theme.panel[0],
                        theme.panel[1],
                        theme.panel[2],
                        alpha,
                    ));
                    let mut normal = base.clone();
                    let mut disabled = base.clone();
                    if slider {
                        controls_skia::draw_slider(&mut normal, scale, &theme, 20., 30., 200., 0.6);
                        controls_skia::draw_slider_disabled(
                            &mut disabled,
                            scale,
                            &theme,
                            20.,
                            30.,
                            200.,
                            0.6,
                        );
                    } else {
                        controls_skia::draw_switch(&mut normal, scale, &theme, 20., 20., 1.);
                        controls_skia::draw_switch_disabled(
                            &mut disabled,
                            scale,
                            &theme,
                            20.,
                            20.,
                            true,
                        );
                    }
                    let mut changed = 0;
                    for ((&b, &n), &d) in base.data().iter().zip(normal.data()).zip(disabled.data())
                    {
                        if b != n {
                            changed += 1;
                        }
                        let expected = (b as f32 + (n as f32 - b as f32) * 0.4).round() as u8;
                        assert!(d.abs_diff(expected)<=1,"premultiplied RGBA, including transparent AA edges, must retain 40% ink");
                    }
                    assert!(changed > 100);
                }
            }
        }
    }
}
#[test]
fn bl1350_disabling_focused_control_clears_ring_and_activation_immediately() {
    let control = |enabled| FocusItem {
        key: "apply".into(),
        name: "Apply".into(),
        role: Role::Button,
        rect: Rect {
            x: 18.,
            y: 18.,
            w: 160.,
            h: 36.,
        },
        enabled,
    };
    for theme in [Theme::dark(), Theme::light()] {
        for scale in [1., 1.25, 2.] {
            for sync in [false, true] {
                let mut focus = FocusManager::new();
                focus.sync(&[control(true)]);
                focus.focus(0);
                let base = backdrop(&theme, scale);
                let mut ring = backdrop(&theme, scale);
                focus.draw_focus_ring(&mut ring, &theme);
                assert_ne!(
                    base.pixels(),
                    ring.pixels(),
                    "focused enabled control has real ring pixels"
                );
                if sync {
                    focus.sync(&[control(false)]);
                } else {
                    focus.set_enabled(0, false);
                }
                assert_eq!(focus.focused_id(), None);
                assert!(!focus.focus_visible);
                assert!(!focus.accessible_nodes()[0].5);
                let mut after = backdrop(&theme, scale);
                focus.draw_focus_ring(&mut after, &theme);
                assert_eq!(
                    base.pixels(),
                    after.pixels(),
                    "ring disappears on the same state update"
                );
                for key in [KEY_ENTER, KEY_SPACE, KEY_TAB] {
                    assert!(!matches!(
                        focus.handle_key(key, &Modifiers::default()),
                        FocusAction::Activated(_)
                    ));
                }
                assert!(!focus.focus_key("apply"));
                if sync {
                    focus.sync(&[control(true)]);
                } else {
                    focus.set_enabled(0, true);
                }
                assert_eq!(
                    focus.focused_id(),
                    None,
                    "reenabling cannot resurrect stale focus"
                );
                assert!(!matches!(
                    focus.handle_key(KEY_ENTER, &Modifiers::default()),
                    FocusAction::Activated(_)
                ));
                assert!(matches!(
                    focus.handle_key(KEY_TAB, &Modifiers::default()),
                    FocusAction::Moved(0)
                ));
            }
        }
    }
}
