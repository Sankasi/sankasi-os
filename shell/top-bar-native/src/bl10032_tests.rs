//! BL10032 (owner/volume-double-indicator, P0): the bar's own slider (Sound menu, Control Centre) reports its change to
//! the compositor tagged `menu` — the bottom HUD stays down — and notes it as seen, so the watcher's next read sends no
//! untagged echo of it (which the compositor would otherwise show as a second indicator).

/// The slider's change goes out tagged, and the watcher's read of the same level sends nothing.
#[test]
fn bl10032_the_slider_reports_tagged_and_the_echo_is_silenced() {
    let mut seen = None;
    // drag the Sound menu's slider from 60 to 64
    assert_eq!(crate::dbus::menu_level_message(&mut seen, (64, false)), "level volume 64 on menu\n");
    // the watcher's next read reports the same level: no echo
    assert_eq!(crate::dbus::level_message(&mut seen, (64, false)), None);
    // a genuine later change is still reported, untagged (the HUD shows it)
    assert_eq!(crate::dbus::level_message(&mut seen, (65, false)).as_deref(), Some("level volume 65 on\n"));
    // muting from the slider is tagged likewise
    assert_eq!(crate::dbus::menu_level_message(&mut seen, (65, true)), "level volume 65 muted menu\n");
    assert_eq!(crate::dbus::level_message(&mut seen, (65, true)), None);
}

/// The watcher and the slider paths share one seen, so after a slider change the watcher's read is silent.
#[test]
fn bl10032_the_watcher_and_the_slider_share_one_seen() {
    let mut seen = crate::dbus::SEEN_VOLUME.lock().unwrap_or_else(|e| e.into_inner());
    crate::dbus::menu_level_message(&mut seen, (100, false));
    assert_eq!(crate::dbus::level_message(&mut seen, (100, false)), None, "the watcher's echo of the slider's own change is not sent");
    *seen = None; // leave the shared seen clean for the next run
}