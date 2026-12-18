//! BL3401: the greeter with no usable GPU: the solid background colour, a solid card, the users as text and no pictures; login unchanged.
use super::*;
use crate::login::{GreeterUser, LoginState, SessionChoice, SessionType};
use sankasi_toolkit::render::Renderer;

fn fixture() -> (GreeterUi, LoginState) {
    let login = LoginState {
        users: vec![GreeterUser { name: "ada".into(), uid: 1000, avatar_path: None }, GreeterUser { name: "grace".into(), uid: 1001, avatar_path: None }],
        sessions: vec![SessionChoice { id: "s".into(), name: "Sankasi".into(), cmd: vec!["s".into()], desktop_names: vec![], session_type: SessionType::Wayland }],
        ..Default::default()
    };
    let mut ui = GreeterUi::new(&login);
    ui.layout(1280, 800, &login);
    (ui, login)
}

fn frame(ui: &GreeterUi, login: &LoginState) -> Renderer {
    let mut theme = Theme::dark();
    theme.reduce_transparency = false;
    // a loud wallpaper that the software screen must not show
    ui.set_wallpaper(login.selected_username(), 1280, 800, Some(vec![0x00FF00FFu32; 1280 * 800]));
    let mut buf = Renderer::new(1280, 800);
    ui.draw(&mut buf, &theme, &mut FontCache::new(40.0), &mut FontCache::new(HEADLINE_PX), &mut FontCache::new(BODY_PX), &mut FontCache::new(12.0), login);
    buf
}

fn px(r: &Renderer, x: i32, y: i32) -> u32 {
    let (w, _) = r.size();
    r.pixels()[y as usize * w as usize + x as usize]
}

#[test]
fn software_mode_draws_the_solid_background_colour_and_not_the_wallpaper() {
    let (mut ui, login) = fixture();
    let normal = frame(&ui, &login);
    ui.software = true;
    let soft = frame(&ui, &login);
    // BL5600: software mode gets the same Liquid Glass design; only the expensive wallpaper blur is skipped, so the
    // colourful gradient stands in (it is the (loud) wallpaper that must not show)
    let mut grad = Renderer::new(1280, 800);
    crate::ui::login_backdrop(&mut grad); sankasi_toolkit::login_mac::dim_argb(grad.pixels_mut());
    let bg = px(&grad, 20, 400);
    assert_eq!(px(&soft, 20, 400), bg, "the plain gradient, not the wallpaper");
    assert_eq!(px(&soft, 1260, 700), px(&grad, 1260, 700));
    assert_ne!(px(&normal, 20, 400), bg, "with the GPU the (loud) wallpaper is under it");
}

#[test]
fn a_software_frame_costs_less_than_a_full_one() {
    let (mut ui, login) = fixture();
    let t = std::time::Instant::now();
    let _ = frame(&ui, &login);
    let full = t.elapsed();
    ui.software = true;
    let t = std::time::Instant::now();
    let _ = frame(&ui, &login);
    let soft = t.elapsed();
    assert!(soft <= full, "software {soft:?} vs full {full:?}");
}
