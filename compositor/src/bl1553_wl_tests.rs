//! BL1553 / BL1552: real Wayland clients against the compositor.
//! (a) a client that sets the password purpose on a text-input switches capture of its window off, seen through a
//!     screencopy; (b) a client whose surface is unmapped, destroyed or disconnected loses its generation handle, and a
//!     reconnecting client gets a fresh one.
use super::server;
use crate::state::{CompositorState, OutputConfig, Rect, WindowId};
use std::io::Write;
use std::os::{fd::AsFd, unix::net::UnixStream};
use std::sync::mpsc;
use std::time::{Duration, Instant};
use wayland_client::protocol::{
    wl_buffer, wl_compositor, wl_output, wl_registry, wl_seat, wl_shm, wl_shm_pool, wl_surface,
};
use wayland_client::{delegate_noop, Connection, Dispatch, QueueHandle};
use wayland_protocols::{
    wp::text_input::zv3::client::{
        zwp_text_input_manager_v3, zwp_text_input_v3::{self, ContentHint, ContentPurpose},
    },
    xdg::shell::client::{xdg_surface, xdg_toplevel, xdg_wm_base},
};
use wayland_protocols_wlr::screencopy::v1::client::{zwlr_screencopy_frame_v1, zwlr_screencopy_manager_v1};

pub(super) const APP: &str = "org.example.secure";
const SECRET_BGRA: [u8; 4] = [40, 80, 200, 255];

#[derive(Default)]
struct App {
    compositor: Option<wl_compositor::WlCompositor>,
    shm: Option<wl_shm::WlShm>,
    wm: Option<xdg_wm_base::XdgWmBase>,
    seat: Option<wl_seat::WlSeat>,
    ti_mgr: Option<zwp_text_input_manager_v3::ZwpTextInputManagerV3>,
    configured: bool,
}
impl Dispatch<wl_registry::WlRegistry, ()> for App {
    fn event(s: &mut Self, r: &wl_registry::WlRegistry, e: wl_registry::Event, _: &(), _: &Connection, q: &QueueHandle<Self>) {
        if let wl_registry::Event::Global { name, interface, version } = e {
            match interface.as_str() {
                "wl_compositor" => s.compositor = Some(r.bind(name, version.min(4), q, ())),
                "wl_shm" => s.shm = Some(r.bind(name, 1, q, ())),
                "xdg_wm_base" => s.wm = Some(r.bind(name, 1, q, ())),
                "wl_seat" => s.seat = Some(r.bind(name, version.min(5), q, ())),
                "zwp_text_input_manager_v3" => s.ti_mgr = Some(r.bind(name, 1, q, ())),
                _ => {}
            }
        }
    }
}
impl Dispatch<xdg_wm_base::XdgWmBase, ()> for App {
    fn event(_: &mut Self, wm: &xdg_wm_base::XdgWmBase, e: xdg_wm_base::Event, _: &(), _: &Connection, _: &QueueHandle<Self>) {
        if let xdg_wm_base::Event::Ping { serial } = e {
            wm.pong(serial);
        }
    }
}
impl Dispatch<xdg_surface::XdgSurface, ()> for App {
    fn event(s: &mut Self, surface: &xdg_surface::XdgSurface, e: xdg_surface::Event, _: &(), _: &Connection, _: &QueueHandle<Self>) {
        if let xdg_surface::Event::Configure { serial } = e {
            surface.ack_configure(serial);
            s.configured = true;
        }
    }
}
delegate_noop!(App: ignore wl_compositor::WlCompositor);
delegate_noop!(App: ignore wl_shm::WlShm);
delegate_noop!(App: ignore wl_shm_pool::WlShmPool);
delegate_noop!(App: ignore wl_surface::WlSurface);
delegate_noop!(App: ignore wl_buffer::WlBuffer);
delegate_noop!(App: ignore wl_seat::WlSeat);
delegate_noop!(App: ignore xdg_toplevel::XdgToplevel);
delegate_noop!(App: ignore zwp_text_input_manager_v3::ZwpTextInputManagerV3);
impl Dispatch<zwp_text_input_v3::ZwpTextInputV3, ()> for App {
    fn event(_: &mut Self, _: &zwp_text_input_v3::ZwpTextInputV3, _: zwp_text_input_v3::Event, _: &(), _: &Connection, _: &QueueHandle<Self>) {}
}

