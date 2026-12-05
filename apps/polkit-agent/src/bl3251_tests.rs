//! BL3251: the keyring unlocks at login with the login password and no prompt is shown; only when that fails does the "Unlock Keyring"
//! prompt appear (Part 3 of docs/design/camera-settings-polkit-keyring.md): old password to unlock, Create New Keyring as a second step, Cancel
//! leaves it locked. The PAM stack of the greetd login is read from the shipped file.
use crate::keyring::*;
use crate::keyring_ui::{compute, draw, draw_state, hit_test, Hit, Layout, UiState};
use crate::ui::{Fonts, PANEL_W};
use sankasi_toolkit::render::{rgb_to_u32, Renderer};
use sankasi_ui::theme::Theme;
use std::cell::{Cell, RefCell};
use std::time::{Duration, Instant};

/// A keyring that is locked until the right password comes, and records what was done to it.
struct Fake {
    locked: Cell<bool>,
    password: RefCell<String>,
    created: RefCell<Vec<String>>,
    unreachable: bool,
}

impl Fake {
    fn locked(pw: &str) -> Self {
        Fake { locked: Cell::new(true), password: RefCell::new(pw.into()), created: RefCell::default(), unreachable: false }
    }
}

impl Keyring for Fake {
    fn is_locked(&self) -> Result<bool, String> {
        if self.unreachable { Err("no Secret Service".into()) } else { Ok(self.locked.get()) }
    }
    fn unlock(&self, password: &str) -> Result<(), UnlockError> {
        if *self.password.borrow() == password {
            self.locked.set(false);
            Ok(())
        } else {
            Err(UnlockError::WrongPassword)
        }
    }
    fn create_new(&self, password: &str) -> Result<(), String> {
        self.created.borrow_mut().push(password.to_string());
        *self.password.borrow_mut() = password.to_string();
        self.locked.set(false);
        Ok(())
    }
    fn change_password(&self, new_password: &str) -> Result<(), String> {
        // BL3523: re-key without losing secrets; the fake just updates the stored password.
        *self.password.borrow_mut() = new_password.to_string();
        Ok(())
    }
}

#[test]
fn an_unlocked_keyring_shows_no_prompt_and_neither_does_a_missing_service() {
    let k = Fake::locked("login-pw");
    k.locked.set(false);
    assert!(!should_prompt(&k), "the login password unlocked it at login: nothing is asked");
    let none = Fake { unreachable: true, ..Fake::locked("x") };
    assert!(!should_prompt(&none), "no Secret Service: no prompt");
    assert!(should_prompt(&Fake::locked("old")), "a keyring still locked after login: the prompt");
}

#[test]
fn the_old_password_unlocks_and_a_wrong_one_says_the_keyring_does_not_match() {
    let k = Fake::locked("old-pw");
    let mut d = KeyringDialog::new();
    d.type_text("guess");
    let (mode, pw) = d.submit().unwrap();
    d.finish(mode, run_submission(&k, mode, &pw));
    assert_eq!(d.error.as_deref(), Some("Password does not match keyring"));
    assert!(d.outcome().is_none() && k.locked.get());
    d.type_text("old-pw");
    assert!(d.error.is_some(), "the error stays while typing");
    let (mode, pw) = d.submit().unwrap();
    assert!(d.error.is_none(), "and goes at the next submission");
    d.finish(mode, run_submission(&k, mode, &pw));
    assert!(!k.locked.get(), "the old password unlocked it");
    // BL3523: the unlock is followed by the step that brings the keyring's password in step with the login password
    assert!(d.outcome().is_none(), "not finished yet: the login password is asked for");
    assert_eq!((d.title(), d.primary_label()), ("Sync Keyring Password", "Sync"));
    d.type_text("login-pw");
    let (mode, pw) = d.submit().unwrap();
    d.finish(mode, run_submission(&k, mode, &pw));
    assert_eq!(d.outcome(), Some(Outcome::Unlocked));
}

#[test]
fn create_new_keyring_is_a_second_step_with_a_warning_and_nothing_is_created_before_it() {
    let k = Fake::locked("old-pw");
    let mut d = KeyringDialog::new();
    assert_eq!((d.title(), d.label(), d.placeholder(), d.primary_label()), ("Unlock Keyring", "Old password", "Old password", "Unlock"));
    d.start_create();
    assert!(k.created.borrow().is_empty(), "choosing it creates nothing");
    assert_eq!((d.title(), d.label(), d.placeholder(), d.primary_label()), ("Create New Keyring", "New keyring password", "New password", "Create"));
    assert!(d.body().contains("deletes the passwords saved in the old one"));
    assert!(d.submit().is_none(), "an empty password is not submitted");
    d.type_text("fresh");
    let (mode, pw) = d.submit().unwrap();
    d.finish(mode, run_submission(&k, mode, &pw));
    assert_eq!(d.outcome(), Some(Outcome::Created));
    assert_eq!(*k.created.borrow(), vec!["fresh".to_string()]);
}

