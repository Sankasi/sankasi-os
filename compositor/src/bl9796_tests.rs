//! BL9796 (owner, PC5): two-finger touchpad scroll did nothing in Chrome, Slack and Claude Desktop (Xwayland). Measured
//! live: the finger axis frames reached Xwayland (about 28 per swipe, +7 px each) and X11 saw the scroll valuator move,
//! but every axis event was preceded by a wl_pointer.motion at the same point, and each made Xwayland switch the core
//! pointer between its absolute and relative slave devices: an XI2 DeviceChanged per event, on which Chromium resets its
//! scroll valuators and drops the next delta. A scroll where the pointer already is must not send a motion first.
use super::seat_harness_tests::{pump_for, pump_report, spawn_seat_client};
use super::WaylandSocket;
use crate::state::{CompositorState, OutputConfig, ScrollEvent, ScrollSource};

fn rig() -> (WaylandSocket, CompositorState) {
    let config = OutputConfig {
        name: "HEADLESS-1".into(),
        physical_size: (1920, 1080),
        scale: 1.0,
        refresh_hz: 60,
        ..Default::default()
    };
    let wd = super::server::WaylandDisplay::new(&config).expect("test display");
    let sock = WaylandSocket::from_display_for_tests(wd);
    let mut state = CompositorState::new(config);
    state.display_modes.reduced_motion = true;
    (sock, state)
}

fn finger(v: f64) -> ScrollEvent {
    ScrollEvent { source: ScrollSource::Finger, v: Some(v), h: None, v120: None, h120: None }
}

fn serial(sock: &mut WaylandSocket) -> u32 {
    sock.wayland_display_mut_for_tests().unwrap().state.pointer_serial.into()
}

#[test]
fn bl9796_a_two_finger_scroll_sends_no_motion_where_the_pointer_already_is() {
    let (mut sock, mut state) = rig();
    let app = spawn_seat_client(sock.wayland_display_mut_for_tests().unwrap(), "org.example.bl9796.chrome");
    pump_for(sock.wayland_display_mut_for_tests().unwrap(), &mut state, 200);
    let _ = pump_report(sock.wayland_display_mut_for_tests().unwrap(), &mut state, &app);
    let ws = state.windows.values().find(|w| w.app_id == app.app_id).expect("mapped");
    let (wid, g) = (ws.id, ws.geometry);
    let (x, y) = (g.x as f64 + g.width as f64 / 2.0, g.y as f64 + g.height as f64 / 2.0);

    // the first scroll event: the pointer is not on the window yet, so it is moved there (enter + motion)
    let s0 = serial(&mut sock);
    sock.send_pointer_axis(&finger(7.0), x, y, Some(wid), &state);
    let s1 = serial(&mut sock);
    assert_ne!(s0, s1, "the pointer is moved onto the window before its first scroll");
    assert!(sock.pointer_already_on(x, y, Some(wid)), "the pointer is now on the window at that point");

    // the rest of the swipe: the fingers move, the cursor does not: no motion, so Xwayland's pointer device never switches
    for _ in 0..27 {
        sock.send_pointer_axis(&finger(7.0), x, y, Some(wid), &state);
    }
    sock.send_pointer_axis(&ScrollEvent { v: Some(0.0), h: Some(0.0), ..finger(0.0) }, x, y, Some(wid), &state);
    assert_eq!(serial(&mut sock), s1, "BL9796: no wl_pointer.motion between the axis events of one swipe");

    // the cursor moved, or the scroll is for another window: the motion goes first again
    assert!(!sock.pointer_already_on(x + 5.0, y, Some(wid)));
    sock.send_pointer_axis(&finger(7.0), x + 5.0, y, Some(wid), &state);
    assert_ne!(serial(&mut sock), s1, "a scroll at a new point moves the pointer there first");
    pump_for(sock.wayland_display_mut_for_tests().unwrap(), &mut state, 50);
}
