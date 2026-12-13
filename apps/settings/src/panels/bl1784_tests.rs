//! BL1784: Users rows say the role once (the subtitle), the badge marks only the signed-in account, and the automatic-login
//! selector lists "Off" with a line saying what an account choice does. Drawn through the real Users pane.
use super::*;

fn draw_users_pane() -> Vec<String> {
    let mut state = crate::state::SettingsState::new();
    state.jump_to_panel(crate::state::SettingsState::panel_from_env(Some("Users")).unwrap());
    let theme = Theme::dark();
    let mut font = FontCache::new(13.0);
    let mut buf = Renderer::new(1040, 900);
    buf.clear(theme.token("bg").unwrap_or(theme.bg));
    state.draw_active_panel(&mut buf, &theme, &mut font, 272, 16, 700);
    USERS_TEXT.with(|t| t.borrow().clone())
}

#[test]
fn bl1784_two_administrators_show_the_role_once_and_the_badge_only_on_the_signed_in_account() {
    let fake = crate::accounts::FakeAccountsService::new();
    fake.add_user("second", "Second Admin", true).unwrap();
    crate::accounts::install_fake_accounts(fake);
    crate::tenv::set_var("LOGNAME", "robin");
    let text = draw_users_pane();
    // BL3986 (design uplift plan: the unified account row) puts the role in a name+role stack under the name AND in the inline type badge, so the
    // BL1784 "role said once" no longer holds; what BL1784 still holds is that the badge marks every account's type once and "You" only the
    // signed-in account, and that there is no short "Admin" badge.
    let roles: Vec<&String> = text.iter().filter(|t| t.starts_with("acct-pill:")) /* BL9005: BL5303 (newer) removed the role line; the pill is the role indicator */.collect();
    let badges: Vec<&String> = text.iter().filter(|t| t.starts_with("badge:")).collect();
    assert_eq!(roles.len(), 2, "each account has its role line in the stack: {roles:?}");
    assert!(roles.iter().all(|r| r.ends_with(":Admin")), "both are administrators: {roles:?}");
    // BL4077 removed the role badge pill: the role line in the stack is the single role indicator, so no account carries a type badge
    let types: Vec<&&String> = badges.iter().filter(|b| !b.ends_with(":You")).collect();
    assert!(types.is_empty(), "the role is said once, by the stack line, with no type badge: {badges:?}");
    let you: Vec<&&String> = badges.iter().filter(|b| b.ends_with(":You")).collect();
    assert_eq!(you.len(), 1, "\"You\" marks only the signed-in account: {badges:?}");
    assert_eq!(*you[0], "badge:robin:You");
    // BL9005: BL5303 (newer) uses the short "Admin" pill as the one role indicator, so the old "no short Admin" rule no longer holds
    crate::accounts::remove_fake_accounts();
}

#[test]
fn bl1784_the_automatic_login_selector_lists_off_shows_it_with_no_account_and_explains_itself() {
    let fake = crate::accounts::FakeAccountsService::new();
    fake.add_user("second", "Second Admin", true).unwrap();
    crate::accounts::install_fake_accounts(fake);
    let text = draw_users_pane();
    let options = text.iter().find_map(|t| t.strip_prefix("autologin:")).unwrap();
    assert_eq!(options, "Off|robin|second");
    assert!(text.iter().any(|t| t == "autologin-shows:Off"), "no account configured: it shows Off");
    assert!(text.iter().any(|t| t.contains("skips the login screen")), "helper text present: {text:?}");
    crate::accounts::remove_fake_accounts();
}
