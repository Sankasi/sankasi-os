//! BL3513: the summary for a screen reader. The window publishes an AT-SPI tree: on the summary a dialog named "Review installation" with a
//! group for each section (disk, installation, account, language and region) whose rows are labels, Back and Install buttons with the focus on
//! Install, and an alert that holds the whole summary so it is announced when the page appears; pressing Install or Back through the tree does
//! what Enter and Escape do; the summary enters over `slow` (360 ms).
use crate::a11y::{activate, summary_announcement, window_tree, SUMMARY_TITLE};
use crate::look::StepTransition;
use crate::state::{DiskInfo, InstallerState, Step};
use sankasi_toolkit::focus::Role;

fn summary_state() -> InstallerState {
    let mut s = InstallerState::new(true);
    s.disks = vec![DiskInfo {
        device: "/dev/sda".into(),
        model: "Test Disk".into(),
        size_bytes: 500_000_000_000,
        is_removable: false,
        partitions: Vec::new(),
        is_live_system: false,
        detected_oses: Vec::new(),
    }];
    s.selected_disk = Some(0);
    s.user.full_name = "Test User".into();
    s.user.username = "testuser".into();
    s.user.hostname = "test-pc".into();
    s.user.timezone = "Europe/London".into();
    s.user.keyboard_layout = "gb".into();
    s.locale = "en_GB.UTF-8".into();
    s.encrypt = true;
    s.step = Step::Summary;
    s
}

#[test]
fn the_summary_is_a_dialog_named_review_installation_with_a_group_per_section() {
    let t = window_tree(&summary_state(), (900, 640));
    let dialog = t.nodes.iter().find(|n| n.role == Role::Dialog).expect("a dialog");
    assert_eq!((dialog.key.as_str(), dialog.name.as_str()), ("summary", "Review installation"));
    assert_eq!(SUMMARY_TITLE, "Review installation");
    let groups: Vec<&sankasi_a11y::Node> = t.nodes.iter().filter(|n| n.role == Role::Group).collect();
    assert_eq!(groups.len(), 4);
    let names: Vec<&str> = groups.iter().map(|g| g.name.as_str()).collect();
    assert!(names[0].starts_with("Disk:") && names[0].contains("/dev/sda") && names[0].contains("Test Disk"), "{names:?}");
    assert!(names[1].starts_with("Installation:") && names[1].contains("On (LUKS2)"), "{names:?}");
    assert!(names[2].starts_with("Account:") && names[2].contains("Test User") && names[2].contains("testuser") && names[2].contains("test-pc"), "{names:?}");
    assert!(names[3].starts_with("Language and region:") && names[3].contains("Europe/London"), "{names:?}");
    assert!(groups.iter().all(|g| g.parent.as_deref() == Some("summary")));
    // tab order is the tree order: Disk, Installation, Account, Language and region
    let order: Vec<&str> = t.nodes.iter().filter(|n| n.role == Role::Group).map(|n| n.key.as_str()).collect();
    assert_eq!(order, ["group-0", "group-1", "group-2", "group-3"]);
    // the rows are labels inside their group
    let rows: Vec<&sankasi_a11y::Node> = t.nodes.iter().filter(|n| n.role == Role::Label && n.parent.as_deref() == Some("group-0")).collect();
    assert!(rows.iter().any(|r| r.name == "Device /dev/sda") && rows.iter().any(|r| r.name == "Model Test Disk"), "{:?}", rows.iter().map(|r| &r.name).collect::<Vec<_>>());
    assert_eq!(sankasi_a11y::role_name(Role::Dialog), "dialog");
}

#[test]
fn back_and_install_are_buttons_and_install_has_the_focus() {
    let t = window_tree(&summary_state(), (900, 640));
    let back = t.nodes.iter().find(|n| n.key == "summary-back").unwrap();
    let install = t.nodes.iter().find(|n| n.key == "summary-install").unwrap();
    assert_eq!((back.role, back.name.as_str()), (Role::Button, "Back"));
    assert_eq!((install.role, install.name.as_str()), (Role::Button, "Install"));
    assert!(install.focused && !back.focused, "Install is the default focus");
    assert_eq!(t.nodes.iter().filter(|n| n.focused).count(), 1);
    assert!(t.nodes.iter().position(|n| n.key == "summary-back") < t.nodes.iter().position(|n| n.key == "summary-install"), "Back before Install in the tab order");
}

