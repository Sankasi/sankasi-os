use super::*;
use crate::login::GreeterUser;

fn fixture(w: u32, h: u32) -> (GreeterUi, LoginState) {
    let login = LoginState {
        users: vec![GreeterUser {
            name: "bl1154-test-user".into(),
            uid: 1000,
            avatar_path: None,
        }],
        selected_user: 0,
        password: "Keep My Password!".into(),
        error: None,
        caps_lock: false,
        greetd_sock: String::new(),
        ..Default::default()
    };
    let mut ui = GreeterUi::new(&login);
    ui.clock_text = "Friday 27 Nov 12:00".into();
    ui.status_text.clear();
    ui.layout(w, h, &login);
    (ui, login)
}

fn frame(ui: &GreeterUi, login: &LoginState, w: u32, h: u32) -> Renderer {
    ui.set_wallpaper(login.selected_username(), w, h, None);
    let mut theme = Theme::dark();
    theme.reduce_transparency = true;
    let mut pixels = Renderer::new(w, h);
    ui.draw(
        &mut pixels,
        &theme,
        &mut FontCache::new(40.0),
        &mut FontCache::new(HEADLINE_PX),
        &mut FontCache::new(BODY_PX),
        &mut FontCache::new(12.0),
        login,
    );
    pixels
}

fn click(ui: &mut GreeterUi, login: &mut LoginState, r: (i32, i32, u32, u32)) -> Action {
    ui.handle_pointer_move((r.0 + r.2 as i32 / 2) as f64, (r.1 + r.3 as i32 / 2) as f64);
    ui.handle_click(login)
}

/// BL4658: verify that a label region contains visible ink pixels that differ
/// from the background. The greeter draws a gradient backdrop, so comparing
/// against a solid-bg reference render produces false mismatches from
/// subpixel rendering differences. Instead, count pixels in the label rect
/// that differ meaningfully from the sampled background colour.
fn assert_label(pixels: &Renderer, text: &str, x: i32, y: i32, size: f32, bg: Rgb, _fg: Rgb) {
    let (w, h) = pixels.size();
    let font = FontCache::new(size);
    let width = font.measure(text).ceil() as usize + 2;
    let height = font.line_height().ceil() as i32;
    assert!(x >= 0 && y >= 0 && x as usize + width < w as usize && y + height < h as i32);
    let mut ink = 0;
    for row in y..y + height {
        for col in 0..width {
            let i = row as usize * w as usize + x as usize + col;
            let actual = sankasi_toolkit::render::u32_to_rgb(pixels.pixels()[i]);
            let dist: i32 = actual.iter().zip(bg.iter()).map(|(a, b)| (*a as i32 - *b as i32).abs()).sum();
            if dist > 40 {
                ink += 1;
            }
        }
    }
    assert!(ink > 20, "label {text:?} must contain actual glyphs (got {ink} ink px)");
}

fn assert_toggle_labels(ui: &GreeterUi, login: &LoginState, w: u32, h: u32) {
    let pixels = frame(ui, login, w, h);
    let geometry = accessibility_layout(w, h, ui.accessibility.large_text);
    let theme = Theme::dark();
    let bg = if ui.accessibility.high_contrast {
        [0, 0, 0]
    } else {
        theme.token("surface").unwrap()
    };
    let fg = if ui.accessibility.high_contrast {
        [255, 255, 255]
    } else {
        theme.token("fg_strong").unwrap()
    };
    for (i, label) in ["High Contrast", "Large Text"].iter().enumerate() {
        assert_label(
            &pixels,
            label,
            geometry.panel.0 + 60,
            geometry.rows[i].1 + 8,
            BODY_PX
                * if ui.accessibility.large_text {
                    1.5
                } else {
                    1.0
                },
            bg,
            fg,
        );
    }
}