pub(super) enum Cmd {
    /// sleep this many ms, then commit (a slow client)
    SlowCommit(u64),
    /// the focused field is a password field (true) or an ordinary one (false)
    Password(bool),
    /// wl_surface.attach(NULL) + commit
    Unmap,
    /// a buffer again
    Remap,
    /// create this many more wl_surfaces (BL1762: the surface limit)
    Surfaces(u32),
    /// BL1966: n more surfaces, each committing a side x side buffer of its own
    Buffers(u32, u32),
    Quit,
}

/// A client that maps one 128x96 window of SECRET and takes commands.
pub(super) fn spawn_app(
    server: &mut server::WaylandDisplay,
) -> (mpsc::Sender<Cmd>, mpsc::Receiver<&'static str>, std::thread::JoinHandle<()>) {
    let (ours, theirs) = UnixStream::pair().unwrap();
    server.insert_client_with(ours, false, false).unwrap();
    let (stage_tx, stage_rx) = mpsc::channel();
    let (cmd_tx, cmd_rx) = mpsc::channel();
    let join = std::thread::spawn(move || {
        let conn = Connection::from_socket(theirs).unwrap();
        let mut queue = conn.new_event_queue::<App>();
        let qh = queue.handle();
        conn.display().get_registry(&qh, ());
        let mut s = App::default();
        queue.roundtrip(&mut s).unwrap();
        let surface = s.compositor.as_ref().unwrap().create_surface(&qh, ());
        let xdg = s.wm.as_ref().unwrap().get_xdg_surface(&surface, &qh, ());
        let top = xdg.get_toplevel(&qh, ());
        top.set_app_id(APP.into());
        surface.commit();
        while !s.configured {
            queue.roundtrip(&mut s).unwrap();
        }
        let mut file = tempfile::tempfile().unwrap();
        let pixels = SECRET_BGRA.repeat(128 * 96);
        file.write_all(&pixels).unwrap();
        let pool = s.shm.as_ref().unwrap().create_pool(file.as_fd(), pixels.len() as i32, &qh, ());
        let buffer = pool.create_buffer(0, 128, 96, 128 * 4, wl_shm::Format::Argb8888, &qh, ());
        let ti = s.ti_mgr.as_ref().expect("text-input manager advertised").get_text_input(s.seat.as_ref().unwrap(), &qh, ());
        surface.attach(Some(&buffer), 0, 0);
        surface.damage_buffer(0, 0, 128, 96);
        surface.commit();
        queue.roundtrip(&mut s).unwrap();
        stage_tx.send("mapped").unwrap();
        while let Ok(cmd) = cmd_rx.recv() {
            let stage = match cmd {
                Cmd::Password(on) => {
                    if on {
                        ti.enable();
                        ti.set_content_type(ContentHint::None, ContentPurpose::Password);
                    } else {
                        ti.set_content_type(ContentHint::None, ContentPurpose::Normal);
                        ti.disable();
                    }
                    ti.commit();
                    if on { "secure" } else { "normal" }
                }
                Cmd::Unmap => {
                    surface.attach(None, 0, 0);
                    surface.commit();
                    "unmapped"
                }
                Cmd::Remap => {
                    surface.attach(Some(&buffer), 0, 0);
                    surface.damage_buffer(0, 0, 128, 96);
                    surface.commit();
                    "remapped"
                }
                Cmd::SlowCommit(ms) => {
                    std::thread::sleep(Duration::from_millis(ms));
                    surface.attach(Some(&buffer), 0, 0);
                    surface.damage_buffer(0, 0, 128, 96);
                    surface.commit();
                    "slow"
                }
                Cmd::Surfaces(n) => {
                    let mut extra = Vec::new();
                    for _ in 0..n {
                        extra.push(s.compositor.as_ref().unwrap().create_surface(&qh, ()));
                    }
                    // a protocol error ends the connection: the roundtrip fails, which is what the test looks for
                    let refused = conn.flush().is_err() || queue.roundtrip(&mut s).is_err();
                    stage_tx.send(if refused { "refused" } else { "surfaces" }).unwrap();
                    return;
                }
                Cmd::Buffers(n, side) => {
                    let mut keep = Vec::new();
                    for _ in 0..n {
                        let surf = s.compositor.as_ref().unwrap().create_surface(&qh, ());
                        let mut f = tempfile::tempfile().unwrap();
                        let px = SECRET_BGRA.repeat((side * side) as usize);
                        f.write_all(&px).unwrap();
                        let pool = s.shm.as_ref().unwrap().create_pool(f.as_fd(), px.len() as i32, &qh, ());
                        let buf = pool.create_buffer(0, side as i32, side as i32, (side * 4) as i32, wl_shm::Format::Argb8888, &qh, ());
                        surf.attach(Some(&buf), 0, 0);
                        surf.damage_buffer(0, 0, side as i32, side as i32);
                        surf.commit();
                        keep.push((surf, buf, pool, f));
                    }
                    // a protocol error ends the connection: the roundtrip fails
                    let refused = conn.flush().is_err() || queue.roundtrip(&mut s).is_err();
                    stage_tx.send(if refused { "refused" } else { "buffers" }).unwrap();
                    if refused {
                        return;
                    }
                    std::mem::forget(keep);
                    continue;
                }
                Cmd::Quit => return, // the connection drops: a disconnect
            };
            queue.roundtrip(&mut s).unwrap();
            stage_tx.send(stage).unwrap();
        }
    });
    (cmd_tx, stage_rx, join)
}

