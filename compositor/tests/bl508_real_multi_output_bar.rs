//! BL508: real two-output native bars follow real toplevel output membership.
#![cfg(feature = "wayland")]

use sankasi_compositor::state::{CompositorState, OutputConfig};
use sankasi_compositor::wayland_socket::WaylandSocket;
use std::os::fd::AsFd;
use std::sync::mpsc;
use std::time::{Duration, Instant};
use wayland_client::protocol::{
    wl_buffer, wl_compositor, wl_registry, wl_shm, wl_shm_pool, wl_surface,
};
use wayland_client::{delegate_noop, Connection, Dispatch, QueueHandle};
use wayland_protocols::xdg::shell::client::{xdg_surface, xdg_toplevel, xdg_wm_base};

#[derive(Default)]
struct Client {
    compositor: Option<wl_compositor::WlCompositor>,
    shm: Option<wl_shm::WlShm>,
    wm: Option<xdg_wm_base::XdgWmBase>,
    configured_count: u32,
}

impl Dispatch<wl_registry::WlRegistry, ()> for Client {
    fn event(
        s: &mut Self,
        r: &wl_registry::WlRegistry,
        e: wl_registry::Event,
        _: &(),
        _: &Connection,
        qh: &QueueHandle<Self>,
    ) {
        if let wl_registry::Event::Global {
            name, interface, ..
        } = e
        {
            match interface.as_str() {
                "wl_compositor" => s.compositor = Some(r.bind(name, 4, qh, ())),
                "wl_shm" => s.shm = Some(r.bind(name, 1, qh, ())),
                "xdg_wm_base" => s.wm = Some(r.bind(name, 3, qh, ())),
                _ => {}
            }
        }
    }
}

impl Dispatch<xdg_wm_base::XdgWmBase, ()> for Client {
    fn event(
        _: &mut Self,
        wm: &xdg_wm_base::XdgWmBase,
        e: xdg_wm_base::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        if let xdg_wm_base::Event::Ping { serial } = e {
            wm.pong(serial);
        }
    }
}

impl Dispatch<xdg_surface::XdgSurface, ()> for Client {
    fn event(
        s: &mut Self,
        xs: &xdg_surface::XdgSurface,
        e: xdg_surface::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        if let xdg_surface::Event::Configure { serial } = e {
            xs.ack_configure(serial);
            s.configured_count += 1;
        }
    }
}

delegate_noop!(Client: ignore wl_compositor::WlCompositor);
delegate_noop!(Client: ignore wl_shm::WlShm);
delegate_noop!(Client: ignore wl_shm_pool::WlShmPool);
delegate_noop!(Client: ignore wl_buffer::WlBuffer);
delegate_noop!(Client: ignore wl_surface::WlSurface);
delegate_noop!(Client: ignore xdg_toplevel::XdgToplevel);
/// Connect and bind globals using a single event queue (matches HD6 pattern).
fn connect(
    stream: std::os::unix::net::UnixStream,
) -> (
    Connection,
    wayland_client::EventQueue<Client>,
    QueueHandle<Client>,
    Client,
) {
    let conn = Connection::from_socket(stream).unwrap();
    let mut q = conn.new_event_queue();
    let qh = q.handle();
    conn.display().get_registry(&qh, ());
    let mut c = Client::default();
    q.roundtrip(&mut c).unwrap();
    (conn, q, qh, c)
}

fn make_window(
    c: &Client,
    qh: &QueueHandle<Client>,
    idx: usize,
) -> (
    wl_surface::WlSurface,
    xdg_surface::XdgSurface,
    xdg_toplevel::XdgToplevel,
) {
    let surface = c.compositor.as_ref().unwrap().create_surface(qh, ());
    let xs = c.wm.as_ref().unwrap().get_xdg_surface(&surface, qh, ());
    let top = xs.get_toplevel(qh, ());
    top.set_app_id(format!("bl508-app-{idx}"));
    surface.commit();
    (surface, xs, top)
}

fn commit_buffer(
    c: &Client,
    qh: &QueueHandle<Client>,
    surface: &wl_surface::WlSurface,
    color: [u8; 4],
) {
    use std::io::Write;
    let mut f = tempfile::tempfile().unwrap();
    f.write_all(&color.repeat(320 * 240)).unwrap();
    let pool = c
        .shm
        .as_ref()
        .unwrap()
        .create_pool(f.as_fd(), 320 * 240 * 4, qh, ());
    let buf = pool.create_buffer(0, 320, 240, 1280, wl_shm::Format::Argb8888, qh, ());
    surface.attach(Some(&buf), 0, 0);
    surface.damage_buffer(0, 0, 320, 240);
    surface.commit();
}

