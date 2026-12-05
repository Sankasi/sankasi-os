//! Performance regression: the first CPU compose after a toplevel maps must
//! complete in < 50 ms at 1920×1080 (release build). Before the fix, the
//! wallpaper decode ran synchronously on the render thread and stalled the
//! first frame by 2+ seconds. The pre-warm mechanism decodes the wallpaper
//! asynchronously at backend init so the first compose finds it cached.
//!
//! This test runs in release profile only (`--release`) because debug builds
//! have different optimisation characteristics and are not representative of
//! production timing. In CI, run with:
//!   cargo test --release --test first_compose_after_map_timing

#[test]
fn first_compose_after_toplevel_map_under_50ms_at_1080p() {
    use sankasi_compositor::backend;
    use sankasi_compositor::state::{CompositorState, OutputConfig};
    use std::time::Instant;

    // Headless backend composes when SANKASI_HEADLESS_COMPOSE=1.
    std::env::set_var("SANKASI_HEADLESS_COMPOSE", "1");
    // Disable GPU so we measure the CPU path (the one that stalled on the test machine).
    std::env::set_var("SANKASI_GPU", "0");

    let out = OutputConfig {
        name: "HEADLESS-1080p".to_string(),
        physical_size: (1920, 1080),
        scale: 1.0,
        refresh_hz: 60,
        transform: sankasi_compositor::output::Transform::Normal,
    };
    let mut state = CompositorState::new(out);

    // Trigger wallpaper pre-warm (same call main.rs makes after backend init).
    let (pw, ph) = state.output.physical_size;
    sankasi_compositor::shell::prewarm_wallpaper(pw, ph);

    // Give the pre-warm thread time to finish decoding. In production this
    // runs during backend init before any client connects; here we wait briefly.
    std::thread::sleep(std::time::Duration::from_millis(200));

    let mut handle = backend::init(&mut state).expect("backend init");

    // Simulate a toplevel mapping: mark dirty so the next present_frame
    // triggers a full compose (as happens when a window first appears).
    handle.mark_dirty();

    let t = Instant::now();
    handle.present_frame(&mut state).unwrap();
    let elapsed_ms = t.elapsed().as_millis() as u64;

    let (composed, compose_us, _, _, _) = handle.take_compose_stats();
    assert!(
        composed >= 1,
        "first compose after map must produce at least 1 composed frame, got {composed}"
    );

    // The threshold is 50 ms in release builds. Debug builds are excluded
    // from this assertion (they compile without optimisations and are not
    // representative of production timing).
    #[cfg(not(debug_assertions))]
    assert!(
        elapsed_ms < 50,
        "first compose after toplevel map took {elapsed_ms} ms (compose_us={compose_us}), \
         expected < 50 ms at 1920x1080 release build"
    );

    // In debug builds, just verify it completed without panicking and log
    // the timing for awareness.
    #[cfg(debug_assertions)]
    eprintln!(
        "DEBUG BUILD: first compose after map took {elapsed_ms} ms \
         (compose_us={compose_us}); threshold check skipped"
    );
}

/// Verify that prewarm_wallpaper populates the cache so subsequent calls
/// to cached_wallpaper return immediately (no synchronous decode).
#[test]
fn prewarm_wallpaper_populates_cache() {
    use std::time::Instant;

    // Use a small size so the test is fast even if a real wallpaper file exists.
    let (w, h) = (64, 64);
    sankasi_compositor::shell::prewarm_wallpaper(w, h);

    // Wait for the background thread to finish.
    std::thread::sleep(std::time::Duration::from_millis(300));

    // A second call should hit the cache and return near-instantly.
    let t = Instant::now();
    let _ = sankasi_compositor::shell::cached_wallpaper_pub(w, h);
    let elapsed_us = t.elapsed().as_micros() as u64;

    // Cache hit should be < 1 ms regardless of whether a wallpaper file exists.
    assert!(
        elapsed_us < 1000,
        "cached_wallpaper after prewarm took {elapsed_us} µs, expected < 1000 µs (cache hit)"
    );
}