pub(super) fn pump_until(server: &mut server::WaylandDisplay, state: &mut CompositorState, mut done: impl FnMut(&mut CompositorState) -> bool) {
    let deadline = Instant::now() + Duration::from_secs(10);
    loop {
        server.dispatch_clients().unwrap();
        server.drain_pending_buffers(state);
        if done(state) {
            return;
        }
        assert!(Instant::now() < deadline, "timed out");
        std::thread::sleep(Duration::from_millis(2));
    }
}

pub(super) fn pump_stage(server: &mut server::WaylandDisplay, state: &mut CompositorState, rx: &mpsc::Receiver<&'static str>, want: &str) {
    let mut got = None;
    pump_until(server, state, |_| {
        got = rx.try_recv().ok();
        got.is_some()
    });
    assert_eq!(got.unwrap(), want);
}

// ---- a grim-like client: one wlr-screencopy of the output ----------------------------------------------------------
#[derive(Default)]
struct Grab {
    mgr: Option<zwlr_screencopy_manager_v1::ZwlrScreencopyManagerV1>,
    out: Option<wl_output::WlOutput>,
    shm: Option<wl_shm::WlShm>,
    info: Option<(u32, u32, u32)>,
    ready: bool,
    failed: bool,
}
impl Dispatch<wl_registry::WlRegistry, ()> for Grab {
    fn event(s: &mut Self, r: &wl_registry::WlRegistry, e: wl_registry::Event, _: &(), _: &Connection, q: &QueueHandle<Self>) {
        if let wl_registry::Event::Global { name, interface, version } = e {
            match interface.as_str() {
                "zwlr_screencopy_manager_v1" => s.mgr = Some(r.bind(name, version.min(3), q, ())),
                "wl_output" if s.out.is_none() => s.out = Some(r.bind(name, 1, q, ())),
                "wl_shm" => s.shm = Some(r.bind(name, 1, q, ())),
                _ => {}
            }
        }
    }
}
delegate_noop!(Grab: ignore wl_output::WlOutput);
delegate_noop!(Grab: ignore wl_shm::WlShm);
delegate_noop!(Grab: ignore wl_shm_pool::WlShmPool);
delegate_noop!(Grab: ignore wl_buffer::WlBuffer);
delegate_noop!(Grab: ignore zwlr_screencopy_manager_v1::ZwlrScreencopyManagerV1);
impl Dispatch<zwlr_screencopy_frame_v1::ZwlrScreencopyFrameV1, ()> for Grab {
    fn event(s: &mut Self, _: &zwlr_screencopy_frame_v1::ZwlrScreencopyFrameV1, e: zwlr_screencopy_frame_v1::Event, _: &(), _: &Connection, _: &QueueHandle<Self>) {
        match e {
            zwlr_screencopy_frame_v1::Event::Buffer { width, height, stride, .. } => s.info = Some((width, height, stride)),
            zwlr_screencopy_frame_v1::Event::Ready { .. } => s.ready = true,
            zwlr_screencopy_frame_v1::Event::Failed => s.failed = true,
            _ => {}
        }
    }
}