struct Bar(std::process::Child);
impl Drop for Bar {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

fn pump(socket: &mut WaylandSocket, state: &mut CompositorState) {
    socket.poll_clients(state).unwrap();
    socket.apply_toplevel_requests(state);
    socket.sync_window_list(state);
    socket.answer_inspections(state);
    socket.send_frame_callbacks(Some(sankasi_compositor::backend::Presented::now(0)), &[]);
    std::thread::sleep(Duration::from_millis(5));
}

fn running(path: &std::path::Path) -> Option<Vec<String>> {
    let layout: serde_json::Value = serde_json::from_slice(&std::fs::read(path).ok()?).ok()?;
    let mut apps: Vec<_> = layout
        .as_array()?
        .iter()
        .filter(|item| item["running"] == true)
        .filter_map(|item| item["app"].as_str().map(str::to_owned))
        .collect();
    apps.sort();
    Some(apps)
}

#[test]
fn real_bars_scope_running_apps_and_follow_windows_between_outputs() {
    use sankasi_compositor::state::{OutputId, OutputInfo, Rect, ShellKind};
    let runtime = tempfile::tempdir().unwrap();
    std::env::set_var("XDG_RUNTIME_DIR", runtime.path());
    std::env::set_var("SANKASI_NO_XWAYLAND", "1");
    let primary = OutputConfig {
        name: "BL508-primary".into(),
        physical_size: (1100, 800),
        scale: 1.0,
        refresh_hz: 60,
        transform: sankasi_compositor::output::Transform::Normal,
    };
    let secondary = OutputConfig {
        name: "BL508-secondary".into(),
        physical_size: (1600, 1000),
        scale: 1.25,
        ..primary.clone()
    };
    let mut state = CompositorState::new(primary.clone());
    state.outputs.push(OutputInfo {
        id: OutputId(2),
        config: secondary.clone(),
        position: (1100, 0),
        active: true,
        primary: false,
    });
    let mut socket = WaylandSocket::bind_with_output(&primary).unwrap();
    socket.shell_filter_off_for_tests();
    socket.add_output(&secondary, (1100, 0));
    assert!(sankasi_compositor::launch_socket::start());
    state
        .pane
        .set_workspace_output(0, Some(state.outputs[0].id.0));
    state
        .pane
        .set_workspace_output(1, Some(state.outputs[1].id.0));
    let (server, client) = std::os::unix::net::UnixStream::pair().unwrap();
    socket
        .insert_client_as_for_tests(server, false, false)
        .unwrap();
    let (ready_tx, ready_rx) = mpsc::channel();
    let (stop_tx, stop_rx) = mpsc::channel();
    let client = std::thread::spawn(move || {
        let (_, mut q, qh, mut c) = connect(client);
        let a = make_window(&c, &qh, 0);
        let b = make_window(&c, &qh, 1);
        q.roundtrip(&mut c).unwrap();
        commit_buffer(&c, &qh, &a.0, [80, 150, 220, 255]);
        commit_buffer(&c, &qh, &b.0, [210, 160, 70, 255]);
        q.roundtrip(&mut c).unwrap();
        ready_tx.send(()).unwrap();
        loop {
            match stop_rx.recv_timeout(Duration::from_secs(60)).unwrap() {
                "same" => b.2.set_app_id("bl508-app-0".into()),
                "different" => b.2.set_app_id("bl508-app-1".into()),
                "stop" => break,
                _ => panic!("unknown fixture command"),
            }
            q.roundtrip(&mut c).unwrap();
        }
    });
    let deadline = Instant::now() + Duration::from_secs(15);
    while ready_rx.try_recv().is_err() {
        pump(&mut socket, &mut state);
        assert!(!client.is_finished());
        assert!(
            Instant::now() < deadline,
            "two real toplevels failed to map"
        );
    }
    let mut ids: Vec<_> = state.windows.keys().copied().collect();
    ids.sort_by_key(|id| id.0);
    assert_eq!(ids.len(), 2);
    for (index, id) in ids.iter().enumerate() {
        let window = state.windows.get_mut(id).unwrap();
        assert!(window.client_pixels.is_some(), "real SHM buffer imported");
        window.geometry = Rect {
            x: 200 + 1200 * index as i32,
            y: 200,
            width: 320,
            height: 240,
        };
        window.maximized = false;
    }
    let target = std::env::var_os("CARGO_TARGET_DIR")
        .map(std::path::PathBuf::from)
        .unwrap_or_else(|| std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../target"));
    let _bar = Bar(
        std::process::Command::new(target.join("debug/sankasi-top-bar"))
            .env("WAYLAND_DISPLAY", socket.socket_path())
            .env("HOME", runtime.path())
            .env("SANKASI_TOPBAR_DEBUG", "1")
            .env("XDG_CONFIG_HOME", runtime.path().join("config"))
            .env("XDG_CACHE_HOME", runtime.path().join("cache"))
            .stdout(std::process::Stdio::null())
            .stderr(std::fs::File::create(runtime.path().join("bar.log")).unwrap())
            .spawn()
            .expect("build the real native bar through the build host first"),
    );
    let layouts: Vec<_> = (0..2)
        .map(|i| {
            runtime
                .path()
                .join(format!("sankasi/top-bar-layout-sankasi-output-{i}.json"))
        })
        .collect();
    let expected = [
        vec!["bl508-app-0".to_string()],
        vec!["bl508-app-1".to_string()],
    ];
    let deadline = Instant::now() + Duration::from_secs(20);
    loop {
        pump(&mut socket, &mut state);
        let native_bars = state
            .shell_surfaces
            .values()
            .filter(|surface| surface.kind == ShellKind::TopBar)
            .filter_map(|surface| surface.client_pixels.as_ref())
            .map(|pixels| pixels.width)
            .collect::<Vec<_>>();
        if (0..2).all(|i| running(&layouts[i]).as_ref() == Some(&expected[i]))
            && native_bars.contains(&1100)
            && native_bars.contains(&1600)
        {
            break;
        }
        assert!(
            Instant::now() < deadline,
            "bars must show only local running apps: {:?}; windows {:?}; outputs {:?}; log {}",
            layouts.iter().map(|p| running(p)).collect::<Vec<_>>(),
            state
                .windows
                .values()
                .map(|w| (
                    &w.app_id,
                    w.geometry,
                    sankasi_compositor::windows::output_for_window(&state, w.id)
                ))
                .collect::<Vec<_>>(),
            state.outputs,
            std::fs::read_to_string(runtime.path().join("bar.log")).unwrap()
        );
    }
    let bars: Vec<_> = state
        .shell_surfaces
        .values()
        .filter(|s| s.kind == ShellKind::TopBar && s.client_drawn)
        .collect();
    assert_eq!(bars.len(), 2, "exactly one real layer surface per monitor");
    for output in 0..2 {
        let bar = bars
            .iter()
            .find(|s| {
                if output == 0 {
                    s.output_id.is_none()
                        || s.output_id
                            .as_ref()
                            .is_some_and(|id| id.0 == "sankasi-output-0")
                } else {
                    s.output_id
                        .as_ref()
                        .is_some_and(|id| id.0 == "sankasi-output-1")
                }
            })
            .expect("bar output assignment");
        let buffer = bar.client_pixels.as_ref().unwrap();
        assert_eq!(
            buffer.width,
            if output == 0 { 1100 } else { 1600 },
            "output's native raster width"
        );
        let path = std::path::Path::new(env!("CARGO_TARGET_TMPDIR"))
            .join(format!("bl508-real-bar-{output}.png"));
        image::save_buffer(
            path,
            &buffer.pixels,
            buffer.width,
            buffer.height,
            image::ColorType::Rgba8,
        )
        .unwrap();
        std::fs::copy(
            &layouts[output],
            std::path::Path::new(env!("CARGO_TARGET_TMPDIR"))
                .join(format!("bl508-real-layout-{output}.json")),
        )
        .unwrap();
    }
    // Query the real launch socket snapshot: bound workspaces differ per
    // output and unbound workspaces stay shared.
    for (output, indices) in [(0, "0,2,3"), (1, "1,2,3")] {
        use std::io::{BufRead, BufReader, Write};
        let mut stream = std::os::unix::net::UnixStream::connect(
            sankasi_compositor::launch_socket::path().unwrap(),
        )
        .unwrap();
        stream
            .set_read_timeout(Some(Duration::from_secs(2)))
            .unwrap();
        writeln!(stream, "workspaces-output sankasi-output-{output}").unwrap();
        let mut answer = String::new();
        BufReader::new(stream).read_line(&mut answer).unwrap();
        assert_eq!(answer, format!("ok 0 {indices}\n"));
    }
    // Two instances of the same app must be acted on locally. With the
    // primary instance focused, clicking the secondary icon activates its
    // own instance instead of minimizing the primary's focused window.
    stop_tx.send("same").unwrap();
    sankasi_compositor::windows::set_focus(&mut state, Some(ids[0]));
    let deadline = Instant::now() + Duration::from_secs(8);
    loop {
        pump(&mut socket, &mut state);
        if running(&layouts[1]) == Some(vec!["bl508-app-0".into()]) {
            break;
        }
        assert!(
            Instant::now() < deadline,
            "secondary app-id update must redraw its bar"
        );
    }
    let layout: serde_json::Value =
        serde_json::from_slice(&std::fs::read(&layouts[1]).unwrap()).unwrap();
    let icon = layout
        .as_array()
        .unwrap()
        .iter()
        .find(|v| v["app"] == "bl508-app-0")
        .unwrap();
    assert_eq!(
        icon["active"], false,
        "primary focus must not highlight the secondary app instance"
    );
    let x = icon["x"].as_f64().unwrap() + icon["w"].as_f64().unwrap() / 2.0;
    let bar = state
        .shell_surfaces
        .values()
        .find(|s| {
            s.kind == ShellKind::TopBar
                && s.output_id
                    .as_ref()
                    .is_some_and(|id| id.0 == "sankasi-output-1")
        })
        .unwrap();
    let (bar_id, origin) = (bar.id, (bar.geometry.x, bar.geometry.y));
    for event in [None, Some((0x110, true)), Some((0x110, false))] {
        socket.send_pointer_to_layer(
            bar_id,
            origin,
            origin.0 as f64 + x,
            origin.1 as f64 + 14.0,
            event,
        );
    }
    let deadline = Instant::now() + Duration::from_secs(8);
    while state.focused_window != Some(ids[1]) {
        pump(&mut socket, &mut state);
        assert!(
            Instant::now() < deadline,
            "secondary icon must activate the secondary instance: focused {:?}, windows {:?}, debug {}", state.focused_window, state.windows.values().map(|w| (&w.app_id, w.focused, w.minimized)).collect::<Vec<_>>(), std::fs::read_to_string(runtime.path().join(".local/state/sankasi/topbar-debug.log")).unwrap_or_default()
        );
    }
    assert!(
        !state.windows[&ids[0]].minimized,
        "primary instance was not acted on"
    );
    stop_tx.send("different").unwrap();
    let deadline = Instant::now() + Duration::from_secs(8);
    while running(&layouts[1]) != Some(vec!["bl508-app-1".into()]) {
        pump(&mut socket, &mut state);
        assert!(
            Instant::now() < deadline,
            "restore distinct fixture app ids"
        );
    }
    // Right-click the actual secondary launch button, then select the first
    // visible workspace. Its local slot 0 must switch global workspace 1.
    let layout: serde_json::Value =
        serde_json::from_slice(&std::fs::read(&layouts[1]).unwrap()).unwrap();
    let button = layout
        .as_array()
        .unwrap()
        .iter()
        .find(|v| v["kind"] == "appgrid")
        .unwrap();
    let x = button["x"].as_f64().unwrap() + button["w"].as_f64().unwrap() / 2.0;
    let bar = state
        .shell_surfaces
        .values()
        .find(|s| {
            s.kind == ShellKind::TopBar
                && s.output_id
                    .as_ref()
                    .is_some_and(|id| id.0 == "sankasi-output-1")
        })
        .unwrap();
    let (bar_id, origin) = (bar.id, (bar.geometry.x, bar.geometry.y));
    for event in [None, Some((0x111, true)), Some((0x111, false))] {
        socket.send_pointer_to_layer(bar_id, origin, x, 14.0, event);
    }
    let deadline = Instant::now() + Duration::from_secs(8);
    let popup_id = loop {
        pump(&mut socket, &mut state);
        if let Some(popup) = state
            .shell_surfaces
            .values()
            .find(|s| s.namespace == "sankasi-hub-menu" && s.client_pixels.is_some())
        {
            break popup.id;
        }
        assert!(
            Instant::now() < deadline,
            "secondary workspace hub must open"
        );
    };
    let popup = &state.shell_surfaces[&popup_id];
    assert_eq!(
        popup.output_id.as_ref().map(|id| id.0.as_str()),
        Some("sankasi-output-1")
    );
    let buffer = popup.client_pixels.as_ref().unwrap();
    // Global workspace 0 belongs to the primary, so none of the secondary's
    // 2/3/4 tiles may acquire the active blue border by clamping an absent index.
    let k = buffer.width as f64 / 320.0;
    let blue = ((34.0 * k) as u32..(74.0 * k) as u32)
        .flat_map(|y| (0..buffer.width).map(move |x| (x, y)))
        .filter(|&(x, y)| {
            let at = ((y * buffer.width + x) * 4) as usize;
            let rgb = &buffer.pixels[at..at + 3];
            rgb[2] as i32 > rgb[0] as i32 + 60 && rgb[2] as i32 > rgb[1] as i32 + 40
        })
        .count();
    assert_eq!(
        blue, 0,
        "no workspace on this output is active; do not highlight its last tile"
    );
    image::save_buffer(
        std::path::Path::new(env!("CARGO_TARGET_TMPDIR")).join("bl508-secondary-workspace-hub.png"),
        &buffer.pixels,
        buffer.width,
        buffer.height,
        image::ColorType::Rgba8,
    )
    .unwrap();
    let origin = (popup.geometry.x, popup.geometry.y);
    for event in [None, Some((0x110, true)), Some((0x110, false))] {
        socket.send_pointer_to_layer(
            popup_id,
            origin,
            origin.0 as f64 + 44.0,
            origin.1 as f64 + 54.0,
            event,
        );
    }
    let deadline = Instant::now() + Duration::from_secs(8);
    loop {
        pump(&mut socket, &mut state);
        if sankasi_compositor::launch_socket::PENDING_WORKSPACE_SWITCH
            .lock()
            .unwrap()
            .take()
            == Some(1)
        {
            break;
        }
        assert!(
            Instant::now() < deadline,
            "local workspace tile 0 must request actual workspace 1"
        );
    }
    // Move a real mapped client across the output boundary. OutputLeave and
    // OutputEnter must update both bars, not just the changed window's title.
    state.windows.get_mut(&ids[0]).unwrap().geometry.x = 1500;
    let deadline = Instant::now() + Duration::from_secs(10);
    loop {
        pump(&mut socket, &mut state);
        if running(&layouts[0]) == Some(vec![])
            && running(&layouts[1]) == Some(vec!["bl508-app-0".into(), "bl508-app-1".into()])
        {
            break;
        }
        assert!(
            Instant::now() < deadline,
            "moving outputs must remove/add running indicators on both actual bars"
        );
    }
    let rescaled = OutputConfig {
        scale: 2.0,
        ..secondary
    };
    state.outputs[1].config = rescaled.clone();
    assert!(socket.set_secondary_output(&rescaled));
    let deadline = Instant::now() + Duration::from_secs(8);
    loop {
        pump(&mut socket, &mut state);
        let ready = state.shell_surfaces.values().any(|surface| {
            surface.kind == ShellKind::TopBar
                && surface
                    .output_id
                    .as_ref()
                    .is_some_and(|id| id.0 == "sankasi-output-1")
                && surface.geometry.width == 800
                && surface
                    .client_pixels
                    .as_ref()
                    .is_some_and(|pixels| (pixels.width, pixels.height) == (1600, 56))
        });
        if ready {
            break;
        }
        assert!(
            Instant::now() < deadline,
            "secondary bar must reconfigure at its own live scale"
        );
    }
    assert!(
        state
            .shell_surfaces
            .values()
            .any(|surface| surface.kind == ShellKind::TopBar
                && surface
                    .output_id
                    .as_ref()
                    .is_some_and(|id| id.0 == "sankasi-output-0")
                && surface.geometry.width == 1100
                && surface
                    .client_pixels
                    .as_ref()
                    .is_some_and(|pixels| (pixels.width, pixels.height) == (1100, 28))),
        "secondary reconfigure must preserve primary dimensions"
    );
    assert_eq!(
        running(&runtime.path().join("sankasi/top-bar-layout.json")),
        Some(vec![]),
        "a secondary-only redraw must not overwrite the primary inspection layout"
    );
    stop_tx.send("stop").unwrap();
    client.join().unwrap();
}
