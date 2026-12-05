// BL3332: Guest session tile — appears after user tiles when allow-guest is enabled,
// triggers GuestSession action on click, absent when disabled.

use crate::login::{GreeterUser, LoginState};
use crate::ui::{Action, GreeterUi};

/// Helper: create a LoginState with N fake users and allow_guest set.
fn login_with_users(n: usize, allow_guest: bool) -> LoginState {
    let mut s = LoginState::new();
    s.users.clear();
    for i in 0..n {
        s.users.push(GreeterUser {
            name: format!("user{}", i),
            uid: 1000 + i as u32,
            avatar_path: None,
        });
    }
    s.allow_guest = allow_guest;
    s
}

/// BL3332: guest tile appears in avatar_row when allow_guest is true.
#[test]
fn bl3332_guest_tile_appears_when_allow_guest_enabled() {
    let login = login_with_users(2, true);
    let mut ui = GreeterUi::new(&login);
    ui.layout(1920, 1080, &login);

    // The avatar row should contain 2 user tiles + 1 guest tile = 3 entries.
    assert_eq!(
        ui.avatar_row().len(),
        3,
        "BL3332: avatar row must have 3 entries (2 users + 1 guest) when allow_guest is true"
    );

    // The last entry should be the guest tile with virtual index == users.len().
    let &(guest_idx, _, _, _, _) = ui.avatar_row().last().unwrap();
    assert_eq!(
        guest_idx,
        login.users.len(),
        "BL3332: guest tile must use virtual index equal to users.len()"
    );
}

/// BL3332: guest tile does NOT appear when allow_guest is false.
#[test]
fn bl3332_guest_tile_absent_when_allow_guest_disabled() {
    let login = login_with_users(2, false);
    let mut ui = GreeterUi::new(&login);
    ui.layout(1920, 1080, &login);

    // The avatar row should contain only 2 user tiles, no guest tile.
    assert_eq!(
        ui.avatar_row().len(),
        2,
        "BL3332: avatar row must have 2 entries (users only) when allow_guest is false"
    );

    // Verify no entry has the virtual guest index.
    for &(idx, _, _, _, _) in &ui.avatar_row() {
        assert!(
            idx < login.users.len(),
            "BL3332: no avatar row entry should have virtual guest index when allow_guest is false"
        );
    }
}

/// BL3332: clicking the guest tile returns Action::GuestSession.
#[test]
fn bl3332_clicking_guest_tile_returns_guest_session_action() {
    let login = login_with_users(2, true);
    let mut ui = GreeterUi::new(&login);
    ui.layout(1920, 1080, &login);

    // Find the guest tile rect (last entry in avatar_row).
    let &(_, gx, gy, gw, gh) = ui.avatar_row().last().unwrap();

    // Simulate a click at the centre of the guest tile.
    ui.set_last_click(gx + gw as i32 / 2, gy + gh as i32 / 2);
    let mut login_mut = login_with_users(2, true);
    let action = ui.handle_click(&mut login_mut);

    assert_eq!(
        action,
        Action::GuestSession,
        "BL3332: clicking the guest tile must return Action::GuestSession"
    );
}

/// BL3332: clicking a user tile still selects that user (not GuestSession).
#[test]
fn bl3332_clicking_user_tile_selects_user_not_guest() {
    let login = login_with_users(2, true);
    let mut ui = GreeterUi::new(&login);
    ui.layout(1920, 1080, &login);

    // Find the first user tile rect.
    let &(_, ux, uy, uw, uh) = &ui.avatar_row()[0];

    // Simulate a click at the centre of the first user tile.
    ui.set_last_click(ux + uw as i32 / 2, uy + uh as i32 / 2);
    let mut login_mut = login_with_users(2, true);
    let action = ui.handle_click(&mut login_mut);

    assert_eq!(
        action,
        Action::Redraw,
        "BL3332: clicking a user tile must return Action::Redraw, not GuestSession"
    );
    assert_eq!(
        login_mut.selected_user, 0,
        "BL3332: clicking the first user tile must select user 0"
    );
}

/// BL3332: allow_guest defaults to false.
#[test]
fn bl3332_allow_guest_defaults_to_false() {
    let login = LoginState::new();
    assert!(
        !login.allow_guest,
        "BL3332: allow_guest must default to false (disabled by default)"
    );
}

/// BL3332: guest tile is positioned after the last user tile in the avatar row.
#[test]
fn bl3332_guest_tile_positioned_after_last_user() {
    let login = login_with_users(3, true);
    let mut ui = GreeterUi::new(&login);
    ui.layout(1920, 1080, &login);

    let row = ui.avatar_row();
    assert!(row.len() >= 4, "BL3332: expected at least 4 entries (3 users + 1 guest)");

    let &(_, last_user_x, _, last_user_w, _) = &row[row.len() - 2];
    let &(_, guest_x, _, _, _) = &row[row.len() - 1];

    assert!(
        guest_x > last_user_x + last_user_w as i32,
        "BL3332: guest tile x ({}) must be after last user tile right edge ({})",
        guest_x,
        last_user_x + last_user_w as i32
    );
}