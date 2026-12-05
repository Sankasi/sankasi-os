//! Callback-paced Wayland content must stay live in a visible switcher card.
#![cfg(feature = "wayland")]
use sankasi_compositor::{
    backend, occlusion, shell::switcher, state::*, wayland_socket::WaylandSocket, windows,
};
use std::{
    io::Write,
    os::{
        fd::{AsFd, AsRawFd},
        unix::net::UnixStream,
    },
    time::{Duration, Instant},
};
use wayland_client::protocol::{
    wl_buffer, wl_callback, wl_compositor, wl_registry, wl_shm, wl_shm_pool, wl_surface,
};
use wayland_client::{delegate_noop, Connection, Dispatch, EventQueue, QueueHandle};
use wayland_protocols::xdg::shell::client::{xdg_surface, xdg_toplevel, xdg_wm_base};

#[derive(Default)]
struct Client {
    compositor: Option<wl_compositor::WlCompositor>,
    shm: Option<wl_shm::WlShm>,
    wm: Option<xdg_wm_base::XdgWmBase>,
    configured: bool,
    surface: Option<wl_surface::WlSurface>,
    next: Option<wl_buffer::WlBuffer>,
    callbacks: usize,
}
impl Dispatch<wl_registry::WlRegistry, ()> for Client {
    fn event(
        c: &mut Self,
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
                "wl_compositor" => c.compositor = Some(r.bind(name, 4, q, ())),
                "wl_shm" => c.shm = Some(r.bind(name, 1, q, ())),
                "xdg_wm_base" => c.wm = Some(r.bind(name, 1, q, ())),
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
        c: &mut Self,
        s: &xdg_surface::XdgSurface,
        e: xdg_surface::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        if let xdg_surface::Event::Configure { serial } = e {
            s.ack_configure(serial);
            c.configured = true;
        }
    }
}
impl Dispatch<wl_callback::WlCallback, ()> for Client {
    fn event(
        c: &mut Self,
        _: &wl_callback::WlCallback,
        _: wl_callback::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        c.callbacks += 1;
        // The next image is committed ONLY in response to frame_done.
        let s = c.surface.as_ref().unwrap();
        s.attach(c.next.as_ref(), 0, 0);
        s.damage_buffer(0, 0, 160, 120);
        s.commit();
    }
}
delegate_noop!(Client: ignore wl_compositor::WlCompositor);
delegate_noop!(Client: ignore wl_shm::WlShm);
delegate_noop!(Client: ignore wl_shm_pool::WlShmPool);
delegate_noop!(Client: ignore wl_buffer::WlBuffer);
delegate_noop!(Client: ignore wl_surface::WlSurface);
delegate_noop!(Client: ignore xdg_toplevel::XdgToplevel);

