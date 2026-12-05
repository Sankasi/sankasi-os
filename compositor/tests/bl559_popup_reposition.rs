//! BL559: real Wayland positioner requests are constrained and reposition tokens acknowledged.
#![cfg(feature = "wayland")]

use sankasi_compositor::state::{CompositorState, OutputConfig};
use sankasi_compositor::wayland_socket::WaylandSocket;
use std::os::fd::AsFd;
use std::sync::mpsc;
use std::time::{Duration, Instant};
use wayland_client::protocol::{
    wl_buffer, wl_callback, wl_compositor, wl_registry, wl_shm, wl_shm_pool, wl_surface,
};
use wayland_client::{delegate_noop, Connection, Dispatch, QueueHandle};
use wayland_protocols::xdg::shell::client::{
    xdg_popup, xdg_positioner, xdg_surface, xdg_toplevel, xdg_wm_base,
};

#[derive(Default)]
struct Client {
    compositor: Option<wl_compositor::WlCompositor>,
    shm: Option<wl_shm::WlShm>,
    wm: Option<xdg_wm_base::XdgWmBase>,
    configured_count: u32,
    popup_configures: Vec<(i32, i32, i32, i32)>,
    repositioned: Vec<u32>,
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
impl Dispatch<xdg_popup::XdgPopup, ()> for Client {
    fn event(
        s: &mut Self,
        _: &xdg_popup::XdgPopup,
        e: xdg_popup::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        match e {
            xdg_popup::Event::Configure {
                x,
                y,
                width,
                height,
            } => {
                s.popup_configures.push((x, y, width, height));
            }
            xdg_popup::Event::Repositioned { token } => s.repositioned.push(token),
            _ => {}
        }
    }
}
delegate_noop!(Client: ignore xdg_positioner::XdgPositioner);
delegate_noop!(Client: ignore wl_callback::WlCallback);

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
    top.set_app_id(format!("leak-win-{}", idx));
    surface.commit();
    (surface, xs, top)
}

fn commit_small_buffer(
    c: &mut Client,
    q: &mut wayland_client::EventQueue<Client>,
    qh: &QueueHandle<Client>,
    surface: &wl_surface::WlSurface,
) {
    let f = tempfile::tempfile().unwrap();
    f.set_len(64 * 48 * 4).unwrap();
    let pool = c
        .shm
        .as_ref()
        .unwrap()
        .create_pool(f.as_fd(), 64 * 48 * 4, qh, ());
    let buf = pool.create_buffer(0, 64, 48, 256, wl_shm::Format::Argb8888, qh, ());
    surface.attach(Some(&buf), 0, 0);
    surface.damage_buffer(0, 0, 64, 48);
    surface.commit();
    let _ = q.flush();
    let _ = q.dispatch_pending(c);
}

#[test]
fn bottom_right_popup_flips_then_slides_on_reposition() {
    std::env::set_var(
        "SANKASI_WAYLAND_SOCKET",
        format!("bl559-{}", std::process::id()),
    );
    let output = OutputConfig {
        name: "BL559".into(),
        physical_size: (1280, 720),
        scale: 1.0,
        refresh_hz: 60,
        transform: sankasi_compositor::output::Transform::Normal,
    };
    let mut state = CompositorState::new(output.clone());
    let mut socket = WaylandSocket::bind_with_output(&output).unwrap();
    let (server, client) = std::os::unix::net::UnixStream::pair().unwrap();
    socket
        .insert_client_as_for_tests(server, true, false)
        .unwrap();
    let (ready_tx, ready_rx) = mpsc::channel();
    let (continue_tx, continue_rx) = mpsc::channel();
    let (result_tx, result_rx) = mpsc::channel();
    let thread = std::thread::spawn(move || {
        let (_, mut q, qh, mut c) = connect(client);
        let (surface, xs, _top) = make_window(&c, &qh, 0);
        q.roundtrip(&mut c).unwrap();
        commit_small_buffer(&mut c, &mut q, &qh, &surface);
        q.roundtrip(&mut c).unwrap();
        ready_tx.send(()).unwrap();
        continue_rx.recv_timeout(Duration::from_secs(10)).unwrap();

        let popup_surface = c.compositor.as_ref().unwrap().create_surface(&qh, ());
        let popup_xs =
            c.wm.as_ref()
                .unwrap()
                .get_xdg_surface(&popup_surface, &qh, ());
        let pos = c.wm.as_ref().unwrap().create_positioner(&qh, ());
        pos.set_size(400, 300);
        pos.set_anchor_rect(63, 47, 1, 1);
        pos.set_anchor(xdg_positioner::Anchor::BottomRight);
        pos.set_gravity(xdg_positioner::Gravity::BottomRight);
        pos.set_constraint_adjustment(
            xdg_positioner::ConstraintAdjustment::FlipX
                | xdg_positioner::ConstraintAdjustment::FlipY,
        );
        let popup = popup_xs.get_popup(Some(&xs), &pos, &qh, ());
        popup_surface.commit();
        q.roundtrip(&mut c).unwrap();
        while c.popup_configures.is_empty() {
            q.blocking_dispatch(&mut c).unwrap();
        }
        assert_eq!(c.popup_configures.len(), 1);
        let flipped = c.popup_configures[0];
        assert_eq!(flipped, (-337, -253, 400, 300));
        commit_small_buffer(&mut c, &mut q, &qh, &popup_surface);
        q.roundtrip(&mut c).unwrap();

        pos.set_constraint_adjustment(
            xdg_positioner::ConstraintAdjustment::SlideX
                | xdg_positioner::ConstraintAdjustment::SlideY,
        );
        popup.reposition(&pos, 559);
        q.roundtrip(&mut c).unwrap();
        while c.popup_configures.len() < 2 {
            q.blocking_dispatch(&mut c).unwrap();
        }
        assert_eq!(c.repositioned, vec![559]);
        assert_eq!(c.popup_configures.len(), 2);
        assert_eq!(c.popup_configures[1], (-120, -80, 400, 300));
        for &(x, y, w, h) in &c.popup_configures {
            assert!(1000 + x >= 0 && 500 + y >= 0);
            assert!(1000 + x + w <= 1280 && 500 + y + h <= 720);
        }
        result_tx.send(()).unwrap();
        continue_rx.recv_timeout(Duration::from_secs(10)).unwrap();
    });
    let deadline = Instant::now() + Duration::from_secs(15);
    loop {
        socket.poll_clients(&mut state).unwrap();
        if ready_rx.try_recv().is_ok() {
            let parent = state.windows.values_mut().next().expect("mapped parent");
            parent.geometry.x = 1000;
            parent.geometry.y = 500;
            continue_tx.send(()).unwrap();
        }
        if result_rx.try_recv().is_ok() {
            break;
        }
        assert!(!thread.is_finished(), "Wayland client failed");
        assert!(
            Instant::now() < deadline,
            "popup configure/reposition timed out"
        );
        std::thread::sleep(Duration::from_millis(1));
    }
    let parent = state.windows.values().next().unwrap();
    assert_eq!(
        parent.popups.len(),
        1,
        "reposition updates the existing popup"
    );
    let popup = &parent.popups[0];
    assert_eq!(popup.position, (-120, -80));
    assert_eq!((popup.geometry.width, popup.geometry.height), (400, 300));
    continue_tx.send(()).unwrap();
    thread.join().unwrap();
}
