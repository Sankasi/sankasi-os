//! BL1701: each account's avatar has its own colour from the username, the UID is not in the primary row, and the device-name row has
//! the device-name Edit button (About's, as BL1252 moved the row there) opens the editor.
use super::*;
use crate::accounts::{install_fake_accounts, remove_fake_accounts, FakeAccountsService};

#[test]
fn bl1701_two_accounts_have_different_avatar_tokens_no_uid_in_the_row_and_an_edit_button_for_the_device_name() {
    let fa = FakeAccountsService::new();
    fa.add_user("alice", "Alice Smith", true).unwrap();
    fa.add_user("bob", "Bob Jones", false).unwrap();
    install_fake_accounts(fa);
    let theme = Theme::dark();
    let users = visible_users();
    assert!(users.len() >= 2);
    let colours = avatar_colours(&users, &theme);
    let mut distinct = colours.clone();
    distinct.sort();
    distinct.dedup();
    assert_eq!(distinct.len(), colours.len(), "no two accounts share an avatar colour: {colours:?}");
    // stable: the same username has the same colour whatever order the list comes in
    let mut reversed = users.clone();
    reversed.reverse();
    let rc = avatar_colours(&reversed, &theme);
    for (i, u) in users.iter().enumerate() {
        let j = reversed.iter().position(|r| r.username == u.username).unwrap();
        assert_eq!(colours[i], rc[j], "{}: deterministic from the name", u.username);
    }
    // drawn: the avatar circles differ in the rendered pane
    let mut buf = Renderer::new(960, 900);
    buf.clear(theme.bg);
    hits::clear();
    USERS_TEXT.with(|t| t.borrow_mut().clear());
    draw_users(&mut buf, &theme, &mut FontCache::new(13.0), 272, 36, 640);
    let avatars: Vec<_> = hits::all().into_iter().filter(|h| matches!(h.act, Act::AvatarOpen(_))).collect();
    assert!(avatars.len() >= 2);
    // the avatar is a 20 px circle (BL2548) in a hit target of at least 28 px: sample 3 px inside the circle's left edge
    let sample = |h: &hits::Hit| sankasi_toolkit::render::u32_to_rgb(buf.pixels()[((h.y + h.h / 2) as u32 * buf.size_px().0 + (h.x + (h.w - 20) / 2 + 3) as u32) as usize]);
    assert_ne!(sample(&avatars[0]), sample(&avatars[1]), "the painted avatars differ");
    // the UID is not part of any primary row text
    let rows = USERS_TEXT.with(|t| t.borrow().clone());
    for u in &users {
        assert!(!rows.iter().any(|t| t.starts_with(&format!("sub:{}:", u.username)) && t.contains(&u.uid.to_string())), "UID in {}'s row: {rows:?}", u.username);
    }
    // the device name lives in About (BL1252: Users carries no row for it) with an explicit Edit button that starts the editor
    assert!(!hits::all().iter().any(|h| h.act == Act::EditHostname), "Users has no device-name row");
    let mut about = Renderer::new(960, 900);
    about.clear(theme.bg);
    hits::clear();
    draw_about_at(&mut about, &theme, &mut FontCache::new(13.0), 272, 20, 640, &crate::about_updates::UpdateFlow::new(), std::time::Instant::now());
    let edit = hits::all().into_iter().find(|h| h.act == Act::EditHostname).expect("About's device-name row has an Edit button");
    assert!(edit.w >= 64 && edit.h >= 28);
    hostname_cancel();
    hits::perform(&Act::EditHostname).unwrap();
    assert!(HOSTNAME_UI.with(|h| h.borrow().editing.is_some()), "Edit opens the device-name editor");
    hostname_cancel();
    remove_fake_accounts();
}
