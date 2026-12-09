//! BL2522 (login/keyboard-layout, P1): Greeter keyboard layout indicator shows current layout
//! abbreviation (e.g., "US", "DE") with cycle-on-click; BL4371 positions it as a borderless
//! bottom-left utility 24 px from the edges. Test: configure 3 layouts, cycle at
//! greeter, verify indicator position and label update correctly.

use super::*;
use crate::login::{GreeterUser, LoginState, SessionChoice, SessionType};
use crate::ui::{Action, GreeterUi};

/// Create a LoginState with 3 configured keyboard layouts.
fn login_with_layouts() -> LoginState {
    let users = vec![GreeterUser {
        name: "testuser".into(),
        uid: 1000,
        avatar_path: None,
    }];
    LoginState {
        homes: Default::default(),
        users,
        selected_user: 0,
        password: String::new(),
        error: None,
        caps_lock: false,
        greetd_sock: "/run/greetd.sock".into(),
        sessions: vec![SessionChoice {
            id: "sankasi".into(),
            name: "Sankasi".into(),
            cmd: vec!["sankasi-session".into()],
            desktop_names: vec!["sankasi".into()],
            session_type: SessionType::Wayland,
        }],
        selected_session: 0,
        remembered_file: None,
        lockout_until: None,
        clock: None,
        failed_attempts: 0,
        client_cooldown_until: None,
        keyboard_layouts: vec![
            ("US".into(), "English (US)".into()),
            ("DE".into(), "German".into()),
            ("FR".into(), "French".into()),
        ],
        selected_keyboard_layout: 0,
        allow_guest: false,
        authenticating: false,
    }
}

#[test]
fn bl2522_indicator_shows_current_layout_abbreviation() {
    let login = login_with_layouts();
    assert_eq!(login.current_keyboard_layout_abbr(), "US");

    let mut ui = GreeterUi::new(&login);
    ui.layout(1920, 1080, &login);

    // Indicator must be present when layouts are configured.
    assert!(ui.kbd_layout_indicator().is_some(), "indicator must be present with 3 layouts");
}

#[test]
fn bl2522_indicator_sits_at_the_bottom_left_utility_corner() {
    let login = login_with_layouts();
    let mut ui = GreeterUi::new(&login);
    let (w, h) = (1920u32, 1080u32);
    ui.layout(w, h, &login);

    let (kx, ky, kw, kh) = ui.kbd_layout_indicator().expect("indicator must exist");
    // BL4371: a borderless bottom-left utility, 24 px from the left and bottom
    // edges, as a 44 px-high target — clear of the bottom-centre power row.
    assert_eq!(kx, 24, "indicator is 24 px from the left edge");
    assert_eq!(ky, h as i32 - 24 - kh as i32, "indicator is 24 px from the bottom edge");
    assert_eq!(kh, 44, "indicator keeps its 44 px target height");
    assert_eq!(kw, 44, "indicator keeps its 44 px target width");
    // It no longer crowds the power row: no overlap with any power button.
    let (px, py, pw, ph) = ui.power_suspend_rect();
    let sep = kx + kw as i32 <= px || px + pw as i32 <= kx || ky + kh as i32 <= py || py + ph as i32 <= ky;
    assert!(sep, "indicator must not overlap the power row");
}

#[test]
fn bl2522_cycle_updates_abbreviation_and_selected_index() {
    let mut login = login_with_layouts();
    assert_eq!(login.selected_keyboard_layout, 0);
    assert_eq!(login.current_keyboard_layout_abbr(), "US");

    login.next_keyboard_layout();
    assert_eq!(login.selected_keyboard_layout, 1);
    assert_eq!(login.current_keyboard_layout_abbr(), "DE");

    login.next_keyboard_layout();
    assert_eq!(login.selected_keyboard_layout, 2);
    assert_eq!(login.current_keyboard_layout_abbr(), "FR");

    // Wraps around to first layout.
    login.next_keyboard_layout();
    assert_eq!(login.selected_keyboard_layout, 0);
    assert_eq!(login.current_keyboard_layout_abbr(), "US");
}

#[test]
fn bl2522_click_indicator_cycles_layout_and_triggers_redraw() {
    let mut login = login_with_layouts();
    let mut ui = GreeterUi::new(&login);
    ui.layout(1920, 1080, &login);

    let (kx, ky, kw, kh) = ui.kbd_layout_indicator().expect("indicator must exist");
    // Click centre of the indicator.
    ui.set_last_click(kx + kw as i32 / 2, ky + kh as i32 / 2);
    let action = ui.handle_click(&mut login);

    assert_eq!(login.selected_keyboard_layout, 1, "click must cycle to next layout");
    assert_eq!(login.current_keyboard_layout_abbr(), "DE");
    assert!(matches!(action, Action::Redraw), "click must trigger redraw");
}

#[test]
fn bl2522_no_indicator_when_no_layouts_configured() {
    let mut login = login_with_layouts();
    login.keyboard_layouts.clear();

    let mut ui = GreeterUi::new(&login);
    ui.layout(1920, 1080, &login);

    assert!(ui.kbd_layout_indicator().is_none(), "no indicator when no layouts configured");
}

#[test]
fn bl2522_indicator_renders_correct_abbreviation_after_cycle() {
    let mut login = login_with_layouts();
    let mut ui = GreeterUi::new(&login);
    ui.layout(1920, 1080, &login);

    // Cycle to DE.
    login.next_keyboard_layout();
    assert_eq!(login.current_keyboard_layout_abbr(), "DE");

    // Re-layout to update indicator position (it stays the same, but state is fresh).
    ui.layout(1920, 1080, &login);
    assert!(ui.kbd_layout_indicator().is_some());

    // Render and verify the indicator region has non-background pixels (text was drawn).
    let (w, h) = (1920u32, 1080u32);
    let mut buf = Renderer::new(w, h);
    let theme = sankasi_ui::theme::Theme::dark();
    let mut fd = FontCache::new(48.0);
    let mut fh = FontCache::new(24.0);
    let mut fb = FontCache::new(13.0);
    let mut fc = FontCache::new(11.0);
    ui.draw(&mut buf, &theme, &mut fd, &mut fh, &mut fb, &mut fc, &login);

    let (kx, ky, kw, kh) = ui.kbd_layout_indicator().unwrap();
    // Sample centre of the indicator — should have text pixels (non-zero alpha).
    let cx = kx + kw as i32 / 2;
    let cy = ky + kh as i32 / 2;
    let px = buf.pixels()[(cy as u32 * w + cx as u32) as usize];
    // The pixel should not be fully transparent (alpha > 0 means something was drawn).
    assert!(px != 0, "indicator centre must have rendered content after cycling to DE");
}