fn buffer(shm: &wl_shm::WlShm, q: &QueueHandle<Client>, rgb: [u8; 3]) -> wl_buffer::WlBuffer {
    let mut f = tempfile::tempfile().unwrap();
    let bgra = [rgb[2], rgb[1], rgb[0], 255];
    f.write_all(&bgra.repeat(160 * 120)).unwrap();
    let pool = shm.create_pool(f.as_fd(), 160 * 120 * 4, q, ());
    let b = pool.create_buffer(0, 160, 120, 160 * 4, wl_shm::Format::Argb8888, q, ());
    pool.destroy();
    b
}
fn pump(
    socket: &mut WaylandSocket,
    state: &mut CompositorState,
    conn: &Connection,
    q: &mut EventQueue<Client>,
    c: &mut Client,
) {
    conn.flush().unwrap();
    socket.poll_clients(state).unwrap();
    let hidden = occlusion::compute_callback_occluded(state);
    socket.send_frame_callbacks(Some(backend::Presented::now(0)), &hidden);
    if let Some(read) = conn.prepare_read() {
        let mut fd = libc::pollfd {
            fd: read.connection_fd().as_raw_fd(),
            events: libc::POLLIN,
            revents: 0,
        };
        if unsafe { libc::poll(&mut fd, 1, 2) } > 0 {
            read.read().unwrap();
        }
    }
    q.dispatch_pending(c).unwrap();
    conn.flush().unwrap();
}
fn until(
    socket: &mut WaylandSocket,
    state: &mut CompositorState,
    conn: &Connection,
    q: &mut EventQueue<Client>,
    c: &mut Client,
    ready: impl Fn(&CompositorState, &Client) -> bool,
) {
    let deadline = Instant::now() + Duration::from_secs(3);
    while !ready(state, c) {
        assert!(
            Instant::now() < deadline,
            "callback-paced client did not update its visible thumbnail"
        );
        pump(socket, state, conn, q, c);
    }
}
struct Environment(Vec<(&'static str, Option<std::ffi::OsString>)>);
impl Drop for Environment {
    fn drop(&mut self) {
        for (key, value) in &self.0 {
            match value {
                Some(v) => std::env::set_var(key, v),
                None => std::env::remove_var(key),
            }
        }
    }
}
fn card_pixel(state: &CompositorState, id: WindowId) -> [u8; 3] {
    let sw = state.switcher.as_ref().unwrap();
    let (_, cards, first) = switcher::layout(sw.order.len(), sw.index, 1280, 800);
    let index = sw.order.iter().position(|w| *w == id).unwrap();
    let card = cards[index - first];
    let mut pixels = vec![0; 1280 * 800 * 4];
    switcher::draw(&mut pixels, 1280, 800, state, 1);
    let offset = ((card.y as usize + 65) * 1280 + card.x as usize + card.width as usize / 2) * 4;
    pixels[offset..offset + 3].try_into().unwrap()
}

#[test]
#[serial_test::serial]
fn bl987_covered_callback_paced_client_updates_while_its_switcher_card_is_visible() {
    let keys = ["XDG_RUNTIME_DIR", "XDG_CONFIG_HOME", "SANKASI_NO_XWAYLAND"];
    let _env = Environment(keys.into_iter().map(|k| (k, sankasi_env::var_os(k))).collect());
    let runtime = tempfile::tempdir().unwrap();
    std::env::set_var("XDG_RUNTIME_DIR", runtime.path());
    std::env::set_var("XDG_CONFIG_HOME", runtime.path().join("config"));
    std::env::set_var("SANKASI_NO_XWAYLAND", "1");
    let output = OutputConfig {
        physical_size: (1280, 800),
        scale: 1.0,
        ..Default::default()
    };
    let mut state = CompositorState::new(output.clone());
    state.display_modes.reduced_motion = true;
    state.cursor_position = (10_000.0, 10_000.0);
    let mut socket = WaylandSocket::bind_with_output(&output).unwrap();
    let conn = Connection::from_socket(UnixStream::connect(socket.socket_path()).unwrap()).unwrap();
    let mut q = conn.new_event_queue::<Client>();
    let qh = q.handle();
    conn.display().get_registry(&qh, ());
    let mut c = Client::default();
    until(&mut socket, &mut state, &conn, &mut q, &mut c, |_, c| {
        c.compositor.is_some() && c.shm.is_some() && c.wm.is_some()
    });
    let surface = c.compositor.as_ref().unwrap().create_surface(&qh, ());
    let xdg = c.wm.as_ref().unwrap().get_xdg_surface(&surface, &qh, ());
    let top = xdg.get_toplevel(&qh, ());
    top.set_app_id("bl987.live-client".into());
    top.set_title("BL987 callback-paced preview".into());
    surface.commit();
    until(&mut socket, &mut state, &conn, &mut q, &mut c, |_, c| {
        c.configured
    });
    let red = buffer(c.shm.as_ref().unwrap(), &qh, [230, 20, 40]);
    let cyan = buffer(c.shm.as_ref().unwrap(), &qh, [20, 220, 230]);
    surface.attach(Some(&red), 0, 0);
    surface.damage_buffer(0, 0, 160, 120);
    surface.commit();
    until(&mut socket, &mut state, &conn, &mut q, &mut c, |s, _| {
        s.windows
            .values()
            .any(|w| w.app_id == "bl987.live-client" && w.client_pixels.is_some())
    });
    let id = state
        .windows
        .values()
        .find(|w| w.app_id == "bl987.live-client")
        .unwrap()
        .id;
    let rect = Rect {
        x: 80,
        y: 80,
        width: 160,
        height: 120,
    };
    state.windows.get_mut(&id).unwrap().geometry = rect;
    let cover = WindowId(987_000);
    windows::add_window(
        &mut state,
        cover,
        "Opaque cover".into(),
        rect,
        "bl987.cover".into(),
    );
    let w = state.windows.get_mut(&cover).unwrap();
    w.geometry = rect;
    w.client_pixels = Some(ClientBufferPixels {
        width: 160,
        height: 120,
        scale: 1,
        pixels: [20, 180, 40, 255].repeat(160 * 120),
    });
    windows::activate(&mut state, cover);
    assert!(
        occlusion::compute_occluded(&state).contains(&id),
        "fixture must really cover the client's window"
    );
    windows::switcher_step(&mut state, false, false);
    let order = state.switcher.as_ref().unwrap().order.clone();
    assert_eq!(card_pixel(&state, id), [230, 20, 40]);
    c.surface = Some(surface.clone());
    c.next = Some(cyan);
    surface.frame(&qh, ());
    surface.commit();
    until(&mut socket, &mut state, &conn, &mut q, &mut c, |s, c| {
        c.callbacks == 1
            && s.windows[&id].client_pixels.as_ref().unwrap().pixels[0..3] == [20, 220, 230]
    });
    assert_eq!(card_pixel(&state, id), [20, 220, 230]);
    assert_eq!(
        state.switcher.as_ref().unwrap().order,
        order,
        "content updates must not cycle or reopen the switcher"
    );
    // Closing the overlay restores occluded-client throttling immediately.
    state.switcher = None;
    assert!(occlusion::compute_callback_occluded(&state).contains(&id));
    surface.frame(&qh, ());
    surface.commit();
    for _ in 0..20 {
        pump(&mut socket, &mut state, &conn, &mut q, &mut c);
    }
    assert_eq!(
        c.callbacks, 1,
        "a fully hidden client must sleep again after closing"
    );
}

#[test]
fn bl987_only_visible_switcher_cards_bypass_callback_throttling() {
    for scale in [1.0, 1.25, 2.0] {
        let mut state = CompositorState::new(OutputConfig {
            physical_size: (1280, 800),
            scale,
            ..Default::default()
        });
        state.display_modes.reduced_motion = true;
        let rect = Rect {
            x: 80,
            y: 80,
            width: 160,
            height: 120,
        };
        let ids: Vec<_> = (1..=8).map(WindowId).collect();
        for id in &ids {
            windows::add_window(
                &mut state,
                *id,
                "Covered client".into(),
                rect,
                "bl987.paging".into(),
            );
            let w = state.windows.get_mut(id).unwrap();
            w.geometry = rect;
            w.client_pixels = Some(ClientBufferPixels {
                width: 160,
                height: 120,
                scale: 1,
                pixels: [20, 180, 40, 255].repeat(160 * 120),
            });
        }
        let hidden = occlusion::compute_occluded(&state);
        assert_eq!(hidden.len(), 7, "fixture needs seven truly covered windows");
        for index in [0, 3, 7] {
            state.switcher = Some(Switcher {
                order: ids.clone(),
                index,
                from: index,
                moved: None,
                same_app: false,
                opened: std::time::Instant::now(),
                // BL2749: peek starts inactive.
                peek_hover: None,
                peek_active: false,
            });
            let (w, h) = state.output.logical_size();
            let (_, cards, first) = switcher::layout(ids.len(), index, w, h);
            assert!(cards.len() < ids.len(), "fixture must have hidden pages");
            let shown = &ids[first..first + cards.len()];
            let throttled = occlusion::compute_callback_occluded(&state);
            for id in &ids {
                assert_eq!(
                    throttled.contains(id),
                    hidden.contains(id) && !shown.contains(id),
                    "scale {scale}, selected {index}, client {id:?}"
                );
            }
            assert_eq!(
                occlusion::compute_occluded(&state),
                hidden,
                "desktop composition must keep its normal occlusion culling"
            );
        }
        state.switcher = Some(Switcher {
            order: vec![],
            index: 0,
            from: 0,
            moved: None,
            same_app: false,
            opened: std::time::Instant::now(),
            // BL2749: peek starts inactive.
            peek_hover: None,
            peek_active: false,
        });
        assert_eq!(occlusion::compute_callback_occluded(&state), hidden);
        state.switcher = None;
        assert_eq!(occlusion::compute_callback_occluded(&state), hidden);
    }
}
