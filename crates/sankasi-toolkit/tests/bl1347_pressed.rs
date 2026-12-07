use sankasi_toolkit::{
    controls,
    interaction::{self, ButtonRole, State},
    render::{u32_to_rgb, Renderer},
    text::FontCache,
    widgets::Button,
    window::WindowEvent,
    Theme,
};
fn point(x: f64, y: f64) -> WindowEvent {
    WindowEvent::PointerMotion { x, y }
}
fn down(pressed: bool) -> WindowEvent {
    WindowEvent::PointerButton {
        button: 0x110,
        pressed,
    }
}
fn pixel(b: &Renderer) -> [u8; 3] {
    u32_to_rgb(b.pixels()[(b.px(24) as u32 * b.size_px().0 + b.px(24) as u32) as usize])
}

#[test]
fn bl1347_real_widget_and_legacy_button_faces_use_exact_selected_on_first_pressed_frame() {
    for name in ["obsidian-black", "sankasi-silver", "hc_dark", "hc_light"] {
        for collide in [false, true] {
            for scale in [1.0, 1.25, 1.5, 2.0] {
                let mut theme = Theme::named(name);
                if collide {
                    theme.x.insert("selected".into(), theme.hover);
                }
                let selected = theme.token("selected").unwrap();
                for style in 0..4 {
                    let mut b = Renderer::new_scaled_f(180, 64, scale);
                    let mut font = FontCache::new(13.0);
                    b.press.event(&point(24.0, 24.0));
                    b.press.event(&down(true));
                    b.clear(theme.panel);
                    match style {
                        0 => {
                            let button = Button::new("Apply", 10, 10, 150, 36);
                            button.draw(&mut b, &theme, &mut font);
                        }
                        1 => controls::draw_button_body(&mut b, &theme, 10, 10, 150, 36),
                        2 => controls::draw_button_hover(&mut b, &theme, 10, 10, 150, 36),
                        _ => {
                            interaction::draw_button(
                                &mut b,
                                &theme,
                                (10, 10, 150, 36),
                                ButtonRole::Secondary,
                                State::default(),
                            );
                        }
                    }
                    assert_eq!(pixel(&b),selected,"{name} collision={collide} scale={scale} style={style}: first pressed frame");
                }
            }
        }
    }
}
#[test]
fn bl1347_press_capture_cancels_outside_and_release_without_leaking_between_windows() {
    let theme = Theme::dark();
    let mut a = Renderer::new(180, 64);
    let mut b = Renderer::new(180, 64);
    let draw = |r: &mut Renderer| {
        r.clear(theme.panel);
        controls::draw_button_body(r, &theme, 10, 10, 150, 36);
    };
    a.press.event(&point(24.0, 24.0));
    a.press.event(&down(true));
    draw(&mut a);
    draw(&mut b);
    assert_eq!(pixel(&a), theme.token("selected").unwrap());
    assert_ne!(pixel(&a), pixel(&b));
    a.press.event(&point(170.0, 24.0));
    draw(&mut a);
    assert_eq!(a.pixels(), b.pixels(), "drag out cancels highlight");
    a.press.event(&point(24.0, 24.0));
    draw(&mut a);
    assert_eq!(pixel(&a), theme.token("selected").unwrap());
    a.press.event(&down(false));
    draw(&mut a);
    assert_eq!(a.pixels(), b.pixels(), "release clears immediately");
    a.press.event(&point(170.0, 24.0));
    a.press.event(&down(true));
    a.press.event(&point(24.0, 24.0));
    draw(&mut a);
    // BL4661/BL4410: hovering the target after a drag-in legitimately paints
    // the hover fill (the pointer is over the control), so buffer equality
    // with the idle face no longer holds. What must NOT happen is the press
    // face: capture armed at 170 px means the button is not pressed here.
    assert_ne!(
        pixel(&a),
        theme.token("selected").unwrap(),
        "dragging into another target cannot arm it"
    );
}
#[test]
fn bl1347_disabled_precedence_and_primary_exception_remain_in_real_pixels() {
    let theme = Theme::dark();
    for role in [ButtonRole::Secondary, ButtonRole::Primary] {
        let mut b = Renderer::new(180, 64);
        // a disabled control is composited over what is behind it (BL1350): the window surface
        b.clear(theme.panel);
        b.press.event(&point(24.0, 24.0));
        b.press.event(&down(true));
        interaction::draw_button(
            &mut b,
            &theme,
            (10, 10, 150, 36),
            role,
            State {
                disabled: true,
                ..Default::default()
            },
        );
        // pressing a disabled control changes nothing: the same pixel as the disabled control that was never pressed
        let mut never_pressed = Renderer::new(180, 64);
        never_pressed.clear(theme.panel);
        interaction::draw_button(
            &mut never_pressed,
            &theme,
            (10, 10, 150, 36),
            role,
            State {
                disabled: true,
                ..Default::default()
            },
        );
        assert_eq!(pixel(&b), pixel(&never_pressed), "{role:?}: a pressed disabled control shows no press feedback");
        assert_ne!(pixel(&b), theme.token("selected").unwrap(), "{role:?}: and is not the selected press colour");
    }
    let mut b = Renderer::new(180, 64);
    b.press.event(&point(24.0, 24.0));
    b.press.event(&down(true));
    interaction::draw_button(
        &mut b,
        &theme,
        (10, 10, 150, 36),
        ButtonRole::Primary,
        State::default(),
    );
    assert_eq!(pixel(&b), theme.token("accent_press").unwrap());
}

