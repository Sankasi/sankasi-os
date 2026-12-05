//! BL3436: the login screen's tree for AT-SPI: every control named and placed where it is drawn, the password never exposed, and a press
//! on a control replayed at its middle.
use super::*;
use sankasi_toolkit::focus::Role;

fn ui_and_login() -> (crate::ui::GreeterUi, crate::login::LoginState) {
    use crate::login::{GreeterUser, LoginState, SessionChoice, SessionType};
    let users = vec![GreeterUser { name: "ada".into(), uid: 1000, avatar_path: None }, GreeterUser { name: "grace".into(), uid: 1001, avatar_path: None }];
    let mut login = LoginState {
        users,
        selected_user: 0,
        password: String::new(),
        error: None,
        caps_lock: false,
        greetd_sock: "/run/greetd.sock".into(),
        allow_guest: true,
    sessions: vec![SessionChoice { id: "sankasi".into(), name: "Sankasi".into(), cmd: vec!["sankasi-session".into()], desktop_names: vec!["sankasi".into()], session_type: SessionType::Wayland }],
        selected_session: 0,
        remembered_file: None,
        lockout_until: None,
        clock: None,
        ..Default::default()
    };
    let mut ui = crate::ui::GreeterUi::new(&login);
    ui.layout(1280, 800, &login);
    login.password = "hunter2".into();
    (ui, login)
}

#[test]
fn the_login_screen_exposes_its_controls_by_name_role_and_rect_and_never_the_password() {
    let (ui, login) = ui_and_login();
    let t = ui.atspi_tree(&login);
    let by = |k: &str| t.nodes.iter().find(|n| n.key == k).unwrap_or_else(|| panic!("no node {k}"));
    assert_eq!((by("password").role, by("password").name.as_str()), (Role::TextField, "Password for ada"));
    assert_eq!(by("password").text.as_ref().unwrap().text, "", "the typed password is never readable");
    assert_eq!(by("sign-in").role, Role::Button);
    assert_eq!(by("guest").name, "Guest session");
    for (k, n) in [("power-suspend", "Suspend"), ("power-restart", "Restart"), ("power-shutdown", "Shut down")] {
        assert_eq!((by(k).role, by(k).name.as_str()), (Role::Button, n));
    }
    assert_eq!(by("show-hide").name, "Show password");
    assert_eq!(by("accessibility").name, "Accessibility options");
    assert!(by("password").focused, "the password field has the focus on arrival");
    assert!(t.nodes.iter().all(|n| n.bounds.w > 0.0 && n.bounds.h > 0.0), "every control has a real rect");
    assert_eq!(t.nodes.iter().filter(|n| n.role == Role::RadioButton).count(), 2, "one tile per user");
    assert!(t.nodes.iter().find(|n| n.key == "user:0").unwrap().selected);
    assert!(t.nodes.iter().all(|n| n.key != "error"), "no error, no alert");
}

#[test]
fn an_error_is_an_alert_and_a_press_target_is_the_middle_of_the_control() {
    let (ui, mut login) = ui_and_login();
    login.error = Some("Wrong password".into());
    let t = ui.atspi_tree(&login);
    let e = t.nodes.iter().find(|n| n.key == "error").unwrap();
    assert_eq!((e.role, e.name.as_str()), (Role::Alert, "Wrong password"));
    let s = t.nodes.iter().find(|n| n.key == "sign-in").unwrap();
    let (x, y) = ui.a11y_target(&login, "sign-in").unwrap();
    assert_eq!((x, y), ((s.bounds.x + s.bounds.w / 2.0) as f64, (s.bounds.y + s.bounds.h / 2.0) as f64));
    assert!(ui.a11y_target(&login, "nonsense").is_none());
}

#[test]
#[ignore]
fn serve_atspi_for_the_headless_test() {
    let (ui, login) = ui_and_login();
    sankasi_a11y::testing::serve("sankasi-greeter", &ui.atspi_tree(&login), 40);
}

/// BL3436: a screen reader on a private accessibility bus reads the login screen and a press on Sign in reaches the greeter.
#[test]
fn bl3436_a_screen_reader_reads_the_login_screen_on_a_private_accessibility_bus_and_presses_sign_in() {
    use sankasi_a11y::testing::{run_headless, Outcome};
    let exe = std::env::current_exe().unwrap();
    let args = ["--ignored", "--exact", "bl3436_a11y_tests::serve_atspi_for_the_headless_test", "--nocapture"];
    let expect = [("entry", "Password for ada"), ("button", "Sign in"), ("button", "Shut down"), ("radio button", "grace")];
    match run_headless("sankasi-greeter", &exe, &args, &expect, Some(("Sign in", "Activate sign-in"))) {
        Outcome::Skipped(why) => eprintln!("SKIP: {why}"),
        Outcome::Passed(text) => eprintln!("{text}"),
        Outcome::Failed(text) => panic!("AT-SPI session failed:\n{text}"),
    }
}
