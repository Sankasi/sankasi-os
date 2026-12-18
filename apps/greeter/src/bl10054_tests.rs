//! BL10054: the login screen names the person by the full name the installer wrote (`useradd -c`), as on a Mac, not by the
//! login name.
use crate::login::{gecos_full_name, remember_full_name, GreeterUser, LoginState};
use crate::ui::GreeterUi;

#[test]
fn the_login_screen_shows_the_full_name() {
    assert_eq!(gecos_full_name("ann:x:1000:1000:Ann Lee:/home/ann:/bin/bash"), "Ann Lee");
    assert_eq!(gecos_full_name("bob:x:1001:1001:Bob Stone,,,:/home/bob:/bin/bash"), "Bob Stone");
    assert_eq!(gecos_full_name("cy:x:1002:1002::/home/cy:/bin/bash"), "");
    remember_full_name("bl10054ann", "Ann Lee");
    let mut login = LoginState::new();
    login.users = vec![
        GreeterUser { name: "bl10054ann".into(), uid: 1000, avatar_path: None },
        GreeterUser { name: "bl10054cy".into(), uid: 1002, avatar_path: None },
    ];
    login.selected_user = 0;
    let mut ui = GreeterUi::new(&login);
    ui.layout(1920, 1080, &login);
    let labels: Vec<String> = ui.a11y_tree(&login).into_iter().map(|(_, l, _)| l).collect();
    assert!(labels.iter().any(|l| l == "User Ann Lee, selected"), "{labels:?}");
    assert!(labels.iter().any(|l| l == "User bl10054cy"), "no full name: the login name: {labels:?}");
    // the login itself still uses the login name
    assert_eq!(login.selected_username(), "bl10054ann");
}

/// BL10054: a computer with no Wi-Fi that is online by cable says "Ethernet", not "No Wi-Fi Adapter".
#[test]
fn a_wired_computer_says_ethernet() {
    use crate::wifi_menu::{radio_from_devices, Radio};
    assert_eq!(radio_from_devices("ethernet:connected\nloopback:connected (externally)\n"), Some(Radio::Wired));
    assert_eq!(radio_from_devices("ethernet:unavailable\nloopback:unmanaged\n"), Some(Radio::NoAdapter));
    assert_eq!(radio_from_devices("wifi:disconnected\nethernet:connected\n"), None, "a Wi-Fi device is asked about its networks");
    let mut m = crate::wifi_menu::WifiMenu::new(std::sync::Arc::new(crate::wifi_menu::NetworkManager));
    m.radio = Radio::Wired;
    assert_eq!(m.label("x"), "Ethernet");
}

/// design review 17 Dec: an account with no picture of its own shows one of the 12 Suggestions on the login screen (the same one Settings
/// shows for it), not grey initials.
#[test]
fn an_account_without_a_picture_shows_its_suggestion() {
    let a = crate::ui::suggestion_face("ada", 64).expect("a picture");
    assert_eq!(a.len(), 64 * 64 * 4);
    assert_eq!(a, crate::ui::suggestion_face("ada", 64).unwrap(), "the same account, the same picture");
    let i = sankasi_avatars::gallery::suggestion_for("ada");
    assert_eq!(*a, sankasi_avatars::gallery::picture_rgba(i, 64).unwrap(), "one of the Suggestions");
    // a colour picture, not the grey monogram disc
    let chroma = a.chunks(4).filter(|p| p[3] > 200 && p[..3].iter().max().unwrap() - p[..3].iter().min().unwrap() > 40).count();
    assert!(chroma > 64 * 64 / 4, "a colour picture: {chroma}");
    let src = include_str!("ui.rs");
    assert!(src.contains(".or_else(|| user.and_then(|u| suggestion_face(&u.name"), "the avatar row falls back to the Suggestion");
}
