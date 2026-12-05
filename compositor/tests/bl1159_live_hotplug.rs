//! The production hotplug event handler, one live Wayland client and backend.
#![cfg(feature = "wayland")]
use sankasi_compositor::{
    backend::{self, HotplugEvent},
    output_hotplug,
    shell::capture_screenshot,
    state::{ClientBufferPixels, CompositorState, OutputConfig, Rect, WindowId},
    wayland_socket::WaylandSocket,
    windows,
};
use std::{
    collections::HashMap,
    os::unix::net::UnixStream,
    time::{Duration, Instant},
};
use wayland_client::{
    protocol::{wl_callback, wl_output, wl_registry},
    Connection, Dispatch, QueueHandle,
};

struct Environment(Vec<(&'static str, Option<std::ffi::OsString>)>);
impl Environment {
    fn set(runtime: &std::path::Path) -> Self {
        let keys = [
            "XDG_RUNTIME_DIR",
            "SANKASI_NO_XWAYLAND",
            "SANKASI_HEADLESS_COMPOSE",
            "SANKASI_GPU",
        ];
        let saved = Self(
            keys.into_iter()
                .map(|key| (key, sankasi_env::var_os(key)))
                .collect(),
        );
        std::env::set_var("XDG_RUNTIME_DIR", runtime);
        std::env::set_var("SANKASI_NO_XWAYLAND", "1");
        std::env::set_var("SANKASI_HEADLESS_COMPOSE", "1");
        std::env::set_var("SANKASI_GPU", "0");
        saved
    }
}
impl Drop for Environment {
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
#[derive(Debug)]
struct Monitor {
    _proxy: wl_output::WlOutput,
    name: String,
    position: (i32, i32),
    scale: i32,
}
#[derive(Default)]
struct Client {
    outputs: HashMap<u32, Monitor>,
    removed: Vec<u32>,
    done: bool,
}
impl Dispatch<wl_registry::WlRegistry, ()> for Client {
    fn event(
        s: &mut Self,
        r: &wl_registry::WlRegistry,
        event: wl_registry::Event,
        _: &(),
        _: &Connection,
        q: &QueueHandle<Self>,
    ) {
        match event {
            wl_registry::Event::Global {
                name,
                interface,
                version,
            } if interface == "wl_output" => {
                let output = r.bind(name, version.min(4), q, name);
                s.outputs.insert(
                    name,
                    Monitor {
                        _proxy: output,
                        name: String::new(),
                        position: (0, 0),
                        scale: 0,
                    },
                );
            }
            wl_registry::Event::GlobalRemove { name } => {
                if s.outputs.remove(&name).is_some() {
                    s.removed.push(name);
                }
            }
            _ => {}
        }
    }
}
impl Dispatch<wl_output::WlOutput, u32> for Client {
    fn event(
        s: &mut Self,
        _: &wl_output::WlOutput,
        event: wl_output::Event,
        id: &u32,
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        let Some(output) = s.outputs.get_mut(id) else {
            return;
        };
        match event {
            wl_output::Event::Geometry { x, y, model, .. } => {
                output.name = model;
                output.position = (x, y);
            }
            wl_output::Event::Scale { factor } => output.scale = factor,
            _ => {}
        }
    }
}
impl Dispatch<wl_callback::WlCallback, ()> for Client {
    fn event(
        s: &mut Self,
        _: &wl_callback::WlCallback,
        _: wl_callback::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        s.done = true;
    }
}
fn roundtrip(
    socket: &mut WaylandSocket,
    state: &mut CompositorState,
    connection: &Connection,
    queue: &mut wayland_client::EventQueue<Client>,
    client: &mut Client,
) {
    // The second barrier processes binds issued by registry callbacks in the first.
    for _ in 0..2 {
        client.done = false;
        connection.display().sync(&queue.handle(), ());
        let deadline = Instant::now() + Duration::from_secs(5);
        while !client.done {
            connection.flush().unwrap();
            socket.poll_clients(state).unwrap();
            if let Some(read) = queue.prepare_read() {
                let _ = read.read();
            }
            queue.dispatch_pending(client).unwrap();
            assert!(
                Instant::now() < deadline,
                "live client stopped receiving output events"
            );
            std::thread::sleep(Duration::from_millis(1));
        }
    }
}
fn monitor(client: &Client, name: &str) -> (u32, (i32, i32), i32) {
    let (id, output) = client
        .outputs
        .iter()
        .find(|(_, o)| o.name == name)
        .unwrap_or_else(|| panic!("missing {name}: {:?}", client.outputs));
    (*id, output.position, output.scale)
}
fn connect(name: &str, scale: f64) -> HotplugEvent {
    HotplugEvent::Added {
        name: name.into(),
        size: ((640. * scale) as u32, (480. * scale) as u32),
        refresh_hz: 60,
        scale,
    }
}
fn window(state: &mut CompositorState, id: WindowId, geometry: Rect, color: [u8; 4]) {
    windows::add_window(
        state,
        id,
        "hotplug client".into(),
        geometry,
        "bl1159".into(),
    );
    let w = state.windows.get_mut(&id).unwrap();
    w.geometry = geometry;
    w.chrome = false;
    w.maximized = false;
    w.ssd_radius = 0;
    w.focus_t = None;
    w.client_pixels = Some(ClientBufferPixels {
        width: geometry.width,
        height: geometry.height,
        scale: 1,
        pixels: color.repeat((geometry.width * geometry.height) as usize),
    });
    state.motion.active.clear();
    state.retained.entering.clear();
}
fn pixel(state: &mut CompositorState, index: usize, point: (u32, u32)) -> [u8; 4] {
    let view = if index == 0 {
        None
    } else {
        Some(state.enter_output_view(index).unwrap())
    };
    let width = state.output.physical_size.0;
    let image = capture_screenshot(state).unwrap();
    let at = ((point.1 * width + point.0) * 4) as usize;
    let result = image[at..at + 4].try_into().unwrap();
    if let Some(view) = view {
        state.leave_output_view(view);
    }
    result
}

#[test]
fn bl1159_live_connect_disconnect_reconnect_updates_clients_windows_and_pointer_without_restart() {
    let runtime = tempfile::tempdir().unwrap();
    let _env = Environment::set(runtime.path());
    let config = OutputConfig {
        name: "eDP-1".into(),
        physical_size: (640, 480),
        scale: 1.,
        ..Default::default()
    };
    let mut state = CompositorState::new(config.clone());
    state.display_modes.reduced_motion = true;
    state.active_theme.motion.reduce_motion = true;
    state.display_modes.reduced_transparency = true;
    let mut backend = backend::init_headless(&mut state).unwrap();
    backend.present_frame(&mut state).unwrap();
    let first_frame = backend.frame_count();
    let mut socket = WaylandSocket::bind_with_output(&config).unwrap();
    socket.shell_filter_from_start();
    let (server, peer) = UnixStream::pair().unwrap();
    socket.insert_trusted(server).unwrap();
    let connection = Connection::from_socket(peer).unwrap();
    let mut queue = connection.new_event_queue();
    connection.display().get_registry(&queue.handle(), ());
    let mut client = Client::default();
    roundtrip(
        &mut socket,
        &mut state,
        &connection,
        &mut queue,
        &mut client,
    );
    let primary = monitor(&client, "Virtual Output").0;
    assert_eq!(client.outputs.len(), 1);
    output_hotplug::apply(&mut state, &mut socket, &mut backend, connect("DP-1", 1.25)).unwrap();
    roundtrip(
        &mut socket,
        &mut state,
        &connection,
        &mut queue,
        &mut client,
    );
    let dp = monitor(&client, "DP-1");
    assert_eq!((dp.1, dp.2), ((640, 0), 2));
    let dp_identity = state.outputs[1].id;
    assert!(backend.is_dirty());
    backend.present_frame(&mut state).unwrap();
    output_hotplug::apply(
        &mut state,
        &mut socket,
        &mut backend,
        connect("HDMI-A-1", 2.),
    )
    .unwrap();
    roundtrip(
        &mut socket,
        &mut state,
        &connection,
        &mut queue,
        &mut client,
    );
    let hdmi = monitor(&client, "HDMI-A-1");
    assert_eq!(hdmi.1, (1280, 0));
    assert_eq!(client.outputs.len(), 3);
    let blue = [20, 60, 220, 255];
    let green = [24, 170, 68, 255];
    window(
        &mut state,
        WindowId(1),
        Rect {
            x: 720,
            y: 80,
            width: 160,
            height: 120,
        },
        blue,
    );
    window(
        &mut state,
        WindowId(2),
        Rect {
            x: 1360,
            y: 100,
            width: 160,
            height: 120,
        },
        green,
    );
    backend.inject_move(1000., 240., &mut state);
    assert!(state.cursor_position.0 >= 640.);
    let removed = output_hotplug::apply(
        &mut state,
        &mut socket,
        &mut backend,
        HotplugEvent::Removed {
            name: "DP-1".into(),
        },
    )
    .unwrap();
    assert_eq!(removed.migrated_windows, 1);
    roundtrip(
        &mut socket,
        &mut state,
        &connection,
        &mut queue,
        &mut client,
    );
    assert!(client.removed.contains(&dp.0));
    assert_eq!(client.outputs.len(), 2);
    assert_eq!(
        monitor(&client, "HDMI-A-1"),
        (hdmi.0, (640, 0), 2),
        "existing output moves left on the same live global"
    );
    assert_eq!(state.windows[&WindowId(1)].geometry.x, 80);
    assert_eq!(state.windows[&WindowId(2)].geometry.x, 720);
    assert_eq!(
        pixel(&mut state, 0, (90, 90)),
        blue,
        "migrated client really paints on the primary"
    );
    assert_eq!(
        pixel(&mut state, 1, (180, 220)),
        green,
        "remaining 2x output retains local client pixels"
    );
    output_hotplug::apply(
        &mut state,
        &mut socket,
        &mut backend,
        HotplugEvent::Removed {
            name: "HDMI-A-1".into(),
        },
    )
    .unwrap();
    // No new input event: unplug itself must move the cursor onto a live head.
    assert_eq!(state.cursor_position.0, 639.);
    roundtrip(
        &mut socket,
        &mut state,
        &connection,
        &mut queue,
        &mut client,
    );
    assert_eq!(client.outputs.len(), 1);
    assert_eq!(monitor(&client, "Virtual Output").0, primary);
    assert!(client.removed.contains(&hdmi.0));
    assert_eq!(pixel(&mut state, 0, (90, 110)), green);
    output_hotplug::apply(&mut state, &mut socket, &mut backend, connect("DP-1", 1.25)).unwrap();
    roundtrip(
        &mut socket,
        &mut state,
        &connection,
        &mut queue,
        &mut client,
    );
    assert_eq!(
        state.outputs[1].id, dp_identity,
        "stable connector identity survives replug"
    );
    assert_ne!(
        monitor(&client, "DP-1").0,
        dp.0,
        "replug publishes a new live global"
    );
    assert_eq!(
        monitor(&client, "Virtual Output").0,
        primary,
        "primary/global connection never restarted"
    );
    assert!(
        output_hotplug::apply(&mut state, &mut socket, &mut backend, connect("DP-1", 1.25))
            .is_none()
    );
    assert!(output_hotplug::apply(
        &mut state,
        &mut socket,
        &mut backend,
        HotplugEvent::Removed {
            name: "absent".into()
        }
    )
    .is_none());
    roundtrip(
        &mut socket,
        &mut state,
        &connection,
        &mut queue,
        &mut client,
    );
    assert_eq!(
        client.outputs.len(),
        2,
        "duplicate events cannot leak output globals"
    );
    backend.present_frame(&mut state).unwrap();
    assert!(
        backend.frame_count() > first_frame,
        "the original backend continues presenting"
    );
}
