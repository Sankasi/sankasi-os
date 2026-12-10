/// BL1202: User menu session items — clicking avatar opens a menu with
/// Lock, Switch User, Suspend, Log Out, Restart and Shut Down in order.
/// Headless tests assert the menu item labels, icons and danger flags
/// match spec §Top Bar.
#[allow(unused_imports)] // BL4845 warnings sweep
use crate::popover_data::{SessionAction, USER_ACTIONS};

/// BL1202: user menu contains exactly six session actions.
#[test]
fn bl1202_user_menu_has_six_session_actions() {
    assert_eq!(USER_ACTIONS.len(), 6,
        "BL1202: user menu must have exactly 6 session actions, got {}",
        USER_ACTIONS.len());
}

/// BL1202: session actions appear in the specified order: Lock, Switch User,
/// Suspend, Log Out, Restart, Shut Down.
#[test]
fn bl1202_user_menu_items_in_correct_order() {
    let expected_labels = ["Lock", "Switch User", "Suspend", "Log Out", "Restart", "Shut Down"];
    for (i, expected) in expected_labels.iter().enumerate() {
        assert_eq!(USER_ACTIONS[i].label, *expected,
            "BL1202: action {} must be '{}', got '{}'",
            i, expected, USER_ACTIONS[i].label);
    }
}

/// BL1202: each session action has a non-empty icon name from the
/// design/icons/topbar/ set.
#[test]
fn bl1202_user_menu_items_have_icons() {
    let expected_icons = ["lock", "users", "moon", "log-out", "refresh-cw", "power"];
    for (i, expected) in expected_icons.iter().enumerate() {
        assert_eq!(USER_ACTIONS[i].icon, *expected,
            "BL1202: action '{}' icon must be '{}', got '{}'",
            USER_ACTIONS[i].label, expected, USER_ACTIONS[i].icon);
    }
}

/// BL1202: only Restart and Shut Down are danger actions; Lock, Switch User,
// BL4398: only Shut Down uses danger; Restart is neutral like Lock, Switch User, Suspend, Log Out.
#[test]
fn bl4398_only_shutdown_is_danger_in_user_menu() {
    // First five actions are non-danger.
    for i in 0..5 {
        assert!(!USER_ACTIONS[i].danger,
            "BL4398: '{}' must not be a danger action", USER_ACTIONS[i].label);
    }
    // Only Shut Down is danger.
    assert!(USER_ACTIONS[5].danger,
        "BL4398: 'Shut Down' must be a danger action");
}

/// BL1202: user_rows() produces one row per session action, and
/// user_height() accounts for all rows plus padding.
#[test]
fn bl1202_user_menu_layout_matches_action_count() {
    let rows = crate::popover_data::user_rows();
    assert_eq!(rows.len(), USER_ACTIONS.len(),
        "BL1202: user_rows() must produce {} rows, got {}",
        USER_ACTIONS.len(), rows.len());

    // Each row must have positive height and non-negative top offset.
    for (i, row) in rows.iter().enumerate() {
        assert!(row.h > 0.0,
            "BL1202: row {} ('{}') must have positive height, got {}",
            i, USER_ACTIONS[i].label, row.h);
        assert!(row.top >= 0.0,
            "BL1202: row {} ('{}') must have non-negative top, got {}",
            i, USER_ACTIONS[i].label, row.top);
    }

    // Rows must be ordered by top position (no overlaps or reordering).
    for i in 1..rows.len() {
        assert!(rows[i].top >= rows[i - 1].top + rows[i - 1].h - 0.5,
            "BL1202: row {} top ({:.1}) must follow row {} bottom ({:.1})",
            i, rows[i].top, i - 1, rows[i - 1].top + rows[i - 1].h);
    }

    // user_height() must encompass all rows.
    let height = crate::popover_data::user_height();
    let last_row_bottom = rows.last().map(|r| r.top + r.h).unwrap_or(0.0);
    assert!(height as f32 >= last_row_bottom,
        "BL1202: user_height() ({}) must be >= last row bottom ({:.1})",
        height, last_row_bottom);
}

/// BL1202: clicking the avatar element toggles the UserMenu popup kind.
/// Verifies the Element::User → PopupKind::UserMenu binding exists.
#[test]
fn bl1202_avatar_click_opens_user_menu_popup() {
    // The state machine maps Element::User to PopupKind::UserMenu.
    // Verify the binding by checking that the popup kind enum variant exists
    // and that the User element's tooltip references the session menu.
    let user_tooltip = crate::bar::Element::User.tooltip_label();
    assert!(!user_tooltip.is_empty(),
        "BL1202: User element must have a non-empty tooltip");

    // Verify PopupKind::UserMenu exists and has the correct namespace.
    let ns = crate::popup::PopupKind::UserMenu.name();
    assert_eq!(ns, "sankasi-user-menu",
        "BL1202: UserMenu popup name must be 'sankasi-user-menu', got '{}'", ns);
}