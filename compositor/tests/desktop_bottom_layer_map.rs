//! Desktop regression: a full-anchor Bottom layer surface (the desktop sheaf) must receive
//! configure, ack it, and commit a buffer successfully. This is the exact configuration the
//! overlay client uses when launched as `--role overlay --layer bottom --plane desktop`.
#![cfg(feature = "wayland")]
use sankasi_compositor::state::{CompositorState, OutputConfig};
use sankasi_compositor::wayland_socket::WaylandSocket;
use std::os::fd::AsFd;
use std::sync::Mutex;
use std::time::{Duration, Instant};

static WAYLAND_ENV: Mutex<()> = Mutex::new(());
use wayland_client::protocol::{
    wl_buffer, wl_compositor, wl_registry, wl_shm, wl_shm_pool, wl_surface,
};
use wayland_client::{delegate_noop, Connection, Dispatch, QueueHandle};
use wayland_protocols_wlr::layer_shell::v1::client::{
    zwlr_layer_shell_v1 as shell, zwlr_layer_surface_v1 as lsurf,
};

#[derive(Default)]
struct Client {
    compositor: Option<wl_compositor::WlCompositor>,
    shm: Option<wl_shm::WlShm>,
    layer_shell: Option<shell::ZwlrLayerShellV1>,
    configured: bool,
    configure_size: (u32, u32),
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
        if let lsurf::Event::Configure {
            serial,
            width,
            height,
        } = e
        {
            ls.ack_configure(serial);
            s.configured = true;
            s.configure_size = (width, height);
        }
    }
}

delegate_noop!(Client: ignore wl_compositor::WlCompositor);
delegate_noop!(Client: ignore wl_surface::WlSurface);
delegate_noop!(Client: ignore wl_shm::WlShm);
delegate_noop!(Client: ignore wl_shm_pool::WlShmPool);
delegate_noop!(Client: ignore wl_buffer::WlBuffer);
delegate_noop!(Client: ignore shell::ZwlrLayerShellV1);

/// Connect from a pre-connected socket stream (trusted via insert_client_as_for_tests).
fn connect_from_stream(
    stream: std::os::unix::net::UnixStream,
) -> (Connection, wayland_client::EventQueue<Client>, Client) {
    let conn = Connection::from_socket(stream).unwrap();
    let mut q = conn.new_event_queue();
    let qh = q.handle();
    conn.display().get_registry(&qh, ());
    let mut c = Client::default();
    q.roundtrip(&mut c).unwrap();
    (conn, q, c)
}

fn buffer(
    c: &Client,
    qh: &QueueHandle<Client>,
    w: i32,
    h: i32,
) -> (wl_buffer::WlBuffer, std::fs::File) {
    let f = tempfile::tempfile().unwrap();
    f.set_len((w * h * 4) as u64).unwrap();
    let pool = c
        .shm
        .as_ref()
        .unwrap()
        .create_pool(f.as_fd(), w * h * 4, qh, ());
    (
        pool.create_buffer(0, w, h, w * 4, wl_shm::Format::Argb8888, qh, ()),
        f,
    )
}

/// A full-anchor Bottom layer surface with size 0x0 (the desktop sheaf configuration) receives
/// configure with the output dimensions, acks it, and commits a buffer successfully.
/// DG12: the client must be trusted (desktop plane holder) for the compositor to accept its
/// DesktopSurface; this test uses insert_client_as_for_tests to simulate that trust path.
#[test]
fn full_anchor_bottom_layer_surface_maps_after_configure() {
    let _serial = WAYLAND_ENV.lock().unwrap();
    let dir = std::env::temp_dir().join(format!("sankasi-desktop-bottom-{}", std::process::id()));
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

    // DG12: create a trusted socket pair with desktop_plane=true so the compositor accepts
    // this client's DesktopSurface/Wallpaper layer surfaces.
    let (ours, theirs) = std::os::unix::net::UnixStream::pair().unwrap();
    sock.insert_trusted_with(ours, true).unwrap();

    // Spawn a client that creates a full-anchor Bottom layer surface with size 0x0,
    // exactly matching the desktop sheaf's configuration.
    let (tx, rx) = std::sync::mpsc::channel::<(bool, (u32, u32))>();
    let client_thread = std::thread::spawn(move || {
        let (_conn, mut q, mut c) = connect_from_stream(theirs);
        let qh = q.handle();
        let surface = c.compositor.as_ref().unwrap().create_surface(&qh, ());
        let l = c.layer_shell.clone().unwrap().get_layer_surface(
            &surface,
            None,
            shell::Layer::Bottom,
            "org.sankasi.files".into(),
            &qh,
            (),
        );
        // Full anchor: all four edges, matching the desktop sheaf
        l.set_anchor(
            lsurf::Anchor::Top | lsurf::Anchor::Bottom | lsurf::Anchor::Left | lsurf::Anchor::Right,
        );
        l.set_size(0, 0);
        l.set_exclusive_zone(0);
        l.set_keyboard_interactivity(lsurf::KeyboardInteractivity::None);
        surface.commit();

        // Wait for configure with a timeout
        let t0 = Instant::now();
        while !c.configured && t0.elapsed() < Duration::from_secs(5) {
            q.blocking_dispatch(&mut c).unwrap();
        }
        if !c.configured {
            tx.send((false, (0, 0))).unwrap();
            return;
        }

        // Commit a buffer at the configured size
        let (w, h) = c.configure_size;
        let (buf, _f) = buffer(&c, &qh, w as i32, h as i32);
        surface.attach(Some(&buf), 0, 0);
        surface.damage(0, 0, w as i32, h as i32);
        surface.commit();
        q.roundtrip(&mut c).unwrap();
        tx.send((true, c.configure_size)).unwrap();

        // Keep alive briefly so the compositor can process the buffer
        std::thread::sleep(Duration::from_millis(100));
    });

    // Pump the compositor until the client reports back or timeout
    let t0 = Instant::now();
    let mut client_done = false;
    let mut result = (false, (0u32, 0u32));
    while t0.elapsed() < Duration::from_secs(10) {
        sock.poll_clients(&mut state).unwrap();
        sock.send_frame_callbacks(Some(sankasi_compositor::backend::Presented::now(0)), &[]);
        if let Ok(r) = rx.try_recv() {
            client_done = true;
            result = r;
            break;
        }
        std::thread::sleep(Duration::from_millis(2));
    }

    assert!(client_done, "client did not complete within timeout");
    assert!(result.0, "client did not receive configure");
    assert_eq!(
        result.1,
        (1920, 1080),
        "configure size should match output dimensions"
    );

    client_thread.join().unwrap();
    let _ = std::fs::remove_dir_all(&dir);
}