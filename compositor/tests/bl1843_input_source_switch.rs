//! BL1843 (input part): Super+Space cycles the configured layouts, Super+Shift+Space cycles backwards. The compositor switches
//! the seat's xkb keymap itself, so the very next key event maps through the new layout (ß from `de`), queues the layout for
//! the seat's clients, and writes it to desktop.json where the top bar's indicator reads it. Driven through the real
//! key-event entry point (`InputSeat::handle_events`), not a helper.
use sankasi_compositor::input::{flush_layout_switch, CollectedEvent, InputSeat};
use sankasi_compositor::state::{CompositorState, OutputConfig};

/// Both tests point the process's XDG_CONFIG_HOME at their own temp dir and the compositor writes desktop.json where that names: run in
/// parallel, one wrote into the other's directory and the first found no file (BL2376 gave every binary that sets process env one lock).
static ENV: std::sync::Mutex<()> = std::sync::Mutex::new(());

const SUPER: u32 = 125;
const SHIFT: u32 = 42;
const SPACE: u32 = 57;
const MINUS: u32 = 12; // the key right of 0: "-" on us, ß on de

fn key(keycode: u32, pressed: bool) -> CollectedEvent {
    CollectedEvent::KeyboardKey { keycode, pressed }
}

fn chord(seat: &mut InputSeat, state: &mut CompositorState, shift: bool) {
    seat.device_events(vec![key(SUPER, true)], state);
    if shift {
        seat.device_events(vec![key(SHIFT, true)], state);
    }
    seat.device_events(vec![key(SPACE, true)], state);
    seat.device_events(vec![key(SPACE, false)], state);
    if shift {
        seat.device_events(vec![key(SHIFT, false)], state);
    }
    seat.device_events(vec![key(SUPER, false)], state);
}

#[test]
fn bl1843_super_space_cycles_layouts_forward_and_back_and_the_next_key_maps_through_the_new_layout() {
    let _env = ENV.lock().unwrap_or_else(|e| e.into_inner());
    let config = tempfile::tempdir().unwrap();
    std::env::set_var("XDG_CONFIG_HOME", config.path());
    let mut state = CompositorState::new(OutputConfig::default());
    let mut seat = InputSeat::new_test(1920, 1080);
    seat.keymap.layouts = vec!["us".into(), "de".into(), "fr".into()];
    seat.keymap.layout_index = 0;
    assert_eq!(seat.keymap.layout(), "us");
    assert_eq!(seat.keymap.text_for(MINUS), "-", "us: the key right of 0 is a minus");

    // Super+Space: us -> de; ß is on that key now
    chord(&mut seat, &mut state, false);
    assert_eq!(seat.keymap.layout(), "de", "the xkb group changed");
    assert_eq!(seat.keymap.text_for(MINUS), "ß", "the next key event maps ß from the de layout");
    assert_eq!(state.pending_layout_switch.as_deref(), Some("de"), "queued for the seat's clients");
    assert!(!state.pending_key_events.iter().any(|e| e.keycode == SPACE) && !state.pending_top_bar_keys, "the Space of the chord reaches neither an app nor the bar");
    assert_eq!(state.last_package_toggle, None, "not a Super tap");

    // delivered in the same pass: applied to the clients' seat and written where the bar's indicator reads it
    let mut applied = None;
    assert_eq!(flush_layout_switch(&mut state, |l| applied = Some(l.to_string())).as_deref(), Some("de"));
    assert_eq!(applied.as_deref(), Some("de"));
    let written: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(config.path().join("sankasi/desktop.json")).unwrap()).unwrap();
    assert_eq!(written["keyboard_layout"], "de");
    assert!(state.pending_layout_switch.is_none(), "delivered once");

    // forward again: de -> fr; and Super+Shift+Space goes back
    chord(&mut seat, &mut state, false);
    assert_eq!(seat.keymap.layout(), "fr");
    chord(&mut seat, &mut state, true);
    assert_eq!(seat.keymap.layout(), "de", "Super+Shift+Space cycles backwards");
    assert_eq!(seat.keymap.text_for(MINUS), "ß");
    chord(&mut seat, &mut state, true);
    assert_eq!(seat.keymap.layout(), "us");
    chord(&mut seat, &mut state, true);
    assert_eq!(seat.keymap.layout(), "fr", "backwards wraps from the first to the last");

    // Space alone and a Super tap switch nothing
    let before = seat.keymap.layout().to_string();
    seat.device_events(vec![key(SPACE, true), key(SPACE, false)], &mut state);
    seat.device_events(vec![key(SUPER, true), key(SUPER, false)], &mut state);
    assert_eq!(seat.keymap.layout(), before);
}

#[test]
fn bl1843_a_single_enabled_layout_does_not_switch_or_write() {
    let _env = ENV.lock().unwrap_or_else(|e| e.into_inner());
    let config = tempfile::tempdir().unwrap();
    std::env::set_var("XDG_CONFIG_HOME", config.path());
    let mut state = CompositorState::new(OutputConfig::default());
    let mut seat = InputSeat::new_test(1920, 1080);
    chord(&mut seat, &mut state, false);
    assert_eq!(seat.keymap.layout(), "us");
    assert!(state.pending_layout_switch.is_none());
    assert!(flush_layout_switch(&mut state, |_| panic!("nothing to apply")).is_none());
    assert!(!config.path().join("sankasi/desktop.json").exists());
}
