//! BL501: exercise the actual output-management wire protocol through the
//! compositor's Wayland server, without connecting to a desktop session.
use super::server;
use crate::output_management::{self, HeadData};
use crate::state::OutputConfig;
use std::os::unix::net::UnixStream;
use std::time::{Duration, Instant};
use wayland_client::protocol::wl_registry;
use wayland_client::{event_created_child, Connection, Dispatch, Proxy, QueueHandle};
use wayland_protocols_wlr::output_management::v1::client::{
    zwlr_output_configuration_head_v1::ZwlrOutputConfigurationHeadV1,
    zwlr_output_configuration_v1::{self, ZwlrOutputConfigurationV1},
    zwlr_output_head_v1::{self, ZwlrOutputHeadV1},
    zwlr_output_manager_v1::{self, ZwlrOutputManagerV1},
    zwlr_output_mode_v1::{self, ZwlrOutputModeV1},
};

#[derive(Default)]
struct Client {
    manager: Option<ZwlrOutputManagerV1>,
    heads: Vec<(ZwlrOutputHeadV1, String)>,
    serial: u32,
    outcomes: Vec<&'static str>,
}
impl Dispatch<wl_registry::WlRegistry, ()> for Client {
    fn event(
        s: &mut Self,
        r: &wl_registry::WlRegistry,
        e: wl_registry::Event,
        _: &(),
        _: &Connection,
        q: &QueueHandle<Self>,
    ) {
        if let wl_registry::Event::Global {
            name,
            interface,
            version,
        } = e
        {
            if interface == ZwlrOutputManagerV1::interface().name {
                s.manager = Some(r.bind(name, version.min(4), q, ()));
            }
        }
    }
}
impl Dispatch<ZwlrOutputManagerV1, ()> for Client {
    fn event(
        s: &mut Self,
        _: &ZwlrOutputManagerV1,
        e: zwlr_output_manager_v1::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        match e {
            zwlr_output_manager_v1::Event::Head { head } => s.heads.push((head, String::new())),
            zwlr_output_manager_v1::Event::Done { serial } => s.serial = serial,
            _ => {}
        }
    }
    event_created_child!(Client, ZwlrOutputManagerV1, [0 => (ZwlrOutputHeadV1, ())]);
}
impl Dispatch<ZwlrOutputHeadV1, ()> for Client {
    fn event(
        s: &mut Self,
        head: &ZwlrOutputHeadV1,
        e: zwlr_output_head_v1::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        if let zwlr_output_head_v1::Event::Name { name } = e {
            s.heads.iter_mut().find(|(h, _)| h == head).unwrap().1 = name;
        }
    }
    event_created_child!(Client, ZwlrOutputHeadV1, [3 => (ZwlrOutputModeV1, ())]);
}
impl Dispatch<ZwlrOutputModeV1, ()> for Client {
    fn event(
        _: &mut Self,
        _: &ZwlrOutputModeV1,
        _: zwlr_output_mode_v1::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
    }
}
impl Dispatch<ZwlrOutputConfigurationV1, ()> for Client {
    fn event(
        s: &mut Self,
        _: &ZwlrOutputConfigurationV1,
        e: zwlr_output_configuration_v1::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        s.outcomes.push(match e {
            zwlr_output_configuration_v1::Event::Succeeded => "succeeded",
            zwlr_output_configuration_v1::Event::Cancelled => "cancelled",
            _ => "failed",
        });
    }
}
wayland_client::delegate_noop!(Client: ignore ZwlrOutputConfigurationHeadV1);

// Model the production main-loop boundary: no success is sent at dispatch.
fn apply_queued(server: &mut server::WaylandDisplay, state: &mut crate::state::CompositorState,
                recorded: &mut Vec<output_management::PendingApply>) {
    for apply in output_management::take_pending_applies() {
        assert!(apply.validate_positions(state).is_ok());
        let named = apply.named_changes();
        let mut preview = None;
        output_management::apply_preview(state, &named, &mut preview);
        recorded.extend(named);
        server.sync_output_management(state);
        apply.reply.as_ref().expect("real transaction has a deferred response").succeeded();
    }
    server.display.flush_clients().unwrap();
}
fn fixture_state(cfg: OutputConfig, scale: f64) -> crate::state::CompositorState {
    let mut state = crate::state::CompositorState::new(cfg);
    state.register_secondary_output(OutputConfig { name: "HDMI-A-1".into(), physical_size: (2560,1440), scale, refresh_hz:60, ..Default::default() }, (1920,0));
    state
}

