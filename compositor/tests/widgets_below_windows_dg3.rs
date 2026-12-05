//! DG3 (docs/design/desktop-checklist.md): widgets sit below every app window, and no widget can cover a document.
//! Home (apps/home) hosts the widget packages on the Bottom layer, full screen; this runs the compositor's real
//! socket, headless, with real clients: Home and a second widget surface (both ask for the Bottom layer, full screen,
//! with an opaque picture) and an ordinary app window that lies over them. Checked: both rank under the windows
//! (`ABOVE_WINDOWS`), the frame the compositor composes shows the window over them (the widgets' colours fill the
//! rest of the screen, so the window is not blended into them or hidden by them), and the pointer over the window goes
//! to the window and anywhere else to the widget layer. Home draws nothing while `home.show_widgets` is off, as on
//! the PC (apps/home), so it is a transparent surface there: the same order holds.
#![cfg(feature = "wayland")]
use sankasi_compositor::shell::{capture_screenshot, pointer_surface_at, ABOVE_WINDOWS};
use sankasi_compositor::state::{CompositorState, OutputConfig, ShellKind};
use sankasi_compositor::wayland_socket::WaylandSocket;
use std::io::Write;
use std::os::fd::AsFd;
use std::sync::mpsc;
use std::time::{Duration, Instant};
use wayland_client::protocol::{
    wl_buffer, wl_compositor, wl_registry, wl_shm, wl_shm_pool, wl_surface,
};
use wayland_client::{delegate_noop, Connection, Dispatch, QueueHandle};
use wayland_protocols::xdg::shell::client::{xdg_surface, xdg_toplevel, xdg_wm_base};
use wayland_protocols_wlr::layer_shell::v1::client::{
    zwlr_layer_shell_v1 as shell, zwlr_layer_surface_v1 as lsurf,
};

const OUT: (u32, u32) = (1280, 800);
// opaque colours (BGRA in the shm buffer, Argb8888 little endian): the picture each client draws
const HOME_BLUE: [u8; 3] = [30, 60, 200];
const WIDGET_GREEN: [u8; 3] = [20, 200, 60];
const WINDOW_RED: [u8; 3] = [220, 30, 30];

#[derive(Default)]
struct Client {
    compositor: Option<wl_compositor::WlCompositor>,
    shm: Option<wl_shm::WlShm>,
    layer_shell: Option<shell::ZwlrLayerShellV1>,
    wm: Option<xdg_wm_base::XdgWmBase>,
    layer_sizes: Vec<(&'static str, u32, u32)>,
    window_configured: bool,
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
                "xdg_wm_base" => s.wm = Some(r.bind(name, 1, qh, ())),
                _ => {}
            }
        }
    }
}
impl Dispatch<lsurf::ZwlrLayerSurfaceV1, &'static str> for Client {
    fn event(
        s: &mut Self,
        ls: &lsurf::ZwlrLayerSurfaceV1,
        e: lsurf::Event,
        name: &&'static str,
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
            s.layer_sizes.push((name, width, height));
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
            s.window_configured = true;
        }
    }
}
delegate_noop!(Client: ignore wl_compositor::WlCompositor);
delegate_noop!(Client: ignore wl_surface::WlSurface);
delegate_noop!(Client: ignore wl_shm::WlShm);
delegate_noop!(Client: ignore wl_shm_pool::WlShmPool);
delegate_noop!(Client: ignore wl_buffer::WlBuffer);
delegate_noop!(Client: ignore shell::ZwlrLayerShellV1);
delegate_noop!(Client: ignore xdg_toplevel::XdgToplevel);

fn pump(
    sock: &mut WaylandSocket,
    state: &mut CompositorState,
    done: impl Fn(&CompositorState) -> bool,
) -> bool {
    let t0 = Instant::now();
    while t0.elapsed() < Duration::from_secs(10) {
        sock.poll_clients(state).unwrap();
        sock.send_frame_callbacks(Some(sankasi_compositor::backend::Presented::now(0)), &[]);
        if done(state) {
            return true;
        }
        std::thread::sleep(Duration::from_millis(2));
    }
    false
}

