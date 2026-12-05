//! BL2195: Store card accessibility — names, states, progress values and screenshot alt text.
//!
//! Headless tests verify that the store's accessibility tree exposes each card as a named
//! list item with its name, summary, source and state (Install / Installed / Update),
//! that an active install emits value changes on a progress bar child, and that screenshots
//! carry their captions as alternative text labels.
use crate::a11y::{card_name, card_nodes, card_state, store_tree, CardState};
use crate::state::{InstallState, StoreState, UpdateEntry};
use crate::store_core::appstream::{AppInfo, Screenshot, ScreenshotsWrapper};
use crate::store_core::AppSource;
use sankasi_a11y::ValueRange;
use sankasi_toolkit::focus::Role;

fn app(name: &str, pkg: &str, source: AppSource) -> AppInfo {
    AppInfo {
        id: format!("{pkg}.desktop"),
        name: name.into(),
        package_name: pkg.into(),
        summary: format!("{name} summary"),
        source,
        ..Default::default()
    }
}

fn app_with_screenshots(name: &str, pkg: &str, captions: &[&str]) -> AppInfo {
    let mut a = app(name, pkg, AppSource::Deb);
    a.screenshots = ScreenshotsWrapper {
        items: captions
            .iter()
            .map(|c| Screenshot {
                url: "https://example.com/img.png".into(),
                caption: c.to_string(),
            })
            .collect(),
    };
    a
}

fn state_with_installed(pkgs: &[&str]) -> StoreState {
    let mut s = StoreState::new_for_test();
    for p in pkgs {
        s.installed_packages.insert(p.to_string());
    }
    s
}

// ---------------------------------------------------------------- card state detection

#[test]
fn bl2195_card_state_is_install_when_not_installed() {
    let s = StoreState::new_for_test();
    let a = app("Gedit", "gedit", AppSource::Deb);
    assert_eq!(card_state(&a, &s), CardState::Install);
}

#[test]
fn bl2195_card_state_is_installed_when_in_installed_packages() {
    let s = state_with_installed(&["gedit"]);
    let a = app("Gedit", "gedit", AppSource::Deb);
    assert_eq!(card_state(&a, &s), CardState::Installed);
}

#[test]
fn bl2195_card_state_is_update_when_in_updates_list() {
    let mut s = state_with_installed(&["gedit"]);
    s.updates.push(UpdateEntry {
        name: "Gedit".into(),
        package_name: "gedit".into(),
        current_version: "3.0".into(),
        new_version: "3.1".into(),
        size_mb: 1,
        changelog_summary: String::new(),
        group: crate::updates::UpdateGroup::Apps,
        download_bytes: 0,
        installed_bytes: 0,
        summary: String::new(),
    });
    let a = app("Gedit", "gedit", AppSource::Deb);
    assert_eq!(card_state(&a, &s), CardState::Update);
}

// ---------------------------------------------------------------- card naming

#[test]
fn bl2195_card_name_carries_name_summary_source_and_state() {
    let a = app("Gedit", "gedit", AppSource::Deb);
    let name = card_name(&a, CardState::Install, None);
    assert!(name.contains("Gedit"), "must contain app name: {name}");
    assert!(name.contains("Gedit summary"), "must contain summary: {name}");
    assert!(name.contains("Debian"), "must contain source: {name}");
    assert!(name.contains("Install"), "must contain state: {name}");
}

#[test]
fn bl2195_card_name_shows_installing_percent_during_progress() {
    let a = app("Gedit", "gedit", AppSource::Deb);
    let install = InstallState::InProgress {
        percent: 42,
        status: "Downloading".into(),
    };
    let name = card_name(&a, CardState::Install, Some(&install));
    assert!(name.contains("Installing 42%"), "must show progress: {name}");
}

#[test]
fn bl2195_card_name_shows_error_message_on_failure() {
    let a = app("Gedit", "gedit", AppSource::Deb);
    let install = InstallState::Error {
        message: "network timeout".into(),
    };
    let name = card_name(&a, CardState::Install, Some(&install));
    assert!(name.contains("Error: network timeout"), "must show error: {name}");
}

// ---------------------------------------------------------------- card nodes structure

#[test]
fn bl2195_card_nodes_produce_list_item_with_correct_role_and_name() {
    let a = app("Gedit", "gedit", AppSource::Deb);
    let nodes = card_nodes(&a, CardState::Installed, None, 0, 8.0);
    assert!(!nodes.is_empty(), "must produce at least one node");
    let card = &nodes[0];
    assert_eq!(card.role, Role::ListItem);
    assert!(card.name.contains("Gedit"));
    assert!(card.name.contains("Installed"));
}

#[test]
fn bl2195_card_nodes_include_progress_slider_during_install() {
    let a = app("Gedit", "gedit", AppSource::Deb);
    let install = InstallState::InProgress {
        percent: 65,
        status: "Installing".into(),
    };
    let nodes = card_nodes(&a, CardState::Install, Some(&install), 0, 8.0);
    let slider = nodes.iter().find(|n| n.role == Role::Slider);
    assert!(slider.is_some(), "must have a progress slider during install");
    let slider = slider.unwrap();
    let v = slider.value.expect("slider must have a value range");
    assert_eq!(v.current, 65.0);
    assert_eq!(v.min, 0.0);
    assert_eq!(v.max, 100.0);
}

