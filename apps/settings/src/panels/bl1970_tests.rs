//! BL1970: Users keeps focus inside the opened account's row, shows the result of a change inside that same row (not in a banner
//! above the list), and returns focus to the account's Manage button when it closes.
use super::*;
use crate::accounts::{install_fake_accounts, remove_fake_accounts, FakeAccountsService};
use sankasi_toolkit::focus::FocusManager;

fn frame(state: &crate::state::SettingsState, fm: &mut FocusManager) {
    let mut buf = Renderer::new(1040, 900);
    crate::draw_frame(&mut buf, &Theme::dark(), &mut FontCache::new(13.0), &mut sankasi_toolkit::icons::IconCache::new(), state, fm);
    crate::focusnav::sync(fm, state, buf.size());
}

#[test]
fn bl1970_manage_keeps_focus_in_the_row_an_error_appears_in_the_same_row_and_close_returns_focus_to_manage() {
    let fa = FakeAccountsService::new();
    fa.add_user("alice", "Alice Smith", true).unwrap();
    fa.add_user("bob", "Bob Jones", false).unwrap();
    // the signed-in account is listed too: it cannot be removed
    let me = crate::system_info::current_user();
    let _ = fa.add_user(&me, "Me Myself", false);
    install_fake_accounts(fa);
    users_flow::reset();
    let mut state = crate::state::SettingsState::new();
    state.jump_to_panel(crate::state::SettingsState::panel_from_env(Some("Users")).unwrap());
    let mut fm = FocusManager::new();
    frame(&state, &mut fm);
    // an account whose removal is refused (the signed-in one, or the last administrator)
    let users = visible_users();
    let target = users.iter().find(|u| users_flow::removal_refusal(&u.username).is_some()).expect("an account that cannot be removed").username.clone();
    let manage = Act::UserDetails(target.clone());
    let key = format!("{manage:?}");
    assert!(fm.focus_key(&key), "keyboard focus is on the account's Manage control");

    // open it: focus stays on that account, inside its row (the row and its details)
    hits::perform(&manage).unwrap();
    frame(&state, &mut fm);
    assert_eq!(fm.focused_key(), Some(key.as_str()), "focus stays on the opened account");
    let row = hits::all().into_iter().find(|h| h.act == manage).expect("the account's row");
    let details_h = 3 * 28;
    let account_rect = (row.x, row.y, row.w, row.h + details_h);
    let focused = fm.focused_target().expect("a focused control").rect;
    assert!(focused.y >= account_rect.1 as f32 && focused.y + focused.h <= (account_rect.1 + account_rect.3) as f32, "focus is inside the opened account's rectangle");

    // a forced error: it is drawn inside the same row, and there is no banner above the list
    assert!(hits::perform(&Act::UserRemoveAsk(target.clone())).is_err());
    TEXT_LOG.with(|l| l.borrow_mut().clear());
    frame(&state, &mut fm);
    let log = TEXT_LOG.with(|l| l.borrow().clone());
    let why = users_flow::note_for(&target).expect("the note is about this account").0;
    let at = log.iter().find(|(t, _, _)| *t == why).unwrap_or_else(|| panic!("the error text {why:?} is drawn"));
    let row = hits::all().into_iter().find(|h| h.act == manage).unwrap();
    assert!(at.2 >= row.y && at.2 < row.y + row.h, "the error is drawn at y={} inside the account's row {}..{}", at.2, row.y, row.y + row.h);
    assert_eq!(log.iter().filter(|(t, _, _)| *t == why).count(), 1, "said once: no distant banner as well");

    // close: focus returns to the account's Manage button
    hits::perform(&manage).unwrap();
    frame(&state, &mut fm);
    assert_eq!(fm.focused_key(), Some(key.as_str()), "focus is back on the Manage button after closing");
    users_flow::reset();
    remove_fake_accounts();
}
