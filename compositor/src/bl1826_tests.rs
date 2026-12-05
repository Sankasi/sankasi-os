//! BL1826, the compositor side: Settings' desktop.json switch stops the seat recording, Clear empties everything but pinned
//! entries, and Pin sticks. The commands and the published list use the one file format Settings is built from.
use super::bl1553_wl_tests::fixture;
use super::seat_harness_tests::{focus, pump_for, pump_report, spawn_seat_client, SeatReport};
use crate::seat::clip_ctl::{self, Command};
use crate::seat::clip_history::poll_control;

fn texts(state: &crate::state::CompositorState) -> Vec<String> {
    state
        .clip_history
        .entries()
        .filter_map(|e| match &e.payload {
            crate::seat::clip_history::Payload::Text(t) => Some(t.clone()),
            _ => None,
        })
        .collect()
}

#[test]
fn bl1826_the_switch_stops_recording_clear_keeps_pins_and_the_list_is_published() {
    let run = tempfile::tempdir().unwrap();
    crate::tenv::set_var("XDG_RUNTIME_DIR", run.path());
    let (mut server, mut state) = fixture();
    let a = spawn_seat_client(&mut server, "org.example.clip-a");
    assert_eq!(pump_report(&mut server, &mut state, &a), SeatReport::Mapped);
    focus(&mut server, &mut state, &a);
    for t in ["one", "two", "three"] {
        a.copy_text(t);
        assert_eq!(pump_report(&mut server, &mut state, &a), SeatReport::Copied);
        pump_for(&mut server, &mut state, 150);
    }
    assert_eq!(texts(&state), ["three", "two", "one"]);

    // the compositor publishes what Settings lists
    poll_control(&mut state);
    let listed = clip_ctl::entries();
    assert_eq!(listed.iter().map(|e| e.label.as_str()).collect::<Vec<_>>(), ["three", "two", "one"]);
    assert!(listed.iter().all(|e| !e.pinned));

    // Settings pins "two", then clears
    let two = listed[1].id;
    clip_ctl::send(&Command::Pin { id: two, pinned: true }).unwrap();
    poll_control(&mut state);
    assert!(clip_ctl::entries().iter().find(|e| e.id == two).unwrap().pinned, "the pin shows in the published list");
    clip_ctl::send(&Command::Clear).unwrap();
    poll_control(&mut state);
    assert_eq!(texts(&state), ["two"], "Clear leaves only the pinned entry");
    assert_eq!(clip_ctl::entries().len(), 1);

    // the switch, as Settings writes it into desktop.json: the compositor stops recording
    let cfg: crate::config::platform_files::DesktopConfig = serde_json::from_str(r#"{"clipboard_history": false}"#).unwrap();
    assert!(!cfg.clipboard_history);
    state.clip_history.set_enabled(cfg.clipboard_history);
    pump_for(&mut server, &mut state, 30);
    a.copy_text("while off");
    assert_eq!(pump_report(&mut server, &mut state, &a), SeatReport::Copied);
    pump_for(&mut server, &mut state, 250);
    assert_eq!(texts(&state), ["two"], "off: the copy was not recorded");

    // and on again
    let cfg: crate::config::platform_files::DesktopConfig = serde_json::from_str(r#"{}"#).unwrap();
    assert!(cfg.clipboard_history, "default on");
    state.clip_history.set_enabled(cfg.clipboard_history);
    pump_for(&mut server, &mut state, 30);
    a.copy_text("back on");
    assert_eq!(pump_report(&mut server, &mut state, &a), SeatReport::Copied);
    pump_for(&mut server, &mut state, 250);
    assert_eq!(texts(&state), ["back on", "two"]);
    crate::tenv::remove_var("XDG_RUNTIME_DIR");
}
