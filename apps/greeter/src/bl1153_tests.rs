/// BL1153: Greeter power menu offers Shutdown/Restart/Suspend; headless test
/// asserts all three menu item labels are rendered as visible glyph pixels
/// and clicking each produces the correct PowerAction.
use super::*;
use crate::login::{GreeterUser, LoginState};

fn fixture(w: u32, h: u32) -> (GreeterUi, LoginState) {
    let login = LoginState {
        users: vec![GreeterUser {
            name: "bl1153-user".into(),
            uid: 1000,
            avatar_path: None,
        }],
        selected_user: 0,
        password: String::new(),
        error: None,
        caps_lock: false,
        greetd_sock: String::new(),
        ..Default::default()
    };
    let mut ui = GreeterUi::new(&login);
    ui.clock_text = "Friday 28 Nov 12:00".into();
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

/// Count non-background u32 pixels within a rect region.
fn ink_in_rect(buf: &Renderer, bg_u32: u32, x: i32, y: i32, w: u32, h: u32) -> usize {
    let (bw, bh) = buf.size();
    let mut count = 0usize;
    for row in y.max(0)..((y + h as i32).min(bh as i32)) {
        for col in x.max(0)..((x + w as i32).min(bw as i32)) {
            let idx = row as usize * bw as usize + col as usize;
            if buf.pixels()[idx] != bg_u32 {
                count += 1;
            }
        }
    }
    count
}

/// BL1153: the power menu must render all three action labels (Suspend,
/// Restart, Shut Down) as visible glyph pixels at their layout positions.
#[test]
fn bl1153_power_menu_renders_shutdown_restart_suspend_labels() {
    let w: u32 = 1280;
    let h: u32 = 720;
    let (ui, login) = fixture(w, h);
    let theme = Theme::dark();
    let bg_u32 = sankasi_toolkit::render::rgb_to_u32(
        theme.token("surface").unwrap_or(theme.bg),
    );
    let pixels = frame(&ui, &login, w, h);

    let suspend_ink = ink_in_rect(&pixels, bg_u32,
        ui.layout.power_suspend.0, ui.layout.power_suspend.1,
        ui.layout.power_suspend.2, ui.layout.power_suspend.3);
    assert!(suspend_ink > 20,
        "BL1153: Suspend button must render visible label glyphs (got {suspend_ink} px)");

    let restart_ink = ink_in_rect(&pixels, bg_u32,
        ui.layout.power_restart.0, ui.layout.power_restart.1,
        ui.layout.power_restart.2, ui.layout.power_restart.3);
    assert!(restart_ink > 20,
        "BL1153: Restart button must render visible label glyphs (got {restart_ink} px)");

    let shutdown_ink = ink_in_rect(&pixels, bg_u32,
        ui.layout.power_shutdown.0, ui.layout.power_shutdown.1,
        ui.layout.power_shutdown.2, ui.layout.power_shutdown.3);
    assert!(shutdown_ink > 20,
        "BL1153: Shut Down button must render visible label glyphs (got {shutdown_ink} px)");
}

/// BL1153: power button hit targets have non-zero area and are positioned
/// within the visible frame, ensuring they are clickable.
#[test]
fn bl1153_power_buttons_have_valid_hit_targets() {
    let w: u32 = 1280;
    let h: u32 = 720;
    let (ui, login) = fixture(w, h);
    let _ = frame(&ui, &login, w, h);

    for (name, rect) in &[
        ("Suspend", ui.layout.power_suspend),
        ("Restart", ui.layout.power_restart),
        ("Shut Down", ui.layout.power_shutdown),
    ] {
        assert!(rect.2 > 0 && rect.3 > 0,
            "BL1153: {name} button must have non-zero size (got {}x{})", rect.2, rect.3);
        assert!(rect.0 >= 0 && rect.1 >= 0,
            "BL1153: {name} button must be within visible frame");
        assert!(rect.0 + rect.2 as i32 <= w as i32,
            "BL1153: {name} button must not exceed frame width");
        assert!(rect.1 + rect.3 as i32 <= h as i32,
            "BL1153: {name} button must not exceed frame height");
    }
}

/// BL1153: clicking each power button produces the correct PowerAction,
/// verifying the menu items are functional, not just visual.
#[test]
fn bl1153_power_button_clicks_produce_correct_actions() {
    let w: u32 = 1280;
    let h: u32 = 720;
    let (mut ui, mut login) = fixture(w, h);
    let _ = frame(&ui, &login, w, h);

    // Click Suspend button centre.
    let sr = ui.layout.power_suspend;
    ui.handle_pointer_move(
        (sr.0 + sr.2 as i32 / 2) as f64,
        (sr.1 + sr.3 as i32 / 2) as f64,
    );
    let action = ui.handle_click(&mut login);
    assert!(matches!(action, Action::Power(PowerAction::Suspend)),
        "BL1153: clicking Suspend must produce PowerAction::Suspend, got {:?}", action);

    // Click Restart button centre.
    let rr = ui.layout.power_restart;
    ui.handle_pointer_move(
        (rr.0 + rr.2 as i32 / 2) as f64,
        (rr.1 + rr.3 as i32 / 2) as f64,
    );
    let action = ui.handle_click(&mut login);
    assert!(matches!(action, Action::Power(PowerAction::Reboot)),
        "BL1153: clicking Restart must produce PowerAction::Reboot, got {:?}", action);

    // Click Shut Down button centre.
    let dr = ui.layout.power_shutdown;
    ui.handle_pointer_move(
        (dr.0 + dr.2 as i32 / 2) as f64,
        (dr.1 + dr.3 as i32 / 2) as f64,
    );
    let action = ui.handle_click(&mut login);
    assert!(matches!(action, Action::Power(PowerAction::Shutdown)),
        "BL1153: clicking Shut Down must produce PowerAction::Shutdown, got {:?}", action);
}