#[test]
fn bl1347_surface_leave_resize_and_translated_scratch_clear_or_preserve_real_feedback() {
    let t = Theme::dark();
    let mut main = Renderer::new(200, 100);
    assert!(
        !main.press.event(&point(24.0, 52.0)),
        "idle motion must not force full-window redraws"
    );
    assert!(main.press.event(&down(true)));
    let mut scratch = Renderer::new(200, 72);
    scratch.press = main.press.translated(0, 28);
    controls::draw_button_body(&mut scratch, &t, 10, 10, 150, 36);
    assert_eq!(
        pixel(&scratch),
        t.token("selected").unwrap(),
        "unified row coordinates reach actual button pixels"
    );
    std::thread::sleep(std::time::Duration::from_millis(80));
    controls::draw_button_body(&mut scratch, &t, 10, 10, 150, 36);
    assert_eq!(
        pixel(&scratch),
        t.token("selected").unwrap(),
        "held face stays selected across crisp 80ms interval"
    );
    for cancel in [
        WindowEvent::PointerLeave,
        WindowEvent::Resized {
            width: 200,
            height: 100,
        },
        WindowEvent::Closed,
    ] {
        main.press.event(&point(24.0, 24.0));
        main.press.event(&down(true));
        main.press.event(&cancel);
        main.clear(t.panel);
        controls::draw_button_body(&mut main, &t, 10, 10, 150, 36);
        assert_ne!(
            pixel(&main),
            t.token("selected").unwrap(),
            "{cancel:?} cancels capture"
        );
    }
}

#[test]
fn bl1347_surface_exit_repaints_captured_hover_once_and_restores_idle_pixels() {
    let t = Theme::dark();
    let mut b = Renderer::new(180, 64);
    let draw = |b: &mut Renderer| {
        b.clear(t.panel);
        interaction::draw_button(
            b,
            &t,
            (10, 10, 150, 36),
            ButtonRole::Secondary,
            State::default(),
        );
    };
    draw(&mut b);
    let idle = b.pixels().to_vec();
    assert!(!b.press.event(&point(24.0, 24.0)));
    draw(&mut b);
    assert_ne!(b.pixels(), idle);
    assert!(
        b.press.event(&WindowEvent::PointerLeave),
        "surface exit schedules cleanup even without a held button"
    );
    draw(&mut b);
    assert_eq!(
        b.pixels(),
        idle,
        "exit removes captured hover from real pixels"
    );
    assert!(
        !b.press.event(&WindowEvent::PointerLeave),
        "no repeated idle exit repaint"
    );
}
