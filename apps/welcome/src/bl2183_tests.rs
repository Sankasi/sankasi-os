//! BL2183: Welcome app accessibility coverage — headless test walks every page
//! and asserts headings, named buttons, progress values, announcements of task
//! completion and errors, and that illustrations are marked decorative unless
//! they carry information.

use crate::a11y::{self, A11yNode, Role};
use crate::WelcomeStep;

/// Default selections matching a fresh Welcome session.
fn default_tree(step: WelcomeStep) -> A11yNode {
    a11y::step_tree(
        step,
        0,     // selected_language
        0,     // selected_keyboard
        true,  // theme_dark
        0,     // selected_accent
        0,     // selected_wallpaper
        &[false, false], // privacy_toggles
        "Test User",
        "testuser",
        &[],   // wifi_networks
        None,  // wifi_selected
        &false, // wifi_connecting
        &None, // wifi_error
    )
}

/// BL2183: every page has exactly one Heading node with the step title.
#[test]
fn bl2183_every_page_has_heading_with_step_title() {
    for step in WelcomeStep::ALL {
        let tree = default_tree(step);
        let headings = a11y::find_all(&tree, |n| n.role == Role::Heading);
        assert_eq!(
            headings.len(),
            1,
            "BL2183: {:?} must have exactly one Heading, got {}",
            step,
            headings.len()
        );
        assert_eq!(
            headings[0].label,
            step.title(),
            "BL2183: {:?} heading must match step title",
            step
        );
    }
}

/// BL2183: every page has named buttons (interactive controls with labels).
#[test]
fn bl2183_every_page_has_named_buttons() {
    for step in WelcomeStep::ALL {
        let tree = default_tree(step);
        let buttons = a11y::find_all(&tree, |n| n.role == Role::Button);
        assert!(
            !buttons.is_empty(),
            "BL2183: {:?} must have at least one named Button",
            step
        );
        // Every button must have a non-empty label (screen readers announce it).
        for b in &buttons {
            assert!(
                !b.label.is_empty(),
                "BL2183: {:?} has an unnamed Button - screen readers cannot announce it",
                step
            );
        }
    }
}

/// BL2183: every page has a Progress node showing current step of total.
#[test]
fn bl2183_every_page_has_progress_value() {
    for step in WelcomeStep::ALL {
        let tree = default_tree(step);
        let progress = a11y::find_all(&tree, |n| n.role == Role::Progress);
        assert_eq!(
            progress.len(),
            1,
            "BL2183: {:?} must have exactly one Progress node",
            step
        );
        let expected = format!("{} of {}", step.index() + 1, WelcomeStep::COUNT);
        assert_eq!(
            progress[0].label, expected,
            "BL2183: {:?} progress must show '{}', got '{}'",
            step, expected, progress[0].label
        );
    }
}

/// BL2183: the Done page has an Announcement node for task completion.
#[test]
fn bl2183_done_page_has_completion_announcement() {
    let tree = default_tree(WelcomeStep::Done);
    let announcements = a11y::find_all(&tree, |n| n.role == Role::Announcement);
    assert!(
        !announcements.is_empty(),
        "BL2183: Done page must have at least one Announcement for task completion"
    );
    assert!(
        announcements[0].label.contains("complete") || announcements[0].label.contains("Finish"),
        "BL2183: Done announcement must mention completion or Finish, got: '{}'",
        announcements[0].label
    );
}

