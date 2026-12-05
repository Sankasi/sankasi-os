//! Run the real seat, xkb modifier state and client event queue, with a deterministic clock.
use super::super::{CollectedEvent, InputSeat};
use super::{KeyboardFilter, Preferences};
use crate::state::{CompositorState, OutputConfig};
use std::time::{Duration, Instant};

fn setup(p: Preferences) -> (InputSeat, CompositorState, Instant) {
    let mut seat = InputSeat::new_test(1280, 720);
    seat.accessibility = KeyboardFilter {
        prefs: p,
        ..Default::default()
    };
    let mut state = CompositorState::new(OutputConfig {
        name: "BL462".into(),
        physical_size: (1280, 720),
        scale: 1.0,
        refresh_hz: 60,
        ..Default::default()
    });
    state.keyboard_layer = true;
    (seat, state, Instant::now())
}
fn key(
    seat: &mut InputSeat,
    state: &mut CompositorState,
    start: Instant,
    ms: u64,
    code: u32,
    pressed: bool,
) {
    seat.device_events_at(
        vec![CollectedEvent::KeyboardKey {
            keycode: code,
            pressed,
        }],
        state,
        start + Duration::from_millis(ms),
    );
}
fn keys(state: &CompositorState) -> Vec<(u32, bool)> {
    state
        .pending_key_events
        .iter()
        .map(|k| (k.keycode, k.pressed))
        .collect()
}

#[test]
fn bl462_sticky_shift_reaches_xkb_and_client_then_releases_after_one_chord() {
    let (mut seat, mut state, t) = setup(Preferences {
        sticky_keys: true,
        ..Default::default()
    });
    key(&mut seat, &mut state, t, 0, 42, true);
    key(&mut seat, &mut state, t, 1, 42, false);
    assert!(seat.keymap.get_modifiers().shift);
    assert_eq!(seat.keymap.text_for(30), "A");
    key(&mut seat, &mut state, t, 2, 30, true);
    key(&mut seat, &mut state, t, 3, 30, false);
    assert!(!seat.keymap.get_modifiers().shift);
    assert_eq!(seat.keymap.text_for(30), "a");
    assert_eq!(
        keys(&state),
        [(42, true), (30, true), (30, false), (42, false)]
    );
}

#[test]
fn bl462_slow_key_is_delivered_at_deadline_without_another_device_event() {
    let (mut seat, mut state, t) = setup(Preferences {
        slow_keys: true,
        ..Default::default()
    });
    key(&mut seat, &mut state, t, 0, 30, true);
    assert!(keys(&state).is_empty());
    assert!(
        state.input_seq > 0,
        "rejected physical keys still count as user activity"
    );
    assert_eq!(
        seat.accessibility.next_wake(t),
        Some(Duration::from_millis(300))
    );
    seat.device_events_at(vec![], &mut state, t + Duration::from_millis(299));
    assert!(keys(&state).is_empty());
    seat.device_events_at(vec![], &mut state, t + Duration::from_millis(300));
    assert_eq!(keys(&state), [(30, true)]);
    assert_eq!(seat.accessibility.next_wake(t), None);
    key(&mut seat, &mut state, t, 350, 30, false);
    key(&mut seat, &mut state, t, 400, 31, true);
    key(&mut seat, &mut state, t, 450, 31, false);
    seat.device_events_at(vec![], &mut state, t + Duration::from_millis(900));
    assert_eq!(
        keys(&state),
        [(30, true), (30, false)],
        "a short tap contributes neither half"
    );
}

#[test]
fn bl462_bounce_suppresses_both_halves_of_only_the_repeated_key() {
    let (mut seat, mut state, t) = setup(Preferences {
        bounce_keys: true,
        ..Default::default()
    });
    for (ms, code, down) in [
        (0, 30, true),
        (10, 30, false),
        (20, 30, true),
        (30, 30, false),
        (40, 31, true),
        (50, 31, false),
        (120, 30, true),
        (130, 30, false),
    ] {
        key(&mut seat, &mut state, t, ms, code, down);
    }
    assert_eq!(
        keys(&state),
        [
            (30, true),
            (30, false),
            (31, true),
            (31, false),
            (30, true),
            (30, false)
        ]
    );
}

