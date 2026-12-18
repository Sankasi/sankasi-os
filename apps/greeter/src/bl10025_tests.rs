//! BL10025 (owner, "login and lock screen still looks nothing like macOS"): the login window drawn at the owner's scale (2880x1920 at 2x) and on a
//! 1920x1080 screen at 1x: nothing is on the avatar, the name has nothing behind it, the password field is one capsule without a border, and
//! Switch User stands in the bottom row with Sleep, Restart and Shut Down.
use super::*;
use crate::login::GreeterUser;

const FLAT: u32 = 0x2f7fb4;
/// Logical size and scale.
const SCREENS: [(u32, u32, u32); 2] = [(1440, 960, 2), (1920, 1080, 1)];

fn login(names: &[&str]) -> LoginState {
    LoginState {
        users: names.iter().enumerate().map(|(i, n)| GreeterUser { name: (*n).into(), uid: 1000 + i as u32, avatar_path: None }).collect(),
        ..Default::default()
    }
}

fn frame(login: &LoginState, w: u32, h: u32, scale: u32) -> (GreeterUi, Renderer) {
    let mut ui = GreeterUi::new(login);
    ui.clock_text = "Thursday, December 17  9:42 AM".into();
    ui.status_text.clear();
    ui.layout(w, h, login);
    let (pw, ph) = (w * scale, h * scale);
    ui.set_wallpaper(login.selected_username(), pw, ph, Some(wallpaper(pw, ph)));
    let mut r = Renderer::new_scaled(w, h, scale);
    let (mut d, mut t, mut b, mut c) = role_fonts(1.0);
    ui.draw(&mut r, &Theme::dark(), &mut d, &mut t, &mut b, &mut c, login);
    (ui, r)
}

fn wallpaper(w: u32, h: u32) -> Vec<u32> {
    vec![FLAT; (w * h) as usize]
}

type R = (i32, i32, u32, u32);
fn apart(a: R, b: R) -> bool {
    a.0 + a.2 as i32 <= b.0 || b.0 + b.2 as i32 <= a.0 || a.1 + a.3 as i32 <= b.1 || b.1 + b.3 as i32 <= a.1
}

#[test]
fn bl10025_nothing_is_on_the_avatar_and_switch_user_is_in_the_bottom_row() {
    for (w, h, _) in [(1440, 960, 2), (1920, 1080, 1), (1280, 720, 1), (2560, 1440, 1), (1024, 768, 1)] {
        for names in [&["robin"][..], &["robin", "sam"][..], &["robin", "sam", "alex", "kim"][..]] {
            let login = login(names);
            let mut ui = GreeterUi::new(&login);
            ui.layout(w, h, &login);
            let l = &ui.layout;
            let avatar = (l.avatar_cx - l.avatar_r as i32, l.avatar_cy - l.avatar_r as i32, l.avatar_r * 2, l.avatar_r * 2);
            let mut others: Vec<(&str, R)> = vec![("password", l.password_field), ("sleep", l.power_suspend), ("restart", l.power_restart), ("shut down", l.power_shutdown), ("session", l.session_selector)];
            others.extend(l.switch_user_button.map(|r| ("switch user", r)));
            others.extend(l.kbd_layout_indicator.map(|r| ("keyboard", r)));
            others.extend(l.avatar_row.iter().filter(|t| t.0 != login.selected_user).map(|t| ("another user", (t.1, t.2, t.3, t.4))));
            for (what, r) in &others {
                assert!(apart(avatar, *r), "{what} {r:?} is on the avatar {avatar:?} at {w}x{h} with {} users", names.len());
            }
            for (i, a) in others.iter().enumerate() {
                for b in &others[i + 1..] {
                    assert!(apart(a.1, b.1), "{} and {} overlap at {w}x{h} with {} users: {:?} {:?}", a.0, b.0, names.len(), a.1, b.1);
                }
            }
            assert_eq!(l.switch_user_button.is_some(), names.len() > 1);
            if let Some(su) = l.switch_user_button {
                assert!(su.1 == l.power_shutdown.1 && su.0 > l.power_shutdown.0, "in the bottom row, after Shut Down");
            }
        }
    }
}

#[test]
fn bl10025_the_name_has_no_pill_and_the_field_no_border() {
    for (w, h, scale) in SCREENS {
        let login = login(&["robin", "sam"]);
        let (ui, r) = frame(&login, w, h, scale);
        let (pw, ph) = r.size_px();
        let at = |x: i32, y: i32| sankasi_toolkit::render::u32_to_rgb(r.pixels()[y as usize * pw as usize + x as usize]).map(i32::from);
        let g = login_mac::geometry(pw as f32, ph as f32, scale as f32, 1.0, 4);
        let near = |a: [i32; 3], b: [i32; 3], d: i32| (0..3).all(|i| (a[i] - b[i]).abs() <= d);
        let k = scale as i32;
        // the plain wallpaper, at the height of the name, well away from the group
        let mid = (g.name.1 + g.name.3 / 2.0) as i32;
        let (fx, fw) = (g.field.0 as i32, g.field.2 as i32);
        let bare = at(fx - 60 * k, mid);
        for x in [fx, fx + 20 * k, fx + fw - 20 * k, fx + fw] {
            assert!(near(at(x, mid), bare, 3), "{w}x{h}@{scale}: nothing behind the name at {x}: {:?} and {bare:?}", at(x, mid));
        }
        // from outside to the middle of the field's height: one step up to the capsule's fill and no line brighter than it
        let fy = g.field.1 as i32;
        let x = fx + 24 * k;
        let fill = at(x, fy + 5 * k);
        assert!(fill[0] > at(x, fy - 4 * k)[0] + 15, "{w}x{h}@{scale}: the capsule is there");
        for y in fy - 3 * k..fy + 5 * k {
            assert!((0..3).all(|i| at(x, y)[i] <= fill[i] + 3), "{w}x{h}@{scale}: a border at {y}: {:?} over {fill:?}", at(x, y));
        }
        let _ = &ui;
    }
}

#[test]
fn bl10025_the_wallpaper_is_a_little_darker_not_black() {
    let (_, r) = frame(&login(&["robin"]), 1440, 960, 2);
    // the same backdrop without the dim
    let mut plain = vec![FLAT; 2880 * 1920];
    sankasi_toolkit::login_glass::vivid_backdrop_argb(&mut plain, 2880, 1920);
    let i = 400 * 2880 + 60;
    let (c, full) = (sankasi_toolkit::render::u32_to_rgb(r.pixels()[i]), sankasi_toolkit::render::u32_to_rgb(plain[i]));
    for j in 0..3 {
        assert!((c[j] as f32 - full[j] as f32 * 0.85).abs() <= 2.0, "15 % darker: {c:?} of {full:?}");
    }
}
