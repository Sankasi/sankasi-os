//! BL1117: the greeter's first frame contains the login card with the blue "Log In" button, so the
//! SANKASI_GREETER_READY marker (now emitted after present_frame) accurately signals the form is
//! visible. The SC8 check looks for accent-colour pixels (~53,105,189) in the bottom two-thirds of
//! the screen; this test asserts the same condition on the rendered frame.
use super::*;
use crate::login::{GreeterUser, LoginState, SessionChoice};

fn first_frame(w: u32, h: u32) -> Renderer {
    let login = LoginState {
        users: vec![GreeterUser { name: "testuser".into(), uid: 1000, avatar_path: None }],
        sessions: vec![SessionChoice {
            id: "sankasi".into(),
            name: "Sankasi OS".into(),
            cmd: vec!["start".into()],
            desktop_names: vec![],
            session_type: crate::login::SessionType::Wayland,
        }],
        ..Default::default()
    };
    let mut ui = GreeterUi::new(&login);
    ui.clock_text = "Friday 5 Dec 12:00".into();
    ui.status_text.clear();
    ui.layout(w, h, &login);
    ui.set_wallpaper(login.selected_username(), w, h, None);
    let mut theme = Theme::dark();
    theme.reduce_transparency = true;
    let mut buf = Renderer::new(w, h);
    ui.draw(
        &mut buf,
        &theme,
        &mut FontCache::new(40.0),
        &mut FontCache::new(crate::ui::HEADLINE_PX),
        &mut FontCache::new(crate::ui::BODY_PX),
        &mut FontCache::new(12.0),
        &login,
    );
    buf
}

/// The SC8 check's login_ui_visible counts pixels near RGB(53,105,189) in the bottom two-thirds.
/// This test applies the same algorithm to the rendered first frame and asserts >150 hits,
/// confirming the Log In button (accent fill) is painted before SANKASI_GREETER_READY fires.
#[test]
fn bl1117_first_frame_has_login_button_accent_pixels() {
    let buf = first_frame(1920, 1080);
    let (w, h) = buf.size();
    let px = buf.pixels();
    let mut n = 0u64;
    for y in (h / 3)..h {
        for x in (0..w).step_by(5) {
            let i = (y * w + x) as usize;
            let p = px[i];
            let r = ((p >> 16) & 0xFF) as i32;
            let g = ((p >> 8) & 0xFF) as i32;
            let b = (p & 0xFF) as i32;
            if (r - 53).abs() < 24 && (g - 105).abs() < 24 && (b - 189).abs() < 24 {
                n += 1;
            }
        }
    }
    assert!(
        n > 150,
        "BL1117: first frame must contain >150 accent-colour pixels in bottom 2/3 (got {}); \
         the Log In button was not drawn before SANKASI_GREETER_READY",
        n
    );
}

/// At scale 2 (HiDPI) the login button must still be visible with accent pixels.
#[test]
fn bl1117_first_frame_at_scale_2_has_login_button() {
    let buf = first_frame(3840, 2160);
    let (w, h) = buf.size();
    let px = buf.pixels();
    let mut n = 0u64;
    for y in (h / 3)..h {
        for x in (0..w).step_by(10) {
            let i = (y * w + x) as usize;
            let p = px[i];
            let r = ((p >> 16) & 0xFF) as i32;
            let g = ((p >> 8) & 0xFF) as i32;
            let b = (p & 0xFF) as i32;
            if (r - 53).abs() < 24 && (g - 105).abs() < 24 && (b - 189).abs() < 24 {
                n += 1;
            }
        }
    }
    assert!(
        n > 150,
        "BL1117: first frame at 3840x2160 must contain >150 accent-colour pixels in bottom 2/3 (got {})",
        n
    );
}