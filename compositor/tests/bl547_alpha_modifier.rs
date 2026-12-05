//! Real Wayland requests, committed surface state and measured headless pixels.
#![cfg(feature = "wayland")]
use sankasi_compositor::{
    state::{CompositorState, OutputConfig},
    wayland_socket::WaylandSocket,
    window_opacity, windows,
};
use std::{
    io::Write,
    os::{fd::AsFd, unix::net::UnixStream},
    time::{Duration, Instant},
};
use wayland_client::{
    delegate_noop,
    protocol::{wl_buffer, wl_compositor, wl_registry, wl_shm, wl_shm_pool, wl_surface},
    Connection, Dispatch, EventQueue, QueueHandle,
};
use wayland_protocols::{
    wp::alpha_modifier::v1::client::{wp_alpha_modifier_surface_v1, wp_alpha_modifier_v1},
    xdg::shell::client::{xdg_surface, xdg_toplevel, xdg_wm_base},
};

#[derive(Default)]
struct Client {
    compositor: Option<wl_compositor::WlCompositor>,
    shm: Option<wl_shm::WlShm>,
    wm: Option<xdg_wm_base::XdgWmBase>,
    alpha: Option<wp_alpha_modifier_v1::WpAlphaModifierV1>,
    configured: bool,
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
            name, interface, ..
        } = e
        {
            match interface.as_str() {
                "wl_compositor" => s.compositor = Some(r.bind(name, 4, q, ())),
                "wl_shm" => s.shm = Some(r.bind(name, 1, q, ())),
                "xdg_wm_base" => s.wm = Some(r.bind(name, 1, q, ())),
                "wp_alpha_modifier_v1" => s.alpha = Some(r.bind(name, 1, q, ())),
                _ => {}
            }
        }
    }
}
impl Dispatch<xdg_wm_base::XdgWmBase, ()> for Client {
    fn event(
        _: &mut Self,
        w: &xdg_wm_base::XdgWmBase,
        e: xdg_wm_base::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        if let xdg_wm_base::Event::Ping { serial } = e {
            w.pong(serial);
        }
    }
}
impl Dispatch<xdg_surface::XdgSurface, ()> for Client {
    fn event(
        s: &mut Self,
        x: &xdg_surface::XdgSurface,
        e: xdg_surface::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        if let xdg_surface::Event::Configure { serial } = e {
            x.ack_configure(serial);
            s.configured = true;
        }
    }
}
delegate_noop!(Client: ignore wl_compositor::WlCompositor);
delegate_noop!(Client: ignore wl_shm::WlShm);
delegate_noop!(Client: ignore wl_shm_pool::WlShmPool);
delegate_noop!(Client: ignore wl_buffer::WlBuffer);
delegate_noop!(Client: ignore wl_surface::WlSurface);
delegate_noop!(Client: ignore xdg_toplevel::XdgToplevel);
delegate_noop!(Client: ignore wp_alpha_modifier_v1::WpAlphaModifierV1);
delegate_noop!(Client: ignore wp_alpha_modifier_surface_v1::WpAlphaModifierSurfaceV1);

fn pump(
    conn: &Connection,
    q: &mut EventQueue<Client>,
    c: &mut Client,
    sock: &mut WaylandSocket,
    s: &mut CompositorState,
) {
    conn.flush().unwrap();
    sock.poll_clients(s).unwrap();
    if let Some(g) = q.prepare_read() {
        let _ = g.read();
    }
    q.dispatch_pending(c).unwrap();
}

