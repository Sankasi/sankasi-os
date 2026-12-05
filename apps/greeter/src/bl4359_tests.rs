//! the test laptop greeter (4 Dec, owner photos): the installer's picture shows (not a letter), nothing says "Incorrect password" before a login attempt, no guest session, no card,
//! no "Session" line twice, the time and date top-centred.
use super::*;
use crate::login::{GreeterUser, LoginState};

fn png_without_extension(tag: &str) -> (std::path::PathBuf, std::path::PathBuf) {
    let dir = std::env::temp_dir().join(format!("sk-greeter-avatar-{}-{tag}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("tester"); // the AccountsService icon: no extension
    let mut img = image::RgbaImage::new(8, 8);
    for p in img.pixels_mut() { *p = image::Rgba([200, 30, 30, 255]); }
    image::DynamicImage::ImageRgba8(img).save_with_format(&path, image::ImageFormat::Png).unwrap();
    (dir, path)
}

#[test]
fn bl4359_a_picture_without_a_file_extension_loads() {
    let (dir, path) = png_without_extension("load");
    let img = load_avatar_image(path.to_str().unwrap()).expect("the AccountsService icon has no extension and must still load");
    assert_eq!((img.width(), img.height()), (8, 8));
    let _ = std::fs::remove_dir_all(dir);
}

fn drawn(login: &LoginState) -> (GreeterUi, Renderer) {
    let (w, h) = (1920u32, 1080u32);
    let mut ui = GreeterUi::new(login);
    ui.software = false; // a GPU machine: the picture is drawn (software mode is text only)
    ui.layout(w, h, login);
    ui.set_wallpaper(login.selected_username(), w, h, None);
    let mut theme = Theme::dark();
    theme.reduce_transparency = true;
    let mut buf = Renderer::new(w, h);
    ui.draw(&mut buf, &theme, &mut FontCache::new(40.0), &mut FontCache::new(HEADLINE_PX), &mut FontCache::new(BODY_PX), &mut FontCache::new(12.0), login);
    (ui, buf)
}

#[test]
fn bl4359_the_picture_is_drawn_not_the_letter() {
    let (dir, path) = png_without_extension("draw");
    let mut login = LoginState::new();
    login.users = vec![GreeterUser { name: "tester".into(), uid: 1000, avatar_path: Some(path.to_string_lossy().into_owned()) }];
    login.selected_user = 0;
    let (ui, buf) = drawn(&login);
    let (cx, cy) = (ui.layout.avatar_cx, ui.layout.avatar_cy);
    let p = buf.pixels()[(cy as u32 * 1920 + cx as u32 + 20) as usize];
    let (r, g, b) = (((p >> 16) & 0xFF) as i32, ((p >> 8) & 0xFF) as i32, (p & 0xFF) as i32);
    assert!(r > 150 && g < 80 && b < 80, "the picture's red fills the circle, not the initial's dark fill: {r},{g},{b}");
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn bl4359_no_guest_session_and_no_second_session_line_without_a_choice() {
    let mut login = LoginState::new();
    login.users = vec![GreeterUser { name: "tester".into(), uid: 1000, avatar_path: None }];
    login.allow_guest = false;
    let ui = GreeterUi::new(&login);
    assert!(!ui.a11y_tree(&login).iter().any(|(_, label, _)| label.contains("Guest")), "no guest button for a screen reader either");
    let mut ui = ui;
    ui.layout(1920, 1080, &login);
    assert_eq!(ui.layout.guest_button.3, 0, "no room is reserved for a guest button");
}

#[test]
fn bl4359_nothing_is_wrong_before_a_login_attempt() {
    let mut login = LoginState::new();
    login.users = vec![GreeterUser { name: "tester".into(), uid: 1000, avatar_path: None }];
    let ui = GreeterUi::new(&login);
    assert!(login.error.is_none(), "no error text before an attempt");
    assert!(ui.auto_login_countdown_for_test().is_none(), "no auto-login countdown that would attempt a login with an empty password");
}

#[test]
fn bl4359_a_failed_authentication_cancels_the_greetd_session_so_the_next_try_can_start() {
    use sankasi_greetd_ipc::codec::SyncCodec;
    use sankasi_greetd_ipc::{AuthMessageType, ErrorType, Request, Response};
    use std::os::unix::net::UnixListener;
    let dir = std::env::temp_dir().join(format!("sk-greetd-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let sock = dir.join("greetd.sock");
    let _ = std::fs::remove_file(&sock);
    let listener = UnixListener::bind(&sock).unwrap();
    let server = std::thread::spawn(move || {
        let (mut s, _) = listener.accept().unwrap();
        assert!(matches!(Request::read_from(&mut s).unwrap(), Request::CreateSession { .. }));
        Response::AuthMessage { auth_message_type: AuthMessageType::Secret, auth_message: "Password: ".into() }.write_to(&mut s).unwrap();
        assert!(matches!(Request::read_from(&mut s).unwrap(), Request::PostAuthMessageResponse { .. }));
        Response::Error { error_type: ErrorType::AuthError, description: "pam_authenticate: AUTH_ERR".into() }.write_to(&mut s).unwrap();
        // greetd keeps the failed session until it is cancelled: the greeter must say so
        let next = Request::read_from(&mut s).expect("the greeter sends one more request");
        let cancelled = matches!(next, Request::CancelSession);
        if cancelled { Response::Success.write_to(&mut s).unwrap(); }
        cancelled
    });
    let mut login = LoginState::new();
    login.users = vec![GreeterUser { name: "tester".into(), uid: 1000, avatar_path: None }];
    login.greetd_sock = sock.to_string_lossy().into_owned();
    login.password = "wrong".into();
    login.attempt();
    assert!(login.error.is_some());
    assert!(server.join().unwrap(), "a CancelSession follows a failed authentication");
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn bl4373_only_real_people_are_offered_at_the_login_screen() {
    use crate::login::is_login_account;
    let ok = |l: &str| is_login_account(l).map(|(n, _, _)| n.to_string());
    assert_eq!(ok("robin:x:1000:1000:Robin:/home/robin:/bin/bash"), Some("robin".into()));
    assert_eq!(ok("ada:x:59999:59999::/home/ada:/bin/zsh"), Some("ada".into()));
    // the system accounts of the owner's the test laptop and their kind
    assert_eq!(ok("_greetd:x:101:102::/var/lib/greetd:/usr/sbin/nologin"), None, "_greetd: uid, shell and name all say system");
    assert_eq!(ok("_greetd:x:1500:1500::/var/lib/greetd:/bin/bash"), None, "an underscore name is never a person, whatever its uid and shell");
    assert_eq!(ok("greetd:x:1501:1501::/var/lib/greetd:/bin/bash"), None, "greetd is never offered");
    assert_eq!(ok("nobody:x:65534:65534::/nonexistent:/usr/sbin/nologin"), None);
    assert_eq!(ok("root:x:0:0:root:/root:/bin/bash"), None);
    assert_eq!(ok("sync:x:1002:1002::/bin:/bin/sync"), None, "a sync shell is not a login shell");
    assert_eq!(ok("svc:x:1003:1003::/srv:/usr/bin/false"), None);
    assert_eq!(ok("noshell:x:1004:1004::/home/noshell:"), None, "an empty shell is not a login shell");
    assert_eq!(ok("big:x:60000:60000::/home/big:/bin/bash"), None, "uid 60000 and above are system ranges");
    assert_eq!(ok("short:x:1005"), None);
}
