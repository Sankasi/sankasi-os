//! BL900: separate real clients export/import the portal parent capability.
#![cfg(feature = "wayland")]
use sankasi_compositor::{
    state::{CompositorState, OutputConfig, Rect, WindowId},
    wayland_socket::WaylandSocket,
    windows,
};
use std::{
    fs::File,
    os::{fd::AsFd, unix::fs::FileExt},
    time::{Duration, Instant},
};
use wayland_client::{
    delegate_noop,
    protocol::{
        wl_buffer, wl_compositor, wl_keyboard, wl_pointer, wl_registry, wl_seat, wl_shm,
        wl_shm_pool, wl_surface, wl_touch,
    },
    Connection, Dispatch, QueueHandle,
};
use wayland_protocols::xdg::dialog::v1::client::{
    xdg_dialog_v1 as dialog, xdg_wm_dialog_v1 as dialog_manager,
};
use wayland_protocols::xdg::foreign::zv2::client::{
    zxdg_exported_v2 as exported, zxdg_exporter_v2 as exporter, zxdg_imported_v2 as imported,
    zxdg_importer_v2 as importer,
};
use wayland_protocols::xdg::shell::client::{xdg_surface, xdg_toplevel, xdg_wm_base};

const W: u32 = 1280;
const H: u32 = 720;
const CW: u32 = 640;
const CH: u32 = 360;
#[derive(Default)]
struct Client {
    compositor: Option<wl_compositor::WlCompositor>,
    shm: Option<wl_shm::WlShm>,
    wm: Option<xdg_wm_base::XdgWmBase>,
    exporter: Option<exporter::ZxdgExporterV2>,
    importer: Option<importer::ZxdgImporterV2>,
    dialog_manager: Option<dialog_manager::XdgWmDialogV1>,
    handle: Option<String>,
    invalid_imports: usize,
    input_bound: bool,
    buttons: usize,
    keys: usize,
    touch_downs: usize,
    touch_cancels: usize,
    configured: bool,
    releases: usize,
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
                "wl_compositor" => s.compositor = Some(r.bind(name, 4.min(version), q, ())),
                "wl_shm" => s.shm = Some(r.bind(name, 1, q, ())),
                "xdg_wm_base" => s.wm = Some(r.bind(name, 1, q, ())),
                "wl_seat" => {
                    r.bind::<wl_seat::WlSeat, _, _>(name, version.min(7), q, ());
                }
                "zxdg_exporter_v2" => s.exporter = Some(r.bind(name, 1, q, ())),
                "zxdg_importer_v2" => s.importer = Some(r.bind(name, 1, q, ())),
                "xdg_wm_dialog_v1" => s.dialog_manager = Some(r.bind(name, 1, q, ())),
                _ => {}
            }
        }
    }
}
impl Dispatch<wl_seat::WlSeat, ()> for Client {
    fn event(
        s: &mut Self,
        seat: &wl_seat::WlSeat,
        event: wl_seat::Event,
        _: &(),
        _: &Connection,
        q: &QueueHandle<Self>,
    ) {
        if matches!(event, wl_seat::Event::Capabilities { .. }) && !s.input_bound {
            seat.get_pointer(q, ());
            seat.get_keyboard(q, ());
            seat.get_touch(q, ());
            s.input_bound = true;
        }
    }
}
impl Dispatch<wl_pointer::WlPointer, ()> for Client {
    fn event(
        s: &mut Self,
        _: &wl_pointer::WlPointer,
        event: wl_pointer::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        if matches!(event, wl_pointer::Event::Button { .. }) {
            s.buttons += 1;
        }
    }
}
impl Dispatch<wl_keyboard::WlKeyboard, ()> for Client {
    fn event(
        s: &mut Self,
        _: &wl_keyboard::WlKeyboard,
        event: wl_keyboard::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        if matches!(event, wl_keyboard::Event::Key { .. }) {
            s.keys += 1;
        }
    }
}
impl Dispatch<wl_touch::WlTouch, ()> for Client {
    fn event(
        s: &mut Self,
        _: &wl_touch::WlTouch,
        event: wl_touch::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        match event {
            wl_touch::Event::Down { .. } => s.touch_downs += 1,
            wl_touch::Event::Cancel => s.touch_cancels += 1,
            _ => {}
        }
    }
}
impl Dispatch<xdg_wm_base::XdgWmBase, ()> for Client {
    fn event(
        _: &mut Self,
        o: &xdg_wm_base::XdgWmBase,
        e: xdg_wm_base::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        if let xdg_wm_base::Event::Ping { serial } = e {
            o.pong(serial);
        }
    }
}
impl Dispatch<xdg_surface::XdgSurface, ()> for Client {
    fn event(
        s: &mut Self,
        o: &xdg_surface::XdgSurface,
        e: xdg_surface::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        if let xdg_surface::Event::Configure { serial } = e {
            o.ack_configure(serial);
            s.configured = true;
        }
    }
}
impl Dispatch<wl_buffer::WlBuffer, ()> for Client {
    fn event(
        s: &mut Self,
        _: &wl_buffer::WlBuffer,
        e: wl_buffer::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        if let wl_buffer::Event::Release = e {
            s.releases += 1;
        }
    }
}
delegate_noop!(Client: ignore wl_compositor::WlCompositor);
delegate_noop!(Client: ignore wl_shm::WlShm);
delegate_noop!(Client: ignore wl_shm_pool::WlShmPool);
delegate_noop!(Client: ignore wl_surface::WlSurface);
delegate_noop!(Client: ignore xdg_toplevel::XdgToplevel);
struct Surface {
    surface: wl_surface::WlSurface,
    _xdg: xdg_surface::XdgSurface,
    _top: xdg_toplevel::XdgToplevel,
    _buffer: wl_buffer::WlBuffer,
    file: File,
}
struct Peer {
    conn: Connection,
    q: wayland_client::EventQueue<Client>,
    client: Client,
    surface: Option<Surface>,
}
struct World {
    state: CompositorState,
    socket: WaylandSocket,
    peers: Vec<Peer>,
    scale: u32,
}
impl World {
    fn new(scale: u32) -> Self {
        let mut world = Self {
            state: CompositorState::new(OutputConfig {
                physical_size: (W * scale, H * scale),
                scale: scale as f64,
                ..Default::default()
            }),
            socket: WaylandSocket::bind_headless(),
            peers: Vec::new(),
            scale,
        };
        world.socket.set_output(&world.state.output);
        world
    }
    fn tick(&mut self) {
        for p in &self.peers {
            p.conn.flush().unwrap();
        }
        self.socket.poll_clients(&mut self.state).unwrap();
        self.socket.send_configures(&mut self.state);
        for p in &mut self.peers {
            if let Some(g) = p.q.prepare_read() {
                let _ = g.read();
            }
            p.q.dispatch_pending(&mut p.client).unwrap();
        }
    }
    #[track_caller]
    fn until(&mut self, condition: impl Fn(&Self) -> bool) {
        let end = Instant::now() + Duration::from_secs(5);
        loop {
            self.tick();
            if condition(self) {
                return;
            }
            assert!(Instant::now() < end, "real portal client timed out");
            std::thread::sleep(Duration::from_millis(2));
        }
    }
    fn add(&mut self, top: bool) -> WindowId {
        let (server, client) = std::os::unix::net::UnixStream::pair().unwrap();
        client.set_nonblocking(true).unwrap();
        self.socket
            .insert_client_as_for_tests(server, false, false)
            .unwrap();
        let conn = Connection::from_socket(client).unwrap();
        let q = conn.new_event_queue();
        conn.display().get_registry(&q.handle(), ());
        let n = self.peers.len();
        self.peers.push(Peer {
            conn,
            q,
            client: Client::default(),
            surface: None,
        });
        self.until(|s| {
            let p = &s.peers[n].client;
            p.compositor.is_some() && p.shm.is_some() && p.wm.is_some()
        });
        let p = &self.peers[n];
        let q = p.q.handle();
        let surface = p.client.compositor.as_ref().unwrap().create_surface(&q, ());
        let xdg = p
            .client
            .wm
            .as_ref()
            .unwrap()
            .get_xdg_surface(&surface, &q, ());
        let role = xdg.get_toplevel(&q, ());
        let app = format!("bl900-client-{n}");
        role.set_app_id(app.clone());
        role.unset_maximized();
        surface.commit();
        self.until(|s| s.peers[n].client.configured);
        let (bw, bh) = (CW * self.scale, CH * self.scale);
        let file = tempfile::tempfile().unwrap();
        let pixels = if top {
            [90, 130, 180, 255].repeat((bw * bh) as usize)
        } else {
            [220, 80, 40, 255].repeat((bw * bh) as usize)
        };
        file.write_all_at(&pixels, 0).unwrap();
        let pool = self.peers[n].client.shm.as_ref().unwrap().create_pool(
            file.as_fd(),
            pixels.len() as i32,
            &q,
            (),
        );
        let buffer = pool.create_buffer(
            0,
            bw as i32,
            bh as i32,
            (bw * 4) as i32,
            wl_shm::Format::Argb8888,
            &q,
            (),
        );
        surface.set_buffer_scale(self.scale as i32);
        surface.attach(Some(&buffer), 0, 0);
        surface.damage_buffer(0, 0, bw as i32, bh as i32);
        surface.commit();
        pool.destroy();
        self.peers[n].surface = Some(Surface {
            surface,
            _xdg: xdg,
            _top: role,
            _buffer: buffer,
            file,
        });
        self.until(|s| {
            s.state
                .windows
                .values()
                .any(|w| w.app_id == app && w.client_pixels.is_some())
                && s.peers[n].client.releases > 0
        });
        *self
            .state
            .windows
            .iter()
            .find(|(_, w)| w.app_id == app)
            .unwrap()
            .0
    }
}