#[test]
fn bl547_protocol_is_opt_in_and_commit_destroy_change_pixels_without_new_buffer() {
    let dir = tempfile::tempdir().unwrap();
    std::env::set_var("XDG_RUNTIME_DIR", dir.path());
    std::env::remove_var("SANKASI_WINDOW_ALPHA_MODIFIER");
    let out = OutputConfig {
        physical_size: (800, 600),
        scale: 1.0,
        ..Default::default()
    };
    // Default registration is off pending coordinator GPU validation.
    {
        let mut s = CompositorState::new(out.clone());
        let mut sock = WaylandSocket::bind_with_output(&out).unwrap();
        let (a, b) = UnixStream::pair().unwrap();
        sock.insert_client_as_for_tests(a, false, false).unwrap();
        let conn = Connection::from_socket(b).unwrap();
        let mut q = conn.new_event_queue();
        conn.display().get_registry(&q.handle(), ());
        let mut c = Client::default();
        pump(&conn, &mut q, &mut c, &mut sock, &mut s);
        assert!(c.compositor.is_some());
        assert!(c.alpha.is_none());
    }
    std::env::set_var("SANKASI_WINDOW_ALPHA_MODIFIER", "1");
    let mut s = CompositorState::new(out.clone());
    let mut sock = WaylandSocket::bind_with_output(&out).unwrap();
    let (a, b) = UnixStream::pair().unwrap();
    sock.insert_client_as_for_tests(a, false, false).unwrap();
    let conn = Connection::from_socket(b).unwrap();
    let mut q = conn.new_event_queue();
    let qh = q.handle();
    conn.display().get_registry(&qh, ());
    let mut c = Client::default();
    pump(&conn, &mut q, &mut c, &mut sock, &mut s);
    let surf = c.compositor.as_ref().unwrap().create_surface(&qh, ());
    let xs = c.wm.as_ref().unwrap().get_xdg_surface(&surf, &qh, ());
    let top = xs.get_toplevel(&qh, ());
    top.set_app_id("bl547-protocol".into());
    let alpha = c
        .alpha
        .as_ref()
        .expect("opt-in alpha global")
        .get_surface(&surf, &qh, ());
    surf.commit();
    let start = Instant::now();
    while !c.configured {
        pump(&conn, &mut q, &mut c, &mut sock, &mut s);
        assert!(start.elapsed() < Duration::from_secs(5));
    }
    let file = tempfile::tempfile().unwrap();
    // ARGB8888 is BGRA in little-endian memory; opaque red.
    (&file)
        .write_all(&[0, 0, 200, 255].repeat(120 * 100))
        .unwrap();
    let pool = c
        .shm
        .as_ref()
        .unwrap()
        .create_pool(file.as_fd(), 120 * 100 * 4, &qh, ());
    let buf = pool.create_buffer(0, 120, 100, 120 * 4, wl_shm::Format::Argb8888, &qh, ());
    surf.attach(Some(&buf), 0, 0);
    surf.damage_buffer(0, 0, 120, 100);
    surf.commit();
    let start = Instant::now();
    let id = loop {
        pump(&conn, &mut q, &mut c, &mut sock, &mut s);
        if let Some((id, _)) = s
            .windows
            .iter()
            .find(|(_, w)| w.app_id == "bl547-protocol" && w.client_pixels.is_some())
        {
            break *id;
        }
        assert!(
            start.elapsed() < Duration::from_secs(5),
            "client did not map"
        );
    };
    let seq = s.windows[&id].client_seq;
    let measure = |s: &mut CompositorState| {
        s.motion.active.clear();
        s.motion.ghosts.clear();
        let ws = s.windows.get_mut(&id).unwrap();
        ws.focus_t = None;
        let rect = ws.geometry;
        let mut frame = [20, 40, 80, 255].repeat(800 * 600);
        windows::motion::draw_windows(&mut frame, 800, 600, s, 1, true);
        let i = (((rect.y as u32 + rect.height / 2) * 800 + rect.x as u32 + rect.width / 2) * 4)
            as usize;
        <[u8; 4]>::try_from(&frame[i..i + 4]).unwrap()
    };
    assert_eq!(measure(&mut s), [200, 0, 0, 255]);
    alpha.set_multiplier(u32::MAX / 2);
    pump(&conn, &mut q, &mut c, &mut sock, &mut s);
    assert_eq!(
        window_opacity::for_window(&s, id),
        1.0,
        "pending state must not leak before commit"
    );
    surf.commit();
    pump(&conn, &mut q, &mut c, &mut sock, &mut s);
    assert!((window_opacity::for_window(&s, id) - 0.5).abs() < 1e-8);
    assert_eq!(measure(&mut s), [110, 20, 40, 255]);
    assert_eq!(
        s.windows[&id].client_seq, seq,
        "alpha-only commit needs no replacement buffer"
    );
    // Policy and the protocol multiply, rather than replace each other.
    window_opacity::apply_rules(
        &mut s,
        &std::collections::HashMap::from([("bl547-protocol".into(), 0.5)]),
    );
    assert_eq!(measure(&mut s), [64, 29, 59, 255]);
    alpha.destroy();
    pump(&conn, &mut q, &mut c, &mut sock, &mut s);
    assert!(
        window_opacity::for_window(&s, id) < 0.3,
        "destroy also waits for a commit"
    );
    surf.commit();
    pump(&conn, &mut q, &mut c, &mut sock, &mut s);
    assert_eq!(window_opacity::for_window(&s, id), 0.5);
    window_opacity::apply_rules(&mut s, &Default::default());
    // BL3705: clearing a rule fades the window to its new value (BL2028, light.fade), so the final pixels are read once the fade has run
    window_opacity::settle_scene(&mut s);
    assert_eq!(measure(&mut s), [200, 0, 0, 255]);
    std::env::remove_var("SANKASI_WINDOW_ALPHA_MODIFIER");
}
