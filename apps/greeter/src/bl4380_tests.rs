//! BL4380 (owner the test laptop 4 Dec: "text box, I don't know whether I'm typing or not"): the focused password field on the greeter is unmistakable — a 3 px accent ring at 50% alpha outside its border, a 2 px insertion caret blinking 530 ms on / off (solid while typing), the placeholder dimmed to text_tertiary, and dots per typed character.
use super::*;
use crate::login::{GreeterUser, LoginState};
use sankasi_toolkit::render::Renderer;
use sankasi_toolkit::text::FontCache;

fn draw(login: &LoginState, ui: &mut GreeterUi, w: u32, h: u32) -> Renderer {
    ui.layout(w, h, login);
    ui.set_wallpaper(login.selected_username(), w, h, None);
    let theme = Theme::dark();
    let mut r = Renderer::new(w, h);
    let (mut f1, mut f2, mut f3, mut f4) = (FontCache::new(40.0), FontCache::new(HEADLINE_PX), FontCache::new(BODY_PX), FontCache::new(12.0));
    ui.draw(&mut r, &theme, &mut f1, &mut f2, &mut f3, &mut f4, login);
    r
}

fn base() -> (LoginState, GreeterUi) {
    let login = LoginState {
        users: vec![GreeterUser { name: "tester".into(), uid: 1000, avatar_path: None }],
        selected_user: 0,
        ..Default::default()
    };
    let ui = GreeterUi::new(&login);
    (login, ui)
}

fn field_rect(ui: &GreeterUi) -> (i32, i32, i32, i32) {
    let (px, py, pw, ph) = ui.layout.password_field;
    (px, py, pw as i32, ph as i32)
}

#[test]
fn bl4380_the_placeholder_dims_while_focused_and_the_caret_blinks() {
    let (login, mut ui) = base();
    let (w, h) = (1280u32, 720u32);
    ui.last_typing = Some(std::time::Instant::now()); // the caret is solid
    let focused = draw(&login, &mut ui, w, h);
    let mut ui2 = GreeterUi::new(&login);
    ui2.login_focus = LoginFocus::SignIn;
    let unfocused = draw(&login, &mut ui2, w, h);
    let (px, py, _pw, _ph) = field_rect(&ui);
    // The empty field's inside differs between focused and unfocused (placeholder dim + caret on).
    let mut inside_diffs = 0;
    // BL5142: field is now 48 px tall (was 44); scan the full interior width
    // excluding the inline arrow button zone on the right side of the capsule.
    let (_, _, pw_render, ph_render) = ui.layout.password_field;
    for y in (py + 6)..(py + ph_render as i32 - 6) {
        for x in (px + 12)..(px + pw_render as i32 - 48) {
            let a = focused.pixels()[(y as u32 * w + x as u32) as usize];
            let b = unfocused.pixels()[(y as u32 * w + x as u32) as usize];
            if a != b {
                inside_diffs += 1;
            }
        }
    }
    assert!(inside_diffs > 20, "the focused empty field draws the dimmed placeholder and the caret ({} differing px)", inside_diffs);
    // The caret blink: 530 ms on, then off, and solid right after typing.
    // Over one full 1060 ms blink period (no typing) the caret is on about half the time and off for a real stretch.
    let t0 = std::time::Instant::now();
    let mut on_ms = 0u32;
    let mut longest_off = 0u32;
    let mut run_off = 0u32;
    for i in 0..106u32 {
        let t = t0 + std::time::Duration::from_millis(i as u64 * 10);
        if sankasi_toolkit::controls::caret_blink_on(t, None) {
            on_ms += 10;
            run_off = 0;
        } else {
            run_off += 10;
            longest_off = longest_off.max(run_off);
        }
    }
    assert!((490..=570).contains(&on_ms), "the caret is on about 530 ms of the 1060 ms period (got {on_ms})");
    assert!(longest_off >= 400, "the caret has a real off phase (longest {longest_off} ms)");
    assert!(sankasi_toolkit::controls::caret_blink_on(t0 + std::time::Duration::from_millis(540), Some(t0)), "the caret holds solid for a second after typing");
}

/// Dots appear per typed character: one more masked glyph changes the field's ink.
#[test]
fn bl4380_the_password_shows_a_dot_per_typed_character() {
    let (mut login, mut ui) = base();
    let (w, h) = (1280u32, 720u32);
    let empty = draw(&login, &mut ui, w, h);
    for _ in 0..5 {
        login.push_char('x');
    }
    let typed = draw(&login, &mut ui, w, h);
    let (px, py, _pw, _ph) = field_rect(&ui);
    let mut dot_ink = 0;
    for y in (py + 10)..(py + 34) {
        for x in (px + 14)..(px + 90) {
            let a = typed.pixels()[(y as u32 * w + x as u32) as usize];
            let b = empty.pixels()[(y as u32 * w + x as u32) as usize];
            if a != b {
                dot_ink += 1;
            }
        }
    }
    assert!(dot_ink >= 5, "five typed characters draw five masked dots ({} differing px)", dot_ink);
}