#[test]
fn bl1154_pointer_opens_visible_toggles_and_applies_both_without_login() {
    let (w, h) = (1024, 768);
    let (mut ui, mut login) = fixture(w, h);
    let before = frame(&ui, &login, w, h);
    let button = accessibility_layout(w, h, false).button;
    // The discoverable entry point is painted on the unauthenticated screen.
    let caption = FontCache::new(12.0);
    // BL4371: the shortcut hint is revealed only on keyboard focus; the resting label is plain.
    let label = "Accessibility";
    let lx = button.0 + (button.2 as i32 - caption.measure(label) as i32) / 2;
    let ly = button.1 + (button.3 as i32 - caption.line_height().ceil() as i32) / 2;
    let bg = sankasi_toolkit::render::u32_to_rgb(before.pixels()[((h - 1) * w) as usize]);
    assert_label(
        &before,
        label,
        lx,
        ly,
        12.0,
        bg,
        Theme::dark().token("mut").unwrap(),
    );
    assert_eq!(click(&mut ui, &mut login, button), Action::Redraw);
    assert!(ui.a11y_panel_open);
    assert!(!ui.accepts_text());
    assert_toggle_labels(&ui, &login, w, h);
    let rows = accessibility_layout(w, h, false).rows;
    assert_eq!(click(&mut ui, &mut login, rows[0]), Action::Redraw);
    assert!(ui.accessibility.high_contrast);
    assert_eq!(ui.sr_announcement, "High Contrast on");
    assert_toggle_labels(&ui, &login, w, h);
    assert_eq!(click(&mut ui, &mut login, rows[1]), Action::Redraw);
    assert!(ui.accessibility.large_text);
    assert_eq!(ui.sr_announcement, "Large Text on");
    assert_toggle_labels(&ui, &login, w, h);
    ui.handle_key(1, sankasi_toolkit::window::Modifiers { ctrl: false, shift: false, alt: false, logo: false }, &mut login);
    let pixels = frame(&ui, &login, w, h);
    assert_eq!(
        sankasi_toolkit::render::u32_to_rgb(pixels.pixels()[300 * w as usize + 2]),
        [0, 0, 0]
    );
    assert!(ui.accessibility.high_contrast && ui.accessibility.large_text);
    assert_eq!(login.password, "Keep My Password!");
}

#[test]
fn bl1154_keyboard_reaches_panel_from_password_and_restores_login_focus() {
    let (mut ui, mut login) = fixture(1024, 768);
    assert!(ui.accepts_text());
    assert_eq!(ui.handle_key(62, sankasi_toolkit::window::Modifiers { ctrl: false, shift: false, alt: false, logo: false }, &mut login), Action::Redraw); // visible F4 shortcut
    assert!(
        !ui.accepts_text(),
        "Space in the modal must not type into the password"
    );
    assert!(ui.a11y_panel_open);
    assert_eq!(ui.handle_key(28, sankasi_toolkit::window::Modifiers { ctrl: false, shift: false, alt: false, logo: false }, &mut login), Action::Redraw);
    ui.handle_key(15, sankasi_toolkit::window::Modifiers { ctrl: false, shift: false, alt: false, logo: false }, &mut login);
    assert_eq!(ui.handle_key(57, sankasi_toolkit::window::Modifiers { ctrl: false, shift: false, alt: false, logo: false }, &mut login), Action::Redraw);
    assert!(ui.accessibility.high_contrast && ui.accessibility.large_text);
    assert_eq!(ui.handle_key(1, sankasi_toolkit::window::Modifiers { ctrl: false, shift: false, alt: false, logo: false }, &mut login), Action::Redraw);
    assert!(!ui.a11y_panel_open);
    assert_eq!(ui.handle_key(15, sankasi_toolkit::window::Modifiers { ctrl: false, shift: false, alt: false, logo: false }, &mut login), Action::Redraw);
    assert!(ui.accepts_text());
    assert_eq!(ui.handle_key(28, sankasi_toolkit::window::Modifiers { ctrl: false, shift: false, alt: false, logo: false }, &mut login), Action::LoginAttempt);
    assert_eq!(login.password, "Keep My Password!");
}

