//! BL872: a toplevel whose only buffer is 1x1 is not mapped. wl-clipboard, on a compositor without a data-control protocol, makes
//! exactly such a surface to own the selection; it showed as a maximized, empty window titled "wl-clipboard". Such a window is kept
//! out of sight (minimized: no frame, nothing in the bar or the switcher) until it shows a real buffer.
#![cfg(feature = "wayland")]
use sankasi_compositor::state::{CompositorState, OutputConfig};
use sankasi_compositor::wayland_socket::WaylandSocket;
use std::os::fd::AsFd;
use std::os::unix::net::UnixStream;
use std::time::{Duration, Instant};
use wayland_client::protocol::{wl_buffer, wl_callback, wl_compositor, wl_registry, wl_shm, wl_shm_pool, wl_surface};
use wayland_client::{delegate_noop, Connection, Dispatch, QueueHandle};
use wayland_protocols::xdg::shell::client::{xdg_surface, xdg_toplevel, xdg_wm_base};

#[derive(Default)]
struct C {
    compositor: Option<wl_compositor::WlCompositor>,
    shm: Option<wl_shm::WlShm>,
    wm: Option<xdg_wm_base::XdgWmBase>,
    configured: bool,
}

impl Dispatch<wl_registry::WlRegistry, ()> for C {
    fn event(s: &mut Self, r: &wl_registry::WlRegistry, e: wl_registry::Event, _: &(), _: &Connection, qh: &QueueHandle<Self>) {
        if let wl_registry::Event::Global { name, interface, .. } = e {
            match interface.as_str() {
                "wl_compositor" => s.compositor = Some(r.bind(name, 4, qh, ())),
                "wl_shm" => s.shm = Some(r.bind(name, 1, qh, ())),
                "xdg_wm_base" => s.wm = Some(r.bind(name, 1, qh, ())),
                _ => {}
            }
        }
    }
}
impl Dispatch<xdg_wm_base::XdgWmBase, ()> for C {
    fn event(_: &mut Self, wm: &xdg_wm_base::XdgWmBase, e: xdg_wm_base::Event, _: &(), _: &Connection, _: &QueueHandle<Self>) {
        if let xdg_wm_base::Event::Ping { serial } = e {
            wm.pong(serial);
        }
    }
}
impl Dispatch<xdg_surface::XdgSurface, ()> for C {
    fn event(s: &mut Self, x: &xdg_surface::XdgSurface, e: xdg_surface::Event, _: &(), _: &Connection, _: &QueueHandle<Self>) {
        if let xdg_surface::Event::Configure { serial } = e {
            x.ack_configure(serial);
            s.configured = true;
        }
    }
}
delegate_noop!(C: ignore wl_compositor::WlCompositor);
delegate_noop!(C: ignore wl_surface::WlSurface);
delegate_noop!(C: ignore wl_shm::WlShm);
delegate_noop!(C: ignore wl_shm_pool::WlShmPool);
delegate_noop!(C: ignore wl_buffer::WlBuffer);
delegate_noop!(C: ignore wl_callback::WlCallback);
delegate_noop!(C: ignore xdg_toplevel::XdgToplevel);

fn pump(sock: &mut WaylandSocket, state: &mut CompositorState, ms: u64) {
    let t0 = Instant::now();
    while t0.elapsed() < Duration::from_millis(ms) {
        sock.poll_clients(state).unwrap();
        sock.drain_pending_buffers(state);
        std::thread::sleep(Duration::from_millis(4));
    }
}

#[test]
fn a_toplevel_with_a_one_pixel_buffer_is_not_mapped_until_it_shows_something_bigger() {
    let dir = std::env::temp_dir().join(format!("bl872-tiny-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    std::env::set_var("XDG_RUNTIME_DIR", &dir);
    let out = OutputConfig {
        name: "HEADLESS-1".into(),
        physical_size: (1280, 800),
        scale: 1.0,
        refresh_hz: 60,
        transform: sankasi_compositor::output::Transform::Normal,
        ..Default::default()
    };
    let mut state = CompositorState::new(out.clone());
    let mut sock = WaylandSocket::bind_with_output(&out).unwrap();
    let (ours, theirs) = UnixStream::pair().unwrap();
    sock.insert_client_as_for_tests(ours, false, false).unwrap();
    let conn = Connection::from_socket(theirs).unwrap();
    let mut q = conn.new_event_queue();
    let qh = q.handle();
    conn.display().get_registry(&qh, ());
    let mut c = C::default();
    let t0 = Instant::now();
    while c.compositor.is_none() || c.shm.is_none() || c.wm.is_none() {
        conn.flush().unwrap();
        sock.poll_clients(&mut state).unwrap();
        if let Some(g) = q.prepare_read() {
            let _ = g.read();
        }
        q.dispatch_pending(&mut c).unwrap();
        assert!(t0.elapsed() < Duration::from_secs(10), "no globals");
    }
    let surface = c.compositor.as_ref().unwrap().create_surface(&qh, ());
    let xs = c.wm.as_ref().unwrap().get_xdg_surface(&surface, &qh, ());
    let top = xs.get_toplevel(&qh, ());
    top.set_title("wl-clipboard".into());
    top.set_app_id("wl-clipboard".into());
    surface.commit();
    let t0 = Instant::now();
    while !c.configured {
        conn.flush().unwrap();
        sock.poll_clients(&mut state).unwrap();
        if let Some(g) = q.prepare_read() {
            let _ = g.read();
        }
        q.dispatch_pending(&mut c).unwrap();
        assert!(t0.elapsed() < Duration::from_secs(10), "no configure");
    }
    // a buffer of w x h pixels on the surface
    let attach = |c: &C, w: i32, h: i32| {
        let f = tempfile::tempfile().unwrap();
        f.set_len((w * h * 4) as u64).unwrap();
        let pool = c.shm.as_ref().unwrap().create_pool(f.as_fd(), w * h * 4, &qh, ());
        let buf = pool.create_buffer(0, w, h, w * 4, wl_shm::Format::Argb8888, &qh, ());
        surface.attach(Some(&buf), 0, 0);
        surface.commit();
    };
    attach(&c, 1, 1);
    conn.flush().unwrap();
    let mut seen = false;
    for _ in 0..60 {
        sock.poll_clients(&mut state).unwrap();
        sock.drain_pending_buffers(&mut state);
        if let Some(g) = q.prepare_read() {
            let _ = g.read();
        }
        q.dispatch_pending(&mut c).unwrap();
        if !state.windows.is_empty() {
            seen = true;
            break;
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    assert!(seen, "the toplevel exists in the compositor's state");
    pump(&mut sock, &mut state, 400);
    let w = state.windows.values().next().unwrap();
    assert!(w.minimized, "a 1x1 toplevel is not mapped (kept out of sight): {:?}", (w.minimized, w.maximized, &w.app_id));
    // ...and it appears as soon as it shows a real buffer
    attach(&c, 200, 120);
    conn.flush().unwrap();
    for _ in 0..60 {
        sock.poll_clients(&mut state).unwrap();
        sock.drain_pending_buffers(&mut state);
        if let Some(g) = q.prepare_read() {
            let _ = g.read();
        }
        q.dispatch_pending(&mut c).unwrap();
        std::thread::sleep(Duration::from_millis(10));
    }
    let w = state.windows.values().next().unwrap();
    assert!(!w.minimized, "a window that shows a real buffer is mapped");
    let _ = std::fs::remove_dir_all(&dir);
}
