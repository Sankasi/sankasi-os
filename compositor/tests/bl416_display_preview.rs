#![cfg(feature = "wayland")]
use sankasi_compositor::{
    backend,
    config::platform_files::DisplaySettingsSnapshot,
    output_management::{self, PendingApply},
    state::{CompositorState, OutputConfig},
    wayland_socket::WaylandSocket,
};
use std::time::{Duration, Instant};

#[test]
fn bl416_two_output_mode_scale_refresh_preview_reverts_at_fifteen_seconds_and_keeps_explicit_confirmation(
) {
    let runtime = tempfile::tempdir().unwrap();
    let saved: Vec<_> = [
        "HOME",
        "XDG_RUNTIME_DIR",
        "XDG_CONFIG_HOME",
        "SANKASI_NO_XWAYLAND",
    ]
    .into_iter()
    .map(|key| (key, sankasi_env::var_os(key)))
    .collect();
    struct Reset(Vec<(&'static str, Option<std::ffi::OsString>)>);
    impl Drop for Reset {
        fn drop(&mut self) {
            for (key, value) in &self.0 {
                if let Some(value) = value {
                    std::env::set_var(key, value);
                } else {
                    std::env::remove_var(key);
                }
            }
        }
    }
    let _reset = Reset(saved);
    for key in ["HOME", "XDG_RUNTIME_DIR", "XDG_CONFIG_HOME"] {
        std::env::set_var(key, runtime.path());
    }
    std::env::set_var("SANKASI_NO_XWAYLAND", "1");
    let primary = OutputConfig {
        name: "DP-1".into(),
        physical_size: (2560, 1440),
        refresh_hz: 144,
        scale: 1.25,
        ..Default::default()
    };
    let mut state = CompositorState::new(primary.clone());
    let secondary = OutputConfig {
        name: "HDMI-2".into(),
        physical_size: (1920, 1080),
        refresh_hz: 60,
        scale: 1.0,
        ..Default::default()
    };
    state.register_secondary_output(secondary.clone(), (2048, 0));
    let mut socket = WaylandSocket::bind_with_output(&primary).unwrap();
    socket.add_output(&secondary, (2048, 0));
    let mut backend = backend::init_headless(&mut state).unwrap();
    let original = state.outputs.clone();
    let signature = |c: &OutputConfig| {
        (
            c.name.clone(),
            c.physical_size,
            c.refresh_hz,
            c.scale,
            c.transform,
        )
    };
    let path = runtime.path().join("sankasi/desktop.json");
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(
        &path,
        r#"{"wallpaper":"old","allow_user_screencopy":false}"#,
    )
    .unwrap();
    let disk = DisplaySettingsSnapshot {
        path: path.clone(),
        previous: serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap(),
    };
    let apply = PendingApply {
        name: Some("HDMI-2".into()),
        custom_mode: Some((1600, 900, 120000)),
        scale: Some(1.5),
        previous_settings: Some(disk.clone()),
        ..Default::default()
    };
    backend
        .apply_output_modes(&mut state, &[("HDMI-2".into(), 1600, 900, 120000)])
        .unwrap();
    let mut pending = None;
    assert!(output_management::apply_preview(
        &mut state,
        std::slice::from_ref(&apply),
        &mut pending
    ));
    let preview = pending.as_ref().unwrap();
    assert_eq!(preview.timeout_secs, 15);
    assert!(!preview.is_expired());
    assert!(preview.managed);
    assert_eq!(
        signature(&state.outputs[0].config),
        signature(&original[0].config),
        "a secondary change cannot alter the primary"
    );
    assert_eq!(
        (
            state.outputs[1].config.physical_size,
            state.outputs[1].config.refresh_hz,
            state.outputs[1].config.scale
        ),
        ((1600, 900), 120, 1.5)
    );
    socket.set_secondary_output(&state.outputs[1].config);
    socket.sync_window_outputs(&state);
    // An unrelated disk edit cannot silently confirm a preview or reset its clock.
    std::fs::write(&path,r#"{"wallpaper":"new","output_modes":{"HDMI-2":{"width":1600,"height":900,"refresh_mhz":120000}}}"#).unwrap();
    assert!(!preview.is_confirmed());
    let deadline = preview.applied_at;
    output_management::apply_preview(&mut state, std::slice::from_ref(&apply), &mut pending);
    assert_eq!(
        pending.as_ref().unwrap().applied_at,
        deadline,
        "reaffirming a preview cannot restart its 15 s timer"
    );
    pending.as_mut().unwrap().applied_at = Instant::now() - Duration::from_secs(15);
    assert!(pending.as_ref().unwrap().is_expired());
    let previous: Vec<_> = original
        .iter()
        .map(|o| {
            (
                o.config.name.clone(),
                o.config.physical_size.0,
                o.config.physical_size.1,
                o.config.refresh_hz * 1000,
            )
        })
        .collect();
    backend.apply_output_modes(&mut state, &previous).unwrap();
    pending.take().unwrap().revert_state(&mut state);
    assert_eq!(
        state
            .outputs
            .iter()
            .map(|o| signature(&o.config))
            .collect::<Vec<_>>(),
        original
            .iter()
            .map(|o| signature(&o.config))
            .collect::<Vec<_>>()
    );
    let current: serde_json::Value =
        serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
    assert_eq!(current["wallpaper"], "new");
    assert!(current.get("output_modes").is_none());
    // Confirming explicitly keeps the mode and scale; a wallpaper signal alone never does.
    let mut pending = None;
    output_management::apply_preview(&mut state, &[apply], &mut pending);
    let mut current: serde_json::Value =
        serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
    current["display_confirmed_at"] = serde_json::json!(123u64);
    std::fs::write(&path, serde_json::to_vec(&current).unwrap()).unwrap();
    assert!(pending.as_ref().unwrap().is_confirmed());
    pending = None;
    assert!(pending.is_none());
    assert_eq!(state.outputs[1].config.scale, 1.5);
}
