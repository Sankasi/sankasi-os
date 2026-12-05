//! BL3509: the session selector for a screen reader and the keyboard: a combo box named "Session type" (its text the chosen session), Tab
//! reaches it, Space opens its options (list items with the chosen one selected and their place in the set), the arrows move through them,
//! Enter chooses, and a polite live status says what changed.
use super::*;
use crate::login::{GreeterUser, LoginState, SessionChoice, SessionType};
use sankasi_toolkit::focus::Role;
use sankasi_toolkit::window::Modifiers;

const NONE: Modifiers = Modifiers { ctrl: false, shift: false, alt: false, logo: false };
const TAB: u32 = 15;
const SPACE: u32 = 57;
const DOWN: u32 = 108;
const ENTER: u32 = 28;
const ESC: u32 = 1;

fn fixture(n: usize) -> (GreeterUi, LoginState) {
    let all = [("sankasi", "Sankasi OS"), ("gnome", "GNOME"), ("plasma", "Plasma")];
    let login = LoginState {
        users: vec![GreeterUser { name: "ada".into(), uid: 1000, avatar_path: None }],
        allow_guest: true,
        sessions: all[..n].iter().map(|(id, name)| SessionChoice { id: (*id).into(), name: (*name).into(), cmd: vec![(*id).into()], desktop_names: vec![], session_type: SessionType::Wayland }).collect(),
        ..Default::default()
    };
    let mut ui = GreeterUi::new(&login);
    ui.layout(1280, 800, &login);
    (ui, login)
}

fn node<'a>(t: &'a sankasi_a11y::Tree, key: &str) -> &'a sankasi_a11y::Node {
    t.nodes.iter().find(|n| n.key == key).unwrap_or_else(|| panic!("no node {key}"))
}

#[test]
fn the_selector_is_a_combo_box_named_session_type_with_the_chosen_session_as_its_text() {
    let (ui, login) = fixture(3);
    let t = ui.atspi_tree(&login);
    let c = node(&t, "session");
    assert_eq!((c.role, c.name.as_str()), (Role::ComboBox, "Session type"));
    assert_eq!(c.text.as_ref().unwrap().text, "Sankasi OS");
    assert!(t.nodes.iter().all(|n| n.role != Role::ListItem), "closed: no options");
    assert!(t.nodes.iter().all(|n| n.key != "session-live"), "nothing has changed yet: nothing announced");
}

#[test]
fn tab_reaches_the_selector_space_opens_the_options_the_arrows_move_and_enter_chooses_with_each_step_announced() {
    let (mut ui, mut login) = fixture(3);
    for _ in 0..3 {
        ui.handle_key(TAB, NONE, &mut login);
    }
    let t = ui.atspi_tree(&login);
    assert!(node(&t, "session").focused, "Password, Sign in, Guest, then the session selector");
    ui.handle_key(SPACE, NONE, &mut login);
    assert!(ui.session_menu, "Space opens it");
    let t = ui.atspi_tree(&login);
    let opts: Vec<&sankasi_a11y::Node> = t.nodes.iter().filter(|n| n.role == Role::ListItem).collect();
    assert_eq!(opts.iter().map(|o| o.name.as_str()).collect::<Vec<_>>(), ["Sankasi OS", "GNOME", "Plasma"]);
    assert!(opts[0].selected && !opts[1].selected && !opts[2].selected);
    assert_eq!(t.meta["session-option:1"].position, Some((2, 3)));
    assert!(opts.iter().all(|o| o.parent.as_deref() == Some("session-list")) && node(&t, "session-list").parent.as_deref() == Some("session"));
    assert_eq!(node(&t, "session-live").name, "Session type, 3 options, Sankasi OS selected");
    ui.handle_key(DOWN, NONE, &mut login);
    let t = ui.atspi_tree(&login);
    assert!(node(&t, "session-option:1").selected && !node(&t, "session-option:0").selected, "the selected state follows the arrow");
    assert_eq!(node(&t, "session-live").name, "GNOME, 2 of 3");
    ui.handle_key(ENTER, NONE, &mut login);
    assert!(!ui.session_menu);
    assert_eq!(login.session_name(), "GNOME");
    let t = ui.atspi_tree(&login);
    assert_eq!(node(&t, "session-live").name, "Session GNOME selected");
    assert_eq!(node(&t, "session").text.as_ref().unwrap().text, "GNOME");
    assert!(node(&t, "session").focused, "the focus is back on the selector");
    assert!(t.nodes.iter().all(|n| n.role != Role::ListItem));
}

#[test]
fn escape_closes_the_list_without_choosing_and_says_so() {
    let (mut ui, mut login) = fixture(3);
    for _ in 0..3 {
        ui.handle_key(TAB, NONE, &mut login);
    }
    ui.handle_key(SPACE, NONE, &mut login);
    ui.handle_key(ESC, NONE, &mut login);
    assert!(!ui.session_menu);
    assert_eq!(login.session_name(), "Sankasi OS");
    assert_eq!(node(&ui.atspi_tree(&login), "session-live").name, "Session list closed");
}

#[test]
fn a_choice_of_two_is_toggled_by_space_and_the_selector_is_skipped_with_one_session() {
    let (mut ui, mut login) = fixture(2);
    for _ in 0..3 {
        ui.handle_key(TAB, NONE, &mut login);
    }
    ui.handle_key(SPACE, NONE, &mut login);
    assert_eq!(login.session_name(), "GNOME");
    assert_eq!(node(&ui.atspi_tree(&login), "session-live").name, "Session GNOME selected");
    let (mut ui, mut login) = fixture(1);
    for _ in 0..3 {
        ui.handle_key(TAB, NONE, &mut login);
    }
    assert!(!node(&ui.atspi_tree(&login), "session").focused, "one session: no choice, Tab goes back to the password");
}

#[test]
fn a_press_on_the_combo_box_from_a_screen_reader_opens_the_options() {
    let (mut ui, mut login) = fixture(3);
    let (x, y) = ui.a11y_target(&login, "session").unwrap();
    ui.handle_pointer_move(x, y);
    ui.handle_click(&mut login);
    assert!(ui.session_menu);
    let t = ui.atspi_tree(&login);
    assert_eq!(t.nodes.iter().filter(|n| n.role == Role::ListItem).count(), 3);
    // each option can be pressed at its own rect
    let (ox, oy) = ui.a11y_target(&login, "session-option:2").unwrap();
    ui.handle_pointer_move(ox, oy);
    ui.handle_click(&mut login);
    assert_eq!(login.session_name(), "Plasma");
}
