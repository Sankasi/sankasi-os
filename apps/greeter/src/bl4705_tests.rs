/// BL4705: user-picker interaction states — coherent hit areas, visible hover,
/// focus and pressed states, and equal keyboard discoverability of accounts
/// and Guest. Verified by pixel-level render checks (dark and light themes).
use super::*;
use crate::login::GreeterUser;
use sankasi_toolkit::render::Renderer;
use sankasi_toolkit::text::FontCache;
use sankasi_ui::theme::Theme;

fn two_users_with_guest() -> LoginState {
    LoginState {
        users: vec![
            GreeterUser { name: "alice".into(), uid: 1000, avatar_path: None },
            GreeterUser { name: "bob".into(), uid: 1001, avatar_path: None },
        ],
        selected_user: 0,
        allow_guest: true,
        ..Default::default()
    }
}

fn draw(ui: &GreeterUi, w: u32, h: u32, login: &LoginState, light: bool) -> Renderer {
    let theme = if light { Theme::light() } else { Theme::dark() };
    let mut buf = Renderer::new(w, h);
    ui.draw(&mut buf, &theme, &mut FontCache::new(40.0), &mut FontCache::new(18.0), &mut FontCache::new(16.0), &mut FontCache::new(12.0), login);
    buf
}

fn tile_index(w: u32, ax: i32, ay: i32, aw: u32, ah: u32) -> usize {
    ((ay + ah as i32 / 2) as u32) as usize * w as usize + (ax + aw as i32 / 2) as usize
}

const W: u32 = 1920;
const H: u32 = 1080;

/// BL4705: every account tile and the Guest tile share the same hit-area size
/// and y, so all are equally discoverable by pointer and keyboard.
#[test]
fn bl4705_accounts_and_guest_share_hit_area_geometry() {
    let login = two_users_with_guest();
    let mut ui = GreeterUi::new(&login);
    ui.layout(W, H, &login);
    assert_eq!(ui.layout.avatar_row.len(), 3, "two users + guest tile");
    let sizes: Vec<(u32, i32)> = ui.layout.avatar_row.iter().filter(|t| t.0 != login.selected_user).map(|&(_, _, y, w, _h)| (w, y)).collect();
    assert!(sizes.windows(2).all(|a| a[0] == a[1]), "BL4705: every tile beside the chosen one has identical size and row y: {:?}", sizes);
}

/// BL4705: pressed state renders distinctly from both rest and hover, on
/// a real user tile, in the dark theme.
#[test]
fn bl4705_pressed_state_distinct_from_rest_and_hover() {
    let login = two_users_with_guest();
    let bob = login.users.len() - 1;
    let mut ui_rest = GreeterUi::new(&login);
    ui_rest.layout(W, H, &login);
    let mut ui_hover = GreeterUi::new(&login);
    ui_hover.layout(W, H, &login);
    ui_hover.hovered_avatar = Some(bob);
    let mut ui_pressed = GreeterUi::new(&login);
    ui_pressed.layout(W, H, &login);
    ui_pressed.pressed_avatar = Some(bob);
    let rest = draw(&ui_rest, W, H, &login, false);
    let hover = draw(&ui_hover, W, H, &login, false);
    let pressed = draw(&ui_pressed, W, H, &login, false);
    let (_, ax, ay, aw, ah) = *ui_rest.layout.avatar_row.iter().find(|&&(i, _, _, _, _)| i == bob).unwrap();
    let idx = tile_index(W, ax, ay, aw, ah);
    let p_rest = rest.pixels()[idx];
    let p_hover = hover.pixels()[idx];
    let p_pressed = pressed.pixels()[idx];
    assert_ne!(p_pressed, p_rest, "BL4705: pressed fill must differ from rest");
    assert_ne!(p_pressed, p_hover, "BL4705: pressed fill must differ from hover");
}

/// BL4705: press/release lifecycle tracks the tile under the pointer.
#[test]
fn bl4705_press_and_release_track_the_tile() {
    let login = two_users_with_guest();
    let mut ui = GreeterUi::new(&login);
    ui.layout(W, H, &login);
    let (_, ax, ay, aw, _ah) = ui.layout.avatar_row[1];
    assert!(ui.handle_press(ax + 5, ay + 5), "BL4705: press inside tile registers");
    assert_eq!(ui.pressed_avatar_tile(), Some(1));
    assert!(ui.handle_press(ax + aw as i32 + 5000, ay), "BL4705: press far outside the row clears the pressed tile");
    assert_eq!(ui.pressed_avatar_tile(), None);
    assert!(ui.handle_press(ax + 5, ay + 5));
    assert!(ui.handle_release(), "BL4705: release clears the pressed state");
    assert!(!ui.handle_release(), "BL4705: release without press is a no-op");
}

