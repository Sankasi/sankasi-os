//! BL4368 (greeter/login-stack): the password field and the Log In button sit in one
//! 320 px column — both 320x44 with a 16 px gap — and share edges (the same x and
//! width), radius (10 px) and a visible keyboard-focus treatment (a 2 px ring on the
//! focused control, drawn by the shipped draw path). Source: docs/design/greeter-review-4dec.md.
use super::*;
use crate::login::LoginState;

fn laid_out_ui(w: u32, h: u32) -> GreeterUi {
    let login = LoginState::new();
    let mut ui = GreeterUi::new(&login);
    ui.layout(w, h, &login);
    ui
}

/// BL5142: both controls are 320x48 (was 44) for a premium glass capsule look,
/// sharing edges — the same x and width — with a 16 px vertical gap.
#[test]
fn bl4368_field_and_button_share_the_320_column_at_44_high_with_a_16px_gap() {
    let ui = laid_out_ui(1920, 1080);
    let (px, py, pw, ph) = ui.layout.password_field;
    let (bx, by, bw, bh) = ui.layout.sign_in_button;
    assert_eq!((pw, ph), (320, 48), "BL5142: the password field is 320x48 (premium capsule)");
    assert_eq!((bw, bh), (320, 48), "BL5142: the Log In button is 320x48 (premium capsule)");
    assert_eq!(px, bx, "BL5142: the field and the button share the left edge");
    assert_eq!(pw as i32, bw as i32, "BL5142: the field and the button share the width");
    assert_eq!(py + ph as i32 + 16, by, "BL5142: 16 px between the field and the button");
}

/// BL4368: the shipped draw path paints a visible 2 px focus ring on whichever of the
/// two controls holds the keyboard focus, and none when neither does.
#[test]
fn bl4368_the_draw_path_paints_the_keyboard_focus_ring_on_field_and_button() {
    let login = LoginState::new();
    let (w, h) = (1920u32, 1080u32);
    let mut theme = Theme::dark();
    theme.reduce_transparency = true;
    let mut font_body = FontCache::new(BODY_PX);
    let ring = theme.token("focus_ring").unwrap_or(theme.accent);
    let count_ring = |buf: &Renderer, rect: (i32, i32, u32, u32)| -> usize {
        let (rx, ry, rw, rh) = rect;
        let mut n = 0usize;
        for y in (ry - 2).max(0)..(ry + rh as i32 + 2).min(h as i32) {
            for x in (rx - 2).max(0)..(rx + rw as i32 + 2).min(w as i32) {
                let p = buf.pixels()[(y as u32 * w + x as u32) as usize];
                let (r, g, b) = (((p >> 16) & 0xFF) as i32, ((p >> 8) & 0xFF) as i32, (p & 0xFF) as i32);
                if (r - ring[0] as i32).abs() < 30 && (g - ring[1] as i32).abs() < 30 && (b - ring[2] as i32).abs() < 30 {
                    n += 1;
                }
            }
        }
        n
    };
    // Focused on the password field: a ring around the field, none on the button.
    let mut ui = GreeterUi::new(&login);
    ui.layout(w, h, &login);
    ui.set_wallpaper(login.selected_username(), w, h, None);
    let field_rect = ui.layout.password_field;
    let button_rect = ui.layout.sign_in_button;
    let mut buf = Renderer::new(w, h);
    ui.draw(&mut buf, &theme, &mut font_body, &mut FontCache::new(HEADLINE_PX), &mut FontCache::new(BODY_PX), &mut FontCache::new(12.0), &login);
    let on_field = count_ring(&buf, field_rect);
    let on_button = count_ring(&buf, button_rect);
    assert!(on_field > 200, "BL4368: the password field shows the focus ring when focused ({} ring px)", on_field);
    assert!(on_button < 50, "BL4368: the button shows no ring while the field is focused ({} ring px)", on_button);
    // Focused on the Log In button: the ring moves to it.
    let mut ui = GreeterUi::new(&login);
    ui.layout(w, h, &login);
    ui.set_wallpaper(login.selected_username(), w, h, None);
    ui.login_focus = LoginFocus::SignIn;
    let mut buf = Renderer::new(w, h);
    ui.draw(&mut buf, &theme, &mut font_body, &mut FontCache::new(HEADLINE_PX), &mut FontCache::new(BODY_PX), &mut FontCache::new(12.0), &login);
    let on_field = count_ring(&buf, field_rect);
    let on_button = count_ring(&buf, button_rect);
    assert!(on_button > 200, "BL4368: the Log In button shows the focus ring when focused ({} ring px)", on_button);
    assert!(on_field < 50, "BL4368: the field shows no ring while the button is focused ({} ring px)", on_field);
}
