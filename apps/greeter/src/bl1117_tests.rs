//! BL1117: the greeter's first frame contains the login form, so the SANKASI_GREETER_READY marker (emitted after present_frame) means the form is
//! visible. The release checks look for the form on the screen; this test asserts the same condition on the rendered frame.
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
    ui.clock_text = "Friday, December 5  12:00 PM".into();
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

/// The release checks (tools/pc3/check-sc8-greeter-recovery.py and tools/vm/qemu_drive.py, `login_look`) find the login window by the white ink of
/// its clock and its bottom row with none beside them. The same rule on the rendered first frame.
#[test]
fn bl1117_the_first_frame_has_the_clock_and_the_bottom_row_the_release_checks_look_for() {
    for (w, h) in [(1920u32, 1080u32), (1280, 800), (1280, 720)] {
        let buf = first_frame(w, h);
        let share = |x0: f32, y0: f32, x1: f32, y1: f32| {
            let pts: Vec<u32> = ((y0 * h as f32) as u32..(y1 * h as f32) as u32).flat_map(|y| ((x0 * w as f32) as u32..(x1 * w as f32) as u32).map(move |x| y * w + x)).collect();
            let white = pts.iter().filter(|&&i| { let p = buf.pixels()[i as usize]; (p >> 16) & 255 >= 240 && (p >> 8) & 255 >= 240 && p & 255 >= 240 }).count();
            white as f32 / pts.len() as f32
        };
        let (clock, beside) = (share(0.34, 0.08, 0.66, 0.24), share(0.10, 0.08, 0.28, 0.24));
        let (row, left) = (share(0.36, 0.90, 0.64, 0.995), share(0.14, 0.90, 0.28, 0.995));
        assert!(clock > 0.02 && clock < 0.5 && beside < 0.002, "{w}x{h}: the clock {clock}, beside it {beside}");
        assert!(row > 0.0015 && row < 0.2 && left < 0.002, "{w}x{h}: the bottom row {row}, left of it {left}");
    }
}
