//! w153: a full-anchor Bottom layer surface (the desktop overlay) receives its initial configure
//! with the output's dimensions and can commit a buffer, proving the client-side flush fix works.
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
use wayland_protocols_wlr::layer_shell::v1::client::{
    zwlr_layer_shell_v1 as shell, zwlr_layer_surface_v1 as lsurf,
};

#[derive(Default)]
struct Client {
    compositor: Option<wl_compositor::WlCompositor>,
    shm: Option<wl_shm::WlShm>,
    layer_shell: Option<shell::ZwlrLayerShellV1>,
    configured: Vec<(u32, u32)>,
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
            s.configured.push((width, height));
        }
    }
}

delegate_noop!(Client: ignore wl_compositor::WlCompositor);
delegate_noop!(Client: ignore wl_surface::WlSurface);
delegate_noop!(Client: ignore wl_shm::WlShm);
delegate_noop!(Client: ignore wl_shm_pool::WlShmPool);
delegate_noop!(Client: ignore wl_buffer::WlBuffer);
delegate_noop!(Client: ignore shell::ZwlrLayerShellV1);

const OUT: (u32, u32) = (1920, 1080);

/// DG12: the client must be trusted with desktop_plane=true for the compositor to accept
/// its DesktopSurface/Wallpaper layer surfaces; this test uses insert_trusted_with to
/// simulate that trust path.
#[test]
fn full_anchor_bottom_layer_surface_receives_configure_and_commits() {
    let dir = std::env::temp_dir().join(format!("sankasi-w153-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    std::env::set_var("XDG_RUNTIME_DIR", &dir);
    let out = OutputConfig {
        name: "HEADLESS-1".into(),
        physical_size: OUT,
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

    let (ready_tx, ready_rx) = mpsc::channel::<(u32, u32)>();
    let client = std::thread::spawn(move || {
        let conn = Connection::from_socket(theirs).unwrap();
        let mut q = conn.new_event_queue();
        let qh = q.handle();
        conn.display().get_registry(&qh, ());
        let mut c = Client::default();
        q.roundtrip(&mut c).unwrap();
        let ls = c
            .layer_shell
            .clone()
            .expect("compositor offers zwlr_layer_shell_v1");
        use lsurf::Anchor as A;
        // Full-anchor Bottom layer surface: the desktop overlay configuration
        let surface = c.compositor.as_ref().unwrap().create_surface(&qh, ());
        let l = ls.get_layer_surface(
            &surface,
            None,
            shell::Layer::Bottom,
            "desktop".into(),
            &qh,
            (),
        );
        l.set_anchor(A::Top | A::Bottom | A::Left | A::Right);
        l.set_size(0, 0); // full-anchor: compositor provides size
        l.set_exclusive_zone(0);
        surface.commit();
        // Flush immediately after commit so the compositor receives it before we block
        let _ = conn.flush();
        // Wait for configure
        while c.configured.is_empty() {
            q.blocking_dispatch(&mut c).unwrap();
        }
        let (cw, ch) = c.configured[0];
        // Commit a buffer to prove the surface is mapped
        let bw = cw.max(1) as i32;
        let bh = ch.max(1) as i32;
        let f = tempfile::tempfile().unwrap();
        f.set_len((bw * bh * 4) as u64).unwrap();
        let pool = c
            .shm
            .as_ref()
            .unwrap()
            .create_pool(f.as_fd(), bw * bh * 4, &qh, ());
        let buf = pool.create_buffer(0, bw, bh, bw * 4, wl_shm::Format::Argb8888, &qh, ());
        surface.attach(Some(&buf), 0, 0);
        surface.commit();
        q.roundtrip(&mut c).unwrap();
        ready_tx.send((cw, ch)).unwrap();
    });

    // Pump until client reports configure size
    let t0 = Instant::now();
    let configured_size = loop {
        sock.poll_clients(&mut state).unwrap();
        if let Ok(sz) = ready_rx.try_recv() {
            break sz;
        }
        assert!(
            t0.elapsed() < Duration::from_secs(10),
            "client did not receive configure"
        );
        std::thread::sleep(Duration::from_millis(2));
    };

    // The full-anchor Bottom surface must receive the output's full dimensions.
    // This proves the client-side flush fix (w153) delivers configure before epoll_wait.
    assert_eq!(
        configured_size, OUT,
        "full-anchor Bottom surface gets output size"
    );

    client.join().unwrap();
}