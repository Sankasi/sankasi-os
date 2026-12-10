//! BL5017 (ux/app-polish-greeter): greeter layout survives a narrow window —
//! the login card and its 320 px column never overflow the surface, so no
//! control is clipped at narrow widths (macOS login keeps its controls inside
//! the window at every size).

use super::*;

fn test_login() -> LoginState {
    LoginState {
        users: vec![GreeterUser { name: "alice".into(), uid: 1000, avatar_path: None }],
        selected_user: 0,
        password: String::new(),
        error: None,
        caps_lock: false,
        greetd_sock: String::new(),
        ..Default::default()
    }
}

/// BL5017: at a narrow surface (600 px, half a laptop screen) the glass card
/// clamps inside the window with a gutter each side, and the password field
/// and Log In button stay inside the card.
#[test]
fn bl5017_narrow_window_keeps_the_card_and_column_inside_the_surface() {
    let login = test_login();
    let mut ui = GreeterUi::new(&login);
    ui.layout(600, 720, &login);

    let (cx, _cy, cw, _ch) = ui.layout.card;
    assert!(cx >= 24, "the card keeps a 24 px left gutter (card_x {cx})");
    assert!(cx + cw as i32 <= 600 - 24, "the card keeps a 24 px right gutter");

    let (fx, fy, fw, _fh) = ui.layout.password_field;
    assert!(fx >= cx, "the password field starts inside the card");
    assert!(fx + fw as i32 <= cx + cw as i32, "the password field ends inside the card");

    let (bx, by, bw, _bh) = ui.layout.sign_in_button;
    assert!(bx >= cx, "the Log In button starts inside the card");
    assert!(bx + bw as i32 <= cx + cw as i32, "the Log In button ends inside the card");
    assert_eq!(bw, fw, "BL4368: the button keeps the column's shared width");
    let _ = fy + by;
}

/// BL5017: the full-size layout is unchanged — the shipped 1920x1080 geometry
/// still centres the 600 px card and the 320 px column (no regression).
#[test]
fn bl5017_full_size_layout_is_unchanged() {
    let login = test_login();
    let mut ui = GreeterUi::new(&login);
    ui.layout(1920, 1080, &login);

    let (cx, _cy, cw, _ch) = ui.layout.card;
    assert_eq!(cw, 600, "the card keeps its 600 px mockup width");
    assert_eq!(cx, 960 - 300, "the card stays centred");

    let (fx, _fy, fw, _fh) = ui.layout.password_field;
    assert_eq!(fw, 320, "BL4368: the column keeps its 320 px width");
    assert_eq!(fx, 960 - 160, "the column stays centred");
}
