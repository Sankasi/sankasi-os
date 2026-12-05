//! BL572: mapped client trees follow a workspace between outputs on the wire.
#![cfg(feature = "wayland")]
use sankasi_compositor::{
    output_workspaces,
    state::{CompositorState, OutputConfig, OutputId, OutputInfo},
    wayland_socket::WaylandSocket,
    windows,
};
use std::collections::{HashMap, HashSet};
use std::{
    io::Write,
    os::{fd::AsFd, unix::net::UnixStream},
    time::Duration,
};
use wayland_client::{
    backend::ObjectId,
    delegate_noop,
    protocol::{
        wl_buffer, wl_compositor, wl_output, wl_registry, wl_shm, wl_shm_pool, wl_subcompositor,
        wl_subsurface, wl_surface,
    },
    Connection, Dispatch, EventQueue, Proxy, QueueHandle,
};
use wayland_protocols::wp::fractional_scale::v1::client::{
    wp_fractional_scale_manager_v1 as fsm, wp_fractional_scale_v1 as fs,
};
use wayland_protocols::xdg::shell::client::{
    xdg_popup, xdg_positioner, xdg_surface, xdg_toplevel, xdg_wm_base,
};
#[derive(Default)]
struct Client {
    compositor: Option<wl_compositor::WlCompositor>,
    shm: Option<wl_shm::WlShm>,
    wm: Option<xdg_wm_base::XdgWmBase>,
    configured: bool,
    subcompositor: Option<wl_subcompositor::WlSubcompositor>,
    fractional: Option<fsm::WpFractionalScaleManagerV1>,
    outputs: HashMap<ObjectId, String>,
    output_scales: HashMap<ObjectId, i32>,
    entered: HashMap<ObjectId, HashSet<ObjectId>>,
    scales: HashMap<ObjectId, u32>,
    integers: HashMap<ObjectId, i32>,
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
            name,
            interface,
            version,
        } = e
        {
            match interface.as_str() {
                "wl_compositor" => s.compositor = Some(r.bind(name, version.min(6), q, ())),
                "wl_shm" => s.shm = Some(r.bind(name, 1, q, ())),
                "xdg_wm_base" => s.wm = Some(r.bind(name, 1, q, ())),
                "wl_subcompositor" => s.subcompositor = Some(r.bind(name, 1, q, ())),
                "wp_fractional_scale_manager_v1" => s.fractional = Some(r.bind(name, 1, q, ())),
                "wl_output" => {
                    r.bind::<wl_output::WlOutput, _, _>(name, version.min(4), q, ());
                }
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
impl Dispatch<wl_surface::WlSurface, ()> for Client {
    fn event(
        s: &mut Self,
        surface: &wl_surface::WlSurface,
        e: wl_surface::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        match e {
            wl_surface::Event::Enter { output } => {
                s.entered
                    .entry(surface.id())
                    .or_default()
                    .insert(output.id());
            }
            wl_surface::Event::Leave { output } => {
                s.entered
                    .entry(surface.id())
                    .or_default()
                    .remove(&output.id());
            }
            wl_surface::Event::PreferredBufferScale { factor } => {
                s.integers.insert(surface.id(), factor);
            }
            _ => {}
        }
    }
}
impl Dispatch<wl_output::WlOutput, ()> for Client {
    fn event(
        s: &mut Self,
        output: &wl_output::WlOutput,
        e: wl_output::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        match e {
            wl_output::Event::Name { name } => {
                s.outputs.insert(output.id(), name);
            }
            wl_output::Event::Scale { factor } => {
                s.output_scales.insert(output.id(), factor);
            }
            _ => {}
        }
    }
}
impl Dispatch<fs::WpFractionalScaleV1, ObjectId> for Client {
    fn event(
        s: &mut Self,
        _: &fs::WpFractionalScaleV1,
        e: fs::Event,
        surface: &ObjectId,
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        if let fs::Event::PreferredScale { scale } = e {
            s.scales.insert(surface.clone(), scale);
        }
    }
}
delegate_noop!(Client: ignore wl_subcompositor::WlSubcompositor);
delegate_noop!(Client: ignore wl_subsurface::WlSubsurface);
delegate_noop!(Client: ignore fsm::WpFractionalScaleManagerV1);
delegate_noop!(Client: ignore xdg_popup::XdgPopup);
delegate_noop!(Client: ignore xdg_positioner::XdgPositioner);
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
    sock.send_configures(s);
    sock.sync_window_outputs(s);
    if let Some(g) = q.prepare_read() {
        let _ = g.read();
    }
    q.dispatch_pending(c).unwrap();
}

fn settle(
    conn: &Connection,
    q: &mut EventQueue<Client>,
    c: &mut Client,
    sock: &mut WaylandSocket,
    s: &mut CompositorState,
) {
    for _ in 0..12 {
        pump(conn, q, c, sock, s);
        std::thread::sleep(Duration::from_millis(2));
    }
}
fn assert_output(c: &Client, surface: &wl_surface::WlSurface, slot: usize, fraction: u32) {
    let names: Vec<_> = c
        .entered
        .get(&surface.id())
        .into_iter()
        .flatten()
        .map(|id| c.outputs[id].as_str())
        .collect();
    assert_eq!(
        names,
        vec![format!("sankasi-output-{slot}")],
        "surface {:?} must leave its former output",
        surface.id()
    );
    assert_eq!(
        c.scales.get(&surface.id()),
        Some(&fraction),
        "each client surface needs its destination's exact scale"
    );
    let integer = (fraction as f64 / 120.0).ceil() as i32;
    for output in &c.entered[&surface.id()] {
        assert_eq!(c.output_scales.get(output), Some(&integer));
    }
    if surface.version() >= 6 {
        assert_eq!(c.integers.get(&surface.id()), Some(&integer));
    } else {
        assert!(
            !c.integers.contains_key(&surface.id()),
            "legacy surfaces learn integer scale through wl_output"
        );
    }
}
#[test]
fn bl572_workspace_move_updates_output_and_scale_of_toplevel_popup_and_subsurface() {
    let primary = OutputConfig {
        physical_size: (1280, 720),
        scale: 1.0,
        ..Default::default()
    };
    let secondary = OutputConfig {
        name: "BL572-secondary".into(),
        physical_size: (1600, 1200),
        scale: 1.5,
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
    assert!(windows::set_workspace_output(&mut s, 0, Some(OutputId(0))));
    assert!(windows::set_workspace_output(&mut s, 1, Some(OutputId(99))));
    assert!(output_workspaces::switch(&mut s, 1, 1));
    assert!(output_workspaces::switch(&mut s, 0, 0));
    let mut sock = WaylandSocket::bind_headless();
    sock.set_output(&primary);
    sock.add_output(&secondary, (1280, 0));
    let (a, b) = UnixStream::pair().unwrap();
    sock.insert_client_as_for_tests(a, false, false).unwrap();
    b.set_nonblocking(true).unwrap();
    let conn = Connection::from_socket(b).unwrap();
    let mut q = conn.new_event_queue();
    let qh = q.handle();
    conn.display().get_registry(&qh, ());
    let mut c = Client::default();
    settle(&conn, &mut q, &mut c, &mut sock, &mut s);
    let compositor = c.compositor.as_ref().unwrap().clone();
    let wm = c.wm.as_ref().unwrap().clone();
    let manager = c.fractional.as_ref().unwrap().clone();
    let root = compositor.create_surface(&qh, ());
    let _root_scale = manager.get_fractional_scale(&root, &qh, root.id());
    let xs = wm.get_xdg_surface(&root, &qh, ());
    let top = xs.get_toplevel(&qh, ());
    top.set_app_id("bl572.moving-tree".into());
    top.unset_maximized();
    root.commit();
    settle(&conn, &mut q, &mut c, &mut sock, &mut s);
    assert!(c.configured);
    let file = tempfile::tempfile().unwrap();
    (&file)
        .write_all(&[200, 80, 30, 255].repeat(240 * 180))
        .unwrap();
    let pool = c
        .shm
        .as_ref()
        .unwrap()
        .create_pool(file.as_fd(), 240 * 180 * 4, &qh, ());
    let buffer = pool.create_buffer(0, 240, 180, 240 * 4, wl_shm::Format::Argb8888, &qh, ());
    root.attach(Some(&buffer), 0, 0);
    root.damage_buffer(0, 0, 240, 180);
    root.commit();
    settle(&conn, &mut q, &mut c, &mut sock, &mut s);
    let id = *s
        .windows
        .iter()
        .find(|(_, w)| w.app_id == "bl572.moving-tree")
        .unwrap()
        .0;
    assert!(
        s.windows[&id].client_pixels.is_some(),
        "an actual SHM client must be mapped"
    );
    let child = compositor.create_surface(&qh, ());
    let _child_scale = manager.get_fractional_scale(&child, &qh, child.id());
    let sub = c
        .subcompositor
        .as_ref()
        .unwrap()
        .get_subsurface(&child, &root, &qh, ());
    sub.set_desync();
    child.commit();
    let popup = compositor.create_surface(&qh, ());
    let _popup_scale = manager.get_fractional_scale(&popup, &qh, popup.id());
    let px = wm.get_xdg_surface(&popup, &qh, ());
    let pos = wm.create_positioner(&qh, ());
    pos.set_size(80, 60);
    pos.set_anchor_rect(0, 0, 100, 100);
    let _popup = px.get_popup(Some(&xs), &pos, &qh, ());
    popup.commit();
    settle(&conn, &mut q, &mut c, &mut sock, &mut s);
    let nested = compositor.create_surface(&qh, ());
    let _nested_scale = manager.get_fractional_scale(&nested, &qh, nested.id());
    let nested_xdg = wm.get_xdg_surface(&nested, &qh, ());
    let _nested_popup = nested_xdg.get_popup(Some(&px), &pos, &qh, ());
    nested.commit();
    settle(&conn, &mut q, &mut c, &mut sock, &mut s);
    for surface in [&root, &child, &popup, &nested] {
        assert_output(&c, surface, 0, 120);
    }
    for (workspace, slot, fraction) in [(1, 1, 180), (0, 0, 120)] {
        assert!(windows::move_window_to_workspace(&mut s, id, workspace));
        settle(&conn, &mut q, &mut c, &mut sock, &mut s);
        for surface in [&root, &child, &popup, &nested] {
            assert_output(&c, surface, slot, fraction);
        }
        // A later dependent-surface commit must not re-enter the primary output.
        child.commit();
        popup.commit();
        nested.commit();
        root.commit();
        settle(&conn, &mut q, &mut c, &mut sock, &mut s);
        for surface in [&root, &child, &popup, &nested] {
            assert_output(&c, surface, slot, fraction);
        }
        assert_eq!(s.window_output[&id], slot);
        assert_eq!(windows::window_workspace(&s, id), workspace);
    }
}
