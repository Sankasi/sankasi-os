//! BL2278: what the Mouse and Touchpad pane writes for speed, natural scrolling and tap-to-click (the fixtures the compositor's input
//! test turns into libinput settings, compositor/src/input/mod.rs bl2278).
use crate::desktop_config as dc;

fn golden(name: &str) -> serde_json::Value {
    let p = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/mouse").join(format!("{name}.json"));
    serde_json::from_str(&std::fs::read_to_string(p).unwrap()).unwrap()
}

#[test]
fn bl2278_the_pane_writes_the_pointer_values_the_compositor_reads_and_they_persist() {
    let dir = std::env::temp_dir().join(format!("bl2278-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    crate::tenv::set_var("XDG_CONFIG_HOME", dir.to_string_lossy().to_string());
    let subset = || {
        let all: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(dir.join("sankasi/desktop.json")).unwrap()).unwrap();
        serde_json::json!({"pointer_speed": all["pointer_speed"], "natural_scroll": all["natural_scroll"], "tap_to_click": all["tap_to_click"]})
    };
    dc::set_pointer_speed(0.8).unwrap();
    dc::set_natural_scroll(true).unwrap();
    dc::set_tap_to_click(false).unwrap();
    assert_eq!(subset(), golden("changed"));
    // a restart: the values are read back from the file
    let again = dc::load();
    assert_eq!((again.pointer_speed, again.natural_scroll, again.tap_to_click), (0.8, true, false));
    dc::set_pointer_speed(0.4).unwrap();
    dc::set_natural_scroll(false).unwrap();
    dc::set_tap_to_click(true).unwrap();
    assert_eq!(subset(), golden("defaults"));
    let _ = std::fs::remove_dir_all(&dir);
}
