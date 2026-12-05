//! BL3340: the channel through the fixture repository, the real preference file and the real update-check flow.
use super::*;
use sankasi_updates::preferences::UpdateChannel;

#[test]
fn bl3340_the_suite_of_a_sources_file_is_read() {
    let text = "X-Repolib-Name: Sankasi OS\nEnabled: yes\nTypes: deb\nURIs: http://x/\nSuites: testing\nComponents: main\n";
    assert_eq!(parse_suite(text).as_deref(), Some("testing"));
    assert_eq!(parse_suite("Types: deb\n"), None);
}

#[test]
fn bl3340_switching_changes_the_suite_remembers_the_channel_and_a_refusal_remembers_nothing() {
    let dir = tempfile::tempdir().unwrap();
    let prefs = dir.path().join("sankasi/auto-updates.json");
    let mut apt = FixtureSources::new("stable");
    assert_eq!(current(&apt, &prefs), UpdateChannel::Stable);
    select(&mut apt, &prefs, UpdateChannel::Testing).unwrap();
    assert_eq!(apt.asked, ["testing"]);
    assert_eq!(current(&apt, &prefs), UpdateChannel::Testing);
    assert_eq!(sankasi_updates::preferences::load_channel(&prefs), UpdateChannel::Testing, "persists across a restart");
    // the repository already follows it: no privileged call
    select(&mut apt, &prefs, UpdateChannel::Testing).unwrap();
    assert_eq!(apt.asked.len(), 1);
    // the person cancels the authentication: nothing changes
    apt.refuse = Some("Authentication cancelled".into());
    assert_eq!(select(&mut apt, &prefs, UpdateChannel::Development), Err("Authentication cancelled".to_string()));
    assert_eq!(sankasi_updates::preferences::load_channel(&prefs), UpdateChannel::Testing);
    assert_eq!(apt.suite().as_deref(), Some("testing"));
}

#[test]
fn bl3340_an_unreadable_repository_falls_back_to_the_remembered_channel() {
    let dir = tempfile::tempdir().unwrap();
    let prefs = dir.path().join("auto-updates.json");
    sankasi_updates::preferences::save_channel(&prefs, UpdateChannel::Development).unwrap();
    let apt = FixtureSources { suite: None, refuse: None, asked: vec![] };
    assert_eq!(current(&apt, &prefs), UpdateChannel::Development);
    let odd = FixtureSources::new("bookworm");
    assert_eq!(current(&odd, &prefs), UpdateChannel::Development, "an unknown suite names no channel");
}

#[test]
fn bl3340_the_pane_action_switches_through_the_repository_and_starts_a_check_at_once() {
    let home = tempfile::tempdir().unwrap();
    crate::tenv::set_var("XDG_CONFIG_HOME", home.path());
    install_fixture(Some(FixtureSources::new("stable")));
    crate::system_info::install_fake_updates(crate::system_info::UpdateCheckResult::UpToDate);
    crate::about_updates::reset();
    assert_eq!(current_real(), UpdateChannel::Stable);
    let said = crate::panels::hits::perform(&crate::panels::hits::Act::UpdateChannel(UpdateChannel::Testing)).unwrap();
    assert_eq!(said, "update channel Beta");
    assert_eq!(fixture_asked(), ["testing"]);
    assert_eq!(current_real(), UpdateChannel::Testing);
    crate::about_updates::with(|f| assert!(f.checking() || matches!(f.phase, crate::about_updates::Phase::Result(_)), "the check started"));
    // a new run of the pane reads the same channel back from the preference file
    install_fixture(None);
    let prefs = crate::update_preferences::config_path().unwrap();
    assert_eq!(sankasi_updates::preferences::load_channel(&prefs), UpdateChannel::Testing);
    crate::system_info::remove_fake_updates();
    crate::about_updates::reset();
}
