//! D09: a workspace switch (a key, or the AI's chord) shows the "Workspace N of M" pill for 4.5 s. It used to mark the
//! frame dirty on every pass for that time with the frame cache off, so at 4K the CPU composed whole frames at 60 a
//! second (about 50 ms each): idle CPU in the probe's 8 s window went over 2% whenever a check switched a workspace
//! near it. The pill is now asked for twice: when it comes up and when it goes.
use sankasi_compositor::backend;
use sankasi_compositor::state::{CompositorState, OutputConfig};

#[test]
fn a_workspace_pill_costs_two_compositions_not_one_per_frame() {
    std::env::set_var("SANKASI_HEADLESS_COMPOSE", "1");
    let out = OutputConfig {
        name: "HEADLESS-4K".to_string(),
        physical_size: (3840, 2160),
        scale: 2.0,
        refresh_hz: 60,
        transform: sankasi_compositor::output::Transform::Normal,
    };
    let mut state = CompositorState::new(out);
    let mut handle = backend::init(&mut state).expect("backend init");
    sankasi_compositor::windows::add_workspace(&mut state);
    // settle: first frame, then idle
    for _ in 0..5 {
        handle.poll_input(&mut state).unwrap();
        handle.present_frame(&mut state).unwrap();
    }
    handle.take_compose_stats();

    sankasi_compositor::windows::switch_workspace(&mut state, 1);
    assert!(state.workspace_osd.is_some());
    // the workspace motion itself may compose while it runs: let it finish before counting the pill alone
    state.motion.active.clear();
    state.workspace_transit = None;
    for _ in 0..3 {
        handle.poll_input(&mut state).unwrap();
        handle.present_frame(&mut state).unwrap();
    }
    handle.take_compose_stats();

    // the pill stays up for 120 passes (two seconds at 60 Hz): nothing else changes, so nothing composes
    for _ in 0..120 {
        handle.poll_input(&mut state).unwrap();
        handle.present_frame(&mut state).unwrap();
    }
    let (while_up, _, _, _, _) = handle.take_compose_stats();
    eprintln!("D09 pill: {while_up} compositions in 120 passes while the pill is up");
    assert!(
        while_up <= 1,
        "{while_up} compositions in 120 passes while an unchanged pill is up (was one per pass)"
    );

    // its time is up: one pass takes it off the screen, then idle again
    state.workspace_osd.as_mut().unwrap().at -= std::time::Duration::from_millis(5000);
    for _ in 0..60 {
        handle.poll_input(&mut state).unwrap();
        handle.present_frame(&mut state).unwrap();
    }
    assert!(
        state.workspace_osd.is_none(),
        "the pill is dropped once its time is up"
    );
    let (going, _, _, _, _) = handle.take_compose_stats();
    assert!(
        (1..=2).contains(&going),
        "{going} compositions to take the pill off and idle after"
    );
}