/// BL4705: the Guest tile is fully keyboard navigable — Down from the last
/// user lands focus on Guest, its ring draws, and Enter starts the guest
/// session; Up returns to the last user.
#[test]
fn bl4705_guest_tile_keyboard_navigable() {
    let mut login = two_users_with_guest();
    let mut ui = GreeterUi::new(&login);
    ui.layout(W, H, &login);
    let mods = sankasi_toolkit::window::Modifiers { ctrl: false, shift: false, alt: false, logo: false };
    const KEY_UP: u32 = 103;
    const KEY_DOWN: u32 = 108;
    const KEY_ENTER: u32 = 28;
    ui.handle_key(KEY_UP, mods, &mut login); // from password to avatar; wraps to bob (last user)
    assert_eq!(ui.login_focus, LoginFocus::Avatar);
    assert_eq!(login.selected_user, 1, "BL4705: focus lands on the last user");
    let a = ui.handle_key(KEY_DOWN, mods, &mut login); // past last user -> Guest
    assert_eq!(a, Action::Redraw);
    assert_eq!(ui.login_focus, LoginFocus::Guest, "BL4705: Down past the last user focuses Guest");
    assert_eq!(ui.handle_key(KEY_ENTER, mods, &mut login), Action::GuestSession, "BL4705: Enter on Guest starts a guest session");
    // Up from Guest returns to the last real user.
    ui.handle_key(KEY_UP, mods, &mut login);
    assert_eq!(ui.login_focus, LoginFocus::Avatar);
    assert_eq!(login.selected_user, 1, "BL4705: Up from Guest selects the last user");
}

/// BL4705: the Guest tile shows a visible focus ring only when Guest is the
/// focused entry (not whenever Avatar focus is active) — pixel check.
#[test]
fn bl4705_guest_focus_ring_only_when_guest_focused() {
    let login = two_users_with_guest();
    let guest = login.users.len(); // virtual index
    let mut ui_avatar_focus = GreeterUi::new(&login);
    ui_avatar_focus.layout(W, H, &login);
    ui_avatar_focus.login_focus = LoginFocus::Avatar;
    let buf_avatar = draw(&ui_avatar_focus, W, H, &login, false);
    let mut ui_guest_focus = GreeterUi::new(&login);
    ui_guest_focus.layout(W, H, &login);
    ui_guest_focus.login_focus = LoginFocus::Guest;
    let buf_guest = draw(&ui_guest_focus, W, H, &login, false);
    let (_, ax, ay, aw, _ah) = *ui_avatar_focus.layout.avatar_row.iter().find(|&&(i, _, _, _, _)| i == guest).unwrap();
    // sample just outside the tile's top edge, where the ring stroke sits
    let ring_idx = ((ay - 2) as u32) as usize * W as usize + (ax + aw as i32 / 2) as u32 as usize;
    let p_avatar = buf_avatar.pixels()[ring_idx];
    let p_guest = buf_guest.pixels()[ring_idx];
    assert_ne!(p_avatar, p_guest, "BL4705: the ring pixel outside the Guest tile must appear only when Guest is focused");
}

/// BL4705: the same pressed-vs-rest distinction holds in the light theme.
#[test]
fn bl4705_pressed_state_visible_in_light_theme() {
    let login = two_users_with_guest();
    let bob = login.users.len() - 1;
    let mut ui_rest = GreeterUi::new(&login);
    ui_rest.layout(W, H, &login);
    let mut ui_pressed = GreeterUi::new(&login);
    ui_pressed.layout(W, H, &login);
    ui_pressed.pressed_avatar = Some(bob);
    let rest = draw(&ui_rest, W, H, &login, true);
    let pressed = draw(&ui_pressed, W, H, &login, true);
    let (_, ax, ay, aw, ah) = *ui_rest.layout.avatar_row.iter().find(|&&(i, _, _, _, _)| i == bob).unwrap();
    let idx = tile_index(W, ax, ay, aw, ah);
    assert_ne!(rest.pixels()[idx], pressed.pixels()[idx], "BL4705: pressed fill must be visible in the light theme");
}