#[test]
fn bl462_second_modifier_tap_cancels_latch_and_held_chords_do_not_latch() {
    let (mut seat, mut state, t) = setup(Preferences {
        sticky_keys: true,
        ..Default::default()
    });
    for (ms, code, down) in [
        (0, 42, true),
        (1, 42, false),
        (2, 42, true),
        (3, 42, false),
        (4, 42, true),
        (5, 30, true),
        (6, 30, false),
        (7, 42, false),
    ] {
        key(&mut seat, &mut state, t, ms, code, down);
    }
    assert!(!seat.keymap.get_modifiers().shift);
    assert_eq!(
        keys(&state),
        [
            (42, true),
            (42, false),
            (42, true),
            (30, true),
            (30, false),
            (42, false)
        ]
    );
}

#[test]
fn bl462_live_settings_file_disables_filters_without_stuck_or_orphaned_keys() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("accessibility.json");
    std::fs::write(
        &path,
        r#"{"sticky_keys":true,"slow_keys":true,"slow_keys_delay_ms":100}"#,
    )
    .unwrap();
    let (mut seat, mut state, t) = setup(Preferences::default());
    seat.accessibility = KeyboardFilter::with_path(path.clone());
    seat.device_events_at(vec![], &mut state, t);
    key(&mut seat, &mut state, t, 1, 42, true);
    seat.device_events_at(vec![], &mut state, t + Duration::from_millis(101));
    key(&mut seat, &mut state, t, 102, 42, false);
    key(&mut seat, &mut state, t, 103, 30, true);
    assert!(seat.keymap.get_modifiers().shift);
    std::fs::write(&path, "{}").unwrap();
    // A settings reload cancels a pending slow key before it can go to a new focus.
    seat.device_events_at(vec![], &mut state, t + Duration::from_millis(251));
    assert!(!seat.keymap.get_modifiers().shift);
    key(&mut seat, &mut state, t, 252, 30, false);
    assert_eq!(keys(&state), [(42, true), (42, false)]);
    assert_eq!(seat.accessibility.next_wake(t), None);
    key(&mut seat, &mut state, t, 253, 30, true);
    key(&mut seat, &mut state, t, 254, 30, false);
    assert_eq!(
        keys(&state),
        [(42, true), (42, false), (30, true), (30, false)]
    );
}

#[test]
fn bl462_shared_config_clamps_external_timing_values() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("accessibility.json");
    std::fs::write(&path, r#"{"slow_keys":true,"slow_keys_delay_ms":18446744073709551615,"bounce_keys_interval_ms":0,"on_screen_keyboard":true}"#).unwrap();
    let mut filter = KeyboardFilter::with_path(path);
    let now = Instant::now();
    filter.poll(now);
    assert!(filter.key(30, true, now).is_empty());
    assert_eq!(filter.next_wake(now), Some(Duration::from_millis(2000)));
}

#[test]
fn bl462_next_device_key_reads_a_new_settings_toggle_immediately() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("accessibility.json");
    std::fs::write(&path, "{}").unwrap();
    let (mut seat, mut state, t) = setup(Preferences::default());
    seat.accessibility = KeyboardFilter::with_path(path.clone());
    seat.device_events_at(vec![], &mut state, t);
    std::fs::write(&path, r#"{"slow_keys":true}"#).unwrap();
    seat.device_events(
        vec![CollectedEvent::KeyboardKey {
            keycode: 30,
            pressed: true,
        }],
        &mut state,
    );
    assert!(keys(&state).is_empty());
    assert!(seat.accessibility_wake_in().is_some());
}

#[test]
fn bl462_pending_enter_cannot_answer_a_consent_question_that_appears_later() {
    let (mut seat, mut state, t) = setup(Preferences {
        slow_keys: true,
        ..Default::default()
    });
    key(&mut seat, &mut state, t, 0, 28, true);
    state.consent.ask(crate::consent::Question {
            prompt: None,
        id: 1,
        nonce: "new-prompt".into(),
        who: "An app".into(),
        what: "use the camera".into(),
        how_long: "once".into(),
        app_id: "test.app".into(),
        signer: "test".into(),
        card: None,
    });
    state.consent.layout = Some(crate::consent::PanelLayout {
        size: (1280, 720),
        scale: 1.0,
        buttons: vec![
            (crate::consent::Button::Deny, (100, 100, 100, 28)),
            (crate::consent::Button::Allow, (220, 100, 100, 28)),
        ],
        ..Default::default()
    });
    state
        .consent
        .tick(state.session_lock_state, t + Duration::from_millis(10));
    state
        .consent
        .tick(state.session_lock_state, t + Duration::from_secs(10));
    assert!(state.consent.armed());
    state.consent.key(15, true); // Deny
    state.consent.key(15, true); // Allow: a delayed Enter would now grant it.
    seat.device_events_at(vec![], &mut state, t + Duration::from_secs(11));
    assert!(state.consent.take_decisions().is_empty());
    assert!(state.consent.question().is_some());
    assert!(keys(&state).is_empty());
    assert_eq!(seat.accessibility.next_wake(t), None);
    key(&mut seat, &mut state, t, 11001, 28, false);
    assert!(state.consent.take_decisions().is_empty());
    key(&mut seat, &mut state, t, 11002, 28, true);
    seat.device_events_at(vec![], &mut state, t + Duration::from_millis(11302));
    let decisions = state.consent.take_decisions();
    assert_eq!(
        decisions.len(),
        1,
        "a new deliberate held key can still answer"
    );
    assert!(decisions[0].allow);
}

