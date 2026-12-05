//! BL3144: grid overlay preference persists in camera.json and restores instantly on reopen.

use std::path::PathBuf;

/// Helper: create a temporary XDG_CONFIG_HOME so tests don't touch the real one.
fn with_temp_config(f: impl FnOnce(&std::path::Path)) {
    let _guard = crate::app::ENV_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let dir = tempfile::tempdir().unwrap();
    let prev = std::env::var_os("XDG_CONFIG_HOME");
    std::env::set_var("XDG_CONFIG_HOME", dir.path());
    f(dir.path());
    match prev {
        Some(v) => std::env::set_var("XDG_CONFIG_HOME", v),
        None => std::env::remove_var("XDG_CONFIG_HOME"),
    }
}

#[test]
fn bl3144_grid_overlay_defaults_to_off() {
    with_temp_config(|_| {
        assert!(!crate::app::grid_overlay_enabled(),
            "BL3144: grid overlay must default to off when no config exists");
    });
}

#[test]
fn bl3144_set_grid_overlay_persists_true() {
    with_temp_config(|_| {
        crate::app::set_grid_overlay(true);
        assert!(crate::app::grid_overlay_enabled(),
            "BL3144: set_grid_overlay(true) must persist and be readable");
    });
}

#[test]
fn bl3144_set_grid_overlay_persists_false_after_true() {
    with_temp_config(|_| {
        crate::app::set_grid_overlay(true);
        crate::app::set_grid_overlay(false);
        assert!(!crate::app::grid_overlay_enabled(),
            "BL3144: toggling grid off after on must persist false");
    });
}

#[test]
fn bl3144_camera_ui_restores_grid_state_from_config() {
    with_temp_config(|_| {
        crate::app::set_grid_overlay(true);
        let ui = crate::ui::CameraUi::new(PathBuf::from("/tmp/pics"), PathBuf::from("/tmp/vids"));
        assert!(ui.show_grid,
            "BL3144: CameraUi::new must restore show_grid=true from camera.json");
    });
}

#[test]
fn bl3144_camera_ui_defaults_grid_off_when_no_config() {
    with_temp_config(|_| {
        let ui = crate::ui::CameraUi::new(PathBuf::from("/tmp/pics"), PathBuf::from("/tmp/vids"));
        assert!(!ui.show_grid,
            "BL3144: CameraUi::new must default show_grid=false when no config exists");
    });
}

#[test]
fn bl3144_grid_toggle_action_flips_state_and_persists() {
    with_temp_config(|_| {
        let mut ui = crate::ui::CameraUi::new(PathBuf::from("/tmp/pics"), PathBuf::from("/tmp/vids"));
        assert!(!ui.show_grid);
        ui.act("grid");
        assert!(ui.show_grid, "BL3144: act(\"grid\") must toggle show_grid on");
        assert!(crate::app::grid_overlay_enabled(),
            "BL3144: act(\"grid\") must persist the new state to camera.json");
        ui.act("grid");
        assert!(!ui.show_grid, "BL3144: second act(\"grid\") must toggle show_grid off");
        assert!(!crate::app::grid_overlay_enabled(),
            "BL3144: toggling off must persist false to camera.json");
    });
}

#[test]
fn bl3144_grid_key_shortcut_g_toggles_grid() {
    with_temp_config(|_| {
        let mut ui = crate::ui::CameraUi::new(PathBuf::from("/tmp/pics"), PathBuf::from("/tmp/vids"));
        // evdev 34 = G key
        assert!(ui.key(34, false), "BL3144: G key must be handled");
        assert!(ui.show_grid, "BL3144: G key must toggle grid on");
    });
}
