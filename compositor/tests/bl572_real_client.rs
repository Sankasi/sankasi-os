//! BL572: initial SHM commit and later client resize stay on the workspace's monitor.
#![cfg(feature = "wayland")]
use sankasi_compositor::{
    state::{CompositorState, OutputConfig, OutputId, OutputInfo, WindowId},
    wayland_socket::WaylandSocket,
    windows,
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
use wayland_protocols::xdg::shell::client::{xdg_surface, xdg_toplevel, xdg_wm_base};
#[derive(Default)]
struct Client {
    compositor: Option<wl_compositor::WlCompositor>,
    shm: Option<wl_shm::WlShm>,
    wm: Option<xdg_wm_base::XdgWmBase>,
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
fn bl572_real_floating_client_first_frame_and_resize_honor_workspace_output() {
    let temp = tempfile::tempdir().unwrap();
    std::env::set_var("XDG_RUNTIME_DIR", temp.path());
    let primary = OutputConfig {
        physical_size: (1280, 720),
        scale: 1.0,
        ..Default::default()
    };
    let secondary = OutputConfig {
        physical_size: (1600, 1200),
        scale: 2.0,
        ..Default::default()
    };
    let mut s = CompositorState::new(primary.clone());
    s.outputs.push(OutputInfo {
        id: OutputId(99),
        config: secondary.clone(),
        position: (1280, 0),
        active: true,
        primary: false,
    });
    s.pane.set_workspace_output(1, Some(99));
    s.pane.switch_workspace(1);
    let mut sock = WaylandSocket::bind_with_output(&primary).unwrap();
    sock.add_output(&secondary, (1280, 0));
    let (a, b) = UnixStream::pair().unwrap();
    sock.insert_client_as_for_tests(a, false, false).unwrap();
    let conn = Connection::from_socket(b).unwrap();
    let mut q = conn.new_event_queue();
    let qh = q.handle();
    conn.display().get_registry(&qh, ());
    let mut c = Client::default();
    let start = Instant::now();
    while c.wm.is_none() {
        pump(&conn, &mut q, &mut c, &mut sock, &mut s);
        assert!(start.elapsed() < Duration::from_secs(5));
    }
    let surface = c.compositor.as_ref().unwrap().create_surface(&qh, ());
    let xs = c.wm.as_ref().unwrap().get_xdg_surface(&surface, &qh, ());
    let top = xs.get_toplevel(&qh, ());
    top.set_app_id("bl572.real-client".into());
    top.unset_maximized();
    surface.commit();
    let start = Instant::now();
    while !c.configured {
        pump(&conn, &mut q, &mut c, &mut sock, &mut s);
        assert!(start.elapsed() < Duration::from_secs(5));
    }
    let mut window = None;
    for (width, height) in [(240, 180), (600, 280)] {
        let file = tempfile::tempfile().unwrap();
        (&file)
            .write_all(&[200, 80, 30, 255].repeat((width * height) as usize))
            .unwrap();
        let pool = c
            .shm
            .as_ref()
            .unwrap()
            .create_pool(file.as_fd(), width * height * 4, &qh, ());
        let buffer = pool.create_buffer(
            0,
            width,
            height,
            width * 4,
            wl_shm::Format::Argb8888,
            &qh,
            (),
        );
        surface.attach(Some(&buffer), 0, 0);
        surface.damage_buffer(0, 0, width, height);
        surface.commit();
        let start = Instant::now();
        let id = loop {
            pump(&conn, &mut q, &mut c, &mut sock, &mut s);
            if let Some((id, _)) = s.windows.iter().find(|(_, w)| {
                w.app_id == "bl572.real-client"
                    && w.client_pixels
                        .as_ref()
                        .is_some_and(|p| p.width == width as u32 && p.height == height as u32)
            }) {
                break *id;
            }
            assert!(
                start.elapsed() < Duration::from_secs(5),
                "client commit did not arrive"
            );
        };
        window = Some(id);
        let w = &s.windows[&id];
        assert!(
            !w.maximized,
            "the fixture must exercise floating-client placement"
        );
        assert_eq!(windows::window_workspace(&s, id), 1);
        assert_eq!(s.window_output[&id], 1);
        assert!(
            w.geometry.x >= 1280 && w.geometry.x + w.geometry.width as i32 <= 2080,
            "client commit recentered on wrong output: {:?}",
            w.geometry
        );
        assert_eq!(
            &w.client_pixels.as_ref().unwrap().pixels[..4],
            &[30, 80, 200, 255]
        );
    }
    let id: WindowId = window.unwrap();
    assert_eq!(s.windows[&id].geometry.width, 600);
}
