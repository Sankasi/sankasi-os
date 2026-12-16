//! BL9946: the level display's triggers and timing (its picture: shell/osd.rs and gpu/tests/bl9946.rs).
use super::*;
use std::collections::VecDeque;

fn state() -> CompositorState {
    let mut s = CompositorState::new(crate::state::OutputConfig { physical_size: (1280, 800), scale: 1.0, ..Default::default() });
    s.level_started -= LOGIN;
    s
}

/// The owner (PC5): the display blinked. A report of the level already known shows nothing, however late and however often.
#[test]
fn only_a_new_value_shows_and_a_repeated_one_neither_shows_nor_keeps_it_up() {
    let mut s = state();
    let v = |percent| Level::Volume { percent, muted: false };
    s.show_level_for_key(v(35));
    s.level_key_at = Some(Instant::now() - ECHO);
    let at = s.volume_osd.as_ref().unwrap().at;
    s.show_level_change(v(35));
    assert_eq!(s.volume_osd.as_ref().unwrap().at, at, "the key's own change, reported late, does not extend it");
    s.volume_osd.as_mut().unwrap().at -= Duration::from_millis(1500);
    for _ in 0..5 {
        s.show_level_change(v(35));
        assert!(!s.level_osd_shown(), "it does not come back by itself");
    }
    s.show_level_change(Level::Volume { percent: 35, muted: true });
    assert!(s.level_osd_shown(), "muting is a change");
    s.show_level_change(Level::Brightness { percent: 35 });
    assert!(s.brightness_osd.is_some(), "each source has its own level");
}

#[test]
fn what_login_restores_is_not_shown() {
    let mut s = state();
    s.level_started = Instant::now();
    s.show_level_change(Level::Volume { percent: 65, muted: false });
    s.show_level_change(Level::Brightness { percent: 40 });
    assert!(!s.level_osd_shown());
    s.level_started -= LOGIN;
    s.show_level_change(Level::Volume { percent: 65, muted: false });
    assert!(!s.level_osd_shown(), "the restored level again is no change");
    s.show_level_change(Level::Volume { percent: 60, muted: false });
    assert!(s.level_osd_shown());
    s.level_started = Instant::now();
    s.show_level_for_key(Level::Volume { percent: 65, muted: false });
    assert_eq!(s.volume_osd.as_ref().map(|o| o.volume), Some(65), "a key always shows it");
}

/// One fade in, one fade out: a change while it is up, or fading out, or while the HUD pill is in its place, never makes it dimmer.
#[test]
fn a_change_never_dims_what_is_up() {
    let mut s = state();
    let v = |percent| Level::Volume { percent, muted: false };
    for shown_for in [60, 400, 1440] {
        s.show_level_for_key(v(35));
        s.volume_osd.as_mut().unwrap().at = Instant::now() - Duration::from_millis(shown_for);
        let before = s.level_opacity();
        s.show_level_for_key(v(40));
        assert!(before > 0.3 && s.level_opacity() >= before - 0.01, "{shown_for} ms: {before} then {}", s.level_opacity());
        assert!(s.level_opacity() <= before + 0.3, "{shown_for} ms: it goes on from there, without a jump");
        assert!(s.level_osd_wake_in().unwrap() > 1100, "its time starts again");
    }
    s.volume_osd.as_mut().unwrap().at = Instant::now() - Duration::from_millis(400);
    s.show_hud(HudKind::Microphone(false));
    assert!(s.hud_osd.as_ref().unwrap().look(false).unwrap().0 >= 0.99);
    s.show_level_for_key(v(45));
    assert!(s.level_opacity() >= 0.99);
}

#[test]
fn a_change_made_elsewhere_shows_and_a_keys_echo_does_not() {
    let mut s = state();
    s.show_level_change(Level::Brightness { percent: 40 });
    assert_eq!(s.brightness_osd.as_ref().map(|o| o.brightness), Some(40), "brightnessctl or a slider");
    s.show_level_change(Level::Volume { percent: 30, muted: false });
    assert!(s.brightness_osd.is_none(), "one display at a time");
    s.show_level_for_key(Level::Volume { percent: 35, muted: false });
    s.show_level_change(Level::Volume { percent: 30, muted: false });
    assert_eq!(s.volume_osd.as_ref().map(|o| o.volume), Some(35), "a late report of the volume before the key");
    s.level_key_at = Some(Instant::now() - ECHO);
    s.show_level_change(Level::Volume { percent: 60, muted: true });
    assert_eq!(s.volume_osd.as_ref().map(|o| (o.volume, o.muted)), Some((60, true)));
}

