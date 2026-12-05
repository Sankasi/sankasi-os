//! BL2277: the Accessibility pane's Sticky, Slow and Bounce Keys switches write accessibility.json exactly as the fixtures the
//! compositor's input test reads (apps/settings/tests/fixtures/accessibility); switching one off writes the Off fixture.
use crate::pane_clicks::{click, open, redraw};
use crate::panels::hits::Act;

fn golden(name: &str) -> serde_json::Value {
    let p = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/accessibility").join(format!("{name}.json"));
    serde_json::from_str(&std::fs::read_to_string(p).unwrap()).unwrap()
}

/// Every key the fixture holds is in the file with the same value; the pane also writes the settings that arrived after the fixture
/// (zoom, cursor size, visual alerts, mono audio), which the compositor reads from the same file.
fn assert_keys(got: &serde_json::Value, want: &serde_json::Value, what: &str) {
    for (k, v) in want.as_object().expect("the fixture is an object") {
        assert_eq!(got.get(k), Some(v), "{what}: {k}");
    }
}

#[test]
fn bl2277_the_pane_writes_the_files_the_compositor_reads() {
    let dir = std::env::temp_dir().join(format!("bl2277-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    crate::tenv::set_var("XDG_CONFIG_HOME", dir.to_string_lossy().to_string());
    let file = dir.join("sankasi/accessibility.json");
    let on_disk = || serde_json::from_str::<serde_json::Value>(&std::fs::read_to_string(&file).unwrap()).unwrap();
    let mut s = open("Accessibility");
    for (which, name) in [("sticky", "sticky"), ("slow", "slow"), ("bounce", "bounce")] {
        redraw(&s);
        assert!(click(&mut s, &Act::AccessToggle(which)), "{which} has a switch");
        assert_keys(&on_disk(), &golden(name), &format!("{which} on"));
        redraw(&s);
        assert!(click(&mut s, &Act::AccessToggle(which)));
        assert_keys(&on_disk(), &golden("off"), &format!("{which} off again"));
    }
    let _ = std::fs::remove_dir_all(&dir);
}
