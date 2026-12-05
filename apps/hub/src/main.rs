//! BL299: Sankasi OS native hub popup — layer-shell overlay surface.
//!
//! Connects to the Wayland compositor as a full-screen layer-shell overlay
//! with keyboard interactivity, renders an opaque SHM buffer so the headless
//! test harness sees a mapped window, and runs until SIGTERM/SIGINT.

use std::io::Write;
use std::os::fd::AsFd;

use wayland_client::protocol::{
    wl_buffer, wl_compositor, wl_registry, wl_shm, wl_shm_pool, wl_surface,
};
use wayland_client::{delegate_noop, Connection, Dispatch, EventQueue, QueueHandle};
use wayland_protocols_wlr::layer_shell::v1::client::{
    zwlr_layer_shell_v1 as lshell, zwlr_layer_surface_v1 as lsurf,
};

#[derive(Default)]
struct HubClient {
    compositor: Option<wl_compositor::WlCompositor>,
    shm: Option<wl_shm::WlShm>,
    layers: Option<lshell::ZwlrLayerShellV1>,
    configured: Option<(i32, i32)>,
}

impl Dispatch<wl_registry::WlRegistry, ()> for HubClient {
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
                "zwlr_layer_shell_v1" => s.layers = Some(r.bind(name, 4, qh, ())),
                _ => {}
            }
        }
    }
}

impl Dispatch<lsurf::ZwlrLayerSurfaceV1, ()> for HubClient {
    fn event(
        s: &mut Self,
        l: &lsurf::ZwlrLayerSurfaceV1,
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
            l.ack_configure(serial);
            s.configured = Some((width as i32, height as i32));
        }
    }
}

delegate_noop!(HubClient: ignore wl_compositor::WlCompositor);
delegate_noop!(HubClient: ignore wl_shm::WlShm);
delegate_noop!(HubClient: ignore wl_shm_pool::WlShmPool);
delegate_noop!(HubClient: ignore wl_buffer::WlBuffer);
delegate_noop!(HubClient: ignore wl_surface::WlSurface);
delegate_noop!(HubClient: ignore lshell::ZwlrLayerShellV1);

fn main() {
    env_logger::init();
    log::info!("sankasi-hub: starting layer-shell overlay");

    let conn = Connection::connect_to_env().expect("connect to Wayland");
    let mut q: EventQueue<HubClient> = conn.new_event_queue();
    let qh = q.handle();
    let display = conn.display();
    display.get_registry(&qh, ());

    let mut c = HubClient::default();
    q.roundtrip(&mut c).expect("initial roundtrip");

    let compositor = c.compositor.clone().expect("wl_compositor global");
    let layers = c.layers.clone().expect("zwlr_layer_shell_v1 global");
    let shm = c.shm.clone().expect("wl_shm global");

    let surface = compositor.create_surface(&qh, ());
    let layer = layers.get_layer_surface(
        &surface,
        None,
        lshell::Layer::Overlay,
        "sankasi-hub".into(),
        &qh,
        (),
    );
    use lsurf::Anchor as A;
    layer.set_anchor(A::Top | A::Bottom | A::Left | A::Right);
    layer.set_size(0, 0);
    layer.set_exclusive_zone(-1);
    layer.set_keyboard_interactivity(lsurf::KeyboardInteractivity::Exclusive);
    surface.commit();

    // Wait for the compositor to configure the layer surface with its size.
    while c.configured.is_none() {
        q.blocking_dispatch(&mut c).expect("dispatch");
    }
    let (w, h) = c.configured.unwrap();
    log::info!("sankasi-hub: configured w={} h={}", w, h);

    // Create an opaque SHM buffer (dark blue-grey) so the headless harness
    // sees a non-blank mapped window with unique colours.
    let f = tempfile::tempfile().expect("tempfile for SHM pool");
    let px: Vec<u8> = (0..(w as usize) * (h as usize))
        .flat_map(|_| [60u8, 50, 70, 255]) // B, G, R, A (ARGB8888 little-endian)
        .collect();
    (&f).write_all(&px).expect("write SHM pixels");
    let pool = shm.create_pool(f.as_fd(), w * h * 4, &qh, ());
    let buf = pool.create_buffer(0, w, h, w * 4, wl_shm::Format::Argb8888, &qh, ());
    surface.attach(Some(&buf), 0, 0);
    surface.commit();
    q.roundtrip(&mut c).expect("post-buffer roundtrip");

    log::info!("sankasi-hub: overlay mapped, running");

    // Run until killed. The headless harness sends SIGTERM after capturing
    // the screenshot; we just keep dispatching to stay alive.
    loop {
        match q.blocking_dispatch(&mut c) {
            Ok(_) => {}
            Err(e) => {
                log::info!("sankasi-hub: dispatch ended, exiting: {}", e);
                break;
            }
        }
    }
}