#[test]
fn bl462_lock_transition_cancels_a_pending_character() {
    let (mut seat, mut state, t) = setup(Preferences {
        slow_keys: true,
        ..Default::default()
    });
    key(&mut seat, &mut state, t, 0, 30, true);
    state.session_lock_state = crate::state::SessionLockState::Locked;
    seat.device_events_at(vec![], &mut state, t + Duration::from_millis(400));
    assert_eq!(
        state.lock_prompt.dots(),
        0,
        "no pre-lock character entered the password"
    );
    assert!(keys(&state).is_empty());
    assert_eq!(seat.accessibility.next_wake(t), None);
}

#[test]
fn bl462_sticky_super_space_still_completes_as_a_chord_the_compositor_takes() {
    let (mut seat, mut state, t) = setup(Preferences {
        sticky_keys: true,
        ..Default::default()
    });
    state.keyboard_layer = false;
    crate::windows::add_window(
        &mut state,
        crate::state::WindowId(1),
        "Client".into(),
        crate::state::Rect {
            x: 20,
            y: 40,
            width: 400,
            height: 300,
        },
        "test.client".into(),
    );
    crate::windows::set_focus(&mut state, Some(crate::state::WindowId(1)));
    key(&mut seat, &mut state, t, 0, 125, true);
    key(&mut seat, &mut state, t, 1, 125, false);
    assert_eq!(
        keys(&state),
        [(125, true)],
        "the app received the initial modifier press"
    );
    // main.rs drains this queue each frame; the bar gets a new modifier press
    // when focus moves to it, rather than inheriting an app's earlier events.
    state.pending_key_events.clear();
    seat.keymap.layouts = vec!["us".into(), "de".into()];
    key(&mut seat, &mut state, t, 2, 57, true);
    key(&mut seat, &mut state, t, 3, 57, false);
    // BL1843 (supersedes BL297): the compositor takes Super+Space as the layout switch; a sticky Super completes it just
    // like a held one, the app and the bar see no Space, and Super does not stay latched
    assert_eq!(seat.keymap.layout(), "de");
    assert!(!state.pending_top_bar_keys);
    assert!(!keys(&state).iter().any(|k| k.0 == 57), "{:?}", keys(&state));
    assert!(!seat.keymap.get_modifiers().super_key);
}

#[test]
fn bl462_restarted_consent_service_new_nonce_cancels_its_pending_key() {
    let (mut seat, mut state, t) = setup(Preferences {
        slow_keys: true,
        ..Default::default()
    });
    let question = crate::consent::Question {
            prompt: None,
        id: 1,
        nonce: "first".into(),
        who: "App".into(),
        what: "camera".into(),
        how_long: "once".into(),
        app_id: "test.app".into(),
        signer: "test".into(),
        card: None,
    };
    state.consent.ask(question.clone());
    key(&mut seat, &mut state, t, 1, 28, true);
    assert!(seat.accessibility.next_wake(t).is_some());
    // Service restart: ids start again, while the nonce identifies a new request.
    // Both transitions can happen between two input polls.
    state.consent.door_lost();
    state.consent.ask(crate::consent::Question {
            prompt: None,
        nonce: "replacement".into(),
        ..question
    });
    seat.device_events_at(vec![], &mut state, t + Duration::from_millis(2));
    assert_eq!(
        seat.accessibility.next_wake(t),
        None,
        "a new question is a new input context even while consent still holds"
    );
    assert!(state.consent.take_decisions().is_empty());
    assert_eq!(state.consent.question().unwrap().nonce, "replacement");
}