impl Dispatch<exported::ZxdgExportedV2, ()> for Client {
    fn event(
        s: &mut Self,
        _: &exported::ZxdgExportedV2,
        event: exported::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        if let exported::Event::Handle { handle } = event {
            s.handle = Some(handle);
        }
    }
}
impl Dispatch<imported::ZxdgImportedV2, ()> for Client {
    fn event(
        s: &mut Self,
        _: &imported::ZxdgImportedV2,
        event: imported::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        if let imported::Event::Destroyed = event {
            s.invalid_imports += 1;
        }
    }
}
delegate_noop!(Client: ignore exporter::ZxdgExporterV2);
delegate_noop!(Client: ignore importer::ZxdgImporterV2);
delegate_noop!(Client: ignore dialog_manager::XdgWmDialogV1);
delegate_noop!(Client: ignore dialog::XdgDialogV1);

fn attach(
    world: &mut World,
) -> (
    WindowId,
    WindowId,
    exported::ZxdgExportedV2,
    imported::ZxdgImportedV2,
    dialog::XdgDialogV1,
) {
    let parent = world.add(false);
    let child = world.add(true);
    let p = &world.peers[0];
    let export = p
        .client
        .exporter
        .as_ref()
        .expect("standard xdg-foreign exporter must be visible to applications")
        .export_toplevel(&p.surface.as_ref().unwrap().surface, &p.q.handle(), ());
    world.until(|w| w.peers[0].client.handle.is_some());
    let handle = world.peers[0].client.handle.clone().unwrap();
    assert!(!handle.is_empty());
    let p = &world.peers[1];
    let imported = p
        .client
        .importer
        .as_ref()
        .unwrap()
        .import_toplevel(handle, &p.q.handle(), ());
    imported.set_parent_of(&p.surface.as_ref().unwrap().surface);
    let modal = p.client.dialog_manager.as_ref().unwrap().get_xdg_dialog(
        &p.surface.as_ref().unwrap()._top,
        &p.q.handle(),
        (),
    );
    modal.set_modal();
    for _ in 0..20 {
        world.tick();
    }
    (parent, child, export, imported, modal)
}

