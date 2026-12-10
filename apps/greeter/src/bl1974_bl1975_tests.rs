#![allow(dead_code)] // BL4845 warnings sweep: pre-existing unused items, removal is out of scope
/// BL1974 and BL1975: the greeter reads Reduce motion and Reduce transparency from the system configuration before anyone is
/// chosen, and blanks the outputs after five idle minutes (the clock is injected).
use super::*;
use crate::idle::{IdleBlank, Power, BLANK_AFTER};
use crate::login::{GreeterUser, LoginState};
use crate::system_config;
use std::time::{Duration, Instant};

fn login() -> LoginState {
    LoginState { users: vec![GreeterUser { name: "bl1974-user".into(), uid: 1000, avatar_path: None }], ..Default::default() }
}

fn config(text: Option<&str>) -> (tempfile::TempDir, std::path::PathBuf) {
    let d = tempfile::tempdir().unwrap();
    let p = d.path().join("accessibility.json");
    if let Some(t) = text {
        std::fs::write(&p, t).unwrap();
    }
    (d, p)
}

/// The colour of one card pixel (left edge, mid height: no text or control there) over a flat backdrop of `back`.
fn card_pixel(theme: &Theme, back: u32) -> u32 {
    let (w, h) = (1280u32, 800u32);
    let login = login();
    let mut ui = GreeterUi::new(&login);
    ui.clock_text = "Friday 28 Nov 12:00".into();
    ui.status_text.clear();
    ui.layout(w, h, &login);
    ui.set_wallpaper(login.selected_username(), w, h, Some(vec![back; (w * h) as usize]));
    let mut r = Renderer::new(w, h);
    ui.draw(&mut r, theme, &mut FontCache::new(40.0), &mut FontCache::new(HEADLINE_PX), &mut FontCache::new(BODY_PX), &mut FontCache::new(12.0), &login);
    r.pixels()[(h as usize / 2) * w as usize + (w as usize / 2 - 280)]
}

