//! Real virtual pen -> kernel evdev -> libinput -> InputSeat -> tablet-v2 client.
//! Build with uinput-tests and run in the isolated the build host uinput container.
#![cfg(all(feature = "wayland", feature = "uinput-tests"))]
#[path = "support/bl543_native.rs"]
mod native;
#[path = "support/bl553_uinput.rs"]
mod uinput;
use sankasi_compositor::{input::InputSeat, state::OutputConfig};
use native::{Harness, Observed};
use std::time::{Duration, Instant};

fn pump(h: &mut Harness) {
    h.seat.process_events(&mut h.state).unwrap();
    h.tick();
}
fn wait(h: &mut Harness, condition: impl Fn(&Harness) -> bool) {
    let until = Instant::now() + Duration::from_secs(5);
    while Instant::now() < until {
        pump(h);
        if condition(h) {
            return;
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    panic!(
        "real pen did not draw; cursor={:?}, observed={:?}",
        h.state.cursor_position,
        h.observed.lock().unwrap()
    );
}

#[test]
fn bl553_real_uinput_pen_draws_with_pressure_and_tilt_on_the_selected_mirror_source() {
    draw_on_layout(true);
}

#[test]
fn bl553_real_uinput_pen_draws_with_pressure_and_tilt_on_the_extended_desktop() {
    draw_on_layout(false);
}

fn draw_on_layout(mirrored: bool) {
    let mut pen = uinput::Pen::new();
    let mut h = Harness::new();
    let source = OutputConfig {
        name: "PEN-SOURCE".into(),
        physical_size: (1920, 1200),
        scale: 1.5,
        ..Default::default()
    };
    h.state
        .register_secondary_output(source.clone(), (-1280, 0));
    h.socket.add_output(&source, (-1280, 0));
    h.state.desktop_primary = Some(source.name);
    if mirrored {
        h.state
            .mirrored_outputs
            .insert(h.state.outputs[0].config.name.clone());
    }
    h.state.windows.get_mut(&h.window).unwrap().geometry.x -= 1280;
    h.state.motion.active.remove(&h.window);
    h.socket.sync_window_outputs(&h.state);
    let client = sankasi_compositor::ssd::client_rect(&h.state.windows[&h.window]);
    let desktop_width = if mirrored { 1280.0 } else { 2560.0 };
    let raw_x = (((client.x + 1280 + 100) as f64 / desktop_width) * 32767.0).round() as i32;
    let raw_y = (((client.y + 100) as f64 / 800.0) * 32767.0).round() as i32;
    h.seat = InputSeat::new_for_test_devices(&[pen.path.clone()], 1280, 800).unwrap();
    pump(&mut h);
    pen.proximity(raw_x, raw_y, true);
    wait(&mut h, |h| {
        h.observed.lock().unwrap().contains(&Observed::TabletIn)
    });
    pen.draw(256, 20, -12);
    wait(&mut h, |h| {
        h.blue_pixels() > 0 && h.observed.lock().unwrap().contains(&Observed::TabletDown)
    });
    let low = h.blue_pixels();
    pen.draw(768, 30, -20);
    wait(&mut h, |h| h.blue_pixels() > low * 3);
    let events = h.observed.lock().unwrap().clone();
    assert!(events.iter().any(|event| matches!(event, Observed::TabletName(name) if name.starts_with("sankasi-bl553-pen-"))));
    assert!(events.iter().any(|event| matches!(event, Observed::TabletMotion(x, y) if (x - 100.0).abs() < 1.0 && (y - 100.0).abs() < 1.0)), "global negative-origin input must reach local client coordinates: {events:?}");
    assert!(events.iter().any(|event| matches!(event, Observed::TabletTilt(x, y) if *x > 0.0 && *y < 0.0 && *x <= 90.0 && *y >= -90.0)), "real tilt must reach the drawing client: {events:?}");
    let pressures: Vec<_> = events
        .iter()
        .filter_map(|event| {
            if let Observed::TabletPressure(value) = event {
                Some(*value)
            } else {
                None
            }
        })
        .collect();
    assert!(
        pressures.windows(2).any(|pair| pair[1] > pair[0] + 16000),
        "real pressure must change the client's brush size: {pressures:?}"
    );
    assert_eq!(h.state.focused_window, Some(h.window));
    assert!(
        h.state.outputs[0].primary,
        "tablet mapping must retain the scan-out anchor"
    );
    let pixels = &h.state.windows[&h.window].client_pixels.as_ref().unwrap();
    image::save_buffer(
        "/tmp/bl553-uinput-pen-client.png",
        &pixels.pixels,
        pixels.width,
        pixels.height,
        image::ColorType::Rgba8,
    )
    .unwrap();
    pen.draw(0, 0, 0);
    wait(&mut h, |h| {
        h.observed.lock().unwrap().contains(&Observed::TabletUp)
    });
    pen.proximity(raw_x, raw_y, false);
    wait(&mut h, |h| {
        h.observed.lock().unwrap().contains(&Observed::TabletOut)
    });
    eprintln!("BL553 kernel/libinput/tablet-v2: low brush pixels={low}, pressures={pressures:?}, events={events:?}");
}
