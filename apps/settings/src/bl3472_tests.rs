//! BL3472: a pane's reset puts that pane's settings at their documented defaults, atomically, persistently, and touches nothing else.
use super::*;
use crate::bl3337_defaults_reset::ConfirmState;
use crate::desktop_config;
use crate::sound::{self, FakePipeWire};

fn isolated() -> tempfile::TempDir {
    let d = tempfile::tempdir().unwrap();
    crate::tenv::set_var("HOME", d.path());
    crate::tenv::set_var("XDG_CONFIG_HOME", d.path().join("config"));
    reset_flow_for_test();
    d
}

#[test]
fn bl3472_resetting_mouse_and_touchpad_restores_its_defaults_and_persists_and_touches_no_other_pane() {
    let _d = isolated();
    desktop_config::update(|c| {
        c.pointer_speed = 1.7;
        c.natural_scroll = true;
        c.tap_to_click = false;
        c.display_scale = 2.0; // another pane's
        c.reduce_motion = true; // another pane's
        c.increased_contrast = true; // another pane's
    })
    .unwrap();
    let listed = pending("Mouse & Touchpad");
    assert_eq!(listed.iter().map(|c| c.label).collect::<Vec<_>>(), ["Pointer speed", "Natural scrolling", "Tap to click"], "the dialog lists the three that are not at their default");
    let undo = reset("Mouse & Touchpad").unwrap();
    assert_eq!(undo.changed.len(), 3);
    let after = desktop_config::load(); // read back from the file: what a reboot would see
    let d = DesktopConfig::default();
    assert_eq!((after.pointer_speed, after.natural_scroll, after.tap_to_click), (d.pointer_speed, d.natural_scroll, d.tap_to_click));
    assert!(after.increased_contrast, "the Accessibility pane's settings are unchanged");
    assert!(after.reduce_motion, "so is the Accessibility pane's");
    assert!(pending("Mouse & Touchpad").is_empty(), "nothing left to reset");
}

#[test]
fn bl3472_resetting_sound_restores_the_volume_the_mute_and_the_microphone() {
    let _d = isolated();
    sound::install_fake(FakePipeWire::new());
    sound::set_volume(85).unwrap();
    sound::set_input_volume(20).unwrap();
    sound::toggle_mute().unwrap();
    assert!(sound::get_state().muted);
    desktop_config::update(|c| c.increased_contrast = true).unwrap();
    let listed = pending("Sound");
    assert_eq!(listed.len(), 3, "{listed:?}");
    reset("Sound").unwrap();
    let s = sound::get_state();
    assert_eq!((s.volume_percent, s.muted, s.input_level), (SOUND_DEFAULT_VOLUME, false, SOUND_DEFAULT_INPUT_VOLUME));
    assert!(desktop_config::load().increased_contrast, "Accessibility is unchanged by Sound's reset");
    sound::remove_fake();
}

#[test]
fn bl3472_the_confirmation_lists_asks_first_and_cancel_changes_nothing() {
    let _d = isolated();
    desktop_config::update(|c| {
        c.pointer_speed = 1.4;
        c.double_click_delay_ms = 700;
    })
    .unwrap();
    request("Mouse & Touchpad").unwrap();
    let (pane, state, listed) = dialog().unwrap();
    assert_eq!((pane.as_str(), listed.len()), ("Mouse & Touchpad", 2));
    assert_eq!(state, ConfirmState::Opening { elapsed_ms: 0 }, "the dialog starts its 360 ms (slow) entry");
    assert!(tick(100) && tick(200) && !tick(100), "360 ms later it is open");
    assert_eq!(dialog().unwrap().1, ConfirmState::Open);
    assert_eq!(desktop_config::load().pointer_speed, 1.4, "asking changed nothing");
    cancel();
    assert!(dialog().is_none());
    assert_eq!(desktop_config::load().pointer_speed, 1.4, "cancel: no change applied");
    assert_eq!(confirm(), Err("Nothing to confirm".to_string()));
}

#[test]
fn bl3472_confirming_resets_and_the_undo_puts_the_pane_back_for_30_seconds() {
    let _d = isolated();
    desktop_config::update(|c| {
        c.keyboard_repeat_delay = 700;
        c.keyboard_repeat_rate = 9;
    })
    .unwrap();
    request("Keyboard").unwrap();
    let said = confirm().unwrap();
    assert_eq!(said, "2 settings reset. Undo available.");
    assert_eq!(desktop_config::load().keyboard_repeat_delay, DesktopConfig::default().keyboard_repeat_delay);
    assert_eq!(toast().map(|t| t.1), Some(true), "Undo is on offer");
    // a change made to another pane meanwhile survives the undo
    desktop_config::update(|c| c.increased_contrast = true).unwrap();
    undo_last().unwrap();
    let c = desktop_config::load();
    assert_eq!((c.keyboard_repeat_delay, c.keyboard_repeat_rate), (700, 9), "the pane is back as it was");
    assert!(c.increased_contrast, "the other pane's later change is kept");
    assert_eq!(undo_last(), Err("Nothing to undo".to_string()));
    // the window closes after 30 s
    request("Keyboard").unwrap();
    confirm().unwrap();
    tick(29_000);
    assert!(toast().is_some());
    tick(1_500);
    assert!(toast().is_none(), "the 30 s window is over");
    assert_eq!(undo_last(), Err("Nothing to undo".to_string()));
}

#[test]
fn bl3472_a_pane_without_settings_has_no_reset_and_every_registered_pane_names_real_fields() {
    let _d = isolated();
    assert!(!has_reset("About") && !has_reset("Storage"));
    assert!(request("About").is_err());
    for pane in ["Sound", "Display", "Mouse & Touchpad", "Keyboard", "Accessibility", "Power", "Appearance", "Notifications", "Privacy & Security"] {
        assert!(has_reset(pane), "{pane}");
        assert!(crate::state::PANELS.iter().any(|p| p.label() == pane), "{pane} is a pane");
        // resetting a pane already at its defaults is a no-op that succeeds
        sound::install_fake(FakePipeWire::new());
        let u = reset(pane).unwrap();
        sound::remove_fake();
        let _ = u;
        assert!(pending_without_sound(pane).is_empty(), "{pane}: nothing left after a reset");
    }
}

/// `pending` without Sound's live values (the fake is gone): only the file's settings.
fn pending_without_sound(pane: &str) -> Vec<Changed> {
    pending(pane).into_iter().filter(|c| !c.key.starts_with("sound.")).collect()
}
