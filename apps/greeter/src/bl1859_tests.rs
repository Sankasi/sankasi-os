//! BL1859 (shell-micro-visuals 4.1): while Caps Lock is on the greeter's password field carries a pill of the elevated surface with the
//! lock icon and "Caps Lock" in words, clear of the show/hide button; nothing when it is off. Measured at scale 1 and 2.
use super::*;
use crate::login::GreeterUser;

fn fixture(w: u32, h: u32, caps: bool) -> (GreeterUi, LoginState) {
    let login = LoginState {
        users: vec![GreeterUser { name: "bl1859-user".into(), uid: 1000, avatar_path: None }],
        selected_user: 0,
        password: String::new(),
        error: None,
        caps_lock: caps,
        greetd_sock: String::new(),
        ..Default::default()
    };
    let mut ui = GreeterUi::new(&login);
    ui.clock_text = "Saturday 28 Nov 12:00".into();
    ui.status_text.clear();
    ui.layout(w, h, &login);
    (ui, login)
}

fn frame(ui: &GreeterUi, login: &LoginState, w: u32, h: u32, scale: u32) -> Renderer {
    ui.set_wallpaper(login.selected_username(), w, h, None);
    let mut theme = Theme::dark();
    theme.reduce_transparency = true;
    let mut r = Renderer::new_scaled(w, h, scale);
    ui.draw(&mut r, &theme, &mut FontCache::new(40.0), &mut FontCache::new(HEADLINE_PX), &mut FontCache::new(BODY_PX), &mut FontCache::new(12.0), login);
    r
}

#[test]
fn bl1859_the_greeter_caps_lock_mark_is_a_pill_in_the_field_with_icon_and_words_at_both_scales() {
    let theme = Theme::dark();
    let fill = theme.token("toolbar").unwrap_or(theme.panel);
    let secondary = theme.token("text_secondary").unwrap_or(theme.mut_);
    for scale in [1u32, 2] {
        let (w, h) = (1280, 720);
        let (ui_off, login_off) = fixture(w, h, false);
        let (ui_on, login_on) = fixture(w, h, true);
        let off = frame(&ui_off, &login_off, w, h, scale);
        let on = frame(&ui_on, &login_on, w, h, scale);
        let mut caption = FontCache::new(12.0);
        let (mx, my, mw, mh) = ui_on.mark_rect(&mut caption);
        let (fx, fy, fw, fh) = ui_on.layout.password_field;
        assert_eq!(mh, 24, "24 px high");
        assert!(mx >= fx && my >= fy && mx + mw as i32 <= fx + fw as i32 && my + mh as i32 <= fy + fh as i32, "inside the field");
        assert!(mx + mw as i32 <= ui_on.layout.show_hide_btn.0, "left of the show/hide button");
        // physical pixels
        let k = scale as i32;
        let (w_px, _) = on.size_px();
        let at = |r: &Renderer, x: i32, y: i32| sankasi_toolkit::render::u32_to_rgb(r.pixels()[(y * k) as usize * w_px as usize + (x * k) as usize]);
        assert_ne!(at(&off, mx + mw as i32 / 2, my + 1), at(&on, mx + mw as i32 / 2, my + 1), "@{scale}x: caps on adds the mark");
        assert_eq!(at(&on, mx + mw as i32 / 2, my + 1), fill, "@{scale}x: opaque elevated surface");
        let near = |c: Rgb| (0..3).all(|i| (c[i] as i32 - secondary[i] as i32).abs() <= 40);
        let ink = |x0: i32, x1: i32| (x0 * k..x1 * k).flat_map(|x| (my * k..(my + mh as i32) * k).map(move |y| (x, y))).filter(|(x, y)| near(sankasi_toolkit::render::u32_to_rgb(on.pixels()[*y as usize * w_px as usize + *x as usize]))).count();
        assert!(ink(mx + 8, mx + 22) > 8 * (k * k) as usize / 2, "@{scale}x: the lock icon");
        assert!(ink(mx + 28, mx + mw as i32 - 8) > 20 * (k * k) as usize / 2, "@{scale}x: the words Caps Lock");
        // and with Caps Lock off the same rectangle shows the plain field
        assert_eq!(at(&off, mx + mw as i32 / 2, my + 1), sankasi_toolkit::render::u32_to_rgb(off.pixels()[((fy + fh as i32 / 2) * k) as usize * w_px as usize + ((fx + fw as i32 / 3) * k) as usize]), "@{scale}x: field colour without the mark");
    }
}
