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

/// BL4832: with the password field focused and empty, the caret sits after the
/// placeholder text — the pixels on the placeholder glyphs are placeholder-
/// coloured, not overlaid by caret ink drawn at the pre-fix (empty-text) x.
#[test]
fn bl4832_focused_empty_field_caret_sits_after_the_placeholder_not_on_it() {
    let login = guest_login();
    let (buf, (px_, py, _pw, _ph), _guest) = draw_with(&login, LoginFocus::Password);
    let theme = Theme::dark();
    let field_bg = theme.token("input_bg").unwrap_or([33, 38, 46]);
    let placeholder_col = theme.token("text_tertiary").unwrap_or(theme.mut_);
    // scan only the placeholder text band: no caret-bright ink (text_primary) may
    // appear over the glyphs — the caret must sit after the placeholder, not on it.
    // (glyph antialiasing yields intermediate tones, so anything clearly brighter
    // than the placeholder colour counts as caret ink.)
    let font = FontCache::new(16.0);
    let ph_w = font.measure("Password") as i32;
    let caret_ink = theme.token("text_primary").unwrap_or(theme.fg);
    let lum = |c: [u8; 3]| 0u32 + c[0] as u32 + c[1] as u32 + c[2] as u32;
    for y in py + 14..py + 28 {
        for x in px_ + 16..px_ + 16 + ph_w {
            let c = px(&buf, x, y);
            assert!(c != caret_ink || lum(c) < lum(placeholder_col), "BL4832: caret-bright ink {c:?} at ({x},{y}) - the caret overlaps the placeholder");
        }
    }
    let _ = (field_bg, caret_ink);
    // and the caret does appear to the right of the placeholder text
    let caret_x = px_ + 16 + ph_w + 2;
    let caret_ink = theme.token("text_primary").unwrap_or(theme.fg);
    let found = (py + 10..py + 34).any(|y| px(&buf, caret_x, y) == caret_ink);
    assert!(found, "BL4832: the caret draws after the placeholder, not on it");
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
    let focus_col = theme.token("focus_ring").unwrap_or([255, 180, 50]);
    let ring = px(&buf2, gx + gw as i32 / 2, gy - 2);
    let d2: i32 = ring.iter().zip(focus_col.iter()).map(|(a, b)| (*a as i32 - *b as i32).abs()).sum();
    assert!(d2 < 40, "BL4832: the keyboard-focused Guest tile still shows the focus ring, got {ring:?}");
}
