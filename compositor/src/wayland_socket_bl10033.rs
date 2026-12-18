//! BL10033: a finger dragged over an X11 app that reads touches (the Claude desktop app, Slack, Chrome) reaches it as the touch it is, through the
//! real Xwayland: every position once, in order, 1:1 at 1x and at 2x, and no pointer scroll beside it. BL9947 had made a scroll of it, and an X11
//! scroll counts in wheel steps: Chrome's page moved 2304 px for a finger's 200 (4608 px at 2x). Measured with Chrome 159, Electron 45 and
//! Firefox 140; here the app is a window of this process that writes down what the X server sends it.
use super::{bl9947::Rig, server::WaylandDisplay, WaylandSocket};
use crate::{
    input::{CollectedEvent, InputSeat},
    state::{CompositorState, OutputConfig, WindowId},
    xwayland,
};
use std::{
    process::Command,
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};
use x11rb::{
    connection::Connection,
    protocol::{
        xinput::{self, ConnectionExt as _, EventMask, XIEventMask},
        xproto::{AtomEnum, ConnectionExt as _, CreateWindowAux, EventMask as CoreMask, PropMode, WindowClass},
        Event,
    },
    wrapper::ConnectionExt as _,
};

const NAME: &str = "wayland_socket::bl10033::a_finger_pans_an_x11_app_one_to_one";
const TITLE: &str = "BL10033";

#[derive(Clone, Copy, Debug, PartialEq)]
enum Heard {
    Begin(f64),
    Update(f64),
    End,
    Press(u32),
}

/// An X11 app that reads XInput 2 touches, buttons and scrolls.
fn app(display: u32, heard: Arc<Mutex<Vec<Heard>>>) {
    let (conn, screen) = x11rb::connect(Some(&format!(":{display}"))).unwrap();
    let screen = &conn.setup().roots[screen];
    let win = conn.generate_id().unwrap();
    let aux = CreateWindowAux::new().background_pixel(screen.white_pixel).event_mask(CoreMask::EXPOSURE);
    conn.create_window(0, win, screen.root, 100, 60, 1000, 700, 0, WindowClass::INPUT_OUTPUT, 0, &aux).unwrap();
    conn.change_property8(PropMode::REPLACE, win, AtomEnum::WM_NAME, AtomEnum::STRING, TITLE.as_bytes()).unwrap();
    conn.xinput_xi_query_version(2, 2).unwrap().reply().unwrap();
    let mask = XIEventMask::TOUCH_BEGIN | XIEventMask::TOUCH_UPDATE | XIEventMask::TOUCH_END | XIEventMask::BUTTON_PRESS;
    conn.xinput_xi_select_events(win, &[EventMask { deviceid: u16::from(xinput::Device::ALL_MASTER), mask: vec![mask] }]).unwrap().check().unwrap();
    conn.map_window(win).unwrap();
    conn.flush().unwrap();
    let y = |v: i32| v as f64 / 65536.0;
    while let Ok(event) = conn.wait_for_event() {
        let h = match event {
            Event::XinputTouchBegin(e) => Heard::Begin(y(e.event_y)),
            Event::XinputTouchUpdate(e) => Heard::Update(y(e.event_y)),
            Event::XinputTouchEnd(_) => Heard::End,
            // the wheel and every scroll is buttons 4 to 7 to the X server
            Event::XinputButtonPress(e) => Heard::Press(e.detail),
            _ => continue,
        };
        heard.lock().unwrap().push(h);
    }
}