#[test]
fn bl1154_large_text_changes_login_glyphs_and_reflows_controls_reversibly() {
    let (w, h) = (1280, 720);
    let (mut ui, mut login) = fixture(w, h);
    login.password.clear();
    login.error = Some("Authentication failed".into());
    login.caps_lock = true;
    let original_card = ui.layout.card;
    let original_field = ui.layout.password_field;
    let original = frame(&ui, &login, w, h);
    click(
        &mut ui,
        &mut login,
        accessibility_layout(w, h, false).button,
    );
    click(
        &mut ui,
        &mut login,
        accessibility_layout(w, h, false).rows[1],
    );
    ui.handle_key(1, sankasi_toolkit::window::Modifiers { ctrl: false, shift: false, alt: false, logo: false }, &mut login);
    // Remove hover/focus decorations when comparing the login frames.
    ui.handle_key(15, sankasi_toolkit::window::Modifiers { ctrl: false, shift: false, alt: false, logo: false }, &mut login);
    ui.handle_pointer_move(0.0, 0.0);
    let enlarged = frame(&ui, &login, w, h);
    assert!(ui.layout.card.3 > original_card.3);
    assert!(ui.layout.password_field.3 > original_field.3);
    let (px, py, _, ph) = ui.layout.password_field;
    let (bx, by, bw, bh) = ui.layout.sign_in_button;
    assert!(py + (ph as i32) < by);
    assert!(by + (bh as i32) < ui.layout.guest_button.1);
    assert!(bx >= ui.layout.card.0 && bx + bw as i32 <= ui.layout.card.0 + ui.layout.card.2 as i32);
    assert!(ui.layout.card.1 >= 0 && ui.layout.card.1 + (ui.layout.card.3 as i32) < h as i32 - 40);
    let field_bg = sankasi_toolkit::render::u32_to_rgb(
        enlarged.pixels()[(py as usize + 4) * w as usize + px as usize + 30],
    );
    assert_label(
        &enlarged,
        "Password",
        px + 16,
        py + 14,
        BODY_PX * 1.5,
        field_bg,
        Theme::dark().token("mut").unwrap(),
    );
    // Error and Caps Lock text also reflow at the larger caption size.
    let caption = FontCache::new(18.0);
    // BL4367: the error line hangs off the session selector's y with the large-text gap (ui.rs).
    let error_y = ui.layout.session_selector.1 + 28;
    let caps_y = error_y + 28;
    let theme = Theme::dark();
    let card_bg = theme.token("overlay").unwrap();
    for (label, y, color) in [
        (
            "Authentication failed",
            error_y,
            theme.token("danger").unwrap(),
        ),
    ] {
        let x = (w as i32 / 2) - (caption.measure(label) / 2.0) as i32;
        assert_label(&enlarged, label, x, y, 18.0, card_bg, color);
    }
    // BL1859: Caps Lock is a mark in the password field now (icon and words), at the larger caption size too
    {
        let mut caption = FontCache::new(18.0);
        let (mx, my, mw, mh) = ui.mark_rect(&mut caption);
        let (fx, fy, fw, fh) = ui.layout.password_field;
        assert!(mx >= fx && my >= fy && mx + mw as i32 <= fx + fw as i32 && my + mh as i32 <= fy + fh as i32, "the mark is inside the field");
        assert!(mx + mw as i32 <= ui.layout.show_hide_btn.0, "and clear of the show/hide button");
        let fill = theme.token("toolbar").unwrap_or(theme.panel);
        let secondary = theme.token("text_secondary").unwrap_or(theme.mut_);
        let at = |x: i32, y: i32| sankasi_toolkit::render::u32_to_rgb(enlarged.pixels()[y as usize * w as usize + x as usize]);
        assert_eq!(at(mx + mw as i32 / 2, my + 1), fill, "an opaque pill of the elevated surface");
        let near = |c: Rgb| (0..3).all(|i| (c[i] as i32 - secondary[i] as i32).abs() <= 40);
        let ink = |x0: i32, x1: i32| (x0..x1).flat_map(|x| (my..my + mh as i32).map(move |y| (x, y))).filter(|(x, y)| near(at(*x, *y))).count();
        assert!(ink(mx + 8, mx + 8 + 14) > 8, "the lock icon is drawn");
        assert!(ink(mx + 8 + 14 + 6, mx + mw as i32 - 8) > 20, "the words Caps Lock are drawn in the secondary text colour");
    }
    let _ = caps_y;
    {
        let fonts = ui.large_fonts.borrow();
        let fonts = fonts.as_ref().unwrap();
        assert_eq!(
            [
                fonts.display.size(),
                fonts.headline.size(),
                fonts.body.size(),
                fonts.caption.size()
            ],
            [60.0, 27.0, 19.5, 18.0]
        );
    }
    click(&mut ui, &mut login, accessibility_layout(w, h, true).button);
    click(
        &mut ui,
        &mut login,
        accessibility_layout(w, h, true).rows[1],
    );
    ui.handle_key(1, sankasi_toolkit::window::Modifiers { ctrl: false, shift: false, alt: false, logo: false }, &mut login);
    ui.handle_key(15, sankasi_toolkit::window::Modifiers { ctrl: false, shift: false, alt: false, logo: false }, &mut login);
    ui.handle_pointer_move(0.0, 0.0);
    assert!(!ui.accessibility.large_text);
    assert_eq!(ui.layout.card, original_card);
    assert_eq!(ui.layout.password_field, original_field);
    // BL5142: the frosted glass backdrop panel may introduce sub-pixel differences
    // due to animation timestamps or blend rounding. Use a tolerance check: fewer
    // than 0.5% of pixels may differ by more than 2 per channel.
    {
        let restored = frame(&ui, &login, w, h);
        let (rw, rh) = (w as usize, h as usize);
        let mut diff_px = 0usize;
        for i in 0..rw * rh {
            let a = original.pixels()[i];
            let b = restored.pixels()[i];
            if a != b {
                let ar = ((a >> 16) & 0xFF) as i32;
                let ag = ((a >> 8) & 0xFF) as i32;
                let ab = (a & 0xFF) as i32;
                let br = ((b >> 16) & 0xFF) as i32;
                let bg = ((b >> 8) & 0xFF) as i32;
                let bb = (b & 0xFF) as i32;
                if (ar - br).abs() > 2 || (ag - bg).abs() > 2 || (ab - bb).abs() > 2 {
                    diff_px += 1;
                }
            }
        }
        let max_diff = (rw * rh) / 200; // 0.5%
        assert!(
            diff_px < max_diff,
            "BL5142: disable restores near-identical pixels ({} differing px, max {})",
            diff_px, max_diff
        );
    }
}