#[test]
#[serial_test::serial]
fn bl900_real_cross_client_import_attaches_the_modal_picker() {
    let mut world = World::new(1);
    let (parent, child, export, imported, modal) = attach(&mut world);
    assert_eq!(
        world.state.windows[&child].sheet_parent,
        Some(parent),
        "the real imported client must attach to its exported parent"
    );
    assert!(
        !world.state.windows[&child].chrome,
        "a portal sheet has no server title bar"
    );
    assert_eq!(world.peers[1].client.invalid_imports, 0);
    assert!(world.state.portal_sheets[&child].modal);
    windows::set_focus(&mut world.state, Some(parent));
    assert_eq!(
        world.state.focused_window,
        Some(child),
        "a modal parent cannot regain keyboard focus"
    );
    let parent_rect = world.state.windows[&parent].geometry;
    let outside_child = (
        parent_rect.x + parent_rect.width as i32 / 2,
        parent_rect.y + 3,
    );
    assert_eq!(
        windows::pointer_window(&world.state, outside_child.0, outside_child.1),
        None,
        "a click on the dimmed parent is consumed, never passed through"
    );
    let old_child = world.state.windows[&child].geometry;
    world.state.windows.get_mut(&parent).unwrap().geometry.x += 30;
    world.state.windows.get_mut(&parent).unwrap().geometry.y += 20;
    world.tick();
    let moved = world.state.windows[&child].geometry;
    assert_eq!(
        (moved.x - old_child.x, moved.y - old_child.y),
        (30, 20),
        "the sheet follows parent movement"
    );
    modal.unset_modal();
    for _ in 0..10 {
        world.tick();
    }
    assert!(!world.state.portal_sheets[&child].modal);
    windows::set_focus(&mut world.state, Some(parent));
    assert_eq!(
        world.state.focused_window,
        Some(parent),
        "nonmodal requests leave the parent interactive"
    );
    imported.destroy();
    for _ in 0..10 {
        world.tick();
    }
    assert_eq!(world.state.windows[&child].sheet_parent, None);
    assert!(!world.state.portal_sheets.contains_key(&child));
    assert!(
        world.state.windows[&child].chrome,
        "detaching restores the standalone frame"
    );
    drop(export);
}

#[test]
#[serial_test::serial]
fn bl900_revoking_an_export_invalidates_the_import_and_releases_parent() {
    let mut world = World::new(1);
    let (parent, child, export, _imported, _modal) = attach(&mut world);
    export.destroy();
    for _ in 0..20 {
        world.tick();
    }
    assert_eq!(
        world.peers[1].client.invalid_imports, 1,
        "export revocation must notify the importing client"
    );
    assert_eq!(world.state.windows[&child].sheet_parent, None);
    windows::set_focus(&mut world.state, Some(parent));
    assert_eq!(world.state.focused_window, Some(parent));
}

