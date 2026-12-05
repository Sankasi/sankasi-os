//! Real uinput -> libinput -> compositor -> Wayland client integration.
//! Run with --features uinput-tests in an isolated container with /dev/uinput access.
#![cfg(all(feature = "wayland", feature = "uinput-tests"))]
#[path = "support/bl543_native.rs"]
mod native;
#[path = "support/bl543_uinput.rs"]
mod uinput;
use sankasi_compositor::input::InputSeat;
use native::{Harness, Observed};

#[test]
fn bl543_uinput_touchpad_zooms_scrolls_and_switches_workspace() {
    let mut pad = uinput::Pad::new();
    let mut h = Harness::new();
    let (x, y) = (h.seat.cursor.x, h.seat.cursor.y);
    h.seat = InputSeat::new_for_test_devices(&[pad.path.clone()], 1280, 800)
        .expect("libinput must recognize the real virtual touchpad");
    h.seat.cursor.x = x;
    h.seat.cursor.y = y;
    let pump = |h: &mut Harness| {
        h.seat.process_events(&mut h.state).unwrap();
        h.tick();
    };
    pump(&mut h);
    assert_eq!(h.white_pixels(), 4096);
    pad.replay("pinch", || pump(&mut h));
    h.wait(|h| {
        h.white_pixels() > 4096 && h.observed.lock().unwrap().contains(&Observed::End(false))
    });
    assert!(
        h.observed.lock().unwrap().contains(&Observed::Begin(2)),
        "libinput must report the two actual pinch contacts"
    );
    assert!(
        h.observed
            .lock()
            .unwrap()
            .iter()
            .any(|event| matches!(event, Observed::Scale(scale) if *scale > 1.1)),
        "real libinput pinch must zoom the client"
    );
    h.observed.lock().unwrap().clear();
    pad.replay("scroll", || pump(&mut h));
    h.wait(|h| h.observed.lock().unwrap().contains(&Observed::Stop));
    assert!(
        h.observed
            .lock()
            .unwrap()
            .iter()
            .any(|event| matches!(event, Observed::Scroll(value) if value.abs() > 0.0)),
        "two fingers must scroll the real client"
    );
    assert!(
        !h.observed
            .lock()
            .unwrap()
            .iter()
            .any(|event| matches!(event, Observed::Scale(_))),
        "scroll must not become pinch zoom"
    );
    sankasi_compositor::windows::add_workspace(&mut h.state);
    let workspace = h.state.pane.active_workspace();
    pad.replay("swipe", || pump(&mut h));
    assert_eq!(
        h.state.pane.active_workspace(),
        workspace + 1,
        "three real contacts must switch workspace through libinput"
    );
}