/// The compositor's picture as a screencopy client gets it: (width, bytes).
fn screencopy(server: &mut server::WaylandDisplay, state: &mut CompositorState) -> (u32, Vec<u8>) {
    let (srv, cli) = UnixStream::pair().unwrap();
    server.insert_client_with(srv, true, false).unwrap();
    let client = std::thread::spawn(move || {
        let conn = Connection::from_socket(cli).unwrap();
        let mut q = conn.new_event_queue::<Grab>();
        let qh = q.handle();
        conn.display().get_registry(&qh, ());
        let mut s = Grab::default();
        q.roundtrip(&mut s).map_err(|e| e.to_string())?;
        let (mgr, out, shm) = (s.mgr.clone().ok_or("no screencopy")?, s.out.clone().ok_or("no output")?, s.shm.clone().ok_or("no shm")?);
        let frame = mgr.capture_output(0, &out, &qh, ());
        q.roundtrip(&mut s).map_err(|e| e.to_string())?;
        let (w, h, stride) = s.info.ok_or("no buffer event")?;
        let file = tempfile::tempfile().map_err(|e| e.to_string())?;
        file.set_len((stride * h) as u64).map_err(|e| e.to_string())?;
        let pool = shm.create_pool(file.as_fd(), (stride * h) as i32, &qh, ());
        let buffer = pool.create_buffer(0, w as i32, h as i32, stride as i32, wl_shm::Format::Argb8888, &qh, ());
        frame.copy(&buffer);
        let t0 = Instant::now();
        while !s.ready && !s.failed && t0.elapsed() < Duration::from_secs(5) {
            q.roundtrip(&mut s).map_err(|e| e.to_string())?;
        }
        if !s.ready {
            return Err("copy did not become ready".to_string());
        }
        let mut bytes = vec![0u8; (stride * h) as usize];
        std::os::unix::fs::FileExt::read_exact_at(&file, &mut bytes, 0).map_err(|e| e.to_string())?;
        Ok::<_, String>((stride / 4, bytes))
    });
    let start = Instant::now();
    while !client.is_finished() && start.elapsed() < Duration::from_secs(10) {
        server.dispatch_clients().unwrap();
        server.drain_pending_buffers(state);
        std::thread::sleep(Duration::from_millis(2));
    }
    client.join().unwrap().unwrap_or_else(|e| panic!("screencopy: {e}"))
}

fn pixel(frame: &(u32, Vec<u8>), x: u32, y: u32) -> [u8; 4] {
    let i = ((y * frame.0 + x) * 4) as usize;
    [frame.1[i], frame.1[i + 1], frame.1[i + 2], frame.1[i + 3]]
}

pub(super) fn fixture() -> (server::WaylandDisplay, CompositorState) {
    let config = OutputConfig {
        name: "HEADLESS-1".into(),
        physical_size: (320, 240),
        scale: 1.0,
        refresh_hz: 60,
        ..Default::default()
    };
    let mut state = CompositorState::new(config.clone());
    state.display_modes.reduced_motion = true;
    let server = server::WaylandDisplay::new(&config).unwrap();
    (server, state)
}

/// Place the mapped window where the tests look (the same fixed geometry the other protocol tests use).
pub(super) fn settle(state: &mut CompositorState) -> WindowId {
    let id = state.windows.values().find(|w| w.app_id == APP).expect("the xdg client mapped").id;
    let w = state.windows.get_mut(&id).unwrap();
    w.geometry = Rect { x: 40, y: 40, width: 128, height: 96 };
    w.chrome = false;
    w.ssd_radius = 0;
    w.maximized = false;
    state.motion.active.clear();
    crate::windows::set_focus(state, Some(id));
    id
}

