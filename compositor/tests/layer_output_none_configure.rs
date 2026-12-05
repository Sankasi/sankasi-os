//! TB10-fix: a layer-shell client created with output=None must receive its
//! initial configure within 100 ms of its first commit. Regression for the test machine
//! where the native top bar logged "initial commit flushed" but the compositor
//! never sent configure because `configure_layer_surface_once` defaulted
//! `initial_configure_sent` to true when LayerSurfaceData wasn't yet in the
//! data_map, causing it to skip the first configure entirely.
//!
//! This test spawns an inline layer-shell client with output=None, commits
//! immediately, and asserts configure arrives within 100 ms. If the fix
//! regresses (e.g. unwrap_or(true) is restored), this test fails fast.

#![cfg(feature = "wayland")]

use sankasi_compositor::state::{CompositorState, OutputConfig};
use sankasi_compositor::wayland_socket::WaylandSocket;
use std::sync::Mutex;
use std::time::{Duration, Instant};
use wayland_client::protocol::{wl_buffer, wl_compositor, wl_registry, wl_shm, wl_shm_pool, wl_surface};
use wayland_client::{delegate_noop, Connection, Dispatch, QueueHandle};
use wayland_protocols_wlr::layer_shell::v1::client::{
    zwlr_layer_shell_v1 as shell_proto, zwlr_layer_surface_v1 as lsurf,
};

static ENV: Mutex<()> = Mutex::new(());

#[derive(Default)]
struct Client {
    compositor: Option<wl_compositor::WlCompositor>,
    shm: Option<wl_shm::WlShm>,
    layer_shell: Option<shell_proto::ZwlrLayerShellV1>,
    configured: bool,
    configure_time: Option<Instant>,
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
        if let wl_registry::Event::Global { name, interface, .. } = e {
            match interface.as_str() {
                "wl_compositor" => s.compositor = Some(r.bind(name, 4, qh, ())),
                "wl_shm" => s.shm = Some(r.bind(name, 1, qh, ())),
                "zwlr_layer_shell_v1" => s.layer_shell = Some(r.bind(name, 4, qh, ())),
                _ => {}
            }
        }
    }
}

impl Dispatch<lsurf::ZwlrLayerSurfaceV1, ()> for Client {
    fn event(
        s: &mut Self,
        ls: &lsurf::ZwlrLayerSurfaceV1,
        e: lsurf::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        if let lsurf::Event::Configure { serial, width, height } = e {
            ls.ack_configure(serial);
            if !s.configured {
                s.configure_time = Some(Instant::now());
            }
            s.configured = true;
            assert!(width > 0 && height > 0, "configure gave zero size: {}x{}", width, height);
        }
    }
}

delegate_noop!(Client: ignore wl_compositor::WlCompositor);
delegate_noop!(Client: ignore wl_surface::WlSurface);
delegate_noop!(Client: ignore wl_shm::WlShm);
delegate_noop!(Client: ignore wl_shm_pool::WlShmPool);
delegate_noop!(Client: ignore wl_buffer::WlBuffer);
delegate_noop!(Client: ignore shell_proto::ZwlrLayerShellV1);

fn connect(path: &std::path::Path) -> (Connection, wayland_client::EventQueue<Client>, Client) {
    let stream = std::os::unix::net::UnixStream::connect(path).unwrap();
    stream.set_nonblocking(true).unwrap();
    let conn = Connection::from_socket(stream).unwrap();
    let q = conn.new_event_queue();
    let qh = q.handle();
    conn.display().get_registry(&qh, ());
    (conn, q, Client::default())
}

fn serve(
    conn: &Connection,
    q: &mut wayland_client::EventQueue<Client>,
    c: &mut Client,
    sock: &mut WaylandSocket,
    state: &mut CompositorState,
    ms: u64,
    done: impl Fn(&Client) -> bool,
) {
    let t0 = Instant::now();
    while t0.elapsed() < Duration::from_millis(ms) && !done(c) {
        let _ = conn.flush();
        sock.poll_clients(state).unwrap();
        sock.send_frame_callbacks(Some(sankasi_compositor::backend::Presented::now(0)), &[]);
        if let Some(guard) = q.prepare_read() {
            let _ = guard.read();
        }
        q.dispatch_pending(c).unwrap();
        std::thread::sleep(Duration::from_millis(1));
    }
}

#[test]
fn output_none_layer_gets_configure_within_100ms() {
    let _g = ENV.lock().unwrap_or_else(|e| e.into_inner());
    let dir = std::env::temp_dir().join(format!("sankasi-layer-none-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    std::env::set_var("XDG_RUNTIME_DIR", &dir);

    let out = OutputConfig {
        name: "HEADLESS-1".into(),
        physical_size: (1920, 1080),
        scale: 1.0,
        refresh_hz: 60,
        transform: sankasi_compositor::output::Transform::Normal,
    };
    let mut state = CompositorState::new(out.clone());
    let mut sock = WaylandSocket::bind_with_output(&out).unwrap();
    sock.shell_filter_off_for_tests();
    let path = sock.socket_path().to_path_buf();

    // Connect and wait for globals.
    let (conn, mut q, mut c) = connect(&path);
    serve(&conn, &mut q, &mut c, &mut sock, &mut state, 5000, |c| {
        c.compositor.is_some() && c.shm.is_some() && c.layer_shell.is_some()
    });

    let qh = q.handle();
    let surface = c.compositor.as_ref().unwrap().create_surface(&qh, ());

    // Create layer surface with output=None (the key regression case).
    let layer = c.layer_shell.clone().unwrap().get_layer_surface(
        &surface,
        None, // output=None — this is what the native top bar uses
        shell_proto::Layer::Top,
        "test-output-none".into(),
        &qh,
        (),
    );
    layer.set_anchor(lsurf::Anchor::Top | lsurf::Anchor::Left | lsurf::Anchor::Right);
    layer.set_size(0, 28);
    layer.set_exclusive_zone(28);
    layer.set_keyboard_interactivity(lsurf::KeyboardInteractivity::None);

    // Commit immediately and measure time until configure arrives.
    let commit_time = Instant::now();
    surface.commit();

    // Pump until configure arrives or 500ms timeout.
    serve(&conn, &mut q, &mut c, &mut sock, &mut state, 500, |c| c.configured);

    assert!(c.configured, "layer surface with output=None never received configure");
    let elapsed = c.configure_time.unwrap().duration_since(commit_time);
    assert!(
        elapsed <= Duration::from_millis(100),
        "configure took {:?}, expected ≤100ms. The initial_configure_sent default may have regressed.",
        elapsed
    );

    let _ = std::fs::remove_dir_all(&dir);
}