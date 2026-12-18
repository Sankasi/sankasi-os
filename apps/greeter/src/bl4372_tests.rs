//! BL4372 (design greeter review 4 Dec): the user picture stays, no outline around
//! it.
use super::*;
use crate::login::{GreeterUser, LoginState};
use sankasi_toolkit::render::Renderer;
use sankasi_toolkit::text::FontCache;

fn login_with_picture(name: &str) -> LoginState {
    LoginState {
        users: vec![GreeterUser { name: name.into(), uid: 1000, avatar_path: None }],
        selected_user: 0,
        ..Default::default()
    }
}

fn draw(login: &LoginState, ui: &mut GreeterUi, w: u32, h: u32) -> Renderer {
    ui.layout(w, h, login);
    ui.set_wallpaper(login.selected_username(), w, h, None);
    let theme = Theme::dark();
    let mut r = Renderer::new(w, h);
    let (mut f1, mut f2, mut f3, mut f4) = (FontCache::new(40.0), FontCache::new(HEADLINE_PX), FontCache::new(BODY_PX), FontCache::new(12.0));
    ui.draw(&mut r, &theme, &mut f1, &mut f2, &mut f3, &mut f4, login);
    r
}

#[test]
fn bl4372_the_avatar_circle_has_no_outer_ring() {
    let login = login_with_picture("tester");
    let mut ui = GreeterUi::new(&login);
    let (w, h) = (1280u32, 720u32);
    let buf = draw(&login, &mut ui, w, h);
    // The avatar centre and radius come from the shipped layout.
    let (cx, cy, r) = (ui.layout.avatar_cx, ui.layout.avatar_cy, ui.layout.avatar_r as i32);
    let theme = Theme::dark();
    let accent = theme.token("accent").unwrap_or([53, 105, 189]);
    // Sample just OUTSIDE the avatar circle: before BL4372 an accent ring (r+2)
    // painted there; after it the pixel is the matte gradient.
    let checked = 0;
    let mut accent_px = 0;
    for step in 0..32 {
        let angle = step as f32 / 32.0 * std::f32::consts::TAU;
        for dr in [2i32, 4] {
            let x = cx + ((r + dr) as f32 * angle.cos()).round() as i32;
            let y = cy + ((r + dr) as f32 * angle.sin()).round() as i32;
            if x < 0 || y < 0 || x >= w as i32 || y >= h as i32 { continue; }
            let px = sankasi_toolkit::render::u32_to_rgb(buf.pixels()[(y as usize) * w as usize + x as usize]);
            let is_accent = (px[0] as i32 - accent[0] as i32).abs() <= 12
                && (px[1] as i32 - accent[1] as i32).abs() <= 12
                && (px[2] as i32 - accent[2] as i32).abs() <= 12;
            if is_accent { accent_px += 1; }
            let _ = checked;
        }
    }
    assert_eq!(accent_px, 0, "no accent-ring pixels around the avatar (outline removed by BL4372)");
}

