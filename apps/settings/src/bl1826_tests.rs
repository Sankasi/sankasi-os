//! BL1826: the Clipboard history group of Privacy & Security, driven through the real pane: the switch writes desktop.json,
//! Clear history and a per-entry Pin send commands to the compositor (the file format both sides build from one source).
use crate::clipboard_ctl::{self as ctl, Command, SnapshotEntry};
use crate::pane_clicks::{click, open, redraw};
use crate::panels::hits::{self, Act};

fn entry(id: u64, label: &str, pinned: bool) -> SnapshotEntry {
    SnapshotEntry { id, label: label.into(), pinned, image: false }
}

#[test]
fn bl1826_the_switch_clear_and_pin_controls_do_what_they_say() {
    let run = tempfile::tempdir().unwrap();
    crate::tenv::set_var("XDG_RUNTIME_DIR", run.path());
    // what the compositor published: a newer entry, and an older one that is already pinned
    ctl::publish(&[entry(2, "second copy", false), entry(1, "first copy", true)]).unwrap();

    let mut s = open("Privacy & Security");
    for act in [Act::ClipboardHistory, Act::ClipboardClear, Act::ClipboardPin(1), Act::ClipboardPin(2)] {
        assert!(hits::centre_of(&act).is_some(), "the pane registers {act:?}");
    }
    assert_ne!(hits::centre_of(&Act::ClipboardPin(1)), hits::centre_of(&Act::ClipboardPin(2)), "one row per entry");

    // the switch: default on, each click flips desktop.json
    assert!(crate::desktop_config::load().clipboard_history, "default on");
    assert!(click(&mut s, &Act::ClipboardHistory));
    assert!(!crate::desktop_config::load().clipboard_history, "off");
    redraw(&s);
    assert!(click(&mut s, &Act::ClipboardHistory));
    assert!(crate::desktop_config::load().clipboard_history, "on again");
    assert!(ctl::take_commands().is_empty(), "the switch sends no command");

    // Clear history
    redraw(&s);
    assert!(click(&mut s, &Act::ClipboardClear));
    assert_eq!(ctl::take_commands(), vec![Command::Clear]);
    assert!(ctl::take_commands().is_empty(), "commands are taken once");

    // Pin: a click pins an unpinned entry and unpins a pinned one
    redraw(&s);
    assert!(click(&mut s, &Act::ClipboardPin(2)));
    assert!(click(&mut s, &Act::ClipboardPin(1)));
    assert_eq!(ctl::take_commands(), vec![Command::Pin { id: 2, pinned: true }, Command::Pin { id: 1, pinned: false }]);
    crate::tenv::remove_var("XDG_RUNTIME_DIR");
}

#[test]
fn bl1826_with_nothing_published_the_group_still_has_its_switch_and_clear() {
    let run = tempfile::tempdir().unwrap();
    crate::tenv::set_var("XDG_RUNTIME_DIR", run.path());
    let s = open("Privacy & Security");
    let _ = &s;
    assert!(hits::centre_of(&Act::ClipboardHistory).is_some() && hits::centre_of(&Act::ClipboardClear).is_some());
    assert!(hits::all().iter().all(|h| !matches!(h.act, Act::ClipboardPin(_))), "no entries, no pins");
    crate::tenv::remove_var("XDG_RUNTIME_DIR");
}
