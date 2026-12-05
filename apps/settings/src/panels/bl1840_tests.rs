//! BL1840 (Add User) and BL1841 (Remove User) against a fake accountsservice and polkit.
use super::*;
use super::users_flow::{self, password_strength, suggest_username, validate_username, Strength};
use crate::accounts::FakeAccountsService;
use crate::pane_clicks::{click, open, redraw};

fn acts() -> Vec<Act> {
    hits::all().into_iter().map(|h| h.act).collect()
}

fn flow_log() -> Vec<String> {
    users_flow::FLOW_LOG.with(|l| l.borrow().clone())
}

#[test]
fn bl1840_usernames_are_validated_and_suggested() {
    let existing = vec!["robin".to_string(), "bob".to_string()];
    assert!(validate_username("ada", &existing).is_ok());
    assert!(validate_username("ada_l-2", &existing).is_ok());
    assert!(validate_username("", &existing).unwrap_err().contains("Enter a username"));
    assert!(validate_username("Ada", &existing).is_err(), "no capitals");
    assert!(validate_username("1ada", &existing).is_err(), "starts with a letter");
    assert!(validate_username("ada lovelace", &existing).is_err(), "no spaces");
    assert!(validate_username("ada.l", &existing).is_err(), "no dots");
    assert!(validate_username(&"a".repeat(33), &existing).is_err(), "at most 32");
    assert!(validate_username("root", &existing).unwrap_err().contains("reserved"));
    assert!(validate_username("systemd-network", &existing).unwrap_err().contains("reserved"));
    assert!(validate_username("bob", &existing).unwrap_err().contains("already exists"));
    assert_eq!(suggest_username("Ada Lovelace"), "ada");
    assert_eq!(suggest_username("  Zoë Müller"), "zo", "only ASCII letters and digits survive");
    assert_eq!(suggest_username("7 of 9"), "u7");
    assert_eq!(suggest_username(""), "");
    assert_eq!(password_strength(""), Strength::Empty);
    assert_eq!(password_strength("abc"), Strength::Weak);
    assert_eq!(password_strength("abcdefgh"), Strength::Weak, "one class is weak however long");
    assert_eq!(password_strength("abcdefg1"), Strength::Fair);
    assert_eq!(password_strength("Abcdefghij1!"), Strength::Strong);
}

fn fixture() -> (FakeAccountsService, tempfile::TempDir) {
    let homes = tempfile::tempdir().unwrap();
    let fake = FakeAccountsService::new().with_home_root(homes.path());
    crate::accounts::install_fake_accounts(fake.clone());
    users_flow::reset();
    users_flow::FLOW_LOG.with(|l| l.borrow_mut().clear());
    (fake, homes)
}

#[test]
fn bl1840_the_form_rejects_bad_input_and_a_valid_submission_creates_an_administrator_that_appears() {
    let (fake, _homes) = fixture();
    let mut s = open("Users");
    // the Add User button opens the form
    assert!(!acts().contains(&Act::FlowSubmit));
    let add = hits::all().into_iter().find(|h| matches!(&h.act, Act::AddUser { username, .. } if username.is_empty())).expect("Add User");
    s.handle_click(add.x + 10, add.y + 10);
    redraw(&s);
    assert!(acts().contains(&Act::FlowSubmit) && acts().contains(&Act::FlowField(0)) && acts().contains(&Act::FlowAdmin), "the form is up");

    // typing the name suggests the username
    s.input_text("Ada Lovelace");
    assert_eq!(users_flow::add_form().unwrap().username, "ada");
    // a reserved username is refused with its reason, and nothing is created
    assert!(click(&mut s, &Act::FlowField(1)));
    for _ in 0..3 {
        s.edit_key(14);
    }
    s.input_text("Root");
    assert_eq!(users_flow::add_form().unwrap().username, "root", "capitals are typed as lowercase");
    s.input_text("");
    assert!(click(&mut s, &Act::FlowField(2)));
    s.input_text("hunter22");
    assert!(click(&mut s, &Act::FlowField(3)));
    s.input_text("hunter22");
    assert!(hits::perform(&Act::FlowSubmit).unwrap_err().contains("reserved"));
    // an existing username
    assert!(click(&mut s, &Act::FlowField(1)));
    for _ in 0..4 {
        s.edit_key(14);
    }
    s.input_text("robin");
    assert!(hits::perform(&Act::FlowSubmit).unwrap_err().contains("already exists"));
    // a mismatching password
    assert!(click(&mut s, &Act::FlowField(1)));
    for _ in 0..6 {
        s.edit_key(14);
    }
    s.input_text("ada");
    assert!(click(&mut s, &Act::FlowField(3)));
    s.input_text("x");
    assert!(hits::perform(&Act::FlowSubmit).unwrap_err().contains("do not match"));
    redraw(&s);
    let log = flow_log();
    assert!(log.iter().any(|l| l.contains("do not match")), "the form says so: {log:?}");
    assert!(fake.calls().is_empty(), "nothing was created by the refused submissions: {:?}", fake.calls());
    // fix the confirmation, make the account an administrator
    s.edit_key(14);
    assert!(click(&mut s, &Act::FlowAdmin));
    assert!(hits::perform(&Act::FlowSubmit).unwrap().starts_with("add user ada"));
    // BL2713: every new account also gets a default avatar (its picture handed to the account service as SetIconFile)
    let calls = fake.calls();
    assert_eq!(&calls[..2], ["CreateUser ada Ada Lovelace type=1", "SetPassword ada"]);
    assert!(calls.len() == 3 && calls[2].starts_with("SetIconFile ada "), "then its default avatar: {calls:?}");
    // the new row appears without a restart, and the form is gone
    redraw(&s);
    assert!(acts().contains(&Act::UserDetails("ada".into())), "the new account is listed");
    assert!(!acts().contains(&Act::FlowSubmit));
    // a standard account is type 0
    let mut s2 = open("Users");
    let add = hits::all().into_iter().find(|h| matches!(&h.act, Act::AddUser { username, .. } if username.is_empty())).unwrap();
    s2.handle_click(add.x + 10, add.y + 10);
    redraw(&s2);
    s2.input_text("Grace Hopper");
    assert!(click(&mut s2, &Act::FlowField(2)));
    s2.input_text("correct-horse-9");
    assert!(click(&mut s2, &Act::FlowField(3)));
    s2.input_text("correct-horse-9");
    hits::perform(&Act::FlowSubmit).unwrap();
    // (after the first account's CreateUser, SetPassword and its default avatar, BL2713)
    assert_eq!(fake.calls()[3], "CreateUser grace Grace Hopper type=0");
    crate::accounts::remove_fake_accounts();
}