/// A buffer of one opaque colour, as the clients draw it.
fn solid(
    c: &Client,
    qh: &QueueHandle<Client>,
    w: i32,
    h: i32,
    rgb: [u8; 3],
) -> (wl_buffer::WlBuffer, std::fs::File) {
    let mut f = tempfile::tempfile().unwrap();
    let px = [rgb[2], rgb[1], rgb[0], 255]; // B, G, R, A
    f.write_all(&px.repeat((w * h) as usize)).unwrap();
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

fn pixel(frame: &[u8], x: u32, y: u32) -> [u8; 3] {
    let i = ((y * OUT.0 + x) * 4) as usize;
    [frame[i], frame[i + 1], frame[i + 2]]
}

#[test]
fn widgets_sit_below_every_window_and_cover_no_document() {
    let dir = std::env::temp_dir().join(format!("sankasi-dg3-{}", std::process::id()));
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
    sock.shell_filter_off_for_tests();
    let path = sock.socket_path().to_path_buf();

    let (ready_tx, ready_rx) = mpsc::channel::<()>();
    let (quit_tx, quit_rx) = mpsc::channel::<()>();
    let client = std::thread::spawn(move || {
        let conn = Connection::from_socket(std::os::unix::net::UnixStream::connect(&path).unwrap())
            .unwrap();
        let mut q = conn.new_event_queue();
        let qh = q.handle();
        conn.display().get_registry(&qh, ());
        let mut c = Client::default();
        q.roundtrip(&mut c).unwrap();
        let ls = c.layer_shell.clone().expect("layer shell");
        use lsurf::Anchor as A;
        let all = A::Top | A::Bottom | A::Left | A::Right;
        let mut keep = vec![];
        // Home, then a second widget surface, both full screen on the Bottom layer (a widget host may ask for any
        // layer it likes: the compositor decides which is above the windows)
        for (name, rgb) in [("home", HOME_BLUE), ("widget", WIDGET_GREEN)] {
            let surface = c.compositor.as_ref().unwrap().create_surface(&qh, ());
            let l =
                ls.get_layer_surface(&surface, None, shell::Layer::Bottom, name.into(), &qh, name);
            l.set_anchor(all);
            l.set_size(0, 0);
            l.set_exclusive_zone(0);
            surface.commit();
            while !c.layer_sizes.iter().any(|(n, ..)| *n == name) {
                q.blocking_dispatch(&mut c).unwrap();
            }
            let (_, w, h) = *c.layer_sizes.iter().find(|(n, ..)| *n == name).unwrap();
            let (buf, f) = solid(&c, &qh, w as i32, h as i32, rgb);
            surface.attach(Some(&buf), 0, 0);
            surface.commit();
            keep.push((surface, l, buf, f));
        }
        // an app window, opened after both
        let surface = c.compositor.as_ref().unwrap().create_surface(&qh, ());
        let xs = c.wm.as_ref().unwrap().get_xdg_surface(&surface, &qh, ());
        let top = xs.get_toplevel(&qh, ());
        top.set_app_id("org.sankasi.notes".into());
        top.set_title("A document".into());
        surface.commit();
        while !c.window_configured {
            q.blocking_dispatch(&mut c).unwrap();
        }
        let (buf, f) = solid(&c, &qh, 400, 300, WINDOW_RED);
        surface.attach(Some(&buf), 0, 0);
        surface.commit();
        q.roundtrip(&mut c).unwrap();
        ready_tx.send(()).unwrap();
        let _ = quit_rx.recv();
        drop((keep, xs, top, buf, f, surface));
    });

    let came = pump(&mut sock, &mut state, |s| {
        s.shell_surfaces.len() >= 2 && !s.windows.is_empty()
    });
    assert!(
        came,
        "the widget surfaces and the window came up: {} surfaces {:?}, {} windows",
        state.shell_surfaces.len(),
        state
            .shell_surfaces
            .values()
            .map(|s| (s.kind, s.layer))
            .collect::<Vec<_>>(),
        state.windows.len()
    );
    // the client's last roundtrip needs the compositor running: pump until it reports
    let got = std::cell::Cell::new(false);
    assert!(
        pump(&mut sock, &mut state, |_| {
            if ready_rx.try_recv().is_ok() {
                got.set(true);
            }
            got.get()
        }),
        "the client finished"
    );
    // let the pictures of all three reach the compositor
    pump(&mut sock, &mut state, |s| {
        s.windows.values().all(|w| w.client_pixels.is_some())
            && s.shell_surfaces.values().all(|x| x.client_pixels.is_some())
    });

    // 1. both widget surfaces rank under every window: the Bottom layer is below ABOVE_WINDOWS
    let widgets: Vec<_> = state
        .shell_surfaces
        .values()
        .filter(|s| s.kind == ShellKind::DesktopSurface)
        .collect();
    assert_eq!(
        widgets.len(),
        2,
        "Home and the second widget surface are desktop surfaces"
    );
    assert!(
        widgets.iter().all(|s| s.layer < ABOVE_WINDOWS),
        "under the windows: {:?}",
        widgets.iter().map(|s| s.layer).collect::<Vec<_>>()
    );

    // 2. the composed frame: the window is over them, whole, in its own colour; the rest of the screen is the widgets'
    let win = state.windows.values().next().unwrap();
    let g = win.geometry;
    assert!(
        g.width >= 300 && g.height >= 200,
        "the window has its place: {g:?}"
    );
    let frame = capture_screenshot(&state).unwrap();
    for (fx, fy) in [(0.5, 0.5), (0.2, 0.2), (0.8, 0.8), (0.2, 0.8), (0.8, 0.2)] {
        let (x, y) = (
            g.x as f32 + g.width as f32 * fx,
            g.y as f32 + g.height as f32 * fy,
        );
        assert_eq!(
            pixel(&frame, x as u32, y as u32),
            WINDOW_RED,
            "a widget covers the window at ({x}, {y}) of {g:?}"
        );
    }
    let outside = (OUT.0 - 20, OUT.1 - 20);
    assert!(
        outside.0 as i32 > g.x + g.width as i32 && outside.1 as i32 > g.y + g.height as i32,
        "a point outside the window: {g:?}"
    );
    let off = pixel(&frame, outside.0, outside.1);
    assert!(
        off == WIDGET_GREEN || off == HOME_BLUE,
        "off the window a widget surface shows (which of two on one layer is on top is not the rule here): {off:?}"
    );

    // 3. the pointer: over the window it is the window's, anywhere else the widget layer's
    let (cx, cy) = (
        g.x as f64 + g.width as f64 / 2.0,
        g.y as f64 + g.height as f64 / 2.0,
    );
    assert!(
        pointer_surface_at(&state, cx, cy).is_none(),
        "over the window no widget takes the pointer"
    );
    assert!(
        pointer_surface_at(&state, outside.0 as f64, outside.1 as f64).is_some(),
        "off the window the widget layer does"
    );

    quit_tx.send(()).unwrap();
    client.join().unwrap();
    let _ = std::fs::remove_dir_all(&dir);
}
