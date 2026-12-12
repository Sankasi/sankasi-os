//! BL4371 (design greeter review 4 Dec): the utility controls stop crowding the form and
//! power actions — 'US' is a borderless bottom-left 44x44 target 24 px from the edges,
//! 'Wired' sits 24 px from the top and right in muted 13 px text, and 'Accessibility'
//! sits 24 px from the right and bottom in a minimum 44 px-high target, revealing
//! '(F4)' only while it holds keyboard focus; F4 still opens the panel.
use super::*;
use crate::login::{GreeterUser, LoginState};
use sankasi_toolkit::render::{u32_to_rgb, Renderer};
use sankasi_toolkit::text::FontCache;

fn login() -> LoginState {
    LoginState {
        users: vec![GreeterUser { name: "tester".into(), uid: 1000, avatar_path: None }],
        selected_user: 0,
        keyboard_layouts: vec![("US".into(), "English (US)".into())],
        selected_keyboard_layout: 0,
        ..Default::default()
    }
}

fn frame(login: &LoginState, ui: &mut GreeterUi, w: u32, h: u32) -> Renderer {
    ui.layout(w, h, login);
    ui.set_wallpaper(login.selected_username(), w, h, None);
    let theme = Theme::dark();
    let mut r = Renderer::new(w, h);
    let (mut f1, mut f2, mut f3, mut f4) =
        (FontCache::new(40.0), FontCache::new(HEADLINE_PX), FontCache::new(BODY_PX), FontCache::new(12.0));
    ui.draw(&mut r, &theme, &mut f1, &mut f2, &mut f3, &mut f4, login);
    r
}

fn has_ink(buf: &Renderer, r: (i32, i32, u32, u32), fg: [u8; 3]) -> bool {
    let (w, h) = buf.size();
    for y in r.1.max(0)..(r.1 + r.3 as i32).min(h as i32) {
        for x in r.0.max(0)..(r.0 + r.2 as i32).min(w as i32) {
            let c = u32_to_rgb(buf.pixels()[y as usize * w as usize + x as usize]);
            if (0..3).all(|i| (c[i] as i32 - fg[i] as i32).abs() <= 30) {
                return true;
            }
        }
    }
    false
}

#[test]
fn bl4371_us_is_a_borderless_bottom_left_44px_target_24px_from_the_edges() {
    let login = login();
    let (w, h) = (1280u32, 720u32);
    let mut ui = GreeterUi::new(&login);
    ui.layout(w, h, &login);
    let (kx, ky, kw, kh) = ui.kbd_layout_indicator().unwrap();
    assert_eq!((kx, kw, kh), (24, 44, 44), "24 px from the left edge in a 44x44 target");
    assert_eq!(ky, h as i32 - 24 - 44, "24 px from the bottom edge");
    // Borderless: the target's own pixels are the matte gradient except the glyphs.
    let buf = frame(&login, &mut ui, w, h);
    let mut grad = Renderer::new(w, h);
    crate::ui::login_backdrop(&mut grad);
    // Sample the target's corner, well away from the centred text: no filled pill.
    let at = |b: &Renderer, x: i32, y: i32| {
        u32_to_rgb(b.pixels()[y as usize * w as usize + x as usize])
    };
    // BL5600: the small frosted capsule (36 px high, centred in the 44 px target) leaves the target's corner to the backdrop
    // and its soft shadow, so the corner is close to the bare backdrop
    let (c, g) = (at(&buf, kx + 2, ky + 2), at(&grad, kx + 2, ky + 2));
    assert!(c.iter().zip(g.iter()).map(|(a, b)| (*a as i32 - *b as i32).abs()).sum::<i32>() < 90, "the corner is the backdrop, not a filled pill: {c:?} vs {g:?}");
    let (c2, g2) = (at(&buf, kx + kw as i32 - 3, ky + kh as i32 - 3), at(&grad, kx + kw as i32 - 3, ky + kh as i32 - 3));
    assert!(c2.iter().zip(g2.iter()).map(|(a, b)| (*a as i32 - *b as i32).abs()).sum::<i32>() < 90, "the far corner is the backdrop too");
    // The abbreviation is drawn inside the target in the secondary token colour.
    let muted: [u8; 3] = [238, 242, 252]; // BL5600: white-ish labels on the vivid backdrop
    assert!(has_ink(&buf, (kx, ky, kw, kh), muted), "the US abbreviation is drawn in the muted token");
    // It does not crowd the power actions: no overlap with any power button.
    for p in [ui.power_suspend_rect(), ui.layout.power_restart, ui.layout.power_shutdown] {
        let (px, py, pw, ph) = p;
        assert!(
            kx + kw as i32 <= px || px + pw as i32 <= kx || ky + kh as i32 <= py || py + ph as i32 <= ky,
            "the US indicator stays clear of the power row"
        );
    }
}

