//! BL3340: the update channel is remembered beside the schedule, and each channel names its apt suite.
use crate::preferences::*;
use crate::Schedule;

#[test]
fn bl3340_the_channel_round_trips_and_keeps_the_schedule() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("sankasi/auto-updates.json");
    assert_eq!(load_channel(&path), UpdateChannel::Stable, "Stable without a file");
    save_schedule(&path, Schedule::Weekly).unwrap();
    save_channel(&path, UpdateChannel::Testing).unwrap();
    assert_eq!(load_channel(&path), UpdateChannel::Testing);
    assert_eq!(load_schedule(&path), Schedule::Weekly, "the schedule survives the channel being saved");
    save_channel(&path, UpdateChannel::Development).unwrap();
    assert_eq!(load_channel(&path), UpdateChannel::Development, "a second switch replaces the first");
    save_schedule(&path, Schedule::Daily).unwrap();
    assert_eq!(load_channel(&path), UpdateChannel::Development, "and the channel survives the schedule being saved");
}

#[test]
fn bl3340_every_channel_has_its_own_suite_and_a_suite_names_its_channel() {
    let suites: Vec<&str> = UpdateChannel::ALL.iter().map(|c| c.apt_suite()).collect();
    assert_eq!(suites, ["stable", "testing", "unstable"]);
    for c in UpdateChannel::ALL {
        assert_eq!(UpdateChannel::from_suite(c.apt_suite()), Some(c));
    }
    assert_eq!(UpdateChannel::from_suite("bookworm"), None);
}
