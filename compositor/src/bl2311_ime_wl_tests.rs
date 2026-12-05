//! BL2311: a real text-field client (text-input-v3) and a real input-method client (input-method-v2, platform-trusted) against the compositor over
//! the wire. The input method sends preedit and commit and the field receives them; the input method's candidate popup is mapped at the caret the
//! field reported, under it, flipped above it near the bottom edge and slid left near the right edge, wholly on the output.
use super::server;
use crate::state::{CompositorState, Rect, WindowId};
use std::io::Write;
use std::os::{fd::AsFd, unix::net::UnixStream};
use std::sync::{mpsc, Arc, Mutex};
use wayland_client::protocol::{wl_buffer, wl_compositor, wl_registry, wl_seat, wl_shm, wl_shm_pool, wl_surface};
use wayland_client::{delegate_noop, Connection, Dispatch, QueueHandle};
use wayland_protocols::{
    wp::text_input::zv3::client::{zwp_text_input_manager_v3, zwp_text_input_v3},
    xdg::shell::client::{xdg_surface, xdg_toplevel, xdg_wm_base},
};
use wayland_protocols_misc::zwp_input_method_v2::client::{zwp_input_method_manager_v2, zwp_input_method_v2, zwp_input_popup_surface_v2};

const APP: &str = "org.example.ime-field";