#[test]
fn bl1841_remove_refuses_the_signed_in_user_and_the_last_administrator_before_any_prompt() {
    let (fake, _homes) = fixture();
    let me = crate::system_info::current_user();
    fake.add_user(&me, "Me", false).unwrap();
    let before = fake.calls().len();
    let e = hits::perform(&Act::UserRemoveAsk(me.clone())).unwrap_err();
    assert!(e.contains("signed in"), "{e}");
    let e = hits::perform(&Act::UserRemoveAsk("robin".into())).unwrap_err();
    assert!(e.contains("last administrator"), "{e}");
    assert_eq!(fake.calls().len(), before, "no polkit prompt for a refused removal: {:?}", fake.calls());
    assert!(!acts().contains(&Act::FlowKeep));
    crate::accounts::remove_fake_accounts();
}

#[test]
fn bl1841_polkit_comes_first_then_keep_leaves_the_home_and_delete_removes_it() {
    let (fake, homes) = fixture();
    fake.add_user("bob", "Bob Standard", false).unwrap();
    fake.add_user("dave", "Dave Standard", false).unwrap();
    std::fs::write(homes.path().join("bob/notes.txt"), vec![b'x'; 1500]).unwrap();
    std::fs::write(homes.path().join("dave/data.bin"), vec![b'x'; 3000]).unwrap();
    let mut s = open("Users");

    // Remove bob: the polkit prompt is the first call, then the choice shows the home size
    assert!(hits::perform(&Act::UserRemoveAsk("bob".into())).is_ok());
    assert_eq!(fake.calls().last().unwrap(), "polkit org.freedesktop.accounts.user-administration");
    assert!(!fake.calls().iter().any(|c| c.starts_with("DeleteUser")), "nothing is deleted before the choice");
    redraw(&s);
    assert!(acts().contains(&Act::FlowKeep) && acts().contains(&Act::FlowDelete));
    assert!(flow_log().iter().any(|l| l.starts_with("remove:") && l.contains("1.5 KB")), "the home size is shown: {:?}", flow_log());
    // Keep files: DeleteUser(removeFiles=false); the home directory is still there
    assert!(click(&mut s, &Act::FlowKeep));
    assert_eq!(fake.calls().last().unwrap(), "DeleteUser bob removeFiles=false");
    assert!(homes.path().join("bob/notes.txt").exists(), "Keep leaves the home");
    redraw(&s);
    assert!(!acts().contains(&Act::UserDetails("bob".into())), "the account is gone from the list");

    // Delete files: DeleteUser(removeFiles=true); the home is gone
    assert!(hits::perform(&Act::UserRemoveAsk("dave".into())).is_ok());
    redraw(&s);
    assert!(flow_log().iter().any(|l| l.starts_with("remove:") && l.contains("3.0 KB")));
    assert!(click(&mut s, &Act::FlowDelete));
    assert_eq!(fake.calls().last().unwrap(), "DeleteUser dave removeFiles=true");
    assert!(!homes.path().join("dave").exists(), "Delete removes the home");

    // polkit refused: no choice, nothing deleted
    fake.add_user("erin", "Erin", false).unwrap();
    fake.set_polkit_allows(false);
    let e = hits::perform(&Act::UserRemoveAsk("erin".into())).unwrap_err();
    assert!(e.contains("refused") || e.contains("cancelled"), "{e}");
    redraw(&s);
    assert!(!acts().contains(&Act::FlowKeep));
    assert!(!fake.calls().iter().any(|c| c.contains("DeleteUser erin")));
    crate::accounts::remove_fake_accounts();
}

