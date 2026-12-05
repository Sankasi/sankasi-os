//! BL1214 (superseded by BL4333): the greeter no longer draws a banner above the card.
//! the Sankasi logo and SANKASI wordmark were removed; element inventory is now
//! {time, picture, name, field, icon} with three visible power buttons (owner ruling BL4323).
use super::*;
use crate::login::{GreeterUser, LoginState};

#[test]
fn bl1214_the_banner_is_gone_per_bl4333_no_logo_or_wordmark() {
    let repo = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../design/icon-theme/Sankasi");
    std::env::set_var("SANKASI_ICON_THEME_DIR", &repo);
    let mut login = LoginState::new();
    login.users = vec![GreeterUser { name: "banner-user".into(), uid: 1000, avatar_path: None }];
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
    let bg = px(40, card_y - 40);
    // BL4333: no wordmark band above the card.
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
}