//! BL1889: the launcher opens on the output that holds the pointer. A layer surface in the launcher's namespace that names no
//! output (what the bar asks for when Super is tapped: it cannot know where the pointer is) is bound by the compositor to the
//! pointer's output with an anchor inside it; one that names an output (a click on that output's bar button) keeps it; other
//! popovers that name none still follow the primary.
#![cfg(feature = "wayland")]
use sankasi_compositor::state::{CompositorState, OutputConfig, OutputId, OutputInfo, ShellKind};
use sankasi_compositor::wayland_socket::WaylandSocket;
use std::os::fd::AsFd;
use std::sync::mpsc;
use std::time::{Duration, Instant};
use wayland_client::protocol::{wl_buffer, wl_compositor, wl_output, wl_registry, wl_shm, wl_shm_pool, wl_surface};
use wayland_client::{delegate_noop, Connection, Dispatch, QueueHandle};
use wayland_protocols_wlr::layer_shell::v1::client::{zwlr_layer_shell_v1 as shell, zwlr_layer_surface_v1 as lsurf};

#[derive(Default)]
struct Client {
    compositor: Option<wl_compositor::WlCompositor>,
    shm: Option<wl_shm::WlShm>,
    layer_shell: Option<shell::ZwlrLayerShellV1>,
    outputs: Vec<wl_output::WlOutput>,
    configured: bool,
    size: (u32, u32),
}

impl Dispatch<wl_registry::WlRegistry, ()> for Client {
    fn event(s: &mut Self, r: &wl_registry::WlRegistry, e: wl_registry::Event, _: &(), _: &Connection, qh: &QueueHandle<Self>) {
        if let wl_registry::Event::Global { name, interface, .. } = e {
            match interface.as_str() {
                "wl_compositor" => s.compositor = Some(r.bind(name, 4, qh, ())),
                "wl_shm" => s.shm = Some(r.bind(name, 1, qh, ())),
                "zwlr_layer_shell_v1" => s.layer_shell = Some(r.bind(name, 4, qh, ())),
                "wl_output" => s.outputs.push(r.bind(name, 3, qh, ())),
                _ => {}
            }
        }
    }
}

impl Dispatch<lsurf::ZwlrLayerSurfaceV1, ()> for Client {
    fn event(s: &mut Self, ls: &lsurf::ZwlrLayerSurfaceV1, e: lsurf::Event, _: &(), _: &Connection, _: &QueueHandle<Self>) {
        if let lsurf::Event::Configure { serial, width, height } = e {
            ls.ack_configure(serial);
            s.configured = true;
            s.size = (width, height);
        }
    }
}

delegate_noop!(Client: ignore wl_compositor::WlCompositor);
delegate_noop!(Client: ignore wl_surface::WlSurface);
delegate_noop!(Client: ignore wl_shm::WlShm);
delegate_noop!(Client: ignore wl_shm_pool::WlShmPool);
delegate_noop!(Client: ignore wl_buffer::WlBuffer);
delegate_noop!(Client: ignore wl_output::WlOutput);
delegate_noop!(Client: ignore shell::ZwlrLayerShellV1);

/// What the client asks for in each step: the namespace and which wl_output (None: no output named).
struct Ask {
    namespace: &'static str,
    output: Option<usize>,
}