#[test]
fn bl501_real_protocol_advertises_two_heads_and_keeps_applies_separate() {
    output_management::take_pending_applies();
    let cfg = OutputConfig {
        name: "DP-1".into(),
        physical_size: (1920, 1080),
        scale: 1.0,
        ..Default::default()
    };
    let mut server = server::WaylandDisplay::new(&cfg).unwrap();
    server
        .state
        .output_management_state
        .publish::<server::WaylandServerState>(
            &server.display.handle(),
            vec![
                HeadData {
                    name: "DP-1".into(),
                    size: (1920, 1080),
                    refresh_hz: 60,
                    scale: 1.0,
                    position: (0, 0),
                    transform: 0,
                },
                HeadData {
                    name: "HDMI-A-1".into(),
                    size: (2560, 1440),
                    refresh_hz: 60,
                    scale: 1.0,
                    position: (1920, 0),
                    transform: 0,
                },
            ],
        );
    let (ours, theirs) = UnixStream::pair().unwrap();
    server.insert_client_with(ours, true, false).unwrap();
    let client = std::thread::spawn(move || -> Result<Vec<&'static str>, String> {
        let conn = Connection::from_socket(theirs).map_err(|e| e.to_string())?;
        let mut queue = conn.new_event_queue::<Client>();
        let qh = queue.handle();
        conn.display().get_registry(&qh, ());
        let mut s = Client::default();
        for _ in 0..3 {
            queue.roundtrip(&mut s).map_err(|e| e.to_string())?;
        }
        let manager = s
            .manager
            .clone()
            .ok_or("manager not advertised to trusted client")?;
        assert_eq!(
            s.heads.len(),
            2,
            "real server must publish both physical heads"
        );
        let configuration = manager.create_configuration(s.serial, &qh, ());
        for (head, name) in &s.heads {
            let output = configuration.enable_head(head, &qh, ());
            if name == "DP-1" {
                output.set_scale(1.25);
                output.set_position(0, 0);
            } else {
                assert_eq!(name, "HDMI-A-1");
                output.set_scale(2.0);
                output.set_position(-1280, 40);
            }
        }
        configuration.apply();
        queue.roundtrip(&mut s).map_err(|e| e.to_string())?;
        let stale = manager.create_configuration(s.serial.wrapping_sub(1), &qh, ());
        stale.apply();
        queue.roundtrip(&mut s).map_err(|e| e.to_string())?;
        Ok(s.outcomes)
    });
    let mut applied_state = fixture_state(cfg.clone(), 1.0);
    let mut changes = Vec::new();
    let deadline = Instant::now() + Duration::from_secs(15);
    while !client.is_finished() && Instant::now() < deadline {
        server.dispatch_clients().unwrap();
        apply_queued(&mut server, &mut applied_state, &mut changes);
        std::thread::sleep(Duration::from_millis(2));
    }
    assert!(client.is_finished(), "real protocol client timed out");
    assert_eq!(client.join().unwrap().unwrap(), ["succeeded", "cancelled"]);
    assert!(output_management::take_pending_applies().is_empty(), "the main loop drained the acknowledged batch");
    assert_eq!(
        changes.len(),
        2,
        "one named request per head, no stale apply"
    );
    let dp = changes
        .iter()
        .find(|p| p.name.as_deref() == Some("DP-1"))
        .unwrap();
    let hdmi = changes
        .iter()
        .find(|p| p.name.as_deref() == Some("HDMI-A-1"))
        .unwrap();
    assert_eq!((dp.scale, dp.position), (Some(1.25), Some((0, 0))));
    assert_eq!((hdmi.scale, hdmi.position), (Some(2.0), Some((-1280, 40))));
}

#[path = "../../apps/settings/src/wlr_outputs.rs"]
mod settings_client;