#[test]
#[serial_test::serial]
fn bl900_two_importers_detach_independently_from_one_exported_parent() {
    let mut world = World::new(1);
    let (parent, child, _export, first, _modal) = attach(&mut world);
    let another = world.add(true);
    let handle = world.peers[0].client.handle.clone().unwrap();
    let p = &world.peers[2];
    let second = p
        .client
        .importer
        .as_ref()
        .unwrap()
        .import_toplevel(handle, &p.q.handle(), ());
    second.set_parent_of(&p.surface.as_ref().unwrap().surface);
    for _ in 0..20 {
        world.tick();
    }
    assert_eq!(world.state.windows[&another].sheet_parent, Some(parent));
    first.destroy();
    for _ in 0..20 {
        world.tick();
    }
    assert_eq!(
        world.state.windows[&child].sheet_parent, None,
        "destroying one importer must detach its own child"
    );
    assert_eq!(
        world.state.windows[&another].sheet_parent,
        Some(parent),
        "another importer's child remains attached"
    );
}

#[test]
#[serial_test::serial]
fn bl900_destroying_parent_surface_revokes_a_still_live_export() {
    let mut world = World::new(1);
    let (_parent, child, _export, _imported, _modal) = attach(&mut world);
    let p = world.peers[0].surface.as_ref().unwrap();
    p._top.destroy();
    p._xdg.destroy();
    p.surface.destroy();
    for _ in 0..20 {
        world.tick();
    }
    assert_eq!(
        world.peers[1].client.invalid_imports, 1,
        "a dead parent cannot retain a valid capability"
    );
    assert_eq!(world.state.windows[&child].sheet_parent, None);
}

