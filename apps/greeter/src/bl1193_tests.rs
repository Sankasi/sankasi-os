//! BL1193: the session chooser on the login screen. With more than two sessions (Sankasi, GNOME, ...) the chip opens a dropdown that
//! lists every one of them, the chosen one marked; a row chooses it; Esc closes it. Through the production painter and input.
use super::*;
use crate::login::{GreeterUser, LoginState, SessionChoice};

fn fixture(w: u32, h: u32) -> (GreeterUi, LoginState) {
    let session = |id: &str, name: &str| SessionChoice { id: id.into(), name: name.into(), cmd: vec![id.into()], desktop_names: vec![], session_type: crate::login::SessionType::Wayland };
    let login = LoginState {
        users: vec![GreeterUser { name: "bl1193-user".into(), uid: 1000, avatar_path: None }],
        sessions: vec![session("sankasi", "Sankasi OS"), session("gnome", "GNOME"), session("plasma", "Plasma")],
        ..Default::default()
    };
    let mut ui = GreeterUi::new(&login);
    ui.clock_text = "Friday 28 Nov 12:00".into();
    ui.status_text.clear();
    ui.layout(w, h, &login);
    (ui, login)
}

fn frame(ui: &GreeterUi, login: &LoginState, w: u32, h: u32) -> Renderer {
    ui.set_wallpaper(login.selected_username(), w, h, None);
    let mut theme = Theme::dark();
    theme.reduce_transparency = true;
    let mut buf = Renderer::new(w, h);
    ui.draw(&mut buf, &theme, &mut FontCache::new(40.0), &mut FontCache::new(HEADLINE_PX), &mut FontCache::new(BODY_PX), &mut FontCache::new(12.0), login);
    buf
}

fn changed(a: &Renderer, b: &Renderer, r: (i32, i32, u32, u32)) -> usize {
    let (w, _) = a.size();
    (r.1..r.1 + r.3 as i32).flat_map(|y| (r.0..r.0 + r.2 as i32).map(move |x| (x, y))).filter(|&(x, y)| a.pixels()[y as usize * w as usize + x as usize] != b.pixels()[y as usize * w as usize + x as usize]).count()
}

#[test]
fn bl1193_the_chip_opens_a_dropdown_of_every_session_a_row_chooses_one_and_escape_closes_it() {
    let (w, h) = (1280u32, 720u32);
    let (mut ui, mut login) = fixture(w, h);
    let closed = frame(&ui, &login, w, h);
    // a click on the chip opens the list instead of cycling
    let chip = ui.layout.session_selector;
    ui.handle_pointer_move((chip.0 + 4) as f64, (chip.1 + 4) as f64);
    assert_eq!(ui.handle_click(&mut login), Action::Redraw);
    assert!(ui.session_menu, "the dropdown is open");
    assert_eq!(login.session_name(), "Sankasi OS", "opening it chooses nothing");
    let rows = ui.session_menu_rects(login.sessions.len());
    assert_eq!(rows.len(), 3, "one row for each session");
    assert!(rows.iter().all(|r| r.1 + r.3 as i32 <= chip.1), "the list sits above the chip");
    let open = frame(&ui, &login, w, h);
    for (i, r) in rows.iter().enumerate() {
        assert!(changed(&closed, &open, *r) > 60, "row {i} is painted");
    }
    // a row chooses that session and closes the list
    let (rx, ry, _, _) = rows[2];
    ui.handle_pointer_move((rx + 10) as f64, (ry + 10) as f64);
    assert_eq!(ui.handle_click(&mut login), Action::Redraw);
    assert_eq!(login.session_name(), "Plasma");
    assert!(!ui.session_menu);
    // Esc closes without choosing; the arrows move the choice while it is open
    ui.handle_pointer_move((chip.0 + 4) as f64, (chip.1 + 4) as f64);
    ui.handle_click(&mut login);
    assert!(ui.session_menu);
    assert_eq!(ui.handle_key(103, sankasi_toolkit::window::Modifiers { ctrl: false, shift: false, alt: false, logo: false }, &mut login), Action::Redraw, "Up");
    assert_eq!(login.session_name(), "GNOME");
    assert_eq!(ui.handle_key(1, sankasi_toolkit::window::Modifiers { ctrl: false, shift: false, alt: false, logo: false }, &mut login), Action::Redraw, "Esc");
    assert!(!ui.session_menu);
    assert_eq!(login.session_name(), "GNOME", "Esc keeps what the arrows chose");
}
