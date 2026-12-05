//! Dock click routing: a Top-layer dock must receive pointer clicks even when a full-anchor
//! Bottom-layer surface (the desktop sheaf) covers the same area but has not committed a buffer.
//! Regression for the owner PC where id=5002 (DesktopSurface, Bottom, never acked configure)
//! stole clicks from id=5001 (Dock, Top).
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

/// Connect from a pre-connected socket stream (trusted via insert_trusted_with).
fn connect_from_stream(
    stream: std::os::unix::net::UnixStream,
) -> (Connection, wayland_client::EventQueue<Client>, Client) {
    // this one thread is the compositor as well: a read that waits would wait for itself
    stream.set_nonblocking(true).unwrap();
    let conn = Connection::from_socket(stream).unwrap();
    let q = conn.new_event_queue();
    let qh = q.handle();
    conn.display().get_registry(&qh, ());
    (conn, q, Client::default())
}

/// Both ends of the connection, served from this thread for `ms` (or until `done`): the compositor reads the requests and answers, the
/// client reads the answers. A `roundtrip` or a `blocking_dispatch` here would wait for a compositor that only this thread runs.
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
        std::thread::sleep(Duration::from_millis(2));
    }
}

fn buffer(
    c: &Client,
    qh: &QueueHandle<Client>,
    w: i32,
    h: i32,
) -> (wl_buffer::WlBuffer, std::fs::File) {
    let mut f = tempfile::tempfile().unwrap();
    // opaque pixels: where a client surface is fully transparent the pointer passes through to what is below (DP8), and a dock that
    // is all zeros takes no click
    std::io::Write::write_all(&mut f, &vec![0xffu8; (w * h * 4) as usize]).unwrap();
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

/// A Top-layer dock receives pointer input at a point covered by both it and a full-anchor
/// Bottom-layer surface that has NOT committed a buffer. The bottom surface must not steal
/// the click because it has no committed buffer (client_drawn is false).
/// DG12: both clients must be trusted with desktop_plane=true for the compositor to accept
/// their DesktopSurface/Dock layer surfaces; this test uses insert_trusted_with to simulate
/// that trust path.
#[test]
fn dock_receives_click_over_unmapped_full_anchor_bottom_layer() {
    let _serial = WAYLAND_ENV.lock().unwrap();
    let dir = std::env::temp_dir().join(format!("sankasi-dock-click-{}", std::process::id()));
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

    // DG12: create trusted socket pairs with desktop_plane=true so the compositor accepts
    // both the DesktopSurface (bottom) and Dock layer surfaces.
    let (bottom_ours, bottom_theirs) = std::os::unix::net::UnixStream::pair().unwrap();
    sock.insert_trusted_with(bottom_ours, true).unwrap();

    // 1. Create a full-anchor Bottom layer surface that NEVER commits a buffer
    //    (simulates the desktop sheaf that never acked configure).
    let (bottom_conn, mut bottom_q, mut bottom_c) = connect_from_stream(bottom_theirs);
    serve(
        &bottom_conn,
        &mut bottom_q,
        &mut bottom_c,
        &mut sock,
        &mut state,
        5000,
        |c| c.compositor.is_some() && c.shm.is_some() && c.layer_shell.is_some(),
    );
    let bottom_qh = bottom_q.handle();
    let bottom_surface = bottom_c
        .compositor
        .as_ref()
        .unwrap()
        .create_surface(&bottom_qh, ());
    let bottom_l = bottom_c.layer_shell.clone().unwrap().get_layer_surface(
        &bottom_surface,
        None,
        shell::Layer::Bottom,
        "org.sankasi.files".into(),
        &bottom_qh,
        (),
    );
    bottom_l.set_anchor(
        lsurf::Anchor::Top | lsurf::Anchor::Bottom | lsurf::Anchor::Left | lsurf::Anchor::Right,
    );
    bottom_l.set_size(0, 0);
    bottom_l.set_exclusive_zone(0);
    bottom_l.set_keyboard_interactivity(lsurf::KeyboardInteractivity::None);
    bottom_surface.commit();
    // Wait for configure but do NOT commit a buffer
    serve(
        &bottom_conn,
        &mut bottom_q,
        &mut bottom_c,
        &mut sock,
        &mut state,
        5000,
        |c| c.configured,
    );
    assert!(
        bottom_c.configured,
        "bottom surface should receive configure"
    );

    // Pump compositor to register the bottom surface
    for _ in 0..10 {
        sock.poll_clients(&mut state).unwrap();
        std::thread::sleep(Duration::from_millis(2));
    }

    // DG12: create a second trusted socket pair for the dock client.
    let (dock_ours, dock_theirs) = std::os::unix::net::UnixStream::pair().unwrap();
    sock.insert_trusted_with(dock_ours, true).unwrap();

    // 2. Create a Top-layer dock with a buffer at y=1000..1080 (bottom of screen)
    let (dock_conn, mut dock_q, mut dock_c) = connect_from_stream(dock_theirs);
    serve(
        &dock_conn,
        &mut dock_q,
        &mut dock_c,
        &mut sock,
        &mut state,
        5000,
        |c| c.compositor.is_some() && c.shm.is_some() && c.layer_shell.is_some(),
    );
    let dock_qh = dock_q.handle();
    let dock_surface = dock_c
        .compositor
        .as_ref()
        .unwrap()
        .create_surface(&dock_qh, ());
    let dock_l = dock_c.layer_shell.clone().unwrap().get_layer_surface(
        &dock_surface,
        None,
        shell::Layer::Top,
        "org.sankasi.dock".into(),
        &dock_qh,
        (),
    );
    dock_l.set_anchor(lsurf::Anchor::Bottom | lsurf::Anchor::Left | lsurf::Anchor::Right);
    dock_l.set_size(0, 80);
    dock_l.set_exclusive_zone(80);
    dock_l.set_keyboard_interactivity(lsurf::KeyboardInteractivity::OnDemand);
    dock_surface.commit();
    serve(
        &dock_conn,
        &mut dock_q,
        &mut dock_c,
        &mut sock,
        &mut state,
        5000,
        |c| c.configured,
    );
    assert!(dock_c.configured, "dock should receive configure");

    // Commit a buffer for the dock
    let (dw, dh) = dock_c.configure_size;
    let (dock_buf, _f) = buffer(&dock_c, &dock_qh, dw as i32, dh as i32);
    dock_surface.attach(Some(&dock_buf), 0, 0);
    dock_surface.damage(0, 0, dw as i32, dh as i32);
    dock_surface.commit();
    serve(
        &dock_conn,
        &mut dock_q,
        &mut dock_c,
        &mut sock,
        &mut state,
        100,
        |_| false,
    );

    // Pump compositor to register the dock and process its buffer
    for _ in 0..20 {
        sock.poll_clients(&mut state).unwrap();
        sock.send_frame_callbacks(Some(sankasi_compositor::backend::Presented::now(0)), &[]);
        std::thread::sleep(Duration::from_millis(2));
    }

    // 3. Verify hit-testing: the point (960, 1040) is inside both the dock (Top) and
    //    the bottom surface (Bottom, full anchor). The dock should win because:
    //    - It has a higher layer (Top > Bottom)
    //    - The bottom surface has no committed buffer (client_drawn == false)
    let hit = sankasi_compositor::shell::pointer_surface_at(&state, 960.0, 1040.0);
    assert!(
        hit.is_some(),
        "pointer_surface_at should find a surface at (960, 1040)"
    );
    let (hit_id, _geom) = hit.unwrap();

    // Find the dock's surface ID: it's the Top-layer one
    let dock_id = state
        .shell_surfaces
        .values()
        .find(|s| s.kind == sankasi_compositor::state::ShellKind::Dock)
        .map(|s| s.id)
        .expect("dock surface should exist");
    let bottom_id = state
        .shell_surfaces
        .values()
        .find(|s| s.kind == sankasi_compositor::state::ShellKind::DesktopSurface)
        .map(|s| s.id)
        .expect("desktop surface should exist");

    assert_eq!(
        hit_id, dock_id,
        "click at (960, 1040) should go to the dock (id={}), not the unmapped bottom surface (id={})",
        dock_id.0, bottom_id.0
    );

    // Also verify the bottom surface has client_drawn == false
    let bottom_ss = state.shell_surfaces.get(&bottom_id).unwrap();
    assert!(
        !bottom_ss.client_drawn,
        "unmapped bottom surface should have client_drawn=false"
    );

    let _ = std::fs::remove_dir_all(&dir);
}