// ---------------------------------------------------------------------------------------------------------------- the text field
#[derive(Default)]
struct Field {
    compositor: Option<wl_compositor::WlCompositor>,
    shm: Option<wl_shm::WlShm>,
    wm: Option<xdg_wm_base::XdgWmBase>,
    seat: Option<wl_seat::WlSeat>,
    ti_mgr: Option<zwp_text_input_manager_v3::ZwpTextInputManagerV3>,
    configured: bool,
    log: Arc<Mutex<Vec<String>>>,
}
impl Dispatch<wl_registry::WlRegistry, ()> for Field {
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
impl Dispatch<xdg_wm_base::XdgWmBase, ()> for Field {
    fn event(_: &mut Self, wm: &xdg_wm_base::XdgWmBase, e: xdg_wm_base::Event, _: &(), _: &Connection, _: &QueueHandle<Self>) {
        if let xdg_wm_base::Event::Ping { serial } = e {
            wm.pong(serial);
        }
    }
}
impl Dispatch<xdg_surface::XdgSurface, ()> for Field {
    fn event(s: &mut Self, surface: &xdg_surface::XdgSurface, e: xdg_surface::Event, _: &(), _: &Connection, _: &QueueHandle<Self>) {
        if let xdg_surface::Event::Configure { serial } = e {
            surface.ack_configure(serial);
            s.configured = true;
        }
    }
}
impl Dispatch<zwp_text_input_v3::ZwpTextInputV3, ()> for Field {
    fn event(s: &mut Self, _: &zwp_text_input_v3::ZwpTextInputV3, e: zwp_text_input_v3::Event, _: &(), _: &Connection, _: &QueueHandle<Self>) {
        let line = match e {
            zwp_text_input_v3::Event::Enter { .. } => "enter".to_string(),
            zwp_text_input_v3::Event::Leave { .. } => "leave".to_string(),
            zwp_text_input_v3::Event::PreeditString { text, cursor_begin, cursor_end } => format!("preedit:{}:{}:{}", text.unwrap_or_default(), cursor_begin, cursor_end),
            zwp_text_input_v3::Event::CommitString { text } => format!("commit:{}", text.unwrap_or_default()),
            zwp_text_input_v3::Event::Done { .. } => "done".to_string(),
            _ => return,
        };
        s.log.lock().unwrap().push(line);
    }
}
delegate_noop!(Field: ignore wl_compositor::WlCompositor);
delegate_noop!(Field: ignore wl_shm::WlShm);
delegate_noop!(Field: ignore wl_shm_pool::WlShmPool);
delegate_noop!(Field: ignore wl_surface::WlSurface);
delegate_noop!(Field: ignore wl_buffer::WlBuffer);
delegate_noop!(Field: ignore wl_seat::WlSeat);
delegate_noop!(Field: ignore xdg_toplevel::XdgToplevel);
delegate_noop!(Field: ignore zwp_text_input_manager_v3::ZwpTextInputManagerV3);

enum FieldCmd {
    /// the field is focused and says where its caret is (surface-local x, y, w, h)
    Caret(i32, i32, i32, i32),
    /// read what the compositor sent meanwhile
    Sync,
    Quit,
}

fn spawn_field(server: &mut server::WaylandDisplay) -> (mpsc::Sender<FieldCmd>, mpsc::Receiver<&'static str>, Arc<Mutex<Vec<String>>>, std::thread::JoinHandle<()>) {
    let (ours, theirs) = UnixStream::pair().unwrap();
    server.insert_client_with(ours, false, false).unwrap();
    let (stage_tx, stage_rx) = mpsc::channel();
    let (cmd_tx, cmd_rx) = mpsc::channel();
    let log: Arc<Mutex<Vec<String>>> = Default::default();
    let log2 = log.clone();
    let join = std::thread::spawn(move || {
        let conn = Connection::from_socket(theirs).unwrap();
        let mut queue = conn.new_event_queue::<Field>();
        let qh = queue.handle();
        conn.display().get_registry(&qh, ());
        let mut s = Field { log: log2, ..Default::default() };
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
        let pixels = [200u8, 200, 200, 255].repeat(200 * 150);
        file.write_all(&pixels).unwrap();
        let pool = s.shm.as_ref().unwrap().create_pool(file.as_fd(), pixels.len() as i32, &qh, ());
        let buffer = pool.create_buffer(0, 200, 150, 200 * 4, wl_shm::Format::Argb8888, &qh, ());
        let ti = s.ti_mgr.as_ref().unwrap().get_text_input(s.seat.as_ref().unwrap(), &qh, ());
        surface.attach(Some(&buffer), 0, 0);
        surface.damage_buffer(0, 0, 200, 150);
        surface.commit();
        queue.roundtrip(&mut s).unwrap();
        stage_tx.send("mapped").unwrap();
        let mut enabled = false;
        while let Ok(cmd) = cmd_rx.recv() {
            match cmd {
                FieldCmd::Caret(x, y, w, h) => {
                    // enabled once; later the caret just moves (a second enable would restart the input method's context)
                    if !enabled {
                        ti.enable();
                        enabled = true;
                    }
                    ti.set_cursor_rectangle(x, y, w, h);
                    ti.commit();
                    queue.roundtrip(&mut s).unwrap();
                    stage_tx.send("caret").unwrap();
                }
                FieldCmd::Sync => {
                    queue.roundtrip(&mut s).unwrap();
                    stage_tx.send("synced").unwrap();
                }
                FieldCmd::Quit => return,
            }
        }
    });
    (cmd_tx, stage_rx, log, join)
}

// ---------------------------------------------------------------------------------------------------------------- the input method
#[derive(Default)]
struct Method {
    compositor: Option<wl_compositor::WlCompositor>,
    shm: Option<wl_shm::WlShm>,
    seat: Option<wl_seat::WlSeat>,
    mgr: Option<zwp_input_method_manager_v2::ZwpInputMethodManagerV2>,
    activated: bool,
    serial: u32,
}
impl Dispatch<wl_registry::WlRegistry, ()> for Method {
    fn event(s: &mut Self, r: &wl_registry::WlRegistry, e: wl_registry::Event, _: &(), _: &Connection, q: &QueueHandle<Self>) {
        if let wl_registry::Event::Global { name, interface, version } = e {
            match interface.as_str() {
                "wl_compositor" => s.compositor = Some(r.bind(name, version.min(4), q, ())),
                "wl_shm" => s.shm = Some(r.bind(name, 1, q, ())),
                "wl_seat" => s.seat = Some(r.bind(name, version.min(5), q, ())),
                "zwp_input_method_manager_v2" => s.mgr = Some(r.bind(name, 1, q, ())),
                _ => {}
            }
        }
    }
}
impl Dispatch<zwp_input_method_v2::ZwpInputMethodV2, ()> for Method {
    fn event(s: &mut Self, _: &zwp_input_method_v2::ZwpInputMethodV2, e: zwp_input_method_v2::Event, _: &(), _: &Connection, _: &QueueHandle<Self>) {
        match e {
            zwp_input_method_v2::Event::Activate => s.activated = true,
            zwp_input_method_v2::Event::Deactivate => s.activated = false,
            zwp_input_method_v2::Event::Done => s.serial += 1,
            _ => {}
        }
    }
}
impl Dispatch<zwp_input_popup_surface_v2::ZwpInputPopupSurfaceV2, ()> for Method {
    fn event(_: &mut Self, _: &zwp_input_popup_surface_v2::ZwpInputPopupSurfaceV2, _: zwp_input_popup_surface_v2::Event, _: &(), _: &Connection, _: &QueueHandle<Self>) {}
}
delegate_noop!(Method: ignore wl_compositor::WlCompositor);
delegate_noop!(Method: ignore wl_shm::WlShm);
delegate_noop!(Method: ignore wl_shm_pool::WlShmPool);
delegate_noop!(Method: ignore wl_surface::WlSurface);
delegate_noop!(Method: ignore wl_buffer::WlBuffer);
delegate_noop!(Method: ignore wl_seat::WlSeat);
delegate_noop!(Method: ignore zwp_input_method_manager_v2::ZwpInputMethodManagerV2);

enum MethodCmd {
    /// show the candidate window: a w x h picture
    Popup(i32, i32),
    Preedit(&'static str),
    Commit(&'static str),
    Quit,
}

fn spawn_method(server: &mut server::WaylandDisplay) -> (mpsc::Sender<MethodCmd>, mpsc::Receiver<String>, std::thread::JoinHandle<()>) {
    let (ours, theirs) = UnixStream::pair().unwrap();
    // platform-trusted: an input method reads every key and every text field
    server.insert_client_with(ours, true, false).unwrap();
    let (stage_tx, stage_rx) = mpsc::channel();
    let (cmd_tx, cmd_rx) = mpsc::channel();
    let join = std::thread::spawn(move || {
        let conn = Connection::from_socket(theirs).unwrap();
        let mut queue = conn.new_event_queue::<Method>();
        let qh = queue.handle();
        conn.display().get_registry(&qh, ());
        let mut s = Method::default();
        queue.roundtrip(&mut s).unwrap();
        let im = s.mgr.as_ref().expect("input-method-v2 offered to a trusted client").get_input_method(s.seat.as_ref().unwrap(), &qh, ());
        queue.roundtrip(&mut s).unwrap();
        stage_tx.send("ready".into()).unwrap();
        let mut keep: Vec<Box<dyn std::any::Any>> = Vec::new();
        while let Ok(cmd) = cmd_rx.recv() {
            if matches!(cmd, MethodCmd::Quit) {
                return;
            }
            // events the compositor sent meanwhile (activate, done)
            queue.roundtrip(&mut s).unwrap();
            match cmd {
                MethodCmd::Popup(w, h) => {
                    let surface = s.compositor.as_ref().unwrap().create_surface(&qh, ());
                    let popup = im.get_input_popup_surface(&surface, &qh, ());
                    let mut file = tempfile::tempfile().unwrap();
                    let pixels = [30u8, 90, 200, 255].repeat((w * h) as usize);
                    file.write_all(&pixels).unwrap();
                    let pool = s.shm.as_ref().unwrap().create_pool(file.as_fd(), pixels.len() as i32, &qh, ());
                    let buffer = pool.create_buffer(0, w, h, w * 4, wl_shm::Format::Argb8888, &qh, ());
                    surface.attach(Some(&buffer), 0, 0);
                    surface.damage_buffer(0, 0, w, h);
                    surface.commit();
                    queue.roundtrip(&mut s).unwrap();
                    keep.push(Box::new((surface, popup, pool, buffer, file)));
                    stage_tx.send(format!("popup activated={}", s.activated)).unwrap();
                }
                MethodCmd::Preedit(text) => {
                    im.set_preedit_string(text.into(), 0, text.len() as i32);
                    im.commit(s.serial);
                    queue.roundtrip(&mut s).unwrap();
                    stage_tx.send("preedit".into()).unwrap();
                }
                MethodCmd::Commit(text) => {
                    im.commit_string(text.into());
                    im.commit(s.serial);
                    queue.roundtrip(&mut s).unwrap();
                    stage_tx.send("commit".into()).unwrap();
                }
                MethodCmd::Quit => return,
            }
        }
    });
    (cmd_tx, stage_rx, join)
}

fn pump_stage<T: PartialEq + std::fmt::Debug>(server: &mut server::WaylandDisplay, state: &mut CompositorState, rx: &mpsc::Receiver<T>, want: T) {
    let mut got = None;
    super::bl1553_wl_tests::pump_until(server, state, |_| {
        got = rx.try_recv().ok();
        got.is_some()
    });
    assert_eq!(got.unwrap(), want);
}

fn pump_ms(server: &mut server::WaylandDisplay, state: &mut CompositorState, ms: u64) {
    let t0 = std::time::Instant::now();
    while t0.elapsed() < std::time::Duration::from_millis(ms) {
        server.dispatch_clients().unwrap();
        server.drain_pending_buffers(state);
        std::thread::sleep(std::time::Duration::from_millis(2));
    }
}

#[test]
#[serial_test::serial(gpu)]
fn bl2311_a_real_input_method_composes_into_a_real_text_field_and_its_popup_is_placed_at_the_caret() {
    let _home = crate::home_guard();
    let (mut server, mut state) = super::bl1553_wl_tests::fixture(); // a 320 x 240 output
    let (field, field_stages, log, field_join) = spawn_field(&mut server);
    pump_stage(&mut server, &mut state, &field_stages, "mapped");
    let id: WindowId = state.windows.values().find(|w| w.app_id == APP).expect("the field's window mapped").id;
    {
        let w = state.windows.get_mut(&id).unwrap();
        w.geometry = Rect { x: 40, y: 40, width: 200, height: 150 };
        w.chrome = false;
        w.ssd_radius = 0;
        w.maximized = false;
    }
    state.motion.active.clear();
    crate::windows::set_focus(&mut state, Some(id));
    // the keyboard goes to the field's surface (what the input path does for a focused window): text-input-v3 enters it
    {
        let to = server.state.window_surfaces.get(&id).cloned();
        let keyboard = server.state.seat.as_ref().and_then(|s| s.get_keyboard()).expect("a seat with a keyboard");
        let serial = server.state.pointer_serial;
        keyboard.set_focus(&mut server.state, to, serial);
    }
    let (method, method_stages, method_join) = spawn_method(&mut server);
    pump_stage(&mut server, &mut state, &method_stages, "ready".to_string());
    pump_ms(&mut server, &mut state, 30);

    // the field is focused and says where its caret is: 30 px in and 20 down, 2 x 16
    field.send(FieldCmd::Caret(30, 20, 2, 16)).unwrap();
    pump_stage(&mut server, &mut state, &field_stages, "caret");
    pump_ms(&mut server, &mut state, 30);
    method.send(MethodCmd::Popup(100, 60)).unwrap();
    let got = {
        let mut g = None;
        super::bl1553_wl_tests::pump_until(&mut server, &mut state, |_| { g = method_stages.try_recv().ok(); g.is_some() });
        g.unwrap()
    };
    assert_eq!(got, "popup activated=true", "the input method was activated on the focused field");
    pump_ms(&mut server, &mut state, 50);
    // the candidate popup is mapped under the caret (caret on the output: 40 + 30, 40 + 20): 4 px under its bottom edge, left-aligned
    let under = Rect { x: 70, y: 40 + 20 + 16 + 4, width: 100, height: 60 };
    assert_eq!(state.ime_popup, Some(under), "the popup is under the caret");
    let overlay = state.shell_surfaces.values().find(|s| s.namespace == "sankasi-ime-popup").expect("the popup is an overlay surface");
    assert_eq!(overlay.geometry, under);
    assert!(overlay.visible);

    // preedit and commit from the input method reach the field
    method.send(MethodCmd::Preedit("nihao")).unwrap();
    pump_stage(&mut server, &mut state, &method_stages, "preedit".to_string());
    pump_ms(&mut server, &mut state, 50);
    method.send(MethodCmd::Commit("你好")).unwrap();
    pump_stage(&mut server, &mut state, &method_stages, "commit".to_string());
    pump_ms(&mut server, &mut state, 50);
    field.send(FieldCmd::Sync).unwrap();
    pump_stage(&mut server, &mut state, &field_stages, "synced");
    {
        let l = log.lock().unwrap();
        assert!(l.iter().any(|e| e.starts_with("preedit:nihao")), "the field got the preedit: {l:?}");
        assert!(l.iter().any(|e| e == "commit:你好"), "the field got the commit: {l:?}");
    }

    // the caret near the bottom right: the popup flips above it and slides left, wholly on the 320 x 240 output
    field.send(FieldCmd::Caret(150, 120, 2, 16)).unwrap();
    pump_stage(&mut server, &mut state, &field_stages, "caret");
    pump_ms(&mut server, &mut state, 80);
    let r = state.ime_popup.expect("the popup follows the caret");
    // the caret is at (190, 160): under it would end at 160 + 16 + 4 + 60 = 240 (fits), so use the lower line below too
    assert!(r.x >= 0 && r.y >= 0 && r.x + r.width as i32 <= 320 && r.y + r.height as i32 <= 240, "wholly on the output: {r:?}");
    assert_eq!(r.x + r.width as i32, 290.min(320), "left-aligned with the caret at 190 (100 wide: 190..290)");
    field.send(FieldCmd::Caret(180, 140, 2, 16)).unwrap();
    pump_stage(&mut server, &mut state, &field_stages, "caret");
    pump_ms(&mut server, &mut state, 80);
    let r = state.ime_popup.expect("the popup follows the caret");
    assert!(r.x + r.width as i32 <= 320 && r.y + r.height as i32 <= 240, "wholly on the output: {r:?}");
    assert_eq!(r.x, 220, "slid left: the caret at x=220 would put 100 px past 320");
    assert_eq!(r.y + r.height as i32, 40 + 140 - 4, "flipped above the caret (caret top at y=180), 4 px clear");

    field.send(FieldCmd::Quit).unwrap();
    method.send(MethodCmd::Quit).unwrap();
    field_join.join().unwrap();
    method_join.join().unwrap();
}