#[test]
fn cancel_and_escape_dismiss_and_leave_the_keyring_locked() {
    let k = Fake::locked("old-pw");
    let mut d = KeyringDialog::new();
    d.type_text("half");
    d.dismiss();
    assert_eq!(d.outcome(), Some(Outcome::Dismissed));
    assert_eq!(d.typed_len(), 0, "what was typed is wiped");
    assert!(k.locked.get(), "still locked: apps that need secrets fail gracefully");
}

#[test]
fn the_tab_order_is_the_field_create_new_keyring_unlock_cancel() {
    let mut d = KeyringDialog::new();
    let mut seen = vec![d.focus()];
    for _ in 0..4 {
        d.tab_forward();
        seen.push(d.focus());
    }
    assert_eq!(seen, [Focus::Field, Focus::Create, Focus::Unlock, Focus::Cancel, Focus::Field]);
    d.tab_backward();
    assert_eq!(d.focus(), Focus::Cancel);
    d.start_create();
    assert_eq!(d.focus_order(), vec![Focus::Field, Focus::Unlock, Focus::Cancel], "no Create New Keyring in the second step");
}

#[test]
fn the_error_fades_in_over_140_ms() {
    let mut d = KeyringDialog::new();
    d.type_text("x");
    let (m, _) = d.submit().unwrap();
    d.finish(m, Err(UnlockError::WrongPassword));
    let t0 = d.error_at.unwrap();
    assert_eq!(d.error_alpha(t0, false), 0.0);
    assert!((d.error_alpha(t0 + Duration::from_millis(70), false) - 0.5).abs() < 0.01);
    assert_eq!(d.error_alpha(t0 + Duration::from_millis(140), false), 1.0);
    assert_eq!(d.error_alpha(t0, true), 1.0);
    assert_eq!(UnlockError::Corrupted.message(), "Keyring data corrupted \u{2014} create a new keyring");
}

const W: u32 = 1280;
const H: u32 = 800;

fn render(d: &KeyringDialog) -> (Renderer, Layout) {
    let theme = Theme::dark();
    let mut fonts = Fonts::new();
    let l = compute(&fonts, d, W, H);
    let mut b = Renderer::new(W, H);
    draw(&mut b, &theme, &mut fonts, d, &l);
    (b, l)
}

fn px(b: &Renderer, x: i32, y: i32) -> u32 {
    b.pixels()[(y as u32 * W + x as u32) as usize]
}

fn ink(b: &Renderer, r: (i32, i32, i32, i32), bg: [u8; 3]) -> usize {
    (r.1..r.1 + r.3).flat_map(|y| (r.0..r.0 + r.2).map(move |x| (x, y))).filter(|&(x, y)| px(b, x, y) != rgb_to_u32(bg)).count()
}

#[test]
fn the_prompt_is_the_polkit_sheet_with_an_accent_icon_a_captioned_field_and_three_buttons() {
    let theme = Theme::dark();
    let popover = theme.token("popover").unwrap_or(theme.panel);
    let (b, l) = render(&KeyringDialog::new());
    assert_eq!(l.panel.2, PANEL_W);
    assert_eq!(l.panel.0, (W as i32 - 400) / 2);
    assert!((l.panel.1 * 2 + l.panel.3 - H as i32).abs() <= 1, "centred");
    assert_eq!((l.icon.2, l.icon.3), (48, 48));
    assert_eq!(px(&b, l.icon.0 + 3, l.icon.1 + 24), rgb_to_u32(theme.accent), "the 48 px icon is accent filled");
    assert!(ink(&b, (l.title.0, l.title.1, 200, 22), popover) > 40, "the title Unlock Keyring is written");
    assert!(l.body.len() >= 2 && l.body.iter().all(|(_, x, _)| *x == l.panel.0 + 24), "the explanation wraps inside the padding");
    assert!(l.label.1 < l.field.1 && ink(&b, (l.label.0, l.label.1, 120, 16), popover) > 20, "the caption above the field");
    assert_eq!(l.field.3, 36);
    // Cancel left, Create New Keyring centre-left, Unlock right; 8 px apart, right-aligned
    let cn = l.create_new.expect("the first step has Create New Keyring");
    assert!(l.cancel.0 + l.cancel.2 + 8 == cn.0 && cn.0 + cn.2 + 8 == l.primary.0, "8 px gaps in the order Cancel, Create New Keyring, Unlock");
    assert_eq!(l.primary.0 + l.primary.2, l.panel.0 + 400 - 24);
    assert!(l.cancel.3 == 32 && cn.3 == 32 && l.primary.3 == 32);
    // the Create New Keyring label is danger-coloured ink
    let danger = theme.token("danger").unwrap_or([0xE8, 0x94, 0x94]);
    let reddish = (cn.1..cn.1 + cn.3).flat_map(|y| (cn.0..cn.0 + cn.2).map(move |x| (x, y))).filter(|&(x, y)| {
        let p = px(&b, x, y);
        let (r, g, bl) = ((p >> 16) as i32 & 255, (p >> 8) as i32 & 255, p as i32 & 255);
        (r - danger[0] as i32).abs() + (g - danger[1] as i32).abs() + (bl - danger[2] as i32).abs() < 40
    }).count();
    assert!(reddish > 20, "danger label ({reddish} px)");
    // the second step has no Create New Keyring button
    let mut two = KeyringDialog::new();
    two.start_create();
    assert!(compute(&Fonts::new(), &two, W, H).create_new.is_none());
}