#[test]
fn a_finger_pans_an_x11_app_one_to_one() {
    let Ok(scale) = std::env::var("BL10033_PROBE") else {
        // DISPLAY and the runtime directory belong to the process
        for scale in ["1", "2"] {
            let out = Command::new(std::env::current_exe().unwrap()).args(["--exact", NAME, "--nocapture"]).env("BL10033_PROBE", scale).output().unwrap();
            let (o, e) = (String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr));
            assert!(out.status.success() && o.contains("1 passed"), "isolated Xwayland probe at {scale}x failed:\n{o}\n{e}");
        }
        return;
    };
    let scale: u32 = scale.parse().unwrap();
    let root = tempfile::tempdir().unwrap();
    std::env::set_var("XDG_RUNTIME_DIR", root.path());
    std::env::set_var("XDG_CONFIG_HOME", root.path().join("config"));
    std::env::set_var("XDG_STATE_HOME", root.path().join("state"));
    std::env::set_var("DBUS_SESSION_BUS_ADDRESS", format!("unix:path={}/no-bus", root.path().display()));
    // the app is this process: it has the XInput library loaded, as the toolkits that read touches have
    assert!(!unsafe { libc::dlopen(c"libXi.so.6".as_ptr(), libc::RTLD_NOW) }.is_null(), "libXi.so.6 is installed");
    let output = OutputConfig { physical_size: (1280 * scale, 800 * scale), scale: scale as _, ..Default::default() };
    let display = WaylandDisplay::new(&output).unwrap();
    let mut rig = Rig {
        socket: WaylandSocket::from_display_for_tests(display),
        state: CompositorState::new(output),
        seat: InputSeat::new_test(1280, 800),
        began: Instant::now(),
        heard: root.path().join("heard"),
    };
    rig.state.display_modes.reduced_motion = true;
    rig.display().start_xwayland().unwrap();
    rig.until("Xwayland is ready", |r| r.display().state.xwm.is_some());
    let number = rig.display().state.xwayland_display.unwrap();
    let heard = Arc::new(Mutex::new(Vec::new()));
    let log = heard.clone();
    std::thread::spawn(move || app(number, log));
    let find = |r: &Rig| -> Option<WindowId> { r.state.windows.iter().find_map(|(id, w)| (xwayland::is_x11_window(*id) && w.title == TITLE && w.client_pixels.is_some()).then_some(*id)) };
    rig.until("the app shows its window", |r| find(r).is_some());
    let id = find(&rig).unwrap();
    rig.until("the app is known to read touches", |r| r.state.touch_x11_windows.contains(&id));
    let g = rig.state.windows[&id].geometry;
    let (x, y0) = (g.x as f64 + g.width as f64 / 2.0, g.y as f64 + g.height as f64 * 0.8);
    let take = |rig: &mut Rig| {
        for _ in 0..60 {
            rig.turn();
        }
        std::mem::take(&mut *heard.lock().unwrap())
    };
    take(&mut rig);

    // a tap stays the pointer's one click (BL9947)
    for e in [CollectedEvent::TouchDown { slot: 0, x, y: y0, time: 1000 }, CollectedEvent::TouchUp { slot: 0, time: 1060 }] {
        rig.seat.handle_events(vec![e, CollectedEvent::TouchFrame], &mut rig.state);
    }
    assert_eq!(take(&mut rig), [Heard::Press(1)], "a tap is one click and no touch");

    // a drag upwards as a touchscreen reports it: uneven steps at uneven times, the finger wandering sideways from the start
    let steps = [3.4, 4.1, 2.2, 0.6, 5.3, 1.9, 3.7, 6.2, 0.4, 2.8, 4.4, 3.1, 7.6, 5.0, 1.2, 2.5, 3.9, 4.7, 0.9, 2.6];
    let (mut time, mut y, mut sent) = (3000, y0, vec![]);
    rig.seat.handle_events(vec![CollectedEvent::TouchDown { slot: 0, x, y, time }, CollectedEvent::TouchFrame], &mut rig.state);
    for (i, dy) in steps.iter().cycle().take(60).enumerate() {
        (time, y) = (time + if i % 3 == 0 { 11 } else { 7 }, y - dy);
        sent.push(y);
        rig.seat.handle_events(vec![CollectedEvent::TouchMotion { slot: 0, x: x + 5.0 * (i as f64 + 1.0).min(8.0), y, time }, CollectedEvent::TouchFrame], &mut rig.state);
        rig.turn();
    }
    rig.seat.handle_events(vec![CollectedEvent::TouchUp { slot: 0, time: time + 9 }, CollectedEvent::TouchFrame], &mut rig.state);
    let got = take(&mut rig);
    assert!(!got.iter().any(|h| matches!(h, Heard::Press(_))), "no scroll and no button besides the touch: {got:?}");
    let Some(Heard::Begin(first)) = got.first() else { panic!("the touch begins: {got:?}") };
    assert_eq!(got.last(), Some(&Heard::End));
    let ys: Vec<f64> = got[1..got.len() - 1].iter().map(|h| if let Heard::Update(y) = h { *y } else { panic!("one touch, unbroken: {got:?}") }).collect();
    assert!(ys.len() > 50, "every sample after the threshold arrives: {}", ys.len());
    // X11 rounds to whole pixels, so a step of 0.4 px may repeat a position; none goes back
    assert!(ys.windows(2).all(|w| w[1] <= w[0]), "the finger only went up: {ys:?}");
    for (got, want) in ys.iter().rev().zip(sent.iter().rev()) {
        let (travel, finger) = ((first - got) / scale as f64, y0 - want);
        assert!((travel - finger).abs() < 1.0, "1:1 from where it went down: {travel} for {finger}");
    }

    // and the next tap is a click again
    for e in [CollectedEvent::TouchDown { slot: 0, x, y: y0, time: 9000 }, CollectedEvent::TouchUp { slot: 0, time: 9060 }] {
        rig.seat.handle_events(vec![e, CollectedEvent::TouchFrame], &mut rig.state);
    }
    assert_eq!(take(&mut rig), [Heard::Press(1)]);
}
