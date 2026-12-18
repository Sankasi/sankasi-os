//! BL9013: the greeter on a bright wallpaper: the name and the clock keep their contrast, the password capsule stays readable.
use crate::login::{GreeterUser, LoginState};
use super::{GreeterUi, BODY_PX, HEADLINE_PX};
use sankasi_toolkit::render::Renderer;
use sankasi_toolkit::text::FontCache;
use sankasi_ui::theme::Theme;

fn rel_lum(c: [u8; 3]) -> f32 {
    let f = |v: u8| { let v = v as f32 / 255.0; if v <= 0.03928 { v / 12.92 } else { ((v + 0.055) / 1.055).powf(2.4) } };
    0.2126 * f(c[0]) + 0.7152 * f(c[1]) + 0.0722 * f(c[2])
}

fn contrast_with_white(c: [u8; 3]) -> f32 {
    1.05 / (rel_lum(c) + 0.05)
}

fn frame(w: u32, h: u32) -> (Renderer, GreeterUi) {
    let login = LoginState {
        users: vec![GreeterUser { name: "cyora".into(), uid: 1000, avatar_path: None }],
        selected_user: 0,
        ..Default::default()
    };
    let mut ui = GreeterUi::new(&login);
    ui.layout(w, h, &login);
    ui.clock_text = "Sat 12 Dec  10:45 AM".into();
    // a pure white wallpaper: the hardest backdrop for white text
    ui.set_wallpaper(login.selected_username(), w, h, Some(vec![0x00FF_FFFFu32; (w * h) as usize]));
    let mut r = Renderer::new(w, h);
    let theme = Theme::dark();
    ui.draw(&mut r, &theme, &mut FontCache::new(40.0), &mut FontCache::new(HEADLINE_PX), &mut FontCache::new(BODY_PX), &mut FontCache::new(12.0), &login);
    (r, ui)
}

fn px(r: &Renderer, x: i32, y: i32) -> [u8; 3] {
    let (w, _) = r.size_px();
    let p = r.pixels()[(y as u32 * w + x as u32) as usize];
    [(p >> 16) as u8, (p >> 8) as u8, p as u8]
}

#[test]
fn bl9013_the_name_on_a_white_wallpaper_has_3_to_1_beside_its_letters() {
    let (w, h) = (1280u32, 720u32);
    let (r, _) = frame(w, h);
    // BL10025: no pill: the soft shadow hugs the letters
    let g = sankasi_toolkit::login_mac::geometry(w as f32, h as f32, 1.0, 1.0, 3);
    let best = (g.name.1 as i32..(g.name.1 + g.name.3) as i32).flat_map(|y| (w as i32 / 2 - 15..w as i32 / 2 + 15).map(move |x| (x, y))).map(|(x, y)| contrast_with_white(px(&r, x, y))).fold(0.0f32, f32::max);
    assert!(best >= 3.0, "{best:.2}:1");
}

#[test]
fn bl9013_the_greeter_clock_on_a_white_wallpaper_has_3_to_1_beside_its_strokes_and_no_patch() {
    let (w, h) = (1280u32, 720u32);
    let (r, _ui) = frame(w, h);
    // BL9017: the glyph-hugging shadow, not a patch: 3:1 right beside the strokes, and the wallpaper untouched a clock-height away
    let c = sankasi_toolkit::login_mac::clock(h as f32, 1.0);
    let pts = sankasi_toolkit::login_glass::halo_points(w, h, "10:45 AM", c.time_px, 700, c.time_top);
    let lum: f32 = pts.iter().map(|&(x, y)| rel_lum(px(&r, x as i32, y as i32))).sum::<f32>() / pts.len() as f32;
    let c = 1.05 / (lum + 0.05);
    assert!(c >= 3.0, "the greeter clock is {c:.2}:1 beside its strokes on a white wallpaper");
    let corner = px(&r, 6, 6);
    assert!(corner.iter().all(|v| *v > 190), "nothing is darkened away from the glyphs: {corner:?}");
}
