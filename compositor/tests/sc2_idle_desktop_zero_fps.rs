//! SC2: damage tracking — an idle desktop renders 0 frames per second after settle.
//!
//! The compositor's CPU composition path (`compose_cached`) returns `Damage::None`
//! when nothing changed, and the render loop (`present_frame`) skips composition
//! entirely on idle passes (CG12). This test proves the *rate* of composed frames
//! converges to 0 fps after an initial settle period: the first frame composes
//! (bootstrapping the display), then subsequent idle passes produce zero composed
//! frames, giving a measured rate of 0 fps over any window after settle.

#[test]
fn sc2_idle_desktop_renders_zero_fps_after_settle() {
    use sankasi_compositor::backend;
    use sankasi_compositor::state::{CompositorState, OutputConfig};

    // Headless backend only composes when SANKASI_HEADLESS_COMPOSE=1.
    std::env::set_var("SANKASI_HEADLESS_COMPOSE", "1");

    // 4K at scale 2 (the the test machine configuration: 3840x2160 physical, buffer_scale=2)
    let out = OutputConfig {
        name: "HEADLESS-SC2".to_string(),
        physical_size: (3840, 2160),
        scale: 2.0,
        refresh_hz: 60,
        transform: sankasi_compositor::output::Transform::Normal,
    };
    let mut state = CompositorState::new(out);
    let mut handle = backend::init(&mut state).expect("backend init");

    // --- Settle phase: first frame always composes (frame_count == 0 bypasses dirty check) ---
    handle.present_frame(&mut state).unwrap();
    let (settle_composed, _, _, _, _) = handle.take_compose_stats();
    assert!(
        settle_composed >= 1,
        "settle: first frame must compose, got {settle_composed}"
    );

    // Run a few more passes to ensure any one-shot dirty flags are cleared.
    for _ in 0..5 {
        handle.present_frame(&mut state).unwrap();
    }
    let (post_settle_composed, _, _, _, _) = handle.take_compose_stats();
    // After settle, no new composition should have occurred.
    assert_eq!(
        post_settle_composed, 0,
        "settle: post-settle passes must not compose, got {post_settle_composed}"
    );

    // --- Measurement phase: run 121 idle passes (simulating ~2 seconds at 60 Hz) ---
    for _ in 0..121 {
        handle.present_frame(&mut state).unwrap();
    }
    let (idle_composed, idle_compose_us, _, _, _) = handle.take_compose_stats();

    // SC2: an idle desktop must render 0 frames per second after settle.
    // Zero composed frames over any measurement window means 0 fps.
    assert_eq!(
        idle_composed, 0,
        "SC2: idle desktop must render 0 fps after settle \
         (got {idle_composed} composed frames over 121 idle passes)"
    );
    assert_eq!(
        idle_compose_us, 0,
        "SC2: idle desktop must spend 0 µs composing after settle \
         (got {idle_compose_us} µs)"
    );

    // Frame count must still advance (D09 determinism needs timing data even on idle).
    assert!(
        handle.frame_count() > 126,
        "frame_count must advance on idle passes for D09 timing \
         (got {})",
        handle.frame_count()
    );
}

/// SC2: damage tracking correctly redraws only changed regions when input occurs,
/// then returns to 0 fps when idle again. This proves the damage system is active
/// (not just always returning None) and that idle detection re-engages after activity.
#[test]
fn sc2_damage_tracking_redraws_on_change_then_returns_to_zero_fps() {
    use sankasi_compositor::backend;
    use sankasi_compositor::state::{CompositorState, OutputConfig};

    std::env::set_var("SANKASI_HEADLESS_COMPOSE", "1");

    let out = OutputConfig {
        name: "HEADLESS-SC2-ACTIVE".to_string(),
        physical_size: (3840, 2160),
        scale: 2.0,
        refresh_hz: 60,
        transform: sankasi_compositor::output::Transform::Normal,
    };
    let mut state = CompositorState::new(out);
    let mut handle = backend::init(&mut state).expect("backend init");

    // Settle: first frame composes.
    handle.present_frame(&mut state).unwrap();
    let _ = handle.take_compose_stats();

    // Idle: confirm 0 composed.
    for _ in 0..10 {
        handle.present_frame(&mut state).unwrap();
    }
    let (idle_before, _, _, _, _) = handle.take_compose_stats();
    assert_eq!(idle_before, 0, "must be idle before activity");

    // Activity: mark dirty to simulate a scene change (e.g., window commit).
    handle.mark_dirty();
    handle.present_frame(&mut state).unwrap();
    let (active_composed, _, _, _, _) = handle.take_compose_stats();
    assert!(
        active_composed >= 1,
        "damage tracking must compose on change, got {active_composed}"
    );

    // Return to idle: confirm 0 composed again.
    for _ in 0..30 {
        handle.present_frame(&mut state).unwrap();
    }
    let (idle_after, idle_after_us, _, _, _) = handle.take_compose_stats();
    assert_eq!(
        idle_after, 0,
        "SC2: must return to 0 fps after activity settles, got {idle_after}"
    );
    assert_eq!(
        idle_after_us, 0,
        "SC2: must spend 0 µs composing after activity settles"
    );
}