#[test]
fn bl1889_the_launcher_opens_on_the_pointers_output_and_other_popovers_do_not() {
    let runtime = tempfile::tempdir().unwrap();
    std::env::set_var("XDG_RUNTIME_DIR", runtime.path());
    std::env::set_var("SANKASI_NO_XWAYLAND", "1");
    let primary = OutputConfig {
        name: "BL1889-primary".into(),
        physical_size: (1100, 800),
        scale: 1.0,
        refresh_hz: 60,
        transform: sankasi_compositor::output::Transform::Normal,
    };
    let secondary = OutputConfig { name: "BL1889-secondary".into(), physical_size: (1600, 1000), scale: 1.25, ..primary.clone() };
    let mut state = CompositorState::new(primary.clone());
    state.outputs.push(OutputInfo { id: OutputId(2), config: secondary.clone(), position: (1100, 0), active: true, primary: false });
    let mut sock = WaylandSocket::bind_with_output(&primary).unwrap();
    sock.shell_filter_off_for_tests();
    sock.add_output(&secondary, (1100, 0));
    let (ours, theirs) = std::os::unix::net::UnixStream::pair().unwrap();
    sock.insert_trusted_with(ours, true).unwrap();

    let (ask_tx, ask_rx) = mpsc::channel::<Ask>();
    let (done_tx, done_rx) = mpsc::channel::<(u32, u32)>();
    let client = std::thread::spawn(move || {
        let conn = Connection::from_socket(theirs).unwrap();
        let mut q = conn.new_event_queue();
        let qh = q.handle();
        conn.display().get_registry(&qh, ());
        let mut c = Client::default();
        q.roundtrip(&mut c).unwrap();
        assert_eq!(c.outputs.len(), 2, "both outputs are advertised");
        let mut keep = Vec::new();
        while let Ok(ask) = ask_rx.recv() {
            c.configured = false;
            let surface = c.compositor.as_ref().unwrap().create_surface(&qh, ());
            let out = ask.output.map(|i| c.outputs[i].clone());
            let l = c.layer_shell.clone().unwrap().get_layer_surface(&surface, out.as_ref(), shell::Layer::Overlay, ask.namespace.into(), &qh, ());
            l.set_anchor(lsurf::Anchor::Top | lsurf::Anchor::Left);
            l.set_size(560, 480);
            surface.commit();
            let t0 = Instant::now();
            while !c.configured && t0.elapsed() < Duration::from_secs(5) {
                q.blocking_dispatch(&mut c).unwrap();
            }
            let (w, h) = (560i32, 480i32);
            let f = tempfile::tempfile().unwrap();
            f.set_len((w * h * 4) as u64).unwrap();
            let pool = c.shm.as_ref().unwrap().create_pool(f.as_fd(), w * h * 4, &qh, ());
            let buf = pool.create_buffer(0, w, h, w * 4, wl_shm::Format::Argb8888, &qh, ());
            surface.attach(Some(&buf), 0, 0);
            surface.damage(0, 0, w, h);
            surface.commit();
            q.roundtrip(&mut c).unwrap();
            done_tx.send(c.size).unwrap();
            keep.push((surface, l, buf, f, pool));
        }
    });

    let mut step = |state: &mut CompositorState, sock: &mut WaylandSocket, pointer: (f64, f64), ask: Ask| -> sankasi_compositor::state::ShellSurfaceState {
        state.cursor_position = pointer;
        // the compositor learns where the pointer is on its next pass
        for _ in 0..3 {
            sock.poll_clients(state).unwrap();
            sock.drain_pending_buffers(state);
        }
        let before: Vec<_> = state.shell_surfaces.keys().copied().collect();
        ask_tx.send(ask).unwrap();
        let t0 = Instant::now();
        let mut done = false;
        while t0.elapsed() < Duration::from_secs(10) {
            sock.poll_clients(state).unwrap();
            sock.drain_pending_buffers(state);
            sock.send_frame_callbacks(Some(sankasi_compositor::backend::Presented::now(0)), &[]);
            if done_rx.try_recv().is_ok() {
                done = true;
                break;
            }
            std::thread::sleep(Duration::from_millis(2));
        }
        assert!(done, "the client created its layer surface");
        for _ in 0..5 {
            sock.poll_clients(state).unwrap();
            sock.drain_pending_buffers(state);
        }
        state
            .shell_surfaces
            .iter()
            .filter(|(id, _)| !before.contains(id))
            .map(|(_, s)| s.clone())
            .next()
            .expect("the surface registered")
    };

    // pointer on the second output (x 1100.., logical 1280 x 800): the launcher that names no output opens there
    let s = step(&mut state, &mut sock, (1500.0, 300.0), Ask { namespace: "sankasi-launcher", output: None });
    assert_eq!(s.kind, ShellKind::Launcher);
    assert_eq!(s.output_id.as_ref().map(|o| o.0.as_str()), Some("sankasi-output-1"), "bound to the pointer's output (Super)");
    // (a layer surface's geometry is relative to its output: output 2 is 1280 x 800 logical)
    assert!(s.geometry.x >= 0 && s.geometry.x + s.geometry.width as i32 <= 1280 && s.geometry.y + s.geometry.height as i32 <= 800, "its anchor is inside output 2: {:?}", s.geometry);
    // pointer back on the first output: it opens there, not on the primary by default but because the pointer is there
    let s = step(&mut state, &mut sock, (200.0, 200.0), Ask { namespace: "sankasi-launcher", output: None });
    assert_eq!(s.output_id.as_ref().map(|o| o.0.as_str()), Some("sankasi-output-0"));
    assert!(s.geometry.x >= 0 && s.geometry.x + s.geometry.width as i32 <= 1100, "inside output 1: {:?}", s.geometry);
    // a click on output 2's bar button names that output (the bar's own): kept, wherever the pointer is
    let s = step(&mut state, &mut sock, (200.0, 200.0), Ask { namespace: "sankasi-launcher", output: Some(1) });
    assert_eq!(s.output_id.as_ref().map(|o| o.0.as_str()), Some("sankasi-output-1"), "the bar button's output");
    // another popover that names no output still follows the primary, not the pointer
    let s = step(&mut state, &mut sock, (1500.0, 300.0), Ask { namespace: "sankasi-wifi-menu", output: None });
    assert!(s.output_id.is_none(), "no binding for the other popovers: {:?}", s.output_id);
    drop(ask_tx);
    client.join().unwrap();
}
