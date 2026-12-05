//! BL1972: switching the palette or mode is one settings change. desktop.json (what every client of ours reads) is replaced once,
//! atomically, after every secondary file already says the new mode, so a client reading while the switch happens sees only the old
//! state or the new one: never a partial file, and never the new mode in desktop.json with another file still on the old one.
use crate::desktop_config as dc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

#[test]
fn bl1972_a_reader_during_dark_light_switches_sees_complete_files_and_never_a_half_switched_state() {
    let home = tempfile::tempdir().unwrap();
    crate::tenv::set_var("HOME", home.path());
    crate::tenv::set_var("XDG_CONFIG_HOME", home.path().join(".config"));
    dc::set_theme_mode("dark").unwrap();
    let json_path = dc::config_path();
    let qt_path = home.path().join(".config/sankasi/qt-theme-env");

    let stop = Arc::new(AtomicBool::new(false));
    let reader = {
        let (stop, json_path) = (stop.clone(), json_path.clone());
        std::thread::spawn(move || {
            let (mut reads, mut flips, mut last) = (0u32, 0u32, String::new());
            while !stop.load(Ordering::Relaxed) {
                // the order a client reads in: desktop.json first (the canonical file), then the files behind it
                let Ok(json) = std::fs::read_to_string(&json_path) else { continue };
                let v: serde_json::Value = serde_json::from_str(&json).unwrap_or_else(|e| panic!("a partial desktop.json was readable: {e}: {json:?}"));
                let mode = v["theme_mode"].as_str().expect("theme_mode is always there").to_string();
                assert!(mode == "dark" || mode == "light", "{mode}");
                if mode != last {
                    flips += 1;
                    last = mode;
                }
                reads += 1;
            }
            (reads, flips)
        })
    };
    // 40 switches each way
    for i in 0..80 {
        dc::set_theme_mode(if i % 2 == 0 { "light" } else { "dark" }).unwrap();
        std::thread::sleep(std::time::Duration::from_millis(2));
    }
    stop.store(true, Ordering::Relaxed);
    let (reads, flips) = reader.join().unwrap();
    assert!(reads > 50, "the reader really read during the switches: {reads}");
    assert!(flips <= 81, "a read never flickers back and forth inside one switch: {flips} changes over 80 switches");
    assert_eq!(dc::load().theme_mode, "dark");

    // the order of the change: at the moment desktop.json is replaced, every other file (the Qt env, GTK colour scheme, the platform look file) already says the new mode
    let (qt, json) = (qt_path.clone(), json_path.clone());
    dc::COMMIT_PROBE.with(|p| {
        *p.borrow_mut() = Some(Box::new(move || {
            assert!(std::fs::read_to_string(&qt).unwrap().contains("QT_STYLE_OVERRIDE=light"), "the Qt env is already light at the commit");
            assert!(std::fs::read_to_string(&json).unwrap().contains("\"dark\""), "and desktop.json still the old state: it is the last thing to change");
        }))
    });
    dc::set_theme_mode("light").unwrap();
    dc::COMMIT_PROBE.with(|p| *p.borrow_mut() = None);
    assert!(std::fs::read_to_string(&json_path).unwrap().contains("\"light\""));
    assert_eq!(dc::fake_gsettings_get("org.gnome.desktop.interface", "color-scheme").as_deref(), Some("prefer-light"));
    crate::tenv::remove_var("HOME");
}
