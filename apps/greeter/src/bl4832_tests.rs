/// BL4832 (loop8/core-store-and-lock-screen): lock-input alignment and the Guest
/// avatar's resting state — the focused empty field's caret never overlaps the
/// "Password" placeholder, and the resting Guest tile's border recedes so it
/// does not read as a selected ring (hover, press and focus still answer).
use super::*;
use crate::login::GreeterUser;
use sankasi_toolkit::render::{u32_to_rgb, Renderer};
use sankasi_toolkit::text::FontCache;
use sankasi_ui::theme::Theme;

fn guest_login() -> LoginState {
    LoginState {
        users: vec![GreeterUser { name: "alice".into(), uid: 1000, avatar_path: None }],
        selected_user: 0,
        allow_guest: true,
        ..Default::default()
    }
}

const W: u32 = 1920;
const H: u32 = 1080;

fn draw_with(login: &LoginState, focus: LoginFocus) -> (Renderer, (i32, i32, u32, u32), Option<(i32, i32, u32, u32)>) {
    let mut ui = GreeterUi::new(login);
    ui.layout(W, H, login);
    ui.login_focus = focus;
    // BL4832: a recent last_typing pins the caret solid (BL4380), so the
    // assertions are deterministic instead of racing the 530 ms blink phase.
    ui.last_typing = Some(std::time::Instant::now());
    let theme = Theme::dark();
    let mut buf = Renderer::new(W, H);
    ui.draw(&mut buf, &theme, &mut FontCache::new(40.0), &mut FontCache::new(18.0), &mut FontCache::new(16.0), &mut FontCache::new(12.0), login);
    let guest = ui.layout.avatar_row.iter().rev().find(|&&(idx, _, _, _, _)| idx == login.users.len()).map(|&(_, x, y, w, h)| (x, y, w, h));
    (buf, ui.layout.password_field, guest)
}

fn px(buf: &Renderer, x: i32, y: i32) -> [u8; 3] {
    let (stride, _) = buf.size_px();
    u32_to_rgb(buf.pixels()[(y as u32 * stride + x as u32) as usize])
}

/// BL4832: at rest the Guest tile's border is softer than the selected user's
/// accent ring — it must not read as a selection.
#[test]
fn bl4832_resting_guest_border_does_not_read_as_selection() {
    let login = guest_login();
    let (buf, _field, guest) = draw_with(&login, LoginFocus::Password);
    let theme = Theme::dark();
    let (gx, gy, gw, _gh) = guest.expect("guest tile rect");
    let accent = theme.token("accent").unwrap_or(theme.accent);
    // sample the tile's top border and compare with the accent: far from it
    let border = px(&buf, gx + gw as i32 / 2, gy);
    let d: i32 = border.iter().zip(accent.iter()).map(|(a, b)| (*a as i32 - *b as i32).abs()).sum();
    assert!(d > 60, "BL4832: the resting Guest border {border:?} must not read as the accent ring {accent:?}");
    // the focused Guest tile still answers with the focus ring
    let (buf2, _f, _g) = draw_with(&login, LoginFocus::Guest);
    // BL10025: a white ring 2 px outside the disc
    let ring = px(&buf2, gx + gw as i32 / 2, gy - 3);
    assert!(ring.iter().all(|c| *c > 230), "BL4832: the keyboard-focused Guest tile still shows the focus ring, got {ring:?}");
}
