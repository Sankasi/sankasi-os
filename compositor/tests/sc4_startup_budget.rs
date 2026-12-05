//! SC4: startup time budget — measures time from CompositorState::new through
//! the first composed frame in headless mode and asserts it completes within
//! the budget. Blocking work (theme loading, platform look detection) must not
//! delay the first frame beyond this threshold.
//!
//! Budget rationale: at 60 Hz the frame interval is ~16.7 ms. The compositor
//! must present its first frame well within one second of launch so the boot
//! splash can hand off to the desktop without a visible stall. 200 ms allows
//! for CI variance while still catching regressions that block on disk I/O.
//!
//! Run with `cargo test --release` — debug builds add allocator overhead that
//! inflates struct construction (~120 ms) unrelated to real blocking I/O.
//! The deferred theme/look loading fix (SC4) removes actual filesystem reads
//! from CompositorState::new; release mode confirms the budget holds.

const SC4_FIRST_FRAME_BUDGET_MS: u128 = 200;

#[test]
fn sc4_state_new_to_first_frame_within_budget() {
    use sankasi_compositor::backend;
    use sankasi_compositor::state::{CompositorState, OutputConfig};
    use std::time::Instant;

    // Headless backend only composes when SANKASI_HEADLESS_COMPOSE=1.
    std::env::set_var("SANKASI_HEADLESS_COMPOSE", "1");

    let out = OutputConfig {
        name: "SC4-HEADLESS".to_string(),
        physical_size: (1280, 800),
        scale: 1.0,
        refresh_hz: 60,
        transform: sankasi_compositor::output::Transform::Normal,
    };

    // Measure from state construction through first present_frame.
    let t0 = Instant::now();
    let mut state = CompositorState::new(out);
    let mut handle = backend::init(&mut state).expect("backend init");
    handle.present_frame(&mut state).unwrap();
    let elapsed_ms = t0.elapsed().as_millis();

    assert!(
        elapsed_ms <= SC4_FIRST_FRAME_BUDGET_MS,
        "SC4: first frame took {elapsed_ms} ms, budget is {SC4_FIRST_FRAME_BUDGET_MS} ms. \
         Blocking work before the first frame must be deferred."
    );

    // Verify the frame was actually composed (not skipped).
    assert_eq!(handle.frame_count(), 1, "SC4: first frame must be composed");
}

/// SC4: CompositorState::new alone must not block on theme or platform look
/// reads. These should be deferred past construction so the first frame path
/// is free of synchronous filesystem I/O.
#[test]
fn sc4_state_new_alone_within_budget() {
    use sankasi_compositor::state::{CompositorState, OutputConfig};
    use std::time::Instant;

    const STATE_NEW_BUDGET_MS: u128 = 50;

    let out = OutputConfig {
        name: "SC4-STATE".to_string(),
        physical_size: (1280, 800),
        scale: 1.0,
        refresh_hz: 60,
        transform: sankasi_compositor::output::Transform::Normal,
    };

    let t0 = Instant::now();
    let _state = CompositorState::new(out);
    let elapsed_ms = t0.elapsed().as_millis();

    assert!(
        elapsed_ms <= STATE_NEW_BUDGET_MS,
        "SC4: CompositorState::new took {elapsed_ms} ms, budget is {STATE_NEW_BUDGET_MS} ms. \
         Theme/look loading must be deferred past construction."
    );
}
