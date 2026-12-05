//! CG12: idle passes at 4K must NOT compose or present when there is no damage.
//! Before the fix, the DrmKms backend's idle early-return incremented composed/shown
//! counters, making fps_log report composed=60 shown=60 at idle — hiding the real
//! problem (full 4K recomposition every vblank). Idle passes now only update frame
//! timing for D09 determinism; they do not count as composed or shown.

#[test]
fn cg12_idle_passes_at_4k_do_not_compose_or_show() {
    use sankasi_compositor::backend;
    use sankasi_compositor::state::{CompositorState, OutputConfig};

    // Headless backend only composes when SANKASI_HEADLESS_COMPOSE=1.
    std::env::set_var("SANKASI_HEADLESS_COMPOSE", "1");

    // 4K at scale 2 (the the test machine configuration: 3840x2160 physical, buffer_scale=2)
    let out = OutputConfig {
        name: "HEADLESS-4K".to_string(),
        physical_size: (3840, 2160),
        scale: 2.0,
        refresh_hz: 60,
        transform: sankasi_compositor::output::Transform::Normal,
    };
    let mut state = CompositorState::new(out);
    let mut handle = backend::init(&mut state).expect("backend init");

    // First frame always composes (frame_count == 0 bypasses dirty check).
    handle.present_frame(&mut state).unwrap();
    let (first_composed, _, _, _, _) = handle.take_compose_stats();
    assert_eq!(handle.frame_count(), 1);
    assert!(
        first_composed >= 1,
        "first frame must compose, got {first_composed}"
    );

    // Run 60 idle passes (no mark_dirty, no input, no scene change).
    // These simulate one second of idle at 60 Hz on a static desktop.
    for _ in 0..60 {
        handle.present_frame(&mut state).unwrap();
    }

    let (idle_composed, idle_compose_us, _, _, _) = handle.take_compose_stats();

    // CG12 fix: idle passes must NOT increment composed or compose_us.
    // The previous frame remains on screen via KMS scanout; there is no
    // new composition work. Counting idle passes as composed made fps_log
    // report composed=60 shown=60 at idle, masking the real perf problem.
    assert_eq!(
        idle_composed, 0,
        "CG12: idle passes must not compose (got {idle_composed} composed in 60 idle frames)"
    );
    assert_eq!(
        idle_compose_us, 0,
        "CG12: idle passes must not accumulate compose time (got {idle_compose_us} µs)"
    );

    // Frame count should still advance (D09 determinism needs timing data).
    assert!(
        handle.frame_count() > 1,
        "frame_count must advance on idle passes for D09 timing"
    );
}

/// CG12: a dirty pass that produces Damage::None (forced-dirty with no pixel change)
/// still counts as composed — this is distinct from a truly idle pass. The D09 fix
/// for forced-dirty frames must not be regressed by the CG12 idle fix.
#[test]
fn cg12_forced_dirty_with_no_damage_still_composes() {
    use sankasi_compositor::backend;
    use sankasi_compositor::state::{CompositorState, OutputConfig};

    std::env::set_var("SANKASI_HEADLESS_COMPOSE", "1");

    let out = OutputConfig {
        name: "HEADLESS-4K-DIRTY".to_string(),
        physical_size: (3840, 2160),
        scale: 2.0,
        refresh_hz: 60,
        transform: sankasi_compositor::output::Transform::Normal,
    };
    let mut state = CompositorState::new(out);
    let mut handle = backend::init(&mut state).expect("backend init");

    // First frame composes.
    handle.present_frame(&mut state).unwrap();
    let _ = handle.take_compose_stats();

    // Force the whole frame (`mark_dirty_whole`: the perf window, a scene change) without a scene change. A plain
    // `mark_dirty` with no pixel change is skipped since SC2 (see d09_composed_on_none_damage.rs).
    handle.mark_dirty_whole();
    handle.present_frame(&mut state).unwrap();
    let (composed, _, _, _, _) = handle.take_compose_stats();

    // D09: forced-dirty frames with Damage::None must still count as composed.
    assert!(
        composed >= 1,
        "D09 regression: forced-dirty frame with Damage::None must compose, got {composed}"
    );
}