#[test]
fn bl1974_reduce_motion_from_the_system_configuration_removes_the_card_interpolation() {
    let (_d, p) = config(Some(r#"{"reduce_motion": true}"#));
    let theme = system_config::theme(&p);
    assert!(theme.reduce_motion && !theme.reduce_transparency);
    // the card leaves at once: no eased frames between shown and gone
    assert_eq!(unlock_fade_opacity(0, theme.reduce_motion), 0.0);
    assert_eq!(unlock_fade_opacity(100, theme.reduce_motion), 0.0);
    // and arrives at once: the boot-time fade-in is not used
    assert!(!crate::boot_fade::wanted(Some(5.0), 180.0, true, theme.reduce_motion, false));
    assert_eq!(sankasi_motion::feedback::error_shake_offset(100, theme.reduce_motion), 0.0, "no shake either");
    // without the flag it is eased
    let plain = system_config::theme(&config(Some("{}")).1);
    assert_eq!(unlock_fade_opacity(0, plain.reduce_motion), 1.0);
    let mid = unlock_fade_opacity(100, plain.reduce_motion);
    assert!(mid > 0.0 && mid < 1.0, "{mid}");
    assert!(crate::boot_fade::wanted(Some(5.0), 180.0, true, plain.reduce_motion, false));
}

#[test]
fn bl1974_a_missing_or_broken_configuration_applies_the_defaults() {
    let (d, missing) = config(None);
    assert_eq!(system_config::load(&missing), system_config::Flags::default());
    let t = system_config::theme(&missing);
    assert!(!t.reduce_motion && !t.reduce_transparency);
    for bad in ["", "not json", "[1,2]", r#"{"reduce_motion": "yes"}"#] {
        std::fs::write(d.path().join("bad.json"), bad).unwrap();
        assert_eq!(system_config::load(&d.path().join("bad.json")), system_config::Flags::default(), "{bad:?}");
    }
    let both = system_config::parse(r#"{"reduce_motion": true, "reduce_transparency": true}"#);
    assert!(both.reduce_motion && both.reduce_transparency);
    // the path is this computer's, not a person's
    std::env::remove_var("SANKASI_GREETER_CONFIG");
    assert_eq!(system_config::path(), std::path::PathBuf::from("/etc/sankasi/accessibility.json"));
}

#[derive(Default)]
struct Screen {
    calls: Vec<bool>,
}
impl Power for Screen {
    fn set_on(&mut self, on: bool) -> bool {
        self.calls.push(on);
        true
    }
}

#[test]
fn bl1975_the_outputs_blank_after_five_idle_minutes_and_a_key_wakes_them_with_the_password_field_and_its_text_kept() {
    let t0 = Instant::now();
    let at = |s: u64| t0 + Duration::from_secs(s);
    let (mut idle, mut screen) = (IdleBlank::new(t0), Screen::default());
    let mut login = login();
    let mut ui = GreeterUi::new(&login);
    ui.layout(1280, 800, &login);
    for c in "hunter2".chars() {
        login.push_char(c);
    }
    assert_eq!(BLANK_AFTER, Duration::from_secs(300));
    assert!(!idle.tick(at(299), &mut screen) && screen.calls.is_empty(), "not yet at 4:59");
    // typing is input: no blanking while the field is being typed into
    assert!(!idle.input(at(200), &mut screen));
    login.push_char('!');
    assert!(!idle.tick(at(499), &mut screen) && screen.calls.is_empty(), "five minutes since the last key, not since start");
    assert_eq!(idle.until_blank(at(499)), Some(Duration::from_secs(1)));
    // five minutes after the last input: off
    assert!(idle.tick(at(500), &mut screen));
    assert_eq!(screen.calls, [false]);
    assert!(idle.is_blanked() && idle.until_blank(at(500)).is_none());
    assert!(!idle.tick(at(900), &mut screen), "it is only switched off once");
    // focus was elsewhere when it blanked
    ui.login_focus = LoginFocus::SignIn;
    assert!(!ui.accepts_text());
    // any key (or motion) wakes it, and is swallowed
    assert!(idle.input(at(1000), &mut screen), "this press only woke the screen");
    ui.focus_password();
    assert_eq!(screen.calls, [false, true]);
    assert!(ui.accepts_text(), "the password field has the focus again");
    assert_eq!(login.password, "hunter2!", "what was typed is kept, and the waking key typed nothing");
    assert!(!idle.is_blanked());
    assert!(!idle.input(at(1001), &mut screen), "the next press is an ordinary one");
    // the cycle starts again from the wake
    assert!(!idle.tick(at(1000 + 299), &mut screen));
    assert!(idle.tick(at(1001 + 300), &mut screen));
    // pointer motion wakes it as well
    use sankasi_toolkit::window::WindowEvent;
    assert!(crate::idle::is_input(&WindowEvent::PointerMotion { x: 1.0, y: 2.0 }));
    assert!(crate::idle::is_input(&WindowEvent::Key { keycode: 30, pressed: true, modifiers: Default::default() }));
    assert!(!crate::idle::is_input(&WindowEvent::RedrawNeeded));
}

#[test]
fn bl1975_a_compositor_that_cannot_blank_is_asked_again_only_after_another_interval() {
    struct Refuses(usize);
    impl Power for Refuses {
        fn set_on(&mut self, _: bool) -> bool {
            self.0 += 1;
            false
        }
    }
    let t0 = Instant::now();
    let (mut idle, mut p) = (IdleBlank::new(t0), Refuses(0));
    assert!(!idle.tick(t0 + BLANK_AFTER, &mut p));
    assert!(!idle.tick(t0 + BLANK_AFTER + Duration::from_secs(1), &mut p));
    assert_eq!(p.0, 1, "one refusal, not one per tick");
    assert!(!idle.is_blanked(), "and nothing to wake");
    assert!(!idle.input(t0 + BLANK_AFTER + Duration::from_secs(2), &mut p), "so the next key is an ordinary key");
}

fn frame_of(ui: &GreeterUi, login: &LoginState, theme: &Theme) -> Vec<u32> {
    ui.set_wallpaper(login.selected_username(), 1280, 800, Some(vec![0x00_20_30_40; 1280 * 800]));
    let mut r = Renderer::new(1280, 800);
    ui.draw(&mut r, theme, &mut FontCache::new(40.0), &mut FontCache::new(HEADLINE_PX), &mut FontCache::new(BODY_PX), &mut FontCache::new(12.0), login);
    r.pixels().to_vec()
}

fn wait_changed(w: &system_config::Watcher) -> bool {
    let t0 = Instant::now();
    while t0.elapsed() < Duration::from_secs(5) {
        if w.changed() {
            return true;
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    false
}

fn replace_file(path: &std::path::Path, text: &str) {
    let tmp = path.with_extension("new");
    std::fs::write(&tmp, text).unwrap();
    std::fs::rename(&tmp, path).unwrap(); // the way Settings' helper replaces it
}

#[test]
fn bl2111_a_change_to_the_system_file_reflows_the_login_screen_to_large_text_without_losing_what_was_typed() {
    let d = tempfile::tempdir().unwrap();
    let path = d.path().join("accessibility.json");
    // BL4658: inotify may not be available in headless CI; skip the test
    // rather than failing when the watcher cannot be created.
    let Some(watcher) = system_config::Watcher::new(&path) else {
        eprintln!("BL4658: inotify unavailable; skipping bl2111");
        return;
    };
    let mut login = login();
    for c in "typed-so-far".chars() {
        login.push_char(c);
    }
    let mut theme = system_config::theme(&path);
    let mut ui = GreeterUi::new(&login);
    ui.apply_system_flags(system_config::load(&path));
    ui.layout(1280, 800, &login);
    let before = frame_of(&ui, &login, &theme);
    assert!(!ui.accessibility.large_text && !ui.accessibility.high_contrast, "defaults without a file");
    assert!(!watcher.changed(), "nothing happened yet");

    replace_file(&path, r#"{"large_text": true, "high_contrast": true, "reduce_motion": true}"#);
    assert!(wait_changed(&watcher), "the replacement is seen without polling the file");
    // one pass of the greeter's loop: reload, apply, lay out, draw
    let flags = system_config::load(&path);
    system_config::apply_theme(flags, &mut theme);
    ui.apply_system_flags(flags);
    ui.layout(1280, 800, &login);
    let after = frame_of(&ui, &login, &theme);
    assert!(ui.accessibility.large_text && ui.accessibility.high_contrast && theme.reduce_motion);
    assert_ne!(before, after, "the next frame is laid out for large text and high contrast");
    assert_eq!(login.password, "typed-so-far", "nothing typed is lost");
    assert_eq!(login.selected_username(), "bl1974-user");

    // a damaged file and a removed file both fall back to the defaults
    replace_file(&path, "{ not json");
    assert!(wait_changed(&watcher));
    ui.apply_system_flags(system_config::load(&path));
    assert!(!ui.accessibility.large_text, "invalid: defaults");
    replace_file(&path, r#"{"large_text": true}"#);
    assert!(wait_changed(&watcher));
    ui.apply_system_flags(system_config::load(&path));
    assert!(ui.accessibility.large_text);
    std::fs::remove_file(&path).unwrap();
    assert!(wait_changed(&watcher), "removal is a change too (Use on login screen turned off)");
    ui.apply_system_flags(system_config::load(&path));
    assert!(!ui.accessibility.large_text, "missing: defaults");
    // other files in the directory are not this file
    std::fs::write(d.path().join("other.json"), "{}").unwrap();
    std::thread::sleep(Duration::from_millis(50));
    assert!(!watcher.changed());
}
