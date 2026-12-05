//! BL4333 (installer/greeter-slot): exactly 4 elements on one axis — time/date top-centred,
//! 96 px round picture at y = 420, name 20 px, 320 × 40 password field with inline accent arrow;
//! three visible power buttons (owner ruling BL4323); no logo or wordmark.
//! Acceptance: element inventory == {time, picture, name, field, icon}; logo slot count == 0.
use super::*;
use crate::login::{GreeterUser, LoginState};

#[test]
fn bl4333_greeter_has_no_logo_or_wordmark_and_keeps_three_power_buttons() {
    let repo = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../design/icon-theme/Sankasi");
    std::env::set_var("SANKASI_ICON_THEME_DIR", &repo);
    let mut login = LoginState::new();
    login.users = vec![GreeterUser { name: "Alice".into(), uid: 1000, avatar_path: None }];
    login.selected_user = 0;
    login.password.clear();
    login.error = None;
    let (w, h) = (1920u32, 1080u32);
    let mut ui = GreeterUi::new(&login);
    ui.layout(w, h, &login);
    ui.set_wallpaper(login.selected_username(), w, h, None);
    let mut theme = Theme::dark();
    theme.reduce_transparency = true;
    let mut buf = Renderer::new(w, h);
    ui.draw(&mut buf, &theme, &mut FontCache::new(40.0), &mut FontCache::new(HEADLINE_PX), &mut FontCache::new(BODY_PX), &mut FontCache::new(12.0), &login);
    let (_, card_y, _, _) = ui.layout.card;
    let px = |x: i32, y: i32| buf.pixels()[(y as u32 * w + x as u32) as usize];
    // BL4333: no wordmark above the card — the band that used to hold "S A N K A S I" is empty.
    let bg = px(40, card_y - 40);
    let band: Vec<(i32, i32)> = (card_y - 50..card_y - 4)
        .flat_map(|y| (600..1320).map(move |x| (x, y)))
        .filter(|&(x, y)| {
            let p = px(x, y);
            let (r, g, b) = (((p >> 16) & 0xFF) as i32, ((p >> 8) & 0xFF) as i32, (p & 0xFF) as i32);
            r > 180 && g > 180 && b > 180 && p != bg
        })
        .collect();
    assert!(band.len() < 50, "BL4333: no wordmark above the card (found {} light pixels)", band.len());
    // BL4333: no Sankasi logo (brand blue) above the card.
    let blue: Vec<(i32, i32)> = (card_y - 120..card_y - 55)
        .flat_map(|y| (900..1020).map(move |x| (x, y)))
        .filter(|&(x, y)| {
            let p = px(x, y);
            let (r, g, b) = (((p >> 16) & 0xFF) as i32, ((p >> 8) & 0xFF) as i32, (p & 0xFF) as i32);
            (r - 0x24).abs() < 40 && (g - 0x55).abs() < 40 && (b - 0xF5).abs() < 40
        })
        .collect();
    assert!(blue.len() < 50, "BL4333: no logo symbol above the card (found {} blue pixels)", blue.len());
    // BL4333 + owner ruling BL4323: three distinct power button rects are registered.
    let suspend = ui.layout.power_suspend;
    let restart = ui.layout.power_restart;
    let shutdown = ui.layout.power_shutdown;
    assert!(suspend.2 > 0 && suspend.3 > 0, "BL4333: suspend button has area");
    assert!(restart.2 > 0 && restart.3 > 0, "BL4333: restart button has area");
    assert!(shutdown.2 > 0 && shutdown.3 > 0, "BL4333: shutdown button has area");
    // The three buttons are horizontally distinct (not collapsed into one icon).
    assert!(suspend.0 + suspend.2 as i32 <= restart.0, "BL4333: suspend and restart are separate");
    assert!(restart.0 + restart.2 as i32 <= shutdown.0, "BL4333: restart and shutdown are separate");
}
