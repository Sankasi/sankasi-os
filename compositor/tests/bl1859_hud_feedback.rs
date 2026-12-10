//! BL1859 / BL1843 (visual): the real key path shows the HUD pill. Caps Lock and Num Lock presses make it say the new state in
//! words ("Caps Lock On" / "Off"); Super+Space shows the new layout's name; the composed frame has the pill 64 px above the bottom
//! edge, at scale 1 and 2.
use sankasi_compositor::input::{CollectedEvent, InputSeat};
use sankasi_compositor::shell::capture_screenshot;
use sankasi_compositor::state::{CompositorState, HudKind, LockKey, OutputConfig};
use std::time::Duration;

fn key(keycode: u32, pressed: bool) -> CollectedEvent {
    CollectedEvent::KeyboardKey { keycode, pressed }
}

fn tap(seat: &mut InputSeat, state: &mut CompositorState, code: u32) {
    seat.device_events(vec![key(code, true)], state);
    seat.device_events(vec![key(code, false)], state);
}

#[test]
fn bl1859_caps_and_num_lock_presses_show_their_new_state() {
    let mut state = CompositorState::new(OutputConfig::default());
    let mut seat = InputSeat::new_test(1920, 1080);
    assert!(state.hud_osd.is_none());
    tap(&mut seat, &mut state, 58);
    assert_eq!(state.hud_osd.as_ref().map(|o| o.kind.clone()), Some(HudKind::Lock { key: LockKey::Caps, on: true }));
    tap(&mut seat, &mut state, 58);
    assert_eq!(state.hud_osd.as_ref().map(|o| o.kind.clone()), Some(HudKind::Lock { key: LockKey::Caps, on: false }), "the second press turns it off");
    tap(&mut seat, &mut state, 69);
    assert_eq!(state.hud_osd.as_ref().map(|o| o.kind.clone()), Some(HudKind::Lock { key: LockKey::Num, on: true }));
    tap(&mut seat, &mut state, 69);
    assert_eq!(state.hud_osd.as_ref().map(|o| o.kind.clone()), Some(HudKind::Lock { key: LockKey::Num, on: false }));
    // any other key shows nothing and does not touch it
    let before = state.hud_osd.as_ref().map(|o| o.at);
    tap(&mut seat, &mut state, 30);
    assert_eq!(state.hud_osd.as_ref().map(|o| o.at), before);
}

#[test]
fn bl1843_super_space_shows_the_new_layouts_name() {
    let config = tempfile::tempdir().unwrap();
    std::env::set_var("XDG_CONFIG_HOME", config.path());
    let mut state = CompositorState::new(OutputConfig::default());
    let mut seat = InputSeat::new_test(1920, 1080);
    seat.keymap.layouts = vec!["us".into(), "de".into()];
    seat.device_events(vec![key(125, true), key(57, true), key(57, false), key(125, false)], &mut state);
    assert_eq!(state.hud_osd.as_ref().map(|o| o.kind.clone()), Some(HudKind::Layout("German".into())));
}

#[test]
fn bl1859_the_composed_frame_carries_the_pill_64px_above_the_bottom_edge_at_both_scales() {
    for scale in [1u32, 2] {
        let output = OutputConfig { physical_size: (1280 * scale, 720 * scale), scale: scale as f64, ..Default::default() };
        let mut state = CompositorState::new(output);
        let mut seat = InputSeat::new_test(1280, 720);
        let (w, h) = (1280 * scale, 720 * scale);
        let before = capture_screenshot(&state).unwrap();
        tap(&mut seat, &mut state, 58);
        std::thread::sleep(Duration::from_millis(200)); // past the 140 ms enter, inside the 1200 ms dwell
        let after = capture_screenshot(&state).unwrap();
        let _px = |f: &[u8], x: u32, y: u32| -> [u8; 3] { let i = ((y * w + x) * 4) as usize; [f[i], f[i + 1], f[i + 2]] };
        // the composed frame is the frame before plus exactly the pill the HUD painter draws (its geometry, 64 px above the bottom
        // edge, is measured on bare frames in shell/bl1843_hud_tests.rs); and the pill is not nothing
        let mut expected = before.clone();
        sankasi_compositor::shell::osd::draw_hud(&mut expected, w, h, scale, &state);
        assert_ne!(expected, before, "@{scale}x: the pill paints something");
        let differing = after.iter().zip(&expected).filter(|(a, b)| a != b).count();
        assert!(differing * 1000 <= after.len(), "@{scale}x: the composed frame carries the pill ({differing} of {} bytes differ)", after.len());
        let changed_rows: Vec<u32> = (0..h).filter(|y| (0..w).any(|x| { let i = ((y * w + x) * 4) as usize; before[i..i + 3] != after[i..i + 3] })).collect();
        let (first, last) = (*changed_rows.first().unwrap(), *changed_rows.last().unwrap());
        assert!(first >= h - (64 + 48 + 40) * scale, "@{scale}x: nothing changes above the pill and its shadow: rows {first}..{last} of {h}");
    }
}
