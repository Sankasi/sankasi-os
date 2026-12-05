//! BL2986: the desktop's toasts are live regions in the compositor's accessibility tree (`sankasi-compositor.json`, where the AT-SPI
//! provider reads it): through the real HUD, arrangement and hot-plug paths, one node at a time, an error as an alert, gone when dismissed.
#![cfg(feature = "wayland")]
use sankasi_compositor::{
    backend::{self, HotplugEvent},
    live_regions, output_hotplug,
    state::{CompositorState, HudKind, LockKey, OutputConfig, TrackToast},
    wayland_socket::WaylandSocket,
};
use std::sync::Mutex;
use std::time::Duration;

static SERIAL: Mutex<()> = Mutex::new(());

struct Dir(std::path::PathBuf, Option<std::ffi::OsString>);
impl Dir {
    fn new() -> Dir {
        let d = std::env::temp_dir().join(format!("bl2986-it-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        let old = std::env::var_os("SANKASI_A11Y_DIR");
        std::env::set_var("SANKASI_A11Y_DIR", &d);
        // nothing left over from another test of this process
        for _ in 0..10 {
            live_regions::dismiss();
        }
        Dir(d, old)
    }
    fn nodes(&self) -> Vec<(String, String)> {
        let text = std::fs::read_to_string(self.0.join("sankasi-compositor.json")).unwrap_or_default();
        let v: serde_json::Value = serde_json::from_str(&text).unwrap_or(serde_json::Value::Null);
        v["children"].as_array().map(|a| a.iter().map(|n| (n["role_name"].as_str().unwrap_or("").to_string(), n["name"].as_str().unwrap_or("").to_string())).collect()).unwrap_or_default()
    }
}
impl Drop for Dir {
    fn drop(&mut self) {
        match &self.1 {
            Some(v) => std::env::set_var("SANKASI_A11Y_DIR", v),
            None => std::env::remove_var("SANKASI_A11Y_DIR"),
        }
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn state() -> CompositorState {
    CompositorState::new(OutputConfig { name: "eDP-1".into(), physical_size: (1280, 800), scale: 1., ..Default::default() })
}

#[test]
fn bl2986_the_media_key_toast_is_a_status_live_region_and_the_next_toast_waits_its_turn() {
    let _s = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
    let dir = Dir::new();
    let mut s = state();
    s.show_hud(HudKind::Track(TrackToast { title: "Blue in Green".into(), artist: "Miles Davis".into(), cover: None }));
    assert_eq!(dir.nodes(), [("status bar".to_string(), "Now playing: Blue in Green, Miles Davis".to_string())], "announced when it appears");
    // Caps Lock pressed meanwhile: queued, not stacked
    s.show_hud(HudKind::Lock { key: LockKey::Caps, on: true });
    assert_eq!(dir.nodes().len(), 1, "one live region at a time");
    assert_eq!(dir.nodes()[0].1, "Now playing: Blue in Green, Miles Davis");
    // when the media-key toast's 2 s are over, the second is announced
    std::thread::sleep(Duration::from_millis(2100));
    live_regions::tick();
    assert_eq!(dir.nodes(), [("status bar".to_string(), "Caps Lock on".to_string())]);
    // and when that one's time is up, nothing is left
    std::thread::sleep(Duration::from_millis(1500));
    live_regions::tick();
    assert!(dir.nodes().is_empty(), "the node is gone with the toast");
}

#[test]
fn bl2986_an_error_is_an_alert_read_at_once_and_dismissal_removes_the_node() {
    let _s = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
    let dir = Dir::new();
    let mut s = state();
    s.show_hud(HudKind::Layout("English (US)".into()));
    assert_eq!(dir.nodes()[0], ("status bar".to_string(), "Keyboard layout English (US)".to_string()));
    s.show_hud(HudKind::Lock { key: LockKey::Num, on: false });
    live_regions::announce_error("Graphics acceleration unavailable", 5000);
    assert_eq!(dir.nodes(), [("alert".to_string(), "Graphics acceleration unavailable".to_string())], "an error does not wait");
    live_regions::dismiss();
    // the information toast that was waiting behind it comes back after the dismissal
    assert_eq!(dir.nodes(), [("status bar".to_string(), "Num Lock off".to_string())]);
    live_regions::dismiss();
    assert!(dir.nodes().is_empty());
}

#[test]
fn bl2986_a_hot_plugged_display_is_announced_with_its_keep_or_revert_choice_and_keeping_dismisses_it() {
    let _s = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
    std::env::set_var("SANKASI_NO_XWAYLAND", "1");
    std::env::set_var("SANKASI_HEADLESS_COMPOSE", "1");
    std::env::set_var("SANKASI_GPU", "0");
    let dir = Dir::new();
    let mut state = state();
    let mut backend = backend::init_headless(&mut state).unwrap();
    backend.present_frame(&mut state).unwrap();
    let mut socket = WaylandSocket::bind_headless();
    output_hotplug::apply(&mut state, &mut socket, &mut backend, HotplugEvent::Added { name: "HDMI-A-1".into(), size: (1280, 720), refresh_hz: 60, scale: 1.0 }).unwrap();
    assert_eq!(dir.nodes(), [("status bar".to_string(), "Display HDMI-A-1 connected. Keep changes or revert.".to_string())]);
    assert!(state.arrangement.keep());
    assert!(dir.nodes().is_empty(), "Keep Changes dismisses the toast and its live region");
}