#[test]
#[serial_test::serial]
fn bl900_x11_parent_identifier_attaches_to_a_real_xwayland_window() {
    use std::{ffi::OsString, path::Path};
    use x11rb::{
        connection::Connection as _,
        protocol::xproto::{ConnectionExt as _, *},
        wrapper::ConnectionExt as _,
    };
    assert!(
        Path::new("/usr/bin/Xwayland").is_file(),
        "BL900 requires the real Xwayland binary"
    );
    struct Environment(Vec<(&'static str, Option<OsString>)>);
    impl Drop for Environment {
        fn drop(&mut self) {
            for (key, value) in &self.0 {
                if let Some(value) = value {
                    std::env::set_var(key, value);
                } else {
                    std::env::remove_var(key);
                }
            }
        }
    }
    let keys = [
        "XDG_RUNTIME_DIR",
        "XDG_CONFIG_HOME",
        "DISPLAY",
        "SANKASI_NO_XWAYLAND",
    ];
    let _environment = Environment(
        keys.into_iter()
            .map(|key| (key, sankasi_env::var_os(key)))
            .collect(),
    );
    let runtime = tempfile::tempdir().unwrap();
    std::env::set_var("XDG_RUNTIME_DIR", runtime.path());
    std::env::set_var("XDG_CONFIG_HOME", runtime.path().join("config"));
    std::env::remove_var("SANKASI_NO_XWAYLAND");
    std::env::remove_var("DISPLAY");
    let mut world = World::new(1);
    world.socket = WaylandSocket::bind_with_output(&world.state.output).unwrap();
    let deadline = Instant::now() + Duration::from_secs(20);
    let display = loop {
        world.tick();
        if let Some(display) = std::fs::read_to_string(
            sankasi_compositor::wayland_socket::xwayland_display_file(runtime.path()),
        )
        .ok()
        .and_then(|text| text.lines().next().map(str::to_owned))
        {
            break display;
        }
        assert!(Instant::now() < deadline, "Xwayland did not start");
        std::thread::sleep(Duration::from_millis(5));
    };
    let (send, receive) = std::sync::mpsc::channel();
    let client = std::thread::spawn(move || {
        let (connection, screen) = x11rb::connect(Some(&display)).unwrap();
        let root = &connection.setup().roots[screen];
        let xid = connection.generate_id().unwrap();
        connection
            .create_window(
                x11rb::COPY_DEPTH_FROM_PARENT,
                xid,
                root.root,
                50,
                70,
                640,
                360,
                0,
                WindowClass::INPUT_OUTPUT,
                0,
                &CreateWindowAux::new().background_pixel(0x445566),
            )
            .unwrap();
        connection
            .change_property8(
                PropMode::REPLACE,
                xid,
                AtomEnum::WM_NAME,
                AtomEnum::STRING,
                b"BL900 real X11 parent",
            )
            .unwrap();
        connection.map_window(xid).unwrap();
        connection.flush().unwrap();
        send.send((xid, connection)).unwrap();
    });
    let (xid, connection) = loop {
        world.tick();
        if let Ok(pair) = receive.try_recv() {
            break pair;
        }
        assert!(Instant::now() < deadline, "X11 connection did not complete");
        std::thread::sleep(Duration::from_millis(5));
    };
    client.join().unwrap();
    world.until(|w| {
        w.state
            .windows
            .values()
            .any(|window| window.title == "BL900 real X11 parent" && window.client_pixels.is_some())
    });
    let parent = *world
        .state
        .windows
        .iter()
        .find(|(_, window)| window.title == "BL900 real X11 parent")
        .unwrap()
        .0;
    let child = world.add(true);
    let p = &world.peers[0];
    let imported = p.client.importer.as_ref().unwrap().import_toplevel(
        format!("x11:{xid:x}"),
        &p.q.handle(),
        (),
    );
    imported.set_parent_of(&p.surface.as_ref().unwrap().surface);
    for _ in 0..20 {
        world.tick();
    }
    assert_eq!(world.peers[0].client.invalid_imports, 0);
    assert_eq!(
        world.state.windows[&child].sheet_parent,
        Some(parent),
        "the legacy XID must resolve to its actual compositor window"
    );
    connection.destroy_window(xid).unwrap();
    connection.flush().unwrap();
    world.until(|w| w.peers[0].client.invalid_imports == 1);
    assert_eq!(world.state.windows[&child].sheet_parent, None);
}

#[test]
#[serial_test::serial]
fn bl900_actual_native_picker_has_frost_and_parent_dim_in_cpu_and_mesa() {
    use sankasi_compositor::{
        gpu::{GlContext, GpuCompositor, OffscreenTarget, Target},
        shell::capture_screenshot,
    };
    use std::{
        os::{fd::AsRawFd, unix::process::CommandExt},
        process::{Child, Command, Stdio},
    };
    struct Owned(Child);
    impl Drop for Owned {
        fn drop(&mut self) {
            let _ = self.0.kill();
            let _ = self.0.wait();
        }
    }
    let binary = std::env::var_os("SANKASI_BL900_FILES_BIN")
        .map(std::path::PathBuf::from)
        .or_else(|| {
            std::env::var_os("CARGO_TARGET_DIR")
                .map(|p| std::path::PathBuf::from(p).join("debug/sankasi-files"))
        })
        .unwrap();
    assert!(binary.is_file(),"build the real picker first with wscargo ws1 build -p sankasi-files --bin sankasi-files: {}",binary.display());
    for scale in [1, 2] {
        let mut world = World::new(scale);
        world.state.display_modes.reduced_motion = true;
        let parent = world.add(false);
        let p = &world.peers[0];
        let surface = p.surface.as_ref().unwrap();
        let mut pattern = Vec::with_capacity((CW * CH * scale * scale * 4) as usize);
        for _y in 0..CH * scale {
            for x in 0..CW * scale {
                let value = if (x / (8 * scale)) % 2 == 0 { 220 } else { 40 };
                pattern.extend_from_slice(&[value, value, value, 255]);
            }
        }
        surface.file.write_all_at(&pattern, 0).unwrap();
        surface.surface.attach(Some(&surface._buffer), 0, 0);
        surface
            .surface
            .damage_buffer(0, 0, (CW * scale) as i32, (CH * scale) as i32);
        surface.surface.commit();
        let seq = world.state.windows[&parent].client_seq;
        world.until(|w| w.state.windows[&parent].client_seq != seq);
        world.state.windows.get_mut(&parent).unwrap().geometry = Rect {
            x: 0,
            y: 28,
            width: W,
            height: H - 28,
        };
        world.state.motion.active.clear();
        world.state.retained.entering.clear();
        let before = capture_screenshot(&world.state).unwrap();
        let parent_rect = world.state.windows[&parent].geometry;
        let probe = (parent_rect.x + 24, parent_rect.y + 160);
        let sample = |frame: &[u8], point: (i32, i32)| -> [u8; 3] {
            let index =
                ((point.1 as u32 * scale) * (W * scale) + point.0 as u32 * scale) as usize * 4;
            frame[index..index + 3].try_into().unwrap()
        };
        let original = sample(&before, probe);
        let p = &world.peers[0];
        let _export = p.client.exporter.as_ref().unwrap().export_toplevel(
            &p.surface.as_ref().unwrap().surface,
            &p.q.handle(),
            (),
        );
        world.until(|w| w.peers[0].client.handle.is_some());
        let handle = world.peers[0].client.handle.clone().unwrap();
        let (server, client) = std::os::unix::net::UnixStream::pair().unwrap();
        world
            .socket
            .insert_client_as_for_tests(server, false, false)
            .unwrap();
        let fd = client.as_raw_fd();
        let home = tempfile::tempdir().unwrap();
        std::fs::write(home.path().join("a-picker-file.txt"), "real native picker").unwrap();
        let request = serde_json::json!({"mode":"open","title":"BL900 Native Picker","parent_window":format!("wayland:{handle}"),"modal":true});
        let log = std::fs::File::create(
            std::env::temp_dir().join(format!("dev-bl900-native-{scale}.log")),
        )
        .unwrap();
        let mut command = Command::new(&binary);
        command
            .args([
                "--pick",
                "--request",
                &request.to_string(),
                "--result",
                home.path().join("result.json").to_str().unwrap(),
            ])
            .env("WAYLAND_SOCKET", fd.to_string())
            .env("HOME", home.path())
            .env("XDG_CONFIG_HOME", home.path().join("config"))
            .stdout(Stdio::null())
            .stderr(log);
        unsafe {
            command.pre_exec(move || {
                let flags = libc::fcntl(fd, libc::F_GETFD);
                if flags < 0 || libc::fcntl(fd, libc::F_SETFD, flags & !libc::FD_CLOEXEC) < 0 {
                    return Err(std::io::Error::last_os_error());
                }
                Ok(())
            });
        }
        let mut process = Owned(command.spawn().unwrap());
        drop(client);
        world.until(|w| {
            w.state.windows.values().any(|window| {
                window.app_id == "sankasi-files"
                    && window.sheet_parent == Some(parent)
                    && window.client_pixels.as_ref().is_some_and(|p| {
                        window.geometry.width == p.width / p.scale.max(1)
                            && window.geometry.height == p.height / p.scale.max(1)
                            && p.pixels.chunks_exact(4).any(|p| p[3] > 0 && p[3] < 255)
                    })
            })
        });
        let child = *world
            .state
            .windows
            .iter()
            .find(|(_, w)| w.app_id == "sankasi-files")
            .unwrap()
            .0;
        world.state.motion.active.clear();
        world.state.retained.entering.clear();
        assert!(!world.state.windows[&child].chrome);
        let child_rect = world.state.windows[&child].geometry;
        assert!(probe.0 < child_rect.x - 64, "the parent dim probe must be outside the sheet and its shadow: parent={parent_rect:?}, child={child_rect:?}, probe={probe:?}");
        let cb = world.state.windows[&child].client_pixels.as_ref().unwrap();
        assert!(
            cb.pixels.chunks_exact(4).any(|p| p[3] == 255),
            "native picker keeps opaque control/text pixels"
        );
        let cpu = capture_screenshot(&world.state).unwrap();
        let dimmed = sample(&cpu, probe);
        for c in 0..3 {
            let expected = (original[c] as f32
                * (255 - sankasi_compositor::portal_sheets::DIM_ALPHA) as f32
                / 255.0)
                .round() as i32;
            assert!(
                (dimmed[c] as i32 - expected).abs() <= 2,
                "CPU parent dim must be one scrim: {original:?} -> {dimmed:?}"
            );
        }
        let mut local_x = 300;
        local_x += (6 - (child_rect.x + local_x - parent_rect.x).rem_euclid(8)).rem_euclid(8);
        let local_y = 250;
        let alpha_at = |x: i32| {
            cb.pixels[((local_y as u32 * scale) * cb.width + x as u32 * scale) as usize * 4 + 3]
        };
        assert!(
            (203..=205).contains(&alpha_at(local_x))
                && (203..=205).contains(&alpha_at(local_x + 4)),
            "the sampled native body must be glass, not a control"
        );
        let points = [
            (child_rect.x + local_x, child_rect.y + local_y),
            (child_rect.x + local_x + 4, child_rect.y + local_y),
        ];
        let a = sample(&cpu, points[0]);
        let b = sample(&cpu, points[1]);
        assert!(
            (0..3).all(|c| (a[c] as i32 - b[c] as i32).abs() < 10),
            "glass must blur the checkerboard rather than plain-alpha paste: {a:?} / {b:?}"
        );
        let gl = GlContext::new(None).expect("BL900 requires Mesa surfaceless EGL on the build host");
        let target = OffscreenTarget::new(&gl.gl, W * scale, H * scale).unwrap();
        let mut gpu =
            GpuCompositor::new(gl, Target::Offscreen(target), (W * scale, H * scale), true)
                .unwrap();
        let before_layered = gpu.layered_frames;
        gpu.frame(&world.state, true, 0).unwrap();
        assert_eq!(
            gpu.layered_frames,
            before_layered + 1,
            "the actual native sheet must use layered GPU composition"
        );
        let gpu_frame = gpu.read_offscreen().unwrap();
        for point in [probe, points[0], points[1]] {
            let a = sample(&cpu, point);
            let b = sample(&gpu_frame, point);
            assert!(
                (0..3).all(|c| (a[c] as i32 - b[c] as i32).abs() <= 6),
                "CPU/Mesa sheet pixels disagree at {point:?}: {a:?} / {b:?}"
            );
        }
        process.0.kill().unwrap();
        process.0.wait().unwrap();
        world.until(|w| !w.state.windows.contains_key(&child));
        windows::set_focus(&mut world.state, Some(parent));
        assert_eq!(world.state.focused_window, Some(parent));
        let restored = capture_screenshot(&world.state).unwrap();
        assert_eq!(
            sample(&restored, probe),
            original,
            "closing the picker removes the parent scrim"
        );
        let count = gpu.layered_frames;
        gpu.frame(&world.state, true, 0).unwrap();
        assert_eq!(gpu.layered_frames, count + 1);
        assert_eq!(
            sample(&gpu.read_offscreen().unwrap(), probe),
            original,
            "GPU damage/cache also removes the scrim"
        );
    }
}

#[test]
#[serial_test::serial]
fn bl900_modal_parent_input_is_blocked_on_real_keyboard_pointer_and_touch_resources() {
    use sankasi_compositor::{
        input::InputSeat,
        state::{PendingPointerEvent as P, PendingTouchEvent as T},
    };
    let mut world = World::new(1);
    let (parent, child, _export, _imported, modal) = attach(&mut world);
    let pg = world.state.windows[&parent].geometry;
    let point = (pg.x + pg.width as i32 / 2, pg.y + 3);
    let mut seat = InputSeat::new_test(W, H);
    modal.unset_modal();
    for _ in 0..10 {
        world.tick();
    }
    windows::set_focus(&mut world.state, Some(parent));
    world.socket.send_pointer_button(
        272,
        true,
        point.0 as f64,
        point.1 as f64,
        Some(parent),
        &mut world.state,
    );
    world.state.pending_touch_events.push(T::Down {
        slot: 0,
        x: point.0 as f64,
        y: point.1 as f64,
        time: 1,
        target: Some(parent),
    });
    world.state.pending_touch_events.push(T::Frame);
    world.socket.send_touch_events(&mut world.state);
    for _ in 0..10 {
        world.tick();
    }
    assert_eq!(
        world.peers[0].client.buttons, 1,
        "the pre-modal parent has a real pointer grab"
    );
    assert_eq!(
        world.peers[0].client.touch_downs, 1,
        "the pre-modal parent has a real touch grab"
    );
    modal.set_modal();
    for _ in 0..10 {
        world.tick();
    }
    world.socket.deliver_pointer_events(&mut world.state);
    world.socket.send_touch_events(&mut world.state);
    world.socket.send_pointer_button(
        272,
        false,
        point.0 as f64,
        point.1 as f64,
        Some(parent),
        &mut world.state,
    );
    for pressed in [true, false] {
        world
            .socket
            .send_keyboard_key(30, pressed, Some(parent), &mut world.state);
    }
    for _ in 0..10 {
        world.tick();
    }
    assert_eq!(
        world.peers[0].client.buttons, 1,
        "releasing a cancelled grab does not re-enter the parent"
    );
    assert_eq!(
        world.peers[0].client.touch_cancels, 1,
        "an existing parent touch grab is cancelled"
    );
    assert_eq!(
        world.peers[0].client.keys, 0,
        "stale queued parent keys are not delivered to it"
    );
    assert_eq!(
        world.peers[1].client.keys, 2,
        "the modal sheet receives the keyboard pair"
    );
    seat.simulate_pointer_motion(
        point.0 as f64 - seat.cursor.x,
        point.1 as f64 - seat.cursor.y,
        &mut world.state,
    );
    for pressed in [true, false] {
        let target = seat.simulate_pointer_button(272, pressed, &mut world.state);
        world.state.pending_pointer_events.push(P::Button(
            272,
            pressed,
            point.0 as f64,
            point.1 as f64,
            target,
        ));
    }
    world.socket.deliver_pointer_events(&mut world.state);
    for _ in 0..10 {
        world.tick();
    }
    assert_eq!(
        world.state.focused_window,
        Some(child),
        "clicking the dimmed parent keeps the sheet focused"
    );
    assert_eq!(world.peers[0].client.buttons, 1);
    assert_eq!(
        world.peers[1].client.buttons, 0,
        "the consumed parent click is not delivered outside the sheet"
    );
    modal.unset_modal();
    for _ in 0..10 {
        world.tick();
    }
    for pressed in [true, false] {
        world.socket.send_pointer_button(
            272,
            pressed,
            point.0 as f64,
            point.1 as f64,
            Some(parent),
            &mut world.state,
        );
    }
    for pressed in [true, false] {
        world
            .socket
            .send_keyboard_key(30, pressed, Some(parent), &mut world.state);
    }
    for _ in 0..10 {
        world.tick();
    }
    assert_eq!(
        world.peers[0].client.buttons, 3,
        "nonmodal parents remain independently interactive"
    );
    assert_eq!(world.peers[0].client.keys, 2);
}

#[test]
#[serial_test::serial]
fn bl900_sheet_visibility_and_readable_size_follow_its_parent() {
    let mut world = World::new(1);
    let (parent, child, _export, _imported, _modal) = attach(&mut world);
    world.state.windows.get_mut(&parent).unwrap().geometry = Rect {
        x: 200,
        y: 150,
        width: 320,
        height: 180,
    };
    world.state.windows.get_mut(&child).unwrap().geometry = Rect {
        x: 0,
        y: 0,
        width: 640,
        height: 360,
    };
    world.tick();
    let rect = world.state.windows[&child].geometry;
    assert_eq!(
        (rect.width, rect.height),
        (640, 360),
        "a small parent must not truncate the picker controls"
    );
    assert_eq!(rect.x, 40);
    assert_eq!(rect.y, 158);
    world.state.windows.get_mut(&parent).unwrap().minimized = true;
    assert!(!windows::is_window_visible(&world.state, child));
    world.state.windows.get_mut(&parent).unwrap().minimized = false;
    assert!(windows::is_window_visible(&world.state, child));
    let order = windows::stacking_order(&world.state);
    assert!(order.iter().position(|id| *id == parent) < order.iter().position(|id| *id == child));
}

#[test]
#[serial_test::serial]
fn bl900_unknown_capability_is_revoked_without_blocking_any_window() {
    let mut world = World::new(1);
    let parent = world.add(true);
    let child = world.add(true);
    let peer = &world.peers[1];
    let imported = peer.client.importer.as_ref().unwrap().import_toplevel(
        "bl900-never-exported-capability".into(),
        &peer.q.handle(),
        (),
    );
    imported.set_parent_of(&peer.surface.as_ref().unwrap().surface);
    world.until(|w| w.peers[1].client.invalid_imports == 1);
    assert!(world.state.portal_sheets.is_empty());
    assert_eq!(world.state.windows[&child].sheet_parent, None);
    windows::set_focus(&mut world.state, Some(parent));
    assert_eq!(world.state.focused_window, Some(parent));
    assert_eq!(windows::stacking_order(&world.state).last(), Some(&parent));
    imported.destroy();
    for _ in 0..10 {
        world.tick();
    }
    assert_eq!(world.peers[1].client.invalid_imports, 1);
}

#[test]
#[serial_test::serial]
fn bl900_modal_family_leaves_unrelated_app_focus_and_hit_testing_intact() {
    let mut world = World::new(1);
    let (parent, child, _export, _imported, modal) = attach(&mut world);
    let unrelated = world.add(true);
    world.state.windows.get_mut(&unrelated).unwrap().geometry = Rect {
        x: 950,
        y: 500,
        width: 250,
        height: 180,
    };
    windows::set_focus(&mut world.state, Some(unrelated));
    assert_eq!(world.state.focused_window, Some(unrelated));
    assert_eq!(
        windows::pointer_window(&world.state, 1050, 570),
        Some(unrelated)
    );
    assert_eq!(
        windows::stacking_order(&world.state).last(),
        Some(&unrelated)
    );
    windows::set_focus(&mut world.state, Some(parent));
    assert_eq!(world.state.focused_window, Some(child));
    assert_eq!(windows::stacking_order(&world.state).last(), Some(&child));
    modal.unset_modal();
    for _ in 0..10 {
        world.tick();
    }
    windows::set_focus(&mut world.state, Some(parent));
    assert_eq!(world.state.focused_window, Some(parent));
    let order = windows::stacking_order(&world.state);
    let index = |id| order.iter().position(|entry| *entry == id).unwrap();
    assert!(index(unrelated) < index(parent) && index(parent) < index(child));
}

#[test]
#[serial_test::serial]
fn bl2499_parentless_modal_dialog_opens_centred_at_its_own_size_and_a_sheet_stays_a_sheet() {
    let mut world = World::new(1);
    // the parented case: the sheet is attached to its parent, not maximised, no server frame
    let (parent, child, _export, _imported, _modal) = attach(&mut world);
    assert_eq!(world.state.windows[&child].sheet_parent, Some(parent));
    assert!(!world.state.windows[&child].maximized, "a parented sheet is not maximised");
    // the parentless case: a modal hint and no parent is a dialog, centred, at its requested size (no limits given: 560 x 480)
    let loose = world.add(true);
    let p = &world.peers[2];
    let hint = p.client.dialog_manager.as_ref().unwrap().get_xdg_dialog(&p.surface.as_ref().unwrap()._top, &p.q.handle(), ());
    hint.set_modal();
    for _ in 0..20 {
        world.tick();
    }
    let w = &world.state.windows[&loose];
    assert!(!w.maximized, "a parentless dialog is not maximised: {:?}", w.geometry);
    assert_eq!((w.geometry.width, w.geometry.height), (560, 480), "{:?}", w.geometry);
    assert_eq!(w.sheet_parent, None);
    assert!(w.geometry.x > 0, "centred: {:?}", w.geometry);
}
