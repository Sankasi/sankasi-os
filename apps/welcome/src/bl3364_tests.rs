//! BL3364: Welcome app accessibility — every step exposes dialog role with
//! aria-labelledby, screen reader announces step number/total, all interactive
//! elements have visible 2 px focus ring, Reduce Motion disables transitions.

use crate::a11y::{self, Role};
use crate::{WelcomeState, WelcomeStep};

/// BL3364: every step's a11y tree root has Dialog role.
#[test]
fn bl3364_every_step_has_dialog_role() {
    let state = WelcomeState::new();
    for step in WelcomeStep::ALL {
        let tree = a11y::step_tree(
            step,
            state.selected_language,
            state.selected_keyboard,
            state.theme_dark,
            state.selected_accent,
            state.selected_wallpaper,
            &state.privacy,
            &state.full_name,
            &state.username,
            &state.wifi_networks,
            state.wifi_selected,
            &state.wifi_connecting,
            &state.wifi_error,
        );
        assert_eq!(tree.role, Role::Dialog, "BL3364: step {:?} must have Dialog role", step);
    }
}

/// BL3364: dialog root label matches the step title (aria-labelledby).
#[test]
fn bl3364_dialog_label_matches_step_title() {
    let state = WelcomeState::new();
    for step in WelcomeStep::ALL {
        let tree = a11y::step_tree(
            step,
            state.selected_language,
            state.selected_keyboard,
            state.theme_dark,
            state.selected_accent,
            state.selected_wallpaper,
            &state.privacy,
            &state.full_name,
            &state.username,
            &state.wifi_networks,
            state.wifi_selected,
            &state.wifi_connecting,
            &state.wifi_error,
        );
        assert_eq!(tree.label, step.title(), "BL3364: dialog label must match step title");
    }
}

/// BL3364: every step's a11y tree contains an Announcement node with step number and total.
#[test]
fn bl3364_every_step_announces_number_and_total() {
    let state = WelcomeState::new();
    for step in WelcomeStep::ALL {
        let tree = a11y::step_tree(
            step,
            state.selected_language,
            state.selected_keyboard,
            state.theme_dark,
            state.selected_accent,
            state.selected_wallpaper,
            &state.privacy,
            &state.full_name,
            &state.username,
            &state.wifi_networks,
            state.wifi_selected,
            &state.wifi_connecting,
            &state.wifi_error,
        );
        let announcements = a11y::find_all(&tree, |n| n.role == Role::Announcement);
        let expected = format!("Step {} of {}", step.index() + 1, WelcomeStep::COUNT);
        assert!(
            announcements.iter().any(|a| a.label == expected),
            "BL3364: step {:?} must announce '{}', got {:?}",
            step, expected, announcements.iter().map(|a| &a.label).collect::<Vec<_>>()
        );
    }
}

/// BL3364: Reduce Motion (a11y[3]) disables step transitions.
#[test]
fn bl3364_reduce_motion_disables_transitions() {
    let mut state = WelcomeState::new();
    state.animate = true;
    // Enable reduce_motion (index 3 in A11Y_SWITCHES).
    state.a11y[3] = true;
    state.go(WelcomeStep::Keyboard);
    assert!(state.anim.is_none(), "BL3364: reduce motion must disable transition animation");
}

/// BL3364: without Reduce Motion, transitions are animated when animate is true.
#[test]
fn bl3364_without_reduce_motion_transitions_animate() {
    let mut state = WelcomeState::new();
    state.animate = true;
    state.a11y[3] = false;
    state.go(WelcomeStep::Keyboard);
    assert!(state.anim.is_some(), "BL3364: without reduce motion, transition must animate");
}

/// BL3364: dialog root value contains step number and total.
#[test]
fn bl3364_dialog_value_contains_step_info() {
    let state = WelcomeState::new();
    let tree = a11y::step_tree(
        WelcomeStep::Language,
        state.selected_language,
        state.selected_keyboard,
        state.theme_dark,
        state.selected_accent,
        state.selected_wallpaper,
        &state.privacy,
        &state.full_name,
        &state.username,
        &state.wifi_networks,
        state.wifi_selected,
        &state.wifi_connecting,
        &state.wifi_error,
    );
    let val = tree.value.expect("BL3364: dialog must have value");
    assert!(val.contains("Step 1 of"), "BL3364: dialog value must contain step info: {}", val);
}

/// BL3364: every step has at least one Button child (interactive element).
#[test]
fn bl3364_every_step_has_interactive_elements() {
    let state = WelcomeState::new();
    for step in WelcomeStep::ALL {
        let tree = a11y::step_tree(
            step,
            state.selected_language,
            state.selected_keyboard,
            state.theme_dark,
            state.selected_accent,
            state.selected_wallpaper,
            &state.privacy,
            &state.full_name,
            &state.username,
            &state.wifi_networks,
            state.wifi_selected,
            &state.wifi_connecting,
            &state.wifi_error,
        );
        let buttons = a11y::find_all(&tree, |n| n.role == Role::Button);
        assert!(!buttons.is_empty(), "BL3364: step {:?} must have at least one Button", step);
    }
}
