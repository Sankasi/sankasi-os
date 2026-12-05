//! BL2454 (onboarding/welcome) was the Account step's password validation. BL4442 (design apps review 5 Dec) removed the field: nothing in the
//! wizard sets a password, so the step now confirms who is signed in and Next is never held back by a password.

use super::*;
use sankasi_toolkit::render::Renderer;
use sankasi_ui::theme::Theme;

fn render_account(state: &WelcomeState) -> Renderer {
    let theme = Theme::dark();
    let mut font = FontCache::new(13.0);
    let mut buf = Renderer::new(1024, 768);
    state.draw(&mut buf, &theme, &mut font);
    buf
}

#[test]
fn bl2454_the_account_step_takes_no_password_and_next_is_open() {
    let mut state = WelcomeState::new();
    state.language_touched = true;
    state.step = WelcomeStep::Account;
    state.username = "robin".into();
    state.full_name = "Robin".into();
    assert!(state.password.is_empty());
    for c in "abc".chars() {
        assert!(!state.type_password_char(c), "typing on the Account step goes nowhere: it has no field");
    }
    assert!(state.password.is_empty());
    assert!(!state.password_backspace());
    assert!(state.next_step(), "BL4442: Next advances with no password");
    assert_eq!(state.step, WelcomeStep::Done);
}

#[test]
fn bl2454_the_account_step_shows_no_password_field_meter_or_weak_label() {
    let mut state = WelcomeState::new();
    state.step = WelcomeStep::Account;
    state.username = "robin".into();
    state.full_name = "Robin".into();
    let buf = render_account(&state);
    let with_pw = {
        let mut s2 = WelcomeState::new();
        s2.step = WelcomeStep::Account;
        s2.username = "robin".into();
        s2.full_name = "Robin".into();
        s2.password = "abc".into();
        render_account(&s2)
    };
    assert_eq!(buf.pixels(), with_pw.pixels(), "a password in the state changes nothing on screen: there is no field, meter or helper");
}