#[test]
fn clicks_land_on_the_buttons_and_the_error_shows_in_danger_under_the_field() {
    let theme = Theme::dark();
    let mut d = KeyringDialog::new();
    let (_, l) = render(&d);
    assert_eq!(hit_test(&l, l.cancel.0 + 4, l.cancel.1 + 4), Some(Hit::Cancel));
    assert_eq!(hit_test(&l, l.create_new.unwrap().0 + 4, l.cancel.1 + 4), Some(Hit::CreateNew));
    assert_eq!(hit_test(&l, l.primary.0 + 4, l.primary.1 + 4), Some(Hit::Primary));
    d.type_text("x");
    let (m, _) = d.submit().unwrap();
    d.finish(m, Err(UnlockError::WrongPassword));
    let l = compute(&Fonts::new(), &d, W, H);
    assert_eq!(l.status_y, l.field.1 + 36 + 4);
    let mut fonts = Fonts::new();
    let mut b = Renderer::new(W, H);
    draw_state(&mut b, &theme, &mut fonts, &d, &l, &UiState::settled());
    let danger = theme.token("danger").unwrap_or([0xE8, 0x94, 0x94]);
    assert!((l.panel.0 + 24..l.panel.0 + 300).any(|x| (l.status_y..l.status_y + 16).any(|y| {
        let p = px(&b, x, y);
        let (r, g, bl) = ((p >> 16) as i32 & 255, (p >> 8) as i32 & 255, p as i32 & 255);
        (r - danger[0] as i32).abs() + (g - danger[1] as i32).abs() + (bl - danger[2] as i32).abs() < 60
    })), "Password does not match keyring, in danger");
    let _ = Instant::now();
}

// ---- the login stack and the session ----

fn image(rel: &str) -> String {
    std::fs::read_to_string(std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../image").join(rel)).unwrap_or_else(|e| panic!("{rel}: {e}"))
}

/// The greetd login (service sankasi-login in image/greetd/sankasi.toml) unlocks the keyring with the typed password: pam_gnome_keyring is in
/// the auth stack after the password check (the greetd include), starts the daemon in the session, and follows password changes.
#[test]
fn the_login_pam_stack_unlocks_the_keyring_with_the_login_password() {
    assert!(image("greetd/sankasi.toml").contains("service = \"sankasi-login\""));
    let pam = image("guest/sankasi-login");
    let lines: Vec<&str> = pam.lines().map(str::trim).filter(|l| !l.is_empty() && !l.starts_with('#')).collect();
    let at = |pat: &str| lines.iter().position(|l| l.contains(pat));
    let include = at("@include greetd").expect("the normal login stack");
    let auth = lines.iter().position(|l| l.starts_with("auth") && l.contains("pam_gnome_keyring.so")).expect("an auth line for the keyring");
    let session = lines.iter().position(|l| l.starts_with("session") && l.contains("pam_gnome_keyring.so")).expect("a session line for the keyring");
    let password = lines.iter().position(|l| l.starts_with("password") && l.contains("pam_gnome_keyring.so")).expect("a password line for the keyring");
    assert!(auth > include && session > include && password > include, "after the greetd stack that checks the password");
    assert!(lines[auth].starts_with("auth") && lines[auth].contains("optional"), "optional: a failure to unlock never blocks the login");
    assert!(lines[session].contains("auto_start") && lines[session].contains("optional"), "the daemon is started in the session");
    // the guest never reaches it: its auth line ends the stack
    let guest_done = lines.iter().position(|l| l.contains("guest-account") && l.starts_with("auth")).expect("the guest auth line");
    assert!(guest_done < auth && lines[guest_done].contains("success=done"));
}

#[test]
fn the_prompt_starts_with_the_session_and_ships_in_the_image() {
    let desktop = image("autostart/sankasi-keyring-prompt.desktop");
    assert!(desktop.contains("Exec=/usr/bin/sankasi-keyring-prompt"));
    assert!(desktop.contains("Type=Application"));
    let build = image("build-deb.sh");
    for needle in ["sankasi-keyring-prompt\" \"$STG/usr/bin/", "autostart/sankasi-keyring-prompt.desktop", "libpam-gnome-keyring"] {
        assert!(build.contains(needle), "build-deb.sh: {needle}");
    }
    assert!(Theme::dark().dark);
}
