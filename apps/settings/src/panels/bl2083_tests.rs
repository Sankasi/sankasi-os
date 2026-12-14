//! BL2083: a Settings slider under the pointer shows its thumb and its value text on the very first frame after each event, with
//! no easing, and the audio sink holds the same value. 100 events on the Volume slider against a fake PipeWire sink.
use super::*;
use crate::sound::{install_fake, remove_fake, FakePipeWire, SoundState};
use std::time::{Duration, Instant};

#[test]
fn bl2083_the_volume_slider_thumb_text_and_sink_gain_equal_the_input_in_the_first_frame_for_100_events() {
    let fake = FakePipeWire::new();
    install_fake(fake.clone());
    struct Reset;
    impl Drop for Reset {
        fn drop(&mut self) {
            remove_fake();
        }
    }
    let _reset = Reset;
    let t0 = Instant::now();
    crate::sound_feedback::poll(true, t0); // the Sound pane is visible: its live visuals (the easing) are running
    let (x, y, w) = (272, 60, 596u32);
    let draw = |volume: u8, now: Instant| {
        users_motion::begin_frame(now);
        crate::sound_feedback::begin_frame(now);
        SOUND_LAYOUT.with(|l| l.borrow_mut().clear());
        let theme = Theme::dark();
        let mut font = FontCache::new(13.0);
        let mut buf = Renderer::new(w + 304, 900);
        buf.clear(theme.bg);
        hits::clear();
        draw_sound_state(&mut buf, &theme, &mut font, x, y, w, &SoundState { volume_percent: volume, default_output: Some("out".into()), outputs: vec![crate::sound::SoundDevice { id: "out".into(), name: "Speakers".into(), is_default: true, direction: crate::sound::SoundDirection::Output , latency_ms: 0, sample_rate: 0, port_type: crate::sound::PortType::Unknown}], muted: false, default_input: None, inputs: vec![], input_level: 0, app_volumes: vec![], discovering: false });
        buf
    };
    let first = draw(10, t0);
    let act = hits::all().into_iter().map(|h| h.act).find(|a| matches!(a, hits::Act::Volume { .. })).expect("the volume slider is drawn");
    let hits::Act::Volume { track_x, track_w } = act.clone() else { unreachable!() };
    let _ = first;
    let mut seed = 12345u32;
    let mut now = t0;
    let mut last = 10u8;
    for i in 0..100 {
        seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
        // pointer positions along (and a little beyond) the track, 5 ms apart
        let px = track_x - 8 + ((seed >> 8) % (track_w as u32 + 16)) as i32;
        now += Duration::from_millis(5);
        hits::perform_slider(&act, px).unwrap();
        let want = ((((px - track_x) as f64 / track_w as f64).clamp(0.0, 1.0)) * 100.0).round() as u8;
        let gain = fake.get_state().volume_percent;
        assert_eq!(gain, want, "event {i}: the sink holds the input value");
        // the first frame after the event, at the same instant
        let frame = draw(gain, now);
        // a frame drawn from scratch at that value: thumb and text exactly where they belong
        users_motion::reset();
        reset_animations();
        crate::sound_feedback::poll(true, now);
        let reference = draw(gain, now);
        assert_eq!(frame.pixels(), reference.pixels(), "event {i}: thumb and value text at {gain}% in the first frame (was {last}%)");
        last = gain;
        // the next event continues from the reference frame's state
    }
}
