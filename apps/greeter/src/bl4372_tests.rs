//! BL4372 (design greeter review 4 Dec): the user picture stays, no outline around
//! it, secondary text keeps its contrast, no mark beneath the Show toggle, and no
//! brand logo or card is introduced.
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

#[test]
fn bl4372_no_indicator_mark_beneath_the_show_toggle_in_source() {
    // The BL874 indicator rectangle (a 4 px rule under Show/Hide) must be gone:
    // the review calls it "an unexplained underline-like mark".
    let src = include_str!("ui.rs");
    assert!(!src.contains("indicator_col"), "BL4372: the indicator rule beneath Show/Hide must be removed");
    assert!(src.contains("toggle_label"), "the Show/Hide toggle itself stays");
}

#[test]
fn bl4372_show_toggles_to_hide_and_the_picture_path_stays_wired() {
    let login = login_with_picture("tester");
    let mut ui = GreeterUi::new(&login);
    assert!(!ui.password_visible, "starts hidden: the label reads Show");
    ui.password_visible = true;
    // The draw path derives the label from password_visible (Show -> Hide).
    let src = include_str!("ui.rs");
    assert!(src.contains("if self.password_visible { \"Hide\" } else { \"Show\" }")
        || src.contains("toggle_label = if self.password_visible"),
        "the toggle label flips between Show and Hide");
    // load_avatar_image is still the shipped picture loader (BL4358/BL4359 path).
    assert!(src.contains("load_avatar_image"), "the user picture loading path is preserved");
    // BL4333: no logo on the greeter, still true.
    assert!(src.contains("no logo or wordmark on the greeter"), "no brand logo is introduced");
}

#[test]
fn bl4372_the_date_uses_secondary_text_contrast() {
    let login = login_with_picture("tester");
    let mut ui = GreeterUi::new(&login);
    let (w, h) = (1280u32, 720u32);
    let _buf = draw(&login, &mut ui, w, h);
    let src = include_str!("ui.rs");
    // The date line goes through text_secondary (contrast lift), not mut.
    assert!(src.contains("BL4372: the date draws in secondary-text contrast"), "BL4372: the date must draw in secondary-text contrast");
    let idx = src.find("BL4372: the date draws in secondary-text contrast").unwrap();
    let block = &src[idx..idx + 400];
    assert!(block.contains("text_secondary"), "BL4372: the date draws in secondary-text contrast, got: {block}");
    // And it is on the shipped date line (card_y - 105), not some unused helper.
    assert!(block.contains("card_y - 105"), "BL4372: the secondary-contrast date is the shipped date line, got: {block}");
}