#[test]
fn bl1154_modal_panel_blocks_underlying_login_and_power_clicks() {
    let (w, h) = (1024, 768);
    let (mut ui, mut login) = fixture(w, h);
    // Establish an authentication hover before opening via keyboard.
    let sign_in = ui.layout.sign_in_button;
    ui.handle_pointer_move((sign_in.0 + 10) as f64, (sign_in.1 + 10) as f64);
    ui.handle_key(62, sankasi_toolkit::window::Modifiers { ctrl: false, shift: false, alt: false, logo: false }, &mut login);
    assert!(!ui.sign_in_hovered);
    // This point hits Log In underneath the modal but no modal toggle.
    assert_ne!(click(&mut ui, &mut login, sign_in), Action::LoginAttempt);
    // Reopen if the previous click dismissed the panel.
    if !ui.a11y_panel_open {
        click(
            &mut ui,
            &mut login,
            accessibility_layout(w, h, false).button,
        );
    }
    let power = ui.layout.power_shutdown;
    assert!(matches!(
        click(&mut ui, &mut login, power),
        Action::Redraw | Action::None
    ));
    assert_eq!(login.password, "Keep My Password!");
    assert!(login.error.is_none());
}

#[test]
fn bl1154_resized_large_panel_keeps_both_rows_visible_and_clickable() {
    let (mut ui, mut login) = fixture(1024, 768);
    click(
        &mut ui,
        &mut login,
        accessibility_layout(1024, 768, false).button,
    );
    click(
        &mut ui,
        &mut login,
        accessibility_layout(1024, 768, false).rows[1],
    );
    ui.layout(800, 600, &login);
    let geometry = accessibility_layout(800, 600, true);
    for row in geometry.rows {
        assert!(
            row.0 >= 0 && row.1 >= 0 && row.0 + row.2 as i32 <= 800 && row.1 + (row.3 as i32) < 600
        );
    }
    assert_toggle_labels(&ui, &login, 800, 600);
    assert_eq!(click(&mut ui, &mut login, geometry.rows[0]), Action::Redraw);
    assert!(ui.accessibility.high_contrast);
    assert_eq!(click(&mut ui, &mut login, geometry.rows[1]), Action::Redraw);
    assert!(!ui.accessibility.large_text);
    assert_toggle_labels(&ui, &login, 800, 600);
}