#[test]
fn bl4371_wired_sits_24px_from_the_top_and_right_in_muted_text() {
    let login = login();
    let (w, h) = (1280u32, 720u32);
    let mut ui = GreeterUi::new(&login);
    ui.status_text = "Wired".into();
    let buf = frame(&login, &mut ui, w, h);
    let font = FontCache::new(12.0);
    let sw = font.measure("Wired") as i32;
    // The text ends 24 px from the right edge and sits 24 px below the top.
    let right = (w as i32) - 24;
    let muted: [u8; 3] = [238, 242, 252]; // BL5600: white-ish labels on the vivid backdrop
    assert!(has_ink(&buf, (right - sw, 24, sw as u32, 16), muted), "'Wired' is drawn at 24 px from the top and right");
    // And there is no ink in the 8 px strip above it (it did not stay at the old y).
    assert!(!has_ink(&buf, (right - sw, 8, sw as u32, 8), muted), "'Wired' moved down to the 24 px edge spacing");
}

#[test]
fn bl4371_accessibility_target_24px_from_right_bottom_and_f4_still_opens() {
    let mut login = login();
    let (w, h) = (1280u32, 720u32);
    let mut ui = GreeterUi::new(&login);
    let _ = frame(&login, &mut ui, w, h);
    let (ax, ay, aw, ah) = accessibility_layout(w, h, false).button;
    assert_eq!(ax + aw as i32, w as i32 - 24, "24 px from the right edge");
    assert_eq!(ay + ah as i32, h as i32 - 24, "24 px from the bottom edge");
    assert!(ah >= 44, "a minimum 44 px-high target");
    // The hint is hidden until the button holds keyboard focus, then revealed.
    let muted: [u8; 3] = [238, 242, 252]; // BL5600: white-ish labels on the vivid backdrop
    let mut buf = frame(&login, &mut ui, w, h);
    // The hint renders to the right of the plain centred label, so probe the zone past
    // the plain label's right edge: empty without focus, inked with focus.
    let plain = FontCache::new(12.0).measure("Accessibility") as i32;
    let _with_hint = FontCache::new(12.0).measure("Accessibility (F4)") as i32;
    let plain_right = ax + (aw as i32 + plain) / 2;
    let hint_zone = (plain_right, ay, (ax + aw as i32 - 8 - plain_right) as u32, ah);
    assert!(hint_zone.2 > 0, "the zone past the plain label is non-empty");
    assert!(!has_ink(&buf, hint_zone, muted), "no '(F4)' hint without keyboard focus");
    ui.accessibility_button_focused = true;
    buf = frame(&login, &mut ui, w, h);
    assert!(has_ink(&buf, hint_zone, muted), "'(F4)' is revealed on keyboard focus");
    ui.accessibility_button_focused = false;
    // F4 still opens the panel from the login.
    let action = ui.handle_key(
        62,
        sankasi_toolkit::window::Modifiers { ctrl: false, shift: false, alt: false, logo: false },
        &mut login,
    );
    assert!(matches!(action, Action::Redraw) && ui.a11y_panel_open, "F4 still opens accessibility");
}