/// BL2183: illustrations that carry no unique information are marked Decorative.
/// Wallpaper thumbnails, avatar circles, and success checkmarks are decorative
/// because their meaning is already conveyed by text labels or announcements.
#[test]
fn bl2183_decorative_illustrations_are_marked_correctly() {
    // Wallpaper page: preview thumbnails are decorative.
    let wp_tree = default_tree(WelcomeStep::Wallpaper);
    let wp_deco = a11y::find_all(&wp_tree, |n| n.role == Role::Decorative);
    assert!(
        !wp_deco.is_empty(),
        "BL2183: Wallpaper page must mark preview thumbnails as Decorative"
    );

    // Account page: avatar is decorative (name already identifies the user).
    let acct_tree = default_tree(WelcomeStep::Account);
    let acct_deco = a11y::find_all(&acct_tree, |n| n.role == Role::Decorative);
    assert!(
        !acct_deco.is_empty(),
        "BL2183: Account page must mark avatar as Decorative"
    );

    // Done page: success checkmark is decorative (announcement carries the info).
    let done_tree = default_tree(WelcomeStep::Done);
    let done_deco = a11y::find_all(&done_tree, |n| n.role == Role::Decorative);
    assert!(
        !done_deco.is_empty(),
        "BL2183: Done page must mark success checkmark as Decorative"
    );
}

/// BL2183: pages without illustrations have no Decorative nodes (nothing to mis-mark).
#[test]
fn bl2183_pages_without_illustrations_have_no_decorative_nodes() {
    for step in [WelcomeStep::Language, WelcomeStep::Keyboard, WelcomeStep::Privacy] {
        let tree = default_tree(step);
        let deco = a11y::find_all(&tree, |n| n.role == Role::Decorative);
        assert!(
            deco.is_empty(),
            "BL2183: {:?} has no illustrations but has {} Decorative node(s)",
            step,
            deco.len()
        );
    }
}

/// BL2183: the full tree dump for every page is non-empty and well-formed.
#[test]
fn bl2183_tree_dump_is_non_empty_for_every_page() {
    for step in WelcomeStep::ALL {
        let tree = default_tree(step);
        let dump = a11y::dump(&tree);
        assert!(
            !dump.is_empty(),
            "BL2183: {:?} tree dump must not be empty",
            step
        );
        // The root node must appear in the dump.
        assert!(
            // BL3364: the root is the dialog, labelled by the step announcement ("Step 2 of 8"), its title a child
            dump.contains(&format!("\"Step {} of {}\"", step.index() + 1, WelcomeStep::COUNT)),
            "BL2183: {:?} dump must contain root node label",
            step
        );
        println!("BL2183 {:?} tree:\n{}", step, dump);
    }
}

/// BL2183: selection state is reflected in button values (selected vs unselected).
#[test]
fn bl2183_selection_state_reflected_in_button_values() {
    // Language page: first language selected by default.
    let tree = default_tree(WelcomeStep::Language);
    let buttons = a11y::find_all(&tree, |n| n.role == Role::Button && n.actions.contains(&"Select"));
    assert!(
        buttons.iter().any(|b| b.value.as_deref() == Some("selected")),
        "BL2183: Language page must have at least one selected button"
    );
    assert!(
        buttons.iter().any(|b| b.value.is_none()),
        "BL2183: Language page must have unselected buttons too"
    );

    // Appearance page: dark theme selected by default.
    let tree = default_tree(WelcomeStep::Appearance);
    let buttons = a11y::find_all(&tree, |n| n.role == Role::Button && n.actions.contains(&"Select"));
    let dark_btn = buttons.iter().find(|b| b.label == "Dark theme");
    assert!(
        dark_btn.is_some() && dark_btn.unwrap().value.as_deref() == Some("selected"),
        "BL2183: Dark theme must be selected by default"
    );
}

/// BL2183: Privacy toggles expose on/off state as button values.
#[test]
fn bl2183_privacy_toggles_expose_on_off_state() {
    let tree = default_tree(WelcomeStep::Privacy);
    let toggles = a11y::find_all(&tree, |n| n.role == Role::Button && n.actions.contains(&"Toggle"));
    assert!(
        !toggles.is_empty(),
        "BL2183: Privacy page must have toggle buttons"
    );
    for t in &toggles {
        assert!(
            t.value.as_deref() == Some("on") || t.value.as_deref() == Some("off"),
            "BL2183: Privacy toggle '{}' must have value 'on' or 'off', got {:?}",
            t.label,
            t.value
        );
    }
}