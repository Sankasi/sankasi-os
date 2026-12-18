//! BL5307, as BL10025 left it: Switch User is a named control of the bottom row, shown when there is somebody to switch to; there is no Log Out on a
//! login window (nobody is logged in), and the name has no pill behind it.
use super::*;
use crate::login::GreeterUser;

fn ui_with(names: &[&str]) -> GreeterUi {
    let login = LoginState {
        users: names.iter().enumerate().map(|(i, n)| GreeterUser { name: (*n).into(), uid: 1000 + i as u32, avatar_path: None }).collect(),
        ..Default::default()
    };
    let mut ui = GreeterUi::new(&login);
    ui.layout(1440, 960, &login);
    ui
}

#[test]
fn bl5307_switch_user_stands_last_in_the_bottom_row_when_there_is_somebody_to_switch_to() {
    let ui = ui_with(&["alice", "bob"]);
    let su = ui.layout.switch_user_button.expect("two users");
    let off = ui.layout.power_shutdown;
    assert!(su.0 >= off.0 + off.2 as i32, "after Shut Down");
    assert_eq!(su.1, off.1, "on the same line");
    assert!(ui_with(&["alice"]).layout.switch_user_button.is_none(), "nobody else to switch to");
}