#[test]
fn the_hud_pill_and_the_level_display_take_turns() {
    let mut s = state();
    s.show_level_for_key(Level::Volume { percent: 35, muted: false });
    s.show_hud(HudKind::Microphone(false));
    assert!(s.volume_osd.is_none() && s.hud_osd.is_some());
    s.show_level_for_key(Level::Brightness { percent: 35 });
    assert!(s.hud_osd.is_none() && s.brightness_osd.is_some());
}

#[test]
fn it_asks_for_a_frame_when_it_comes_changes_and_goes_and_stays_a_second_and_a_half() {
    let mut s = state();
    assert!(!s.level_osd_frame_due());
    assert_eq!(s.level_osd_wake_in(), None);
    s.show_level_for_key(Level::Brightness { percent: 35 });
    assert!(s.level_osd_frame_due(), "it comes");
    assert!(!s.level_osd_frame_due(), "asked once");
    let wake = s.level_osd_wake_in().unwrap();
    assert!((1200..=1380).contains(&wake), "the loop wakes for the fade: {wake}");
    s.brightness_osd.as_mut().unwrap().at -= Duration::from_millis(400);
    s.show_level_for_key(Level::Brightness { percent: 40 });
    assert!(s.level_osd_frame_due(), "it changes");
    assert!(s.brightness_osd.as_ref().unwrap().at.elapsed().as_millis() >= OSD_FADE_MS, "a held key does not fade it in again");
    s.brightness_osd.as_mut().unwrap().at -= Duration::from_millis(1500);
    assert!(!s.level_osd_shown());
    assert!(s.level_osd_frame_due(), "it goes");
    assert!(!s.level_osd_frame_due());
    assert_eq!(s.level_osd_wake_in(), None);
}

#[test]
fn the_watch_tells_each_new_level_and_not_the_one_it_starts_at() {
    let mut reads = VecDeque::from([Some(40), Some(40), Some(45), None, Some(45), Some(10)]);
    let mut told = Vec::new();
    let mut waits = 5;
    follow(|| reads.pop_front().unwrap(), || { waits -= 1; waits >= 0 }, |p| told.push(p));
    assert_eq!(told, [45, 10]);

    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("brightness"), "26214\n").unwrap();
    assert_eq!(read_percent(dir.path()), None);
    std::fs::write(dir.path().join("max_brightness"), "65535\n").unwrap();
    assert_eq!(read_percent(dir.path()), Some(40));
}

#[test]
fn the_bars_line_is_read_strictly() {
    assert_eq!(parse("level volume 45 on\n"), Some(Level::Volume { percent: 45, muted: false }));
    assert_eq!(parse("level volume 0 muted\n"), Some(Level::Volume { percent: 0, muted: true }));
    for bad in ["level volume 101 on", "level volume -1 on", "level volume 45", "level volume 45 on on", "level brightness 45 on", "level volume 45 off"] {
        assert_eq!(parse(bad), None, "{bad}");
    }
}

/// The owner's switch: "Use F1, F2, etc. as standard function keys" written to desktop.json reaches the running session.
#[test]
#[serial_test::serial]
fn fn_keys_standard_in_desktop_json_applies_to_the_running_session() {
    let home = tempfile::tempdir().unwrap();
    let _restore = crate::test_env::RestoreEnv::new("HOME");
    std::env::set_var("HOME", home.path());
    let file = home.path().join(".config/sankasi/desktop.json");
    std::fs::create_dir_all(file.parent().unwrap()).unwrap();
    std::fs::write(&file, r#"{"fn_keys_standard": true}"#).unwrap();
    let mut live = crate::config::platform_files::LiveDesktop::new();
    let mut s = state();
    s.desktop_config.fn_keys_standard = true;
    std::fs::write(&file, r#"{"fn_keys_standard": false}"#).unwrap();
    std::thread::sleep(Duration::from_millis(1050));
    let cfg = live.poll();
    s.apply_live_desktop(&cfg.expect("the changed file is seen within a second"));
    assert!(!s.desktop_config.fn_keys_standard);
}