#[test]
fn the_whole_summary_is_an_alert_so_it_is_announced_on_entry_and_only_there() {
    let s = summary_state();
    let t = window_tree(&s, (900, 640));
    let alert = t.nodes.iter().find(|n| n.role == Role::Alert).expect("an alert");
    let say = summary_announcement(&s);
    assert_eq!(alert.name, say);
    assert_eq!(alert.text.as_ref().unwrap().text, say, "the text carries it too, so it is a text event");
    for needle in ["Review installation.", "/dev/sda", "Test Disk", "Test User", "testuser", "Europe/London", "Keyboard English (UK)", "Buttons: Back, Install", "Install has the focus"] {
        assert!(say.contains(needle), "{needle}: {say}");
    }
    assert_eq!(sankasi_a11y::role_name(Role::Alert), "alert");
    let mut other = summary_state();
    other.step = Step::Timezone;
    assert!(window_tree(&other, (900, 640)).nodes.iter().all(|n| n.role != Role::Alert && n.role != Role::Dialog), "no summary on other steps");
}

#[test]
fn every_step_publishes_its_title_and_next() {
    for step in [Step::Welcome, Step::DiskSelect, Step::UserSetup, Step::Timezone, Step::Done] {
        let mut s = summary_state();
        s.step = step;
        let t = window_tree(&s, (900, 640));
        assert!(t.nodes.iter().any(|n| n.key == "step-title" && n.name == step.title()), "{step:?}");
        assert!(t.nodes.iter().any(|n| n.key == "step-next" && n.role == Role::Button), "{step:?}");
    }
}

#[test]
fn pressing_install_through_the_tree_begins_the_installation() {
    let mut s = summary_state();
    assert!(activate(&mut s, "summary-install"));
    assert_eq!(s.step, Step::Progress, "the installation begins");
    assert!(!s.commands_log.is_empty(), "with its plan (the main loop starts the run when the step is Progress)");
    // too small a disk: refused, as for the keyboard
    let mut small = summary_state();
    small.disks[0].size_bytes = 8_000_000_000;
    activate(&mut small, "summary-install");
    assert_eq!(small.step, Step::Summary);
    assert!(small.error_message.is_some());
}

#[test]
fn pressing_back_through_the_tree_goes_back_and_unknown_keys_do_nothing() {
    let mut s = summary_state();
    assert!(activate(&mut s, "summary-back"));
    assert_eq!(s.step, Step::KeyboardLayout, "BL4457: the Summary is off the main path; its legacy back is the keyboard");
    let mut t = summary_state();
    assert!(!activate(&mut t, "group-0"));
    assert_eq!(t.step, Step::Summary);
    let mut busy = summary_state();
    busy.installing = true;
    assert!(!activate(&mut busy, "summary-back"), "not while installing");
}

#[test]
fn the_summary_enters_over_slow_360_ms_and_the_other_steps_over_normal() {
    let into_summary = StepTransition::entering(Step::Network, Step::Summary, true, false);
    let into_other = StepTransition::entering(Step::Welcome, Step::DiskSelect, true, false);
    assert_eq!(into_summary.duration(), sankasi_motion::token_ms("slow"));
    assert_eq!(into_summary.duration(), 360.0);
    assert_eq!(into_other.duration(), sankasi_motion::token_ms("normal"));
    assert!(into_summary.progress_at(180.0) < 1.0 && into_summary.progress_at(360.0) == 1.0);
    assert!(into_other.progress_at(into_other.duration() / 2.0) > into_summary.progress_at(into_other.duration() / 2.0), "the summary is the slower one");
    let reduced = StepTransition::entering(Step::Network, Step::Summary, true, true);
    assert_eq!(reduced.progress_at(0.0), 1.0, "Reduce Motion: instant");
    assert!(reduced.finished(std::time::Instant::now()));
}
