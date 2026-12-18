//! BL1859, as BL10025 left it: while Caps Lock is on the line under the password field says so in words; nothing when it is off.
use super::*;
use crate::login::GreeterUser;

fn fixture(w: u32, h: u32, caps: bool) -> (GreeterUi, LoginState) {
    let login = LoginState {
        users: vec![GreeterUser { name: "bl1859-user".into(), uid: 1000, avatar_path: None }],
        selected_user: 0,
        password: String::new(),
        error: None,
        caps_lock: caps,
        greetd_sock: String::new(),
        ..Default::default()
    };
    let mut ui = GreeterUi::new(&login);
    ui.clock_text = "Saturday 28 Nov 12:00".into();
    ui.status_text.clear();
    ui.layout(w, h, &login);
    (ui, login)
}

fn frame(ui: &GreeterUi, login: &LoginState, w: u32, h: u32, scale: u32) -> Renderer {
    ui.set_wallpaper(login.selected_username(), w, h, None);
    let mut theme = Theme::dark();
    theme.reduce_transparency = true;
    let mut r = Renderer::new_scaled(w, h, scale);
    ui.draw(&mut r, &theme, &mut FontCache::new(40.0), &mut FontCache::new(HEADLINE_PX), &mut FontCache::new(BODY_PX), &mut FontCache::new(12.0), login);
    r
}

#[test]
fn bl1859_caps_lock_is_said_in_words_under_the_field_at_both_scales() {
    for scale in [1u32, 2] {
        let (w, h) = (1280, 720);
        let (ui_off, login_off) = fixture(w, h, false);
        let (ui_on, login_on) = fixture(w, h, true);
        let off = frame(&ui_off, &login_off, w, h, scale);
        let on = frame(&ui_on, &login_on, w, h, scale);
        let (fx, fy, fw, fh) = ui_on.layout.password_field;
        let bottom = ui_on.layout.card.1 + ui_on.layout.card.3 as i32;
        let (pw, _) = on.size_px();
        let k = scale as i32;
        let mut changed = 0;
        for (i, (a, b)) in off.pixels().iter().zip(on.pixels()).enumerate() {
            if a == b {
                continue;
            }
            let (x, y) = ((i as u32 % pw) as i32 / k, (i as u32 / pw) as i32 / k);
            if x >= fx + 8 && x < fx + 18 && y >= fy && y < fy + fh as i32 {
                continue; // the caret, which blinks
            }
            assert!(x >= fx - 4 && x < fx + fw as i32 + 4 && y >= fy + fh as i32 && y <= bottom + 4, "@{scale}x: only the line under the field changes, not {x},{y}");
            changed += 1;
        }
        assert!(changed > 150 * (k * k) as usize, "@{scale}x: the words are drawn: {changed}");
    }
}
