//! BL4368, as BL10025 left it: the submit arrow is inside the field's right end, and the keyboard focus on it can be seen.
use super::*;
use crate::login::LoginState;

#[test]
fn bl4368_the_arrow_is_inside_the_field_and_shows_the_keyboard_focus() {
    let login = LoginState::new();
    let (w, h) = (1920u32, 1080u32);
    let shot = |focus: LoginFocus| {
        let mut ui = GreeterUi::new(&login);
        ui.layout(w, h, &login);
        ui.set_wallpaper(login.selected_username(), w, h, None);
        ui.login_focus = focus;
        let mut buf = Renderer::new(w, h);
        ui.draw(&mut buf, &Theme::dark(), &mut FontCache::new(40.0), &mut FontCache::new(HEADLINE_PX), &mut FontCache::new(BODY_PX), &mut FontCache::new(12.0), &login);
        (ui, buf)
    };
    let (ui, field) = shot(LoginFocus::Password);
    let (_, arrow) = shot(LoginFocus::SignIn);
    let (f, a) = (ui.layout.password_field, ui.layout.sign_in_button);
    assert!(a.0 > f.0 && a.0 + a.2 as i32 <= f.0 + f.2 as i32 && a.1 >= f.1 && a.1 + a.3 as i32 <= f.1 + f.3 as i32, "{a:?} in {f:?}");
    let changed = (a.1..a.1 + a.3 as i32).flat_map(|y| (a.0..a.0 + a.2 as i32).map(move |x| (y as u32 * w + x as u32) as usize)).filter(|&i| field.pixels()[i] != arrow.pixels()[i]).count();
    assert!(changed > 60, "the arrow with the keyboard focus is drawn, with its ring: {changed}");
}
