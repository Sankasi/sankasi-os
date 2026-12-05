//! URGENT: prove on the compositor side that a full-anchor Bottom layer surface
//! (the Files --plane desktop configuration) gets configured, commits a buffer,
//! and the compositor stores its pixels with client_drawn = true. This is the
//! exact failure mode on the owner PC: the surface never draws, so no folders show.
//! Pairs with w153 (client-side flush fix).
#![cfg(feature = "wayland")]
use sankasi_compositor::state::{CompositorState, OutputConfig, ShellKind};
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

const OUT: (u32, u32) = (1920, 1080);

/// A full-anchor Bottom layer surface with namespace "org.sankasi.files" (the desktop plane)
/// receives configure, commits a non-zero buffer, and the compositor stores its pixels
/// with client_drawn = true — proving the surface maps on the compositor side.
/// DG12: the client must be trusted with desktop_plane=true for the compositor to accept
/// its DesktopSurface; this test uses insert_trusted_with to simulate that trust path.
#[test]
fn desktop_bottom_layer_maps_on_compositor_side() {
    let dir = std::env::temp_dir().join(format!("sankasi-desktop-maps-{}", std::process::id()));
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

    let (done_tx, done_rx) = mpsc::channel::<bool>();
    let client_thread = std::thread::spawn(move || {
        let conn = Connection::from_socket(theirs).unwrap();
        let mut q = conn.new_event_queue();
        let qh = q.handle();
        conn.display().get_registry(&qh, ());
        let mut c = Client::default();
        q.roundtrip(&mut c).unwrap();

        let surface = c.compositor.as_ref().unwrap().create_surface(&qh, ());
        let l = c.layer_shell.clone().unwrap().get_layer_surface(
            &surface,
            None,
            shell::Layer::Bottom,
            "org.sankasi.files".into(),
            &qh,
            (),
        );
        // Full anchor: all four edges, size 0x0 — exactly the desktop plane config
        l.set_anchor(
            lsurf::Anchor::Top | lsurf::Anchor::Bottom | lsurf::Anchor::Left | lsurf::Anchor::Right,
        );
        l.set_size(0, 0);
        l.set_exclusive_zone(0);
        surface.commit();
        let _ = conn.flush();

        // Wait for configure
        let t0 = Instant::now();
        while !c.configured && t0.elapsed() < Duration::from_secs(5) {
            q.blocking_dispatch(&mut c).unwrap();
        }
        if !c.configured {
            done_tx.send(false).unwrap();
            return;
        }

        // Commit a non-zero buffer at the configured size to prove mapping
        let (w, h) = c.configure_size;
        let bw = w.max(1) as i32;
        let bh = h.max(1) as i32;
        let f = tempfile::tempfile().unwrap();
        let len = (bw * bh * 4) as u64;
        f.set_len(len).unwrap();
        // Write a distinctive non-zero pixel pattern so we can verify content
        use std::io::{Seek, SeekFrom, Write};
        let mut buf = vec![0u8; len as usize];
        // Fill with a recognizable pattern: ARGB 0xFF_44_88_CC (opaque blue-ish)
        for chunk in buf.as_chunks_mut::<4>().0 {
            chunk[0] = 0xCC; // B
            chunk[1] = 0x88; // G
            chunk[2] = 0x44; // R
            chunk[3] = 0xFF; // A
        }
        let mut f2 = f.try_clone().unwrap();
        f2.seek(SeekFrom::Start(0)).unwrap();
        f2.write_all(&buf).unwrap();
        f2.flush().unwrap();

        let pool = c
            .shm
            .as_ref()
            .unwrap()
            .create_pool(f.as_fd(), bw * bh * 4, &qh, ());
        let buffer = pool.create_buffer(0, bw, bh, bw * 4, wl_shm::Format::Argb8888, &qh, ());
        surface.attach(Some(&buffer), 0, 0);
        surface.damage(0, 0, bw, bh);
        surface.commit();
        let _ = conn.flush();
        q.roundtrip(&mut c).unwrap();
        done_tx.send(true).unwrap();

        // Keep alive so compositor processes the buffer
        std::thread::sleep(Duration::from_millis(200));
    });

    // Pump the compositor until the client completes or timeout
    let t0 = Instant::now();
    let mut client_done = false;
    let mut client_mapped = false;
    while t0.elapsed() < Duration::from_secs(10) {
        sock.poll_clients(&mut state).unwrap();
        sock.send_frame_callbacks(Some(sankasi_compositor::backend::Presented::now(0)), &[]);
        if let Ok(mapped) = done_rx.try_recv() {
            client_done = true;
            client_mapped = mapped;
            break;
        }
        std::thread::sleep(Duration::from_millis(2));
    }

    assert!(client_done, "client did not complete within timeout");
    assert!(client_mapped, "client did not receive configure");

    // THE KEY ASSERTION: find the DesktopSurface shell surface in compositor state
    // and verify it has stored pixels and client_drawn = true.
    let desktop_surfaces: Vec<_> = state
        .shell_surfaces
        .values()
        .filter(|s| s.kind == ShellKind::DesktopSurface)
        .collect();

    assert!(
        !desktop_surfaces.is_empty(),
        "no DesktopSurface found in compositor state after client committed a buffer"
    );

    let ds = &desktop_surfaces[0];
    assert!(
        ds.client_drawn,
        "DesktopSurface.client_drawn must be true after buffer commit; \
         without this the surface never receives input or renders"
    );
    assert!(
        ds.client_pixels.is_some(),
        "DesktopSurface.client_pixels must be Some after buffer commit; \
         without stored pixels the surface draws nothing"
    );
    let px = ds.client_pixels.as_ref().unwrap();
    assert_eq!(px.width, OUT.0, "stored buffer width must match output");
    assert_eq!(px.height, OUT.1, "stored buffer height must match output");
    // Verify the non-zero pixel pattern was stored. The compositor converts
    // ARGB8888 shm to RGBA internally, so R=0x44 G=0x88 B=0xCC A=0xFF.
    assert!(
        px.pixels.len() >= 4,
        "stored buffer must have at least one pixel"
    );
    assert_eq!(
        &px.pixels[0..4],
        &[0x44, 0x88, 0xCC, 0xFF],
        "stored pixel content must be non-zero and opaque after buffer commit"
    );

    client_thread.join().unwrap();
    let _ = std::fs::remove_dir_all(&dir);
}