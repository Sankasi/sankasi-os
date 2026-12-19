//! BL10032 (owner/volume-double-indicator, P0): the bottom-centre volume HUD is for the volume keys only. A change
//! the bar's own Sound menu or Control Centre slider makes must show no HUD — and the bar's watcher echo of that
//! same change (untagged, a moment later, through PipeWire) must show none either.

use super::*;

fn state() -> CompositorState {
    let mut s = CompositorState::new(crate::state::OutputConfig { physical_size: (1280, 800), scale: 1.0, ..Default::default() });
    s.level_started -= LOGIN;
    s
}

/// Drag the Sound menu's slider from 0.60 to 0.64: the bar sends `level volume 64 on menu`; the HUD stays down.
#[test]
fn the_menu_slider_shows_no_hud_and_its_watcher_echo_neither() {
    let mut s = state();
    s.show_level_from_menu(Level::Volume { percent: 64, muted: false });
    assert!(!s.level_osd_shown(), "a slider change raises no HUD");
    // a moment later the bar's watcher reports the same change untagged (the PipeWire echo)
    s.show_level_change(Level::Volume { percent: 64, muted: false });
    assert!(!s.level_osd_shown(), "the echo of the slider's own change raises no HUD");
    // muting from the slider likewise shows nothing
    s.show_level_from_menu(Level::Volume { percent: 64, muted: true });
    assert!(!s.level_osd_shown());
}

/// The keys keep their HUD: one press, one display; a slider change right after takes it down and shows nothing.
#[test]
fn a_volume_key_still_shows_one_hud() {
    let mut s = state();
    s.show_level_for_key(Level::Volume { percent: 40, muted: false });
    assert_eq!(s.volume_osd.as_ref().map(|o| o.volume), Some(40), "the key shows the HUD");
    s.show_level_from_menu(Level::Volume { percent: 45, muted: false });
    assert!(!s.level_osd_shown(), "the slider takes the HUD down and shows nothing of its own");
    s.show_level_for_key(Level::Volume { percent: 50, muted: false });
    assert_eq!(s.volume_osd.as_ref().map(|o| o.volume), Some(50), "the next key shows it again");
}

/// The socket's source tag: a trailing `menu` marks the bar's own slider, anything else is refused or untagged.
#[test]
fn the_socket_tags_the_bar_slider_source() {
    let v = |percent, muted| Level::Volume { percent, muted };
    assert_eq!(parse_source("level volume 64 on\n"), Some((v(64, false), false)));
    assert_eq!(parse_source("level volume 0 muted\n"), Some((v(0, true), false)));
    assert_eq!(parse_source("level volume 64 on menu\n"), Some((v(64, false), true)));
    assert_eq!(parse_source("level volume 64 muted menu\n"), Some((v(64, true), true)));
    assert_eq!(parse_source("level volume 64 on keys\n"), None, "only `menu` is a source");
    assert_eq!(parse_source("level volume 64 on menu menu\n"), None);
    assert_eq!(parse_source("level volume 101 on\n"), None);
    // the strict parser keeps its shape: the tagged form is not a plain level message
    assert_eq!(parse("level volume 64 on menu\n"), None);
    assert_eq!(parse("level volume 64 on\n"), Some(v(64, false)));
}

/// The whole path: `tell_menu` / `tell` queue, `apply` drives the state (the main loop's route).
#[test]
fn tell_menu_and_apply_drive_the_state() {
    let mut s = state();
    // one queued change from a key's echo path is shown (nothing else queues in a test run)
    tell(Level::Volume { percent: 30, muted: false });
    apply(&mut s);
    assert!(s.level_osd_shown(), "an untagged change from elsewhere raises the HUD");
    s.volume_osd = None;
    tell_menu(Level::Volume { percent: 70, muted: false });
    apply(&mut s);
    assert!(!s.level_osd_shown(), "a tagged slider change raises no HUD");
    tell(Level::Volume { percent: 70, muted: false });
    apply(&mut s);
    assert!(!s.level_osd_shown(), "the watcher's echo of it raises no HUD either");
    tell(Level::Volume { percent: 80, muted: false });
    apply(&mut s);
    assert!(s.level_osd_shown(), "a further change from elsewhere still raises it");
}