#[test]
fn bl501_real_settings_client_moves_secondary_and_timeout_restores_layout_and_file() {
    output_management::take_pending_applies();
    let cfg = OutputConfig {
        name: "DP-1".into(),
        physical_size: (1920, 1080),
        scale: 1.0,
        refresh_hz: 60,
        ..Default::default()
    };
    let mut server = server::WaylandDisplay::new(&cfg).unwrap();
    server
        .state
        .output_management_state
        .publish::<server::WaylandServerState>(
            &server.display.handle(),
            vec![
                HeadData {
                    name: "DP-1".into(),
                    size: (1920, 1080),
                    refresh_hz: 60,
                    scale: 1.0,
                    position: (0, 0),
                    transform: 0,
                },
                HeadData {
                    name: "HDMI-A-1".into(),
                    size: (2560, 1440),
                    refresh_hz: 60,
                    scale: 2.0,
                    position: (1920, 0),
                    transform: 0,
                },
            ],
        );
    let (ours, theirs) = UnixStream::pair().unwrap();
    server.insert_client_with(ours, true, false).unwrap();
    let client = std::thread::spawn(move || {
        let connection = Connection::from_socket(theirs).unwrap();
        settings_client::apply_positions_on_connection(
            connection,
            &std::collections::BTreeMap::from([("HDMI-A-1".into(), (-1280, 40))]),
        )
    });
    let mut applied_state = fixture_state(cfg.clone(), 2.0);
    let mut changes = Vec::new();
    let deadline = Instant::now() + Duration::from_secs(5);
    while !client.is_finished() && Instant::now() < deadline {
        server.dispatch_clients().unwrap();
        apply_queued(&mut server, &mut applied_state, &mut changes);
        std::thread::sleep(Duration::from_millis(2));
    }
    assert!(client.is_finished(), "actual Settings client timed out");
    assert_eq!(client.join().unwrap().unwrap(), true);
    assert!(output_management::take_pending_applies().is_empty(), "the main loop drained the acknowledged batch");
    assert_eq!(
        changes.len(),
        2,
        "Settings preserves the other enabled head"
    );
    let mut state = crate::state::CompositorState::new(cfg);
    state.outputs.push(crate::state::OutputInfo {
        id: crate::state::OutputId(2),
        config: OutputConfig {
            name: "HDMI-A-1".into(),
            physical_size: (2560, 1440),
            scale: 2.0,
            refresh_hz: 60,
            ..Default::default()
        },
        position: (1920, 0),
        active: true,
        primary: false,
    });
    let mut pending = None;
    assert!(output_management::apply_preview(
        &mut state,
        &changes,
        &mut pending
    ));
    let mut previous = pending.unwrap();
    assert_eq!(previous.timeout_secs, 15);
    assert_eq!(
        previous.previous_outputs[1].position,
        (1920, 0),
        "capture the layout before applying the actual wire request"
    );
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("desktop.json");
    let before = serde_json::json!({"output_positions": {"HDMI-A-1": {"x": 1920, "y": 0}}, "theme_mode": "dark"});
    std::fs::write(&path, before.to_string()).unwrap();
    previous.previous_settings = Some(crate::config::platform_files::DisplaySettingsSnapshot {
        path: path.clone(),
        previous: before,
    });
    assert_eq!(state.outputs[1].position, (-1280, 40));
    assert_eq!(state.outputs[1].config.scale, 2.0);
    assert_eq!(
        state.output.scale, 1.0,
        "secondary request must not change primary scale"
    );
    assert_eq!(state.output.physical_size, (1920, 1080));
    std::fs::write(&path, serde_json::json!({"output_positions": {"HDMI-A-1": {"x": -1280, "y": 40}}, "theme_mode": "light"}).to_string()).unwrap();
    previous.applied_at = Instant::now() - Duration::from_secs(16);
    assert!(previous.is_expired());
    state.desktop_primary = Some("HDMI-A-1".into());
    previous.revert_state(&mut state);
    assert_eq!(state.desktop_primary, None, "timeout restores desktop primary in the live compositor immediately");
    assert_eq!(state.outputs[1].position, (1920, 0));
    assert_eq!(state.outputs[1].config.scale, 2.0);
    let restored: serde_json::Value =
        serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
    assert_eq!(restored["output_positions"]["HDMI-A-1"]["x"], 1920);
    assert_eq!(
        restored["theme_mode"], "light",
        "unrelated concurrent edits survive display rollback"
    );
    let mut fast_keep = changes.clone();
    for change in &mut fast_keep {
        change.previous_settings = Some(crate::config::platform_files::DisplaySettingsSnapshot {
            path: path.clone(),
            previous: restored.clone(),
        });
    }
    let mut confirmed = restored;
    confirmed["display_confirmed_at"] = serde_json::json!(123456);
    std::fs::write(&path, confirmed.to_string()).unwrap();
    let mut preview = None;
    output_management::apply_preview(&mut state, &fast_keep, &mut preview);
    assert!(
        preview.unwrap().is_confirmed(),
        "Keep received before queue drain must not be mistaken for the starting token"
    );
    // The kept primary choice is used on the next session. Existing saved
    // positions must be rebased, not collapsed onto the new primary.
    let layout = crate::config::platform_files::parse_output_layout(
        r#"{"primary_output":"HDMI-A-1","output_positions":{"DP-1":{"x":0,"y":0},"HDMI-A-1":{"x":1920,"y":0}}}"#,
    );
    let mut restarted = crate::state::CompositorState::new(state.outputs[1].config.clone());
    restarted.outputs.push(crate::state::OutputInfo {
        id: crate::state::OutputId(2),
        config: state.outputs[0].config.clone(),
        position: (1280, 0),
        active: true,
        primary: false,
    });
    restarted.apply_output_positions(&layout.positions_for_primary("HDMI-A-1"));
    assert_eq!(restarted.outputs[0].position, (0, 0));
    assert_eq!(
        restarted.outputs[1].position,
        (-1920, 0),
        "a new primary preserves the extended monitor layout"
    );
}