#[test]
fn bl2195_card_nodes_omit_progress_slider_when_idle() {
    let a = app("Gedit", "gedit", AppSource::Deb);
    let nodes = card_nodes(&a, CardState::Installed, None, 0, 8.0);
    assert!(
        nodes.iter().all(|n| n.role != Role::Slider),
        "no slider when not installing"
    );
}

// ---------------------------------------------------------------- screenshot alt text

#[test]
fn bl2195_screenshots_exposed_as_label_children_with_caption_text() {
    let a = app_with_screenshots("Gedit", "gedit", &["Main editor window", "Preferences dialog"]);
    let nodes = card_nodes(&a, CardState::Installed, None, 0, 8.0);
    let labels: Vec<_> = nodes.iter().filter(|n| n.role == Role::Label).collect();
    assert_eq!(labels.len(), 2, "two screenshots must produce two labels");
    assert_eq!(labels[0].name, "Main editor window");
    assert_eq!(labels[1].name, "Preferences dialog");
}

#[test]
fn bl2195_empty_captions_are_not_exposed() {
    let a = app_with_screenshots("Gedit", "gedit", &["Visible", "", "Also visible"]);
    let nodes = card_nodes(&a, CardState::Installed, None, 0, 8.0);
    let labels: Vec<_> = nodes.iter().filter(|n| n.role == Role::Label).collect();
    assert_eq!(labels.len(), 2, "empty caption must be skipped");
}

// ---------------------------------------------------------------- full tree integration

#[test]
fn bl2195_store_tree_wraps_cards_in_a_list_node() {
    let s = StoreState::new_for_test();
    let a1 = app("Gedit", "gedit", AppSource::Deb);
    let a2 = app("Firefox", "firefox", AppSource::Flatpak);
    let apps: Vec<&AppInfo> = vec![&a1, &a2];
    let tree = store_tree(&s, &apps);
    let list = tree.nodes.iter().find(|n| n.key == "store:cards");
    assert!(list.is_some(), "must have a store:cards list node");
    assert_eq!(list.unwrap().role, Role::List);
    // Two cards, each with at least one node.
    let card_count = tree.nodes.iter().filter(|n| n.key.starts_with("card:")).count();
    assert!(card_count >= 2, "must have at least 2 card nodes, got {card_count}");
}

#[test]
fn bl2195_store_tree_attaches_progress_to_the_correct_card() {
    let mut s = StoreState::new_for_test();
    s.install_state = InstallState::InProgress {
        percent: 80,
        status: "Installing".into(),
    };
    s.installing = Some(("gedit".into(), 80, "Installing".into()));
    let a1 = app("Gedit", "gedit", AppSource::Deb);
    let a2 = app("Firefox", "firefox", AppSource::Deb);
    let apps: Vec<&AppInfo> = vec![&a1, &a2];
    let tree = store_tree(&s, &apps);
    // Only gedit's card should have a slider child.
    let gedit_sliders: Vec<_> = tree
        .nodes
        .iter()
        .filter(|n| n.key.starts_with("card:0:gedit") && n.role == Role::Slider)
        .collect();
    assert_eq!(gedit_sliders.len(), 1, "gedit must have exactly one progress slider");
    assert_eq!(gedit_sliders[0].value.as_ref().unwrap().current, 80.0);
    let firefox_sliders: Vec<_> = tree
        .nodes
        .iter()
        .filter(|n| n.key.starts_with("card:1:firefox") && n.role == Role::Slider)
        .collect();
    assert!(firefox_sliders.is_empty(), "firefox must not have a progress slider");
}

#[test]
fn bl2195_fake_install_emits_value_changes_across_percentages() {
    let a = app("Gedit", "gedit", AppSource::Deb);
    // Simulate three progress snapshots as a fake install would emit.
    let percents = [0u8, 50, 100];
    let mut prev_value: Option<f64> = None;
    for pct in percents {
        let install = InstallState::InProgress {
            percent: pct,
            status: "Installing".into(),
        };
        let nodes = card_nodes(&a, CardState::Install, Some(&install), 0, 8.0);
        let slider = nodes.iter().find(|n| n.role == Role::Slider).expect("slider");
        let v = slider.value.expect("value");
        assert_eq!(v.current, pct as f64, "value must match percent {pct}");
        if let Some(prev) = prev_value {
            assert!(
                v.current > prev,
                "value must increase: {prev} -> {}",
                v.current
            );
        }
        prev_value = Some(v.current);
    }
}

#[test]
fn bl2195_completion_announced_via_card_name_when_install_finishes() {
    // When install completes, install_state returns to Idle and the card shows "Installed".
    let s = state_with_installed(&["gedit"]);
    let a = app("Gedit", "gedit", AppSource::Deb);
    let cs = card_state(&a, &s);
    assert_eq!(cs, CardState::Installed);
    let name = card_name(&a, cs, None);
    assert!(
        name.contains("Installed"),
        "completed install must announce Installed: {name}"
    );
    assert!(
        !name.contains("Installing"),
        "must not still say Installing after completion: {name}"
    );
}