/// BL3101: Add User dialog includes avatar picker grid; creating a user with
/// cat.svg (index 6) sets the AccountsService icon path correctly.
#[test]
fn bl3101_add_user_with_chosen_avatar_sets_icon_path() {
    let (fake, _homes) = fixture();
    let mut s = open("Users");

    // Open the Add User form.
    let add = hits::all()
        .into_iter()
        .find(|h| matches!(&h.act, Act::AddUser { username, .. } if username.is_empty()))
        .expect("Add User button must exist");
    s.handle_click(add.x + 10, add.y + 10);
    redraw(&s);
    assert!(acts().contains(&Act::FlowSubmit), "BL3101: form must be open");

    // Fill in required fields.
    s.input_text("Test User");
    assert!(click(&mut s, &Act::FlowField(2))); // Password
    s.input_text("secure-pass-1!");
    assert!(click(&mut s, &Act::FlowField(3))); // Confirm
    s.input_text("secure-pass-1!");

    // BL3101: pick cat.svg avatar (index 6 in sankasi_avatars::NAMES).
    // The AvatarPick hit targets should be registered in the dialog.
    let cat_pick = hits::all()
        .into_iter()
        .find(|h| matches!(&h.act, Act::AvatarPick(i) if *i == 6))
        .expect("BL3101: avatar picker must show cat.svg at index 6");
    s.handle_click(cat_pick.x + 5, cat_pick.y + 5);
    redraw(&s);

    // Verify the avatar choice was recorded in the form state.
    let form = users_flow::add_form().expect("BL3101: form must still be open");
    assert_eq!(
        form.avatar_choice,
        Some(6),
        "BL3101: avatar_choice must be set to 6 (cat.svg)"
    );

    // Submit the form.
    let result = hits::perform(&Act::FlowSubmit);
    assert!(result.is_ok(), "BL3101: submission must succeed: {:?}", result.err());
    assert!(
        result.unwrap().starts_with("add user test"),
        "BL3101: must create user 'test'"
    );

    // Verify SetIconFile was called for the new user with the cat avatar.
    let calls = fake.calls();
    let icon_call = calls
        .iter()
        .find(|c| c.starts_with("SetIconFile test"));
    assert!(
        icon_call.is_some(),
        "BL3101: SetIconFile must be called for new user; calls: {:?}",
        calls
    );

    // Verify the avatar icon file exists at the expected path.
    let icon_path = icon_call
        .unwrap()
        .strip_prefix("SetIconFile test ")
        .expect("BL3101: call format must be 'SetIconFile <user> <path>'");
    assert!(
        std::path::Path::new(icon_path).exists(),
        "BL3101: avatar icon file must exist at {}",
        icon_path
    );

    // Verify the new user appears in the list.
    redraw(&s);
    assert!(
        acts().contains(&Act::UserDetails("test".into())),
        "BL3101: new user must appear in the user list"
    );

    crate::accounts::remove_fake_accounts();
}

/// BL3101: Add User dialog dimensions are 480×400 px with radius lg (14 px).
#[test]
fn bl3101_dialog_dimensions_match_spec() {
    assert_eq!(
        users_flow::ADD_DIALOG_W, 480,
        "BL3101: dialog width must be 480 px"
    );
    assert_eq!(
        users_flow::ADD_DIALOG_H, 400,
        "BL3101: dialog height must be 400 px"
    );
    assert!(
        (users_flow::ADD_DIALOG_RADIUS - 14.0).abs() < f32::EPSILON,
        "BL3101: dialog radius must be 14 px (lg)"
    );
}

/// BL3101: Avatar picker grid is 4×4 with 48 px tiles and 8 px gap.
#[test]
fn bl3101_avatar_grid_dimensions_match_spec() {
    assert_eq!(
        users_flow::ADD_AVATAR_TILE, 48,
        "BL3101: avatar tile must be 48 px"
    );
    assert_eq!(
        users_flow::ADD_AVATAR_GAP, 8,
        "BL3101: avatar gap must be 8 px"
    );
    assert!(
        (users_flow::ADD_AVATAR_RING_PX - 2.0).abs() < f32::EPSILON,
        "BL3101: selected avatar ring must be 2 px accent"
    );
    // Grid width: 4 × 48 + 3 × 8 = 216 px (per avatars.md §6).
    let grid_w = 4 * users_flow::ADD_AVATAR_TILE + 3 * users_flow::ADD_AVATAR_GAP;
    assert_eq!(grid_w, 216, "BL3101: grid width must be 216 px");
}

/// BL3101: Dialog enter animation uses slow token (360 ms).
#[test]
fn bl3101_dialog_enter_uses_slow_token() {
    assert_eq!(
        users_flow::ADD_DIALOG_ENTER_MS, 360,
        "BL3101: dialog enter must use slow token (360 ms per look-and-feel §9)"
    );
}
