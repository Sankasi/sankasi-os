//! BL1737: account rows expand in place when clicked — the whole row is the control since BL4393 removed the
//! labelled "Manage" (the trailing chevron is the affordance): account type, password change, automatic login
//! and (unless this is the last administrator) Remove. Drawn through the real Users pane.
use super::*;
use crate::panels::hits::{self, Act};

fn fixture() {
    let fake = crate::accounts::FakeAccountsService::new();
    fake.add_user("bob", "Bob Standard", false).unwrap();
    crate::accounts::install_fake_accounts(fake);
    USER_EXPANDED.with(|e| *e.borrow_mut() = None);
    USER_REMOVE_ARMED.with(|e| *e.borrow_mut() = None);
    reset_animations();
}

fn draw(state: &crate::state::SettingsState, now: std::time::Instant) {
    let theme = Theme::dark();
    users_motion::begin_frame(now);
    let mut font = FontCache::new(13.0);
    let mut buf = Renderer::new(1040, 900);
    buf.clear(theme.token("bg").unwrap_or(theme.bg));
    state.draw_active_panel(&mut buf, &theme, &mut font, 272, 16, 700);
}

fn text() -> Vec<String> {
    USERS_TEXT.with(|t| t.borrow().clone())
}

#[test]
fn bl1737_manage_expands_the_second_account_in_place_and_the_last_administrator_cannot_be_removed() {
    fixture();
    let mut state = crate::state::SettingsState::new();
    state.jump_to_panel(crate::state::SettingsState::panel_from_env(Some("Users")).unwrap());
    let t0 = std::time::Instant::now();
    draw(&state, t0);
    // BL4393: the labelled "Manage" is gone; each row is the control that expands in place (two accounts, two rows)
    // BL9005 (BL5199, later than BL4393): each row carries one grouped "Manage" label with its chevron
    assert!(text().iter().filter(|t| *t == "Manage").count() >= 2, "a grouped Manage label per account row (BL5199)");
    let rows: Vec<_> = hits::all().into_iter().filter(|h| matches!(h.act, Act::UserDetails(_)) && h.w > 300).collect(); // BL9005 (BL5199): the small Manage group is a second hit of the same row
    assert_eq!(rows.len(), 2);
    let scroll_before = state.scroll_offset();
    // expand the second account: the row itself opens the details (BL4393)
    let second = rows[1].clone();
    let name = match &second.act { Act::UserDetails(n) => n.clone(), _ => unreachable!() };
    assert_eq!(name, "bob");
    state.handle_click(second.x + second.w - 60, second.y + 20); // the chevron side: the avatar at its left is a control of its own (BL1842)
    let done = t0 + std::time::Duration::from_secs(2);
    draw(&state, done);
    draw(&state, done + std::time::Duration::from_secs(1));
    let acts: Vec<Act> = hits::all().into_iter().map(|h| h.act).collect();
    assert!(acts.contains(&Act::UserPassword("bob".into())), "password change");
    assert!(acts.contains(&Act::UserRemoveAsk("bob".into())), "a standard account can be removed");
    assert!(acts.iter().any(|a| matches!(a, Act::Autologin(_))), "its own automatic login");
    let labels = text();
    assert!(labels.iter().any(|t| t == "Change password") && labels.iter().any(|t| t == "Remove account"), "{labels:?}");
    assert_eq!(state.scroll_offset(), scroll_before, "expanding keeps the scroll position");
    // the last administrator (the first account) has no Remove action
    let first = hits::all().into_iter().find(|h| h.act == Act::UserDetails("robin".into())).unwrap();
    state.handle_click(first.x + first.w - 60, first.y + 20); // closes bob, opens robin
    draw(&state, done + std::time::Duration::from_secs(2));
    draw(&state, done + std::time::Duration::from_secs(3));
    let acts: Vec<Act> = hits::all().into_iter().map(|h| h.act).collect();
    assert!(acts.contains(&Act::UserPassword("robin".into())));
    assert!(!acts.iter().any(|a| matches!(a, Act::UserRemoveAsk(_))), "the last administrator has no Remove: {acts:?}");
    crate::accounts::remove_fake_accounts();
}

#[test]
fn bl1737_remove_needs_a_second_click() {
    fixture();
    // BL1841: Remove asks (after the polkit prompt) what to do with the files: it removes nothing until that is answered
    assert!(hits::perform(&Act::UserRemoveAsk("bob".into())).unwrap().contains("keep or delete"));
    assert!(crate::accounts::list_users().iter().any(|u| u.username == "bob"), "asking removes nothing");
    assert!(hits::perform(&Act::FlowKeep).unwrap().starts_with("remove user"));
    assert!(!crate::accounts::list_users().iter().any(|u| u.username == "bob"));
    crate::accounts::remove_fake_accounts();
}