#[test]
#[serial_test::serial(gpu)]
fn bl1553_a_password_purpose_from_a_real_client_blanks_a_screencopy_of_its_window() {
    let _home = crate::home_guard();
    let _opt_in = crate::screencopy_protocol::hold_user_screencopy(true);
    let (mut server, mut state) = fixture();
    let (cmd, stages, app) = spawn_app(&mut server);
    pump_stage(&mut server, &mut state, &stages, "mapped");
    let id = settle(&mut state);
    state.capture_guard.take_events();

    // an ordinary field: the screencopy shows the window
    let open = screencopy(&mut server, &mut state);
    assert_eq!(pixel(&open, 80, 80), SECRET_BGRA, "the window is in the copy");
    assert_eq!(state.capture_guard.secure_indicator(), None);
    assert!(state.capture_guard.take_events().is_empty());

    // the client focuses a password field
    cmd.send(Cmd::Password(true)).unwrap();
    pump_stage(&mut server, &mut state, &stages, "secure");
    assert_eq!(state.capture_guard.secure_indicator(), Some(id.0), "the shell indicator is on");
    let secured = screencopy(&mut server, &mut state);
    assert_eq!(pixel(&secured, 80, 80), [0, 0, 0, 255], "the window is the placeholder in the copy");
    assert!(
        secured.1.chunks_exact(4).all(|p| p != SECRET_BGRA),
        "none of the window's pixels are in the copy"
    );
    let ev = state.capture_guard.take_events();
    assert_eq!(ev.len(), 1, "one CaptureBlocked for the one attempt: {ev:?}");
    assert_eq!((ev[0].surface, ev[0].reason), (id.0, crate::or10::CaptureBlockReason::SecureInput));

    // the purpose changes back: capture is on again
    cmd.send(Cmd::Password(false)).unwrap();
    pump_stage(&mut server, &mut state, &stages, "normal");
    assert_eq!(state.capture_guard.secure_indicator(), None);
    let again = screencopy(&mut server, &mut state);
    assert_eq!(pixel(&again, 80, 80), SECRET_BGRA);
    assert!(state.capture_guard.take_events().is_empty());

    cmd.send(Cmd::Quit).unwrap();
    app.join().unwrap();
}

#[test]
fn bl1552_unmap_disconnect_and_reconnect_follow_the_generation_handle() {
    let (mut server, mut state) = fixture();
    let (cmd, stages, app) = spawn_app(&mut server);
    pump_stage(&mut server, &mut state, &stages, "mapped");
    let id = settle(&mut state);
    let h0 = state.surface_handles.current(id.0).expect("the window has a handle");
    assert_eq!(h0.generation, 0);
    assert!(state.surface_handles.composite(h0, 0).is_ok());

    // the buffer is released without a replacement: the surface is lost, the handle is refused
    cmd.send(Cmd::Unmap).unwrap();
    pump_stage(&mut server, &mut state, &stages, "unmapped");
    let drawn = state.surface_handles.draw_calls();
    assert!(state.surface_handles.composite(h0, 0).is_err(), "the stale handle is refused");
    assert_eq!(state.surface_handles.draw_calls(), drawn, "and produces no draw call");
    let lost = state.surface_handles.current(id.0).unwrap();
    assert_eq!(lost.generation, 1, "the loss bumped the generation");

    // it maps again: generation + 1, drawn again
    cmd.send(Cmd::Remap).unwrap();
    pump_stage(&mut server, &mut state, &stages, "remapped");
    let h1 = state.surface_handles.current(id.0).unwrap();
    assert_eq!(h1.generation, h0.generation + 1);
    assert!(state.surface_handles.composite(h1, 0).is_ok());
    assert!(state.surface_handles.composite(h0, 0).is_err());

    // the client goes away: the window is removed and its handle stays refused
    cmd.send(Cmd::Quit).unwrap();
    app.join().unwrap();
    pump_until(&mut server, &mut state, |st| !st.windows.contains_key(&id));
    assert!(state.surface_handles.composite(h1, 0).is_err(), "a disconnected client's handle is refused");

    // a client reconnects: a new window with a fresh live handle; the old one stays dead
    let (cmd2, stages2, app2) = spawn_app(&mut server);
    pump_stage(&mut server, &mut state, &stages2, "mapped");
    let id2 = state.windows.values().find(|w| w.app_id == APP).expect("the reconnected client mapped").id;
    assert_ne!(id2, id);
    let fresh = state.surface_handles.current(id2.0).unwrap();
    assert_eq!(fresh.generation, 0);
    assert!(state.surface_handles.composite(fresh, 0).is_ok());
    assert!(state.surface_handles.composite(h1, 0).is_err());
    assert!(state.surface_handles.composite(h0, 0).is_err());
    cmd2.send(Cmd::Quit).unwrap();
    app2.join().unwrap();
}
